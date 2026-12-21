"""Rebuild a private copy of the pre-integrated Server conversion once. No installed or test images."""
from pathlib import Path
import sys,shutil
sys.path.insert(0,str(Path(__file__).resolve().parent))
from svplain5 import *
prior=audit.prior
RECOVERY=j(SV/'basis/recovery.json','d60346dcebb81166a9718698bc840ac9f7aca89c340c258823b42af726c88592')
ok(RECOVERY['origin']==ln.ORIG3,'original recovery')
def cmd(folder,label,argv,stdin=None,capture=False):
    real(folder,True)
    ok(folder.is_relative_to(V)and folder.name in ('wim','esd')and re.fullmatch('[a-z_0-9]+',label),'output scope')
    ok(argv[0]in ('info','verify','update','export'),'command scope')
    if argv[0]=='update':
        ok(argv[1]==folder/'install.wim' and len(stdin.splitlines())==17 and stdin.splitlines()[-1]==b'delete --recursive "/Program Files (x86)/Microsoft/EdgeUpdate"' and '--rebuild'in argv and '--check'in argv,'fresh batch')
    if argv[0]=='export':
        ok(argv[1]==folder.parent/'wim/install.wim'and argv[3]==folder/'install.esd'and not argv[3].exists()and '--recompress'in argv and '--solid'in argv,'new solid image')
    if argv[0]=='info' and not capture:ok(argv[1]==folder/'install.wim','private header only')
    ok(argv[1]in (folder/'install.wim',folder/'install.esd',folder.parent/'wim/install.wim'),'file scope')
    args=list(map(str,[tool(),*argv]))
    log=folder/(label+'.log');outcheck(log)
    print(utc(),label,flush=True)
    with log.open('xb')as f:
        proc=sp.run(args,input=stdin,stdout=sp.PIPE if capture else f,stderr=f,cwd=folder,env=prior.environment(folder),creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS|sp.CREATE_NO_WINDOW)
    write(folder/(label+'.command.json'),dict(command=args,exit=proc.returncode,batch=digest(stdin)if stdin else None,utc=utc(),log=h(log)))
    ok(proc.returncode==0,'nonzero '+label+' see '+str(log))
    return proc.stdout
def wim(label,pin):
    d=folder(label);stage=j(d/'stage.json',pin)
    ok(stage['script']==h(SV/'prepareplain5.py')and stage['label']==label and stage['converted']==ln.ORIG3 and stage['source']==ln.ORIG and stage['directInput']==SOURCE2 and stage['servicing']==SERV,'stage proof')
    ok(stage['binding']==BIND==h(APP/'binding.json')and h(d/'profile/verified.json')==stage['profile'],'local receipts')
    batch=read(d/'changes.wim.txt',stage['batch']);ins=stage['rows']
    ok(len(ins)==16 and stage['commands']==len(batch.splitlines())==17,'batch')
    ok(shutil.disk_usage(d).free>30*1024**3,'free space')
    guard=prior.module(prior.GUARD);pair=base()['pair'];ok(stage['pair']==pair,'answer')
    with ExitStack()as stack:
        keep=[SRC,tool(),DLL,Path(pair['internalFile']),Path(pair['externalFile'])]
        for p in keep:guard.handle(stack,real(p),False)
        ok(set((F/'n8'/label/'S2C').rglob('*'))=={Path(v['path'])for k,v in ins.items() if k in (programs.TASK,programs.REGULAR)},'S2C tree')
        for key,i in ins.items():
            p=Path(i['path'])
            ok(p.parent!=prior.CAB and 'fod29716'not in key.lower()and p.suffix.lower()!='.cab','no package source')
            isdir=i['kind']=='directory'
            guard.handle(stack,real(p,isdir),isdir)
            ok(p.is_relative_to(F/'n8'/label) and p.stat().st_file_attributes==i['attributes'] and (isdir or h(p)==i['sha256']and p.stat().st_size==i['bytes']),'staged '+key)
        out=mkdir(d/'wim')
        write(out/'autounattend.xml',read(Path(pair['externalFile']),pair['external']))
        write(out/'unattend.xml',read(Path(pair['internalFile']),pair['internal']))
        write(out/'changes.wim.txt',batch)
        image=out/'install.wim'
        report=dict(stage=pin,label=label,server=ln.ORIG,conversion=ln.ORIG3,original={'path':str(SRC),'sha256':SOURCE2},servicing=SERV,directInput=SOURCE2,pair=pair,batch=stage['batch'],commands=stage['commands'],inputs=ins,build=stage['build'],tool=h(TOOL),generator=h(Path(__file__)),recovery=RECOVERY)
        write(out/'complete.json',report)
        print(utc(),'copying clean Server conversion after offline provisioning',flush=True)
        acc=hashlib.sha256()
        with SRC.open('rb')as src,image.open('xb')as sink:
            while block:=src.read(8<<20):
                acc.update(block);ok(sink.write(block)==len(block),'short copy')
            sink.flush();os.fsync(sink.fileno())
        ok(acc.hexdigest()==SOURCE2==h(image)and image.stat().st_size==RESTORED['bytes'] and not image.samefile(SRC),'v3 plus verified stock provision')
        desc='S2C 29716.1001 Server conversion - zh-CN'
        cmd(out,'identity',['info',image,1,'--image-property=NAME=Windows 11 IoT Enterprise','--image-property=DISPLAYNAME=Windows 11 IoT Enterprise','--image-property=DISPLAYDESCRIPTION='+desc,'--image-property=DESCRIPTION='+desc])
        check=j(d/'repository.json',stage['guard'])
        ok(check['files']==check['bytes']==stage['packagesSupplied']==0 and check['source']==SOURCE2 and check['paths']==sorted(ins)and stage['pack']is None and check['policyValue']is None,'no local package directory')
        ok(b'.cab'not in batch.lower()and b'fod29716'not in batch.lower(),'package-free operations')
        cmd(out,'single_batch',['update',image,1,'--rebuild','--check','--threads=5'],batch)
        ok(h(d/'stage.json')==pin and h(SRC)==SOURCE2,'base unchanged')
        stamp=write(out/'assembled.json',dict(utc=utc(),stage=pin,plan=h(out/'complete.json'),batch=digest(batch),commands=17,cabReceipt=stage['guard'],packagesSupplied=0,sha256=h(image),bytes=image.stat().st_size))
        print(utc(),'assembled',stamp,flush=True)
def esd(label,receipt):
    folder=globals()['folder'](label);ok(label in ('sv05',),'final WIM only')
    w=folder/'wim';meta=j(w/'verified.json',receipt)
    ok(meta['label']==label and meta['image']==str(w/'install.wim')and meta['imageSha256']==h(w/'install.wim')and meta['source']==ln.ORIG and meta['directInput']==SOURCE2 and meta['servicing']==SERV,'bound to new WIM')
    guard=prior.module(prior.GUARD)
    with ExitStack()as stack:
        guard.handle(stack,w/'install.wim',False)
        ok(h(w/'install.wim')==meta['imageSha256'],'locked WIM')
        out=mkdir(folder/'esd')
        cmd(out,'solid',prior.export_command(out,8))
        p=out/'install.esd'
        ok(p.stat().st_size<meta['bytes']and h(w/'install.wim')==meta['imageSha256'],'compressed')
        write(out/'assembled.json',dict(utc=utc(),sourceWim=receipt,source=meta['imageSha256'],sha256=h(p),bytes=p.stat().st_size))
        print(utc(),'compressed',h(out/'assembled.json'),flush=True)
if __name__=='__main__':
    name,lab,pin=sys.argv[1:]
    ok(re.fullmatch('[0-9a-f]{64}',pin),'input checksum')
    {'wim':wim,'esd':esd}[name](lab,pin)
