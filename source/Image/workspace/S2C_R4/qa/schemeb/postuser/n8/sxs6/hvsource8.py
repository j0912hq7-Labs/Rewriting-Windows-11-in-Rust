"""Independent, unchanged 29716 Server source media for isolated offline Hyper-V trials."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from common import *
STUDY=HOME/'hv08'
MARK8='S2C-HV8-REF-29716-1'
RAW8=D/'sxs6/hv08ref'
IEC8=RAW8/'input.iso'
OEM,PIN8=INPUTS[0]
ok(PIN8=='d9e6278d649cb3371236360ea112ae00db2fed58a554aecf80688cbd1a8cfefa'and OEM.name=='install.wim' and str(OEM).startswith(r'E:\s2c\29716s\29716.1001.261118-1651.RS_FLIGHT_SERVERDATACENTER_OEMRET_X64FRE_ZH-CN')and h(HOME/'common.py')=='2e230bf8f13a3a49c4f76bfb560fa0e26c26082f4fa13c0c500253f8a6b23457','source')
def prepare():
    space(D,31);space(HOME,8)
    lab=mkdir(STUDY);d=mkdir(RAW8);tree=mkdir(d/'ref')
    w=tree/'QA.WIM';outcheck(w)
    mark=write(tree/'INDEX.ID',MARK8+'\r\n')
    with ExitStack()as lock:
        GUARD.handle(lock,real(OEM),False)
        sig0=sig(OEM);ok(sig0['size']==5137995521 and OEM.stat().st_ino==ORIG[0]['fileid'],'source file')
        print(utc(),'read original Server WIM into isolated staging area',flush=True)
        hasher=hashlib.sha256()
        with OEM.open('rb')as orig,w.open('xb')as dest:
            while b:=orig.read(8<<20):hasher.update(b);ok(dest.write(b)==len(b),'full copy')
            dest.flush();os.fsync(dest.fileno())
        ok(hasher.hexdigest()==PIN8 and sig(OEM)==sig0,'source digest')
        acquire(lock,w,PIN8)
        meta=ln.call('info',w,'--xml')
        info=ET.fromstring(meta).find('IMAGE')
        ok(info.get('INDEX')=='1'and info.findtext('WINDOWS/EDITIONID')=='ServerDatacenter' and info.findtext('WINDOWS/VERSION/BUILD')=='29716' and info.findtext('FILECOUNT')=='119200','edition')
        print(utc(),'verified identical Server media',PIN8,flush=True)
        metaPin=write(lab/'server.xml',meta)
        ok(set(tree.iterdir())=={w,tree/'INDEX.ID'},'data disc')
        acquire(lock,pe.osc,'f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76')
        outcheck(IEC8)
        cmd([pe.osc,'-m','-u2','-udfver102','-lS2CHVREF',tree,IEC8],lab,'master')
        ok(0<IEC8.stat().st_size-w.stat().st_size<8388608,'data disk bytes')
        print('SOURCE',write(lab/'source.json',dict(utc=utc(),origin=str(OEM),sha256=PIN8,iso=str(IEC8),iso_sha256=h(IEC8),size=IEC8.stat().st_size,metadata=metaPin,marker=mark,identity=MARK8,program=h(Path(__file__)),source=sig0,cmd=h(lab/'master.json'))),flush=True)
if __name__=='__main__':prepare()
