"""Explicit two-stage private build. Never import n_patch, n_feedback or their execution state."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from plan import *
import compare,shutil

PLAN_PIN='c8a9861779f543bf9ceb038edc9bd391943a549121a3acb7087544c512ef11d2'
WIM_NAME='install.wim';ESD_NAME='install.esd'
def scripts():
    return {name:sha(small(D/name)) for name in ('source_inputs.py','plan.py','compare.py','recompose.py')}
def folder(label):
    check(re.fullmatch(r'clean[0-9]{2}',label) is not None,'expected cleanNN')
    direct(D,True);return D/label
def create(p):
    check(p.is_relative_to(D) and p==p.resolve() and not p.exists(),'fresh private output '+str(p))
    direct(p.parent,True);p.mkdir();direct(p,True)
def checked_pin(v):
    check(isinstance(v,str)and re.fullmatch('[0-9a-f]{64}',v),'expected SHA-256')
    return v
def checked_plan(pin,hash_plan):
    check(pin==FEEDBACK_PIN and hash_plan==PLAN_PIN,'N5 checks only')
    file=D/('complete-'+pin[:12]+'.json')
    report=jsonread(file,hash_plan)
    check(report['stage']=='complete'and report['feedbackPin']==pin and report['commands']==430 and
          report['original']['path']==str(SOURCE) and report['original']['sha256']==SOURCE_SHA and
          report['winre']['path']==str(WR)and report['winre']['sha256']==WR_SHA,'complete plan')
    return report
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
            env=environment(out),creationflags=subprocess.CREATE_NO_WINDOW)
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
    check(1<=threads<=4,'export threads')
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
    stream_proofs(out,img,report)
    final=digest(img);after=direct(img)
    check(os.path.samestat(before,after)and before.st_mtime_ns==after.st_mtime_ns and before.st_size==after.st_size,'result changed during checks')
    check(final['sha256']not in (BASE_SHA,SOURCE_SHA,WR_SHA),'result must be distinct')
    return {'image':str(img),'imageSha256':final['sha256'],'bytes':final['bytes'],'inventorySha256':pin,
        'proof':sha(small(out/'preservation.json')),'readback':sha(small(out/'readback.json')),'setupXml':sha(small(out/'setup.xml'))}
def wim(label,pin,report_hash):
    base=folder(label)
    check(not base.exists(),'new run label required')
    recipe=scripts();expected=checked_plan(pin,report_hash)
    inspect_contract();receipt=read_receipt(pin);guard=module(GUARD)
    with hold_sources(receipt,guard):
        observed,batch=project(pin)
        check(observed==expected and observed['batch']==sha(batch),'input drift since read-only plan')
        check(shutil.disk_usage(D).free>3*expected['original']['bytes']+2*1024**3,'room for private rebuild')
        create(base);out=base/'wim';create(out)
        put(out/'changes.wim.txt',batch)
        put(out/'complete.json',encode(observed))
        put(out/'autounattend.xml',small(ANS/'autounattend.xml',EXTERNAL))
        put(out/'unattend.xml',small(ANS/'unattend.xml',INTERNAL))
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
        live,entries=audit_files(pairs,receipt)
        check(live==observed['inputs'] and entries==observed['inserted'] and scripts()==recipe and code()==observed['sources']and
              read_receipt(pin)==receipt,'post-integration drift')
    proof=verify(out,image,observed)
    check(proof['imageSha256']!=receipt['sha256']and scripts()==recipe and
         sha(small(out/'changes.wim.txt'))==sha(batch)and sha(small(out/'complete.json'))==report_hash,'independent result record')
    result=proof|dict(created=instant(),mode='single clean client rebuild',scripts=recipe,source=SOURCE_SHA,winre=WR_SHA,
        feedbackReceipt=pin,plan=report_hash,commands=430,batch=sha(batch),guard=cab_proof,guardFile=cab_receipt.name,
        acceptance='Independent QA required before publication')
    put(out/'verified.json',encode(result))
    print('clean WIM',proof['imageSha256'],'verified.json',sha(encode(result)),flush=True)
def esd(label,wim_proof,threads):
    base=folder(label);wdir=base/'wim';out=base/'esd'
    direct(wdir,True);check(not out.exists(),'fresh ESD destination')
    rec=jsonread(wdir/'verified.json',checked_pin(wim_proof))
    recipe=scripts();img=wdir/WIM_NAME
    check(rec['plan']==PLAN_PIN and rec['batch']==BATCH_PIN and rec['feedbackReceipt']==FEEDBACK_PIN and
          rec['source']==SOURCE_SHA and rec['image']==str(img) and rec['scripts']==recipe and rec['commands']==430 and
          rec['mode']=='single clean client rebuild'and rec['winre']==WR_SHA and
          sha(small(wdir/'changes.wim.txt'))==rec['batch']and sha(small(wdir/'wim-inventory.jsonl.gz'))==rec['inventorySha256'] and
          sha(small(wdir/'preservation.json'))==rec['proof']and sha(small(wdir/'readback.json'))==rec['readback'],'clean WIM proof')
    report=jsonread(wdir/'complete.json',rec['plan'])
    check(report['stage']=='complete'and report['feedbackPin']==rec['feedbackReceipt']and report['batch']==rec['batch'],'plan chain')
    inspect_contract();guard=module(GUARD);guard.AUDIT=wdir/'cab-guard'
    check(guard.verify_receipt(guard.AUDIT/rec['guardFile'])==rec['guard'],'CAB receipt')
    cmd=export_command(out,threads)
    with ExitStack()as locks:
        guard.handle(locks,img,False)
        check(digest(img)['sha256']==rec['imageSha256'] and direct(img).st_size==rec['bytes'],'only clean WIM accepted')
        check(shutil.disk_usage(D).free>rec['bytes']+2*1024**3,'room for export')
        create(out);command(out,'solid',cmd)
        dest=out/ESD_NAME
        check(0<direct(dest).st_size<rec['bytes']and not img.samefile(dest),'compressed standalone result')
        proof=verify(out,dest,report)
        parity=compare.identical(wdir/'wim-inventory.jsonl.gz',rec['inventorySha256'],out/'wim-inventory.jsonl.gz',proof['inventorySha256'])
        check(scripts()==recipe and digest(img)['sha256']==rec['imageSha256'],'unchanged source')
    result=proof|dict(created=instant(),mode='new solid LZMS:100 64M export',scripts=recipe,source=rec['imageSha256'],
        cleanWimReceipt=wim_proof,feedbackReceipt=rec['feedbackReceipt'],plan=rec['plan'],parity=parity,
        acceptance='Independent QA required before publication')
    put(out/'verified.json',encode(result))
    print('clean ESD',proof['imageSha256'],'verified.json',sha(encode(result)),flush=True)
if __name__=='__main__':
    check(len(sys.argv)==5,'wim cleanNN FEEDBACK_SHA PLAN_SHA | esd cleanNN WIM_RECEIPT_SHA THREADS')
    _,op,label,a,b=sys.argv
    if op=='wim':wim(label,a,b)
    elif op=='esd':esd(label,a,int(b))
    else:raise ValueError('unknown operation')

