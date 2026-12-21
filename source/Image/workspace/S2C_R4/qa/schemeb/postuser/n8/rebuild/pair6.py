"""Build a data-free delta WIM describing the original component names and their surviving files.
Identical bytes, source hardlink ancestry and equal access controls are mandatory.
This module cannot add a stream or a new permissions descriptor. It never writes the input archive.
"""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from meta import *
PIN='8dad8cfd6ca4bb8a6d927f1f058f1cacb878d34a4d7d66aee2e3084f05d13a04'
SUPPLEMENT='21e71d047f6e8086ec42026c13cf1d226fbedad29b4e2ee2662ef89ae573163c'
TABLE=P/'search8/ft02-links/complete.json'
ok(h(HERE/'meta.py')=='fddfc2d3ba6d9ed898107a0ed7556fa46ca54e14d742ded24fd9d12387cee1b8','reader')
SXS='/windows/winsxs/'
def path(s):
    n=s.replace('\\','/').casefold()
    ok(n.startswith('/')and '..'not in n.split('/')and ':'not in n,'archive path')
    return n
def change(data,off,fmt,val):
    b=struct.pack(fmt,val)
    return data[:off]+b+data[off+len(b):]
def put64(b,i,x):return change(b,i,'<Q',x)
def cmp(b):
    # The archive records last access time independently from content.
    return (b[8:12],b[16:48],b[56:88],b[96:98],b[aligned(get64(b,0)):])
def name(raw):
    s,n=struct.unpack_from('<HH',raw,98)
    return raw[102:102+n].decode('utf-16-le'),(raw[104+n:104+n+s].decode('utf-16-le') if s else '')
def children(tree):
    b=bytearray(tree.security)
    order=[]
    def stream(paths):
        start=len(b)
        for entry in paths:
            record=tree.table[entry]
            ok(len(record)%8==0,'alignment')
            order.append((len(b),entry))
            b.extend(record)
        b.extend(b'\0'*8)
        return start
    stream(['/'])
    for off,node in order:
        if node not in tree.children:continue
        kids=tree.children[node]
        if kids:
            nd=stream(kids);struct.pack_into('<Q',b,off+16,nd)
        elif get64(b,off+16):
            nd=stream([]);struct.pack_into('<Q',b,off+16,nd)
    ok(len(order)==len(tree.table)==len({p for _,p in order}),'tree')
    return bytes(b)
def groups(tree):return {tuple(sorted(v))for v in tree.identities.values()if len(v)>1}
def arrange(plan,source,tree,mode):
    ok(plan['sources']['basis/server']['image']==SERVER['sha256'] and plan['sources']['basis/converted']['image']==CV['sha256'],'origin')
    selected=plan['ready']
    ok(len(selected)==11314 and sum(len(v['files'])for v in selected.values())==23824,'source grouping')
    candidate=j(HERE/'scan6.json',SUPPLEMENT)
    ok(candidate['tool']==h(HERE/'scan6.py')and candidate['sources']['basis/server']['image']==SERVER['sha256'] and candidate['sources']['sv05/wim']['image']=='490d7eb9a5bf4ade3c4ead80e74452c2204a47addb2b2dc04a8d07e837d8e60b','control')
    extras=candidate['ready']
    ok(len(extras)==6 and sum(len(s['files'])for s in extras.values())==15,'delta')
    if mode=='core6':extras={s:v for s,v in extras.items()if 'coreglobconfig'in s}
    ok(mode in ['core6','names6']and not set(extras)&set(selected) and len(extras)==(2 if mode=='core6'else 6),'edition')
    extraPaths={path(x['source']['path']) for group in extras.values()for x in group['files']}
    selected={**selected,**extras}
    old=set(tree.table); touched=set();aliases={};added=set();directories=set();bytes_added=0
    last=max(tree.identities.keys());ids={};anchors={};used=collections.defaultdict(list)
    for g in selected.values():
        manifest=path(g['manifestPath'])
        ok(manifest.startswith(SXS+'manifests/') and manifest.endswith('.manifest')and manifest in tree.table and manifest in source.table and tree.table[manifest][64:84]==source.table[manifest][64:84],'manifest '+manifest)
        stem=manifest[len(SXS+'manifests/'):-9];ok(stem and '/'not in stem,'stem')
        base=SXS+stem
        for p,entry in sorted(g['dirs'].items(),key=lambda row:row[0].count('\\')):
            dest=path(p)
            ok(dest==path(entry['source']['path'])and (dest==base or dest.startswith(base+'/'))and dest not in tree.table,'new component directory '+dest)
            parent=dest.rsplit('/',1)[0];orig=source.table[dest]
            ok(parent in tree.children and get32(orig,8)==16 and entry['sameACL']and entry['sameAttributes']and orig[64:84]==bytes(20)and get32(orig,96)&0xffff==0 and orig[88:96]==bytes(8),'directory only')
            acl=source.acls[get32(orig,12)]
            idx=tree.acls.index(acl)
            tree.table[dest]=change(orig,12,'<I',idx)
            tree.children[dest]=[];tree.children[parent].append(dest);touched.add(parent);directories.add(dest)
        for z in g['files']:
            a=path(z['anchor']['path']);p=path(z['source']['path'])
            ok(p.startswith(base+'/')and p not in tree.table and a in old and z['alreadyAbsentInV3'] and z['valid'] and z['sameACL']and z['sameMeta6']and not z['shortConflict'],'alias '+p)
            parent=p.rsplit('/',1)[0];ok(parent in directories,'parent')
            orig=source.table[p];active=tree.table[a]
            gid=get64(orig,88);new=get64(active,88)
            ok(gid!=0 and a in source.identities[gid]and p in source.identities[gid],'protected source group')
            matched=orig
            if p in extraPaths:
                ok(get32(orig,8)==33 and get32(active,8)==32 and not new and len(source.identities[gid])==2 and z['anchor']['attrs']==32 and z['source']['attrs']==33,'single readonly difference')
                # Rebuild an original name. Preserve the deployed attrs, dates, streams, ACL and all live file names.
                matched=change(orig,8,'<I',32)
            ok(get32(matched,8)==get32(active,8)==32 and cmp(matched)==cmp(active) and get64(active,16)==0 and get32(active,96)&65535==0,'unchanged ordinary stream '+p)
            ok(source.acls[get32(orig,12)]==tree.acls[get32(active,12)],'descriptor')
            ok(len(z['source']['streams'])==1 and z['source']['streams'][0][1]=='0x'+active[64:84].hex(),'prior stream')
            actual=set(tree.identities[new]) if new in tree.identities else {a}
            ok({path(n)for n in z['kept']}.issubset(actual)and actual.issubset(set(source.identities[gid])),'surviving siblings '+p)
            if not new:
                last+=1;new=last
                active=put64(active,88,new);tree.table[a]=active
                tree.identities[new]=[a]
                anchors[a]=new
            if new in ids:ok(ids[new]==gid,'ambiguous group')
            ids[new]=gid
            # Keep the entire target file prefix including security ID and all times.
            # Only the two names and record length come from the source alias.
            alias=orig[:8]+active[8:98]+orig[98:]
            ok(alias[64:84]==orig[64:84] and name(alias)[0].casefold()==p.rsplit('/',1)[1]and len(alias)==get64(alias,0),'alias identity')
            tree.table[p]=alias;tree.children[parent].append(p);touched.add(parent)
            bytes_added+=z['source']['streams'][0][2]
            aliases[p]=a;added.add(p);used[new].append(p)
    for parent in touched:
        seen={}
        for k in tree.children[parent]:
            for nm in name(tree.table[k]):
                if not nm:continue
                key=nm.casefold()
                ok(key not in seen or seen[key]==k,'filename collision '+parent+'/'+key)
                seen[key]=k
        tree.children[parent].sort(key=lambda k:name(tree.table[k])[0].upper())
    expected=groups(tree)
    for k,v in used.items():
        first=tuple(sorted(tree.identities[k]))
        if len(first)>1:expected.remove(first)
        expected.add(tuple(sorted([*first,*v])))
    ok(set(tree.table)-old==directories|added and not added&directories and len(added)==len(aliases),'delta')
    return dict(initial=len(old),final=len(tree.table),directories=len(directories),components=len(selected),newIds=len(anchors),added=len(added),logical=bytes_added,groupCount=len(expected),ids=len(ids),additionalFileData=0),aliases,expected
def package(raw,xml,stats):
    # A delta WIM contains the directory record only. libwim exports all streams from the sealed reference.
    head=bytearray(208);struct.pack_into('<8sIIII16sHHI',head,0,b'MSWIM\0\0\0',208,0x10d00,0x40082,32768,uuid.uuid4().bytes,1,1,1)
    ix=struct.pack('<QQQHI20s',len(raw)+(2<<56),208,len(raw),1,1,hashlib.sha1(raw).digest())
    tableloc=208+len(raw);xmlloc=tableloc+len(ix)
    struct.pack_into('<QQQ',head,48,len(ix)+(2<<56),tableloc,len(ix))
    root=ET.fromstring(xml)
    ok(len(root.findall('IMAGE'))==1,'xml')
    for key,n in [('DIRCOUNT',stats['directories']),('FILECOUNT',stats['added']),('TOTALBYTES',stats['logical']),('HARDLINKBYTES',stats['logical'])]:
        element=root.find('IMAGE/'+key);element.text=str(int(element.text)+n)
    root.find('TOTALBYTES').text=str(xmlloc)
    new=b'\xff\xfe'+ET.tostring(root,encoding='unicode',short_empty_elements=False).encode('utf-16-le')
    struct.pack_into('<QQQ',head,72,len(new)+(2<<56),xmlloc,len(new))
    return bytes(head)+raw+ix+new
def make(mode,sourcepin):
    ok(mode in ('core6','names6'),'selection')
    d=HERE/mode
    if not d.exists():mkdir(d)
    real(d,True)
    check=j(HERE/'source.json',sourcepin)
    for inp in check['inputs']:
        p=real(Path(inp['path']));st=p.stat()
        ok((st.st_ino,st.st_dev,st.st_mtime_ns,st.st_size)==(inp['fileid'],inp['dev'],inp['stamp'],inp['bytes']) and PINS[p]==(inp['sha256'],inp['meta']),'archive binding')
    ok(len(check['inputs'])==3 and len(PINS)==3,'pinned')
    plan=j(TABLE,PIN)
    source=Directory(inspect_image(OEM)[0])
    first,_,xml=inspect_image(TARGET)
    base=Directory(first)
    stats,aliases,expected=arrange(plan,source,base,mode)
    raw=children(base)
    test=Directory(raw)
    ok(groups(test)==expected and set(test.table)==set(base.table)and test.acls==base.acls,'complete linkage')
    for key,value in base.table.items():
        rebuilt=test.table[key]
        ok(value[:16]+value[24:]==rebuilt[:16]+rebuilt[24:]and (key in base.children or rebuilt==value),'serialization '+key)
    for key,value in Directory(first).table.items():
        item=test.table[key]
        ok(value[:16]+value[24:88]+value[96:]==item[:16]+item[24:88]+item[96:],'unrelated bytes '+key)
        ok(value[88:96]==item[88:96]or (not get64(value,88)and get64(item,88) in test.identities and key in test.identities[get64(item,88)]),'original link id')
    print(utc(),stats,flush=True)
    delta=package(raw,xml,stats)
    archive=write(d/'tree.wim',delta)
    listing=write(d/'aliases.json',aliases)
    rec=write(d/'stage.json',dict(utc=utc(),selection=mode,base=STOCK['sha256'],source=SERVER['sha256'],metadata=hashlib.sha1(raw).hexdigest(),aliases=listing,projection=archive,verifiedInputs=sourcepin,script=h(Path(__file__)),plan=PIN,appendix=SUPPLEMENT,verified=stats))
    print(rec,archive,flush=True)
if __name__=='__main__':make(*sys.argv[1:])
