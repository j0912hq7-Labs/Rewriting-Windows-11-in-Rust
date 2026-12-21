"""Separate artifact, ownership, hardlink graph and measured content comparisons."""
import sys,collections
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from export import *
import serviced as sdk
ARCHIVE='cbfd01e129261c2158b613b582fdfc5afe04a34a63eab450a36da61db3aba17b'
INDEX='034db64f3802149ad417c22e1afcf10359fe75f3ce584aaed1775a9c9fc794b7'
NATIVE='6ace25872b8174b071d9f01b5fc8de4c4322dfe395f8a794d86f927f59ffa780'
key=ln.audit.prior.compare.key
def validate():
    stage=j(STAGE/'stage.json',SEL)
    ok(h(IMAGE)==ARCHIVE and h(DELTA)==stage['projection'] and h(HERE/'export.py')=='d37c41bc4b2091ae9b0bdbbafbcca4ef29abd681cf79d52f8d8a7d18cbe3be62','bound export')
    ok(h(STAGE/'export.log')=='517320bffdd4032cf6511db1c8ce89c42be9208d9f5eb409674a4104e765ca77'and h(STAGE/'verify.log')=='08c63af870e4b044d709e46a41b71311e967d31bddddd20d3c6994524d24e526' and b'was successfully verified' in read(STAGE/'verify.log')[-240:],'integrity')
    d=read(STAGE/'native.log',NATIVE)
    ok(h(STAGE/'dism.log')=='c1b16eb84f8652167086742efc91733111940ebfaceda33602a5bcb9dde2451c' and all(s.encode() in d for s in [str(IMAGE),'10.0.29716','ServicePack Build : 1001','Edition : IoTEnterprise','Directories : 22366','Files : 103409','zh-CN (Default)','completed successfully']),'DISM')
    raw,index,xml=inspect_image(IMAGE,(ARCHIVE,stage['metadata']))
    ok(raw==read(DELTA)[208:208+len(raw)] and hashlib.sha1(raw).hexdigest()==stage['metadata'],'uncompressed metadata')
    def streams(b):
        return {b[i+30:i+50]:get64(b,i+16)for i in range(50,len(b),50)}
    content=streams(index);previous=streams(inspect_image(TARGET)[1])
    ok(all(previous.get(k)==v for k,v in content.items()),'new data discovered')
    snap,g,canon=ln.audit.prior.compare.read_inventory(STAGE/'wim-inventory.jsonl.gz',INDEX)
    old,ga=sdk.index()
    original,go=sdk.s.collect(SV/'basis/server/wim-inventory.jsonl.gz',SERVER['inventory'])
    aliases={key(k):key(v)for k,v in j(STAGE/'aliases.json',stage['aliases']).items()}
    details=stage['verified']
    ok(len(aliases)==details['added'] and set(old)<set(snap) and len(snap)==details['final']and len(g)==details['groupCount'],'quantities')
    plus=set(snap)-set(old);dirs=plus-set(aliases)
    ok(len(dirs)==details['directories'] and set(aliases)<plus and all(k.startswith(key('/Windows/WinSxS/'))and k in original for k in plus),'extra names')
    for k,b in old.items():
        z=snap[k]
        ok(b[:2]==z[:2] and b[4:]==z[4:] and ga.get(b[2],{k})==g.get(z[2],{k})-plus,('predecessor',k))
    for k in dirs:
        b=original[k];z=snap[k]
        ok(z[1]&16 and b[:2]==z[:2]and b[3:]==z[3:]and z[2]==0,('directory',k))
    for k,a in aliases.items():
        b=original[k];z=snap[k]
        ok(a in old and a in g[z[2]]and g[z[2]].issubset(go[b[2]])and old[a][7]==z[7]==b[7]and b[:2]==z[:2]and b[4:6]==z[4:6]and b[8]==z[8]and old[a][6]==z[6],('alias',k))
    ok(not any(key('/Program Files/S2C')in k for k in snap),'no extras in pre-desktop assembly')
    summary=dict(sha256=ARCHIVE,bytes=IMAGE.stat().st_size,base=stage['base'],origin=stage['source'],stage=SEL,image=str(IMAGE),inventory=INDEX,canonical=canon,metadata=stage['metadata'],paths=len(snap),groups=len(g),counts=details,priorBlobs=len(previous),blobs=len(content),unusedByExport=len(previous)-len(content),dism=NATIVE,integrity=h(STAGE/'verify.log'),signature='native DISM read + full wimlib verify + prior link geometry and security descriptors',script=h(Path(__file__)))
    if not (STAGE/'validated.json').exists():write(STAGE/'validated.json',summary)
    ok(j(STAGE/'validated.json')==summary,'prior result')
    print(h(STAGE/'validated.json'),len(snap),len(g),len(previous),len(content),flush=True)
if __name__=='__main__':validate()
