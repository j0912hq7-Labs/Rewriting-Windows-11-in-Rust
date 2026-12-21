"""Exercise 19 driver packages and offline-only switches on isolated, disposable copies. No commit."""
from pathlib import Path
import sys,uuid
sys.path.insert(0,str(Path(__file__).resolve().parent))
from stage import *
import stockpe2 as pe
def body():
    plan=j(V/'features/features.json','6ee41b7c3ca83917337c784bd2ca78cd7ba5a6f9e9ef8414c151f0548d7db997')
    core=[x['name']for x in plan['items'] if x['suite']=='base' and x['base']=='Enabled']
    drivers=[(f'D{i:02}',n)for i,n in enumerate(sorted(BASIS['details']),1)]
    ok(len(drivers)==19 and len(core)==23 and all(re.fullmatch('[A-Za-z0-9._-]+',n)for n in core+[n for _,n in drivers]),'fixed tests')
    original=read(V/'server/service2.cmd.txt','14ddb0e3dfc542b9e31455a4ccc5f6a347bf16bcba83d7edccbaff922740fd24').decode('ascii').replace('\r\n','\n')
    prep=original[:original.index('echo Mount dedicated image')].replace('S2C8-OFFLINE-31E50CFD58',MEDIA).replace('S2C8STOCK','S2C8LAB').replace(r'\sv3.wim',r'\TEST.WIM').replace(r'\Apps\list.txt',r'\Inbox\D01\c_midi.inf').replace('SV3MEDIA.TXT','QAID.TXT').replace('SVPART.TXT','LABPART.TXT')
    s=[prep,r'''call :mount DRIVER || goto fail
%OFF% /Get-Drivers /All /Format:Table /LogPath:R:\logs\start.log >R:\logs\start.txt 2>&1
if errorlevel 1 goto fail
%OFF% /Get-Features /Format:Table /LogPath:R:\logs\features.log >R:\logs\features.txt 2>&1
if errorlevel 1 goto fail''']
    for key,n in drivers:s.append('call :driver '+key+' '+n)
    s.append(r'''%OFF% /Get-Drivers /All /Format:Table /LogPath:R:\logs\finish.log >R:\logs\finish.txt 2>&1
if errorlevel 1 goto fail
call :discard DRIVER || goto fail''')
    for k,n in enumerate(core,1):
        s.append(f'call :test C{k:02d} {n} || goto fail')
    s.append(r'''echo All attempts completed %date% %time% >>R:\logs\audit.txt
echo All attempts completed >COM1
wpeutil shutdown
exit /b 0

:driver
echo %1 %2 at %time% >COM1
%OFF% /Add-Driver /Driver:%DVD%\Inbox\%1\%2 /LogPath:R:\logs\%1.log >R:\logs\%1.txt 2>&1
set "rc=%errorlevel%"
echo %1 %2 %rc% >>R:\logs\audit.txt
exit /b 0

:mount
echo Mount %1 %time% >COM1
%D% /Mount-Image /ImageFile:R:\TEST.WIM /Index:1 /MountDir:R:\mount /LogPath:R:\logs\%1mount.log >R:\logs\%1mount.txt 2>&1
if errorlevel 1 exit /b 61
set "OFF=%D% /Image:R:\mount"
%OFF% /Get-CurrentEdition /LogPath:R:\logs\%1edition.log >R:\logs\%1edition.txt 2>&1
if errorlevel 1 exit /b 62
find "IoTEnterprise" R:\logs\%1edition.txt >nul || exit /b 63
find "10.0.29716.1001" R:\logs\%1edition.txt >nul || exit /b 64
exit /b 0

:discard
%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\%1discard.log >R:\logs\%1discard.txt 2>&1
if errorlevel 1 exit /b 65
echo Discarded %1 at %time% >>R:\logs\audit.txt
exit /b 0

:test
call :mount %1 || exit /b 70
echo %1 %2 %time% >COM1
%OFF% /Get-FeatureInfo /FeatureName:%2 /LogPath:R:\logs\%1old.log >R:\logs\%1old.txt 2>&1
if errorlevel 1 exit /b 71
find "State : Enabled" R:\logs\%1old.txt >nul || exit /b 72
%OFF% /Disable-Feature /FeatureName:%2 /NoRestart /LogPath:R:\logs\%1off.log >R:\logs\%1off.txt 2>&1
set "rc=%errorlevel%"
echo %1 %2 off %rc% >>R:\logs\audit.txt
%OFF% /Get-FeatureInfo /FeatureName:%2 /LogPath:R:\logs\%1middle.log >R:\logs\%1middle.txt 2>&1
set "rc=%errorlevel%"
echo %1 %2 middle %rc% >>R:\logs\audit.txt
%OFF% /Enable-Feature /FeatureName:%2 /All /LimitAccess /NoRestart /LogPath:R:\logs\%1on.log >R:\logs\%1on.txt 2>&1
set "rc=%errorlevel%"
echo %1 %2 on %rc% >>R:\logs\audit.txt
%OFF% /Get-FeatureInfo /FeatureName:%2 /LogPath:R:\logs\%1final.log >R:\logs\%1final.txt 2>&1
set "rc=%errorlevel%"
echo %1 %2 final %rc% >>R:\logs\audit.txt
call :discard %1 || exit /b 73
exit /b 0

:fail
if exist R:\logs\ echo Refused %date% %time% >>R:\logs\audit.txt
echo Checking failed %time% >COM1
wpeutil shutdown
exit /b 1''')
    batch='\n'.join(s)+'\n'
    ok('/forceunsigned'not in batch.lower()and '/remove'not in batch.lower()and '/commit'not in batch.lower()and '/online'not in batch.lower()and '/discard 'in batch.lower()and 'find /i "'+MEDIA+'"'in batch and batch.count('call :driver D')==19 and batch.count('call :test C')==23,'scope')
    return batch,dict(core=core,drivers=drivers)
def create(pin):
    receipt=j(SET/'source.json',pin)
    ok(receipt['script']==h(HERE/'stage.py') and receipt['wim']==WP and receipt['origin']==SOURCE,'binding')
    osc=pe.osc
    ok(h(osc)=='f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76','oscdimg')
    pe.SET=SET;pe.WORK=WORK
    src=TREE/'sources/boot.wim'
    ok(h(src)==SETUP['sources/boot.wim']and h(TREE/'QAID.TXT')==receipt['files']['QAID.TXT'],'stock inputs')
    batch,items=body()
    parts=['select disk 0','create partition primary align=1024','format fs=ntfs quick label=S2C8LAB','assign letter=R','exit']
    setup={'winpeshl.ini':'[LaunchApps]\n%SYSTEMROOT%\\System32\\cmd.exe, /d /c X:\\Windows\\System32\\LAB.CMD\n','LABPART.TXT':'\n'.join(parts)+'\n','LAB.CMD':batch}
    args=[];temp=mkdir(SET/'src')
    for k,v in setup.items():
        f=temp/k;write(f,v.replace('\n','\r\n'));args.append(f'add --no-acls "{f}" "/Windows/System32/{k}"')
    write(SET/'tests.json',items)
    pe.run('pe',tool(),['update',src,2,'--rebuild','--check','--threads=3'],('\r\n'.join(args)+'\r\n').encode('ascii'))
    for k in setup:ok(ln.call('extract',src,2,'/Windows/System32/'+k,'--to-stdout')==read(temp/k),'inside '+k)
    files=receipt['files']|{'sources/boot.wim':h(src)}
    ok(set(files)=={f.relative_to(TREE).as_posix()for f in TREE.rglob('*')if f.is_file()},'PE file list')
    for k,val in files.items():ok(h(TREE/k)==val,'stage '+k)
    img=WORK/'lab.iso';outcheck(img)
    pe.run('buildiso',osc,['-m','-o','-u2','-udfver102','-lS2CDRIVERQA','-bootdata:1#pEF,e,b'+str(TREE/'efi/microsoft/boot/efisys_noprompt.bin'),TREE,img])
    proof=write(SET/'media.json',dict(utc=utc(),image=str(img),sha256=h(img),bytes=img.stat().st_size,source=pin,files=files,allInputs=WIM8['imageSha256'],helper=h(Path(__file__)),guest=MEDIA,tests=h(SET/'tests.json'),cmd=h(temp/'LAB.CMD'),testOnly=True))
    print(utc(),proof,flush=True)
if __name__=='__main__':create(*sys.argv[1:])
