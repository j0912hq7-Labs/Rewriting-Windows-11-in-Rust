"""Read-only post-cleanup verification for menu08. Only the Python standard library is used."""
from pathlib import Path, PurePosixPath
import sys, hashlib, json, zipfile, io, re, collections
HERE=Path(__file__).resolve().parent
D=HERE/'menu08'
OLD='8b795043f190459f2495763c55f88c296f9d0fcbd3e420c4b4bef742f5d64da3'
NEW='f1b6b174ac12ffbbf69d0030ffc80037c0174b2005f6229bfb08e51b89211fab'
INPUTS='ba3f290ea5a1a4d04307d3a6390c8a482fe281f41b21450ae67b503c809d7f98'
BUILD='9bbc29598ffb07dc173ec322e27d4df6379d9633827ce787b9654c08177d7a02'
ARCHIVE='be56f6eb059e69dcde33df3a4c811a02eeb7b1a610f14c1a83e5ac633d42e2a2'
BINARY='5596f26b40aaab79b4aba84874a52ed2746f4541c9cd9e5e80c1df2a30b77b00'
SOURCE='406d5810c2aaa0013689344e1a54cdc445560b7d3cd5f8b9943b768748b94f32'
ROUTES='ebe451ad91a869ebc546ee847be3b04dd8616073537c4a9e3a619269b00dd8ca'
def require(q,field):
    if not q:raise ValueError(field)
def sha(data):return hashlib.sha256(data).hexdigest()
def read(path,expected=None):
    require(path.resolve()==path and path.is_relative_to(HERE)and '..'not in path.parts,path)
    require(path.is_file() and path.stat().st_size<=64*1024*1024,path)
    raw=path.read_bytes()
    if expected:require(sha(raw)==expected,path.name)
    return raw
def doc(path,expected=None):return json.loads(read(path,expected))
def zipfiles(raw,n):
    out={}
    with zipfile.ZipFile(io.BytesIO(raw))as z:
        records=z.infolist()
        require(len(records)==n and sum(t.file_size for t in records)<=64*1024*1024,'archive length')
        for e in records:
            p=PurePosixPath(e.filename)
            require(not p.is_absolute()and '..'not in p.parts and p.as_posix()==e.filename and ':'not in e.filename and '\\'not in e.filename and e.filename not in out,e.filename)
            out[e.filename]=z.read(e)
    return out
def undo(lines,after):
    """Validate a unified diff on the new tree in memory and reconstruct the previous bytes."""
    previous=after.copy()
    files=[]
    i=0
    while i<len(lines):
        require(lines[i].startswith(b'--- ') and lines[i+1].startswith(b'+++ b/'),'diff header')
        old=lines[i][4:].rstrip(b'\r\n').decode()
        file=lines[i+1][6:].rstrip(b'\r\n').decode()
        require(file in after and file not in files and old in ('/dev/null','a/'+file),'diff file')
        files.append(file)
        i+=2
        target=after[file].splitlines(keepends=True)
        result=[]
        cursor=0
        while i<len(lines) and lines[i].startswith(b'@@ '):
            match=re.fullmatch(br'@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@\r?\n',lines[i])
            require(match,'hunk header')
            a,n,b,m=(int(x)if x is not None else 1 for x in match.groups())
            first=b-1 if m else b
            require(cursor<=first<=len(target),'hunk order')
            result.extend(target[cursor:first])
            cursor=first
            require(len(result)==(a-1 if n else a),'old hunk position')
            i+=1
            removed=inserted=0
            while removed<n or inserted<m:
                op=lines[i][:1]
                row=lines[i][1:]
                i+=1
                require(op in (b'+',b'-',b' '),'operation')
                if op!=b'-':
                    require(cursor<len(target) and target[cursor]==row,'new line differs')
                    cursor+=1
                    inserted+=1
                if op!=b'+':
                    result.append(row)
                    removed+=1
            require((removed,inserted)==(n,m),'line count')
        result.extend(target[cursor:])
        if old=='/dev/null':
            require(not result,'new file')
            previous.pop(file)
        else:
            previous[file]=b''.join(result)
    return previous,sorted(files)
def signature(source):
    records={k:sha(q)for k,q in source.items()}
    return sha(json.dumps(records,sort_keys=True,separators=(',',':')).encode()),records
def verify(final=None):
    source=doc(D/'source-verified.json',SOURCE)
    inputs=doc(D/'inputs.json',INPUTS)
    built=doc(D/'release-verified.json',BINARY)
    routes=doc(D/'routes.json',ROUTES)
    require(inputs['tree']==source['source']==routes['tree']==NEW and source['base']==inputs['base']==OLD,'input signatures')
    require(built['sourceReceipt']==SOURCE and source['sourceZip']==ARCHIVE,'source receipt')
    require(built['binary']['sha256']==BUILD and built['binary']['version']=='10.0.29716.1001','binary receipt')
    after=zipfiles(read(D/'source.zip',ARCHIVE),1572)
    delta=zipfiles(read(D/'changes.zip',source['deltaZip']),6)
    patch=read(D/'diff.patch',source['diff'])
    before,changed=undo(patch.splitlines(keepends=True),after)
    original,old=signature(before)
    current,new=signature(after)
    require(len(before)==1571 and original==OLD and current==NEW and new==inputs['files'],'reconstructed tree')
    require(changed==sorted(delta)==inputs['changed']==sorted(k for k in new if new[k]!=old.get(k)),'touched identities')
    require(all(after[k]==delta[k]for k in delta),'changed bytes')
    for row in routes['locators'].values():
        require(after[row['file']].decode().splitlines()[row['line']-1].strip()==row['source'],'locator')
    require(routes['classicStartInArkeGraph']is False,'binary dependencies')
    for name,key in [('rebuild.py','recipe'),('verify.py','verifier'),('ohmyrust.json','ohmyrust')]:
        read(HERE/name,source[key])
    read(HERE/'native_tools.rs',inputs['rust'])
    read(HERE/'routes.py',routes['recipe'])
    for name,receipt in [('meta',source['meta']),('release',built['release'])]:
        item=doc(D/(name+'.json'),receipt['receipt'])
        require(item['source']==NEW and item['rc']==0 and item['logsha']==receipt['log'],name)
        read(D/(name+'.log'),item['logsha'])
    exe=read(D/'explorer.exe',BUILD)
    require(len(exe)==built['binary']['bytes']==46157824,'program length')
    folded=exe.lower()
    for name,n in built['binary']['strings'].items():
        require(folded.count(name.encode())+folded.count(name.encode('utf-16-le'))==n,name)
    result=dict(previousTree=original,reconstructedFiles=len(old),tree=current,files=len(new),
        touched=len(changed),routes=len(routes['locators']),exe=sha(exe),programExecuted=False)
    if final:
        require(re.fullmatch('[0-9a-f]{64}',final),'trusted final hash')
        accepted=doc(D/'verified.json',final)
        require(accepted['source']==NEW and accepted['releaseReceipt']==BINARY and accepted['sourceReceipt']==SOURCE,'acceptance')
        read(HERE/'accept.py',accepted['acceptor'])
        cases=doc(D/'test-comparison.json',accepted['matrix'])
        tests=doc(D/'test.json',accepted['test']['receipt'])
        require(tests['source']==NEW and tests['rc']==0 and tests['results']==cases['results']==accepted['results'],'test totals')
        log=read(D/'test.log',accepted['test']['log'])
        require(sha(log)==tests['logsha']==cases['actualLog'],'raw log')
        expected={**cases['retained'],**{k:'ok'for k in cases['newAssertions']}}
        require(len(cases['retained'])==398 and len(expected)==404 and len(cases['newAssertions'])==6,'named tests')
        for name,verdict in expected.items():
            match=re.search(br'(?ms)^test '+re.escape(name.encode())+br'(?: - should panic)? [.][.][.] (.*?)(?=^test s2c_shell::|^test result:)',log)
            require(match,name)
            text=match[1].strip()
            require((verdict=='ok'and(text==b'ok'or text.endswith(b'\nok')))or(verdict=='ignored'and text.startswith(b'ignored')),name)
        require(b'test result: ok. 390 passed; 0 failed; 14 ignored;'in log and log.count(b'test s2c_shell::')==404,'actual test outcomes')
        result['tests']=dict(collections.Counter(expected.values()))
        result['accepted']=final
    return result
if __name__=='__main__':
    if len(sys.argv)>2:raise SystemExit('Use no argument for release verification, or supply the trusted SHA-256 of verified.json.')
    print(json.dumps(verify(*sys.argv[1:]),sort_keys=True))
