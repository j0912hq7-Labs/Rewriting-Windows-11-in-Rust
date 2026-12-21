"""N7 UDF authoring and physical verification. No installation, QA or publishing claims."""
from pathlib import Path
from contextlib import ExitStack
import datetime,hashlib,json,os,sys,shutil,subprocess as sp,time,stat,struct,re,collections
ROOT=Path('E:/s2c/S2C_R4')
HOME=ROOT/'qa/schemeb/postuser/recompose7'
SRC=HOME.parent/'recompose'
SELF=HOME/'optical7.py'
SEED_META='d148ca5cddc0e4bf7843204cacb7ca8648ed692cd81ae141af4bdaa91e551627'
PINNED_NEW={"source_inputs7.py":"febb5a97005c81f8aa7caddac2007a51e33dd0c27a5d37aa30536831a6e02771","plan7.py":"dc519970e1bddce096e8e2f219aadf72748183f8eb692e4d43a6125176eaa214","compare7.py":"a8b310b32c74a27fd7462d999b130ff908394ecffc9f635180b49cb81edd56bc","recompose7.py":"889bc7403e3b0201fe273d92e10d7c702945d9cebd781ecd764a520e054335d4"}
PINNED={
 'source_inputs.py':'24122cf170f9cc40718e7fa38d917c5959128b35f9b633d5b5eeffb329b40226',
 'plan.py':'e007472a3b517ddb5b50c7564b8d6f337f6cb9ea03d500a2684d4c11f387e02a',
 'compare.py':'ae22ec863e26cfa68403b264ae3b29194751ff18af4c51f79ae9615033ccf282',
 'recompose.py':'d43b9f09cefa46a425c2dd27c19ae23c24930d59c8ad78d6c3f7f071594573b2',
 'approval.py':'7200ebac3ee21a8a89c6421dfeb0550619d51000b60f1b2428aa766836924880',
 'release_pe.py':'ee2f895e6d98541ada74f1efde966ecee3916dba4306f93a180d2266a0506af8',
 'optical.py':'a8e3c1e2a2253b9dc422da44440583873643689b64f21939aad4dd2fd3480fee'}
def demand(ok,why):
    if not ok:raise RuntimeError(why)
def check_static():
    demand(sys.flags.isolated and sys.flags.utf8_mode and sys.dont_write_bytecode and __debug__ and
           os.name=='nt'and Path.cwd()==ROOT==ROOT.resolve()and Path(__file__).resolve()==SELF,'python -I -B -X utf8 from R4')
    for p in (SELF,*SELF.parents,SRC):
        demand(p.resolve(strict=True)==p and not p.lstat().st_file_attributes&1024,'no links')
    for name,pin in (PINNED|PINNED_NEW).items():
        x=(SRC if name in PINNED else HOME)/name
        demand(x.resolve()==x and not x.lstat().st_file_attributes&1024 and x.stat().st_nlink==1 and
               hashlib.sha256(x.read_bytes()).hexdigest()==pin,'pinned source '+name)
check_static()
os.environ.update(TEMP=str(HOME),TMP=str(HOME),TMPDIR=str(HOME))
sys.path.insert(0,str(HOME))
import recompose7 as rc
from source_inputs7 import direct,small,jsonread,encode,sha,instant,N6_IN,N6_OUT,N6_SOURCE,N6EXT,N6INT,PENDING,N6A,pair6,N5SHA
import optical as opt
PURPOSE='N7 clean installation ISO, independent installation and final review required'
B=4<<20
def configure(label,run):
    global W,OUT,DEST,STAGE
    demand(re.fullmatch(r'iso[0-9]{2}',run),'isoNN directory')
    folder=rc.folder(label)
    W=folder/'wim';OUT=folder/run;DEST=OUT/opt.NAME;STAGE=OUT/'disc'
    demand(OUT.resolve()==OUT and W.resolve()==W and OUT.parent.parent==HOME,'fixed N7 output path')
def note(*items):print(instant(),*items,flush=True)
def target(p):
    demand(p.is_relative_to(OUT)and '..'not in p.parts and p.resolve()==p and
           all(':'not in part for part in p.parts[1:]),'retest output only')
    direct(p.parent,True)
    return p
def save(p,doc):
    data=encode(doc)
    target(p)
    if not p.exists():
        with p.open('xb')as f:
            demand(f.write(data)==len(data),'write')
            f.flush();os.fsync(f.fileno())
    demand(small(p)==data,'output drift '+p.name)
    return sha(data)
def deps():
    check_static()
    demand(opt.SEED_PIN==SEED_META and opt.NAME=='S2C_29716.1001_x64_zh-CN.iso'and opt.LABEL=='S2C_29716'and
           opt.recipe()==PINNED and rc.scripts()==PINNED_NEW,'same mastering toolchain')
    for p,pin in opt.BINS.items():small(p,pin)
    direct(opt.LIB,True)
    libpins={p.name:sha(small(p))for p in opt.LIB.glob('*.py')}
    demand(sha(json.dumps(libpins,sort_keys=True).encode())==opt.LIB_HASH,'UDF library')
    if str(opt.SUPPORT)not in sys.path:sys.path.insert(0,str(opt.SUPPORT))
    import pycdlib
    demand(Path(pycdlib.__file__)==opt.LIB/'__init__.py'and
           hasattr(pycdlib.PyCdlib,'get_file_byte_extents'),'UDF reader path')
    for k,m in list(sys.modules.items()):
        if k=='pycdlib'or k.startswith('pycdlib.'):
            x=Path(m.__file__)
            demand(x.parent==opt.LIB and x.name in libpins,'reader origin')
    return {str(p):pin for p,pin in opt.BINS.items()}|{'pycdlib':opt.LIB_HASH}
def lock(stack,guard,path,n):
    st=direct(path)
    demand(st.st_size==n,'unexpected size '+path.name)
    h=guard.handle(stack,path,False)
    d=rc.wf.GetFileInformationByHandle(h)
    demand((d[8]<<32|d[9])==st.st_ino and d[7]==1 and (d[5]<<32|d[6])==n and
           rc.wf.GetFinalPathNameByHandle(h,0).casefold()==('\\\\?\\'+str(path)).casefold(),'source handle')
def metadata(label,clean_pin):
    rec,report,guard=rc.metadata7(label,clean_pin)
    demand(rec['image']==str(W/'install.wim')and rec['pair']==pair6(N6_IN,N6_OUT)and
           rec['imageSha256']not in (N5SHA,rc.N6SHA,opt.qa.TRIAL)and
           report['inserted'][rc.ANSWER]['sha256']==N6_IN,'only clean N7 WIM')
    q=dict(cleanReceipt=clean_pin,cleanWim=rec['imageSha256'],bytes=rec['bytes'],source=rc.SOURCE_SHA,winre=rc.WR_SHA,
           plan=rec['plan'],batch=rec['batch'],guard=rec['guard'],setup=N6_OUT,embedded=N6_IN,peReceipt=N6_SOURCE,
           pair=rec['pair'],inventory=rec['inventorySha256'],preservation=rec['proof'],readback=rec['readback'],
           setupXml=rec['setupXml'],clean01Parity=rec['clean01Parity'],metadata=SEED_META,purpose=PURPOSE,publishable=False)
    return guard,rec,q
def sources(q):
    files=opt.original()
    sizes=opt.original_sizes(files)
    demand(q['pair']==pair6(N6_IN,N6_OUT)and q['embedded']==N6_IN and q['setup']==N6_OUT,'answers')
    files.update({opt.INSTALL:q['cleanWim'],opt.ANSWER:N6_OUT})
    sizes.update({opt.INSTALL:q['bytes'],opt.ANSWER:q['pair']['externalBytes']})
    demand(len(files)==len(sizes)==981 and files[opt.PE]==opt.BOOT_PIN,'exactly 979 original PE files plus two N7 inputs')
    return files,sizes
class Pace:
    """Single reader with an upper throughput limit, no background jobs."""
    def __init__(self,rate):
        self.rate=rate*(1<<20);self.begin=time.monotonic();self.mark=self.begin;self.tot=0
    def charge(self,n):
        self.tot+=n
        now=time.monotonic()
        if now-self.mark>30:
            note('streamed',self.tot>>20,'MiB');self.mark=now
        wait=self.begin+self.tot/self.rate-now
        if wait>0.003:time.sleep(wait)
def source(n):
    if n==opt.INSTALL:return W/'install.wim'
    if n==opt.ANSWER:return N6EXT
    opt.installer_name(n)
    return opt.SEED/n
def stage_one(n,pin,length,pace):
    src=source(n)
    before=direct(src)
    demand(before.st_size==length,'source length '+n)
    dst=STAGE/n
    demand(dst.resolve()==dst and dst.is_relative_to(STAGE)and '..'not in dst.parts,'stage path')
    dst.parent.mkdir(parents=True,exist_ok=True)
    target(dst)
    if dst.exists():
        demand(direct(dst).st_size==length,'incomplete stage '+n)
        with dst.open('rb')as staged:demand(hashlib.file_digest(staged,'sha256').hexdigest()==pin,'staged drift '+n)
    h=hashlib.sha256();size=0
    with ExitStack()as group:
        reader=group.enter_context(src.open('rb'))
        writer=None if dst.exists()else group.enter_context(dst.open('xb'))
        demand(os.path.samestat(before,os.fstat(reader.fileno())),'source identity '+n)
        while data:=reader.read(B):
            h.update(data);size+=len(data)
            if writer:demand(writer.write(data)==len(data),'short stage write')
            if length>B:pace.charge(len(data))
        if writer and length>B:
            writer.flush();os.fsync(writer.fileno())
    after=direct(src)
    demand(os.path.samestat(before,after)and before.st_mtime_ns==after.st_mtime_ns and
           size==length==direct(dst).st_size and h.hexdigest()==pin,'source checksum '+n)
def stage(files,sizes):
    demand(len(files)==981 and set(files)==set(opt.original())|{opt.INSTALL,opt.ANSWER}and
           files[opt.INSTALL]not in (N5SHA,rc.N6SHA,opt.qa.TRIAL,rc.SOURCE_SHA,rc.BASE_SHA) and files[opt.ANSWER]==N6_OUT,'approved 981 files only')
    if not STAGE.exists():target(STAGE).mkdir()
    direct(STAGE,True)
    pace=Pace(112)
    for n in sorted(files,key=lambda n:(-sizes[n],n)):
        if sizes[n]>64*2**20:note('stage',n,sizes[n])
        stage_one(n,files[n],sizes[n],pace)
    found=set();dirs=set()
    for root,sub,leaves in os.walk(STAGE,followlinks=False):
        base=Path(root)
        for n in sub:
            child=base/n;direct(child,True);dirs.add(child.relative_to(STAGE).as_posix())
        for n in leaves:
            child=base/n;k=child.relative_to(STAGE).as_posix()
            demand(k in files and direct(child).st_size==sizes[k],'unexpected file or size')
            found.add(k)
    demand(found==set(files)and dirs==opt.exact_dirs(files),'staging file tree')
def invoke(action,cmd):
    demand((action=='master'and cmd==opt.args_for(OUT))or
           (action=='list'and cmd==[str(opt.SEVEN),'l','-slt',str(DEST)]),'approved operator')
    p=target(OUT/(action+'.command.json'));log=target(OUT/(action+'.log'))
    if not p.exists():
        if action=='master':demand(not target(DEST).exists(),'unexpected ISO')
        env=rc.environment(OUT)
        with log.open('xb')as logstream:
            ret=sp.run(cmd,cwd=OUT,env=env,stdin=sp.DEVNULL,stdout=logstream,stderr=logstream,
                       creationflags=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS)
        save(p,dict(command=cmd,exit=ret.returncode,utc=instant()))
    receipt=jsonread(p)
    demand(receipt['exit']==0 and receipt['command']==cmd and small(log),'failed '+action)
    return sha(small(p))
def inspect():
    import pycdlib
    iso=pycdlib.PyCdlib()
    iso.open(str(DEST))
    try:
        demand(iso.has_udf()and iso.logical_block_size==2048,'UDF')
        vol,=iso.udf_main_descs.logical_volumes
        demand(opt.logical_label(vol.logical_vol_ident)==opt.LABEL and vol.domain_ident.suffix[:2]==b'\x02\x01','UDF 1.02')
        names=[];dirs=[]
        for root,sub,leaves in iso.walk(udf_path='/'):
            names.extend((root.rstrip('/')+'/'+n).lstrip('/')for n in leaves)
            dirs.extend((root.rstrip('/')+'/'+n).lstrip('/')for n in sub)
        demand(len(names)==len(set(names))==981 and len(dirs)==len(set(dirs)),'UDF uniqueness')
        physical={}
        for n in names:
            key='/'+n;entry=iso.get_record(udf_path=key)
            demand(entry.is_file(),'file object')
            physical[n]=(entry.get_data_length(),list(iso.get_file_byte_extents(udf_path=key)))
        return physical,dirs
    finally:iso.close()
def stream_verify(files,sizes):
    # Hash every unique physical extent, in logical order for each member, and the entire ISO in one pass.
    size=direct(DEST).st_size
    demand(size>sizes[opt.INSTALL]+sizes[opt.PE]and size%2048==0,'ISO length')
    members,dirs=inspect()
    demand(members.keys()==files.keys()and set(dirs)==opt.exact_dirs(files),'exact UDF directory and file membership')
    edges=collections.defaultdict(list)
    contexts={}
    for n,(length,parts)in members.items():
        demand(length==sizes[n]and parts and sum(x[1]for x in parts)==length,'UDF file length '+n)
        contexts[n]=hashlib.sha256()
        for i,(off,count)in enumerate(parts):
            demand(0<=off<size and 0<count<=size-off,'extent bounds')
            edges[(off,count)].append((n,i))
    seen=collections.Counter();whole=hashlib.sha256();pace=Pace(140)
    with DEST.open('rb')as disk:
        chain=opt.boot_catalog(disk,size,files,sizes)
        disk.seek(0)
        def pump(left,outputs):
            while left:
                b=disk.read(min(left,B));demand(b,'short ISO read')
                for h in outputs:h.update(b)
                left-=len(b);pace.charge(len(b))
        for (off,count),targets in sorted(edges.items()):
            demand(off>=disk.tell(),'overlapping nonidentical extents')
            pump(off-disk.tell(),(whole,))
            for n,i in targets:
                demand(seen[n]==i,'unordered extents '+n)
                seen[n]+=1
            pump(count,[whole]+[contexts[n]for n,i in targets])
        pump(size-disk.tell(),(whole,))
        demand(disk.tell()==size and not disk.read(1),'trailing ISO data')
    rows={}
    for n,(length,parts)in members.items():
        actual=contexts[n].hexdigest()
        demand(seen[n]==len(parts)and actual==files[n],'ISO SHA mismatch '+n)
        rows[n]=dict(bytes=length,sha256=actual,extents=len(parts))
    demand(set(chain['images'])=={opt.BIOS,opt.EFI}and chain['images'][opt.BIOS]['sha256']==files[opt.BIOS]and
           chain['images'][opt.EFI]['sha256']==files[opt.EFI],'dual boot images')
    return chain,rows,whole.hexdigest(),len(dirs)
def compare_listing(sizes):
    # Independently match 7-Zip's UDF file list, directory names and byte counts.
    raw=small(OUT/'list.log').decode('utf-8','replace').replace('\r','')
    records=[dict(ln.split(' = ',1)for ln in sec.splitlines()if ' = 'in ln)for sec in raw.split('\n\n')]
    paths=[(rec['Path'].replace('\\','/'),rec.get('Folder'),int(rec.get('Size')or 0))
        for rec in records if rec.get('Folder')in ('+','-')and 'Path'in rec]
    files={path:b for path,folder,b in paths if folder=='-'}
    dirs={path for path,folder,b in paths if folder=='+'}
    demand(files==sizes and dirs==opt.exact_dirs(sizes) and len(paths)==len(files)+len(dirs),'7-Zip directory parity')
def main(mode,label,run,clean_pin,*tail):
    configure(label,run)
    demand(mode in ('iso','check') and len(tail)==int(mode=='check'),
        'iso cleanNN isoNN WIM_RECEIPT | check cleanNN isoNN WIM_RECEIPT ISO_RECEIPT')
    tester=sha(small(SELF));tools=deps()
    note('N7 check clean WIM, answer pair and PE sources')
    guard,w,q=metadata(label,rc.checked_pin(clean_pin))
    files,sizes=sources(q)
    with ExitStack()as stack:
        lock(stack,guard,W/'install.wim',w['bytes'])
        lock(stack,guard,N6EXT,sizes[opt.ANSWER])
        lock(stack,guard,N6INT,w['pair']['internalBytes'])
        lock(stack,guard,opt.SEED/opt.PE,sizes[opt.PE])
        if mode=='iso':
            demand(shutil.disk_usage(HOME).free>2*sum(sizes.values())+2*(1<<30),'free space')
            if not OUT.exists():target(OUT).mkdir()
            direct(OUT,True)
            demand(not (OUT/'verified.json').exists(),'already completed, use check')
            provenance=save(OUT/'provenance.json',q);manifest=save(OUT/'manifest.json',files)
            note('copy and SHA original PE, N7 external XML and clean WIM')
            stage(files,sizes)
            note('N7 master UDF BIOS + UEFI')
            invoke('master',opt.args_for(OUT))
        else:
            direct(OUT,True)
            existing=jsonread(OUT/'verified.json',rc.checked_pin(tail[0]))
            provenance=sha(small(OUT/'provenance.json'));manifest=sha(small(OUT/'manifest.json'))
            demand(rc.digest(W/'install.wim')['sha256']==q['cleanWim'],'clean WIM verification')
        size=direct(DEST).st_size;lock(stack,guard,DEST,size)
        note('read full ISO and all logical UDF extents, BIOS and EFI')
        boot,rows,disc_hash,ndirs=stream_verify(files,sizes)
        if mode=='iso':
            save(OUT/'udf.json',rows)
            invoke('list',[str(opt.SEVEN),'l','-slt',str(DEST)])
        compare_listing(sizes)
        demand(small(OUT/'provenance.json',provenance)==encode(q) and
               small(OUT/'manifest.json',manifest)==encode(files)and small(OUT/'udf.json')==encode(rows),'evidence content')
        for name,expected in [('master',opt.args_for(OUT)),('list',[str(opt.SEVEN),'l','-slt',str(DEST)])]:
            doc=jsonread(OUT/(name+'.command.json'))
            demand(doc['command']==expected and doc['exit']==0 and small(OUT/(name+'.log')),'authoring exit '+name)
        demand(deps()==tools and sha(small(SELF))==tester and metadata(label,clean_pin)[1:]==(w,q)and
               not any((OUT/name).exists()for name in ('internal.json','nna-first.json','review.json')),
               'unexpected evidence or input drift')
        item=dict(utc=instant()if mode=='iso'else existing['utc'],purpose=PURPOSE,publishable=False,acceptance=PENDING,
                  tester=tester,scripts=PINNED|PINNED_NEW,tools=tools,provenance=provenance,cleanReceipt=clean_pin,
                  original=q['cleanWim'],peReceipt=N6_SOURCE,setup=N6_OUT,embedded=N6_IN,setupMetadata=SEED_META,
                  image=str(DEST),sha256=disc_hash,bytes=size,udf=sha(encode(rows)),embedded_wim=rows[opt.INSTALL]['sha256'],
                  entries=len(rows),directories=ndirs,manifest=manifest,boot=boot,label=opt.LABEL,format='UDF 1.02, BIOS + UEFI',
                  master=sha(small(OUT/'master.command.json')),listing=sha(small(OUT/'list.log')),
                  listingCommand=sha(small(OUT/'list.command.json')),masterLog=sha(small(OUT/'master.log')))
        if mode=='iso':pin=save(OUT/'verified.json',item)
        else:
            demand(existing==item,'independent readback drift')
            pin=tail[0]
        note('N7 ISO physical verification only',str(DEST),size,disc_hash,'verified.json',pin,'builder',tester)
        return item
if __name__=='__main__':main(*sys.argv[1:])
