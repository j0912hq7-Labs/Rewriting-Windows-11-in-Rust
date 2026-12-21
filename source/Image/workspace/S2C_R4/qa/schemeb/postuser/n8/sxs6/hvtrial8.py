"""Test stock Hyper-V servicing, documented target editions, and the original desktop suite on isolated 29716.1001 Server."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvsource8 import *
from launch import job,execute,memory
import panel as pe8
SOURCE8='43a4f2cf6b992f1d9178bf6c47e7d879d39aa5899f1aea07c210d66c2b384744'
DATA=j(STUDY/'source.json',SOURCE8)
MODEL='S2C-HV08-SERVER-001'
ok(DATA['program']==h(HOME/'hvsource8.py')=='a81cd8f0ed82823275060cb10cdb2269e4661050efb2f590186ef28064307bfa'and DATA['identity']==MARK8 and DATA['sha256']==PIN8 and DATA['iso']==str(IEC8),'source media')
ok(h(HOME/'panel.py')=='3c4f68f540c377d7dbac0ee1072a96ff8c8356c391d2c9bd0fbf01c5778e9494'and h(HOME/'launch.py')=='2f8e0f5ba66b268327c09b5326798c5b81be1325898220babb7ffac7da316d77','fixed tooling')
ROLE=['Microsoft-Hyper-V','Microsoft-Hyper-V-Offline','Microsoft-Hyper-V-Online']
TOOLS=['RSAT-Hyper-V-Tools-Feature','Microsoft-Hyper-V-Management-PowerShell','Microsoft-Hyper-V-Management-Clients']
DEP=['ServerManager-Core-RSAT','ServerManager-Core-RSAT-Role-Tools']
KEEP=['HostGuardian','HostGuardianService-Package','HypervisorPlatform','VirtualMachinePlatform','Server-Gui-Mgmt']
BASIC=['EnhancedStorage','BitLocker','Bitlocker-Utilities','WebDAV-Redirector','Printing-InternetPrinting-Client','Printing-AdminTools-Collection','MSRDC-Infrastructure','DiskIo-QoS','PKIClient-PSH-Cmdlets']
ACTIONS={}
def recipe8():
    head=pe8.HEADER.replace('__MODEL__',MODEL).replace('__REF__',MARK8)
    lines=[head,r'%D% /Mount-Image /ImageFile:R:\QA.WIM /Index:1 /MountDir:R:\mount /LogPath:R:\logs\mount.log >R:\logs\mount.txt 2>&1 || goto fail']
    def step(tag,operation,exact=False):
        ok(re.fullmatch('[a-z0-9-]{1,44}',tag) and tag not in ACTIONS,'tag')
        ACTIONS[tag]=operation
        lines.extend([r'%OFF% '+operation+r' /LogPath:R:\logs\%s.log >R:\logs\%s.txt 2>&1'%(tag,tag),'set "CODE=%errorlevel%"','echo '+tag+' %CODE% %time% >>%A%','echo '+tag+' %CODE% %time% >COM1'])
        if exact:lines.append('if not "%CODE%"=="0" goto reject')
    def table(q):step('table-'+q,'/Get-Features /Format:Table',True)
    def change(q,features,enable=True):
        ok(all(k in ROLE+TOOLS+DEP+BASIC for k in features),'allowed')
        step(q,('/Enable-Feature /All' if enable else '/Disable-Feature')+''.join(' /FeatureName:'+v for v in features)+' /NoRestart')
    step('edition','/Get-CurrentEdition',True)
    lines.extend([r'find "10.0.29716.1001" R:\logs\edition.txt >nul || goto reject',r'find "Current Edition : ServerDatacenter" R:\logs\edition.txt >nul || goto reject'])
    step('targets','/Get-TargetEditions',True)
    table('oem')
    for idx,item in enumerate(ROLE+TOOLS+DEP+KEEP):step('query-'+str(idx),'/Get-FeatureInfo /FeatureName:'+item)
    change('client-desktop',BASIC);table('desktop')
    change('enable-role',ROLE);table('role')
    change('enable-tools',TOOLS);table('tools')
    for when in ('enabled','restored'):
        if when=='restored':
            change('disable-tools',list(reversed(TOOLS)),False)
            change('disable-role',list(reversed(ROLE)),False)
            change('disable-deps',list(reversed(DEP)),False)
            table('restored')
        for fn in ('vmms.exe','virtmgmt.msc','vmconnect.exe','vmwp.exe','OptionalFeatures.exe'):
            lines.append('if exist "R:\\mount\\Windows\\System32\\'+fn+'" echo '+when+' '+fn+' >>%A%')
    lines.extend([r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\discard.log >R:\logs\discard.txt 2>&1 || goto fail','echo COMPLETE %time% >>%A%','echo COMPLETE %time% >COM1','wpeutil shutdown','exit /b 0',':reject',r'%D% /Unmount-Image /MountDir:R:\mount /Discard /LogPath:R:\logs\reject.log >R:\logs\reject.txt 2>&1',':fail','echo FAILED %time% >COM1','wpeutil shutdown','exit /b 9',''])
    body='\n'.join(lines)
    ok(not any(n in body.lower()for n in ('/online','/commit','/remove','/ignorecheck','/forceunsigned','reg add','reg delete','/productkey')),'isolated')
    return body,dict(original=SOURCE8,action=ACTIONS,role=ROLE,tools=TOOLS,requirements=DEP,keepOff=KEEP[:2])
def trial8(run,boot,pin,model=MODEL,medium=IEC8,mediumPin=DATA['iso_sha256'],sourcePin=SOURCE8,gb=24,limit=3000):
    ok(re.fullmatch('run[0-9]{2}',run)and re.fullmatch('boot[0-9]{2}',boot),'trial')
    entry=HOME/boot;disc=entry/'isolated.iso';spec=j(entry/'verified.json',pin)
    ok(spec['media']==model and spec['script']==h(entry/'src/QA6.CMD') and spec['panel']==h(HOME/'panel.py')and spec['app']['program']==h(Path(sys.argv[0]).resolve()),'boot binding')
    memory();space(D,16)
    with ExitStack()as ctx:
        checked={p:acquire(ctx,p,pin0)for p,pin0 in [*vm.LOCK.items(),(disc,spec['iso']),(medium,mediumPin)]}
        d=mkdir(STUDY/run);a=mkdir(D/'sxs6'/('hv08'+run))
        vars=a/'vars.fd';write(vars,read(vm.VAR,vm.LOCK[vm.VAR]))
        disk=a/'work.qcow2'
        vm.command([vm.IMG,'create','-q','-f','qcow2',disk,str(gb)+'G'],a)
        b=json.loads(vm.command([vm.IMG,'info','-f','qcow2','--output=json',disk],a))
        ok(b['virtual-size']==gb*GIB and b['format']=='qcow2'and 'backing-filename'not in b and disk.stat().st_size<1024**2,'fresh virtual disk')
        uid=str(uuid.uuid4());args=job(d,uid,model,disk,vars,disc,medium,6144,4)
        ok(args[args.index('-nic')+1]=='none' and args[args.index('-display')+1]=='none'and not any('PhysicalDrive'in k for k in args),'isolated')
        plan=write(d/'plan.json',dict(boot=boot,stamp=utc(),iso=pin,files=sourcePin,app=srcset(),name=run,guest=uid,model=model,disk=str(disk),fresh=h(disk),format=b,args=args))
        rc,start=execute(d,args,plan,limit)
        ok(all(sig(p)==v for p,v in checked.items()),'locked source')
        serial=d/'serial.log'
        state=write(d/'exit.json',dict(at=utc(),start=start,plan=plan,rc=rc,stderr=h(d/'stderr.log'),serial=h(serial),bytes=disk.stat().st_size,vars=h(vars),stat=sig(disk),complete=b'COMPLETE 'in read(serial)))
        print(utc(),state,read(serial)[-415:],flush=True)
        ok(rc==0 and b'COMPLETE 'in read(serial),'incomplete')
if __name__=='__main__':
    if sys.argv[1:]==['boot']:pe8.build('boot08',MODEL,*recipe8())
    elif sys.argv[1]=='test':
        body,m=recipe8();ok(read(HOME/'boot08/src/QA6.CMD')==body.replace('\n','\r\n').encode('ascii')and j(HOME/'boot08/verified.json',sys.argv[2])['scenarios']==m,'recipe')
        trial8('run01','boot08',sys.argv[2])
    else:raise ValueError('action')
