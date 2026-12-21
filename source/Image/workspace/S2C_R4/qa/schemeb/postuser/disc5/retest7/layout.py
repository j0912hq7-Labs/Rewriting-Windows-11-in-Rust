"""Fixed paths, immutable provenance, Q35 layout and unattached 64-GiB blank disk controls."""
from pathlib import Path
import os,sys,datetime,hashlib,json,re,stat,struct,subprocess,shutil,uuid,ctypes
from contextlib import ExitStack
ROOT=Path('E:/s2c/S2C_R4')
HERE=ROOT/'qa/schemeb/postuser/disc5/retest7'
REBUILD=HERE.parents[1]/'recompose7'
RETEST=REBUILD/'clean01'
LIVE=Path('D:/_s2c_r4_qa_20261218/retest7')
EVIDENCE=LIVE/'evidence/schemeb/r4nn29716/installs/disc7-retest'
WORK={'C':Path('C:/_s2c_clean_work/R4/retest7'),'D':Path('D:/_s2c_r4_qa_20261218/retest7')}
SHARED={'actions.py':'7ab8901b0f5a68c48c34c64ddf14f9141c64fb7ef620d9f10b884899aef50213',
        'monitor.py':'4dd25e85ecc66c2a7bc8422f3b903f09fee967ea8296c0e651f93ebce852cc50'}
PREVIOUS='094ac5664ca92bc9cfe63d125d255e674b7c672c59069b172cafff9f473b42be'
OLDWIM='5c4b5f97c76aa704dc5f6a43f2857a5f89e50af01509820a28416f3e07ff13db'
SETUP_META='d148ca5cddc0e4bf7843204cacb7ca8648ed692cd81ae141af4bdaa91e551627'
BUILDER='27c4e37da871e82dbd73d863bf914d0a6023656a04626d85bdd767444b55a2b3'
RECIPES={
 'source_inputs7.py':'febb5a97005c81f8aa7caddac2007a51e33dd0c27a5d37aa30536831a6e02771',
 'plan7.py':'dc519970e1bddce096e8e2f219aadf72748183f8eb692e4d43a6125176eaa214',
 'compare7.py':'a8b310b32c74a27fd7462d999b130ff908394ecffc9f635180b49cb81edd56bc',
 'recompose7.py':'889bc7403e3b0201fe273d92e10d7c702945d9cebd781ecd764a520e054335d4'}
DESK='6ef2042bdd05edf3415f35f6d51c769deaea81154054a6d3ef890e7648537e62'
SCRIPT='c9c4a4f379b41808786b0ea685d75ebaa6cef1f12a52d7353761d98c313dc061'
API='4f39618427c6131ad6b6654a59fa7c9da32e43eb94dd284877925c17018ac0c5'
PIN7='59fa01f3c26a78234640bf8772ebd3a332cf849ddac0e2fe9a92606acb9af012'
WIM7='667ad1d94dedd5f90c64d13ff11045cc585b808e35d321ce9149448015266752'
PLAN='6a3a24ccaf11ebc5e484c24bcf0e528cac8eee4c3240b3599040f30fd3f8a12d'
EXE='9d5f12984680b19612b0a6d6da616b2d23989d58f23bc3286c170a1903b6dd41'
PREVEXE='a54c3a470115f4eb102f6994ecc952b5116ecd76e94193339b95622b6507e921'
PIN6='a061ccde66b06e28e912002505a69c0f4452e762459ae7a2aa3abdbc140af843'
WIM6='adab0da4888855938c1167a6927a68f58e71ee9fb343d43aba664c75dd4fb5fd'
ISO6='544cd645a37e6f9a720086d4c6fa2e9c87b7bf7481d3e64d45ba767beda308c5'
MS=REBUILD.parent/'msread7'
ORIGINAL='3d2d94be25563e745f89df691ff8040bc705419a8b48fc0ef60642cd010b9254'
OLDISO='87b767de8958cc8ab0a06f910d7ec64cce5155a942bc7ccf69bf677b2e6930ae'
OLDPE='e27f7f657850b40cc8294232711c99469595f680bac859c0153e7fff379921b4'
OLDINT='24f5434f7786349318d4feef0804f2c7d20ca32c2a90087fa952acdaa09b227f'
BATCH='8f40369103336a7492dafc96f04dffe093a6090b33df1f4b33ccbca8a764ed2b'
PENDING='Independent N7 installation and functional review required before publication'
PURPOSE='N7 clean installation ISO, independent installation and final review required'
Q=Path('C:/Program Files/qemu')
EMU=Q/'qemu-system-x86_64.exe'
IMG=Q/'qemu-img.exe'
CODE=Q/'share/edk2-x86_64-code.fd'
VARS=Q/'share/edk2-i386-vars.fd'
BIOS=Q/'share/bios-256k.bin'
VGA=Q/'share/vgabios-stdvga.bin'
PINS={EMU:'47d57a6072e0bb3bd98f87926eb129eb1736dfe818c67b3b81ef7ce4edd0b3cd',
      IMG:'9d930582d0d574bb106d89982c547688e10b8f356192d302cc3d0ae4e8674534',
      CODE:'33090cc07675baa5190d9f1e84bf5176b33bcbfa9bacac522961150cdb6dbb2a',
      VARS:'5d2ac383371b408398accee7ec27c8c09ea5b74a0de0ceea6513388b15be5d1e',
      BIOS:'ae6f6aa973aaccc143f57aa960fb035fd9de4daee4ad0cd713322f8c259e7650',
      VGA:'e8fc9e55790dbe3cb31f019a3deb57206ba6c54f5e581adb2ab2677a9d391472'}
CPU='qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt,+cx16,+lahf_lm,-svm'
PORTS={'uefi':47631}
DISC='S2C_29716.1001_x64_zh-CN.iso'
NEW='9b24a59600c84667ae50c818d28af73554a79f2173587f348db3d0281fe9b63c'
EMBEDDED='e24d262cbd84e40923a730b7e306224c25070b011f326ebbbe13cf4590016e73'
PEPIN='0be51a21f7e6544bcec0f5854e8201f2519014bf4a7171d4fca24ba3412aa631'
TRIAL='4e6e9cc884b8abd24a8fcd610594b2c53ca53d7f973f0d9941c6a551716cc07a'
STATIC='408d04851455196a550f685683b2c23a9ad35f63e6d63d3c637f3c627b40f6a7'
MIB=1<<20;GIB=1<<30
def need(x,msg):
    if not x:raise ValueError(msg)
def now():return datetime.datetime.now(datetime.UTC).isoformat()
def sha(data):return hashlib.sha256(data).hexdigest()
def pin(s):
    need(type(s)is str and re.fullmatch('[0-9a-f]{64}',s),'lowercase SHA-256 required')
    return s
def encode(o):return (json.dumps(o,sort_keys=True,ensure_ascii=False,indent=2)+'\n').encode('utf-8')
def unique(pairs):
    d=dict(pairs);need(len(d)==len(pairs),'duplicate JSON member')
    return d
def safe(p,kind='file'):
    need(p.is_absolute() and '..'not in p.parts and p.resolve()==p and
         any(p.is_relative_to(r)for r in (ROOT,Q,*WORK.values())) and ','not in str(p) and ':'not in str(p)[2:],'path boundary '+str(p))
    for part in (*reversed(p.parents),p):
        st=part.lstat()
        need(not st.st_file_attributes&stat.FILE_ATTRIBUTE_REPARSE_POINT,'redirected path')
        if part==p and kind=='file':need(stat.S_ISREG(st.st_mode)and st.st_nlink==1,'regular unlinked file')
        else:need(stat.S_ISDIR(st.st_mode),'directory identity')
    return st
def new(p):
    need(p.is_relative_to(EVIDENCE)or any(p.is_relative_to(d)for d in WORK.values()),'private output only')
    safe(p.parent,'dir')
    need(p.resolve()==p and not os.path.lexists(p)and ':'not in p.name and '..'not in p.parts,'fresh path '+str(p))
    return p
def directories(base):
    need(base==EVIDENCE or base in WORK.values(),'allocation root')
    if not base.exists():
        need(base.parent.is_dir()and base.parent.resolve()==base.parent and all(not a.lstat().st_file_attributes&1024 for a in base.parents),'private parent')
        base.mkdir()
    safe(base,'dir')
def signature(p):
    st=safe(p)
    return dict(dev=st.st_dev,ino=st.st_ino,bytes=st.st_size,mtime=st.st_mtime_ns)
def blob(p,limit=8*MIB):
    st=safe(p)
    need(0<st.st_size<=limit,'small file '+p.name)
    with p.open('rb')as f:
        need(os.path.samestat(st,os.fstat(f.fileno())),'opened file changed')
        data=f.read(st.st_size+1)
    need(len(data)==st.st_size,'incomplete file')
    return data
def read(p,h=None):
    b=blob(p)
    need(h is None or sha(b)==pin(h),'receipt changed '+p.name)
    return json.loads(b,object_pairs_hook=unique)
def save(p,obj):
    raw=encode(obj)
    with new(p).open('xb')as f:
        need(f.write(raw)==len(raw),'write')
        f.flush();os.fsync(f.fileno())
    need(blob(p)==raw,'readback')
    return sha(raw)
def digest(p):
    st=safe(p)
    with p.open('rb')as f:
        need(os.path.samestat(st,os.fstat(f.fileno())),'opened file changed')
        h=hashlib.file_digest(f,'sha256').hexdigest()
    after=safe(p)
    need(os.path.samestat(st,after)and st.st_size==after.st_size and st.st_mtime_ns==after.st_mtime_ns,'input drift')
    return h
def lock(stack,p,wanted):
    import win32file as wf,win32con as con
    info=safe(p)
    handle=wf.CreateFile(str(p),con.GENERIC_READ,con.FILE_SHARE_READ,None,con.OPEN_EXISTING,0x00200000|con.FILE_FLAG_SEQUENTIAL_SCAN,None)
    stack.callback(handle.Close)
    a=wf.GetFileInformationByHandle(handle)
    need((a[8]<<32|a[9])==info.st_ino and a[7]==1 and wf.GetFinalPathNameByHandle(handle,0).casefold()==('\\\\?\\'+str(p)).casefold(),'read-only handle')
    need(digest(p)==pin(wanted),'unexpected source '+p.name)
def scripts():
    shared={n:sha(blob(HERE.parent/n))for n in SHARED}
    need(shared==SHARED,'pinned shared monitor and input boundaries')
    return shared|{n:sha(blob(HERE/n))for n in ('retest.py','layout.py')}
def mode(run):
    m=re.fullmatch('(uefi)01',run)
    need(m,'dedicated uefiNN only')
    return m[1]
def final_ev(run):
    mode(run)
    return ROOT/EVIDENCE.relative_to(LIVE)/run
def live_directories():
    directories(LIVE)
    base=LIVE
    for name in EVIDENCE.relative_to(LIVE).parts:
        base=base/name
        if not base.exists():
            new(base).mkdir()
        safe(base,'dir')
def folder(run):
    mode(run);return EVIDENCE/run
def hardware(run,uid,drive):
    which=mode(run)
    need(drive in WORK,'C or D private scratch')
    key=uuid.UUID(uid)
    need(key.version==4 and str(key)==uid and uid not in ('dc158fee-0a66-44a2-8dbb-7a941f8537d5','e602a7b8-0582-4241-a66a-298458ee297e','d1c79472-43bf-4b42-8a82-b8ba6d45b7b4','bb4c100e-c8c2-488a-a654-eaf53030293d'),'distinct fresh UUIDv4 required')
    serial=key.hex.upper()
    need(serial[:20]not in ('E602A7B805824241A66A','DC158FEE0A6644A28DBB')and serial[14:]not in ('41A66A298458EE297E','A28DBB7A941F8537D5'),'new hardware serials only')
    return dict(mode=which,uuid=uid,port=PORTS[which],guest='S2C-N7-RT-'+run+'-'+serial[:12],
                work=str(WORK[drive]/run),system='S2C-'+serial[:20],diskSerial='R4'+serial[14:])
def media(clean='clean01',batch='iso01'):
    need(clean=='clean01'and batch=='iso01','only N7 clean01 iso01')
    return RETEST/'iso01'/DISC
def pair():
    root=REBUILD.parent/'owner/answer6'
    return dict(internal=EMBEDDED,external=NEW,internalBytes=4141,externalBytes=5510,
                internalFile=str(root/'unattend.xml'),externalFile=str(root/'autounattend.xml'),
                manualPE=OLDPE,reference=PREVIOUS,source=PEPIN)
def static_inputs():
    # Small manifests only. Never read an installed guest image or any previous ISO.
    base=REBUILD.parent/'recompose'
    old=read(base/'optical01/evidence.json',STATIC)['scripts']
    for n,h in old.items():
        need(Path(n).name==n and sha(blob(base/n))==h,'prior recipe '+n)
    for n,h in RECIPES.items():
        need(sha(blob(REBUILD/n))==h,'N7 recipe '+n)
    need(sha(blob(REBUILD/'optical7.py'))==BUILDER,'N7 ISO builder')
    desk=read(REBUILD/'identity7.json',DESK)
    need(sha(blob(MS/'check.py'))==SCRIPT and desk['variant']=='N7b'and desk['previous']==PREVEXE and
        desk['exe']==EXE and desk['bytes']==46208512,'fixed native reader and N7b desktop')
    release=read(REBUILD/'release-build.json',desk['receipt'])
    need(release['exe']==EXE and release['source']==desk['tree']and release['rc']==0 and
        release['mode']=='release'and release['environment']['S2C_WINDOWS_BUILD']=='29716'and
        sha(blob(REBUILD/'desktop-inputs.json'))==desk['manifest']and
        sha(blob(REBUILD/'stage7.py'))==desk['stageTool']and
        sha(blob(REBUILD/'desktop-build.py'))==desk['sourceTool'],'N7b program and source build')
    import xml.etree.ElementTree as ET
    source=read(REBUILD.parent/'owner/answer6/source.json',PEPIN)
    def opened(name,pin,n,old_hash):
        path=REBUILD.parent/'owner/answer6'/name
        raw=blob(path)
        need(len(raw)==n and sha(raw)==pin and source[name]['sha256']==pin and
             source[name]['bytes']==n and source[name]['original']==old_hash,'answer '+name)
        return ET.fromstring(raw)
    a=opened('unattend.xml',EMBEDDED,4141,OLDINT)
    b=opened('autounattend.xml',NEW,5510,OLDPE)
    old_pe=blob(REBUILD.parent/'pe5/manual01/autounattend.xml')
    need(sha(old_pe)==OLDPE,'manual PE base')
    def normalized(x):return (x.tag,dict(x.attrib),(x.text or '').strip(),[normalized(n)for n in x])
    need([x.get('pass')for x in a]==['specialize','oobeSystem']and
         [x.get('pass')for x in b]==['windowsPE','specialize','oobeSystem']and
         normalized(b[0])==normalized(ET.fromstring(old_pe)[0])and
         [normalized(x)for x in a]==[normalized(x)for x in b[1:]],'matching answer behavior')
    seed=read(ROOT/'evidence/media/pe29716a/setup.json',SETUP_META)
    files={k.replace('\\','/'):v for k,v in seed['files'].items()}
    need(len(files)==len({k.casefold()for k in files})==979 and files['sources/boot.wim']==seed['boot_sha256']and
        not set(files)&{'sources/install.wim','sources/install.esd','autounattend.xml'},'original setup')
    return files
def check_disc(item):
    need(item['purpose']==PURPOSE and item['tester']==BUILDER and item['image']==str(media())and
        pin(item['cleanReceipt'])not in (PREVIOUS,PIN6) and pin(item['original'])==item['embedded_wim'] and
        item['original']not in (OLDWIM,TRIAL,ORIGINAL,WIM6)and
        item['setup']==NEW and item['embedded']==EMBEDDED and item['peReceipt']==PEPIN and item['setupMetadata']==SETUP_META and
        item['entries']==981 and item['label']=='S2C_29716'and item['format']=='UDF 1.02, BIOS + UEFI' and item['publishable']is False and
        'approved'not in item and item['acceptance']==PENDING and item['bytes']>6*GIB and
        pin(item['sha256'])not in (TRIAL,OLDWIM,OLDISO,ISO6,item['original']) and
        pin(item['provenance']) and pin(item['manifest']),'N7 installation review only')
def clean_inputs(clean_pin):
    wd=RETEST/'wim'
    need(pin(clean_pin)==PIN7,'locked N7 clean01 receipt')
    w=read(wd/'verified.json',pin(clean_pin))
    need(w['bytes']==6999062220 and w['imageSha256']==WIM7,'exact N7 stream')
    need(pin(w['imageSha256'])not in (TRIAL,ORIGINAL,OLDWIM,WIM6)and w['image']==str(wd/'install.wim') and
        w['bytes']>6*GIB and w['mode']=='N7 single clean client rebuild'and w['commands']==430 and w['batch']==BATCH and
        w['source']==ORIGINAL and w['comparison']==PIN6 and w['acceptance']==PENDING and w['publishable']is False and
        w['pair']==pair()and w['scripts']==RECIPES and w['plan']==PLAN and w['desktopPin']==DESK,'N7 clean build provenance')
    report=read(wd/'complete.json',PLAN)
    need(report['desktopPin']==DESK and report['desktop']==read(REBUILD/'identity7.json',DESK) and
         report['pair']==pair()and report['batch']==BATCH and
         report['inputs']['/Windows/explorer.exe']['sha256']==EXE,'N7 desk identity')
    need(sha(blob(wd/'changes.wim.txt'))==BATCH and sha(blob(wd/'unattend.xml'))==EMBEDDED and
         sha(blob(wd/'autounattend.xml'))==NEW and sha(blob(wd/'answer-source.json'))==PEPIN,'N7 answer sources')
    rb=read(wd/'readback.json',w['readback'])
    need(rb['/Windows/Panther/unattend.xml']=={'bytes':4141,'sha256':EMBEDDED} and
         rb['/Windows/explorer.exe']=={'bytes':46208512,'sha256':EXE},'embedded N7 desktop and answer')
    parity=read(wd/'clean01-parity.json',w['clean01Parity'])
    short=lambda x:x.replace('\\','/').lower()
    shell='/windows/explorer.exe'
    need(parity['reference']==PIN6 and parity['samePaths']==parity['sameACL']==128764 and
         parity['sameGroups']==32444 and parity['sameStreams']==128763 and parity['newInventory']==w['inventorySha256']and
         parity['newArke']==EXE and parity['baseArke']==PREVEXE and
         list(map(short,parity['streamChanges']))==[shell] and set(map(short,parity['dateChanges']))<={shell},
         'only N7 desktop differs from N6 data')
    return w
def native_item(d,k,w,item,internal_pin,desk):
    isiso=k=='iso'
    need(d['input']==k and d['mode']==(item['format'] if isiso else w['mode'])and
         d['schema']==3 and d['generation']=='N7'and d['label']=='clean01'and
         d['tool']==SCRIPT and d['cleanWimReceipt']==item['cleanReceipt']and
         d['cleanWimSha256']==w['imageSha256']and d['cleanEsdReceipt']is None and
         d['cleanIsoReceipt']==(internal_pin if isiso else None)and d['plan']==PLAN and
         d['batch']==BATCH and d['n6Reference']==PIN6 and d['desktopPin']==DESK and d['source']==ORIGINAL and
         d['desktop']==dict(source=desk['tree'],sha256=EXE,bytes=desk['bytes'],release=desk['receipt'])and
         d['index']==1 and d['pair']==pair()and d['unchanged']is True and
         all(d[n]is False for n in ('mounted','applied','installed','temporary_files_kept','publishable'))and
         d['acceptance']==PENDING and d['sha256']==(item['sha256'] if isiso else w['imageSha256'])and
         d['image_bytes']==(item if isiso else w)['bytes'],'independent receipt '+k)
def native_receipts(w,item,internal_pin,native_pin,tree):
    desk=read(REBUILD/'identity7.json',DESK)
    iso=read(MS/'clean01/iso/verified.json',pin(native_pin))
    wsha=pin(iso['nativeWimReceipt'])
    need(wsha=='581df954756a5d29abf35a1298fbeb82a951da19478e7a0361b3424b2c1286b0','fixed WIMGAPI receipt')
    prev=read(MS/'clean01/wim/verified.json',wsha)
    for d,k in ((iso,'iso'),(prev,'wim')):native_item(d,k,w,item,internal_pin,desk)
    need(prev['api']==API and prev['properties']==iso['properties']and
        prev['readback']==w['readback']and prev['clean01Parity']==w['clean01Parity']and
        prev['inventorySha256']==w['inventorySha256']and prev['keptFiles']==106334 and
        len(prev['sampled'])==12 and prev['sampled']['/Windows/explorer.exe']['sha256']==EXE and
        prev['sampled']['/Windows/Panther/unattend.xml']['sha256']==EMBEDDED,'Microsoft readback of this WIM')
    disc=iso['disc']
    need(iso['nativeOnIso']is False and iso['extractedWim']is False and
         all(disc[n]==item[n]for n in ('sha256','bytes','entries','directories','provenance','manifest','udf')) and
         disc['embeddedWim']==tree['sources/install.wim']and disc['setup']==tree['autounattend.xml'] and
         disc['bootWim']==tree['sources/boot.wim'],'independent physical ISO readback')
    need(safe(MS/'clean01/iso/verified.json').st_size<=8*MIB and
         prev['feedbackReceipt']==iso['feedbackReceipt']==w['feedbackReceipt'] and
         prev['preservation']==w['proof']and prev['setupXml']==w['setupXml'],'matching N7 metadata')
    return wsha
def provenance(internal_pin,native_pin):
    image=media();out=image.parent
    files=static_inputs()
    item=read(out/'verified.json',pin(internal_pin))
    check_disc(item)
    need(item['manifest']=='7ac00836e803435ac7c4e012e4366007a0a0a9a20cbe32c3bdc5368a6805c497' and
         item['provenance']=='4471bbeecb2315f1602d4a676ebde3bce21b253b4b59b344ac7005665c257823','N7 mastering records')
    w=clean_inputs(item['cleanReceipt'])
    need(w['imageSha256']==item['original']and item['bytes']>w['bytes'],'WIM receipt')
    q=dict(cleanReceipt=item['cleanReceipt'],cleanWim=w['imageSha256'],bytes=w['bytes'],source=w['source'],winre=w['winre'],
           plan=w['plan'],batch=w['batch'],guard=w['guard'],setup=NEW,embedded=EMBEDDED,peReceipt=PEPIN,
           pair=pair(),inventory=w['inventorySha256'],preservation=w['proof'],readback=w['readback'],
           setupXml=w['setupXml'],clean01Parity=w['clean01Parity'],metadata=SETUP_META,purpose=PURPOSE,publishable=False)
    need(read(out/'provenance.json',item['provenance'])==q,'N7 physical provenance')
    files.update({'sources/install.wim':w['imageSha256'],'autounattend.xml':NEW})
    need(read(out/'manifest.json',item['manifest'])==files,'setup manifest')
    tree=read(out/'udf.json',item['udf'])
    need({k:v['sha256']for k,v in tree.items()}==files and tree['sources/install.wim']['bytes']==w['bytes'] and
        tree['autounattend.xml']['bytes']==5510 and tree['sources/boot.wim']['bytes']==741284549,'all 981 UDF hashes')
    need(all(item['boot']['images'][n]['sha256']==files[n]for n in ('boot/etfsboot.com','efi/microsoft/boot/efisys.bin')),'both firmware boot files')
    old=read(REBUILD.parent/'recompose/optical01/evidence.json',STATIC)['scripts']
    need(item['directories']==91 and item['scripts']==old|RECIPES,'fixed authoring version')
    command=read(out/'master.command.json',item['master'])
    listing=read(out/'list.command.json',item['listingCommand'])
    argv=command['command']
    need(command['exit']==listing['exit']==0 and Path(argv[0]).name.lower()=='oscdimg.exe'and argv[-1]==str(image)and
         {'-u2','-udfver102','-lS2C_29716'}<=set(argv)and any(k.startswith('-bootdata:2#p0,e,b')and '#pEF,e,b'in k for k in argv)and
         sha(blob(out/'list.log'))==item['listing'] and sha(blob(out/'master.log'))==item['masterLog']and
         listing['command'][1:]==['l','-slt',str(image)],'actual dual-boot authoring command')
    need(safe(image).st_size==item['bytes'],'ISO size')
    nativeWim=native_receipts(w,item,internal_pin,native_pin,tree)
    return dict(mode='N7',desktopPin=DESK,desktop=EXE,msIso=native_pin,msWim=nativeWim,nativeReader=SCRIPT,publishable=False,clean='clean01',batch='iso01',isoPath=str(image),isoSize=item['bytes'],
        iso=item['sha256'],cleanReceipt=item['cleanReceipt'],wim=w['imageSha256'],setup=NEW,embedded=EMBEDDED,internalReceipt=internal_pin,tester=BUILDER)
def argv(run,h,iso):
    which=mode(run);folder=Path(h['work'])
    need(h==hardware(run,h['uuid'],folder.drive[0])and iso==media(),'fixed VM paths')
    args=[str(EMU),'-name',h['guest'],'-no-user-config','-S','-machine','q35','-uuid',h['uuid'],
          '-smbios','type=1,serial='+h['system'],'-accel','whpx','-no-reboot','-no-shutdown','-cpu',CPU,'-smp','4','-m','6144',
          '-vga','std','-display','none','-qmp',f'tcp:127.0.0.1:{h["port"]},server=on,wait=off',
          '-monitor','none','-serial','file:'+str(folder/'serial.log'),'-parallel','none',
          '-audiodev','none,id=snd0','-device','ich9-intel-hda','-device','hda-duplex,audiodev=snd0',
          '-device','qemu-xhci,id=xhci','-device','usb-kbd,bus=xhci.0','-device','usb-tablet,bus=xhci.0']
    need(which=='uefi','UEFI only')
    args+=['-drive',f'if=pflash,format=raw,readonly=on,file={CODE}',
           '-drive','if=pflash,format=raw,file='+str(folder/'vars.fd')]
    # No boot key is sent on resets. The 64-GiB disk is first and initially unbootable.
    return args+['-drive','if=none,id=hd0,format=qcow2,cache=writeback,file='+str(folder/'blank.qcow2'),
        '-device','ide-hd,drive=hd0,bus=ide.0,bootindex=1,serial='+h['diskSerial'],
        '-drive','if=none,id=nncd,media=cdrom,format=raw,readonly=on,file='+str(iso),
        '-device','ide-cd,drive=nncd,bus=ide.1,id=optical,bootindex=2',
        '-boot','strict=on','-nic','none','-rtc','base=localtime,clock=host']
def select_drive(cfree,dfree):
    # 16 GiB expected peak, 2 GiB headroom, 10 GiB reserve.
    if cfree>=28*GIB:return 'C'
    need(dfree>=28*GIB,'no dedicated scratch volume with adequate space')
    return 'D'
def storage(run,drive='auto'):
    mode(run)
    need(drive in ('auto','C','D'),'locked scratch location')
    cfree=shutil.disk_usage('C:/').free
    dfree=shutil.disk_usage('D:/').free
    d=select_drive(cfree,dfree)if drive=='auto'else drive
    need((cfree if d=='C'else dfree)>=28*GIB,'chosen disk fell below 28 GiB, prepare a fresh run')
    free=shutil.disk_usage('E:/').free
    need(free>2*GIB,'evidence drive space')
    return dict(drive=d,availableC=cfree,availableD=dfree,evidenceFree=free,reserve=10*GIB,pauseAt=12*GIB)
def available(work):
    need(work.parent in WORK.values(),'this guest scratch only')
    return shutil.disk_usage(work.anchor).free
def ram():
    state=ctypes.create_string_buffer(64);struct.pack_into('<I',state,0,64)
    need(ctypes.windll.kernel32.GlobalMemoryStatusEx(state),'RAM probe')
    avail=struct.unpack_from('<Q',state,16)[0]
    need(avail>=8*GIB,'6 GiB guest and 2 GiB host reserve')
    return avail
def header(data):
    need(len(data)==104 and data[:4]==b'QFI\xfb'and struct.unpack_from('>I',data,4)[0]==3 and
         not any(data[8:20])and struct.unpack_from('>Q',data,24)[0]==64*GIB and
         not any(data[32:36])and not any(data[60:72])and not any(data[72:80]),'standalone new v3 disk')
def qcow_info(p,info,parts):
    fields=info['format-specific']['data']
    need(info['format']=='qcow2'and info['virtual-size']==64*GIB and Path(info['filename'])==p and
        not any(info.get(k)for k in ('backing-filename','backing-image','data-file','encrypted','dirty-flag','snapshots'))and
        not any(fields.get(k)for k in ('data-file','corrupt','encrypt')),'ordinary empty disk')
    pos=0
    for segment in parts:
        need(segment['start']==pos and segment['length']>0 and segment['depth']==0 and
             segment['zero']is True and not segment['data'] and not segment.get('present'),'unallocated region')
        pos+=segment['length']
    need(pos==64*GIB,'complete empty disk map')
def disk_check(p):
    need(safe(p).st_size<2*MIB,'new disk size')
    with p.open('rb')as f:header(f.read(104))
    def inspect(cmd):
        raw=subprocess.check_output([str(IMG),cmd,'--output=json','-f','qcow2',str(p)],cwd=p.parent,
            stdin=subprocess.DEVNULL,creationflags=subprocess.CREATE_NO_WINDOW,timeout=60)
        return json.loads(raw,object_pairs_hook=unique)
    info=inspect('info');parts=inspect('map')
    qcow_info(p,info,parts)
    return {'file':signature(p),'sha256':digest(p),'info':info,'map':parts}
def prepare(run,internal_pin,native_pin):
    ev=folder(run);capacity=storage(run,'D');drive=capacity['drive']
    need(capacity['availableC']>=10*GIB and capacity['availableD']>=30*GIB,'reserve for D evidence and C system')
    hw=hardware(run,str(uuid.uuid4()),drive)
    path=Path(hw['work']);source=provenance(internal_pin,native_pin)
    need(not os.path.lexists(final_ev(run)),'no overlapping final evidence')
    live_directories()
    need(not os.path.lexists(ev)and not os.path.lexists(path),'run id already used')
    with ExitStack()as handles:
        lock(handles,IMG,PINS[IMG])
        new(ev).mkdir();new(path).mkdir()
        for n in ('frames','requests','answers'):new(ev/n).mkdir()
        if mode(run)=='uefi':
            lock(handles,VARS,PINS[VARS])
            raw=blob(VARS)
            target=new(path/'vars.fd')
            with target.open('xb')as dest:need(dest.write(raw)==len(raw),'firmware variable copy')
            need(digest(target)==PINS[VARS],'independent VARS')
        disk=new(path/'blank.qcow2')
        subprocess.run([str(IMG),'create','-q','-f','qcow2',str(disk),'64G'],check=True,cwd=path,stdin=subprocess.DEVNULL,
                       creationflags=subprocess.CREATE_NO_WINDOW,timeout=60)
        empty=disk_check(disk)
    record=dict(utc=now(),run=run,scripts=scripts(),hardware=hw,drive=drive,capacity=capacity,disk=empty,source=source,
          qemu={str(k):v for k,v in PINS.items()},args=argv(run,hw,Path(source['isoPath'])))
    h=save(ev/'blank.json',record)
    return dict(run=run,uuid=hw['uuid'],blank=h,storage=capacity,virtualBytes=64*GIB,evidence=str(ev),requiresLaunch=True)
def read_plan(run,verify=False):
    ev=folder(run);plan=read(ev/'blank.json');hw=plan['hardware'];s=plan['source']
    need(plan['run']==run and hw==hardware(run,hw['uuid'],plan['drive'])and
         plan['qemu']=={str(k):v for k,v in PINS.items()} and plan['scripts']==scripts()and
         plan['args']==argv(run,hw,media(s['clean'],s['batch'])) and s['isoPath']==str(media(s['clean'],s['batch'])),'same run identity')
    if verify:
        need(s==provenance(s['internalReceipt'],s['msIso']),'unchanged retest ISO')
    return plan

