"""Server 29716.1001. One clean index, never inherit a client registry or disk."""
from pathlib import Path
import sys,collections,ctypes as c
sys.path.insert(0,str(Path(__file__).resolve().parent))
import lineage as ln
from base8 import *
import audit,catalog,preferences,programs,offline_hive as oh
from preferences import Hive
SV=ln.HOME
SRC=ln.BASE3
BS=ln.IN/'converted';SR=ln.IN/'server'
B3='11391daf8c6d24b3e41507b6472d68303ff0ef79d8c46900fdaf259a69ab363f'
B0='cc8ba7fa034efacf555acc277e6103b91eb83d86b28855bc3e9540efd42d3abb'
BIND='f2782c473275952925459f13cf507c8bfa48f07e49f2ec47fa407b1bd3817cd8'
T0=j(BS/'verified.json',B3);TS=j(SR/'verified.json',B0)
ok(T0['sha256']==ln.ORIG3 and TS['sha256']==ln.ORIG and T0['edition']['BuildLabEx']==TS['edition']['BuildLabEx']=='29716.1001.amd64fre.rs_flight.261118-1651','same lab')
ok(T0['edition']['EditionID']=='IoTEnterprise' and TS['edition']['EditionID']=='ServerDatacenter','pre-existing conversion')
ok(not any(T0['registration'][k]for k in ['Applications','Staged','InboxApplications']),'UI removed in original v3')
ok(h(B/'catalog.py')=='c0cae8f519cc47d28e37074021b28704c6adf9656a718d6fd0ca2fb9b59760ea' and h(B/'programs.py')=='be98e4c54118de53d6b9fe673d92d959e196ef833dc0a804d82ec24886075247','search recipe')
APP=V/'desktop/r02'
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
    rows,groups,canon=audit.prior.compare.read_inventory(BS/'wim-inventory.jsonl.gz',T0['inventory'])
    ok(len(rows)==T0['paths'] and canon==T0['canonical'],'sealed base index')
    return rows,groups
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
                # The converted image has its own associations, Notepad3 and container configuration.
                if i in range(17,44):continue
            if number==3 and loc==M and op['key'].startswith(preferences.UX):continue
            key=op['key'];n=op['name']
            tasks[key,n]=op['after']
    if loc==M:
        for key in programs.ROOTS:tasks[key,programs.VALUE]=dict(type=1,data=programs.URL)
        tasks[r'Policies\Microsoft\WindowsStore','AutoDownload']=None
    src=BS/name;ref=SR/name
    ok(h(src)==T0['files'][loc]['sha256'] and h(ref)==TS['files'][loc]['sha256'],'registered inputs')
    with Hive(src)as hv,Hive(ref)as orig:
        if loc==SYS:
            for svc in ('AppXSvc','UsoSvc','WaaSMedicSvc','StorSvc','iphlpsvc'):
                key='ControlSet001\\Services\\'+svc
                for n in ('Start','DelayedAutoStart'):
                    val=orig.read(key,n)
                    if val is not None:tasks[key,n]=val
        if loc==M:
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
        proof=hv.export(dest/name)
    with Hive(dest/name) as f,Hive(src)as before:
        for (key,n),val in tasks.items():
            if loc==SYS and n=='Start'and before.get(key,n)is None:continue
            ok(f.read(key,n)==val,('readback',key,n))
        for key in drop:
            with f.key(key,optional=True)as v:ok(not v,'original shell registration')
        if loc==M:
            for n,expected in T0['edition'].items():ok(f.get(r'Microsoft\Windows NT\CurrentVersion',n)==expected,'original identity')
            ok(f.get(preferences.EX,'SettingsPageVisibility')==catalog.policy()[1]and f.get(r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA')==0,'visibility and UAC')
            for key in ('InboxApplications','Applications','Staged','Deprovisioned'):
                k='Microsoft\\Windows\\CurrentVersion\\Appx\\AppxAllUserStore\\'+key
                a,b=[set(t.children(k))for t in (before,f)]
                ok(not b-a and all(k+'\\'+x in drop for x in a-b),'package integrity')
        if loc==SYS:
            for svc in ('TrustedInstaller','TextInputManagementService','InstallService','ClipSVC','BITS','wuauserv','DoSvc','AppXSvc'):
                k='ControlSet001\\Services\\'+svc
                ok(f.get(k,'Start')==orig_start(ref,k)in(2,3),svc)
    ok(h(src)==proof['original']and h(dest/name)==proof['new'],'hive origin')
    return proof
def orig_start(src,key):
    with Hive(src)as hv:return hv.get(key,'Start')
def build(label):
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
        data,desc=catalog.select(loc)
        files[loc]=desc;put(out/Path(loc).name,data)
    ids=set.union(*(set(v['dropped'])for v in files.values()))
    ok(len(ids)==177 and len(rec['kept'])==9,'search exclusions')
    changes={k:settings(out,k)for k in (M,U,SYS)}
    proof=dict(utc=utc(),label=label,converted=B3,server=B0,source=ln.ORIG3,generator=h(Path(__file__)),recipes={str(k):v for k,v in PLAN},catalog=files,exclude=sorted(ids),programs=rec,changes=changes,pages=catalog.policy()[1])
    pin=write(out/'verified.json',proof)
    print(utc(),pin,[(k,len(v['operations']))for k,v in changes.items()],len(ids))
if __name__=='__main__':build(*sys.argv[1:])
