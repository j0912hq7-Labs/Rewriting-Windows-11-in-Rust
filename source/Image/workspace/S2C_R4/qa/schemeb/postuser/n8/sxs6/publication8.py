"""Publish the sealed ESD-only disc on the healthy NTFS volume and independently verify its UDF and boot records."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from solid8 import *
CHECKED='ac1cdec094d2bcfa7157784d71df484877b17ea6fb0805423a389a0c535fd1f4'
SOLID='45aed3ca7b341f41b99aa3d4dd8e96a19f9f1926200f24a9e434602bedfbbe07'
DESTROOT=Path('F:/S2C_R4_Verified')
REL=DESTROOT/'S2C_29716.1001_x64_zh-CN_Server_N8_SV08'
NAME='S2C_29716.1001_x64_zh-CN.iso'
ZIPNAME='S2C_29716.1001_SV08_Sources.zip'
FINAL=REL/NAME
ARCHIVE=REL/ZIPNAME
PROOFDIR=HOME/'sv08'
OUT=PROOFDIR/'published.json'
DISC=KIT8/'sv08/iso-esd'
SAMPLE=KIT8/'sv08q/iso01'
SHOTS=P/'search8/hv8-ui/evidence/uefi01/frames'
IMGS={
'000545-start-button':'d8097a06c39bbbba87e53d51a1542489e7e51ad5ebf7ca4fdc0eb8688dfa88b7',
'000548-start-native':'cb41690cc3af432cd99eb4df5083957953beadd274bc46366b457058cb6c6f10',
'000553-tooltip-compact':'c8dd5fe27912baebc4d7a37f80eaba620f882f3ca4df87c5c2f8f2e72d1fd1ba',
'000570-pc-properties':'93aefb6a795108a254117adc464fe4a136d90d93e906481eabd09065c0005c89',
'000612-after-typing':'85d54874e82fb6686396fe4a6202f27981f9ca349bad33ebd316d50663f43bc2',
'000614-about-result':'b897f7199f7802cb5caf067515153297b20bcf6ce800edb19396c8778e2959d3',
'000625-system-end':'e92adce4c2db2c8bbfcabe715ac1d66231e982449176a307f021a493159b84fd'}
def preflight():
    ok(str(R)==r'E:\s2c\S2C_R4' and FINAL.parent==REL and REL.parent==DESTROOT and NAME==opt.NAME,'publication path')
    ok(h(HOME/'solid8.py')==SOLID,'compressor')
    real(DESTROOT,True)
    doc,w=reviewed(CHECKED)
    for k,v in IMGS.items():ok(h(SHOTS/(k+'.png'))==v,'independent UI proof '+k)
    ref=j(SAMPLE/'verified.json',QAISO)
    ok(ref['testOnly'] and ref['verifiedSource']==doc['qa'] and ref['sourceWim']==doc['qaSha256'] and ref['mastering']==MASTER and ref['entries']==981,'QA media')
    ok(ref['setup']==a.N6_OUT==w['pair']['external'] and ref['internal']==a.N6_IN==w['pair']['internal'],'answer pair')
    return doc,w,ref
def load_media(pin):
    doc,w,ref=preflight()
    m=j(DISC/'verified.json',pin)
    ok(not m['testOnly']and m['kind']=='esd' and m['label']=='sv08'and m['image']==str(DISC/NAME)and m['format']==ref['format']=='UDF 1.02 BIOS+UEFI' and m['entries']==981,'production disc')
    ok(m['sourceWim']==w['imageSha256'] and m['mastering']==MASTER and m['volume']==ref['volume']and m['setup']==ref['setup']and m['internal']==ref['internal'],'master and image')
    de=PROOFDIR/'esd';es=j(de/'verified.json',m['verifiedSource'])
    prov=j(de/'assembled.json',es['assembled']);proof=j(de/'preservation.json',es['proof'])
    ok(es['format']=='esd'and es['verifier']==CHECK and es['imageSha256']==m['embeddedSHA256']==prov['sha256'] and es['readback']==w['readback'] and es['pre']==w['pre'],'ESD')
    ok(prov['script']==SOLID and prov['source']==w['imageSha256'] and prov['sourceWim']==doc['release']and prov['comparison']==CHECKED and prov['bytes']==es['bytes'],'clean parent')
    ok(proof['solidMatchesWim']and proof['matched']==doc['paths']==125854 and proof['linksAfter']==30205 and proof['rolePackages']==144,'file and link equivalence')
    cmd=j(de/'compression.json',prov['command'])
    ok(cmd['rc']==0 and cmd['log']==h(de/'compression.log') and cmd['args'][5:]==['--solid','--solid-compress=LZMS:100','--solid-chunk-size=64M','--recompress','--check','--threads=8'],'full recompression')
    files=j(DISC/'manifest.json',m['manifest']);rows=j(DISC/'udf.json',m['udf'])
    ok(len(rows)==len(files)==981 and files=={k:v['sha256']for k,v in rows.items()},'physical membership')
    ok([k for k in files if k.lower().startswith('sources/install.')]==['sources/install.esd'] and m['embedded']=='sources/install.esd'and files[m['embedded']]==es['imageSha256']and rows[m['embedded']]['bytes']==es['bytes'],'one ESD')
    baseline=j(SAMPLE/'manifest.json',ref['manifest'])
    ok(baseline.pop('sources/install.wim')==doc['qaSha256']and baseline=={k:v for k,v in files.items()if k!=m['embedded']},'all 980 non-image files')
    return m,files,rows,doc,w
def publish(mode,pin=''):
    ok(mode in ('pre','copy','seal','verify'),'action')
    if mode=='pre':
        preflight()
        ok(not os.path.lexists(REL)and not os.path.lexists(OUT),'unused target')
        print('ready',str(FINAL),h(Path(__file__)));return
    prior=j(OUT,pin)if mode=='verify'else None
    ref=prior['isoProof']if prior else pin
    m,files,rows,doc,w=load_media(ref)
    if prior is None:ok(not os.path.lexists(OUT),'no earlier publication')
    if mode=='copy':
        ok(not os.path.lexists(REL)and REL.resolve()==REL and shutil.disk_usage(DESTROOT).free>m['bytes']+5*1024**3,'new directory')
        with ExitStack()as stack:
            source=real(DISC/NAME);guard.handle(stack,source,False)
            ok(source.stat().st_size==m['bytes'],'source length')
            REL.mkdir();real(REL,True)
            ok(not any(REL.iterdir())and FINAL.resolve()==FINAL and FINAL.parent==REL,'fresh destination')
            print(utc(),'copy',flush=True)
            hh=hashlib.sha256()
            with source.open('rb')as inp,FINAL.open('xb')as dest:
                while block:=inp.read(8<<20):
                    hh.update(block);ok(dest.write(block)==len(block),'short write')
                dest.flush();os.fsync(dest.fileno())
            ok(hh.hexdigest()==m['sha256']and real(FINAL).stat().st_size==m['bytes'],'transfer identity')
    with ExitStack()as stack:
        guard.handle(stack,real(FINAL),False)
        ok(set(real(REL,True).iterdir()) in ({FINAL},{FINAL,ARCHIVE}) and FINAL.stat().st_size==m['bytes'],'release contents')
        a.DEST=FINAL;opt.INSTALL=m['embedded']
        print(utc(),'complete physical readback',flush=True)
        boot,seen,whole,dirs=a.stream_verify(files,{k:v['bytes']for k,v in rows.items()})
        ok(boot==m['boot']and seen==rows and whole==m['sha256']and dirs==m['directories'],'destination bytes, UDF and boot prove equality')
        record=dict(utc=prior['utc']if prior else utc(),name=NAME,delivered=str(FINAL),sha256=whole,bytes=m['bytes'],isoProof=ref,esd=m['embeddedSHA256'],esdProof=m['verifiedSource'],wim=w['imageSha256'],wimProof=doc['release'],comparison=CHECKED,program=h(Path(__file__)),entries=len(seen),boot=boot,setup=m['setup'],internal=m['internal'],qa=QAISO,qaVersion='SV08q',isoVersion='SV08',images=IMGS,previewExpirationUnchanged=True)
        print(utc(),str(FINAL),m['bytes'],whole,'published',persistence(PROOFDIR,OUT.name,record),flush=True)
if __name__=='__main__':publish(*sys.argv[1:])
