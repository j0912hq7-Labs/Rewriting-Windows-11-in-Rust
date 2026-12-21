"""Native WinPE readback of all differences, signature log collection, independent feature trials.
Immutable original, new ISO, no online command, no persistent drive. Every mounted image is discarded.
"""
import sys,shutil,re,uuid
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from validate import *
HERE8=HERE
DRV=V/'drivers'
sys.path.insert(0,str(DRV))
import pe_media as pm
from pe_media import pe,old,place
CHECK='d7341bd52bb3ca7ba542c9ddcabaced2d6519ced0d6be0edf23e98c3dcad7d68'
WIM8=j(STAGE/'validated.json',CHECK)
ok(WIM8['sha256']==ARCHIVE and WIM8['script']==h(HERE/'validate.py')and WIM8['image']==str(IMAGE)and h(DRV/'pe_media.py')=='2ea7b42f01589af2c87ce36ac24736fa0040c74834d259543bee43275ef721a7','validated input')
SET=HERE/'inbox01'
WORK=D/'inbox01'
TREE=WORK/'tree'
MEDIA='S2C8-WHQL-9831AF36C6'
LOG=SET/'media.json'
SRC='159543c80fb13df55982eefff247086e621b71721c55c251c292165582887d3a'
def body():
    original,items=pm.body()
    olditems=j(pm.SET/'tests.json','eb23280b4075d7923247fddf673883584915169c7592e28071aa6683067464b0')
    ok(json.loads(json.dumps(items))==olditems,'previous procedure')
    batch=original.replace(pm.MEDIA,MEDIA)
    bind=j(DRV/'supplement.json','6459f7141f3cd87610557923f60da4cdfebe8615f9640e6d6b42c69ca0b8ff5f')
    alias={v['original']:k for k,v in bind['aliases'].items()}
    names=[alias.get(n,n)for n in sorted(pm.BASIS['inherited'])]+['netvwifibus.inf','bth.inf','hidi2c.inf','hidspi.inf','basicdisplay.inf','display.inf','uaspstor.inf','usbvideo.inf','stornvme.inf','wdma_usb.inf','disk.inf','mdmnokia.inf','mdmirmdm.inf','msdri.inf']
    ok(all(re.fullmatch('[a-z0-9_.-]+.inf',n)for n in names)and len(set(names))==48,'bound names')
    items['inherited']=names
    before=['call :query K%02d %s'%(i,n)for i,n in enumerate(names,1)]
    after=['call :query Q%02d oem%d.inf'%(i,i+1)for i in range(1,20)]
    def capture(phase):
        return '\n'.join([rf'if exist {dir}\setupapi.{n}.log copy /b {dir}\setupapi.{n}.log R:\logs\{phase}-{tag}-{n}.log >nul'for dir,tag in [(r'R:\mount\Windows\INF','image'),(r'X:\Windows\INF','PE')]for n in ['offline','dev','app']])
    batch=batch.replace('call :driver D01','\n'.join(before)+'\n'+capture('before')+'\ncall :driver D01')
    batch=batch.replace('call :discard DRIVER','\n'.join(after)+'\n'+capture('after')+'\ncall :discard DRIVER')
    batch=batch.replace('\n:driver\n',r'''
:query
echo %1 %2 at %time% >COM1
%OFF% /Get-DriverInfo /Driver:%2 /LogPath:R:\logs\%1.log >R:\logs\%1.txt 2>&1
set "rc=%errorlevel%"
echo %1 %2 %rc% >>R:\logs\audit.txt
exit /b 0

:driver
''')
    extra=['WirelessNetworking','SearchEngine-Client-Package']
    items['core']+=extra
    batch=batch.replace('call :test C01','\n'.join(['call :test C%02d %s || goto fail'%(i,n)for i,n in enumerate(extra,24)])+'\ncall :test C01')
    batch=batch.replace('call :discard %1 || exit /b 73',r'''if exist R:\mount\Windows\Logs\CBS\CBS.log copy /b R:\mount\Windows\Logs\CBS\CBS.log R:\logs\%1-cbs.log >nul
call :discard %1 || exit /b 73''')
    ok(batch.count('call :query ')==67 and batch.count('call :test C')==25 and batch.count('call :driver D')==19 and batch.count(MEDIA)==2 and not any(s in batch.lower() for s in ('/forceunsigned','/commit','/online','/remove','/add-package')),'readback only')
    return batch,items
def create():
    ok(shutil.disk_usage(D).free>44*2**30,'space')
    for p in (SET,WORK,TREE):
        if not p.exists():mkdir(p)
        real(p,True)
    ok(not LOG.exists(),'one test medium only')
    receipt=j(pm.SET/'source.json',SRC)
    osc=pe.osc
    ok(h(osc)=='f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76','master')
    files={}
    for k,pin in receipt['files'].items():
        src=pm.TREE/k
        if k=='QAID.TXT':
            if not(TREE/k).exists():write(TREE/k,MEDIA+'\r\n')
            ok(read(TREE/k)==(MEDIA+'\r\n').encode('ascii'),'identity')
            files[k]=h(TREE/k);continue
        if k=='TEST.WIM':src=IMAGE;pin=ARCHIVE
        if k=='sources/boot.wim':src=pm.ROOT8/'iso01/disc'/k
        dest=place(TREE,k)
        if not dest.exists():old.copy(dest,src,pin)
        ok(h(dest)==pin,'signed input copy '+k);files[k]=pin
    print(utc(),'inputs',len(files),flush=True)
    pe.SET=SET;pe.WORK=WORK
    src=TREE/'sources/boot.wim'
    batch,items=body()
    parts=['select disk 0','create partition primary align=1024','format fs=ntfs quick label=S2C8LAB','assign letter=R','exit']
    setup={'winpeshl.ini':'[LaunchApps]\n%SYSTEMROOT%\\System32\\cmd.exe, /d /c X:\\Windows\\System32\\LAB.CMD\n','LABPART.TXT':'\n'.join(parts)+'\n','LAB.CMD':batch}
    args=[];temp=mkdir(SET/'src')
    for k,v in setup.items():
        f=temp/k;write(f,v.replace('\n','\r\n'));args.append(f'add --no-acls "{f}" "/Windows/System32/{k}"')
    write(SET/'tests.json',items)
    pe.run('pe',tool(),['update',src,2,'--rebuild','--check','--threads=3'],('\r\n'.join(args)+'\r\n').encode('ascii'))
    for k in setup:ok(ln.call('extract',src,2,'/Windows/System32/'+k,'--to-stdout')==read(temp/k),'check '+k)
    files['sources/boot.wim']=h(src)
    ok(set(files)=={f.relative_to(TREE).as_posix()for f in TREE.rglob('*')if f.is_file()},'scope')
    img=WORK/'lab.iso';outcheck(img)
    guard=ln.audit.prior.module(ln.audit.prior.GUARD)
    with ExitStack()as stack:
        for k,val in files.items():
            guard.handle(stack,real(TREE/k),False)
            ok(h(TREE/k)==val,'media inputs')
        pe.run('buildiso',osc,['-m','-o','-u2','-udfver102','-lS2CDRIVERQA','-bootdata:1#pEF,e,b'+str(TREE/'efi/microsoft/boot/efisys_noprompt.bin'),TREE,img])
    proof=write(LOG,dict(utc=utc(),image=str(img),sha256=h(img),bytes=img.stat().st_size,source=SRC,files=files,allInputs=ARCHIVE,helper=h(Path(__file__)),guest=MEDIA,tests=h(SET/'tests.json'),cmd=h(temp/'LAB.CMD'),testOnly=True))
    print(utc(),proof,flush=True)
if __name__=='__main__':create()
