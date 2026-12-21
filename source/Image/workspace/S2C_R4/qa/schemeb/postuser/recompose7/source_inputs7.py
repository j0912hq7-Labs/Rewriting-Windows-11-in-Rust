"""N7 input boundary. Read N5 receipts and code, never any built image."""
from pathlib import Path
import hashlib,sys,os,stat,re,json
HERE6=Path('E:/s2c/S2C_R4/qa/schemeb/postuser/recompose7')
OLD6=HERE6.parent/'recompose'
OLD_CODE6={
 'source_inputs.py':'24122cf170f9cc40718e7fa38d917c5959128b35f9b633d5b5eeffb329b40226',
 'plan.py':'e007472a3b517ddb5b50c7564b8d6f337f6cb9ea03d500a2684d4c11f387e02a',
 'compare.py':'ae22ec863e26cfa68403b264ae3b29194751ff18af4c51f79ae9615033ccf282',
 'recompose.py':'d43b9f09cefa46a425c2dd27c19ae23c24930d59c8ad78d6c3f7f071594573b2',
}
if not (__debug__ and sys.flags.isolated and sys.flags.dont_write_bytecode and sys.flags.utf8_mode and
        Path.cwd()==HERE6.parents[3] and Path(__file__).resolve()==HERE6/'source_inputs7.py'):
    raise RuntimeError('Run python -I -B -X utf8 from E:/s2c/S2C_R4')
for p in (HERE6,OLD6,*HERE6.parents):
    if p.resolve()!=p or p.lstat().st_file_attributes&1024:raise RuntimeError('source path')
for name,pin in OLD_CODE6.items():
    p=OLD6/name
    if (p.resolve()!=p or p.lstat().st_file_attributes&1024 or p.stat().st_nlink!=1 or
        hashlib.sha256(p.read_bytes()).hexdigest()!=pin):raise RuntimeError('legacy script drift '+name)
sys.path.insert(0,str(OLD6))
import source_inputs as legacy6
from source_inputs import *
import plan as prior6
check(legacy6.D==OLD6 and Path(prior6.__file__)==OLD6/'plan.py','pinned N5 sources')
D=HERE6
N5W=OLD6/'clean02/wim'
N5PIN='094ac5664ca92bc9cfe63d125d255e674b7c672c59069b172cafff9f473b42be'
N5SHA='5c4b5f97c76aa704dc5f6a43f2857a5f89e50af01509820a28416f3e07ff13db'
N5PLAN='c8a9861779f543bf9ceb038edc9bd391943a549121a3acb7087544c512ef11d2'
OLDPE='e27f7f657850b40cc8294232711c99469595f680bac859c0153e7fff379921b4'
N6A=D.parent/'owner/answer6'
N6INT=N6A/'unattend.xml';N6EXT=N6A/'autounattend.xml'
N6STAGE=F/'n6answer'
PENDING='Independent N7 installation and functional review required before publication'
def put(p,b):
    check(p.is_relative_to(D) and p.parent.resolve()==p.parent and p.resolve()==p and not p.exists()and
          '..'not in p.parts and not any(':'in a for a in p.parts[1:]),'fresh N7 output '+str(p))
    direct(p.parent,True)
    with p.open('xb')as f:
        check(f.write(b)==len(b),'short write')
        f.flush();os.fsync(f.fileno())
    check(p.read_bytes()==b,'write/read mismatch')
def n5_ref():
    old=jsonread(N5W/'verified.json',N5PIN)
    check(old['source']==SOURCE_SHA and old['winre']==WR_SHA and old['scripts']==OLD_CODE6 and
          old['imageSha256']==N5SHA and old['image']==str(N5W/'install.wim')and old['plan']==N5PLAN and
          old['commands']==430 and old['batch']==prior6.BATCH_PIN and old['feedbackReceipt']==prior6.FEEDBACK_PIN,
          'N5 clean02 baseline')
    for name,pin in OLD_CODE6.items():small(OLD6/name,pin)
    for n,k in [('complete.json','plan'),('changes.wim.txt','batch'),('preservation.json','proof'),
                ('readback.json','readback'),('wim-inventory.jsonl.gz','inventorySha256'),('setup.xml','setupXml')]:
        small(N5W/n,old[k])
    return old
def checked_pin(v):
    check(isinstance(v,str)and re.fullmatch('[0-9a-f]{64}',v),'expected SHA-256')
    return v
def xml_tree(n):
    return (n.tag,sorted(n.attrib.items()),(n.text or '').strip(),[xml_tree(c)for c in n])
N6_IN='e24d262cbd84e40923a730b7e306224c25070b011f326ebbbe13cf4590016e73'
N6_OUT='9b24a59600c84667ae50c818d28af73554a79f2173587f348db3d0281fe9b63c'
N6_SOURCE='0be51a21f7e6544bcec0f5854e8201f2519014bf4a7171d4fca24ba3412aa631'
def pair6(inside,outside):
    check((inside,outside)==(N6_IN,N6_OUT),'pinned N6 answer pair only')
    md=jsonread(N6A/'source.json',N6_SOURCE)
    for p,old,base,pin,ln in ((N6INT,ANS/'unattend.xml',INTERNAL,inside,4141),
                               (N6EXT,D.parent/'pe5/manual01/autounattend.xml',OLDPE,outside,5510)):
        check(md[p.name]==dict(source=str(old),original=base,sha256=pin,bytes=ln)and
              direct(p).st_size==ln,'owner answer provenance')
    a=small(N6INT,checked_pin(inside));b=small(N6EXT,checked_pin(outside))
    check(inside!=INTERNAL and outside not in (EXTERNAL,OLDPE)and a!=b and 0<len(a)<65536 and
          0<len(b)<131072 and all(b'<!DOCTYPE'not in blob.upper().replace(b'\0',b'')for blob in (a,b)),
          'two pinned N6 answers')
    i,e=map(ET.fromstring,(a,b))
    pe=ET.fromstring(small(D.parent/'pe5/manual01/autounattend.xml',OLDPE))
    ns='{urn:schemas-microsoft-com:unattend}'
    check(i.tag==e.tag==pe.tag==ns+'unattend'and [s.get('pass')for s in i]==['specialize','oobeSystem']and
          [s.get('pass')for s in e]==['windowsPE','specialize','oobeSystem']and
          all(s.tag==ns+'settings'for s in (*i,*e))and
          [xml_tree(s)for s in i]==[xml_tree(s)for s in e[1:]]and xml_tree(e[0])==xml_tree(pe[0]),
          'N7 internal and external agreement, same manual PE')
    return dict(internal=inside,external=outside,internalBytes=len(a),externalBytes=len(b),
                internalFile=str(N6INT),externalFile=str(N6EXT),manualPE=OLDPE,reference=N5PIN,source=N6_SOURCE)
def stage6(pair):
    # Security descriptors are supplied at creation time, never applied to existing objects.
    sec=meta('descriptor_expectations.json')
    def sa(name):
        sd=security.SECURITY_ATTRIBUTES()
        sd.bInheritHandle=False
        sd.SECURITY_DESCRIPTOR=security.ConvertStringSecurityDescriptorToSecurityDescriptor(sec[name],1)
        return sd
    direct(F,True);p=N6STAGE/'unattend.xml'
    check(N6STAGE.resolve()==N6STAGE and N6STAGE.parent==F,'fixed NTFS staging directory')
    raw=small(N6INT,pair['internal'])
    if not N6STAGE.exists():
        wf.CreateDirectory(str(N6STAGE),sa(PAN))
        direct(N6STAGE,True)
        h=wf.CreateFile(str(p),win32con.GENERIC_WRITE,0,sa(ANSWER),win32con.CREATE_NEW,
                        win32con.FILE_ATTRIBUTE_ARCHIVE|0x00200000,None)
        try:
            err,n=wf.WriteFile(h,raw)
            check(err==0 and n==len(raw),'N7 staging write')
            wf.FlushFileBuffers(h)
        finally:h.Close()
    direct(N6STAGE,True)
    check(set(N6STAGE.iterdir())=={p}and small(p,pair['internal'])==raw,'exclusive staged answer')
    for name,x in ((PAN,N6STAGE),(ANSWER,p)):
        prior6.auth(x,name,sec[name])
        check(direct(x,name==PAN).st_file_attributes==(16 if name==PAN else 32),'Panther attributes')

# N6 is a metadata reference only. Every new output starts at the Microsoft reference.
N6W=D.parent/'recompose6/clean01/wim'
N6PIN='a061ccde66b06e28e912002505a69c0f4452e762459ae7a2aa3abdbc140af843'
N6SHA='adab0da4888855938c1167a6927a68f58e71ee9fb343d43aba664c75dd4fb5fd'
N6PLAN='44239074f926f9f953b837d7b1b23e9a5a06df46fcbb7f41957ecbee8adb62a4'
N6BATCH='fc18787f62789e36554eea1d80afbc9bb2651b1e59347df9b65e5f6b3fffafcc'
N6EXE='a54c3a470115f4eb102f6994ecc952b5116ecd76e94193339b95622b6507e921'
N7STAGE=F/'n7desk/program-0.exe'
N7FILE=D/'identity7.json'
def n6_ref():
    n5_ref()
    old=jsonread(N6W/'verified.json',N6PIN)
    check(old['source']==SOURCE_SHA and old['winre']==WR_SHA and old['comparison']==N5PIN and
          old['imageSha256']==N6SHA and old['image']==str(N6W/'install.wim')and old['plan']==N6PLAN and
          old['commands']==430 and old['batch']==N6BATCH and old['feedbackReceipt']==prior6.FEEDBACK_PIN and
          old['pair']==pair6(N6_IN,N6_OUT),'N6 clean01 baseline')
    for n,k in [('complete.json','plan'),('changes.wim.txt','batch'),('preservation.json','proof'),
                ('readback.json','readback'),('wim-inventory.jsonl.gz','inventorySha256'),('setup.xml','setupXml'),
                ('clean02-parity.json','clean02Parity')]:
        small(N6W/n,old[k])
    check(jsonread(N6W/'readback.json',old['readback'])[SHELL]['sha256']==N6EXE,'N6 desktop')
    return old
def desk7(expected=None):
    # Evidence of the new release is copied verbatim so that scratch may be retired after delivery.
    a=jsonread(N7FILE,expected)
    check(a['previous']==N6EXE and a['exe']!=N6EXE and a['tree']!=prior6.AR_TREE
          and a['stage']==str(N7STAGE) and 35*2**20<a['bytes']<65*2**20 and a['variant']=='N7b','N7 limits')
    for k in ('tree','exe','receipt','manifest','sourceTool','stageTool'):checked_pin(a[k])
    release=jsonread(D/'release-build.json',a['receipt'])
    check(release['mode']=='release' and release['rc']==0 and release['exe']==a['exe'] and
          release['source']==a['tree'] and release['bytes']==a['bytes'] and
          release['script']==a['sourceTool'] and '--offline'in release['cmd']and
          '--locked'in release['cmd'] and '--release'in release['cmd'] and
          release['environment']['S2C_WINDOWS_BUILD']=='29716','release source')
    small(D/'desktop-build.py',a['sourceTool'])
    small(D/'stage7.py',a['stageTool'])
    check(jsonread(D/'desktop-inputs.json',a['manifest'])['tree']==a['tree'],'source tree')
    return a
