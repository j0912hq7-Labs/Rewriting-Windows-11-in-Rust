"""Independent A/B tests of the remaining neutral component links. Only on explicitly disposable guest disks."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from probe import *
from subset import ORIGIN
ok(h(HOME/'probe.py')=='8a160c0eee718be2a835c9d105697ecbc9924fe578a43d37ab3690bbeb46b1fd','base procedure')
M3='S2C-S6-F03'
def remaining():
    rows=[]
    for folder,vals in ORIGIN['changedFolders'].items():
        for info in vals['missing']:
            x,=info['external']
            dest=textpath(info['file']);src=textpath(x['path'])
            ok(x['sameStream']and x['sameAcl']and x['remaining']and x['sameTime']and info['links']==2,'link '+dest)
            ok(x['sameAttributes']or src=='\\Windows\\WindowsShell.Manifest','attribute '+src)
            ok(dest.lower().startswith('\\windows\\winsxs\\'+folder+'\\')and int(info['length'])>0,'parent')
            rows.append((src,dest,x['sameAttributes']))
    ok(len(rows)==100 and len(set(y.lower()for _,y,_ in rows))==100,'matching group')
    return rows
def for3():
    rows=remaining()
    # Include two independent variations and a second orderly Sysmon round-trip.
    plans={k:dict(number=134,entry=CODES[134],bundle='shell',links=14+count,source='ordinary')for k,count in [('Z134',100),('Y134',64)]}
    plans['U118']=dict(number=118,entry=CODES[118],bundle='none',links=0,source='pair')
    begin=START+'\n'.join(f'if /i "%MODEL%"=="{M3}-{k}" goto CALL{k}' for k in plans)+PREP
    init=begin.replace('__MODEL__',M3).replace('__REF__',IDENTITY)
    code=['if "%ID%"=="U118" goto measure']+patch('shell',14)
    for src,dest,match in rows:
        if 'windows-shell-sounds_'in dest.lower():code+=pair('%OSDISK%'+src,dest)
    ok(sum('mklink 'in x for x in code)==64+31+14,'sound set')
    code+=['if "%ID%"=="Y134" goto measure']
    for src,dest,match in rows:
        if 'windows-shell-sounds_'not in dest.lower():code+=pair('%OSDISK%'+src,dest)
    ok(sum('mklink 'in x for x in code)==145,'full set')
    # Roll back only newly staged test changes. Both test components must be absent at baseline.
    audit=CHECK.replace('call :toggle %FRONT% change','call :toggle %FRONT% change')
    audit=audit.replace('call :toggle %FIRST% change',r'''if "%ID%"=="U118" (
findstr /r /c:"^Sysmon  *| Disabled *$" "%F%\initial.txt" >nul || goto fail
findstr /r /c:"^Sysmon-Service  *| Disabled *$" "%F%\initial.txt" >nul || goto fail
)
call :toggle %FIRST% change''')
    audit=audit.replace('call :table final || goto fail',r'''if not "%ID%"=="U118" goto lasttable
if not "%rc%"=="0" goto lasttable
call :table parent || goto fail
findstr /r /c:"^Sysmon  *| Enabled *$" "%F%\parent.txt" >nul || goto fail
findstr /r /c:"^Sysmon-Service  *| Disabled *$" "%F%\parent.txt" >nul || goto fail
set "ITEM=Sysmon"
call :toggle Disable undo
:lasttable
call :table final || goto fail''')
    final=[]
    for k,v in plans.items():
        order='Enable Disable' if k=='U118' else 'Disable Enable'
        final+=[':CALL'+k,'call :trial '+k+' '+v['entry']+' '+order+' '+v['source'],'exit /b 0']
    script=init+'\n'.join(code)+audit+'\n'.join(final)+'\n'
    ok(all(x not in script.lower()for x in ('/online','/commit','diskpart','\ndel ','format fs','/remove','/forceunsigned','/mount-image','reg add','reg delete','/ignorecheck')),'offline only')
    return script,plans
def media(kit):
    return {'shell.wim':write(kit/'shell.wim',read(SUB/'shell/stock.wim',REF['payload']['shell']['id']))}
if __name__=='__main__':build('boot03',M3,*for3(),more=media)
