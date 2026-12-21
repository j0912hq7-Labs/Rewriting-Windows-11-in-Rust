"""One fresh local client import plus one verified recipe. Never edit a candidate or deployed disk."""
from pathlib import Path
import sys,shutil,importlib.util
sys.path.insert(0,str(Path(__file__).resolve().parent))
from base8 import *
import catalog
R7=P/'recompose7'
REC=j(BASE/'verified.json',VERIFY)
for k,pin in REC['scripts'].items():read(R7/k,pin)
sys.path.insert(0,str(R7))
import recompose7 as prior
import win32file as wf
ok(prior.TOOL==tool()and prior.DLL==DLL and prior.SOURCE==CLIENT and prior.F==F and prior.scripts()==REC['scripts'],'pinned R7 helpers')
def sources(label,stage):
    record=base()
    rows=j(variant(label)/'stage.json',stage)
    ok(rows['label']==label and rows['script']==h(B/'stage.py'),'stage identity')
    new=rows['rows'];wanted=set(catalog.NAMES)|{M,U}
    if label.startswith('clean'):
        wanted|={SHELL,ARGUS};ok(rows['binding']==h(V/'desktop'/rows['build']/'binding.json'),'desktop proof')
    ok(wanted==new.keys(),'stage stream list')
    old=read(BASE/'changes.wim.txt',BATCH).decode('mbcs').splitlines()
    ok(len(old)==430 and all(k.startswith('add --strict-acls ')for k in old[:427]) and len(set(old))==430,'recipe format')
    pairs={};src=record['inputs'].copy()
    for i,k in enumerate(old[:427]):
        m=re.fullmatch(r'add --strict-acls "([^"\n]+)" "([^"\n]+)"',k)
        f,logical=m.groups()
        ok(src[logical]['path']==f and logical not in pairs,'path '+logical);pairs[logical]=i
    lines=old.copy()
    for k,meta in sorted(new.items()):
        path=real(Path(meta['path']))
        ok(path.parent==F/'n8'/label and h(path)==meta['sha256'] and path.stat().st_size==meta['bytes'],'NTFS input '+k)
        cmd='add --strict-acls "'+str(path)+'" "'+k+'"'
        if k in pairs:lines[pairs[k]]=cmd
        else:
            ok(k in catalog.NAMES,'unapproved path');lines.append(cmd)
        src[k]=dict(meta,kind='file',attributes=32)
    raw=('\r\n'.join(lines)+'\r\n').encode('mbcs','strict')
    ok(len(lines)==433==len(set(lines))and lines[427:430]==old[427:430]and {k for k,i in pairs.items()if lines[i]!=old[i]}==new.keys()&pairs.keys(),'exact differences')
    ok(set(src)==set(record['inputs']) | set(catalog.NAMES) and len(src)==461,'full plan')
    return record,src,raw,rows
@contextmanager
def pinned(inputs,guard):
    with ExitStack()as stack:
        held={}
        for k,v in inputs.items():
            p=Path(v['path'])
            if p.parent==prior.CAB:continue
            isdir=v['kind']=='directory'
            real(p,isdir)
            f=guard.handle(stack,p,isdir);s=p.stat();info=wf.GetFileInformationByHandle(f)
            ok((info[8]<<32|info[9])==s.st_ino and info[0]==v['attributes'] and (isdir or info[7]==1 and s.st_size==v['bytes'] and h(p)==v['sha256']),'locked input '+k)
            held[p]=s
        ok(len(held)==46 and sum(v['kind']=='directory'for v in inputs.values())==5,'held counts')
        for p in [CLIENT,prior.WR,TOOL,DLL,prior.N6EXT,prior.N6INT]:
            real(p);guard.handle(stack,p,False);held[p]=p.stat()
        for path in [F/'n6answer',F/'prep02/extra/S2C']:
            ok({p for p in path.rglob('*')}=={p for p in held if path in p.parents},'directory membership '+str(path))
        ok(h(prior.WR)==prior.WR_SHA and h(prior.N6EXT)==prior.N6_OUT and h(prior.N6INT)==prior.N6_IN and prior.WR.stat().st_size==725196749,'recovery/answer')
        yield
        for p,a in held.items():
            b=p.stat()
            ok(os.path.samestat(a,b) and (a.st_size,a.st_mtime_ns,a.st_file_attributes)==(b.st_size,b.st_mtime_ns,b.st_file_attributes),'changed input '+str(p))
def cmd(folder,label,argv,stdin=None,capture=False):
    real(folder,True)
    ok(folder.is_relative_to(V)and folder.name in ('wim','esd')and re.fullmatch('[a-z_0-9]+',label),'output scope')
    ok(argv[0]in ('info','verify','update','export'),'command scope')
    if argv[0]=='update':
        ok(argv[1]==folder/'install.wim' and len(stdin.splitlines())==433 and '--rebuild'in argv and '--check'in argv,'fresh batch')
    if argv[0]=='export':
        ok(argv[1]==folder.parent/'wim/install.wim'and argv[3]==folder/'install.esd'and not argv[3].exists()and '--recompress'in argv and '--solid'in argv,'new solid image')
    if argv[0]=='info' and not capture:ok(argv[1]==folder/'install.wim','private header only')
    ok(argv[1]in (folder/'install.wim',folder/'install.esd',folder.parent/'wim/install.wim',prior.WR),'file scope')
    args=list(map(str,[tool(),*argv]))
    log=folder/(label+'.log');outcheck(log)
    print(utc(),label,flush=True)
    with log.open('xb')as f:
        proc=sp.run(args,input=stdin,stdout=sp.PIPE if capture else f,stderr=f,cwd=folder,env=prior.environment(folder),creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS|sp.CREATE_NO_WINDOW)
    write(folder/(label+'.command.json'),dict(command=args,exit=proc.returncode,batch=digest(stdin)if stdin else None,utc=utc(),log=h(log)))
    ok(proc.returncode==0,'nonzero '+label+' see '+str(log))
    return proc.stdout
def wim(label,stage):
    folder=variant(label);ok(shutil.disk_usage(folder).free>35*1024**3,'capacity')
    record,inputs,batch,rows=sources(label,stage)
    guard=prior.module(prior.GUARD)
    print(utc(),'source check',label,len(inputs),'entries',digest(batch),flush=True)
    with pinned(inputs,guard):
        out=mkdir(folder/'wim')
        write(out/'changes.wim.txt',batch)
        write(out/'autounattend.xml',read(prior.N6EXT,prior.N6_OUT));write(out/'unattend.xml',read(prior.N6INT,prior.N6_IN))
        report=dict(stage=stage,label=label,original=record['original'],winre=record['winre'],pair=record['pair'],batch=digest(batch),commands=len(batch.splitlines()),inputs=inputs,build=rows['build'],new=rows['rows'],tool=h(TOOL),generator=h(Path(__file__)))
        write(out/'complete.json',report)
        image=out/'install.wim'
        cmd(out,'recovery',['verify',prior.WR])
        print(utc(),'verified-provenance copy',CLIENT,flush=True)
        acc=hashlib.sha256()
        with CLIENT.open('rb')as src,image.open('xb')as sink:
            while block:=src.read(8<<20):
                acc.update(block);ok(sink.write(block)==len(block),'short client write')
            sink.flush();os.fsync(sink.fileno())
        ok(acc.hexdigest()==SOURCE==h(image)and image.stat().st_size==5188719471 and not image.samefile(CLIENT),'client mismatch')
        cmd(out,'identity',['info',image,1,'--image-property=FLAGS=IoTEnterprise','--image-property=DISPLAYNAME=Windows 11 IoT Enterprise','--image-property=DISPLAYDESCRIPTION=Windows 11 IoT Enterprise','--image-property=DESCRIPTION=S2C 29716.1001 zh-CN'])
        guard.AUDIT=out/'cab-guard'
        with guard.reusable()as cab:
            ok(cab==prior.CAB,'FoD inputs')
            cmd(out,'single_batch',['update',image,1,'--rebuild','--check','--threads=5'],batch)
        log,=guard.AUDIT.glob('run-*.json')
        proof=guard.verify_receipt(log)
        ok(sources(label,stage)==(record,inputs,batch,rows),'consistent staged inputs')
        write(out/'assembled.json',dict(utc=utc(),stage=stage,plan=h(out/'complete.json'),batch=digest(batch),commands=433,cabReceipt=proof,cabFile=log.name,sha256=h(image),bytes=image.stat().st_size))
    print(utc(),'assembled',h(out/'assembled.json'),flush=True)
def esd(label,receipt):
    folder=variant(label);ok(label.startswith('clean'),'final WIM only')
    w=folder/'wim';meta=j(w/'verified.json',receipt)
    ok(meta['label']==label and meta['image']==str(w/'install.wim')and meta['imageSha256']==h(w/'install.wim')and meta['source']==SOURCE,'bound to new WIM')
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
