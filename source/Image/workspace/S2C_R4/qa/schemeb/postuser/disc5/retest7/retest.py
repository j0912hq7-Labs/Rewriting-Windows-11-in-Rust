"""Independent N7 clean01 installation. No request can approve this disc for publication."""
from pathlib import Path
import sys,os,subprocess,hashlib,json,re,time,uuid,traceback
from contextlib import ExitStack
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE))
import layout as l
from layout import need
need(l.HERE==HERE and all(l.sha(l.blob(HERE.parent/n))==h for n,h in l.SHARED.items()),'fixed shared helpers')
sys.path.insert(1,str(HERE.parent))
import monitor as m,actions as a
need(Path(m.__file__)==HERE.parent/'monitor.py'and Path(a.__file__)==HERE.parent/'actions.py'and m.l is l,'local helpers only')
def check_args(op,values):
    if op in ('resume-space','hold-layout'):need(values==[],'no arguments')
    else:a.args(op,values)
class ManualDesktop(a.Controller):
    def act(self,op,values):
        if op!='hold-layout':return super().act(op,values)
        check_args(op,values)
        a.allowed(self.mode,self.phase,'key')
        need(self.mode=='uefi' and self.phase=='desktop' and 'desktop'in self.marks,'reviewed desktop required')
        self.link.attest('running')
        # One manually requested Win+Space chord. Record a frame before the Windows key is released.
        try:
            self.send([a.key('meta_l',True)])
            self.sleep(.09)
            try:
                self.send([a.key('spc',True)])
                self.sleep(.075)
            finally:
                self.send([a.key('spc',False)])
            self.sleep(.28)
            before=self.shot('layout-held')
        finally:
            self.send([a.key('meta_l',False)])
        self.sleep(.28)
        self.shot('layout-released')
        return dict(self.info(),held=before)
def reserve(session,free):
    if free>12*l.GIB or session.low:return
    actual=session.link.attest()['status']
    session.was_running=actual['running']
    if session.was_running:
        session.link.call('stop')
        session.wait_status('paused')
    session.low=True
    session.log.add('reserve-hold',available=free,wasRunning=session.was_running)
def release_reserve(session,free):
    need(session.low and free>=16*l.GIB,'operator resume needs 16 GiB restored to the private drive')
    session.link.attest('paused')
    session.log.add('reserve-resume',available=free)
    if session.was_running:
        session.link.call('cont')
        session.wait_status('running')
    session.low=False
    return session.info()
def verify_initial(record,work):
    disk=work/'blank.qcow2'
    if record['hardware']['mode']=='uefi':need(l.digest(work/'vars.fd')==l.PINS[l.VARS],'fresh UEFI variables')
    need(l.disk_check(disk)==record['disk'],'fresh zero-allocation disk')
    l.new(work/'serial.log')
def start(run):
    plan=l.read_plan(run)
    ev=l.folder(run)
    need(not (ev/'launch.json').exists(),'one launch only per blank machine')
    drive=plan['drive']
    m.available(plan['hardware']['port'])
    launch={'run':run,'uuid':plan['hardware']['uuid'],'blank':l.digest(ev/'blank.json'),'utc':l.now(),
            'storage':l.storage(run,drive),'memory':l.ram(),'id':uuid.uuid4().hex}
    receipt=l.save(ev/'launch.json',launch)
    cmd=[sys.executable,'-I','-B','-u','-X','utf8',str(HERE/'retest.py'),'_supervise',run,receipt]
    with l.new(ev/'controller.log').open('xb')as output:
        controller=subprocess.Popen(cmd,stdin=subprocess.DEVNULL,stdout=output,stderr=output,cwd=l.ROOT,
            creationflags=subprocess.CREATE_NO_WINDOW|subprocess.CREATE_NEW_PROCESS_GROUP,close_fds=True)
    return {'run':run,'controller':controller.pid,'launchedController':True,'ready':False,
            'next':'peek '+run,'note':'The child validates the ISO and stops at an early firmware frame. No key is sent.'}
def peek(run):
    ev=l.folder(run)
    n=get_pending(ev)
    if n and not (ev/'error.json').exists():
        p=ev/f'reset-{n:02d}.json';item=l.read(p)
        return dict(run=run,mostRecentStage=p.name,receipt=l.digest(p),sequence=n,utc=item['utc'],reason=item['reason'],exit=item['exit'],waiting=True)
    for name in ('error.json','results.json','ready.json','started.json','launch.json','blank.json'):
        p=ev/name
        if p.exists():
            doc=l.read(p)
            out={'run':run,'mostRecentStage':name,'receipt':l.digest(p),'folder':str(ev)}
            for field in ('phase','owner','latest','code','error','utc','frames','resets','requiresReview'):
                if field in doc:out[field]=doc[field]
            return out
    raise ValueError('no such trial')
def post(run,op,values):
    check_args(op,values)
    ev=l.folder(run)
    plan=l.read_plan(run)
    need(not any((ev/n).exists()for n in ('results.json','error.json')),'controller is no longer running')
    need(get_pending(ev)is None,'cold boot acknowledgement required')
    ready=l.read(ev/'ready.json')
    need(ready['uuid']==plan['hardware']['uuid']and ready['blank']==l.digest(ev/'blank.json'),'controller receipt')
    rid=f'{time.time_ns():019d}-{uuid.uuid4().hex}'
    request=dict(id=rid,run=run,uuid=ready['uuid'],blank=ready['blank'],ready=l.digest(ev/'ready.json'),op=op,values=values,utc=l.now(),expires=time.time()+35)
    writing=ev/'requests'/(rid+'.part')
    h=l.save(writing,request)
    writing.rename(l.new(writing.with_suffix('.json')))
    reply=ev/'answers'/(rid+'.json')
    end=time.monotonic()+60
    while time.monotonic()<end:
        if reply.exists():
            answer=l.read(reply)
            need(answer['id']==rid and answer['request']==h and answer['uuid']==ready['uuid'],'reply identity')
            answer['receipt']={'file':reply.relative_to(l.LIVE).as_posix(),'sha256':l.digest(reply)}
            return answer
        if (ev/'error.json').exists()or(ev/'results.json').exists():break
        time.sleep(.12)
    raise RuntimeError('no receipt, inspect peek and answers before retrying any input')
def validate(request,item,ready,stamp):
    need(set(request)=={'id','run','uuid','blank','ready','op','values','utc','expires'} and
        re.fullmatch('[0-9]{19}-[a-f0-9]{32}',item.stem) and request['id']==item.stem and request['run']==ready['run']and
        request['uuid']==ready['uuid'] and request['blank']==ready['blank'] and request['ready']==stamp and
        type(request['expires'])in (int,float)and time.time()<=request['expires']<=time.time()+40 and
        type(request['values'])is list,'wrong, expired or malformed request')
    check_args(request['op'],request['values'])
def serve_one(item,ev,ready,stamp,session):
    reply=ev/'answers'/item.name
    need(not reply.exists(),'no duplicate answers')
    raw=l.blob(item,16384)
    receipt=l.sha(raw)
    result={'id':item.stem,'uuid':ready['uuid'],'request':receipt}
    try:
        request=json.loads(raw,object_pairs_hook=l.unique)
        validate(request,item,ready,stamp)
        op,args=request['op'],request['values']
        session.log.add('request',id=item.stem,sha256=receipt,op=op,values=args)
        if op=='resume-space':data=release_reserve(session,l.available(session.work))
        else:
            need(not session.low or op in a.READ|{'quit'},'private drive reserve hold')
            data=session.act(op,args)
        result.update(ok=True,op=op,**data)
    except (ValueError,KeyError,TypeError,IndexError)as e:
        session.log.add('rejected',id=item.stem,error=str(e)[:300])
        result.update(ok=False,error=str(e)[:300],**session.info())
    result['reservePaused']=session.low
    result['guestDriveFree']=l.available(session.work)
    result['publishable']=False
    result['utc']=l.now()
    temp=reply.with_suffix('.part')
    h=l.save(temp,result)
    temp.rename(l.new(reply))
    session.log.add('reply',id=item.stem,sha256=h,ok=result['ok'])
def release_stopped_guest(ctl):
    # With -no-shutdown, allow QEMU itself to stop the guest and keep the event outlet alive.
    peer=ctl.link
    if peer.shutdown is None:return False
    how=reason_of(peer.shutdown,0)
    peer.identity()
    state=peer.call('query-status')
    need(state['status']=='shutdown'and state['running']is False,'guest CPU did not enter shutdown')
    ctl.log.add('guest-halted',owner=peer.proc.pid,guest=peer.hw['uuid'],shutdown=peer.shutdown,state=state,reason=how)
    peer.release=True
    try:peer.call('quit')
    except (ConnectionError,EOFError,OSError)as e:ctl.log.add('released-channel-closed',error=str(e)[:180])
    return True
def watch(ev,worker,ctl,ready,stamp):
    checked={a.name for a in (ev/'answers').glob('*.json')};next_space=0.0
    next_frame=time.monotonic()+.5;last_phase=ctl.phase;resets=ctl.link.resets
    while worker.poll()is None and not ctl.quitting:
        if release_stopped_guest(ctl):break
        if time.monotonic()>=next_space:
            ctl.link.call('query-status')
            if release_stopped_guest(ctl):break
            reserve(ctl,l.available(ctl.work))
            next_space=time.monotonic()+.75
        for item in sorted((ev/'requests').glob('*.json')):
            if item.name in checked:continue
            if not re.fullmatch('[0-9]{19}-[a-f0-9]{32}[.]json',item.name):continue
            checked.add(item.name)
            serve_one(item,ev,ready,stamp,ctl)
            if ctl.quitting:break
        if ctl.quitting:break
        current=time.monotonic()
        if current>=next_frame or last_phase!=ctl.phase:
            last_phase=ctl.phase
            if not ctl.low and ctl.phase in ('observing','installing'):
                try:ctl.shot('auto')
                except m.FramePending as e:
                    ctl.log.add('frame-retry',error=str(e))
                    next_frame=time.monotonic()+.25
                    continue
                delta=current-ctl.initial
                gap=.45 if delta<40 else (1.25 if ctl.phase=='installing'else 4.0)
            else:
                ctl.link.call('query-status')
                gap=1.5
            if ctl.link.resets!=resets:
                resets=ctl.link.resets
                if ctl.phase!='holding':
                    try:ctl.shot('reset')
                    except m.FramePending as e:ctl.log.add('reset-frame-retry',error=str(e))
                    ctl.initial=time.monotonic()
                    gap=.45
            next_frame=time.monotonic()+gap
        time.sleep(.14)
    return worker.wait(timeout=35)
def own_cleanup(worker,link,ev):
    # Never select a process by name, host PID alone or a previous session's endpoint.
    if worker.poll()is not None:return
    if link and link.bound:
        try:
            link.identity();link.call('quit')
            worker.wait(timeout=12)
        except Exception:pass
    if worker.poll()is None:
        worker.terminate()
        worker.wait(timeout=15)
def reason_of(event,code):
    need(code==0 and type(event)is dict and event.get('event')=='SHUTDOWN','no witnessed shutdown')
    d=event['data']
    need(d.get('guest')is True and d.get('reason')in ('guest-reset','guest-shutdown'),'not requested by guest')
    return d['reason']
def restart_gate(phase,marks,inputs):
    need('nextXY'in marks and 'empty'in marks and
        (phase=='installing'and inputs in (3,5) or phase in ('desktop','installing')and 'desktop'in marks),'not an installed system transition')
def sequence_args(base,work,n):
    need(type(n)is int and 1<=n<=8 and base.count('-no-shutdown')==base.count('-no-reboot')==1 and base.count('-serial')==1,'cold boot sequence')
    args=list(base)
    i=args.index('-serial')+1
    need(args[i]=='file:'+str(work/'serial.log'),'initial serial path')
    if n>1:args[i]='file:'+str(work/f'serial-{n:02d}.log')
    return args
class GuestLink(m.Link):
    def capture(self,path):
        # Same pinned QMP and PNG validation. Keep the trace paths relative to both evidence roots.
        need(path.parent==l.folder('uefi01')/'frames'and path.suffix=='.png','fixed frame boundary')
        l.new(path)
        self.call('screendump',filename=str(path),format='png')
        data=l.blob(path,48*l.MIB)
        width,height=m.png(data)
        return {'file':path.relative_to(l.LIVE).as_posix(),'sha256':l.sha(data),'bytes':len(data),'width':width,'height':height}

    shutdown=None
    release=False
    def read(self):
        message=super().read()
        if message.get('event')=='SHUTDOWN':
            need(self.bound,'witness outside live guest')
            if self.shutdown is None:self.shutdown=message
            else:need(self.release and message.get('data',{}).get('guest')is False,'second guest shutdown')
        return message
    def drain(self):
        # QEMU may close its listener between two frame samples. Only read the already-bound connection.
        need(self.proc.poll()is not None and self.bound,'only drain an exited, bound process')
        if self.shutdown is not None:return
        try:
            while self.shutdown is None:
                message=self.read()
                if 'event'in message:
                    self.log.add('qmp-event',event=message)
                    if message['event']=='RESET':self.resets+=1
                else:self.log.add('qmp-tail',message=message)
        except (EOFError,ConnectionError,OSError)as exc:
            self.log.add('tail-closed',error=str(exc)[:160])
def get_pending(ev):
    for n in range(1,9):
        if (ev/f'reset-{n:02d}.json').exists()and not (ev/f'cold-{n+1:02d}.json').exists():return n
    return None
def relaunch(run,pin):
    ev=l.folder(run);p=l.read_plan(run)
    need(not any((ev/n).exists()for n in ('results.json','error.json')),'finished')
    n=get_pending(ev)
    need(n and n<8,'only another witnessed cold boot')
    check=l.read(ev/f'reset-{n:02d}.json',l.pin(pin))
    need(check['sequence']==n and check['uuid']==p['hardware']['uuid'] and
        check['blank']==l.digest(ev/'blank.json')and reason_of(check['shutdown'],check['exit'])=='guest-reset','cold boot identity')
    m.available(p['hardware']['port'])
    doc=dict(utc=l.now(),sequence=n+1,uuid=p['hardware']['uuid'],reset=pin,blank=check['blank'],op='manual cold boot')
    path=ev/f'cold-{n+1:02d}.json'
    tmp=path.with_suffix('.part');receipt=l.save(tmp,doc);tmp.rename(l.new(path))
    return dict(queued=True,boot=n+1,receipt=receipt,uuid=doc['uuid'],previous=pin,hostOnly=True)
def await_cold(ev,plan,ctl,end):
    restart_gate(ctl.phase,ctl.marks,ctl.inputs)
    n=end['sequence']
    need(n<8 and ctl.link.resets==n-1 and end['exit']==0 and reason_of(end['shutdown'],0)=='guest-reset','unexpected transition')
    token=l.save(ev/f'reset-{n:02d}.json',end)
    path=ev/f'cold-{n+1:02d}.json'
    ctl.log.add('await-manual-cold',reset=token,sequence=n)
    while not path.exists():time.sleep(.4)
    req=l.read(path)
    need(req['uuid']==plan['hardware']['uuid']and req['reset']==token and req['sequence']==n+1 and
         req['blank']==end['blank']and req['op']=='manual cold boot'and
         l.read(ev/f'reset-{n:02d}.json',token)==end,'manual continuation binding')
    need(end['disk']==l.signature(ctl.work/'blank.qcow2')and end['vars']==l.digest(ctl.work/'vars.fd'),'disk or variables changed')
    need(l.read_plan(plan['run'],verify=True)==plan,'unchanged launch manifest')
    m.available(plan['hardware']['port'])
    ctl.log.add('manual-cold',request=l.digest(path),sequence=n+1,reset=token)
def run_live(ev,worker,ctl,ready,stamp):
    try:code=watch(ev,worker,ctl,ready,stamp)
    except (EOFError,ConnectionError,ValueError,OSError)as exc:
        if worker.poll()is None:
            try:worker.wait(timeout=8)
            except subprocess.TimeoutExpired:raise exc
        code=worker.returncode
        ctl.log.add('channel-closed',error=str(exc)[:260])
    need(code==0,'nonzero QEMU exit')
    ctl.link.drain()
    return code
def supervise(run,receipt):
    ev=l.folder(run)
    launch=l.read(ev/'launch.json',l.pin(receipt))
    plan=l.read_plan(run,verify=True)
    h=plan['hardware'];work=Path(h['work']);src=plan['source']
    need(launch['uuid']==h['uuid']and launch['run']==run and launch['blank']==l.digest(ev/'blank.json'),'worker identity')
    claim=dict(utc=l.now(),uuid=h['uuid'],controller=os.getpid(),launch=receipt)
    l.save(ev/'controller.json',claim)
    with ExitStack()as stack:
        for path in (l.EMU,l.IMG,l.VGA,l.VARS,l.CODE):l.lock(stack,path,l.PINS[path])
        iso=Path(src['isoPath'])
        l.lock(stack,iso,src['iso'])
        verify_initial(plan,work)
        storage=l.storage(run,plan['drive'])
        journal=m.Journal(ev)
        ctl=None;history=[]
        for n in range(1,9):
            memory=l.ram();m.available(h['port'])
            need(l.available(work)>12*l.GIB and l.signature(work/'blank.qcow2')['ino']==plan['disk']['file']['ino'],'guest reserve and disk')
            need(l.argv(run,h,iso)==plan['args'] and l.scripts()==plan['scripts'],'unchanged QEMU launch')
            args=sequence_args(plan['args'],work,n)
            serial=Path(args[args.index('-serial')+1][5:]);l.new(serial)
            err=ev/('stderr.log'if n==1 else f'stderr-{n:02d}.log')
            with ExitStack()as unit:
                stderr=unit.enter_context(l.new(err).open('xb'))
                journal.add('launch',sequence=n,blank=launch['blank'],source=src,args=args,ram=memory,free=l.available(work))
                worker=subprocess.Popen(args,cwd=work,stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,
                    stderr=stderr,close_fds=True,creationflags=subprocess.CREATE_NO_WINDOW)
                peer=None
                try:
                    peer=GuestLink(worker,plan,journal)
                    initial=peer.open(unit)
                    need(not peer.shutdown and not peer.resets,'startup before verification')
                    peer.resets=n-1
                    origin=dict(run=run,sequence=n,owner=worker.pid,controller=os.getpid(),uuid=h['uuid'],guest=h['guest'],utc=l.now(),
                        port=h['port'],availability=storage,memory=memory,blank=launch['blank'],source=src,attested=initial,args=args)
                    boot=l.save(ev/('started.json'if n==1 else f'started-{n:02d}.json'),origin)
                    journal.add('witness',sequence=n,owner=worker.pid,attested=boot)
                    if n==1:
                        started=boot
                        ctl=ManualDesktop(peer,journal,ev,h['mode'])
                        ctl.work=work;ctl.low=False;ctl.was_running=False
                        ctl.step(1200)
                        ready=dict(utc=l.now(),run=run,uuid=h['uuid'],owner=worker.pid,blank=launch['blank'],started=started,**ctl.info())
                        stamp=l.save(ev/'ready.json',ready)
                    else:
                        restart_gate(ctl.phase,ctl.marks,ctl.inputs)
                        ctl.link=peer;ctl.initial=time.monotonic()
                        ctl.review.clear()
                        if ctl.phase=='desktop':
                            journal.add('post-desktop-cold',sequence=n,priorDesktop=ctl.marks['desktop'])
                            ctl.phase='installing'
                            ctl.marks['resetCountAtNext']=n-2
                        need(not ctl.low and not ctl.quitting,'inactive state')
                        peer.call('cont');ctl.wait_status('running')
                        journal.add('resumed',sequence=n,inputs=ctl.inputs)
                    code=run_live(ev,worker,ctl,ready,stamp)
                    shutdown=peer.shutdown
                    reason='operator-quit' if ctl.quitting else reason_of(shutdown,code)
                    journal.add('exit',sequence=n,owner=worker.pid,code=code,reason=reason,operatorQuit=ctl.quitting)
                finally:own_cleanup(worker,peer,ev)
            end=dict(utc=l.now(),sequence=n,uuid=h['uuid'],owner=worker.pid,blank=launch['blank'],boot=boot,
                exit=code,reason=reason,shutdown=shutdown,disk=l.signature(work/'blank.qcow2'),
                vars=l.digest(work/'vars.fd'),serial=l.digest(serial),stderr=l.digest(err),**ctl.info())
            history.append(end)
            if reason=='guest-reset':
                await_cold(ev,plan,ctl,end)
                continue
            results=dict(utc=l.now(),code=code,requiresReview=True,publishable=False,guest=h['guest'],uuid=h['uuid'],source=src,
                        blank=launch['blank'],start=started,ready=stamp,trace=l.digest(ev/'trace.log'),boots=history,
                        operatorQuit=ctl.quitting,keptDisk=str(work/'blank.qcow2'),**ctl.info())
            l.save(ev/'results.json',results)
            return
        raise ValueError('excessive guest restarts')
def replay(run):
    ev=l.folder(run);plan=l.read_plan(run)
    result=l.read(ev/'results.json')
    need(result['trace']==l.digest(ev/'trace.log')and result['source']==plan['source']and
         result['uuid']==plan['hardware']['uuid']and result['blank']==l.digest(ev/'blank.json')and
         result['ready']==l.digest(ev/'ready.json')and result['start']==l.digest(ev/'started.json'),'review chain')
    previous=None;frames=inputs=0
    with (ev/'trace.log').open('rb')as f:
        for seq,line in enumerate(f,start=1):
            item=json.loads(line,object_pairs_hook=l.unique)
            need(item['seq']==seq and item['previous']==previous,'trace continuity')
            data=item['data']
            if item['kind']=='frame':
                p=l.LIVE/data['file']
                need(p.parent==ev/'frames'and data['index']==frames+1 and l.digest(p)==data['sha256'],'original capture')
                frames+=1
            if item['kind']in ('reply','request'):
                need(re.fullmatch('[0-9]{19}-[0-9a-f]{32}',data['id']),'request ID')
                path=ev/('answers'if item['kind']=='reply'else 'requests')/(data['id']+'.json')
                need(l.digest(path)==data['sha256'],'operator action receipt')
            if item['kind']=='input-intent':inputs+=1
            previous=l.sha(line)
    need(result['chain']==previous and frames==result['frames'] and inputs==result['inputBatches'],'trace completeness')
    return dict(run=run,frames=frames,inputs=inputs,resets=result['resets'],result=l.digest(ev/'results.json'),requiresReview=True)
def main(args):
    op,*rest=args
    if op=='selftest':
        need(not rest,'no runtime inputs')
        import retest_tests
        return retest_tests.run()
    if op=='prepare':
        need(len(rest)==3,'prepare uefi01 VERIFIED_ISO_RECEIPT_SHA INDEPENDENT_ISO_RECEIPT_SHA')
        m.available(l.PORTS[l.mode(rest[0])])
        return l.prepare(*rest)
    if op=='start':return start(*rest)
    if op=='peek':return peek(*rest)
    if op=='relaunch':return relaunch(*rest)
    if op=='verify':return replay(*rest)
    if op=='_supervise':
        run,receipt=rest
        try:supervise(run,receipt)
        except BaseException as exc:
            ev=l.folder(run)
            if (ev/'launch.json').is_file()and l.digest(ev/'launch.json')==receipt and not (ev/'error.json').exists()and not (ev/'results.json').exists():
                l.save(ev/'error.json',dict(utc=l.now(),error=str(exc)[:500],launch=receipt,requiresReview=True))
            raise
        return {'ended':run}
    run,*values=rest
    return post(run,'power'if op=='stop'else op,values)
if __name__=='__main__':
    need(__debug__ and sys.flags.isolated and sys.dont_write_bytecode and Path.cwd()==l.ROOT and HERE==l.HERE,
        'use python -I -B -X utf8 from E:/s2c/S2C_R4')
    data=main(sys.argv[1:])
    print(json.dumps(data,ensure_ascii=False,indent=2))
    if data.get('ok')is False:sys.exit(2)

