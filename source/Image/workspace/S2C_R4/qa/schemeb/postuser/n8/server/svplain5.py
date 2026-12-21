"""Server 29716.1001. One clean index, never inherit a client registry or disk."""
from pathlib import Path
import sys,collections,ctypes as c
sys.path.insert(0,str(Path(__file__).resolve().parent))
import lineage as ln
import serviced as sdk
from base8 import *
import audit,catalog,preferences,programs,offline_hive as oh
from preferences import Hive
SV=ln.HOME
ok(h(SV/'feedback4.py')=='ac95fc73467c5b546dea74e34930a6073a819a630ca2cc7cab95bb8025ed78ca','feedback module')
import feedback4 as fb
ok(h(SV/'runtime5.py')=='cb1dc1e902717a5d0dddebba31596eaca9b57ae09ee7033985efeeef232f8352','offline web runtime recipe')
import runtime5 as runtime
sys.path.insert(0,str(V/'rebuild'))
import validate as projected
SERV='d7341bd52bb3ca7ba542c9ddcabaced2d6519ced0d6be0edf23e98c3dcad7d68'
RESTORED=j(projected.STAGE/'validated.json',SERV)
SRC=projected.IMAGE
SOURCE2=projected.ARCHIVE
ok(RESTORED['script']==h(V/'rebuild/validate.py') and RESTORED['base']==sdk.INHASH and RESTORED['sha256']==SOURCE2 and RESTORED['image']==str(SRC)and RESTORED['origin']==ln.ORIG,'original bytes and names')
PROTECTED=dict(projected.CV['counts'],WinSxS=52684)
SERVICING=r'Microsoft\Windows\CurrentVersion\Policies\Servicing'
NO_REPO=V/'rebuild/no-offline-repository.json'
ACCEPT=j(sdk.Q/'accept.json','ff7357f74d553181f48246aa7e7c12496f6239632674c515fad698428a6fb039')
ok(ACCEPT['code']==h(SV/'serviced.py') and ACCEPT['directInput']==sdk.INHASH and ACCEPT['provenance']==sdk.PROV,'servicing proof')
CP=sdk.CP
BS=ln.IN/'converted';SR=ln.IN/'server'
B3='11391daf8c6d24b3e41507b6472d68303ff0ef79d8c46900fdaf259a69ab363f'
B0='cc8ba7fa034efacf555acc277e6103b91eb83d86b28855bc3e9540efd42d3abb'
if __name__!='__main__':
    from binding5 import BIND
    ok(h(V/'desktop/r04/binding.json')==BIND and j(V/'desktop/r04/binding.json',BIND)['inputs']=='9950b35ca173e352f463f629bc8f2beb610c3ceb60041786ef4633432d2a005e','verified r04')
T0=j(BS/'verified.json',B3);TS=j(SR/'verified.json',B0)
ok(T0['sha256']==ln.ORIG3 and TS['sha256']==ln.ORIG and T0['edition']['BuildLabEx']==TS['edition']['BuildLabEx']=='29716.1001.amd64fre.rs_flight.261118-1651','same lab')
ok(T0['edition']['EditionID']=='IoTEnterprise' and TS['edition']['EditionID']=='ServerDatacenter','pre-existing conversion')
ok(not any(T0['registration'][k]for k in ['Applications','Staged','InboxApplications']),'UI removed in original v3')
ok(h(B/'catalog.py')=='c0cae8f519cc47d28e37074021b28704c6adf9656a718d6fd0ca2fb9b59760ea' and h(B/'programs.py')=='be98e4c54118de53d6b9fe673d92d959e196ef833dc0a804d82ec24886075247','search recipe')
APP=V/'desktop/r04'
OLDPLAN=R/'evidence/schemeb/r4nn29716/staging/prep02'
PLAN=[(OLDPLAN/'heir.json','40178a8e4a79329273b9e2fe517346e670974dc7d28b5518483b0d9879a88519'),
      (OLDPLAN/'registry.json','837aa79c16d40d9f703a1263a92f33e22af82606d00df08cf4d9165c76424238'),
      (P/'visibility/hives01/delta.json','897259b621d13c8b33679f90962f43ef19ab5c9b5a875fe8eb2200db406ee87f'),
      (V/'clean01/preferences/changes.json','2643da6dc479c98464fd6ee9372fcbd810dc97e2f90fd1098aae02e51c22ee3e')]
S2C='/Program Files/S2C'
FOD=S2C+'/FOD29716'
WINRE='/Windows/System32/Recovery/winre.wim'
PROGS=[SHELL,ARGUS,'/Windows/SysWOW64/explorer.exe','/Windows/SysWOW64/Taskmgr.exe','/Windows/System32/rex-ext-host.exe']
DESKTOP=['/Windows/SystemApps/'+s+'_cw5n1h2txyewy'for s in ('Microsoft.Windows.StartMenuExperienceHost','MicrosoftWindows.Client.FileExp')]
def folder(label):
    ok(re.fullmatch('sv[0-9]{2}',label),'server edition build')
    return SV/label
def input3(q,pin):
    rec={k.replace(chr(92),'/'):v for k,v in T0['files'].items()}[q]
    ok(rec['sha256']==pin and Path(q).name==rec['file'],q)
    return read(BS/rec['file'],pin)
def inv():
    items,groups,canon=audit.prior.compare.read_inventory(projected.STAGE/'wim-inventory.jsonl.gz',RESTORED['inventory'])
    ok(len(items)==RESTORED['paths']==125776 and len(groups)==RESTORED['groups']==29997 and canon==RESTORED['canonical'],'complete source')
    return items,groups
def parent(hv,key):
    parts=key.split('\\')
    for i in range(1,len(parts)+1):
        p='\\'.join(parts[:i])
        with hv.key(p,optional=True)as exists:
            if exists: continue
        with hv.key(p,create=True):pass
def apply_value(hv,key,name,val):
    if val is None:
        hv.remove(key,name);return
    if hv.read(key,name)==val:return
    parent(hv,key)
    if val['type']in (1,2,4,7):
        hv.set(key,name,val['data'],val['type']);return
    ok(val['type']==3 and name=='Triggers' and key.startswith(r'Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tasks'+'\\'),'only original app update task data')
    old=hv.read(key,name)
    raw=bytes.fromhex(val['data'][4:]);before=bytes.fromhex(old['data'][4:])
    ok(len(before)==len(raw)in(616,248) and [i for i,x in enumerate(raw)if before[i]!=x]==[42]and raw[42]==before[42]+64,'original Store scan schedule')
    with hv.key(key)as k:
        oh.check(oh.write_val(k,name,3,c.create_string_buffer(raw),len(raw)),'restore Store schedule from Server')
    ok(hv.read(key,name)==val,'schedule readback')
    hv.ops.append(dict(key=key,name=name,before=old,after=val))
def settings(dest,loc):
    name=Path(loc).name
    tasks={};drop=[]
    for number,(p,pin) in enumerate(PLAN):
        rec=j(p,pin)
        items=rec.get('changes',rec.get('outputs',{})).get(loc,{}).get('operations',[])
        for i,op in enumerate(items):
            if number==0 and loc==M:
                if i<4:
                    ok(op.get('removed_key')and any(x.split('/')[-1].split('_')[0] in op['key']for x in DESKTOP),'replaced shell')
                    drop.append(op['key']);continue
                # The converted image has its own associations, Notepad3.
                if i in range(19,44):continue
            if number==3 and loc==M and op['key'].startswith(preferences.UX):continue
            key=op['key'];n=op['name']
            if loc==M and key==SERVICING and n=='LocalSourcePath':
                ok(op['before']is None and op['after']==dict(type=2,data=r'C:\Program Files\S2C\FOD29716'),'retired repository path')
                continue
            tasks[key,n]=op['after']
    if loc==M:
        fb.extend(tasks)
        for key in programs.ROOTS:tasks[key,programs.VALUE]=dict(type=1,data=programs.URL)
        tasks[r'Policies\Microsoft\WindowsStore','AutoDownload']=None
        tasks[r'Microsoft\Windows NT\CurrentVersion\Schedule\Maintenance','MaintenanceDisabled']=None
    src=Path(sdk.BASIS['files'][loc]['path']);ref=SR/name
    ok(h(src)==sdk.BASIS['files'][loc]['sha256'] and h(ref)==TS['files'][loc]['sha256'],'registered inputs')
    with Hive(src)as hv,Hive(ref)as orig:
        if loc==SYS:
            for svc in ('AppXSvc','UsoSvc','WaaSMedicSvc','StorSvc','iphlpsvc','SensorService','XblAuthManager','DisplayEnhancementService','GraphicsPerfSvc'):
                key='ControlSet001\\Services\\'+svc
                for n in ('Start','DelayedAutoStart'):
                    val=orig.read(key,n)
                    if val is not None:tasks[key,n]=val
        if loc==M:
            ok(hv.read(SERVICING,'LocalSourcePath')is None,'empty source setting')
            for key in programs.ROOTS:ok(hv.get(key,programs.VALUE)=='Internal','stock tasks')
            ok(hv.get(r'Policies\Microsoft\WindowsStore','AutoDownload')==2 and orig.get(r'Policies\Microsoft\WindowsStore','AutoDownload')is None,'Store policy')
            sched=r'Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache'
            for scan in ('ScanForUpdates','ScanForUpdatesAsUser'):
                path='\\Microsoft\\Windows\\InstallService\\'+scan
                tree=sched+'\\Tree'+path
                gid=orig.get(tree,'Id')
                ok(gid and gid==hv.get(tree,'Id'),'same installed task')
                key=sched+'\\Tasks\\'+gid
                ok(orig.get(key,'Path')==hv.get(key,'Path')==path and all(orig.get(key,n)==hv.get(key,n)for n in ('Hash','Actions','URI')),'same Store task')
                tasks[key,'Triggers']=orig.read(key,'Triggers')
        for key in drop:hv.remove_key(key)
        for (key,n),val in tasks.items():
            if loc==SYS and n=='Start'and hv.get(key,n)is None:continue
            apply_value(hv,key,n,val)
        runtime.apply(hv,loc)
        proof=hv.export(dest/name)
    with Hive(dest/name) as f,Hive(src)as before:
        runtime.expect(f,loc,before=False)
        for (key,n),val in tasks.items():
            if loc==SYS and n=='Start'and before.get(key,n)is None:continue
            ok(f.read(key,n)==val,('readback',key,n))
        for key in drop:
            with f.key(key,optional=True)as v:ok(not v,'original shell registration')
        if loc==M:
            ok(f.read(SERVICING,'LocalSourcePath')is None and 'fod29716'.encode('utf-16le')not in read(dest/name).lower(),'no alternate component repository')
            group=r'Microsoft\Windows NT\CurrentVersion\Containers\Policy'
            ok(f.get(group,'Profile')=='{9B35C9B4-3E67-4D0C-A5C7-2C7C6D24A8F1}' and f.get(group+r'\D285CF5B-E55D-4A7A-AF84-5C675F95A38C\9B35C9B4-3E67-4D0C-A5C7-2C7C6D24A8F1','IsVisible')==0,'system banner')
            for n,expected in T0['edition'].items():ok(f.get(r'Microsoft\Windows NT\CurrentVersion',n)==expected,'original identity')
            fb.verify(f)
            ok(f.get(preferences.EX,'SettingsPageVisibility')==fb.POLICY and f.get(r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA')==0,'visibility and UAC')
            for key in ('InboxApplications','Applications','Staged','Deprovisioned'):
                k='Microsoft\\Windows\\CurrentVersion\\Appx\\AppxAllUserStore\\'+key
                a,b=[set(t.children(k))for t in (before,f)]
                ok(not b-a and all(k+'\\'+x in drop for x in a-b),'package integrity')
        if loc==SYS:
            for svc in ('SensorService','DisplayEnhancementService','GraphicsPerfSvc','XblAuthManager'):
                reg='ControlSet001\\Services\\'+svc
                ok(before.get(reg,'Start')==4 and f.get(reg,'Start')==3 and before.children(reg+'\\TriggerInfo')==f.children(reg+'\\TriggerInfo'),svc)
            ok(len(f.children(r'ControlSet001\Services\SensorService\TriggerInfo'))==8,'power service triggers')
            for svc in ('TrustedInstaller','TextInputManagementService','InstallService','ClipSVC','BITS','wuauserv','DoSvc','AppXSvc'):
                k='ControlSet001\\Services\\'+svc
                ok(f.get(k,'Start')==orig_start(ref,k)in(2,3),svc)
    ok(h(src)==proof['original']and h(dest/name)==proof['new'],'hive origin')
    return proof
def orig_start(src,key):
    with Hive(src)as hv:return hv.get(key,'Start')
def build(label):
    ok(label in ('sv05',),'new conversion only')
    d=folder(label)
    if not d.exists():mkdir(d)
    out=d/'profile'
    if not out.exists():mkdir(out)
    real(out,True);ok(not(out/'verified.json').exists(),'closed profile')
    def put(f,raw):
        if not f.exists():write(f,raw)
        ok(read(f)==raw,'interrupted output '+str(f))
    catalog.extract=programs.extract=input3
    xml,rec=programs.project()
    put(out/Path(programs.TASK).name,xml)
    files={}
    for loc in catalog.NAMES:
        data,desc=fb.select(loc)
        files[loc]=desc;put(out/Path(loc).name,data)
    ids=set.union(*(set(v['dropped'])for v in files.values()))
    ok(len(ids)==186 and len(rec['kept'])==9,'search exclusions')
    changes={k:settings(out,k)for k in (M,U,SYS)}
    proof=dict(utc=utc(),label=label,converted=B3,server=B0,source=ln.ORIG3,directInput=SOURCE2,servicing=SERV,generator=h(Path(__file__)),recipes={str(k):v for k,v in PLAN},catalog=files,exclude=sorted(ids),programs=rec,changes=changes,pages=fb.POLICY)
    runtime.review(proof,fb)
    proof['packagesSupplied']=0
    pin=write(out/'verified.json',proof)
    print(utc(),pin,[(k,len(v['operations']))for k,v in changes.items()],len(ids))
if __name__=='__main__':build(*sys.argv[1:])
