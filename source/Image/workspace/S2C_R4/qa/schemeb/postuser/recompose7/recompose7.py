"""N7 pure composition, new WIM from the reference and optional solid ESD."""
from pathlib import Path
import sys,shutil
sys.path.insert(0,str(Path(__file__).resolve().parent))
from plan7 import *
import compare7 as compare
BATCH7='8f40369103336a7492dafc96f04dffe093a6090b33df1f4b33ccbca8a764ed2b'
WIM_NAME='install.wim';ESD_NAME='install.esd'
def scripts():
    return {name:sha(small(D/name)) for name in ('source_inputs7.py','plan7.py','compare7.py','recompose7.py')}
def folder(label):
    check(re.fullmatch(r'clean[0-9]{2}',label) is not None,'expected cleanNN')
    direct(D,True);return D/label
def create(p):
    check(p.is_relative_to(D) and p==p.resolve() and not p.exists(),'fresh private output '+str(p))
    direct(p.parent,True);p.mkdir();direct(p,True)
def source_set(receipt):
    pairs,ready=inventory_paths()
    return files(selected(pairs,receipt))
@contextmanager
def hold_sources(receipt,guard):
    # Only the 415 CAB handles belong to the dedicated guarded session.
    # Open all other files for reading without sharing writes or deletion.
    sources,dirs=source_set(receipt)
    paths=[p for p in sources.values()if p.parent!=CAB]+[WR,SOURCE,TOOL,DLL]
    check(len(paths)==42 and len(set(paths))==42 and len(dirs)==5,'non-CAB set')
    with ExitStack()as stack:
        handles=[]
        for p in [*dirs.values(),*paths]:
            isdir=p in dirs.values()
            before=direct(p,isdir)
            handle=guard.handle(stack,p,isdir)
            data=wf.GetFileInformationByHandle(handle)
            check(wf.GetFinalPathNameByHandle(handle,0).casefold()==('\\\\?\\'+str(p)).casefold()and
                  (data[8]<<32|data[9])==before.st_ino and data[0]==before.st_file_attributes and
                  (isdir or (data[7]==1 and (data[5]<<32|data[6])==before.st_size)),'handle differs '+str(p))
            handles.append((p,handle,before))
        yield
        for p,handle,st in handles:
            after=direct(p,stat.S_ISDIR(st.st_mode))
            check(os.path.samestat(st,after)and (st.st_size,st.st_mtime_ns,st.st_file_attributes)==
              (after.st_size,after.st_mtime_ns,after.st_file_attributes),'source changed '+str(p))
def environment(out):
    return dict(os.environ,TEMP=str(out),TMP=str(out),TMPDIR=str(out))
def command(out,step,argv,stdin=None,capture=False):
    direct(out,True);check(out.is_relative_to(D)and re.fullmatch('[a-z0-9_-]+',step),'private logs')
    for path in (TOOL,DLL):small(path,PINS[path])
    args=[str(TOOL),*map(str,argv)]
    check(argv[0] in ('info','verify','update','export'),'command type')
    if argv[0]=='update':
        check(argv[1]==out/WIM_NAME and out.name=='wim'and len(stdin.splitlines())==430 and '--rebuild'in argv and
           '--no-acls'not in argv and '--strict-acls'not in argv and argv[2]==1,'one scoped update')
    if argv[0]=='export':
        check(argv[1]==out.parent/'wim'/WIM_NAME and argv[3]==out/ESD_NAME and not argv[3].exists()and out.name=='esd','fresh ESD only')
    if argv[0]=='info'and not capture:check(argv[1]==out/WIM_NAME and out.name=='wim','identity on own private WIM only')
    check(argv[1] in (WR,out/WIM_NAME,out/ESD_NAME,out.parent/'wim'/WIM_NAME),'read only declared inputs')
    direct(argv[1])
    print(instant(),step,flush=True)
    log=out/(step+'.log')
    with log.open('xb')as f:
        cp=subprocess.run(args,input=stdin,stdout=subprocess.PIPE if capture else f,stderr=f,cwd=out,
            env=environment(out),creationflags=subprocess.CREATE_NO_WINDOW|subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    put(out/(step+'.command.json'),encode({'command':args,'exit':cp.returncode,'batchSha256':sha(stdin)if stdin else None,'utc':instant()}))
    check(cp.returncode==0,'command failed '+step+', see '+str(log))
    return cp.stdout
def identity(out,img,recovery=False):
    stage='recovery' if recovery else 'setup'
    raw=command(out,stage+'_info',['info',img,'--xml'],capture=True)
    root=ET.fromstring(raw);image,=root.findall('IMAGE');win=image.find('WINDOWS')
    check(image.get('INDEX')=='1'and win.findtext('VERSION/BUILD')=='29716'and win.findtext('VERSION/SPBUILD')=='1001'
        and win.findtext('ARCH')=='9'and win.findtext('LANGUAGES/DEFAULT')=='zh-CN','29716.1001 zh-CN x64')
    if recovery:check(win.findtext('EDITIONID')=='WindowsPE','WinRE edition')
    else:
        check(win.findtext('EDITIONID')=='IoTEnterprise'and win.findtext('INSTALLATIONTYPE')=='Client'and
            [n.text for n in win.findall('LANGUAGES/LANGUAGE')]==['zh-CN'] and image.findtext('FLAGS')=='IoTEnterprise'and
            all(image.findtext(k)=='Windows 11 IoT Enterprise'for k in ('NAME','DISPLAYNAME','DISPLAYDESCRIPTION'))and
            image.findtext('DESCRIPTION')=='S2C 29716.1001 zh-CN','setup properties')
    put(out/(stage+'.xml'),raw)
def update_command(out):
    return ['update',out/WIM_NAME,1,'--rebuild','--threads=3','--check']
def export_command(out,threads):
    check(1<=threads<=8,'export threads')
    return ['export',out.parent/'wim'/WIM_NAME,1,out/ESD_NAME,'--solid','--solid-compress=LZMS:100',
            '--solid-chunk-size=64M','--recompress','--check','--threads='+str(threads)]
def stream_proofs(out,img,report):
    # Stream critical bytes directly to the digest without writing hives to disk.
    expected={k:report['inserted'][k] for k in (SHELL,M,U,SYS,ANSWER,'/Windows/System32/Taskmgr.exe','/Windows/SysWOW64/Taskmgr.exe','/Windows/SysWOW64/explorer.exe','/Windows/System32/rex-ext-host.exe')}
    expected[WINRE]=dict(sha256=WR_SHA,bytes=725196749)
    records={}
    with (out/'readback.log').open('xb')as log:
        for name,ref in expected.items():
            h=hashlib.sha256();size=0
            args=[str(TOOL),'extract',str(img),'1',name,'--to-stdout']
            with subprocess.Popen(args,stdout=subprocess.PIPE,stderr=log,cwd=out,env=environment(out),creationflags=subprocess.CREATE_NO_WINDOW)as p:
                while b:=p.stdout.read(4<<20):h.update(b);size+=len(b)
                check(p.wait()==0 and size==ref['bytes'] and h.hexdigest()==ref['sha256'],'SHA-256 readback '+name)
            records[name]=dict(sha256=h.hexdigest(),bytes=size)
    put(out/'readback.json',encode(records));return records
def verify(out,img,report):
    check(img.parent==out and img.name in (WIM_NAME,ESD_NAME),'output identity')
    before=direct(img);command(out,'verify',['verify',img]);identity(out,img)
    header=command(out,'header',['info',img],capture=True);put(out/'header.txt',header)
    if img.name==ESD_NAME:check(re.search(rb'(?im)^Compression\s*:\s*LZMS\b',header),'LZMS compression')
    print(instant(),'verify streams, attributes, ACL and hard-link membership',flush=True)
    inv,pin=compare.snapshot(img,out)
    proof=compare.inspect_result(report,inv,pin)
    put(out/'preservation.json',encode(proof))
    equality=compare.against_clean01(inv,pin,report,proof)
    put(out/'clean01-parity.json',encode(equality))
    stream_proofs(out,img,report)
    final=digest(img);after=direct(img)
    check(os.path.samestat(before,after)and before.st_mtime_ns==after.st_mtime_ns and before.st_size==after.st_size,'result changed during checks')
    check(final['sha256']not in (BASE_SHA,SOURCE_SHA,WR_SHA,N5SHA,N6SHA),'result must be distinct')
    return {'clean01Parity':sha(encode(equality)),'image':str(img),'imageSha256':final['sha256'],'bytes':final['bytes'],'inventorySha256':pin,
        'proof':sha(small(out/'preservation.json')),'readback':sha(small(out/'readback.json')),'setupXml':sha(small(out/'setup.xml'))}
def validate_updates(wdir,batch):
    command_files=list(wdir.glob('*.command.json'))
    updates=[file for file in command_files if jsonread(file)['command'][1]=='update']
    meta=jsonread(wdir/'single_batch.command.json')
    check(updates==[wdir/'single_batch.command.json'] and meta['exit']==0 and
          meta['command']==[str(TOOL),*map(str,update_command(wdir))] and
          meta['batchSha256']==sha(batch)==BATCH7 and len(batch.splitlines())==430,'one exact update')
    for n in ('verify_recovery','recovery_info','identity','verify','setup_info','header'):
        check(jsonread(wdir/(n+'.command.json'))['exit']==0,'operation '+n)
    return {p.name:sha(small(p))for p in command_files}
def check_streams(wdir,report):
    current=jsonread(wdir/'readback.json')
    baseline=jsonread(N6W/'readback.json',n6_ref()['readback'])
    check(len(current)==10 and current.keys()==baseline.keys() and
          {k for k in current if current[k]!=baseline[k]}=={SHELL}and
          current[SHELL]==dict(bytes=report['desktop']['bytes'],sha256=report['desktop']['exe']) and
          current[ANSWER]==dict(bytes=report['pair']['internalBytes'],sha256=report['pair']['internal']),
          'only desktop executable changed in SHA-256 readback')
def wim(label,inside,outside,buildpin):
    check(desk7(checked_pin(buildpin))["exe"]!=N6EXE,"N7 signed-off build identity")
    base=folder(label)
    check(not base.exists(),'new run label required')
    pin=FEEDBACK_PIN
    recipe=scripts();n6_ref()
    print(instant(),'N7 signed inputs and clean01 references',flush=True)
    pair=pair6(inside,outside)
    inspect_contract();receipt=read_receipt(pin);guard=module(GUARD)
    stage6(pair)
    print(instant(),'audit and lock original client, recovery and sources',flush=True)
    with hold_sources(receipt,guard):
        observed,batch=project(receipt,pair)
        report_hash=sha(encode(observed))
        check(observed["desktopPin"]==buildpin,"build binding")
        check(len(batch.splitlines())==430 and sha(batch)==BATCH7,'one N7 transaction')
        check(shutil.disk_usage(D).free>3*observed['original']['bytes']+2*1024**3,'room for private rebuild')
        create(base);out=base/'wim';create(out)
        put(out/'changes.wim.txt',batch)
        put(out/'complete.json',encode(observed))
        put(out/'autounattend.xml',small(N6EXT,outside))
        put(out/'unattend.xml',small(N6INT,inside))
        put(out/'answer-source.json',small(N6A/'source.json',N6_SOURCE))
        command(out,'verify_recovery',['verify',WR]);identity(out,WR,True)
        image=out/WIM_NAME
        h=hashlib.sha256()
        with SOURCE.open('rb')as src,image.open('xb')as dest:
            check(os.path.samestat(os.fstat(src.fileno()),direct(SOURCE)),'original file handle')
            while buf:=src.read(8<<20):
                h.update(buf);check(dest.write(buf)==len(buf),'private copy')
            dest.flush();os.fsync(dest.fileno())
        check(h.hexdigest()==SOURCE_SHA and direct(image).st_size==5188719471 and not image.samefile(SOURCE) and
              digest(image)['sha256']==SOURCE_SHA,'raw client copy verification')
        command(out,'identity',['info',image,1,'--image-property=FLAGS=IoTEnterprise','--image-property=DISPLAYNAME=Windows 11 IoT Enterprise',
             '--image-property=DISPLAYDESCRIPTION=Windows 11 IoT Enterprise','--image-property=DESCRIPTION=S2C 29716.1001 zh-CN'])
        check(scripts()==recipe and read_receipt(pin)==receipt and code()==observed['sources'],'unchanged inputs')
        # Keep the original 415-file lock, directory watch and receipt checks.
        # Only redirect the audit directory on this private module instance.
        guard.AUDIT=out/'cab-guard'
        with guard.reusable()as held:
            check(held==CAB,'locked CAB sources')
            command(out,'single_batch',update_command(out),batch)
        cab_receipt,=guard.AUDIT.glob('run-*.json')
        cab_proof=guard.verify_receipt(cab_receipt)
        pairs,_=inventory_paths()
        live,entries=audit_files(pairs,receipt,pair)
        check(live==observed['inputs'] and entries==observed['inserted'] and scripts()==recipe and code()==observed['sources']and
              read_receipt(pin)==receipt,'post-integration drift')
    proof=verify(out,image,observed)
    check_streams(out,observed)
    operations=validate_updates(out,batch)
    check(pair==pair6(inside,outside),'answer inputs changed')
    check(proof['imageSha256']!=receipt['sha256']and scripts()==recipe and
         sha(small(out/'changes.wim.txt'))==sha(batch)and sha(small(out/'complete.json'))==report_hash,'independent result record')
    result=proof|dict(created=instant(),mode='N7 single clean client rebuild',pair=pair,comparison=N6PIN,desktopPin=buildpin,operations=operations,scripts=recipe,source=SOURCE_SHA,winre=WR_SHA,
        feedbackReceipt=pin,plan=report_hash,commands=430,batch=sha(batch),guard=cab_proof,guardFile=cab_receipt.name,
        acceptance=PENDING,publishable=False)
    put(out/'verified.json',encode(result))
    print('clean WIM',proof['imageSha256'],'verified.json',sha(encode(result)),flush=True)
def metadata7(label,pin):
    base=folder(label);wdir=base/'wim'
    rec=jsonread(wdir/'verified.json',checked_pin(pin))
    pair=pair6(N6_IN,N6_OUT);recipe=scripts()
    check(rec['source']==SOURCE_SHA and rec['winre']==WR_SHA and rec['pair']==pair and rec['scripts']==recipe and
          rec['comparison']==N6PIN and rec['commands']==430 and rec['batch']==BATCH7 and
          rec['feedbackReceipt']==FEEDBACK_PIN and rec['image']==str(wdir/WIM_NAME) and rec['imageSha256']not in
          (N5SHA,N6SHA,SOURCE_SHA,BASE_SHA,WR_SHA)and rec['mode']=='N7 single clean client rebuild'and
          rec['publishable']is False and rec['acceptance']==PENDING,'N7 image receipt')
    for name,key in [('setup.xml','setupXml'),('preservation.json','proof'),('readback.json','readback'),
                     ('wim-inventory.jsonl.gz','inventorySha256'),('clean01-parity.json','clean01Parity')]:
        small(wdir/name,rec[key])
    for name,h in [('unattend.xml',N6_IN),('autounattend.xml',N6_OUT),('answer-source.json',N6_SOURCE)]:
        small(wdir/name,h)
    report=jsonread(wdir/'complete.json',checked_pin(rec['plan']))
    batch=small(wdir/'changes.wim.txt',BATCH7)
    check(rec['operations']==validate_updates(wdir,batch),'operation pins')
    exact_plan(report,batch,pair);check_streams(wdir,report)
    check(rec['desktopPin']==report['desktopPin'] and report['desktop']==desk7(rec['desktopPin']),'N7 executable origin')
    check(report['sources']==code()and sha(encode(report))==rec['plan'],'source consistency')
    inspect_contract();guard=module(GUARD);guard.AUDIT=wdir/'cab-guard'
    check(guard.verify_receipt(guard.AUDIT/rec['guardFile'])==rec['guard'],'CAB receipt')
    return rec,report,guard
def esd(label,wim_proof,threads):
    base=folder(label);wdir=base/'wim';out=base/'esd'
    direct(wdir,True);check(not out.exists(),'fresh ESD destination')
    rec,report,guard=metadata7(label,wim_proof)
    recipe=scripts();img=wdir/WIM_NAME
    cmd=export_command(out,threads)
    with ExitStack()as locks:
        guard.handle(locks,img,False)
        check(digest(img)['sha256']==rec['imageSha256'] and direct(img).st_size==rec['bytes'],'only clean WIM accepted')
        check(shutil.disk_usage(D).free>rec['bytes']+2*1024**3,'room for export')
        create(out);command(out,'solid',cmd)
        dest=out/ESD_NAME
        check(0<direct(dest).st_size<rec['bytes']and not img.samefile(dest),'compressed standalone result')
        proof=verify(out,dest,report);check_streams(out,report)
        parity=compare.identical(wdir/'wim-inventory.jsonl.gz',rec['inventorySha256'],out/'wim-inventory.jsonl.gz',proof['inventorySha256'])
        check(scripts()==recipe and digest(img)['sha256']==rec['imageSha256'],'unchanged source')
    result=proof|dict(created=instant(),mode='new solid LZMS:100 64M export',scripts=recipe,source=rec['imageSha256'],
        cleanWimReceipt=wim_proof,feedbackReceipt=rec['feedbackReceipt'],plan=rec['plan'],parity=parity,
        pair=rec['pair'],comparison=N6PIN,desktopPin=rec['desktopPin'],acceptance=PENDING,publishable=False)
    put(out/'verified.json',encode(result))
    print('clean ESD',proof['imageSha256'],'verified.json',sha(encode(result)),flush=True)
if __name__=='__main__':
    if sys.argv[1]=='wim':
        _,op,label,a,b,p=sys.argv
        wim(label,a,b,p)
    elif sys.argv[1]=='esd':
        _,op,label,a,b=sys.argv
        esd(label,a,int(b))
    else:raise ValueError('unknown operation')
