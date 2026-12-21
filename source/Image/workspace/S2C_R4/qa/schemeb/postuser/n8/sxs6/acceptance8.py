"""Verify active tests against the actual WIM. The interactive QA and the two independent HCS test disks are kept distinct."""
from pathlib import Path
import sys,json,hashlib
sys.path.insert(0,str(Path(__file__).resolve().parent))
from publication8 import *
LAB=P/'osai8/sxs6/hv-role/nested8'
TRIAL=LAB/'sv08b'
CYCLE=LAB/'sv08c'
CASES9={TRIAL:'c97728118449853cb779b5ffa236d8ca7daf5835bb5703ac929b5653133b9aee',CYCLE:'8a26b19b2a9c5b31e3d8c57c74951c9732dc39f6a1f5fb1786bbb7b767021337'}
DISK='e572a1dd63deabc44269553de15aa1a5c97e5b70f5391484d1dedd2970565cdf'
BASE=j(HOME/'sv08/comparison.json',CHECKED)
STATE=BASE['states']
SELECT=['Microsoft-Hyper-V','Microsoft-Hyper-V-Offline','Microsoft-Hyper-V-Online',
        'Microsoft-Hyper-V-Management-Clients','Microsoft-Hyper-V-Management-PowerShell',
        'RSAT-Hyper-V-Tools-Feature','ServerManager-Core-RSAT','ServerManager-Core-RSAT-Role-Tools']
UP={k:'Enabled'if k in SELECT else v for k,v in STATE.items()}
ok(len(STATE)==151 and len(UP)==151 and all(STATE[k]=='Disabled'for k in SELECT),'installed default')
def inputs(d):
    src=j(d/'prepared.json',CASES9[d])['source']
    iso=j(STUDY8/'sv08b/source.json',DISK)
    ok(src['sourceMeta']==DISK and src['verified']==BASE['release']and src['wim']==BASE['releaseSha256']==iso['sha256'] and src['isoHash']==iso['iso_sha256'],'WIM and disk')
    ok(src['storqosflt']==2 and src['answerHash']==a.N6_IN and src['count']==151 and src['edition']=='IoTEnterprise','baseline')
    return src
def phase(d,name,number,expected,extra=None):
    src=inputs(d);folder=d/f'stage{number:02d}';p=folder/(name+'.json');rec=j(p,extra) if extra else j(p)
    ok(rec['admin']and rec['phase']==name and rec['ok']and rec['sku']=='IoTEnterprise'and rec['build'].startswith('29716.1001.')and rec['source']==src['wim']and rec['token']==src['token'],'phase '+name)
    ok(j(folder/'configuration.json')['document']['VirtualMachine']['ComputeTopology']['Processor']['ExposeVirtualizationExtensions'],'CPU capability')
    ok(('S2C-QA-END-'+name+'-0').encode() in read(folder/'uart.log'),'completion '+name)
    ok(rec['table']==expected and len(rec['table'])==151 and rec['storage']==2,'state table '+name)
    out=dict(stage=d.name+'/'+folder.name,receipt=h(p),audit=h(folder/'ok.json'),boot=rec['boot'],services=rec['services'],changed=sorted(k for k in STATE if rec['table'][k]!=STATE[k]),features=len(rec['table']),operations=[dict(step=z['step'],code=z['code'])for z in rec['dism']])
    return rec,out
def running():
    doc,w,_=preflight()
    pre,entry=phase(TRIAL,'enable',2,STATE,'e776f0bc53ea4dff68048123d07c2791c388c79c868bafdc74d312595d97bb3f')
    window=pre['optional']
    ok(window['table']==STATE and window['cancelled']and window['visible']and window['enabled']and window['closed']and not window['toggleAttempt'],'native UI')
    ok(len(window['related'])==3 and all(k['enabled']and not k['offscreen']for k in window['related']),'roles visible')
    ok(h(TRIAL/'stage02/optional-before.png')==window['frames']['before']['sha256'],'feature screenshot')
    one,a1=phase(TRIAL,'one',3,UP,'4ae9525aed3db27e2abcecf772762469420ebb9fb08bf94711126e50583d6677')
    two,a2=phase(TRIAL,'two',4,UP,'4072b071ddd1d07734ec87ba18e01c4a061694157dd955405b246add1f0ac2e7')
    ok(len({pre['boot'],one['boot'],two['boot']})==3 and one['vmId']==two['vmId']and one['diskAfter']==two['diskBefore'],'same second-generation guest after host restart')
    m=one['manager']
    ok(m['ok']and m['title']=='Hyper-V 管理器'and m['class']=='MMCMainFrame'and m['responding']and m['visible']and m['closed']and m['api']and m['wmi']and m['frame']==h(TRIAL/'stage03/manager.png'),'manager')
    boots=[]
    for name,step,r,e in [('one',3,one,a1),('two',4,two,a2)]:
        path=TRIAL/f'stage{step:02d}'/('L2'+name+'.txt');content=read(path)
        ok(b'10.0.29716.1001'in content and ('GUEST_READY '+r['token']+' '+name.upper()).encode()in content,'inside guest')
        ok(r['wmi']and r['localModuleApi']and r['services']=={'vmms':True,'vmcompute':True}and r['childStopped']and r['secureBoot']=='On'and r['generation']==2 and r['network']==0,'host and guest')
        samples=[x['state']for x in r['samples']];ok('Running'in samples and samples[-1]=='Off' and r['diskBefore']!=r['diskAfter'],'child boot')
        boots.append(dict(host=e,heartbeat=h(path),samples=samples,childReady=True,guestBuild='10.0.29716.1001',generation=2,secureBoot=True,networkConnections=0,childStopped=True))
    fail=j(TRIAL/'stage05/restore.json','a58e6dd3fd9a84ee55e0d025bd94291f128ef8b0c023eedb0631b813a602b554')
    ok(not fail['ok']and not fail['dism'] and '确认'in fail['failure']['message'],'auxiliary cleanup confirmation')
    return dict(source=w['imageSha256'],wimVerified=doc['release'],control=doc['qa'],nativeControl=IMGS,nativeDialog=dict(screenshot=window['frames']['before']['sha256'],accessible=window['related'],toggleTested=False,cancelUnchanged=True),switchMethod='DISM',started=entry,boots=boots,manager=dict(title=m['title'],api=m['api'],wmi=m['wmi'],responding=m['responding'],image=m['frame']),firstRunCleanupConfirmation=True,firstRunAttemptedDisable=False)
def toggled():
    e,a=phase(CYCLE,'enable',2,STATE)
    o,b=phase(CYCLE,'restore',3,UP)
    f,c=phase(CYCLE,'final',4,STATE)
    ok(len({e['boot'],o['boot'],f['boot']})==3 and f['restored'] and not f['changed'],'three separate Windows boots')
    ok(o['services']=={'vmms':True,'vmcompute':True}and not e['services']['vmms']and not f['services']['vmms'],'VMMS transition')
    ok([n['step']for n in e['dism']]==['role-on','tools-on']and [n['step']for n in o['dism']]==['tools-off','role-off','parents-off']and all(n['code']in (0,3010)for n in e['dism']+o['dism']),'service operations')
    return dict(first=a,enabledAfterReboot=b,disabledAfterReboot=c,enabled=sorted(SELECT),changedAfterCycle=[],exactOriginalTable=True)
def run(mode):
    rr=running()
    print('running',rr['source'],len(rr['boots']),rr['manager']['title'],flush=True)
    if mode=='cycle':
        rr['toggle']=toggled()
        rr['program']=h(Path(__file__))
        print('accepted',persistence(PROOFDIR,'windows.json',rr),rr['toggle']['disabledAfterReboot'],flush=True)
if __name__=='__main__':run(*sys.argv[1:])
