"""Build the next pre-desktop WIM from the sealed Server source. Add no data to that stage.
No modification of the production image, test installation, or Windows component database.
For 16 historical differences in flags, the deployed file's attributes win and are declared.
"""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from layout6 import *
ok(h(HOME/'layout6.py')=='15c11bdc2bf8b92078851bbf87e450c76e6626b16550c71e41feabb288c5dd89','research plan')
CAND=HOME/'clean'
WIMDIR=CAND/'wim'
NEW=WIMDIR/'install.wim'
def projection():
    items=layout()
    stock,tree,xml=structures()
    before=tree.table.copy()
    missing=sorted({k.rsplit('/',1)[0]for k in items if k.rsplit('/',1)[0]not in before})
    ok(len(items)==162 and len(missing)==15,'component scope')
    touched=set();overrides={};expected=rep.groups(tree);aliases={}
    for dst in missing:
        parent=dst.rsplit('/',1)[0]
        orig=stock.table[dst]
        ok(parent=='/windows/winsxs'and rep.get32(orig,8)==16 and orig[64:84]==bytes(20)and orig[88:96]==bytes(8) and rep.get32(orig,96)&65535==0,'original folder')
        acl=tree.acls.index(stock.acls[rep.get32(orig,12)])
        tree.table[dst]=rep.change(orig,12,'<I',acl)
        tree.children[dst]=[]
        tree.children[parent].append(dst);touched.add(parent)
    counter=max(tree.identities)
    logical=0
    inventory=j(HERE/'full/validated.json','d7341bd52bb3ca7ba542c9ddcabaced2d6519ced0d6be0edf23e98c3dcad7d68')['inventory']
    invpath=HERE/'full/wim-inventory.jsonl.gz'
    ok(h(invpath)==inventory,'original inventory')
    sizes={rep.path(z[0]):z[7] for z in map(json.loads,gzip.open(invpath)) if z[7]}
    for path,desc in sorted(items.items()):
        ok(path not in before and path.startswith('/windows/winsxs/'),'original name')
        folder=path.rsplit('/',1)[0]
        manifest=rep.SXS+'manifests/'+path[len(rep.SXS):].split('/')[0]+'.manifest'
        ok(stock.table[manifest][64:84]==before[manifest][64:84],'manifest '+manifest)
        a=stock.table[path];gid=rep.get64(a,88)
        peer,=[k for k in stock.identities[gid] if k!=path]
        ok(gid!=0 and peer in before and desc['external']in(None,peer) and peer not in aliases.values(),'ancestry')
        b=before[peer]
        attr=rep.get32(a,8)
        ok(rep.get64(b,88)==0 and rep.get32(b,8)==32 and attr in (32,33,35,39) and rep.get32(b,96)&65535==0 and rep.get64(b,16)==0,'unlinked file')
        ok(rep.cmp(rep.change(a,8,'<I',32))==rep.cmp(b)and stock.acls[rep.get32(a,12)]==tree.acls[rep.get32(b,12)] and a[64:84]!=bytes(20),'original bytes and ACL')
        if attr!=32:overrides[path]=dict(stock=attr,kept=32,peer=peer)
        ok(len(sizes[peer])==1 and sizes[peer][0][1]=='0x'+b[64:84].hex(),'inventory stream')
        logical+=sizes[peer][0][2]
        counter+=1
        active=rep.put64(b,88,counter)
        entry=a[:8]+active[8:98]+a[98:]
        ok(rep.name(entry)==rep.name(a) and len(entry)==rep.get64(entry,0),'directory record')
        tree.table[peer]=active
        tree.table[path]=entry
        tree.children[folder].append(path);touched.add(folder)
        expected.add(tuple(sorted((path,peer))))
        aliases[path]=peer
    ok(len(overrides)==16 and len(aliases)==len(items),'flags')
    for parent in touched:
        seen={}
        for k in tree.children[parent]:
            for s in rep.name(tree.table[k]):
                if not s:continue
                ok(seen.setdefault(s.casefold(),k)==k,'name conflict '+s)
        tree.children[parent].sort(key=lambda k:rep.name(tree.table[k])[0].upper())
    raw=rep.children(tree);test=rep.Directory(raw)
    ok(rep.groups(test)==expected and len(test.table)==len(before)+177 and test.acls==tree.acls,'round trip')
    ok(test.children==tree.children and test.security==tree.security,'all directory child sequences and security table')
    targets=set(aliases.values())
    for k,prior in before.items():
        new=test.table[k]
        if k in tree.children:
            # Directory streams move on serialization. Verify their actual content above.
            ok(bool(rep.get64(new,16))==bool(rep.get64(prior,16)) or k in touched,'directory stream '+k)
            new=new[:16]+prior[16:24]+new[24:]
        if k in targets:new=new[:88]+prior[88:96]+new[96:]
        ok(new==prior,'preserve existing '+k)
    stats=dict(oldEntries=len(before),newEntries=len(test.table),directories=len(missing),added=len(aliases),logical=logical,extraData=0,groups=len(expected),beforeFlags=len(overrides))
    wim=rep.package(raw,xml,stats)
    return wim,dict(stats=stats,aliases=aliases,attributes=overrides,directories=missing,groups=hashlib.sha256(enc(sorted(expected))).hexdigest(),metadata=hashlib.sha1(raw).hexdigest())
def stage():
    space(HOME,19)
    if not CAND.exists():mkdir(CAND)
    if not WIMDIR.exists():mkdir(WIMDIR)
    ok(list(real(CAND,True).iterdir())==[WIMDIR] and not any(real(WIMDIR,True).iterdir()),'blank staging only')
    with ExitStack()as ctx:
        for p,pin in (INPUTS[0],INPUTS[3]):acquire(ctx,p,pin)
        delta,description=projection()
        print(utc(),'projection',description['stats'],flush=True)
        key=write(CAND/'tree.wim',delta)
        table=write(CAND/'layout.json',description)
        print(write(CAND/'selection.json',dict(at=utc(),app=srcset(),source=ARCHIVE,origin=INPUTS[0][1],layout=table,delta=key,approval=xx,guard=core['images'])),flush=True)
def export(pin):
    plan=j(CAND/'selection.json',pin)
    ok(plan['app']==srcset()and plan['source']==ARCHIVE and plan['origin']==INPUTS[0][1],'instructions')
    data=j(CAND/'layout.json',plan['layout'])
    space(HOME,17)
    with ExitStack()as ctx:
        acquire(ctx,IMAGE,ARCHIVE)
        delta=CAND/'tree.wim'
        acquire(ctx,delta,plan['delta'])
        outcheck(NEW)
        print(utc(),'pre-desktop export',flush=True)
        cmd([tool(),'export',delta,'1',NEW,'--ref='+str(IMAGE),'--check','--threads=4'],WIMDIR,'export')
        GUARD.handle(ctx,real(NEW),False)
        cmd([tool(),'verify',NEW],WIMDIR,'precheck')
        before=h(NEW)
        orig=rep.Directory(rep.inspect_image(NEW,(before,data['metadata']))[0])
        ok(len(orig.table)==data['stats']['newEntries'] and digest(enc(sorted(rep.groups(orig))))==data['groups'],'preserved groups')
        print(write(CAND/'exported.json',dict(at=utc(),plan=pin,app=srcset(),bytes=NEW.stat().st_size,wim=before,metadata=data['metadata'],export=h(WIMDIR/'export.json'),check=h(WIMDIR/'precheck.json'),stats=data['stats'])),flush=True)
if __name__=='__main__':
    if sys.argv[1:] == ['stage']:stage()
    elif len(sys.argv)==3 and sys.argv[1]=='export':export(sys.argv[2])
    else:raise RuntimeError('stage / export')
