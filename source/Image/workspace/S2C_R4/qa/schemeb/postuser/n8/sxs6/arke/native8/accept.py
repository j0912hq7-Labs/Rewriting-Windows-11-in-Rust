"""Validate the actual r04 test set against menu08 without relying on the old panel's count."""
from pathlib import Path
import sys, json, hashlib, re, collections, importlib.util
D=Path('E:/s2c/S2C_R4/qa/schemeb/postuser/n8/sxs6/arke/native8')
assert __debug__ and Path(__file__).resolve().parent==D and Path.cwd()==Path('E:/s2c/S2C_R4') and sys.flags.isolated and sys.dont_write_bytecode
def module(name,digest):
    f=D/(name+'.py')
    assert f.resolve()==f and f.stat().st_nlink==1 and hashlib.sha256(f.read_bytes()).hexdigest()==digest
    spec=importlib.util.spec_from_file_location('menu08_'+name,f)
    m=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m
v=module('verify','733b2b566d61492a31264abcbe79a1ec1b038610085260093b87537b0a8c3164')
ORIGINAL='71eb7ed41bee1d0185f93d36cbcb477eb11b4623d6ad3ec24d372918a3110ca6'
EXPECTED={'s2c_shell::'+x:'ok'for x in v.TESTS[:6]}
def parse(raw):
    rows=re.findall(br'(?ms)^test (s2c_shell::[^ \r\n]+)(?: - should panic)? [.][.][.] (.*?)(?=^test s2c_shell::|^test result:)',raw)
    assert len(rows)==len(set(name for name,_ in rows))==raw.count(b'test s2c_shell::')
    cases={}
    for name,msg in rows:
        key=name.decode('ascii')
        status=msg.strip()
        if status==b'ok':result='ok'
        elif status==b'ignored' or status.startswith(b'ignored, '):result='ignored'
        else:
            # An inherited junction test prints a localized Windows message before libtest's OK.
            assert key=='s2c_shell::security_cli::ntfs_acl::tests::live_ntfs_acl_roundtrip_and_junction_reparse_point_skip'
            assert status.endswith(b'\nok')and b'junction_trap'in status and b'reparse_safe_target'in status
            result='ok'
        cases[key]=result
    total=collections.Counter(cases.values())
    expected=f"test result: ok. {total['ok']} passed; 0 failed; {total['ignored']} ignored;"
    assert raw.count(expected.encode())==1 and raw.count(b'test result:')==1
    return cases
def proof(path,tree):
    data=v.fixed(path)
    if tree==v.BASE:assert v.digest(data)==ORIGINAL
    report=json.loads(data)
    assert report['source']==tree and report['mode']=='test' and report['rc']==0
    assert report['script']==v.sha(v.V.parent/'arke7/b/build7.py')
    assert report['cmd'][1:]==['test','--release','-p','arke-app','--lib','--locked','--offline','--','--test-threads=1','s2c_shell::']
    env=report['environment']
    assert env['CARGO_NET_OFFLINE']=='true' and env['ARKE_COMMIT']==tree[:12] and env['S2C_WINDOWS_BUILD']=='29716'
    log=Path(report['log'])
    assert log.parent==v.W/'logs' and re.fullmatch(r'test-\d+[.]log',log.name)
    raw=v.fixed(log,report['logsha'])
    assert data==v.fixed(log.with_suffix('.success.json'))
    cases=parse(raw)
    total=collections.Counter(cases.values())
    assert report['results']==[[str(total['ok']),'0',str(total['ignored'])]]
    return data,raw,cases,report
def get_previous():
    _,_,old,meta=proof(v.V/'desktop/r04/test.json',v.BASE)
    assert meta['results']==[['384','0','14']]and len(old)==398
    assert set(old).isdisjoint(EXPECTED) and len(EXPECTED)==6
    for test in v.TESTS[6:]:assert old['s2c_shell::'+test]=='ok'
    print('base tests',dict(collections.Counter(old.values())),'new',sorted(EXPECTED),flush=True)
    return old,meta
def single_success():
    hits=[]
    for p in (v.W/'logs').glob('test-*.success.json'):
        if re.fullmatch('test-[0-9]+[.]success[.]json',p.name) and json.loads(v.fixed(p)).get('source')==v.TREE:hits.append(p)
    assert len(hits)==1,hits
    return hits[0]
def fresh():
    # A fresh rebuild from the same pinned sources can use this entry instead of the old count check.
    assert not (v.D/'release.json').exists() and not (v.D/'test.json').exists()
    r=module('rebuild',v.RECIPE)
    r.main('release')
    r.b.run('test',r.b.job())
def final():
    v.main('release')
    old,prior=get_previous()
    path=single_success()
    data,raw,seen,meta=proof(path,v.TREE)
    release=json.loads(v.fixed(v.D/'release.json'))
    assert meta['start']>=release['finish']
    assert len(seen)==len(old)+len(EXPECTED) and seen==old|EXPECTED
    assert all(seen['s2c_shell::'+x]=='ok'for x in v.TESTS)
    assert str(v.C/'workspace-explorer/crates/app').encode()in raw and b'Compiling arke-app 'in raw
    v.save('test.json',data)
    dest=v.D/'test.log'
    assert dest.resolve()==dest and dest.parent==v.D
    if not dest.exists():
        with dest.open('xb')as out:assert out.write(raw)==len(raw)
    assert v.fixed(dest,meta['logsha'])==raw
    matrix=dict(baseline=ORIGINAL,baselineLog=prior['logsha'],baselineTree=v.BASE,results=meta['results'],source=v.TREE,
        actualReceipt=v.digest(data),actualLog=v.digest(raw),baselineCount=len(old),currentCount=len(seen),
        newAssertions=sorted(EXPECTED),retained={k:seen[k] for k in sorted(old)},sourceOfTotals='Named r04 cases plus six native route cases')
    v.record('test-comparison.json',matrix)
    rel=json.loads(v.fixed(v.D/'release-verified.json'))
    result=dict(label='menu08',source=v.TREE,base=v.BASE,sourceReceipt=v.sha(v.D/'source-verified.json'),releaseReceipt=v.sha(v.D/'release-verified.json'),
        release=rel['release'],binary=rel['binary'],test=dict(receipt=v.sha(v.D/'test.json'),log=meta['logsha'],start=meta['start'],finish=meta['finish'],rc=meta['rc']),
        results=meta['results'],selected=v.TESTS,matrix=v.sha(v.D/'test-comparison.json'),
        sourceZip=v.sha(v.D/'source.zip'),changedZip=v.sha(v.D/'changes.zip'),patch=v.sha(v.D/'diff.patch'),audit=v.AUDIT,
        inputs=v.NEW,recipe=v.RECIPE,verifier=v.sha(Path(v.__file__)),acceptor=v.sha(Path(__file__)),
        countCorrection='Initial outer receipt helper expected 393 by using 387 from another worktree that included three tests for a retired product panel. The r04 source contains 384 passing and 14 ignored tests. Enforced all original named statuses plus exactly six new passing cases. All retained Cargo receipts and logs are byte-for-byte copies.',
        boundary='Only x64 29716 release and s2c_shell release tests. Existing directory-wide lint debt persists. No separate 26100 build, VM, GUI or physical machine validation.')
    v.record('verified.json',result)
if __name__=='__main__':
    action,=sys.argv[1:]
    if action=='pre':get_previous()
    elif action=='release':v.main('release')
    elif action=='fresh':fresh();final()
    elif action=='final':final()
    else:raise ValueError(action)

