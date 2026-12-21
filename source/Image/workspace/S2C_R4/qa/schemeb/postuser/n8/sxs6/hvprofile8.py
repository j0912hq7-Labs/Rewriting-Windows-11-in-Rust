"""Materialise a new Server conversion from a read-only C1 source and the approved pre-desktop component profile.
Common streams resolve only against this run's Server. The profile has the remaining stock payloads, path metadata, ACLs and aliases.
No previous consumer image, test installation or compressed ESD is read here.
"""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvcapture8 import *
import project6 as m6
import meta as mt
ok(h(HOME/'project6.py')=='4a9ad812d1f3d7209d9fc0f4ffdecac743544ce98a28d887907544ddec6dbf9c'and h(HERE/'meta.py')=='fddfc2d3ba6d9ed898107a0ed7556fa46ca54e14d742ded24fd9d12387cee1b8','projection tools')
MAPREF='d7341bd52bb3ca7ba542c9ddcabaced2d6519ced0d6be0edf23e98c3dcad7d68'
ARCHIVED=j(HERE/'full/validated.json',MAPREF)
BASELINE='4f58c8490c76d8e74bdfdef35b7d01f158841ef2873184588c2dad3c050ac290'
TREECHECK=j(HOME/'production/pre/verified.json',BASELINE)
ok(ARCHIVED['origin']==TREECHECK['original']==PIN8 and ARCHIVED['sha256']==ARCHIVE and ARCHIVED['base']==mt.STOCK['sha256'],'pre-desktop profile origin')
MATERIAL=D/'sxs6/hv08profile'
PLANROOT=STUDY/'catalog'
def index8(path):
    data={}
    with real(path).open('rb')as f:
        total=os.fstat(f.fileno()).st_size
        head=f.read(208)
        ok(head[:8]==b'MSWIM\0\0\0'and struct.unpack_from('<II',head,8)==(208,0x10d00)and mt.get32(head,16)&0xf0082==0x40082 and mt.get32(head,20)==32768 and struct.unpack_from('<HHI',head,40)==(1,1,1),'standard single LZX input')
        size,start,out,flag=mt.resource(head,48)
        ok(0<size==out<8<<20 and not size%50 and flag==2 and start+size<=total,'index')
        f.seek(start);idx=f.read(size);metadata=[]
        for i in range(0,size,50):
            row=idx[i:i+50];key=row[30:].hex()
            a,b,c,g=mt.resource(row,0)
            ok(c>0 and 0<a<=c+(4*((c-1)//32768) if g&4 else 0) and b>=208 and b+a<=total and g in (0,2,4,6)and struct.unpack_from('<H',row,24)[0]==1,'WIM stream')
            if g&2:metadata.append(key);continue
            ok(key not in data and key!='00'*20,'unique stream')
            data[key]=[a,b,c,g,row]
    ok(len(metadata)==1,'image count')
    return data,metadata[0]
def requirements():
    blob={};path=HERE/'full/wim-inventory.jsonl.gz'
    ok(h(path)==ARCHIVED['inventory'],'archived role-independent source layout')
    with gzip.open(path,'rb')as fp:
        for line in fp:
            x=json.loads(line)
            for n,ha,sz in x[7]:
                if not sz:continue
                sha=ha.removeprefix('0x')
                ok(blob.setdefault(sha,sz)==sz,'length')
    ok(len(blob)==ARCHIVED['blobs']==64283 and sum(blob.values())==12115807422,'profile resources')
    return blob
def catalogue():
    if PLANROOT.exists():
        x=j(PLANROOT/'ready.json','be9e812f1de28b292037c4805654a45d3c78a46d9ec128f1a42eaaf209de94ff')
        ok(x['program']=='be9ff265561d291213a95639642fe30b12cd5f0398500b37519e7c8f00ea084f'and x['map']==MAPREF and x['tree']==h(PLANROOT/'tree.wim')and x['layout']==h(PLANROOT/'layout.json')and x['contents']==h(PLANROOT/'content.json'),'bound catalogue')
        return x
    space(HOME,10)
    p=mkdir(PLANROOT)
    with ExitStack()as active:
        # Verify original reference against the byte-identical, already hashed private OEM copy.
        ok(h(RAW8/'ref/QA.WIM')==PIN8 and sig(OEM)==DATA['source']and m6.SRCW==OEM,'original')
        GUARD.handle(active,real(OEM),False)
        acquire(active,IMAGE,ARCHIVE)
        ok(mt.inspect_image(m6.SRCW)[0]==mt.inspect_image(RAW8/'ref/QA.WIM',mt.PINS[OEM])[0],'identical original directory')
        tree,layout=m6.projection()
        ok(layout['metadata']=='90a4987d33237b3c424bc5fb54dec72ba22542ac'and layout['stats']['extraData']==0 and layout['stats']['newEntries']==TREECHECK['now']and layout['stats']['groups']==TREECHECK['newGroups'],'directory/ACL recipe')
        ok(layout['stats']['added']==162 and layout['stats']['directories']==15,'full hardlink set')
        t=write(p/'tree.wim',tree);m=write(p/'layout.json',layout)
        blob=requirements();image,index=index8(mt.TARGET)
        ok(index==mt.PINS[mt.TARGET][1] and all(k in image and image[k][2]==v for k,v in blob.items()),'profile streams exist')
        content=write(p/'content.json',blob)
        desc=dict(at=utc(),original=SOURCE8,profile=ARCHIVED['base'],map=MAPREF,directory=layout['metadata'],layout=m,tree=t,contents=content,program=h(Path(__file__)),paths=layout['stats']['newEntries'],unique=len(blob))
        print('directory catalogue',write(p/'ready.json',desc),flush=True)
        return desc
def split8(pin):
    spec=catalogue()
    required=j(PLANROOT/'content.json',spec['contents'])
    if pin=='oem':
        server=RAW8/'ref/QA.WIM';expected=PIN8
    else:
        c1=j(STUDY/'c1/verified.json',pin)
        server=Path(c1['image']);expected=c1['sha256']
        ok(server==D/'sxs6/hv08c1/ref/QA.WIM'and c1['edition']['EditionID']=='ServerDatacenter','C1 sample')
    base,meta=index8(server)
    unique,old=index8(mt.TARGET)
    ok(old==mt.PINS[mt.TARGET][1]and len(base)>48000,'input indexes')
    used={k:v for k,v in required.items()if k in base}
    other={k:v for k,v in required.items()if k not in base}
    ok(all(base[k][2]==size for k,size in used.items())and all(unique[k][2]==size for k,size in other.items()),'stream dimensions')
    metrics=dict(source=str(server),sha256=expected,meta=meta,serverStreams=len(used),serverBytes=sum(used.values()),profileStreams=len(other),profileBytes=sum(other.values()),storedDifference=sum(unique[k][0]for k in other),totalStreams=len(required),totalBytes=sum(required.values()))
    ok(len(used)+len(other)==64283 and len(used)>50000 and len(other)>0 and metrics['serverBytes']>0.60*metrics['totalBytes'],'material input')
    print('split',metrics,flush=True)
    return spec,metrics,used,other,unique
def partial8(spec,unique,needed,target):
    tree=read(PLANROOT/'tree.wim',spec['tree'])
    head=bytearray(tree[:208]);z,t,m,g=mt.resource(head,48);a,b,c,e=mt.resource(head,72)
    ok(z==m==50 and g==2 and a==c and e==2 and b+a==len(tree)and t+50==b and tree[t+30:t+50].hex()==spec['directory'],'metadata only')
    entries=[tree[t:t+50]]
    outcheck(target)
    xml=ET.fromstring(tree[b:b+a])
    head[24:40]=uuid.uuid4().bytes
    with mt.TARGET.open('rb')as fd,target.open('xb')as fp:
        ok(fp.write(tree[:t])==t,'directory')
        for k in sorted(needed,key=lambda k:unique[k][1]):
            size,start,plain,kind,row=unique[k]
            off=fp.tell();fd.seek(start)
            left=size
            while left:
                chunk=fd.read(min(8<<20,left));ok(chunk and fp.write(chunk)==len(chunk),'complete resource')
                left-=len(chunk)
            entries.append(row[:8]+struct.pack('<Q',off)+row[16:])
        tab=fp.tell()
        raw=b''.join(entries);fp.write(raw)
        newxml=fp.tell();xml.find('TOTALBYTES').text=str(newxml)
        rep=b'\xff\xfe'+ET.tostring(xml,encoding='unicode',short_empty_elements=False).encode('utf-16-le')
        fp.write(rep)
        struct.pack_into('<QQQ',head,48,len(raw)+(2<<56),tab,len(raw))
        struct.pack_into('<QQQ',head,72,len(rep)+(2<<56),newxml,len(rep))
        fp.seek(0);fp.write(head);fp.flush();os.fsync(fp.fileno())
    expected,metadata=index8(target)
    ok(set(expected)==set(needed)and metadata==spec['directory']and all(expected[k][2]==v for k,v in needed.items()),'profile-only material')
    return h(target)

def build8(pin,name):
    ok(name in ('pilot','rehearsal','fresh')and (pin=='oem')==(name=='pilot'),'isolated')
    spec,metrics,used,other,unique=split8(pin)
    q=STUDY/('profile-'+name)
    if not q.exists():mkdir(q)
    if not MATERIAL.exists():mkdir(MATERIAL)
    server=Path(metrics['source'])
    top=MATERIAL/name
    if not top.exists():mkdir(top)
    space(top,14)
    delta=top/'difference.wim';tree=top/'ref'
    if not tree.exists():mkdir(tree)
    product=tree/'QA.WIM'
    with ExitStack()as held:
        first=acquire(held,server,metrics['sha256'])
        second=acquire(held,mt.TARGET,spec['profile'])
        GUARD.handle(held,real(tool()),False)
        if not(q/'delta.json').exists():
            sub=partial8(spec,unique,other,delta)
            write(q/'delta.json',dict(when=utc(),delta=sub,serverMap=write(q/'server.json',used),differenceMap=write(q/'difference.json',other),metrics=metrics,catalogue=h(PLANROOT/'ready.json'),program=h(Path(__file__)),source=pin))
        assembly=j(q/'delta.json')
        ok(assembly['metrics']==metrics and assembly['program']==h(Path(__file__))and assembly['source']==pin and j(q/'server.json',assembly['serverMap'])==used and j(q/'difference.json',assembly['differenceMap'])==other,'disjoint inputs')
        acquire(held,delta,assembly['delta'])
        ok(set(index8(delta)[0])==set(other),'profile only')
        if not(q/'export.json').exists():
            outcheck(product)
            print(utc(),'fresh export',name,flush=True)
            cmd([tool(),'export',delta,'1',product,'--ref='+str(server),'--check','--threads=4'],q,'export')
        GUARD.handle(held,real(product),False)
        jid=j(q/'export.json')
        ok(jid['rc']==0 and h(q/'export.log')==jid['sha256']and jid['argv'][2:6]==[str(delta),'1',str(product),'--ref='+str(server)],'single Server backing source')
        if not(q/'verify.json').exists():cmd([tool(),'verify',product],q,'verify')
        v=j(q/'verify.json')
        ok(v['rc']==0 and h(q/'verify.log')==v['sha256']and v['argv']==list(map(str,[tool(),'verify',product])),'physical validation')
        whole,directory=index8(product)
        ok(directory==spec['directory']and {k:x[2]for k,x in whole.items()}==used|other,'complete standalone output')
        raw,_,_=mt.inspect_image(product,('held',directory))
        ok(raw==read(PLANROOT/'tree.wim',spec['tree'])[208:208+len(raw)],'same path metadata, link identities, ACLs and timestamps')
        ok(first==sig(server) and second==sig(mt.TARGET),'source immutability')
        digest8=h(product)
        ok(digest8!=ARCHIVE and digest8!=TREECHECK['image'],'fresh archive identifier')
        record=dict(name=name,at=utc(),program=h(Path(__file__)),catalogue=h(PLANROOT/'ready.json'),input=pin,delta=h(q/'delta.json'),metrics=metrics,export=h(q/'export.json'),verify=h(q/'verify.json'),wim=str(product),sha256=digest8,bytes=product.stat().st_size,profile='IoTEnterprise pre-desktop',metadata=directory)
        print('standalone',write(q/'standalone.json',record),flush=True)
if __name__=='__main__':
    if sys.argv[1]=='plan':split8(sys.argv[2])
    elif sys.argv[1]=='build':build8(*sys.argv[2:4])
    else:raise ValueError('action')
