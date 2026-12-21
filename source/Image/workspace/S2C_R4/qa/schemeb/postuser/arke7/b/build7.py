"""29716 N7b private same-source builder, private NTFS scratch, no desktop launch."""
from pathlib import Path
import sys,os,re,shutil,hashlib,json,subprocess,zipfile,time,tomllib,datetime,struct
R=Path('E:/s2c/S2C_R4')
P=R/'qa/schemeb/postuser'
W=Path('C:/_s2c_clean_work/R4/nn7b')
A=R/'evidence/arke'
S=W/'src'
F=A/'20261220T100944Z-q09z9bb'
H=W/'home'
BIN=Path('C:/Users/Administrator/.rustup/toolchains/stable-x86_64-pc-windows-gnu/bin')
GNU=R.parent/'toolchain/mingw-winlibs-gcc16.2.0-msvcrt-r3/mingw64/bin'
G=2**30
BASE='2de794219ccd1e6be38d5198ce73757d96ec26ee884a5cf185f608675c17dad6'
TREE=BASE
TB='workspace-explorer/crates/app/src/s2c_shell/taskbar.rs'
def check(v,m):
    if not v:raise RuntimeError(str(m))
check(__debug__ and sys.dont_write_bytecode and Path.cwd()==R==R.resolve() and W==W.resolve() and not W.is_junction(),'wrong workspace')
def digest(b):return hashlib.sha256(b).hexdigest()
def sha(p):
    with p.open('rb')as f:return hashlib.file_digest(f,'sha256').hexdigest()
def fixed(p,h):
    check(p.resolve()==p and p.is_file() and sha(p)==h,p)
    return p
def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def raw(j):return (json.dumps(j,ensure_ascii=False,indent=2,sort_keys=True)+'\n').encode()
def tree_id(rows):return digest(json.dumps(rows,sort_keys=True,separators=(',',':')).encode())
def put(p,b):
    check(p.is_relative_to(W)and '..'not in p.parts and p.resolve()==p and ':'not in str(p)[2:],p)
    p.parent.mkdir(parents=True,exist_ok=True)
    if p.exists():check(p.stat().st_nlink==1 and sha(p)==digest(b),p)
    else:
        with p.open('xb')as f:check(f.write(b)==len(b),p)
        check(sha(p)==digest(b),p)
def read_tree():
    files={}
    for p in S.rglob('*'):
        check(p.resolve()==p and not p.is_junction() and not p.is_symlink(),p)
        if p.is_file():
            check(p.stat().st_nlink==1,p)
            files[p.relative_to(S).as_posix()]=sha(p)
    return files
import io
ORIGIN=P/'sources/built5/S2C_29716_DesktopSources.zip'
ORIGIN_PIN='f4942ecbc1bc2405fe47c8b862f83a2f7bc187b085828dfdc643c6611b355a10'
BUILD=P/'arke7/b'
def baseline():
    fixed(ORIGIN,ORIGIN_PIN)
    with zipfile.ZipFile(ORIGIN)as ar:
        source=zipfile.ZipFile(io.BytesIO(ar.read('Arke/source.zip')))
        changes=zipfile.ZipFile(io.BytesIO(ar.read('Arke/changed.zip')))
        check(len(source.namelist())==1571 and len(changes.namelist())==21 and set(changes.namelist())<=set(source.namelist()),'N6 archive')
        data={k:(changes if k in changes.namelist()else source).read(k)for k in source.namelist()}
    rows={k:digest(v)for k,v in data.items()}
    saved=json.loads(fixed(A/'feedback01/inputs.json','133782099af5300c98f3bed46bc186190a662120eb71def13c62d4f2c9d6abac').read_bytes())
    check(len(rows)==1571 and tree_id(rows)==BASE==saved['tree'] and rows==saved['files'],'released N6 tree')
    for k in rows:check(k==Path(k).as_posix() and (S/k).is_relative_to(S)and '..'not in Path(k).parts and ':'not in k,k)
    return data
def seed():
    check(not W.exists()and W.parent.is_dir()and shutil.disk_usage(W.parent).free>12*G,'dedicated N7 tree and free capacity')
    data=baseline()
    W.mkdir()
    for k,b in data.items():put(S/k,b)
    print(now(),'N6 exact source',len(data),BASE,flush=True)
    vendor()
def vendor():
    check(tree_id(read_tree())==TREE,'source')
    data=json.loads(fixed(A/'q09z10x-registry/registry.json','ef3afe5a76717dba76bb11503ab8af1bb9373c8c89178b51e79c2f4a32c6583b').read_bytes())
    lock=tomllib.loads((S/'workspace-explorer/Cargo.lock').read_text('utf8'))
    hashes={p['name']+'-'+p['version']+'.crate':p['checksum']for p in lock['package']if 'source'in p}
    entries=data['compressed']+data['sparse']+[['index/index.crates.io-1949cf8c6b5b557f/config.json',None,data['config']]]
    check(len(entries)==1285 and len(hashes)==756,'registry')
    for name,n,h in entries:
        check(name.startswith(('cache/','index/'))and '..'not in Path(name).parts and ':'not in name,name)
        p=W.parent/'arke-r4ng/ax-crates-01/registry'/name
        b=fixed(p,h).read_bytes()
        check((n is None or n==len(b))and digest(b)==h and (not name.startswith('cache/')or hashes[p.name]==h),p)
        put(H/'registry'/name,b)
    put(W/'seed.json',raw({'files':len(entries),'crates':len(data['compressed']),'lock':len(hashes)}))
    print('seed',len(entries),len(data['compressed']),flush=True)
def env():
    check(shutil.disk_usage(W).free>8*G,'NTFS live reserve')
    check(tree_id(read_tree())==TREE and json.loads((W/'seed.json').read_bytes())['files']==1285,'inputs')
    tools={'rustc.exe':'367c3e35a480e00fb9110b175995a2aa4a23693ae71d268bf740debb5eefbab8','rustdoc.exe':'04e4aaa324c0552353133fafbce5edb5ab8e6550189d77d8db18123cb9ee6c01','cargo.exe':'659c0875b8f79566558f96c72da6043ae635bf54e8d0e3f026b10eb3aa4e2693'}
    for k,h in tools.items():fixed(BIN/k,h)
    fixed(BIN.parent/'lib/rustlib/x86_64-pc-windows-gnu/bin/rust-lld.exe','8e516893ce45348e1038b25612593d3c2c8b83a6cdedbd14edcd4c2912e2b138')
    for d in ['tmp','home','target','profile/local','profile/roam','logs','imm']:
        p=W/d
        check(p==p.resolve(),p)
        p.mkdir(exist_ok=True,parents=True)
    for p in [*S.parents,S,S/'workspace-explorer',H]:
        for n in ('config','config.toml'):
            f=p/n if p==H else p/'.cargo'/n
            check(not f.exists() or f==S/'workspace-explorer/.cargo/config.toml',f)
    flags=['-C','linker-flavor=ld.lld','-C','link-self-contained=yes','-Lnative='+str(W/'imm')]
    imm=fixed(GNU.parent/'x86_64-w64-mingw32/lib/libimm32.a','0a332b0abc3d95f40689d339435c50a5c2a2a381dce141887b1860432c020de8')
    put(W/'imm/libimm32.a',imm.read_bytes())
    check([p.name for p in (W/'imm').iterdir()]==['libimm32.a'],'imm')
    cf=fixed(S/'workspace-explorer/.cargo/config.toml','5187804054c6e298a92de2203e0185c8c2da031756451f5c852af031ac9f3656')
    check(tomllib.loads(cf.read_text('utf8'))['target']['x86_64-pc-windows-gnu']['rustflags']==flags[:-1],'rustflags')
    e={k:v for k,v in os.environ.items()if k.upper()in('SYSTEMDRIVE','WINDIR','SYSTEMROOT','PATHEXT','COMSPEC','NUMBER_OF_PROCESSORS','PROCESSOR_ARCHITECTURE','PROGRAMFILES','PROGRAMFILES(X86)','COMMONPROGRAMFILES','SYSTEM32','OS')}
    e.update(CARGO_HOME=H,CARGO_TARGET_DIR=W/'target',CARGO_NET_OFFLINE='true',CARGO_BUILD_JOBS='6',CARGO_CACHE_AUTO_CLEAN_FREQUENCY='never',CARGO_INCREMENTAL='0',CARGO_ENCODED_RUSTFLAGS='\x1f'.join(flags),TEMP=W/'tmp',TMP=W/'tmp',TMPDIR=W/'tmp',USERPROFILE=W/'profile',HOME=W/'profile',APPDATA=W/'profile/roam',LOCALAPPDATA=W/'profile/local',RUSTC=BIN/'rustc.exe',RUSTDOC=BIN/'rustdoc.exe',ARKE_CHANNEL='stable',ARKE_COMMIT=TREE[:12],S2C_WINDOWS_BUILD='29716',ARKE_RELEASES_REPO='',PATH=os.pathsep.join(map(str,[BIN,GNU,Path('C:/Windows/System32'),Path('C:/Windows')])))
    return {k:str(v)for k,v in e.items()}
def job():
    import win32job as j,win32api as a,win32process as p
    obj=j.CreateJobObject(None,'Local\\S2C-R4-29716-bc-'+str(os.getpid())+'-'+str(time.time_ns()))
    limits=j.QueryInformationJobObject(obj,j.JobObjectExtendedLimitInformation)
    limits['BasicLimitInformation']['LimitFlags']|=j.JOB_OBJECT_LIMIT_JOB_MEMORY
    limits['JobMemoryLimit']=13*G
    j.SetInformationJobObject(obj,j.JobObjectExtendedLimitInformation,limits)
    j.AssignProcessToJobObject(obj,a.GetCurrentProcess())
    p.SetPriorityClass(a.GetCurrentProcess(),p.BELOW_NORMAL_PRIORITY_CLASS)
    return obj
def run(mode,limit):
    import win32job as j
    e=env()
    maps={'meta':['metadata','--format-version','1','--filter-platform','x86_64-pc-windows-gnu'],
          'release':['build','--release','-p','arke-app','--bin','arke'],
          'test':['test','--release','-p','arke-app','--lib']}
    cmd=[str(BIN/'cargo.exe'),*maps[mode],'--locked','--offline']
    if mode=='test':cmd+=['--','--test-threads=1','s2c_shell::']
    tag=mode+'-'+str(time.time_ns())
    log=W/'logs'/(tag+'.log')
    if mode!='meta':
        check(any((W/'logs').glob('meta-*.success.json')),'metadata first')
    record=dict(mode=mode,start=now(),source=TREE,cmd=cmd,environment={k:e[k]for k in e if k.startswith(('CARGO_','S2C_','ARKE_'))},script=sha(Path(__file__)),log=str(log))
    put(log.with_suffix('.inputs.json'),raw(record))
    print(now(),cmd,log,flush=True)
    with log.open('xb')as f:
        x=subprocess.run(cmd,cwd=S/'workspace-explorer',env=e,creationflags=subprocess.BELOW_NORMAL_PRIORITY_CLASS|subprocess.CREATE_NO_WINDOW,stdout=subprocess.PIPE if mode=='meta'else f,stderr=f,stdin=subprocess.DEVNULL)
    record.update(rc=x.returncode,finish=now(),logsha=sha(log),peak=j.QueryInformationJobObject(limit,j.JobObjectExtendedLimitInformation)['PeakJobMemoryUsed'])
    check(tree_id(read_tree())==TREE,'source changed during cargo')
    if x.returncode!=0:
        put(log.with_suffix('.failed.json'),raw(record))
        print(log.read_text('utf8',errors='replace')[-3000:])
        raise SystemExit(x.returncode)
    if mode=='meta':
        meta=json.loads(x.stdout)
        check(Path(meta['target_directory'])==W/'target'and all(Path(v['manifest_path']).resolve().is_relative_to(W)for v in meta['packages']),'external dependency')
        record.update(packages=len(meta['packages']),meta=digest(x.stdout))
        put(log.with_suffix('.deps.json'),x.stdout)
    elif mode=='release':
        p=W/'target/release/arke.exe'
        b=p.read_bytes();off=struct.unpack_from('<I',b,60)[0]
        check(b[off:off+6]==b'PE\0\0\x64\x86'and '10.0.29716.1001\0'.encode('utf-16-le')in b,'x64 or version')
        put(W/'artifacts'/TREE/'explorer.exe',b)
        record.update(exe=digest(b),bytes=len(b))
    elif mode=='test':
        results=re.findall(r'test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',log.read_text('utf8',errors='replace'))
        check(results and sum(int(n)for n,_,_ in results)>0 and all(f=='0' for _,f,_ in results),'test collection')
        record.update(results=results)
    put(log.with_suffix('.success.json'),raw(record))
    print(now(),{k:v for k,v in record.items()if k in ('rc','packages','results','exe','bytes','peak','source')},flush=True)
if __name__=='__main__':
    action,=sys.argv[1:]
    check(action in ('seed','compile','test'),'seed | compile | test')
    if action=='seed':seed()
    else:
        info=json.loads((W/'inputs.json').read_bytes())
        TREE=info['tree']
        check(TREE!=BASE and info['original']==BASE and info['inputs'][str(ORIGIN)]==ORIGIN_PIN,'N7 manifest')
        guard=job()
        if action=='compile':
            check(not(W/'target').exists(),'initial clean release only')
            run('meta',guard)
            run('release',guard)
        else:
            check(any((W/'logs').glob('release-*.success.json')),'test selected release')
            run('test',guard)
