"""N7 closed disk evidence only. No modification, mount or process launch."""
from contextlib import contextmanager,ExitStack
from pathlib import Path
import hashlib,os,sys,stat,json,struct,re
from collections import Counter
ROOT=Path('E:/s2c/S2C_R4')
HERE=Path(__file__).resolve().parent
EV=ROOT/'evidence/schemeb/r4nn29716/installs/disc7-retest/uefi01'
TOOL=ROOT/'qa/schemeb/postuser/disc5/retest7'
OUT=HERE/'n7'
COLD=Path('D:/_s2c_r4_qa_20261218/retest7/uefi01/blank.qcow2')
LOCAL=r'Users\Administrator\AppData\Local'
PKG=LOCAL+r'\Packages\windows.immersivecontrolpanel_cw5n1h2txyewy\LocalState'
SEARCH=PKG+r'\Search'
BACK=LOCAL+r'\S2C\SettingsSearch'
NAMES=['settings.db','settings.db-wal','settings.db-shm','settings.db-journal']
def must(ok,msg):
    if not ok:raise ValueError(msg)
def h(raw):return hashlib.sha256(raw).hexdigest()
def read(f,sha):
    must(f.stat().st_size<=12*1024**2,str(f))
    raw=f.read_bytes()
    must(h(raw)==sha,'unexpected source '+str(f))
    return raw
def save(f,data):
    must(f.parent in (HERE,OUT) and f.parent.resolve()==f.parent,'local output')
    for p in [HERE, f.parent]:
        must(not p.lstat().st_file_attributes & 1024,'ordinary parent')
    if not os.path.lexists(f):
        with f.open('xb')as stream:must(stream.write(data)==len(data),'short write')
    must(not f.lstat().st_file_attributes&1024 and f.read_bytes()==data,'different existing data '+str(f))
def emit(path,data):
    raw=(json.dumps(data,ensure_ascii=False,indent=2,sort_keys=True)+'\n').encode()
    save(path,raw)
    print(path,h(raw))
must(HERE==ROOT/'qa/schemeb/postuser/search8' and Path.cwd()==ROOT and __debug__ and sys.flags.isolated and sys.dont_write_bytecode,'isolated root')
for path,pin in {
 'arke_wof.py':'63e4c3bcaf1c2fed381d7adffb41826eb8ab52df9021c7bfcca129ffafa31b27',
 'settings.py':'d99613fe447df87f41888d7989ee23ae8b6f97417ebb0036dcaa24bb4b16166d',
 'arke_review.py':'3da30335303489cada88e57fbdef263f53713e67ca5eaaeabef6b788132035f3',
 'retest.py':'6311fcfa2930b4f2cff388aed59d213b7c4125d118f6986a43a4eecdc89835ec',
 'layout.py':'e038c011f6a162595ba08ebe277836140bf7c80b1bac5f8f21d47f4ab8a82f90',
 '../monitor.py':'4dd25e85ecc66c2a7bc8422f3b903f09fee967ea8296c0e651f93ebce852cc50',
 '../actions.py':'7ab8901b0f5a68c48c34c64ddf14f9141c64fb7ef620d9f10b884899aef50213'}.items():
    read(TOOL/path,pin)
sys.path.insert(0,str(TOOL))
import arke_wof as w
seal=json.loads(read(EV/'sealed.json','75dcc6884848212a528e145522a4c9ab2adbed13faefb58ecee090b56d9c1051'))
meta=seal['files']['blank.qcow2']
def folder(node):
    must(node.is_dir()and not node.is_reparse_point(),'real directory')
    return {q.attribute.file_name:q for q in node.iterdir(ignore_dos=True) if q.attribute.file_name not in ('.','..')}
def child(x):
    out=x.dereference()
    must(out.header.SequenceNumber==x.header.FileReference.SequenceNumber,'live MFT record')
    return out
@contextmanager
def source():
    Decoder,record,SIZE=w.inputs()
    QCow2,partitions,NTFS,RangeStream,denied=w.dependencies()
    check=lambda:Path(meta['path'])==COLD and COLD.resolve()==COLD and w.l.signature(COLD)==meta['signature']
    must(check() and seal['shutdown']['data']==dict(guest=True,reason='guest-shutdown')and not w.m.owners(47631),'unique stopped N7')
    with ExitStack() as ctx:
        f=ctx.enter_context(denied(COLD))
        must(not f.writable() and os.path.samestat(os.fstat(f.fileno()),COLD.stat()),'read-only')
        d=QCow2(f)
        must(d.size==64*w.l.GIB and not d.has_backing_file and not d.has_data_file,'standalone')
        s=d.open()
        guid,parts=partitions(s,d.size)
        must(guid=='9153da79-4e24-47c6-9eb1-d4a200ac3fe9','N7 disk GUID')
        part,=[p for p in parts if p['sectors']>100*w.l.MIB and p['type']=='ebd0a0a2-b9e5-4433-87c0-68b6b72699c7']
        fs=NTFS(RangeStream(s,part['first']*512,part['sectors']*512))
        must(fs.cluster_size==4096 and fs.sector_size==512 and f'{fs.serial:016x}'=='a23ef6dd3ef6aa05','volume identity')
        cache={}
        def node(path):
            cur=fs.mft.get(5);key=''
            for p in path.strip('\\').split('\\'):
                must(p not in ('','.','..') and ':' not in p,'components')
                if key not in cache:cache[key]=folder(cur)
                hit=[q for n,q in cache[key].items() if n.casefold()==p.casefold()]
                if not hit:return None
                x,=hit
                cur=child(x);key+='\\'+p.casefold()
            return cur
        def load(path,limit=16*1024**2):
            x=node(path)
            if x is None:return None
            must(not x.is_dir() and 0<=x.size()<=limit,'approved file size '+path)
            if not x.is_reparse_point():
                with x.open()as stream:raw=stream.read(x.size()) if x.size()else b''
            else:
                rec=record(x,part['sectors']//8,[])
                alg=rec['algorithm'];streams=rec['streams']
                must(alg in SIZE and [v[0]for v in streams]==['','WofCompressedData'] and streams[0][2]==0,'WOF only')
                tag,ln,flags,v,provider,fv,num=struct.unpack('<IHHIIII',bytes.fromhex(rec['reparse']))
                must((tag,ln,flags,v,provider,fv)==(0x80000017,16,0,1,2,1)and
                     {0:'xpress4k',1:'lzx',2:'xpress8k',3:'xpress16k'}[num]==alg,'valid WOF')
                must(0<streams[1][1]<=limit,'bounded stream')
                with x.open('WofCompressedData')as stream:buf=stream.read(streams[1][1])
                raw=b''.join(Decoder(ctx).chunks(alg,buf,x.size(),Counter()))
            must(len(raw)==x.size(),'complete read')
            return raw
        yield node,load
        must(check(),'cold source unchanged')
def run():
    with source()as (node,load):
        dirs={}
        for name in [PKG,SEARCH,BACK,PKG+r'\Indexed',PKG+r'\Indexed\Settings']:
            entry=node(name)
            dirs[name]=None if entry is None else dict(mft=entry.segment,names=sorted(folder(entry))[:60])
        rows={};dumps={}
        for name in NAMES:
            path=SEARCH+'\\'+name
            raw=load(path,32*1024**2)
            rows[name]=None
            if raw is not None:
                rows[name]=dict(mft=node(path).segment,bytes=len(raw),sha256=h(raw),header=raw[:20].hex())
                dumps[name]=raw
        log=load(LOCAL+r'\Arke\arke.log',24*1024**2)
        must(h(log)=='382eb224e5bd9d6ca82ff1e4aecaef54960fdefb54d94e52ca56e221c9dd1f16','matching N7 log')
        lines=[[i,line]for i,line in enumerate(log.decode('utf-8-sig').splitlines(),1)
               if re.search('s2c-search:|observer ended|index unavailable|reconciled totals|settings_search|settings-search',line,re.I)
               and not re.search('credential|password|query=|text=|command=|://',line,re.I)]
    if not os.path.lexists(OUT):OUT.mkdir()
    for name,raw in dumps.items():save(OUT/name,raw)
    data=dict(disk=meta,log_sha256=h(log),dirs=dirs,files=rows,events=lines,reader=h(Path(__file__).read_bytes()))
    emit(OUT/'index.json',data)
    print(json.dumps(data,ensure_ascii=False,indent=2))
if __name__=='__main__':run()
