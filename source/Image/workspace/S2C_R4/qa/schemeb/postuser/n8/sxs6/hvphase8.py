"""C1 laboratory. Start from a private copy of untouched 29716s. Omit only the two RSAT owner entries and the Hyper-V removal batches."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvtrial8 import *
LEGACY8=R.parent/'S2C_29716_IoTEnterprise_B1_Extreme'
PINROLE='79db6c1181bb9e3836a14d4526a73622ea370b28aa51730506c3876bfe692d97'
KEEPPLAN='3e6a366c92b4c09307867ef19f2cbb6bd7a673308f036564d2b4afc853dd39c0'
STEPS={v['roles_step']:v for v in j(LEGACY8/'configs/roles_batches.json',PINROLE)['steps']}
PLAN=j(P/'search8/hv7-planning/retention-plan.json',KEEPPLAN)
MODEL9='S2C-HV08-ROLES-002'
PRIVATE=STUDY/'selection'
REF=V/'server/basis/server'
REG=r'Microsoft\Windows\CurrentVersion\Component Based Servicing\Packages'
HIVE8='748dbdb828b29288f5ec416e0c6abe3119d54240420e9de1ec05d4d0ff89ddf2'
ok(h(HOME/'hvtrial8.py')=='e11d01a616400ed77357893af3e1773db378392da29cc2ce826d43c4b245208a'and PLAN['sourceSha']==PIN8 and PLAN['reserveDistinct']==29,'role plan')
ok(h(LEGACY8/'scripts/Invoke-29716-IoTEnterprise-B1-Extreme.ps1')=='64cd62fa9fc21defaa3382434c612f81316a5837bd54685a6056fffa8b32dd2b','legacy recipe')
def masks():
    keep={r['id'].lower()for x in PLAN['legacySteps']for r in x['reserved']}
    ok(len(keep)==29 and set(i.lower() for i in STEPS[22]['packages'])<=keep,'role and RSAT')
    groups={str(k):[n for n in STEPS[k]['packages']if n.lower()not in keep]for k in [*range(4,14),17]}
    allout=[n for group in groups.values()for n in group]
    prereq=[n for i in [2,15]for n in STEPS[i]['packages']if n.lower()not in keep]
    ok(len(prereq)==337 and len(set(n.lower()for n in allout))==len(allout)and {n.lower()for n in allout}<={n.lower()for n in prereq},'package partition')
    ok(not any(re.search('hyper-v-serveredition|vmms-package|hyperv-ux-|coreSystem-servermanager-core|hgsclient-core|spp-component-sku',x,re.I)for x in allout),'keep')
    return sorted(keep),groups,allout
def selection():
    keep,groups,removed=masks()
    base=j(REF/'verified.json','cc8ba7fa034efacf555acc277e6103b91eb83d86b28855bc3e9540efd42d3abb')
    ok(base['sha256']==PIN8 and base['files']['/Windows/System32/config/SOFTWARE']['sha256']==h(REF/'SOFTWARE')==HIVE8,'registry origin')
    why=dict(recipe=PINROLE,keep=keep,groups=groups,removed=len(removed),parent=KEEPPLAN,original=SOURCE8)
    if PRIVATE.exists():
        rec=j(PRIVATE/'selection.json')
        ok(rec['why']==why and rec['prepared']==h(PRIVATE/'SOFTWARE')and rec['edits']==h(PRIVATE/'offline.json'),'prior selection')
        return rec
    mkdir(PRIVATE)
    with ln.Hive(REF/'SOFTWARE')as cbs:
        names={n.lower()for n in cbs.children(REG)}
        ok(len(names)==4463 and all(n.lower()in names for n in keep+removed),'exact CBS version')
        for n in removed:
            ok(re.fullmatch(r'[a-zA-Z0-9.()_-]+~31bf3856ad364e35~(?:amd64|wow64)~(?:zh-CN|en-US)?~10\.0\.29716\.1001',n,re.I)and n.lower()not in keep,n)
            key=REG+'\\'+n
            ok(cbs.get(key,'CurrentState')in (64,112),'eligible role '+n)
            cbs.set(key,'Visibility',1)
            cbs.remove_key(key+'\\Owners')
        record=cbs.export(PRIVATE/'SOFTWARE')
    ok(record['original']==HIVE8 and record['new']==h(PRIVATE/'SOFTWARE'),'isolated roles only')
    with ln.Hive(REF/'SOFTWARE')as x,ln.Hive(PRIVATE/'SOFTWARE')as y:
        ok(x.children(REG)==y.children(REG),'identity set')
        for n in keep:
            path=REG+'\\'+n
            ok(all(x.get(path,k)==y.get(path,k)for k in ['CurrentState','Visibility','InstallName'])and x.children(path)==y.children(path),'protected '+n)
    proof=write(PRIVATE/'offline.json',record)
    v=dict(utc=utc(),why=why,edits=proof,prepared=record['new'],script=h(Path(__file__)))
    print('prepared roles',len(removed),len(keep),'receipt',write(PRIVATE/'selection.json',v),flush=True)
    return v
def files(kit):
    x=selection()
    return {'R8SOFT.DAT':write(kit/'R8SOFT.DAT',read(PRIVATE/'SOFTWARE',x['prepared']))}
def operations():
    plan=selection()
    steps={}
    cmdlines=[pe8.HEADER.replace('__MODEL__',MODEL9).replace('__REF__',MARK8),
      r'for %%V in (C D E F G H I J K L M N O P Q S T U V W Y Z) do if exist %%V:\R8SOFT.DAT if exist %%V:\QAID.TXT set "BOOT=%%V:"',
      'if not defined BOOT goto fail', 'if "%BOOT%"=="%DVD%" goto fail',
      r'%D% /Mount-Image /ImageFile:R:\QA.WIM /Index:1 /MountDir:R:\mount /LogPath:R:\logs\mount.log >R:\logs\mount.txt 2>&1 || goto fail',
      r'set "P=R:\mount\Windows\System32\config\SOFTWARE"',
      r'if not exist %P% goto abort',
      r'reg load HKLM\HV8ROLE %P% >R:\logs\load.txt 2>&1 || goto abort',
      r'reg query "HKLM\HV8ROLE\Microsoft\Windows NT\CurrentVersion" /v BuildLabEx | find "29716.1001.amd64fre.rs_flight.261118-1651" >nul || goto unload',
      r'reg restore HKLM\HV8ROLE %BOOT%\R8SOFT.DAT >R:\logs\refresh.txt 2>&1 || goto unload',
      r'reg unload HKLM\HV8ROLE >R:\logs\unload.txt 2>&1 || goto abort','echo ROLE-INPUT %time% >COM1']
    def step(name,op):
        ok(name not in steps and re.fullmatch('[a-z0-9-]+',name)and len(op)<7200,'servicing command')
        steps[name]=op
        cmdlines.extend([r'%OFF% '+op+r' /LogPath:R:\logs\%s.log >R:\logs\%s.txt 2>&1'%(name,name),'set "RC=%errorlevel%"','echo '+name+' %RC% %time% >>%A%','echo '+name+' %RC% %time% >COM1','if not "%RC%"=="0" if not "%RC%"=="3010" goto abort'])
    step('edition','/Get-CurrentEdition')
    cmdlines.append(r'find "Current Edition : ServerDatacenter" R:\logs\edition.txt >nul || goto abort')
    step('before','/Get-Features /Format:Table')
    for k,batch in plan['why']['groups'].items():
        step('roles-'+k,'/Remove-Package '+ ' '.join('/PackageName:'+s for s in batch)+' /NoRestart')
    step('desktop','/Enable-Feature /All '+ ' '.join('/FeatureName:'+s for s in BASIC)+' /NoRestart')
    step('after','/Get-Features /Format:Table')
    for feature in ROLE+TOOLS+DEP:cmdlines.append(r'findstr /i /r /c:"^'+feature+r'  *|  *Disabled" R:\logs\after.txt >nul || echo CHECK-'+feature+' >>%A%')
    step('role-info','/Get-FeatureInfo /FeatureName:Microsoft-Hyper-V')
    step('gui-info','/Get-FeatureInfo /FeatureName:Microsoft-Hyper-V-Management-Clients')
    step('targets','/Get-TargetEditions')
    step('check','/Cleanup-Image /ScanHealth')
    cmdlines.extend([r'%D% /Unmount-Image /MountDir:R:\mount /Commit /CheckIntegrity /LogPath:R:\logs\save.log >R:\logs\save.txt 2>&1 || goto fail','echo COMMITTED %time% >COM1','echo COMPLETE %time% >>%A%','echo COMPLETE %time% >COM1','wpeutil shutdown','exit /b 0',':unload',r'reg unload HKLM\HV8ROLE >R:\logs\unload-error.txt 2>&1',':abort',r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\discard.log >R:\logs\discard.txt 2>&1',':fail','echo FAILED %time% >COM1','wpeutil shutdown','exit /b 9',''])
    body='\n'.join(cmdlines)
    ok(not any(n in body.lower()for n in ('/online','/ignorecheck','/forceunsigned','/productkey','/set-edition','/resetbase','/remove-capability')),'C1 scope')
    return body,dict(original=SOURCE8,selection=h(PRIVATE/'selection.json'),commands=steps,active=MODEL9)
if __name__=='__main__':
    if sys.argv[1:]==['plan']:
        r=operations();print('groups',len(r[1]['commands']),'private',h(PRIVATE/'selection.json'))
    elif sys.argv[1:]==['boot']:pe8.build('boot09',MODEL9,*operations(),more=files)
    elif sys.argv[1]=='test':
        body,m=operations();ok(read(HOME/'boot09/src/QA6.CMD')==body.replace('\n','\r\n').encode('ascii')and j(HOME/'boot09/verified.json',sys.argv[2])['scenarios']==m,'recipe')
        trial8('run02','boot09',sys.argv[2],MODEL9,gb=32,limit=4400)
    else:raise ValueError('action')
