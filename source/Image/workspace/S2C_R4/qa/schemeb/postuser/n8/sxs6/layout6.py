"""SV06 research tree. Only authentic same-build component entries, no edits to installed media."""
from pathlib import Path
import sys,io,collections
sys.path.insert(0,str(Path(__file__).resolve().parent))
from neutral import *
from subset import rep,ORIGIN,SRCW,SUB
xx='5c7f5b0d107ecfce2011151d7458d9e7020cc12c0ac34bd45f0413c157815e0b'
rows=j(P/'osai8/sxs6/twins6-review.json',xx)
normal=[x for x in rows if x['tier']=='A_ordinary']
ok(len(normal)==21 and sum(v['bytes']for v in normal)==5631348,'additional links')
core=j(HOME/'witness.json','9d67f1f3d65e6170e56fb9c99b09f6868c55794527758f62de534d1ba985fd02')
ok(core['levels']['Z134']==145,'lab')
source=INPUTS[3][0]
ok(source==IMAGE and IMAGE==Path('D:/_s2c_r4_n8/relink01/restored.wim')and core['images']['server']==INPUTS[0][1],'base')
def layout():
    expected={}
    def link(p,q,label):
        k=rep.path(p);t=rep.path(q)
        ok(k.startswith(rep.SXS)and not t.startswith(rep.SXS),'link scope')
        if k in expected:ok(expected[k]['external']==t,'stable overlap')
        else:expected[k]=dict(group=label,external=t)
    for g in ALIAS.values():
        for row in g['files']:
            link(row['source']['path'],row['anchor']['path'],'missingFolder')
    for origin,target,attr in remaining():link(target,origin,'partial')
    for v in normal:link(v['dest'],v['existingPath'],'auxiliary')
    for part in REF['payload']['shell']['entries'].values():
        path=rep.path(part['path'])
        ok(path not in expected and path.startswith(rep.SXS),'OEM file')
        expected[path]=dict(group='original',external=None)
    return expected
def structures():
    raw,idx,xml=rep.inspect_image(SRCW)
    oem=rep.Directory(raw)
    braw,idx2,xml2=rep.inspect_image(IMAGE,(ARCHIVE,WIM8['metadata']))
    dest=rep.Directory(braw)
    return oem,dest,xml2
def measure():
    spec=layout()
    o,d,x=structures()
    print('pairs',dict(collections.Counter(row['group']for row in spec.values())),len(spec))
    missing=[];classes=collections.Counter();extra={};lost=[]
    for path,info in sorted(spec.items()):
        ok(path not in d.table,'already '+path)
        a=o.table[path];idx=rep.get32(a,12)
        if o.acls[idx]not in d.acls:missing.append(path)
        gid=rep.get64(a,88)
        links=[x for x in o.identities[gid] if x!=path]
        if not info['external']:
            if len(links)!=1:lost.append(path)
            if len(links)==1:info['external']=links[0]
        anchor=info['external']
        ok(anchor in links,'ancestry')
        b=d.table.get(anchor)
        if b:
            status=(a[64:84]==b[64:84],o.acls[idx]==d.acls[rep.get32(b,12)],a[8:12]==b[8:12],a[40:48]+a[56:64]==b[40:48]+b[56:64])
        else:status=(None,)
        classes[(info['group'],status)]+=1
        if info['group']!='original'and status!=(True,True,True,True):extra[path.split('/')[-1]]=status
    print('classes',classes,'acl',len(missing),len(lost),'attr diff',list(extra.items())[:14])
    print('missing',missing[:4]);print('dirs',len({k.rsplit('/',1)[0]for k in spec if k.rsplit('/',1)[0]not in d.table}))
if __name__=='__main__':measure()
