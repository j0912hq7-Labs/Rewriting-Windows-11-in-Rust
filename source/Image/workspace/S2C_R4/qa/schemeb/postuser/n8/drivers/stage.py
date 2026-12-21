"""Two separate inputs on one read-only test DVD. Never part of the product."""
from pathlib import Path
import sys,json,hashlib,os,subprocess as sp,shutil
sys.path.insert(0,str(Path(__file__).resolve().parent))
from compare import *
sys.path.insert(0,str(V/'server'))
import stock as old
BASIS=j(HERE/'comparison.json','7a590c1cd37d3db702d77761d4fb57530155b6dad4cae1ece2cb35a5e143a489')
SET=HERE/'pe'
WORK=D/'driverqa'
TREE=WORK/'tree'
WP='0e6d05759ba79367f7b2c4139ecd1e21b35d9dd8807db0c68bb8b246657db9b7'
ROOT8=V/'server/sv02'
WIM8=j(ROOT8/'wim/verified.json',WP)
SETUP=j(ROOT8/'iso01/manifest.json','fd53214d16aafda16c79fd255299186e7f7bf492270a050429be6c7a95d53bce')
assert h(V/'server/stock.py')=='45c587f38dbbbb3e3ba824015ea31b215227ebe628d75d094c26eb2d2eb3e169'
assert WIM8['imageSha256']==BASIS['source']['sv02']['sha256']==SETUP['sources/install.wim'] and BASIS['source']['client1001']['sha256']==SOURCE
MEDIA='S2C8-DRIVER-29D45B7C93'
def place(root,name):
    ok(not Path(name).is_absolute() and re.fullmatch('[A-Za-z0-9_ ./()~{}+-]+',name) and '..'not in name and name[0]!='/','package component '+name)
    p=root/name
    for part in reversed(p.parents):
        if part.is_relative_to(root) and not part.exists():mkdir(part)
    return p
def stage():
    ok(shutil.disk_usage(D).free>36*2**30,'room')
    for sub in (SET,WORK,TREE):
        if not sub.exists():mkdir(sub)
        real(sub,True)
    files={}
    for k,pin in SETUP.items():
        if k.lower().startswith(('boot/','efi/'))or k.lower()in('bootmgr','bootmgr.efi','sources/boot.wim'):
            dst=place(TREE,k)
            if not dst.exists():old.copy(dst,ROOT8/'iso01/disc'/k,pin)
            ok(h(dst)==pin,'setup '+k);files[k]=pin
    print(utc(),'PE files',len(files),flush=True)
    guard=ln.audit.prior.module(ln.audit.prior.GUARD)
    with ExitStack()as stack:
        guard.handle(stack,CLIENT,False)
        ok(h(CLIENT)==SOURCE,'physical reference')
        for index,(name,desc)in enumerate(sorted(BASIS['details'].items()),1):
            active=desc['source']['active']
            ok(desc['source']['present'] and desc['source']['registered'] and name in desc['repositoryFiles'],'registered')
            for sub,meta in desc['repositoryFiles'].items():
                key=f'Inbox/D{index:02}/'+sub
                dest=place(TREE,key)
                if not dest.exists():
                    data=ln.redisk(CLIENT,DIR+active+'/'+sub)
                    ok(len(data)==meta['bytes'] and '0x'+hashlib.sha1(data).hexdigest()==meta['sha1'],'original '+sub)
                    write(dest,data)
                data=read(dest)
                ok(len(data)==meta['bytes']and '0x'+hashlib.sha1(data).hexdigest()==meta['sha1'],'original readback')
                files[key]=h(dest)
                if sub==name:ok(files[key]==desc['publishedSha256'],'published INF')
            print(utc(),index,name,flush=True)
    marker=MEDIA+'\r\n'
    if not(TREE/'QAID.TXT').exists():write(TREE/'QAID.TXT',marker)
    ok(read(TREE/'QAID.TXT')==marker.encode(),'marker')
    files['QAID.TXT']=h(TREE/'QAID.TXT')
    img=TREE/'TEST.WIM'
    if not img.exists():old.copy(img,ROOT8/'wim/install.wim',WIM8['imageSha256'])
    ok(h(img)==WIM8['imageSha256'],'private image')
    files['TEST.WIM']=WIM8['imageSha256']
    ok(set(files)=={p.relative_to(TREE).as_posix()for p in TREE.rglob('*')if p.is_file()},'approved inputs')
    print('stage',emit(SET/'source.json',dict(files=files,script=h(Path(__file__)),wim=WP,origin=SOURCE,inventory=h(HERE/'comparison.json'))),flush=True)
if __name__=='__main__':stage()
