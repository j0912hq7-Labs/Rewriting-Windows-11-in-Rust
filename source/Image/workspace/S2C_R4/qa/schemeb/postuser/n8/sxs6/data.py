"""Only read-only diagnostic media for the isolated VM. No deployment."""
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from common import *
POOL=HOME/'pool'
IDENTITY='S2C-F6REF-0E716'
MED=POOL/'indices.iso'
def data(pin):
    details=j(POOL/'mix.json',pin)
    ok(details['app']==dict(core=h(HOME/'common.py'),program=h(HOME/'mix.py'))and [(r['source'],r['pin'])for r in details['rows']]==[(str(p),x)for p,x in INPUTS],'lineage')
    ok([r['index']for r in details['rows']]==list(range(1,6)),'ordering')
    root=POOL/'payload'
    p=root/'QA.WIM'
    space(HOME,19)
    osc=pe.osc
    with ExitStack()as c:
        a=acquire(c,p,details['wim'])
        acquire(c,osc,'f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76')
        outcheck(MED)
        code=write(root/'INDEX.ID',IDENTITY+'\r\n')
        ok(set(root.iterdir())=={p,root/'INDEX.ID'},'bare data')
        cmd([osc,'-m','-u2','-udfver102','-lS2CF6IMAGES',root,MED],POOL,'master')
        ok(a==sig(p) and 0<MED.stat().st_size-p.stat().st_size<8388608,'image')
        print(write(POOL/'data.json',dict(app=srcset(),source=pin,marker=IDENTITY,markerPin=code,bytes=MED.stat().st_size,sha256=h(MED),at=utc())))
if __name__=='__main__':data(*sys.argv[1:])
