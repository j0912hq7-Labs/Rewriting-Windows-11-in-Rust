"""C1 isolated conversion sample, including dynamic per-batch CBS checks on the disposable guest mount."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvphase8 import *
ok(h(HOME/'hvphase8.py')=='982386ea7326782f641b7f66e9aaecb3d8837046bce4450cbed92d294d03ed94','preservation inputs')
MODEL10='S2C-HV08-ROLES-003'
ORDER=[*range(4,14),17]
DYNAMIC=r"""
:selectbatch
setlocal EnableDelayedExpansion
set "ITEM=%1"
set "PHASE=%2"
set "LOG=R:\logs\state-%1-%2.txt"
reg load HKLM\HV8ROLE %P% >%LOG% 2>&1 || exit /b 51
set "ROOT=HKLM\HV8ROLE\Microsoft\Windows\CurrentVersion\Component Based Servicing\Packages"
reg query "!ROOT!\Microsoft-Hyper-V-ServerEdition-Package~31bf3856ad364e35~amd64~~10.0.29716.1001" /v CurrentState >>%LOG% 2>&1 || goto broken
set "SETLIST="
set /a LIVECOUNT=0
for /f "usebackq delims=" %%N in ("%BOOT%\RB%1.TXT") do (
  set "CS=-9"
  for /f "tokens=3" %%I in ('reg query "!ROOT!\%%N" /v CurrentState 2^>nul ^| find /i "REG_DWORD"') do set /a CS=%%I
  if !CS! GEQ 0 (
    >>%LOG% echo %%N !CS!
    if !CS! GTR 5 (
      set "SETLIST=!SETLIST! /PackageName:%%N"
      set /a LIVECOUNT+=1
    )
  ) else (
    reg query "!ROOT!\%%N" >nul 2>&1 && goto broken
    >>%LOG% echo %%N missing
  )
)
reg unload HKLM\HV8ROLE >>%LOG% 2>&1 || exit /b 52
echo GROUP-%1 %2 !LIVECOUNT! %time% >>%A%
echo GROUP-%1 %2 !LIVECOUNT! %time% >COM1
if "%2"=="post" (
  if !LIVECOUNT! GTR 0 exit /b 53
  exit /b 0
)
if !LIVECOUNT! EQU 0 exit /b 0
%OFF% /Remove-Package !SETLIST! /NoRestart /LogPath:R:\logs\roles-%1.log >R:\logs\roles-%1.txt 2>&1
set "RC=!errorlevel!"
echo roles-%1 !RC! %time% >>%A%
echo roles-%1 !RC! %time% >COM1
if not "!RC!"=="0" if not "!RC!"=="3010" if not "!RC!"=="-2146498555" exit /b 54
exit /b 0
:broken
reg unload HKLM\HV8ROLE >>%LOG% 2>&1
exit /b 55
"""
def documents():
    why=selection()['why'];d=why['groups']
    ok(set(map(int,d))==set(ORDER)and sum(map(len,d.values()))==323,'role set')
    data={}
    for key in ORDER:
        names=d[str(key)]
        ok(all(re.fullmatch(r'[A-Za-z0-9._~-]+',v)and v.lower()not in why['keep']for v in names),'safe CBS names')
        ok(sum(len(v)+14 for v in names)<6200,'command bounds')
        data['RB'+str(key)+'.TXT']=('\r\n'.join(names)+'\r\n').encode('ascii')
    return data
def side(kit):
    return files(kit)|{name:write(kit/name,raw)for name,raw in documents().items()}
def recipe():
    old,plan=operations()
    a=old.index('%OFF% /Remove-Package')
    b=old.index('%OFF% /Enable-Feature',a)
    ok(old[a:b].count('/Remove-Package')==len(ORDER),'old role operations')
    calls=''.join('call :selectbatch %d %s || goto abort\n'%(k,v)for k in ORDER for v in ['pre','post'])
    body=(old[:a]+calls+old[b:]+DYNAMIC).replace(MODEL9,MODEL10)
    ok(body.count('call :selectbatch')==22 and body.count('/Remove-Package')==1 and body.count('reg load HKLM\\HV8ROLE')==2 and body.count('reg restore')==1 and not any(n in body.lower()for n in ('/online','/ignorecheck','/forceunsigned','/productkey','/set-edition','/resetbase','/remove-capability')),'scope')
    return body,dict(original=SOURCE8,model=MODEL10,parent=plan['selection'],order=ORDER,batches={k:digest(v)for k,v in documents().items()},unchanged={k:v for k,v in plan['commands'].items()if not k.startswith('roles-')})
if __name__=='__main__':
    if sys.argv[1:]==['boot']:pe8.build('boot10',MODEL10,*recipe(),more=side)
    elif sys.argv[1]=='test':
        body,m=recipe();ok(read(HOME/'boot10/src/QA6.CMD')==body.replace('\n','\r\n').encode('ascii')and j(HOME/'boot10/verified.json',sys.argv[2])['scenarios']==m,'recipe')
        trial8('run03','boot10',sys.argv[2],MODEL10,gb=32,limit=4900)
    else:raise ValueError('action')
