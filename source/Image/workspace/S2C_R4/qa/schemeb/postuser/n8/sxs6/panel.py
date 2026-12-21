"""Direct DISM tests in a blank, no-network WinPE VM. Discard each independent mount."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from data import *
PEID='S2C-F6TEST-513DB'
CODES={10:'ServerForNFS-Infrastructure',110:'HostGuardian',134:'Server-Shell',95:'Xps-Foundation-Xps-Viewer',117:'Sysmon',118:'Sysmon-Service',119:'Windows-Defender',135:'Server-Gui-Mgmt',115:'Server-Gui-Mgmt_onecore',114:'SearchEngine-Server-Package',129:'Printing-Client-Gui'}
TABLE=j(V/'features/features.json','6ee41b7c3ca83917337c784bd2ca78cd7ba5a6f9e9ef8414c151f0548d7db997')['items']
ok(all(TABLE[k-1]['name']==v for k,v in CODES.items()),'feature key')
def makecases():
    out={}
    def add(i,n,source='plain'):
        key='%s%d%03d'%({'plain':'P','ref':'W','ondemand':'F'}[source],i,n)
        op,reverse=('Disable','Enable') if n in (134,95,129,135) else ('Enable','Disable')
        if n==119:reverse='Discard'
        expect='Enabled' if op=='Disable'else('Removed' if n==119 else 'Disabled')
        out[key]=dict(index=i,name=CODES[n],first=op,second=reverse,expected=expect,source=source)
    for n in (134,10,110):
        for i in (1,2,4,5,3):add(i,n)
    for n in (134,10,110,95,119):add(5,n,'ref')
    for i in (1,2,5):add(i,95)
    for n in (117,118):add(5,n)
    return out
HEADER=r"""@echo off
setlocal EnableExtensions DisableDelayedExpansion
if /i not "%SystemDrive%"=="X:" exit /b 2
reg query HKLM\SYSTEM\CurrentControlSet\Control\MiniNT >nul 2>&1 || exit /b 3
wpeinit
echo PE START %time% >COM1
reg query "HKLM\HARDWARE\DESCRIPTION\System\BIOS" /v SystemProductName | find /i "__MODEL__" >nul || goto fail
if exist R:\ goto fail
set "DVD="
set "DATA="
set "MARK="
for %%V in (C D E F G H I J K L M N O P Q S T U V W Y Z) do if exist "%%V:\QA.WIM" if exist "%%V:\INDEX.ID" set "DVD=%%V:"
for %%V in (C D E F G H I J K L M N O P Q S T U V W Y Z) do if exist "%%V:\QAID.TXT" set /p MARK=<%%V:\QAID.TXT
if not "%MARK%"=="__MODEL__" goto fail
if not defined DVD goto fail
set /p DATA=<%DVD%\INDEX.ID
if not "%DATA%"=="__REF__" goto fail
echo READY %DVD% %time% >COM1
diskpart /s X:\Windows\System32\PART6.TXT
if errorlevel 1 goto fail
if not exist R:\ goto fail
vol R: | find "S2CF6LAB" >nul || goto fail
md R:\logs || goto fail
md R:\mount || goto fail
md R:\temp || goto fail
set "TMP=R:\temp"
set "TEMP=R:\temp"
set "D=dism.exe /English /ScratchDir:R:\temp /LogLevel:4"
set "OFF=%D% /Image:R:\mount"
set "A=R:\logs\audit.txt"
echo __MODEL__ %DATA% %DVD% %time% >%A%
copy /b %DVD%\QA.WIM R:\QA.WIM >R:\logs\copy.txt 2>&1 || goto fail
attrib -R R:\QA.WIM
echo COPIED %time% >COM1
"""
TAIL=r"""
echo COMPLETE %time% >>%A%
echo COMPLETE %time% >COM1
wpeutil shutdown
exit /b 0
:case
set "ID=%1"
set "INDEX=%2"
set "ITEM=%3"
set "FIRST=%4"
set "NEXT=%5"
set "EXPECT=%6"
set "KIND=%7"
set "LOG=R:\logs\%1"
echo %ID% %ITEM% START %time% >COM1
echo %ID% %INDEX% %ITEM% %KIND% %time% >>%A%
%D% /Mount-Image /ImageFile:R:\QA.WIM /Index:%INDEX% /MountDir:R:\mount /LogPath:%LOG%-mount.log >%LOG%-mount.txt 2>&1
if errorlevel 1 exit /b 50
%OFF% /Get-CurrentEdition /LogPath:%LOG%-edition.log >%LOG%-edition.txt 2>&1
if errorlevel 1 exit /b 51
find "10.0.29716.1001" %LOG%-edition.txt >nul || exit /b 52
if "%INDEX%"=="1" (find "ServerDatacenter" %LOG%-edition.txt >nul || exit /b 53) else (find "IoTEnterprise" %LOG%-edition.txt >nul || exit /b 54)
call :table initial || exit /b 55
%OFF% /Get-FeatureInfo /FeatureName:%ITEM% /LogPath:%LOG%-info.log >%LOG%-info.txt 2>&1
if errorlevel 1 goto absent
if "%EXPECT%"=="Removed" (find /i "State : Disabled with Payload Removed" %LOG%-info.txt >nul || goto absent) else (find /i "State : %EXPECT%" %LOG%-info.txt >nul || goto absent)
call :toggle %FIRST% change
call :table middle || exit /b 56
if "%NEXT%"=="Discard" goto discard
if not "%rc%"=="0" goto discard
call :toggle %NEXT% restore
call :table final || exit /b 57
goto discard
:absent
echo %ID% BASE-DIFFERENT %time% >>%A%
echo %ID% BASE-DIFFERENT %time% >COM1
:discard
%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:%LOG%-discard.log >%LOG%-discard.txt 2>&1
if errorlevel 1 exit /b 58
echo %ID% DISCARD %time% >>%A%
echo %ID% DISCARD %time% >COM1
exit /b 0
:toggle
set "OPT="
if /i "%1"=="Enable" set "OPT=/All /LimitAccess"
if /i "%1"=="Enable" if "%KIND%"=="ref" set "OPT=/All /LimitAccess /Source:WIM:%DVD%\QA.WIM:1"
%OFF% /%1-Feature /FeatureName:%ITEM% %OPT% /NoRestart /LogPath:%LOG%-%2.log >%LOG%-%2.txt 2>&1
set "rc=%errorlevel%"
echo %ID% %2 %1 %rc% %time% >>%A%
echo %ID% %2 %1 %rc% %time% >COM1
exit /b 0
:table
%OFF% /Get-Features /Format:Table /LogPath:%LOG%-%1.log >%LOG%-%1.txt 2>&1
if errorlevel 1 exit /b 1
exit /b 0
:fail
echo FAILED %time% >COM1
wpeutil shutdown
exit /b 9
"""
def recipe():
    cases=makecases()
    lines=['call :case %s %s %s %s %s %s %s || goto fail'%(k,*z.values()) for k,z in cases.items()]
    text=HEADER.replace('__MODEL__',PEID).replace('__REF__',IDENTITY)+'\n'.join(lines)+TAIL
    ok(len(lines)==25 and all(b not in text.lower() for b in ['/online','/commit','/remove','/forceunsigned','reg add','reg delete','\ndel ','/ignorecheck']),'test boundaries')
    return text,cases
def build(name,mark,script,items,more=None):
    ok(re.fullmatch('boot[0-9]{2}',name) and re.fullmatch(r'[A-Z0-9-]{8,30}',mark),'boot identity')
    space(HOME,9)
    lab=mkdir(HOME/name);kit=mkdir(lab/'disc');src=mkdir(lab/'src')
    source=V/'server/sv05/iso01/disc'
    stock=j(pm.SET/'source.json',SRC)
    proof=j(source.parent/'manifest.json','1c3b35007131247e5c8c9f531221bf72596d1b843d253bbef9e138ebc5f558b3')
    osc=pe.osc
    ok(h(osc)=='f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76','authoring tool')
    files={}
    for n,pin in stock['files'].items():
        if n.startswith(('boot/','efi/'))or n in {'bootmgr','bootmgr.efi','sources/boot.wim'}:
            ok(proof[n]==pin and '..'not in n and ':'not in n,'stock boot only')
            path=kit/n
            for a in reversed(list(path.parents)):
                if a.is_relative_to(kit)and not a.exists():mkdir(a)
            with real(source/n).open('rb')as inp,path.open('xb')as out:shutil.copyfileobj(inp,out,8<<20)
            ok(h(path)==pin,'boot member')
            files[n]=pin
    files['QAID.TXT']=write(kit/'QAID.TXT',mark+'\r\n')
    if more:
        files.update(more(kit))
    f=kit/'sources/boot.wim'
    ini='[LaunchApps]\n%SYSTEMROOT%\\System32\\cmd.exe, /d /c X:\\Windows\\System32\\QA6.CMD\n'
    disk='select disk 0\ncreate partition primary align=1024\nformat fs=ntfs quick label=S2CF6LAB\nassign letter=R\nexit\n'
    setup={'winpeshl.ini':ini,'QA6.CMD':script}
    if 'PART6.TXT'in script:setup['PART6.TXT']=disk
    args=[]
    for k,v in setup.items():
        p=src/k;write(p,v.replace('\n','\r\n').encode('ascii'));args.append(f'add --no-acls "{p}" "/Windows/System32/{k}"')
    pe.SET=lab;pe.WORK=kit
    pe.run('pe',tool(),['update',f,2,'--rebuild','--check','--threads=3'],('\r\n'.join(args)+'\r\n').encode('ascii'))
    for k in setup:ok(ln.call('extract',f,2,'/Windows/System32/'+k,'--to-stdout')==read(src/k),'PE script readback')
    files['sources/boot.wim']=h(f)
    ok(set(files)=={p.relative_to(kit).as_posix()for p in kit.rglob('*')if p.is_file()},'PE contents')
    iso=lab/'isolated.iso';outcheck(iso)
    pe.run('make',osc,['-m','-o','-u2','-udfver102','-lS2CF6BOOT','-bootdata:1#pEF,e,b'+str(kit/'efi/microsoft/boot/efisys_noprompt.bin'),kit,iso])
    seal=write(lab/'verified.json',dict(app=srcset(),panel=h(HOME/'panel.py'),source=SRC,media=mark,scenarios=items,files=files,bytes=iso.stat().st_size,iso=h(iso),script=h(src/'QA6.CMD'),shell=h(src/'winpeshl.ini')))
    print(seal,flush=True)
if __name__=='__main__':build('boot01',PEID,*recipe())
