"""Private offline component/feature diagnostics. No consumer ISO or ESD is an input."""
from pathlib import Path
import sys, math, gzip, csv, struct, collections, ctypes, time, uuid
HOME=Path(__file__).resolve().parent
sys.path.insert(0,str(HOME.parent/'rebuild'))
from lab import *
import run as vm
ok(HOME==V/'sxs6'and real(HOME,True) and h(HERE/'run.py')=='def9367df0c55c51e50a9343a318da1f92df5a6461bcad79fe6503b3fdc07972','project')
S05=V/'server/sv05/wim'
ORIG=j(HERE/'source.json','577aba1d0f246c7d48c4e921e1807a9d8eb781bd93a1701ef398bccb61120f1a')['inputs']
SV05PIN='490d7eb9a5bf4ade3c4ead80e74452c2204a47addb2b2dc04a8d07e837d8e60b'
S05info=j(S05/'verified.json','0edd2772e1f9e3a05121f905c34fa16c1e8c3d6db3c487adceebd05036242883')
ok(S05info['imageSha256']==SV05PIN and S05info['directInput']==ARCHIVE,'lineage')
INPUTS=[(Path(t['path']),t['sha256'])for t in [ORIG[0],ORIG[2],ORIG[1]]]+[(IMAGE,ARCHIVE),(S05/'install.wim',SV05PIN)]
LABELS=['OEM','V3','STOCKAPP','RELINK','SV05']
GIB=1<<30
GUARD=ln.audit.prior.module(ln.audit.prior.GUARD)
def sig(p):
    z=real(p).stat()
    return dict(dev=z.st_dev,ino=z.st_ino,mtime=z.st_mtime_ns,size=z.st_size)
def acquire(ctx,p,pin):
    GUARD.handle(ctx,real(p),False)
    ok(h(p)==pin,'pin '+str(p))
    return sig(p)
def space(p,g):
    ok(shutil.disk_usage(p).free>int(g*GIB),'scratch space '+str(p))
def cmd(a,d,n):
    out=d/(n+'.log')
    with out.open('xb')as fd:
        rc=sp.run(list(map(str,a)),cwd=d,creationflags=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS,stdin=sp.DEVNULL,stdout=fd,stderr=sp.STDOUT,timeout=1800).returncode
    write(d/(n+'.json'),dict(argv=list(map(str,a)),rc=rc,at=utc(),sha256=h(out)))
    ok(rc==0,'exit '+n+' '+str(rc))
def srcset():
    return dict(core=h(HOME/'common.py'),program=h(Path(sys.argv[0]).resolve()))
