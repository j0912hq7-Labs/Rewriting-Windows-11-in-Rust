"""Run a reversible feature experiment on a throwaway mount after staging only the three role bundles. The committed image is kept disabled."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvcontrol8 import *
from hvcapture8 import export8,inventory8,origin8,rows8,text8
MODEL13='S2C-HV08-LOOP-006'
ok(h(HOME/'hvcontrol8.py')=='5cfa02976b25be151f231273bdb4bf07d6aec21a072a30ad681041ebd075313c','prior test recipe')
def offline(model,second,sourceName,sourceDigest,doCycle=True):
    script,m=recipe()
    head,unused=script.split('%OFF% /Get-CurrentEdition',1)
    head=head.replace(MODEL11,model).replace(ARCHIVE,sourceDigest).replace('restored.wim',sourceName)
    lines=[head.rstrip()];actions={}
    def op(tag,cmd,strict=True):
        ok(tag not in actions and len(cmd)<6100 and re.fullmatch('[a-z0-9-]{2,41}',tag),'command')
        actions[tag]=cmd
        lines.extend([r'%OFF% '+cmd+r' /LogPath:R:\logs\%s.log >R:\logs\%s.txt 2>&1'%(tag,tag),'set "RC=%errorlevel%"','echo '+tag+' %RC% %time% >>%A%','echo '+tag+' %RC% %time% >COM1'])
        if strict:lines.append('if not "%RC%"=="0" if not "%RC%"=="3010" goto reject')
    def table(tag):op('table-'+tag,'/Get-Features /Format:Table')
    def inspect(step):
        for fn in ('vmms.exe','virtmgmt.msc','vmconnect.exe','vmwp.exe','OptionalFeatures.exe','ServerManager.exe'):
            lines.append('if exist "R:\\mount\\Windows\\System32\\'+fn+'" echo '+step+' '+fn+' >>%A%')
    op('edition','/Get-CurrentEdition')
    lines.extend([r'find "10.0.29716.1001" R:\logs\edition.txt >nul || goto reject',r'find "Current Edition : IoTEnterprise" R:\logs\edition.txt >nul || goto reject'])
    table('before')
    for tag,op1 in m['action'].items():
        if tag.startswith('add-'):op(tag,op1)
    table('configured');inspect('configured')
    for i,q in enumerate(ROLE+TOOLS):op('check-'+str(i),'/Get-FeatureInfo /FeatureName:'+q)
    lines.extend([r'%D% /Unmount-Image /MountDir:R:\mount /Commit /CheckIntegrity /LogPath:R:\logs\save.log >R:\logs\save.txt 2>&1 || goto fail','echo COMMITTED %time% >COM1'])
    if doCycle:
        lines.extend([r'%D% /Mount-Image /ImageFile:R:\QA.WIM /Index:1 /MountDir:R:\mount /LogPath:R:\logs\remount.log >R:\logs\remount.txt 2>&1 || goto fail'])
        table('cold')
        def flip(tag,items,on=True):
            operation=('/Enable-Feature /All'if on else'/Disable-Feature')+''.join(' /FeatureName:'+n for n in items)+(' /LimitAccess'if on else'')+' /NoRestart'
            op(tag,operation,False);table(tag)
        flip('single',[ROLE[0]]);inspect('single')
        flip('role',ROLE);inspect('role')
        flip('mgmt',TOOLS[1:]);inspect('mgmt')
        flip('tools',TOOLS);inspect('tools')
        flip('offtools',list(reversed(TOOLS)),False)
        flip('offrole',list(reversed(ROLE)),False)
        flip('restored',list(reversed(DEP)),False);inspect('restored')
        lines.extend([r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\discard.log >R:\logs\discard.txt 2>&1 || goto fail'])
    lines.extend(['echo COMPLETE %time% >>%A%','echo COMPLETE %time% >COM1','wpeutil shutdown','exit /b 0',':reject',r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\reject.log >R:\logs\reject.txt 2>&1',':fail','echo FAILED %time% >COM1','wpeutil shutdown','exit /b 9',''])
    body='\n'.join(lines)
    ok(body.count('/Commit ')==1 and body.count('/Add-Package ')==6 and ('/Enable-Feature 'not in body.split('/Commit ')[0]) and not any(n in body.lower()for n in ('/online','/remove','/ignorecheck','/forceunsigned','reg add','reg delete','/productkey','/set-edition')),'inert product state')
    return body,dict(original=second,source=sourceDigest,signed=SIGNED8,action=actions,roots=m['roots'],separateCycle=doCycle)
def loop():
    return offline(MODEL13,CARRIERPIN,'restored.wim',ARCHIVE)
def analyze(run,pin,script,src,cycle):
    d,x,*_=origin8(run,pin,script,src)
    audit=text8(d,x,'audit.txt')
    ok('The operation completed successfully.'in text8(d,x,'save.txt')and all('add-'+str(n)+'-'+str(i)+' 0 'in audit for n in range(3)for i in (0,1)),'transactions')
    keys=['before','configured']+(['cold','single','role','mgmt','tools','offtools','offrole','restored']if cycle else[])
    rows={k:rows8(text8(d,x,'table-'+k+'.txt'))for k in keys}
    old=rows['before'];after=rows['configured']
    new=set(after)-set(old)
    ok(len(old)==142 and len(after)==151 and new==set(ROLE+TOOLS+DEP+['ServerManager-Core-RSAT-Feature-Tools']),'feature identity')
    ok(all(after[n]=='Disabled'for n in new)and all(after[n]==v for n,v in old.items()),'baseline state')
    delta={k:{n:v for n,v in values.items()if v!=after.get(n)} for k,values in rows.items()}
    print('states',delta,flush=True)
    success=not cycle or (after==rows['cold']==rows['restored']and set(delta['tools'])==set(ROLE+TOOLS+DEP) and all(x=='Enabled'for x in delta['tools'].values()))
    proof=dict(analysis=h(Path(__file__)),observed=pin,states=rows,changes=delta,added=sorted(new),cycleTested=cycle,preCommitDisabled=True,cyclePassed=success if cycle else None,nested=False)
    if not(d/'summary.json').exists():write(d/'summary.json',proof)
    ok(j(d/'summary.json')==proof,'summary')
    print('verified servicing',h(d/'summary.json'),success,flush=True)
    return proof
if __name__=='__main__':
    if sys.argv[1:]==['boot']:pe8.build('boot13',MODEL13,*loop(),more=side)
    elif sys.argv[1]=='test':
        b,m=loop();ok(read(HOME/'boot13/src/QA6.CMD')==b.replace('\n','\r\n').encode('ascii')and j(HOME/'boot13/verified.json',sys.argv[2])['scenarios']==m,'recipe')
        trial8('run06','boot13',sys.argv[2],MODEL13,medium=DATA8,mediumPin=CARRIER8['sha256'],sourcePin=CARRIERPIN,gb=32,limit=3350)
    elif sys.argv[1]=='inspect':
        pin=sys.argv[2]
        proof=analyze('run06',pin,'hvloop8.py',CARRIERPIN,True)
        a=export8('run06',pin,'hvloop8.py',CARRIERPIN,'test6')
        print('control6',inventory8('test6',a,'IoTEnterprise'),flush=True)
    else:raise ValueError('action')
