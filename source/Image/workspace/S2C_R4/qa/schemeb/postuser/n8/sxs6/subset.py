"""Produce a minimal Microsoft *content* fixture, never a replacement .cab or a system package.
Only original component directory records are exported from the identified Server WIM. The
files, security descriptors, manifests and catalogs in original media are not edited.
"""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from common import *
ok(h(HERE/'pair6.py')=='091d541b9e5867030a41cd8bac94b5eeadf3c2c309ff35f6cd2695b1dc4b7831','metadata helpers')
import pair6 as rep
PROFILE='11c764030032cc388fb4967b177650dabba5632fff532850e8c04b1cf511de13'
ORIGIN=j(P/'osai8/allfeatures/mother5/shell_component5.json',PROFILE)['scan']
ALIASPLAN=j(HERE/'scan6.json',rep.SUPPLEMENT)['ready']
ALIAS={k:v for k,v in ALIASPLAN.items() if k in ORIGIN['missingFolders']}
MENU={s['component'] for s in ORIGIN['menuComponents'].values()}
MISSING=set(ORIGIN['missingFolders'])|MENU
FULL=MISSING-set(ALIAS)
ok((len(MENU),len(MISSING),len(ALIAS),len(FULL))==(4,15,5,10)and sum(len(g['files'])for g in ALIAS.values())==14,'scope')
SUB=HOME/'reference'
SRCW=rep.OEM
def canonical(doc):
    return doc[:16]+doc[24:]
def project(components,source,lab,key):
    # Retain the stock NTFS descriptors and exact streams. No SystemApps or live system directories.
    dest=mkdir(lab/key)
    prefixes=[rep.SXS+n for n in sorted(components)]
    nodes={p for p in source.table if any(p==q or p.startswith(q+'/')for q in prefixes)}
    ok(all(q in nodes for q in prefixes),'complete source')
    directories={q for q in nodes if q in source.children};files=nodes-directories
    ok(all(not(rep.get32(source.table[k],8)&0x400)for k in nodes),'no reparse')
    ok(all(len(source.identities.get(rep.get64(source.table[k],88),[k]))>=1 and not rep.get32(source.table[k],96)&0xffff for k in files),'normal data')
    # No link in this isolated selection may span two internal files. Runtime links remain outside it.
    ok(all(len(set(g)&files)<=1 for g in source.identities.values()),'external links only')
    keys=nodes|{'/'}
    class Subset:pass
    stage=Subset()
    stage.security=source.security
    stage.table={k:source.table[k]for k in keys}
    stage.children={p:list(source.children[p])for p in directories}
    stage.children['/']=sorted(prefixes,key=lambda p:rep.name(source.table[p])[0].upper())
    for k in files:
        stage.table[k]=rep.put64(source.table[k],88,0)
    data=rep.children(stage)
    result=rep.Directory(data)
    ok(result.acls==source.acls and len(keys)==len(result.table),'NTFS tree')
    meta={}
    for p in sorted(nodes):
        target=p[len(rep.SXS)-1:]
        a,b=stage.table[p],result.table[target]
        ok(canonical(a)==canonical(b),'preservation '+target)
        if p in files:
            ok(b[:88]+b[96:]==source.table[p][:88]+source.table[p][96:]and b[64:84]!=bytes(20),'stock stream '+p)
            meta[target]=b[64:84].hex()
    counts=j(SUB/'sources.json')
    allowed={p:z for p,z in counts.items()if p.split('/')[1] in components}
    ok({p:v['stream']for p,v in allowed.items()}==meta,'source inventory equality')
    size=sum(z['bytes']for z in allowed.values())
    xml=('<WIM><IMAGE INDEX="1"><NAME>S2C-QA-Components-'+key+'</NAME><DIRCOUNT>0</DIRCOUNT><FILECOUNT>0</FILECOUNT><TOTALBYTES>0</TOTALBYTES><HARDLINKBYTES>-'+str(size)+'</HARDLINKBYTES></IMAGE><TOTALBYTES>0</TOTALBYTES></WIM>').encode()
    delta=rep.package(data,xml,dict(directories=len(directories),added=len(files),logical=size))
    deltaid=write(dest/'names.wim',delta)
    wim=dest/'stock.wim';outcheck(wim)
    cmd([tool(),'export',dest/'names.wim','1',wim,'--ref='+str(SRCW),'--check','--threads=3'],dest,'export')
    cmd([tool(),'verify',wim],dest,'verify')
    tot=0
    for p,obj in allowed.items():
        payload=ln.call('extract',wim,1,p,'--to-stdout')
        ok(hashlib.sha1(payload).hexdigest()==obj['stream'] and len(payload)==obj['bytes'],'stream '+p)
        obj['sha256']=digest(payload)
        tot+=len(payload)
    ok(tot==size,'totals')
    result=dict(key=key,fixtures=sorted(components),entries=allowed,bytes=size,streams=len(allowed),directories=len(directories),id=h(wim),bundle=wim.stat().st_size,metadata=deltaid)
    print(key,result['streams'],size,result['bundle'],flush=True)
    return result
def main():
    space(HOME,12)
    mkdir(SUB)
    with ExitStack()as ctx:
        acquire(ctx,SRCW,INPUTS[0][1])
        a=rep.Directory(rep.inspect_image(SRCW)[0])
        def inventory(p,pin):
            path=p/'wim-inventory.jsonl.gz'
            acquire(ctx,path,pin)
            return {rep.path(v[0]):v for v in map(json.loads,gzip.open(path))if v[0].lower().startswith('\\windows\\winsxs\\')}
        stock=inventory(SV/'basis/server',rep.SERVER['inventory'])
        target=inventory(S05,S05info['inventorySha256'])
        for c in MISSING:
            path=rep.SXS+c
            mum=rep.SXS+'manifests/'+c+'.manifest'
            ok(stock[mum][7]==target[mum][7]and path not in target and path in stock,'correspondence '+c)
        sizes={}
        for p,v in stock.items():
            if not(p.startswith(rep.SXS) and p[len(rep.SXS):].split('/')[0]in FULL)or v[1]&16:continue
            ok(len(v[7])==1 and v[7][0][0]=='Unnamed data stream:'and not v[8],'plain')
            sizes[p[len(rep.SXS)-1:]]=dict(path=v[0],bytes=v[7][0][2],stream=a.table[p][64:84].hex(),acl=v[4])
        hashes=write(SUB/'sources.json',sizes)
        tests={k:project(c,a,SUB,k)for k,c in [('menu',MENU),('shell',FULL)]}
        print(write(SUB/'verified.json',dict(at=utc(),app=srcset(),sources=hashes,profile=PROFILE,aliases=rep.SUPPLEMENT,reference=INPUTS[0][1],target=SV05PIN,payload=tests,onlyOfflineLab=True)))
if __name__=='__main__':main()
