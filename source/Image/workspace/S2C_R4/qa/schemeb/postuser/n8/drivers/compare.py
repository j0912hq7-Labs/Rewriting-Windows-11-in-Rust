"""Inventory client, converted candidate and server without mounting or changing any image."""
from pathlib import Path
import sys,os,collections,re,hashlib,csv,io,gzip,json
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'server'))
import lineage as ln
from base8 import *
from preferences import Hive
ok(__debug__ and HERE==V/'drivers'and sys.flags.isolated and sys.dont_write_bytecode,'repository')
PINS={
 'customer':('33feffc69f08799555fe9dfa226b67559bf892d8b1b9850ef8b18dfa80771c00','a94e3fa7eb1fb2194731b320b0c98f2d37cfd0bd0fd570ae9d7f4a2b002812fc','0bb0fb6ffa920311978de9aef5e1ed9a3d80afc2154f72fc687c6d213d9fc601'),
 'reference':('c865e55836b11823fd7f5e21adf5ad026686f63f61b53e1ebab31708a335bed4','16dba004141b1fbae266f8c8f546c3701d0b2ccdea6ea6b988bbacab416b5e16','48deb175060ea05fd7f51e9e9bd7f998c32fabc23ed98b7c8efb428610ca1998'),
 'professional':('395427e19affada296705fe39fc27afa192187e6b5cc01edca4f908521952dfb','af24f6ec990ed92b09c6a4d39d9d22351b280c975077c1cad2fc1fe73c0c0448','3122b6d70524a9da67d0dbde1a621e28dc4457373ceb4dc8a4f09c4ed9df8986')}
DIR='/windows/system32/driverstore/filerepository/'
INF='/windows/inf/'
SYSLOC='/windows/system32/drivers/'
NATIVE=j(ln.IN/'server/verified.json','cc8ba7fa034efacf555acc277e6103b91eb83d86b28855bc3e9540efd42d3abb')
def norm(s):return s.casefold().replace('\\','/')
def read_tree(folder,pin):
    f=folder/'wim-inventory.jsonl.gz'
    ok(h(f)==pin,folder)
    with gzip.open(f)as gz:
        for line in gz:
            v=json.loads(line)
            ok(len(v)==9,'inventory')
            if not v[1]&16:yield norm(v[0]),v
def emit(f,data):
    if isinstance(data,str):data=data.encode('utf8')
    if not isinstance(data,bytes):data=enc(data)
    if not f.exists():write(f,data)
    ok(read(f)==data,'changed '+str(f))
    return digest(data)
def csvfile(name,rows):
    buf=io.StringIO(newline='')
    writer=csv.writer(buf);writer.writerows(rows)
    return emit(HERE/name,buf.getvalue().encode('utf-8-sig'))
def service_type(s):
    return s in (1,2,8)
def keyhash(v):
    plain=[(s[1],s[2])for s in v[7]if s[0]=='Unnamed data stream:']
    return tuple(plain[0])if plain else (None,0)
def material(name):
    p=HERE/name if name in PINS else ln.IN/'server'
    meta=j(p/'source.json',PINS[name][0]) if name in PINS else NATIVE
    rows={};inf=set();active=set();drivers=set();packages=collections.defaultdict(dict);byname=collections.defaultdict(list)
    for path,rec in read_tree(p,meta['inventory']):
        tail=path.rsplit('/',1)[-1]
        if tail.endswith(('.sys','.inf','.cat')):byname[tail].append(path)
        if path.startswith(DIR)and '/'in path[len(DIR):]:
            package,sub=path[len(DIR):].split('/',1)
            packages[package][sub]=keyhash(rec)
            if sub.endswith('.inf'):inf.add(tail)
        if path.startswith(INF)and path.endswith('.inf'):active.add(tail)
        if path.startswith(SYSLOC)and path.endswith('.sys'):drivers.add(tail)
        if path.startswith((DIR,INF,SYSLOC))or path in ('/windows/system32/config/system','/windows/system32/config/drivers'):rows[path]=rec
    base=dict(sha256=meta['sha256'],files_in_packages=sum(map(len,packages.values())),metadata_in_repository=sum(1 for key in rows if key.startswith(DIR)and '/'not in key[len(DIR):]),distinct_infs=len(inf),inf_files=len(active),active_sys=len(drivers),directories=len(packages))
    reg={};services={};buses={};activeIssues=[];counts={}
    if name in PINS:
        base.update({k:meta[k]for k in ('build','edition','branch')})
        for hive,pin in zip(('DRIVERS','SYSTEM'),PINS[name][1:]):
            source=p/hive;ok(h(source)==pin,'binding '+hive)
            ok(keyhash(rows['/windows/system32/config/'+hive.lower()])==('0x'+hashlib.sha1(read(source)).hexdigest(),source.stat().st_size),'hive and image')
            with Hive(source)as hv:
                key=r'DriverDatabase\DriverInfFiles'
                pk=set(x.lower()for x in hv.children(r'DriverDatabase\DriverPackages'))
                for n in hv.children(key):
                    status=hv.get(key+'\\'+n,'Active','').casefold()
                    reg[n.lower()]={'hive':hive,'active':status,'registered':status in pk,'present':n.lower()in packages.get(status,{}),'published':n.lower()in active}
                    if not all(reg[n.lower()][k]for k in ('registered','present','published')):activeIssues.append([n,status,hive])
                buses[hive]={}
                for bus in hv.children(r'DriverDatabase\DeviceIds'):
                    ids=hv.children('DriverDatabase\\DeviceIds\\'+bus)
                    buses[hive][bus.lower()]=set(x.lower()for x in ids)
                counts[hive]=dict(registrations=len(hv.children(key)),packages=len(pk),buses=len(buses[hive]),subkeys=sum(len(v)for v in buses[hive].values()))
                if hive=='SYSTEM':
                    sk=r'ControlSet001\Services'
                    for svc in hv.children(sk):
                        sub=sk+'\\'+svc
                        ty=hv.get(sub,'Type',0)
                        if service_type(ty):services[svc.lower()]=dict(type=ty,start=hv.get(sub,'Start'),image=hv.get(sub,'ImagePath',''))
        base.update(registry=counts,activeRegErrors=activeIssues,driverServices=len(services))
    return dict(meta=meta,rows=rows,inf=inf,active=active,drivers=drivers,packages=packages,byname=byname,summary=base,db=reg,services=services,buses=buses)
def diff(a,b):
    missing=sorted(a['inf']-b['inf'])
    common=sorted(set(a['db'])&set(b['db']))
    ids=[];added=[]
    for hive in ('DRIVERS','SYSTEM'):
        for bus,u in a['buses'][hive].items():
            v=b['buses'][hive].get(bus,set())
            ids.extend((hive,bus,i)for i in sorted(u-v))
            added.extend((hive,bus,i)for i in sorted(v-u))
    changed=[];inside=[]
    for inf in common:
        n=a['db'][inf]['active'];m=b['db'][inf]['active']
        if n!=m:changed.append([inf,n,m])
        av=a['packages'].get(n,{});bv=b['packages'].get(m,{})
        if av!=bv:inside.append(dict(inf=inf,a=n,b=m,missing=sorted(set(av)-set(bv)),different=sorted(x for x in av if x in bv and av[x]!=bv[x])))
    return dict(missing=missing,extra=sorted(b['inf']-a['inf']),publishedMissing=sorted(a['active']-b['active']),criticalSys={s:b['byname'].get(s,[])for s in sorted(a['drivers']-b['drivers'])},missingRegistrations=sorted(set(a['db'])-set(b['db'])),changedNames=changed,changedContent=inside,missingDriverServices=sorted(set(a['services'])-set(b['services'])),common=len(common),idKeysMissing=sorted(ids),idKeysGained=sorted(added))
def parse(data):
    z=data.decode('utf-16')if data.startswith((b'\xff\xfe',b'\xfe\xff'))else data.decode('cp1252','replace')
    fields=collections.defaultdict(list);ids=set()
    for line in z.splitlines():
        k,sep,v=line.partition(';')[0].partition('=')
        k=k.strip().lower()
        if not sep:continue
        if k.startswith('catalogfile')or k in ['class','driverver','classguid','include','needs','addservice']:fields[k].append(v.strip())
        if '\\'in v and ',' in v and re.match('[A-Za-z._0-9%-]+,',v.strip()):
            for candidate in v.split(',')[1:]:
                if re.match(r'(?i)^\s*(pci|acpi|hid|usb|root|swd|bthenum|acpiproc|uwb|scsi|vmbus|uicc|hdaudio)\\',candidate):ids.add(candidate.strip())
    return dict(info=dict(fields),deviceExamples=sorted(ids)[:28])
def main():
    w=j(V/'server/sv02/wim/verified.json','0e6d05759ba79367f7b2c4139ecd1e21b35d9dd8807db0c68bb8b246657db9b7')
    a,b,c,s=[material(k)for k in ('reference','customer','professional','server')]
    ok(a['meta']['sha256']==SOURCE and b['meta']['sha256']==w['imageSha256'] and c['meta']['sha256']=='4e66a6615e5dde6513a8cbe15e1e353108ba44c918d10f62523ecfc22e73f034','selected images')
    comp=diff(a,b);compare2=diff(c,b)
    ok(comp['missing']==compare2['missing']==comp['missingRegistrations']==compare2['missingRegistrations']and len(comp['missing'])==19,'two independent client references')
    print('dual',len(comp['missing']),'other',len(comp['changedNames']),len(comp['changedContent']),'device keys',len(comp['idKeysMissing']),'unbound',len(b['summary']['activeRegErrors']),flush=True)
    info={};summary=[['INF','Class','Build','Store','Published','Database','Same INFs in Pro','Driver store entries','File bytes','Explicit catalog','Catalog in package','Catalog elsewhere']]
    guard=ln.audit.prior.module(ln.audit.prior.GUARD)
    with ExitStack()as stack:
        guard.handle(stack,CLIENT,False)
        for n in comp['missing']:
            ri=a['db'][n];key=ri['active'];pkg=a['packages'][key]
            parts=ln.redisk(CLIENT,INF+n)
            ok(keyhash(a['rows'][INF+n])==pkg[n]==('0x'+hashlib.sha1(parts).hexdigest(),len(parts)),'inf reread '+n)
            data=parse(parts);cats=[v for k,vs in data['info'].items()if k.startswith('catalogfile')for v in vs];direct=[p for p in pkg if p.endswith('.cat')]
            indirect={v:a['byname'].get(v.lower(),[])for v in cats}
            proequal=keyhash(c['rows'][INF+n])==pkg[n]
            data.update(source=ri,publishedSha256=digest(parts),sameProInf=proequal,repositoryFiles={k:dict(sha1=v[0],bytes=v[1])for k,v in pkg.items()},catalogs=direct,catalogPaths=indirect)
            info[n]=data
            summary.append([n,','.join(data['info'].get('class',[])),','.join(data['info'].get('driverver',[])),n in b['inf'],n in b['active'],ri['hive'],proequal,len(pkg),sum(v[1]for v in pkg.values()),','.join(cats),','.join(direct),bool(any(indirect.values()))])
    allrows=[['Name','IoT','Professional','Server','sv02','IoT-active','sv02-active','INF file same as client']]
    for inf in sorted(a['inf']|b['inf']|c['inf']|s['inf']):
        same='n/a'
        if INF+inf in a['rows'] and INF+inf in b['rows']:same=keyhash(a['rows'][INF+inf])==keyhash(b['rows'][INF+inf])
        allrows.append([inf,*[inf in q['inf']for q in [a,c,s,b]],a['db'].get(inf,{}).get('active',''),b['db'].get(inf,{}).get('active',''),same])
    tabs={'differences.csv':csvfile('differences.csv',summary),'matrix.csv':csvfile('matrix.csv',allrows)}
    audit=dict(source={k:v['summary'] for k,v in zip(('client1001','pro1013','server1001','sv02'),(a,c,s,b))},inherited=sorted(b['inf']-s['inf']),againstClient=comp,againstPro=compare2,details=info,tables=tabs,script=h(Path(__file__)),sourcePins=PINS)
    print('status',emit(HERE/'comparison.json',audit),'tables',tabs)
if __name__=='__main__':main()
