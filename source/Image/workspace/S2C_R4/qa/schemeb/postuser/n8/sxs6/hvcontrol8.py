"""Control only. Test native CBS applicability of intact, same-build OEM packages on the old pre-desktop image."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvsxs8 import *
from hvcarrier8 import DATA8,CREC
CARRIERPIN='322d1fedb66ae4f79dd65f7cbf54a3960b14720b2f9a96c87640c5c36bb3be67'
CARRIER8=j(CREC/'source.json',CARRIERPIN)
SIGNED8='d9ce15e8394ab96f8d89e487e8163c4a8e9775382aac03741b9002e2df90ee92'
PAYLOAD8=j(PLAN8/'signed-source.json',SIGNED8)
MODEL11='S2C-HV08-CONTROL-004'
ok(CARRIER8['iso']==str(DATA8)and CARRIER8['original']==ARCHIVE and CARRIER8['program']==h(HOME/'hvcarrier8.py')and PAYLOAD8['script']==h(HOME/'hvsxs8.py'),'control origins')
def side(kit):
    made={}
    dest=mkdir(kit/'H')
    for name,s in PAYLOAD8['files'].items():
        ok(not Path(name).is_absolute()and ':'not in name and '..'not in Path(name).parts,'layout')
        target=dest/name
        for a in reversed(list(target.parents)):
            if a.is_relative_to(dest)and not a.exists():mkdir(a)
        made[target.relative_to(kit).as_posix()]=write(target,read(CONTROL/'source'/name,s['sha256']))
    ok(len(made)==1078,'count')
    return made
def recipe():
    files=PAYLOAD8['files']
    m={k.lower():k for k in files}
    roots=[[m[n+'~31bf3856ad364e35~amd64~'+lang+'~10.0.29716.1001.mum']for lang in ('','zh-cn')]for n in ROOTNAMES]
    head=[]
    for line in pe8.HEADER.replace('__MODEL__',MODEL11).splitlines():
        if 'if exist "%%V:\\QA.WIM"'in line:line=line.split('if exist')[0]+r'if exist "%%V:\restored.wim" set "DVD=%%V:"'
        if line.startswith('set "DATA='):line='set "BOOT="\nset "DATA='+ARCHIVE+'"'
        if 'QAID.TXT'in line:head.append(line.replace('set /p MARK=<%%V:\\QAID.TXT','set "BOOT=%%V:"'))
        if line.startswith('set /p DATA='):line='if not defined BOOT goto fail'
        if '__REF__'in line:line='if /i "%BOOT%"=="%DVD%" goto fail'
        head.append(line.replace(r'%DVD%\QA.WIM',r'%DVD%\restored.wim'))
    lines=head+[r'%D% /Mount-Image /ImageFile:R:\QA.WIM /Index:1 /MountDir:R:\mount /LogPath:R:\logs\mount.log >R:\logs\mount.txt 2>&1 || goto fail']
    actions={}
    def step(tag,op,guard=False):
        ok(tag not in actions and re.fullmatch('[a-z0-9-]{1,36}',tag)and len(op)<7000,'op')
        actions[tag]=op
        lines.extend([r'%OFF% '+op+r' /LogPath:R:\logs\%s.log >R:\logs\%s.txt 2>&1'%(tag,tag),'set "CODE=%errorlevel%"','echo '+tag+' %CODE% %time% >>%A%','echo '+tag+' %CODE% %time% >COM1'])
        if guard:lines.append('if not "%CODE%"=="0" goto reject')
    def table(q):step('table-'+q,'/Get-Features /Format:Table',True)
    step('edition','/Get-CurrentEdition',True)
    lines.extend([r'find "10.0.29716.1001" R:\logs\edition.txt >nul || goto reject',r'find "Current Edition : IoTEnterprise" R:\logs\edition.txt >nul || goto reject'])
    table('before')
    step('unmodified','/Get-FeatureInfo /FeatureName:Microsoft-Hyper-V')
    for i,group in enumerate(roots):
        for k,name in enumerate(group):
            path=' /PackagePath:"%BOOT%\\H\\'+name+'"'
            step(f'status-{i}-{k}','/Get-PackageInfo'+path)
            step(f'add-{i}-{k}','/Add-Package'+path+' /NoRestart')
    table('added')
    for key,items in [('role',ROLE),('tools',TOOLS)]:
        step('enable-'+key,'/Enable-Feature /All'+''.join(' /FeatureName:'+v for v in items)+' /LimitAccess /NoRestart')
    table('enabled')
    for fn in ('vmms.exe','virtmgmt.msc','vmconnect.exe','vmwp.exe','OptionalFeatures.exe'):
        lines.append('if exist "R:\\mount\\Windows\\System32\\'+fn+'" echo enabled '+fn+' >>%A%')
    lines.extend([r'if exist R:\mount\Windows\Logs\CBS\CBS.log copy /b R:\mount\Windows\Logs\CBS\CBS.log R:\logs\offline.log >nul',r'if exist X:\Windows\Logs\CBS\CBS.log copy /b X:\Windows\Logs\CBS\CBS.log R:\logs\pe.log >nul',r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\discard.log >R:\logs\discard.txt 2>&1 || goto fail','echo COMPLETE %time% >>%A%','echo COMPLETE %time% >COM1','wpeutil shutdown','exit /b 0',':reject',r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\reject.log >R:\logs\reject.txt 2>&1',':fail','echo FAILED %time% >COM1','wpeutil shutdown','exit /b 9',''])
    body='\n'.join(lines)
    ok(body.count('restored.wim')==2 and '%BOOT%\\H'in body and not any(n in body.lower()for n in ('/online','/commit','/remove','/ignorecheck','/forceunsigned','reg add','reg delete','/productkey','/set-edition')),'control')
    return body,dict(control=CARRIERPIN,signed=SIGNED8,action=actions,roots=roots,diagnostic=True)
if __name__=='__main__':
    if sys.argv[1:]==['boot']:
        space(HOME,21);pe8.build('boot11',MODEL11,*recipe(),more=side)
    elif sys.argv[1]=='test':
        body,m=recipe();ok(read(HOME/'boot11/src/QA6.CMD')==body.replace('\n','\r\n').encode('ascii')and j(HOME/'boot11/verified.json',sys.argv[2])['scenarios']==m,'recipe')
        trial8('run04','boot11',sys.argv[2],MODEL11,medium=DATA8,mediumPin=CARRIER8['sha256'],sourcePin=CARRIERPIN,gb=32,limit=2500)
    else:raise ValueError('action')
