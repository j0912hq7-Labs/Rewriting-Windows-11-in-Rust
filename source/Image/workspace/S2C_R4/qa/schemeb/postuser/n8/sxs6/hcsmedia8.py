"""Read-only transport of a verified SV08 WIM to the dedicated integration test. No QA code inside the WIM."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvmedia8 import *
def transport(pin):
    prod=HOME/'sv08/wim'
    rec=j(prod/'verified.json',pin)
    original=F/'n8/sv08/wim/install.wim'
    ok(rec['label']=='sv08' and rec['image']==str(original)and rec['verifier']=='8007a4ced357b4bf960e367ffb6f6685b4cf8435b3acaa91e2c139c783ca72d2'and rec['nativePanel']and rec['roleFiles']==1078,'verified integrated WIM')
    ok(j(prod.parent/'profile/verified.json',rec['profile'])['serviceStart']=={'storqosflt':2},'authorized service')
    marker='S2C-HV8-SV08-29716-1'
    dest=D/'sxs6/hv08sv08'
    space(dest.parent,16)
    out=STUDY/'sv08';iso=dest/'input.iso'
    with ExitStack()as held:
        initial=acquire(held,original,rec['imageSha256'])
        acquire(held,pe.osc,'f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76')
        mkdir(out);mkdir(dest);r=mkdir(dest/'ref')
        w=r/'QA.WIM';q=r/'INDEX.ID'
        outcheck(w)
        with original.open('rb')as a,w.open('xb')as b:
            shutil.copyfileobj(a,b,8<<20);b.flush();os.fsync(b.fileno())
        t=acquire(held,w,rec['imageSha256']);write(q,marker+'\r\n')
        ok(set(r.iterdir())=={w,q}and initial==sig(original)and t['size']==rec['bytes'],'no other input')
        m=h(q);acquire(held,q,m)
        md=ln.call('info',w,'--xml')
        ok(digest(md)==rec['setupXml'],'matched WIM metadata')
        write(out/'metadata.xml',md)
        outcheck(iso)
        cmd([pe.osc,'-m','-u2','-udfver102','-lS2CHV8SV08',r,iso],out,'master')
        ok(0<iso.stat().st_size-w.stat().st_size<8388608 and sig(w)==t and m==h(q),'built')
        row=dict(utc=utc(),origin=str(w),sha256=rec['imageSha256'],iso=str(iso),iso_sha256=h(iso),size=iso.stat().st_size,metadata=h(out/'metadata.xml'),marker=m,identity=marker,program=h(Path(__file__)),source=t,cmd=h(out/'master.json'),basis=pin,edition='IoTEnterprise',trial=True)
        print('SOURCE',write(out/'source.json',row),row['iso'],row['iso_sha256'],flush=True)
if __name__=='__main__':transport(*sys.argv[1:])
