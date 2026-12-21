"""Arke 29716 N8, recomposed from the pinned 1,571-file N7 source archive."""
from pathlib import Path
import sys,importlib.util,os,zipfile,io,json,hashlib,difflib,time,shutil
HERE=Path(__file__).absolute().parent
R=Path('E:/s2c/S2C_R4')
P=R/'qa/schemeb/postuser'
assert __debug__ and sys.flags.isolated and sys.dont_write_bytecode and HERE==HERE.resolve()==P/'n8/desktop'
def sha(f):
    with f.open('rb')as s:return hashlib.file_digest(s,'sha256').hexdigest()
ORIGIN=R/'release/S2C_29716.1001_x64_zh-CN/S2C_29716_DesktopSources.zip'
BASE='36b84569d53b6ef1c0f675707f41fb96022a2e04c146c4d0ab6fd3717d611b9e'
ZIPHASH='c8e05a1e257eef2106f8262d2018b8df6d973d583b03c8fcbcb9a2ee805946ef'
SCRIPT=P/'arke7/b/build7.py'
assert SCRIPT.resolve()==SCRIPT and sha(SCRIPT)=='db97f6b93104d7b8436a5a7839bd755a4e7479e96bf62c0f9913957d0f24e9c0'
s=importlib.util.spec_from_file_location('n7_builder',SCRIPT)
b=importlib.util.module_from_spec(s);s.loader.exec_module(b)
W=Path('C:/_s2c_clean_work/R4/nn8a')
assert W==W.resolve()and W.parent.is_dir()and not W.is_junction()
b.W=W;b.S=S=W/'src';b.H=W/'home';b.BUILD=HERE;b.BASE=b.TREE=BASE
b.ORIGIN=ORIGIN;b.ORIGIN_PIN=ZIPHASH
def released():
    zfile=b.fixed(ORIGIN,ZIPHASH)
    with zipfile.ZipFile(zfile) as z:
        with zipfile.ZipFile(io.BytesIO(z.read('Arke/source.zip')))as src,zipfile.ZipFile(io.BytesIO(z.read('Arke/changed.zip')))as delta:
            assert len(src.namelist())==1571 and len(delta.namelist())==22 and set(delta.namelist())<=set(src.namelist())
            items={k:(delta if k in delta.namelist()else src).read(k)for k in src.namelist()}
    identity=json.loads(b.fixed(P/'recompose7/desktop-inputs.json','511025531fa1c180e16213e518e19c51f8a0362a68faea880b2ea97446663b8d').read_bytes())
    assert len(items)==1571 and identity['tree']==BASE==b.tree_id(identity['files'])
    assert {k:b.digest(v)for k,v in items.items()}==identity['files']
    assert all(Path(k).as_posix()==k and ':'not in k and '..'not in Path(k).parts and (S/k).is_relative_to(S) for k in items)
    return items
b.baseline=released
def checked_file(p,raw):
    assert p.resolve()==p and p.is_relative_to(HERE) and not p.exists()
    p.parent.mkdir(parents=True,exist_ok=True)
    with p.open('xb') as f:assert f.write(raw)==len(raw)
    assert p.read_bytes()==raw
def apply(label):
    import re
    assert re.fullmatch('r[0-9]{2}',label)
    out=HERE/label
    assert not out.exists() and out.resolve()==out
    src=released();cur=b.read_tree()
    if (W/'active.json').exists():
        last=json.loads((W/'active.json').read_bytes())
        assert cur==last['files'] and last['tree']==b.tree_id(cur)
    else:assert b.tree_id(cur)==BASE
    assert set(cur)==set(src)
    changes=HERE/'changes4';files={}
    for p in changes.rglob('*'):
        assert p.resolve()==p and not p.is_junction() and not p.is_symlink()
        if not p.is_file():continue
        k=p.relative_to(changes).as_posix()
        assert k in src and p.stat().st_nlink==1 and (k.startswith('workspace-explorer/crates/app/src/')or k=='workspace-explorer/crates/app/Cargo.toml')
        data=p.read_bytes().replace(b'\r\n',b'\n')
        if b'\r\n'in src[k]:data=data.replace(b'\n',b'\r\n')
        assert data!=src[k] and b'\0'not in data
        files[k]=data
    assert 1<=len(files)<=36
    lines=[];buf=io.BytesIO()
    with zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED)as z:
        for k,data in sorted(files.items()):
            z.writestr(zipfile.ZipInfo(k,date_time=(2026,12,21,0,0,0)),data,compress_type=zipfile.ZIP_DEFLATED)
            lines.extend(difflib.unified_diff(src[k].decode('utf8').splitlines(True),data.decode('utf8').splitlines(True),fromfile='a/'+k,tofile='b/'+k))
    with zipfile.ZipFile(io.BytesIO(buf.getvalue()))as z:assert {k:z.read(k) for k in z.namelist()}==files
    for k,data in (src|files).items():
        if b.digest(data)==cur[k]:continue
        dest=S/k;assert dest.resolve()==dest and dest.stat().st_nlink==1 and sha(dest)==cur[k]
        with dest.open('wb')as f:assert f.write(data)==len(data)
    rows=b.read_tree();assert rows=={k:b.digest(v) for k,v in(src|files).items()}
    checked_file(out/'changes.zip',buf.getvalue())
    checked_file(out/'diff.patch',''.join(lines).encode())
    report=dict(label=label,original=BASE,tree=b.tree_id(rows),files=rows,inputs={str(p):sha(p) for p in (ORIGIN,SCRIPT,Path(__file__),out/'changes.zip',out/'diff.patch')},delta={k:[b.digest(src[k]),rows[k]]for k in files})
    checked_file(out/'inputs.json',b.raw(report))
    active=W/'active.json'
    assert active.resolve()==active and (not active.exists()or active.stat().st_nlink==1)
    active.write_bytes(b.raw(report))
    print('sealed',label,report['tree'],len(files),sha(out/'inputs.json'),flush=True)
def verify(label):
    jpath=HERE/label/'inputs.json'
    assert jpath.resolve()==jpath and jpath.read_bytes()==(W/'active.json').read_bytes()
    i=json.loads(jpath.read_bytes())
    assert i['label']==label and i['tree']==b.tree_id(b.read_tree()) and i['files']==b.read_tree() and i['original']==BASE
    for path,d in i['inputs'].items():b.fixed(Path(path),d)
    b.TREE=i['tree']
if __name__=='__main__':
    action,*rest=sys.argv[1:]
    if action=='seed':
        assert not W.exists() and b.baseline()==released()
        b.seed()
    elif action=='baseline':
        assert not(W/'active.json').exists() and b.tree_id(b.read_tree())==BASE
        obj=b.job();b.run('meta',obj);b.run('test',obj)
    elif action=='apply':apply(*rest)
    elif action in ('build','test','all'):
        label,=rest
        verify(label)
        obj=b.job()
        for task in (['meta','release','test']if action=='all'else ['meta','release']if action=='build'else ['test']):
            b.run(task,obj)
            result=max((W/'logs').glob(task+'-*.success.json'),key=lambda p:p.stat().st_mtime_ns)
            assert json.loads(result.read_bytes())['source']==b.TREE
            dest=HERE/label/(task+'.json')
            if dest.exists():dest=HERE/label/result.name
            checked_file(dest,result.read_bytes())
    else:raise ValueError(action)
