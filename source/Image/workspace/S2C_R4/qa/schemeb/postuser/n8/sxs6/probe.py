"""Controlled offline validation from a sealed SV05 installation.
No direct selection of the parent on any bootable production system. All trials in a disposable child.
"""
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from panel import *
from subset import ALIAS, PROFILE, SUB
REFPIN='b6fb5707f323253122b5876e46d3c34cf902ff48a334b74a03258200f4747d07'
REF=j(SUB/'verified.json',REFPIN)
ok(REF['app']['program']==h(HOME/'subset.py')and REF['reference']==INPUTS[0][1]and REF['target']==SV05PIN and REF['profile']==PROFILE and REF['onlyOfflineLab'],'fixtures')
XR=Path('D:/_s2c_r4_qa_20261218/lang-repo/FOD29716')
FOD={'FoDMetadata_Client.cab':'38d7cbc1abe50f608178833653f2440b3b0b9d5762e72b65a1f86d6bb941061f',
'Microsoft-Windows-Xps-Xps-Viewer-Opt-Package~31bf3856ad364e35~amd64~~.cab':'34de24798975098ef17e293d6fba0036deea420f6fd05ba3c398e5339a5ceaeb'}
MARK='S2C-S6-F02'
SCENARIOS={
 'M134':(134,'menu',2,'ordinary'),
 'H134':(134,'shell',14,'ordinary'),
 'L134':(134,'menu',14,'ordinary'),
 'D134':(134,'none',0,'explicit'),
 'A095':(95,'none',0,'capability'),
 'B095':(95,'none',0,'feature'),
 'S117':(117,'none',0,'ordinary'),
 'S118':(118,'none',0,'ordinary')}
def cases():
    return {n:dict(number=k,entry=CODES[k],bundle=v,links=links,source=typ)for n,(k,v,links,typ)in SCENARIOS.items()}
def textpath(path):
    ok(re.fullmatch(r'\\Windows\\[a-zA-Z0-9 _.,{}()\\-]+',path) and not set(path[1:].split('\\'))&{'.','..',''} and len(path)<215,'guest component path')
    return path
def pair(src,dst):
    textpath(dst)
    ok(dst.lower().startswith('\\windows\\winsxs\\')and ('%OSDISK%\\Windows\\'in src or src.startswith('%F%\\fixture\\')),'SxS')
    return [rf'if not exist "{src}" goto fail',rf'if exist "%OSDISK%{dst}" goto fail',rf'mklink /H "%OSDISK%{dst}" "{src}" >>"%F%\links.txt" 2>&1 || goto fail',rf'fsutil hardlink list "%OSDISK%{dst}" >>"%F%\links.txt" 2>&1 || goto fail']
def newdir(n):
    ok(re.fullmatch('[a-z0-9_.-]+_31bf3856ad364e35_10.0.29716.1001_[a-z-]+_[a-f0-9]{16}',n),'component')
    return [rf'if exist "%OSDISK%\Windows\WinSxS\{n}" goto fail',rf'md "%OSDISK%\Windows\WinSxS\{n}" || goto fail']
def patch(name,count):
    # Only in a disposable air-gapped offline child. No replacement files in active directories.
    lines=[];seen=0
    for k,g in ALIAS.items():
        if count==2 and 'coreglobconfig'not in k:continue
        lines.extend(newdir(k))
        for v in g['files']:
            ok(v['source']['streams']==v['anchor']['streams'] and v['valid']and v['sameACL'],'equivalent')
            lines.extend(pair('%OSDISK%'+textpath(v['anchor']['path']),v['source']['path']));seen+=1
    ok(seen==count in(2,14),'link count')
    data=REF['payload'][name]
    lines.extend([r'md "%F%\fixture" || goto fail',rf'dism.exe /English /Apply-Image /ImageFile:"%DVD%\{name}.wim" /Index:1 /ApplyDir:"%F%\fixture" /ScratchDir:%TEMP% /CheckIntegrity /LogPath:%F%\fixture.log >"%F%\fixture.txt" 2>&1',r'if errorlevel 1 goto fail'])
    for k in data['fixtures']:lines.extend(newdir(k))
    prefix='\\Windows\\WinSxS\\'
    for item in data['entries'].values():
        p=textpath(item['path'])
        ok(p.startswith(prefix)and p.split('\\')[3].lower()in data['fixtures'],'directory')
        lines.extend(pair('%F%\\fixture\\'+p[len(prefix):],p))
    return lines
def copydata(kit):
    src={k+'.wim':(SUB/k/'stock.wim',v['id'])for k,v in REF['payload'].items()}
    mkdir(kit/'p00')
    src.update({'p00/'+k:(XR/k,v)for k,v in FOD.items()})
    return {k:write(kit/k,read(p,pin))for k,(p,pin)in src.items()}
START=r"""@echo off
setlocal EnableExtensions DisableDelayedExpansion
if /i not "%SystemDrive%"=="X:" exit /b 1
reg query HKLM\SYSTEM\CurrentControlSet\Control\MiniNT >nul 2>&1 || exit /b 2
wpeinit
echo PE entered %time% >COM1
set "MODEL="
for /f "tokens=3" %%K in ('reg query "HKLM\HARDWARE\DESCRIPTION\System\BIOS" /v SystemProductName') do set "MODEL=%%K"
if not defined MODEL goto fail
set "OSDISK="
set "DVD="
set "DB="
set "ID="
for %%V in (C D E F G H I J K L M N O P Q R S T U V W Y Z) do if exist "%%V:\Program Files\S2C\ProgramTasks.xml" if exist "%%V:\Windows\System32\config\SOFTWARE" set "OSDISK=%%V:"
for %%V in (C D E F G H I J K L M N O P Q R S T U V W Y Z) do if exist %%V:\QAID.TXT set "DVD=%%V:"
for %%V in (C D E F G H I J K L M N O P Q R S T U V W Y Z) do if exist %%V:\QA.WIM if exist %%V:\INDEX.ID set "DB=%%V:"
if not defined DVD goto fail
set /p ID=<%DVD%\QAID.TXT
if not "%ID%"=="__MODEL__" goto fail
if not defined OSDISK goto fail
if "%OSDISK%"=="%DVD%" goto fail
"""
PREP=r"""
goto fail
:trial
set "ID=%1"
set "ITEM=%2"
set "FIRST=%3"
set "NEXT=%4"
set "METHOD=%5"
set "F=%OSDISK%\S2CFT-%ID%"
if exist "%F%" goto fail
md "%F%" || goto fail
md "%F%\tmp" || goto fail
set "TEMP=%F%\tmp"
set "TMP=%F%\tmp"
set "OFF=dism.exe /English /ScratchDir:%TEMP% /LogLevel:4 /Image:%OSDISK%\"
set "LOG=%F%"
set "A=%F%\audit.txt"
echo %ID% %ITEM% %MODEL% %METHOD% %OSDISK% >%A%
echo %ID% %ITEM% START %time% >COM1
%OFF% /Get-CurrentEdition /LogPath:%F%\edition.log >%F%\edition.txt 2>&1
if errorlevel 1 goto fail
find "IoTEnterprise" %F%\edition.txt >nul || goto fail
find "10.0.29716.1001" %F%\edition.txt >nul || goto fail
call :table initial || goto fail
find /i "%ITEM%" %F%\initial.txt >nul || goto fail
if "%METHOD%"=="explicit" if not defined DB goto fail
if "%METHOD%"=="explicit" find "__REF__" %DB%\INDEX.ID >nul || goto fail
"""
CHECK=r"""
:measure
echo %ID% MEASURE %time% >COM1
call :toggle %FIRST% change
call :table middle || goto fail
if not "%rc%"=="0" goto end
call :toggle %NEXT% restore
call :table final || goto fail
:end
echo %ID% DONE %time% >>%A%
echo %ID% DONE %time% >COM1
wpeutil shutdown
exit /b 0
:table
%OFF% /Get-Features /Format:Table /LogPath:%F%\%1.log >%F%\%1.txt 2>&1
if errorlevel 1 exit /b 1
exit /b 0
:toggle
set "OPT="
if /i "%1"=="Enable" set "OPT=/All /LimitAccess"
if /i "%1"=="Enable" if "%METHOD%"=="explicit" set "OPT=/All /LimitAccess /Source:WIM:%DB%\QA.WIM:1"
if /i "%1"=="Enable" if "%METHOD%"=="feature" set "OPT=/All /LimitAccess /Source:%DVD%\p00"
if /i "%1"=="Enable" if "%METHOD%"=="capability" goto cap
%OFF% /%1-Feature /FeatureName:%ITEM% %OPT% /NoRestart /LogPath:%F%\%2.log >%F%\%2.txt 2>&1
set "rc=%errorlevel%"
goto capture
:cap
%OFF% /Add-Capability /CapabilityName:XPS.Viewer~~~~0.0.1.0 /LimitAccess /Source:%DVD%\p00 /NoRestart /LogPath:%F%\%2.log >%F%\%2.txt 2>&1
set "rc=%errorlevel%"
:capture
echo %ID% %2 %1 %rc% %time% >>%A%
echo %ID% %2 %1 %rc% %time% >COM1
exit /b 0
:fail
echo FAILED %time% >COM1
wpeutil shutdown
exit /b 9
"""
def program():
    plan=cases();lines=[];dispatch=[];per=[];body=[]
    for tag,t in plan.items():
        first,second=('Enable','Disable') if t['number']in(117,118)else('Disable','Enable')
        lines.append(f'if /i "%MODEL%"=="{MARK}-{tag}" goto CALL{tag}')
        dispatch+=[':CALL'+tag,f'call :trial {tag} {t["entry"]} {first} {second} {t["source"]}','exit /b 0']
        if t['links']:
            per.append(f'if "%ID%"=="{tag}" goto PATCH{tag}')
            body+=[':PATCH'+tag]+patch(t['bundle'],t['links'])+['goto measure']
    script=START+'\n'.join(lines)+PREP+'\n'.join(per+['goto measure']+body)+CHECK+'\n'.join(dispatch)+'\n'
    script=script.replace('__MODEL__',MARK).replace('__REF__',IDENTITY)
    ok(all(x not in script.lower() for x in ('/online','/commit','diskpart','\ndel ','format fs','/remove','/forceunsigned','/mount-image','reg add','reg delete','/ignorecheck')),'offline only')
    return script,plan
if __name__=='__main__':build('boot02',MARK,*program(),more=copydata)
