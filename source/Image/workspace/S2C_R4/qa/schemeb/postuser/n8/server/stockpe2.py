"""Master a non-distributable isolated offline provisioning environment."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from stock import *
RECEIPT='c54671a2d212796708e344fca8ca313421e596bf5a722fbc06b2521edc4d1cc6'
STOCK=j(SET/'stock.json',RECEIPT)
MEDIA='S2C8-OFFLINE-31E50CFD58'
pe='sources/boot.wim'
osc=R.parent/'Toolkit_v12.4/Bin/x64/oscdimg.exe'
def run(step,f,argv,stdin=None):
    cmd=[str(i)for i in [f,*argv]]
    p=SET/(step+'.log');outcheck(p)
    print(utc(),step,flush=True)
    with p.open('xb')as o:
        proc=sp.run(cmd,cwd=WORK,input=stdin,stdout=o,stderr=sp.STDOUT,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS|sp.CREATE_NO_WINDOW)
    write(SET/(step+'.json'),dict(cmd=cmd,log=h(p),exit=proc.returncode,utc=utc()))
    ok(proc.returncode==0,step+' '+str(proc.returncode))
def create():
    ok(STOCK['command']==h(SV/'stock.py'),'inputs')
    ok(h(osc)=='f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76','master')
    src=TREE/pe
    ok(h(src)=='ccaf0865180fc104a24dcda39f30302e07bb9bb98c120dfce571045cc4eb6558','PE')
    marker=h(TREE/'SV3MEDIA.TXT')
    batch=read(SV/'service2.cmd.txt','14ddb0e3dfc542b9e31455a4ccc5f6a347bf16bcba83d7edccbaff922740fd24').decode('ascii').replace('\r\n','\n')
    parts=['select disk 0','create partition primary align=1024','format fs=ntfs quick label=S2C8STOCK','assign letter=R','exit']
    setup={'winpeshl.ini':'[LaunchApps]\n%SYSTEMROOT%\\System32\\cmd.exe, /d /c X:\\Windows\\System32\\SVWORK.CMD\n','SVPART.TXT':'\n'.join(parts)+'\n','SVWORK.CMD':batch}
    args=[];temp=mkdir(SET/'src02')
    for k,v in setup.items():
        f=temp/k;write(f,v.replace('\n','\r\n'))
        args.append(f'add --no-acls "{f}" "/Windows/System32/{k}"')
    raw=('\r\n'.join(args)+'\r\n').encode('ascii')
    run('pe2',tool(),['update',src,2,'--rebuild','--check','--threads=4'],raw)
    for k in setup:ok(ln.call('extract',src,2,'/Windows/System32/'+k,'--to-stdout')==read(temp/k),'internal script')
    files=STOCK['files']|{pe:h(src),'SV3MEDIA.TXT':marker}
    ok(set(files)=={f.relative_to(TREE).as_posix()for f in TREE.rglob('*')if f.is_file()},'input allow list')
    for k,sha in files.items():ok(h(TREE/k)==sha,'changed '+k)
    img=WORK/'provision02.iso';outcheck(img)
    run('media2',osc,['-m','-o','-u2','-udfver102','-lS2C8OFF','-bootdata:1#pEF,e,b'+str(TREE/'efi/microsoft/boot/efisys_noprompt.bin'),TREE,img])
    proof=write(SET/'media2-verified.json',dict(utc=utc(),image=str(img),sha256=h(img),bytes=img.stat().st_size,source=RECEIPT,files=files,allInputs=ln.ORIG3,helper=h(Path(__file__)),guest=MEDIA))
    print(utc(),proof)
if __name__=='__main__':create()
