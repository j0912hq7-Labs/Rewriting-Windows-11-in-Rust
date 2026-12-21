"""Dedicated WinPE boot media for the clean conversion, using an independent private NTFS scratch tree."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvnew8 import *
pm=pe8.pm
SRC=pe8.SRC
ok(h(HOME/'hvnew8.py')=='fec48b4e6a1fb531ba643826754763bfb455949a928f059f4e4638332b852b1b' and h(HOME/'panel.py')=='3c4f68f540c377d7dbac0ee1072a96ff8c8356c391d2c9bd0fbf01c5778e9494','PE source')
def build(name,mark,script,items,more=None):
    ok(re.fullmatch('boot[0-9]{2}',name) and re.fullmatch(r'[A-Z0-9-]{8,30}',mark),'boot identity')
    space(HOME,9)
    space(CONTROL,7);lab=mkdir(HOME/name);kit=mkdir(CONTROL/name);src=mkdir(lab/'src')
    source=V/'server/sv05/iso01/disc'
    stock=j(pm.SET/'source.json',SRC)
    proof=j(source.parent/'manifest.json','1c3b35007131247e5c8c9f531221bf72596d1b843d253bbef9e138ebc5f558b3')
    osc=pe.osc
    ok(h(osc)=='f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76','authoring tool')
    files={}
    for n,pin in stock['files'].items():
        if n.startswith(('boot/','efi/'))or n in {'bootmgr','bootmgr.efi','sources/boot.wim'}:
            ok(proof[n]==pin and '..'not in n and ':'not in n,'stock boot only')
            path=kit/n
            for a in reversed(list(path.parents)):
                if a.is_relative_to(kit)and not a.exists():mkdir(a)
            with real(source/n).open('rb')as inp,path.open('xb')as out:shutil.copyfileobj(inp,out,8<<20)
            ok(h(path)==pin,'boot member')
            files[n]=pin
    files['QAID.TXT']=write(kit/'QAID.TXT',mark+'\r\n')
    if more:
        files.update(more(kit))
    f=kit/'sources/boot.wim'
    ini='[LaunchApps]\n%SYSTEMROOT%\\System32\\cmd.exe, /d /c X:\\Windows\\System32\\QA6.CMD\n'
    disk='select disk 0\ncreate partition primary align=1024\nformat fs=ntfs quick label=S2CF6LAB\nassign letter=R\nexit\n'
    setup={'winpeshl.ini':ini,'QA6.CMD':script}
    if 'PART6.TXT'in script:setup['PART6.TXT']=disk
    args=[]
    for k,v in setup.items():
        p=src/k;write(p,v.replace('\n','\r\n').encode('ascii'));args.append(f'add --no-acls "{p}" "/Windows/System32/{k}"')
    pe.SET=lab;pe.WORK=kit
    pe.run('pe',tool(),['update',f,2,'--rebuild','--check','--threads=3'],('\r\n'.join(args)+'\r\n').encode('ascii'))
    for k in setup:ok(ln.call('extract',f,2,'/Windows/System32/'+k,'--to-stdout')==read(src/k),'PE script readback')
    files['sources/boot.wim']=h(f)
    ok(set(files)=={p.relative_to(kit).as_posix()for p in kit.rglob('*')if p.is_file()},'PE contents')
    iso=lab/'isolated.iso';outcheck(iso)
    pe.run('make',osc,['-m','-o','-u2','-udfver102','-lS2CF6BOOT','-bootdata:1#pEF,e,b'+str(kit/'efi/microsoft/boot/efisys_noprompt.bin'),kit,iso])
    seal=write(lab/'verified.json',dict(app=srcset(),panel=h(HOME/'panel.py'),source=SRC,media=mark,kit=str(kit),generator=h(Path(__file__)),scenarios=items,files=files,bytes=iso.stat().st_size,iso=h(iso),script=h(src/'QA6.CMD'),shell=h(src/'winpeshl.ini')))
    print(seal,flush=True)
