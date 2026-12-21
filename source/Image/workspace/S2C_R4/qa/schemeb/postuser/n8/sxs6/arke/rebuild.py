"""Same 29716 desktop, separate pinned working tree, with one optional menu route."""
from pathlib import Path
import sys,importlib.util,subprocess,io,zipfile,hashlib,json,difflib,shutil,re
HERE=Path(__file__).resolve().parent
V=HERE.parents[1]
assert V==Path('E:/s2c/S2C_R4/qa/schemeb/postuser/n8') and sys.flags.isolated and sys.dont_write_bytecode and __debug__
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
loader=V/'desktop/build4.py'
assert sha(loader)=='9e8aa788905c3e77f9ee63ccb88e87fe8575bcfe1bd405823d9d53da2686f459'
spec=importlib.util.spec_from_file_location('n8_route',loader)
src=importlib.util.module_from_spec(spec);spec.loader.exec_module(src)
b=src.b
PIN='9950b35ca173e352f463f629bc8f2beb610c3ceb60041786ef4633432d2a005e'
BASE='8b795043f190459f2495763c55f88c296f9d0fcbd3e420c4b4bef742f5d64da3'
W=b.W
MODULE='workspace-explorer/crates/app/src/s2c_shell'
def put(p,v):
    assert p.is_relative_to(HERE)and p.resolve()==p and '..'not in p.parts and p.parent.is_dir()
    if not p.exists():
        with p.open('xb')as f:assert f.write(v)==len(v)
    assert p.stat().st_nlink==1 and p.read_bytes()==v
def replace(raw,start,end,into):
    code=raw.decode()
    line='\r\n' if '\r\n'in code else '\n'
    code=code.replace('\r\n','\n')
    assert code.count(start)==1
    i=code.index(start)
    stop=code.index(end,i+len(start))if end else i+len(start)
    return (code[:i]+into+code[stop:]).replace('\n',line).encode()
def project(label):
    assert re.fullmatch('menu[0-9]{2}',label)
    profile=HERE/label;profile.mkdir(exist_ok=True)
    pool=W/'feature6'/label
    items=json.loads(b.fixed(V/'desktop/r04/inputs.json',PIN).read_bytes())
    assert b.tree_id(items['files'])==BASE==items['tree']and len(items['files'])==1571
    assert sha(W/'active.json')==PIN
    raw={k:b.fixed(W/'src'/k,d).read_bytes() for k,d in items['files'].items()}
    root=MODULE+'.rs';menu=MODULE+'/start_menu.rs';bar=MODULE+'/taskbar.rs';file=MODULE+'/feature_panel.rs'
    assert file not in raw
    m=HERE/'feature_panel.rs'
    add={root:replace(raw[root],'pub mod start_menu;',None,'mod feature_panel;\npub mod start_menu;'),
       menu:replace(raw[menu],'    // 5. Windows Features (prefers s2c-featctl.exe, else OptionalFeatures.exe)','        places.push(MenuItem {','    // 5. Windows Features\n    if caps.s2c_featctl || caps.optional_features {\n        let exe = super::feature_panel::command(caps.s2c_featctl);\n'),
       bar:replace(raw[bar],'            if caps.s2c_featctl {','        }\n        10 => open_run_dialog','            let app = super::feature_panel::command(caps.s2c_featctl);\n            shell_launch(&app, "");\n'),
       file:m.read_bytes()}
    assert len(raw[menu])-len(add[menu])<390 and len(raw[bar])-len(add[bar])<300
    source=raw|add
    hashes={k:b.digest(v)for k,v in source.items()}
    delta=io.BytesIO();diff=[]
    with zipfile.ZipFile(delta,'w',compression=zipfile.ZIP_DEFLATED)as z:
        for k,v in sorted(add.items()):
            diff.extend(difflib.unified_diff(raw.get(k,b'').decode().splitlines(True),v.decode().splitlines(True),fromfile='a/'+k,tofile='b/'+k))
            z.writestr(zipfile.ZipInfo(k,date_time=(2026,12,21,0,0,0)),v,compress_type=zipfile.ZIP_DEFLATED)
    put(profile/'changes.zip',delta.getvalue());put(profile/'diff.patch',''.join(diff).encode())
    b.S=pool/'src'
    for k,data in source.items():b.put(b.S/k,data)
    assert b.read_tree()==hashes
    b.TREE=b.tree_id(hashes)
    proof=dict(locked=PIN,tree=b.TREE,files=hashes,base=BASE,recipe=sha(Path(__file__)),changed=sorted(add),delta=sha(profile/'changes.zip'),diff=sha(profile/'diff.patch'),rust=sha(m))
    put(profile/'inputs.json',b.raw(proof))
    return profile
def main(label,action):
    dest=project(label)
    print('source',b.TREE,flush=True)
    if action=='check':return
    assert action in ('release','test','both')
    job=b.job()
    modes={'release':['meta','release'],'test':['test'],'both':['meta','release','test']}[action]
    for mode in modes:
        b.run(mode,job)
        p=max((W/'logs').glob(mode+'-*.success.json'),key=lambda p:p.stat().st_mtime_ns)
        record=json.loads(p.read_bytes())
        assert record['rc']==0 and record['source']==b.TREE and sha(Path(record['log']))==record['logsha']
        put(dest/(mode+'.json'),p.read_bytes())
        if mode=='release':
            q=W/'artifacts'/b.TREE/'explorer.exe'
            assert sha(q)==record['exe']
            put(dest/q.name,q.read_bytes())
        if mode=='test':
            assert sum(int(n)for n,_,_ in record['results'])>=387
    print('complete',label,action,flush=True)
if __name__=='__main__':main(*sys.argv[1:])
