"""Author private dual-boot Setup ISO from a clean WIM and submitted QA. No publication."""
from pathlib import Path
from contextlib import ExitStack
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
import approval as qa,recompose as rc,release_pe as pe
from source_inputs import check,direct,small,jsonread,sha,encode,digest,instant,put
from source_inputs import ROOT,R,S,D,ANS,EXTERNAL,INTERNAL,WR_SHA
import struct,os,re,hashlib,json,subprocess,shutil
NAME='S2C_29716.1001_x64_zh-CN.iso'
LABEL='S2C_29716'
SEED=ROOT/'images/qa-staging/r4nl29716/disc'
SEED_RECEIPT=ROOT/'evidence/media/pe29716a/setup.json'
SEED_PIN='d148ca5cddc0e4bf7843204cacb7ca8648ed692cd81ae141af4bdaa91e551627'
SUPPORT=ROOT.parent/'QA_20261218_3VM/support'
LIB=SUPPORT/'pycdlib'
LIB_HASH='9ccc516a068405d13eb895d7d2f48dee9670c997a933696240724d06d070b9ab'
OSCDIMG=ROOT.parent/'Toolkit_v12.4/Bin/x64/oscdimg.exe'
SEVEN=Path('D:/7z/7-Zip/7z.exe')
BINS={OSCDIMG:'f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76',
      SEVEN:'dc0493429fe28136fcb177a0e77c9875cbb3b0bff5f2f8eeba4df302e98cef76',
      SEVEN.with_suffix('.dll'):'5a29a81b8b4fe800a22ca8a499a102b0df5017e86fd46d92eaebfc4faae7d174'}
INSTALL='sources/install.wim'
ANSWER='autounattend.xml'
BIOS='boot/etfsboot.com';EFI='efi/microsoft/boot/efisys.bin';PE='sources/boot.wim'
BOOT_PIN='ff74ddad3f0912af51062f001ec21390f95447fa07f9e5020073f382b5cf5dec'
def recipe():
    qa.scope()
    return {n:sha(small(D/n))for n in ('approval.py','optical.py','release_pe.py')}|rc.scripts()
def dependencies():
    cand=jsonread(R/'candidate.json',qa.CAND)
    check(cand['tools']=={str(x):h for x,h in [(rc.TOOL,rc.PINS[rc.TOOL]),(rc.DLL,rc.PINS[rc.DLL]),(OSCDIMG,BINS[OSCDIMG]),(SEVEN,BINS[SEVEN])]},'tool identities')
    for path,h in BINS.items():small(path,h)
    for path in (rc.TOOL,rc.DLL):small(path,rc.PINS[path])
    direct(LIB,True)
    pins={p.name:sha(small(p))for p in LIB.glob('*.py')}
    check(sha(json.dumps(pins,sort_keys=True).encode())==LIB_HASH and
          pins['__init__.py']=='7ebb91a944272917feea4f1415339d660e28a6321c0fcfe8985faa4a145ed254','complete UDF reader')
    if str(SUPPORT) not in sys.path:sys.path.insert(0,str(SUPPORT))
    import pycdlib
    check(Path(pycdlib.__file__)==LIB/'__init__.py'and hasattr(pycdlib.PyCdlib,'get_file_byte_extents'),'UDF reader path and extent support')
    for name,mod in list(sys.modules.items()):
        if name=='pycdlib' or name.startswith('pycdlib.'):
            path=Path(mod.__file__)
            check(path.parent==LIB and path.name in pins,'unexpected reader module')
    return {str(k):v for k,v in BINS.items()}|{'pycdlib':LIB_HASH}
def installer_name(name):
    check(type(name)is str and name and name==name.strip()and not re.search(r'[\\:*?"<>|\x00-\x1f]',name) and
          not name.startswith('/') and all(x and not x.endswith(('.',' '))and not os.path.isabs(x)and
          not Path(x).is_reserved() for x in name.split('/'))and Path(name).as_posix()==name,'unsafe setup member '+str(name))
    lower=name.casefold()
    check((not lower.endswith(('.esd','.wim','.swm','.iso','.img','.vhd','.vhdx'))or name==PE) and
          Path(lower).name not in ('unattend.xml',ANSWER),'not an original setup member '+name)
def original():
    doc=jsonread(SEED_RECEIPT,SEED_PIN)
    check(doc['build']=='10.0.29716.1001'and doc['language']=='zh-CN'and doc['arch']=='amd64'and
          doc['layout_source']=='native1'and doc['winre_sha256']==WR_SHA and
          doc['boot_sha256']==BOOT_PIN and doc['boot_size']==741284549,'original setup identity')
    rows={k.replace('\\','/'):v for k,v in doc['files'].items()}
    check(len(doc['files'])==len(rows)==len({k.casefold()for k in rows})==979 and rows[PE]==BOOT_PIN and
          {BIOS,EFI,'bootmgr','bootmgr.efi','setup.exe','sources/setup.exe','efi/boot/bootx64.efi'}<=rows.keys(),'original setup set')
    for n,h in rows.items():installer_name(n);rc.checked_pin(h)
    return rows
def original_sizes(files,inspect_small=False):
    check(files==original(),'setup manifest only')
    sizes={}
    for n,h in files.items():
        path=SEED/n
        info=direct(path)
        sizes[n]=info.st_size
        if inspect_small and n!=PE:small(path,h)
    check(sum(sizes.values())==927240536 and min(sizes.values())>0 and sizes[BIOS]==4096 and
          sizes[EFI]==1474560 and sizes[PE]==741284549,'original setup sizes')
    return sizes
def source(wdir,n,files):
    check(wdir.parent.parent==D and wdir.name=='wim'and wdir==rc.folder(wdir.parent.name)/'wim','clean root')
    if n==INSTALL:return wdir/'install.wim'
    if n==ANSWER:return pe.XML
    installer_name(n)
    check(n in files,'undeclared Setup input')
    return SEED/n
def layout(label,run):
    check(re.fullmatch('iso[0-9]{2}',run),'isoNN run id')
    out=rc.folder(label)/run
    check(out.parent.parent==D and out.resolve()==out,'private master directory')
    return out,out/'disc',out/NAME
def attach_answer(q):
    proof=pe.approved()
    check(q['setup']==EXTERNAL and q['embedded']==INTERNAL,'original nn04 setup')
    q.update(trialSetup=EXTERNAL,setup=proof['answer'],pe=proof)
def sources(q):
    files=original();sizes=original_sizes(files)
    check(rc.checked_pin(q['cleanWim'])not in (qa.TRIAL,rc.BASE_SHA,rc.SOURCE_SHA,WR_SHA) and q['setup']==pe.SETUP and q['trialSetup']==EXTERNAL and q['embedded']==INTERNAL and q['pe']==pe.approved(),'clean-only inputs')
    entries=files|{INSTALL:q['cleanWim'],ANSWER:pe.SETUP}
    sizes.update({INSTALL:q['bytes'],ANSWER:len(small(pe.XML,pe.SETUP))})
    check(len(sizes)==len(entries)==981 and set(sizes)==set(entries),'exact UDF input count')
    return entries,sizes
def exact_dirs(files):
    return {p.as_posix()for k in files for p in Path(k).parents if p!=Path('.')}
def stage(wdir,out,media,files,sizes):
    check(out.parent==wdir.parent and out.parent.parent==D and media==out/'disc'and
          set(files)==set(original())|{INSTALL,ANSWER}and sizes.keys()==files.keys(),'stage output')
    rc.create(media)
    for n in sorted(files):
        src=source(wdir,n,files)
        before=direct(src)
        check(before.st_size==sizes[n],'source length '+n)
        target=media/n
        target.parent.mkdir(parents=True,exist_ok=True)
        direct(target.parent,True)
        check(target.resolve()==target and target.is_relative_to(media),'stage member '+n)
        h=hashlib.sha256()
        with src.open('rb')as reader,target.open('xb')as writer:
            check(os.path.samestat(before,os.fstat(reader.fileno())),'source identity '+n)
            while block:=reader.read(4<<20):
                check(writer.write(block)==len(block),'short staging write '+n)
                h.update(block)
        after=direct(src)
        check(os.path.samestat(before,after)and before.st_mtime_ns==after.st_mtime_ns and
              h.hexdigest()==files[n]and direct(target).st_size==sizes[n],'changed setup input '+n)
    found=set();dirs=set()
    for root,sub,leaves in os.walk(media,followlinks=False):
        root=Path(root)
        for name in sub:
            path=root/name;direct(path,True)
            dirs.add(path.relative_to(media).as_posix())
        for name in leaves:
            path=root/name;key=path.relative_to(media).as_posix()
            check(key in files and direct(path).st_size==sizes[key]and digest(path)['sha256']==files[key],'staged SHA-256 '+key)
            found.add(key)
    check(found==set(files)and dirs==exact_dirs(files),'fresh 981-file installation tree')
def args_for(out):
    media=out/'disc'
    bios=media/BIOS;efi=media/EFI
    return [str(OSCDIMG),'-m','-o','-u2','-udfver102','-l'+LABEL,
            f'-bootdata:2#p0,e,b{bios}#pEF,e,b{efi}',str(media),str(out/NAME)]
def invoke(out,action):
    check(out==layout(out.parent.name,out.name)[0]and action in ('master','list'),'permitted media command')
    direct(out,True);dest=out/NAME
    if action=='master':
        direct(out/'disc',True)
        check(not dest.exists() and dest.resolve()==dest,'new ISO destination')
        args=args_for(out)
    else:
        direct(dest)
        args=[str(SEVEN),'l','-slt',str(dest)]
    dependencies()
    with (out/(action+'.log')).open('xb')as log:
        result=subprocess.run(args,cwd=out,env=rc.environment(out),stdin=subprocess.DEVNULL,stdout=log,stderr=log,creationflags=subprocess.CREATE_NO_WINDOW)
    put(out/(action+'.command.json'),encode({'command':args,'exit':result.returncode,'utc':instant()}))
    check(result.returncode==0,'inspect '+str(out/(action+'.log')))

def boot_catalog(stream,length,files,sizes):
    def read(lba,count):
        check(lba>0 and count>0 and 2048*lba+count<=length,'catalog bounds')
        stream.seek(lba*2048);data=stream.read(count)
        check(len(data)==count,'short catalog data')
        return data
    hdr=read(17,2048)
    check(hdr.startswith(b'\x00CD001\x01EL TORITO SPECIFICATION'),'El Torito boot descriptor')
    lba=struct.unpack_from('<I',hdr,71)[0]
    check(17<lba<65536,'catalog offset')
    cat=read(lba,2048)
    check(cat[:2]==b'\x01\x00' and cat[30:32]==b'\x55\xaa' and sum(struct.unpack('<16H',cat[:32]))%65536==0 and
          cat[64:68]==b'\x91\xef\x01\x00','valid BIOS and last EFI section')
    chain={}
    for slot,name in ((32,BIOS),(96,EFI)):
        sectors,at=struct.unpack_from('<HI',cat,slot+6)
        size=sizes[name]
        check(cat[slot:slot+2]==b'\x88\x00'and lba<at and 0<512*sectors<=size<=8*2**20,'bootable no-emulation entry '+name)
        data=read(at,size)
        check(sha(data)==files[name],'boot image data '+name)
        chain[name]={'lba':at,'sectors':sectors,'bytes':size,'sha256':files[name]}
    check(chain[BIOS]['lba']!=chain[EFI]['lba'],'different BIOS/EFI data')
    return dict(catalog_lba=lba,catalog_hash=sha(cat),images=chain)
def logical_label(data):
    check(len(data)==128 and data[0]in (8,16)and 1<data[-1]<128,'OSTA logical volume identifier')
    body=data[1:data[-1]]
    return body.decode('latin-1'if data[0]==8 else 'utf-16be')
def extent_hash(stream,maxbytes,parts,expected):
    check(parts and sum(n for _,n in parts)==expected,'allocation descriptors cover logical bytes')
    h=hashlib.sha256()
    for off,length in parts:
        check(0<=off<maxbytes and length>0 and off+length<=maxbytes,'UDF allocation out of bounds')
        stream.seek(off)
        while length:
            block=stream.read(min(length,4<<20))
            check(block,'short UDF read')
            h.update(block);length-=len(block)
    return h.hexdigest()
def inspect_disc(dest,files,sizes):
    dependencies()
    import pycdlib
    size=direct(dest).st_size
    check(size>sizes[INSTALL]+sizes[PE] and size%2048==0,'optical image size')
    lib=pycdlib.PyCdlib()
    lib.open(str(dest))
    try:
        check(lib.has_udf() and lib.logical_block_size==2048,'UDF disc')
        vol,=lib.udf_main_descs.logical_volumes
        check(logical_label(vol.logical_vol_ident)==LABEL and vol.domain_ident.suffix[:2]==b'\x02\x01','UDF 1.02 and correct volume label')
        found=[];directories=[]
        for root,dirs,leaves in lib.walk(udf_path='/'):
            found.extend((root.rstrip('/')+'/'+n).lstrip('/')for n in leaves)
            directories.extend((root.rstrip('/')+'/'+n).lstrip('/')for n in dirs)
        check(len(found)==981 and set(found)==set(files) and len(directories)==len(set(directories)) and
              set(directories)==exact_dirs(files),'exact UDF files and directories')
        rows={}
        with dest.open('rb')as stream:
            chain=boot_catalog(stream,size,files,sizes)
            for name in sorted(found):
                path='/'+name
                record=lib.get_record(udf_path=path)
                length=record.get_data_length()
                check(record.is_file() and length==sizes[name],'UDF file length '+name)
                # A WIM > 4 GiB can use many allocation descriptors. Hash each in logical order.
                parts=lib.get_file_byte_extents(udf_path=path)
                h=extent_hash(stream,size,parts,length)
                check(h==files[name],'UDF readback '+name)
                rows[name]=dict(bytes=length,sha256=h,extents=len(parts))
    finally:lib.close()
    check(rows[ANSWER]['sha256']==pe.SETUP and rows[PE]['sha256']==BOOT_PIN and rows[INSTALL]['sha256']==files[INSTALL],'embedded setup')
    return chain,rows
def iso(label,run,clean_pin,qa_pin):
    pe.approved()
    out,media,dest=layout(label,run)
    check(not out.exists(),'ISO run id already used')
    code=recipe();tools=dependencies()
    with ExitStack()as locks:
        q,w=qa.clean(locks,label,rc.checked_pin(clean_pin),rc.checked_pin(qa_pin))
        attach_answer(q)
        files,sizes=sources(q)
        check(shutil.disk_usage(D).free>2*sum(sizes.values())+2*2**30,'room for both the staging tree and ISO')
        rc.create(out)
        put(out/'provenance.json',encode(q))
        put(out/'manifest.json',encode(files))
        print(instant(),'stage 979 original Setup files + manual PE + clean WIM with nn04',flush=True)
        stage(out.parent/'wim',out,media,files,sizes)
        print(instant(),'master UDF BIOS + UEFI',flush=True)
        invoke(out,'master')
        guard=rc.module(rc.GUARD)
        direct(dest)
        guard.handle(locks,dest,False)
        print(instant(),'read all 981 UDF files and both boot images',flush=True)
        chain,rows=inspect_disc(dest,files,sizes)
        put(out/'udf.json',encode(rows))
        invoke(out,'list')
        sha_disc=digest(dest)
        qa.unchanged(label,w,q)
        check(pe.approved()==q['pe']and code==recipe()and tools==dependencies()and small(out/'manifest.json')==encode(files)and small(out/'provenance.json')==encode(q),'locked inputs')
        result=dict(utc=instant(),scripts=code,tools=tools,acceptance=qa_pin,provenance=sha(encode(q)),
            cleanReceipt=clean_pin,original=q['cleanWim'],trial=qa.TRIAL,trialSetup=EXTERNAL,peReceipt=pe.PE_PIN,setup=pe.SETUP,embedded=INTERNAL,setupMetadata=SEED_PIN,
            image=str(dest),sha256=sha_disc['sha256'],bytes=sha_disc['bytes'],udf=sha(encode(rows)),
            embedded_wim=rows[INSTALL]['sha256'],entries=len(rows),manifest=sha(encode(files)),boot=chain,
            label=LABEL,format='UDF 1.02, BIOS + UEFI',master=sha(small(out/'master.command.json')),listing=sha(small(out/'list.log')))
        put(out/'verified.json',encode(result))
        print('Private ISO',dest,sha_disc['sha256'],'verified.json',sha(encode(result)),flush=True)
def validate_iso(stack,label,run,q,pin):
    out,media,dest=layout(label,run)
    item=jsonread(out/'verified.json',rc.checked_pin(pin))
    files,sizes=sources(q)
    check(item['acceptance']==q['review'] and item['cleanReceipt']==q['cleanReceipt'] and
          item['provenance']==sha(encode(q)) and small(out/'provenance.json',item['provenance'])==encode(q) and
          item['entries']==981 and item['manifest']==sha(encode(files))and small(out/'manifest.json',item['manifest'])==encode(files)and
          item['trial']==qa.TRIAL and item['original']==item['embedded_wim']==q['cleanWim'] and
          item['setup']==pe.SETUP and item['trialSetup']==EXTERNAL and item['peReceipt']==pe.PE_PIN and item['embedded']==INTERNAL and item['image']==str(dest) and
          item['label']==LABEL and item['format']=='UDF 1.02, BIOS + UEFI'and item['setupMetadata']==SEED_PIN and
          item['scripts']==recipe() and item['tools']==dependencies(),'ISO receipt')
    command=jsonread(out/'master.command.json',item['master'])
    check(command['command']==args_for(out) and command['exit']==0 and small(out/'list.log',item['listing']),'authoring receipt')
    qa.locked_file(stack,rc.module(rc.GUARD),dest,item['sha256'],item['bytes'])
    chain,rows=inspect_disc(dest,files,sizes)
    check(item['boot']==chain and small(out/'udf.json',item['udf'])==encode(rows),'repeat UDF readback')
    return dict(name=dest.name,path=str(dest),bytes=item['bytes'],sha256=item['sha256'],receipt=pin)
def validate_esd(stack,label,q,w,pin):
    out=rc.folder(label)/'esd';img=out/'install.esd'
    item=jsonread(out/'verified.json',rc.checked_pin(pin))
    check(item['cleanWimReceipt']==q['cleanReceipt']and item['source']==q['cleanWim'] and item['image']==str(img)and
          item['mode']=='new solid LZMS:100 64M export' and item['plan']==rc.PLAN_PIN and item['feedbackReceipt']==rc.FEEDBACK_PIN and
          item['scripts']==rc.scripts()and 0<item['bytes']<w['bytes']and item['imageSha256']not in (qa.TRIAL,q['cleanWim']),'clean ESD receipt')
    cmd=jsonread(out/'solid.command.json')
    check(cmd['exit']==0 and cmd['command'] in [[str(rc.TOOL),*map(str,rc.export_command(out,n))]for n in range(1,5)] and
          re.search(rb'(?im)^Compression\s*:\s*LZMS\b',small(out/'header.txt')),'fresh solid ESD')
    qa.locked_file(stack,rc.module(rc.GUARD),img,item['imageSha256'],item['bytes'])
    qa.content(out,item)
    check(item['parity']==q['trialParity']==rc.compare.identical(out.parent/'wim/wim-inventory.jsonl.gz',w['inventorySha256'],
         out/'wim-inventory.jsonl.gz',item['inventorySha256']),'ESD and WIM exact parity')
    return dict(name=img.name,path=str(img),bytes=item['bytes'],sha256=item['imageSha256'],receipt=pin)
def post_install(label,run,clean_pin,qa_pin,iso_pin,*tail):
    # 'check' validates an installation of the private candidate.
    # 'pair' additionally revalidates the solid ESD. Neither mode publishes.
    pe.approved()
    check(len(tail)in (1,2),'installation receipt required')
    first_pin=rc.checked_pin(tail[-1])
    with ExitStack()as locks:
        q,w=qa.clean(locks,label,rc.checked_pin(clean_pin),rc.checked_pin(qa_pin))
        attach_answer(q)
        disc=validate_iso(locks,label,run,q,iso_pin)
        approved=pe.first(q,disc,first_pin)
        items=[disc]
        if len(tail)==2:items.append(validate_esd(locks,label,q,w,tail[0]))
        qa.unchanged(label,w,q)
        check(pe.approved()==q['pe']and approved==pe.first(q,disc,first_pin),'PE or ISO review changed')
        result=dict(review=qa_pin,cleanReceipt=clean_pin,cleanWim=q['cleanWim'],trialParity=q['trialParity'],
                    peReceipt=pe.PE_PIN,setup=pe.SETUP,embedded=INTERNAL,isoTest=approved,outputs=items)
        print(encode(result).decode('utf-8'),end='')
if __name__=='__main__':
    op,*argv=sys.argv[1:]
    check({'iso':4,'check':6,'pair':7}.get(op)==len(argv),
          'iso cleanNN isoNN CLEAN_SHA REVIEW_SHA | check cleanNN isoNN CLEAN_SHA REVIEW_SHA ISO_SHA ISO_FIRST_SHA | pair cleanNN isoNN CLEAN_SHA REVIEW_SHA ISO_SHA ESD_SHA ISO_FIRST_SHA')
    for value in argv[2:]:rc.checked_pin(value)
    (iso if op=='iso'else post_install)(*argv)

