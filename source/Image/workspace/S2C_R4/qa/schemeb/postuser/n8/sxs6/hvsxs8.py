"""Audit the 144-package Server Hyper-V servicing graph. Export a signed-source control for independent tests, outside product staging."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvphase8 import *
LINKPIN='b358a4fb2fe7209ae868a118f3f8f4abde52ffe68f6083102ba93c5e5c36528b'
GRAPH=j(P/'search8/hv7-planning/service-links.json',LINKPIN)
CONTROL=F/'n8/hv08'
PLAN8=STUDY/'sxs'
ROOTNAMES=['microsoft-windows-coresystem-servermanager-core-package','microsoft-hyper-v-serveredition-package','hyperv-ux-ui-wrapper-package']
CLASSES={k for k in GRAPH['original']['components']}
PAIRS={x['name']:x for x in PLAN['roleClosure']['checks']}
ok(len(PAIRS)==288 and len(CLASSES)==445,'same OEM group')
def inventory(p,pin,field='inventory'):
    m=j(p/'verified.json',pin)
    q=p/'wim-inventory.jsonl.gz';ok(h(q)==m[field],'source inventory')
    with gzip.open(q,'rt',encoding='utf-8')as f:
        for line in f:yield json.loads(line)
def take(it):
    selected={};identities=set();manifests=set();components=set();links={};groups=collections.defaultdict(list)
    classes=collections.Counter()
    for x in it:
        if x[1]&16:continue
        p=x[0];s=p.lower().strip('\\').split('\\')
        if x[3]>1 and x[2]!=0:groups[x[2]].append(p.lower())
        if len(s)<4 or s[0]!='windows':continue
        if s[1:3]==['servicing','packages']and s[3]in PAIRS:
            loc=Path(p).name;kind='package';identities.add(loc.lower())
            cert=PAIRS[s[3]];ok(x[7][0][1].removeprefix('0x')==cert['sha1'] and x[7][0][2]==cert['bytes'],'signed catalog or MUM '+loc)
        elif s[1:3]==['winsxs','manifests']and s[3].endswith('.manifest')and s[3][:-9]in CLASSES:
            loc=Path(p).name;kind='manifest';manifests.add(s[3][:-9])
        elif s[1]=='winsxs'and s[2]in CLASSES:
            loc='/'.join(p.strip('\\').split('\\')[2:]);kind='content';components.add(s[2])
        else:continue
        ok(len(x[7])==1 and x[7][0][0]=='Unnamed data stream:'and x[7][0][2]>0 and not x[1]&1024,'ordinary file '+p)
        ok('..'not in Path(loc).parts and not any(i in loc for i in r':*?<>"|') and loc.lower() not in selected and loc.isascii() and p.isascii(),'name '+p)
        selected[loc.lower()]=dict(name=loc,source=p,kind=kind,bytes=x[7][0][2],sha1=x[7][0][1].removeprefix('0x'))
        classes[kind]+=1
        if x[3]>1:links[loc.lower()]=x[2]
    joined={k:sorted(groups[v])for k,v in links.items()}
    return dict(files=selected,kinds=dict(classes),packages=len(identities)//2,manifests=len(manifests),components=len(components),bytes=sum(x['bytes']for x in selected.values()),linkGroups=joined)
def delta(one,two):
    left=one['files'];right=two['files']
    missing=sorted(set(left)-set(right))
    changed=sorted(k for k in set(left)&set(right)if any(left[k][v]!=right[k][v]for v in ['bytes','sha1']))
    links={k:sorted(set(v)-set(two['linkGroups'].get(k,[])))for k,v in one['linkGroups'].items()if k in right}
    return dict(missing=missing,changed=changed,missingKinds=dict(collections.Counter(left[k]['kind']for k in missing)),lostLinks={k:v for k,v in links.items()if v})
def enumerate8():
    if not PLAN8.exists():mkdir(PLAN8)
    refs=[('server',REF,'cc8ba7fa034efacf555acc277e6103b91eb83d86b28855bc3e9540efd42d3abb'),('prior',REF.parent/'converted','11391daf8c6d24b3e41507b6472d68303ff0ef79d8c46900fdaf259a69ab363f'),('sv06',HOME/'clean/wim','326207c7ba5b004e706125de40048287342f1477f30c53ff15edf239e34249ea'),('sv07',HOME/'production/wim','c98e1b07431b03ef088988db67e4e99b36daaba27748feff391632930a181999')]
    allfiles={};diff={}
    for name,path,pin in refs:
        rec=take(inventory(path,pin,'inventory' if name in ('server','prior')else'inventorySha256'))
        allfiles[name]=rec
        if name!='server':diff[name]=delta(allfiles['server'],rec)
        print(name,'packages',rec['packages'],rec['kinds'],'joined',len(rec['linkGroups']),flush=True)
    ok(allfiles['server']['packages']==144 and allfiles['server']['manifests']==445,'full source')
    ok(allfiles['prior']['packages']==92 and allfiles['sv06']['packages']==allfiles['sv07']['packages']==92,'old control')
    receipt={}
    for name,rec in allfiles.items():
        f=PLAN8/(name+'.json')
        if not f.exists():write(f,rec)
        ok(j(f)==rec,'unchanged scope')
        receipt[name]=h(f)
    res=dict(program=h(Path(__file__)),input=KEEPPLAN,service=LINKPIN,proofs=receipt,differences=diff,oldToCandidate=delta(allfiles['prior'],allfiles['sv07']),receipts={n:pin for n,p,pin in refs})
    print('old to SV07',str(res['oldToCandidate'])[:191],flush=True)
    print('proof',write(PLAN8/'graph.json',res),flush=True)
def gather(pin):
    doc=j(PLAN8/'graph.json',pin)
    base=j(PLAN8/'server.json',doc['proofs']['server'])
    ok(base['packages']==144 and doc['input']==KEEPPLAN and doc['service']==LINKPIN and len(base['files'])==1078,'all files')
    space(CONTROL.parent,4)
    if not CONTROL.exists():mkdir(CONTROL)
    stage=CONTROL/'raw';drop=CONTROL/'source'
    if not stage.exists():
        mkdir(stage)
        listing=PLAN8/'paths.txt'
        text=''.join(e['source']+'\r\n'for e in base['files'].values()).encode('ascii')
        if not listing.exists():write(listing,text)
        ok(read(listing)==text,'WIM selector')
        with ExitStack()as stack:
            p=acquire(stack,OEM,PIN8)
            cmd([tool(),'extract',OEM,'1','@'+str(listing),'--no-globs','--no-acls','--no-attributes','--preserve-dir-structure','--dest-dir='+str(stage)],PLAN8,'extract')
            ok(sig(OEM)==p,'unchanged server')
    if not drop.exists():mkdir(drop)
    data={}
    for name,row in base['files'].items():
        file=stage/row['source'].lstrip('\\')
        ok(file.resolve()==file and file.is_relative_to(stage) and not file.is_symlink() and file.is_file() and file.stat().st_size==row['bytes'],'source '+name)
        b=file.read_bytes()
        ok(hashlib.sha1(b).hexdigest()==row['sha1'],'OEM stream '+name)
        leaf=drop/row['name']
        for p in reversed(list(leaf.parents)):
            if p.is_relative_to(drop)and not p.exists():mkdir(p)
        if not leaf.exists():write(leaf,b)
        ok(h(leaf)==digest(b),'source member')
        data[row['name']]=dict(bytes=len(b),sha256=digest(b),source=row['source'])
    ok(len([p for p in stage.rglob('*')if p.is_file()])==len(data)==len([p for p in drop.rglob('*')if p.is_file()]),'exact selection')
    print('collected',len(data),write(PLAN8/'signed-source.json',dict(origin=PIN8,graph=pin,files=data,extract=h(PLAN8/'extract.json'),script=h(Path(__file__)))),flush=True)
if __name__=='__main__':
    if sys.argv[1:]==['audit']:enumerate8()
    elif sys.argv[1]=='collect':gather(sys.argv[2])
    else:raise ValueError('mode')
