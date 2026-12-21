"""Read-only extra test disc containing the pre-desktop conversion control. It will never be installed as the product."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvsource8 import *
CBASE=D/'relink01'
CARRIER=D/'sxs6/hv08carrier'
DATA8=CARRIER/'converted.iso'
CREC=STUDY/'carrier'
def carrier():
    ok(IMAGE==CBASE/'restored.wim' and ARCHIVE=='cbfd01e129261c2158b613b582fdfc5afe04a34a63eab450a36da61db3aba17b','validated pre-desktop')
    space(D,20)
    ok(list(real(CBASE,True).iterdir())==[IMAGE],'exact one file control')
    lab=mkdir(CREC);mkdir(CARRIER)
    with ExitStack()as locks:
        p=acquire(locks,IMAGE,ARCHIVE)
        acquire(locks,pe.osc,'f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76')
        outcheck(DATA8)
        cmd([pe.osc,'-m','-u2','-udfver102','-lS2CCTR8',CBASE,DATA8],lab,'make')
        ok(sig(IMAGE)==p and list(CBASE.iterdir())==[IMAGE]and 0<DATA8.stat().st_size-IMAGE.stat().st_size<8388608,'unchanged source')
        doc=dict(utc=utc(),name=str(IMAGE),original=ARCHIVE,iso=str(DATA8),sha256=h(DATA8),bytes=DATA8.stat().st_size,program=h(Path(__file__)),controlOnly=True,command=h(lab/'make.json'))
        print('carrier',write(lab/'source.json',doc))
if __name__=='__main__':carrier()
