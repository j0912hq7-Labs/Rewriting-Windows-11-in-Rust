"""One installation image per disc. Preserve the original dual boot catalogs, manual disk selection and original two owner answers."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from check8 import *
legacy=P/'recompose7/optical7.py'
read(legacy,'27c4e37da871e82dbd73d863bf914d0a6023656a04626d85bdd767444b55a2b3')
sys.path.insert(0,str(legacy.parent))
import optical7 as a
opt=a.opt
CHECK='8007a4ced357b4bf960e367ffb6f6685b4cf8435b3acaa91e2c139c783ca72d2'
WQ='be6c1768984bcf7729c5de2f3db0e5df56d152cbc1b4693ffdc773427eb6a236'
ok(h(HOME/'check8.py')==CHECK,'physical verifier')
def native8(label,kind,proof):
    q,root,top=config8(label);d=root/kind
    ok(h(P/'osai8/sv_meta.py')=='edef81be212aae1b02c4d3c73b9015d711243de5d6388b57eabc2c7fe6a25f74','WIMGAPI')
    sys.path.insert(0,str(P/'osai8'))
    import sv_meta as api
    p=top/kind/('install.'+kind)
    meta=j(d/'verified.json',proof)
    ok(meta['image']==str(p)and meta['verifier']==CHECK and meta['label']==label and meta['pair']==REF5['pair'],'native source')
    with ExitStack()as stack:
        guard.handle(stack,real(p),False)
        ok(p.stat().st_size==meta['bytes'],'length')
        win=api.native(p)
        info=api.parse(win)
        ok(info==api.parse(read(d/'setup.xml',meta['setupXml'])),'Windows reader and wimlib')
        if kind=='esd':ok(info==j(root/'wim/native.json')['metadata'],'native parity')
        entry=dict(source=proof,image=meta['imageSha256'],script=h(Path(__file__)),native=digest(win),verifier=h(P/'osai8/sv_meta.py'),api=api.API,metadata=info)
        print('native',kind,persistence(d,'native.json',entry),info['statistics'],flush=True)
def master8(label,kind,pin,mode):
    ok((label,kind)in[('sv08q','wim'),('sv08','esd')]and mode in ('iso','verify','pre'),'two permitted products')
    q,root,top=config8(label);folder='iso01'if kind=='wim'else 'iso-esd'
    w=root/kind;iso=top/folder
    a.W=w;a.OUT=iso;a.DEST=iso/opt.NAME;a.STAGE=iso/'disc'
    tools=a.deps();original=opt.original()
    ok(len(original)==979 and opt.original_sizes(original)[opt.PE]>500*2**20,'original setup')
    if mode=='pre':print('setup',len(original),original[opt.PE]);return
    item=j(w/'verified.json',pin)
    source=top/kind/('install.'+kind)
    ass=j(w/'assembled.json',item['assembled'])
    labelOK=(label=='sv08q'and pin==WQ)or (kind=='esd'and label=='sv08')
    ok(labelOK and item['label']==label and item['image']==str(source)and item['verifier']==CHECK and item['source']==ln.ORIG and item['pair']==base()['pair']==REF5['pair']and item['roleFiles']==1078,'product')
    ok(h(w/'wim-inventory.jsonl.gz')==item['inventorySha256']and h(w/'setup.xml')==item['setupXml']and item['imageSha256']==ass['sha256'],'proofs')
    pr=j(w/'preservation.json',item['proof']);back=j(w/'readback.json',item['readback'])
    ok(pr['retainedAliases']==144 and pr['splitAliases']==18 and pr['rolePackages']==144 and pr['roleFiles']==1078 and pr['additionalPackages']==2 and pr['roleManifestCount']==445 and back[SHELL]['sha256']==ARKE8,'components')
    ok(back[ANSWER]['sha256']==a.N6_IN and h(a.N6INT)==a.N6_IN and h(a.N6EXT)==a.N6_OUT and len(back)==18,'owner answers')
    native8(label,kind,pin)
    if kind=='esd':
        wm=j(root/'wim/verified.json',ass['sourceWim'])
        ok(pr['solidMatchesWim']and pr['matched']==pr['filesAfter']and ass['source']==wm['imageSha256']and item['bytes']<wm['bytes'],'full ESD')
        ok(all(item[k]==wm[k]for k in ['pair','profile','stage','readback','winre','pre','plan','directInput','source','converted']),'same input')
        ok(j(w/'compression.json')['args'][5:]==['--solid','--solid-compress=LZMS:100','--solid-chunk-size=64M','--recompress','--check','--threads=8'],'compression')
    else:wm=item
    if mode=='iso':
        if not iso.exists():mkdir(iso)
        ok(not(iso/'verified.json').exists() and shutil.disk_usage(iso).free>item['bytes']*2+5*2**30,'blank staging and space')
    real(iso,True)
    payload='sources/'+source.name;opt.INSTALL=payload
    origin=dict(sourceReceipt=pin,cleanWim=item['imageSha256'],bytes=item['bytes'],source=ln.ORIG,converted=ln.ORIG3,directInput=item['directInput'],servicing=SERV,winre=item['winre'],plan=item['plan'],batch=item['batch'],setup=a.N6_OUT,embedded=a.N6_IN,peReceipt=a.N6_SOURCE,pair=item['pair'],inventory=item['inventorySha256'],preservation=item['proof'],readback=item['readback'],setupXml=item['setupXml'],metadata=a.SEED_META,purpose='Server conversion SV08 native features',rolePackages=144)
    files,sizes=a.sources(origin)
    ok(set(files)==set(original)|{payload,opt.ANSWER} and len(files)==981 and all(files[k]==v for k,v in original.items()),'979 original files and two controlled additions')
    if kind=='esd':
        pilot=KIT8/'sv08q/iso01';ref=j(pilot/'verified.json')
        ok(ref['verifiedSource']==WQ and ref['testOnly']and ref['manifest']==h(pilot/'manifest.json'),'test disc')
        test=j(pilot/'manifest.json')
        ok(test.pop('sources/install.wim')==j(HOME/'sv08q/wim/verified.json',WQ)['imageSha256']and test=={k:v for k,v in files.items()if k!=payload},'same 980 Setup files as QA')
    def src(name):
        if name==payload:return source
        if name==opt.ANSWER:return a.N6EXT
        opt.installer_name(name)
        return opt.SEED/name
    a.source=src
    with ExitStack()as stack:
        for path,sz in [(source,item['bytes']),(a.N6INT,item['pair']['internalBytes']),(a.N6EXT,item['pair']['externalBytes']),(opt.SEED/opt.PE,sizes[opt.PE])]:a.lock(stack,guard,path,sz)
        ok(h(source)==item['imageSha256'],'image digest')
        if mode=='iso':
            a.save(iso/'provenance.json',origin);a.save(iso/'manifest.json',files)
            print(utc(),'staging',len(files),'files',flush=True)
            a.stage(files,sizes)
            print(utc(),'mastering isolated setup',a.DEST,flush=True)
            a.invoke('master',opt.args_for(iso))
        else:ok(j(iso/'manifest.json')==files and j(iso/'provenance.json')==origin,'manifest')
        size=real(a.DEST).stat().st_size
        a.lock(stack,guard,a.DEST,size)
        print(utc(),'physical UDF and boot readback',flush=True)
        boot,rows,sha,dirs=a.stream_verify(files,sizes)
        if mode=='iso':
            a.save(iso/'udf.json',rows)
            a.invoke('list',[str(opt.SEVEN),'l','-slt',str(a.DEST)])
        a.compare_listing(sizes)
        ok(j(iso/'udf.json')==rows and len(rows)==981 and tools==a.deps() and rows[payload]['sha256']==item['imageSha256']and rows[opt.ANSWER]['sha256']==a.N6_OUT,'all physical members')
        for name,argv in [('master',opt.args_for(iso)),('list',[str(opt.SEVEN),'l','-slt',str(a.DEST)])]:
            result=j(iso/(name+'.command.json'))
            ok(result['command']==argv and result['exit']==0 and real(iso/(name+'.log')).stat().st_size>0,'operation '+name)
    doc=dict(utc=utc()if mode=='iso'else j(iso/'verified.json')['utc'],label=label,volume=opt.LABEL,format='UDF 1.02 BIOS+UEFI',kind=kind,image=str(a.DEST),sha256=sha,bytes=size,sourceWim=wm['imageSha256'],embedded=payload,embeddedSHA256=item['imageSha256'],setup=a.N6_OUT,internal=a.N6_IN,entries=len(rows),directories=dirs,boot=boot,manifest=h(iso/'manifest.json'),udf=h(iso/'udf.json'),tools=tools,verifiedSource=pin,mastering=h(Path(__file__)),sourceHelper=h(legacy),testOnly=label=='sv08q')
    print('ISO',sha,size,'receipt',persistence(iso,'verified.json',doc),flush=True)
if __name__=='__main__':master8(*sys.argv[1:])
