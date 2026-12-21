"""Detached stock package preparation record, read through QCOW2/NTFS parsers. No mount."""
from pathlib import Path
import sys,struct
sys.path.insert(0,str(Path(__file__).resolve().parent))
from stock import *
sys.path.insert(0,str(P/'search8'))
import cold
def walk(t):
    ok(t.is_dir()and not t.is_reparse_point(),'plain directory')
    return {v.attribute.file_name:v.dereference()for v in t.iterdir(ignore_dos=True)if v.attribute.file_name not in ('.','..')}
def logcheck(id,pin):
    ok(re.fullmatch('p[0-9]{2}',id),'local trial')
    d=SET/id;q=WORK/id
    r=j(d/'exit.json',pin)
    ok(r['exit']==0 and h(q/'serial.log')==r['serial'],'finished')
    start=j(d/'started.json',r['start']);plan=j(d/'plan.json',start['plan'])
    ok(plan['uuid']==start['uuid'] and plan['args'][1]=='-name'and plan['args'][2]=='S2C8-OFFLINE-31E50CFD58','private work')
    disk=real(q/'work.qcow2')
    ok(disk.stat().st_size==r['size'] and disk.stat().st_size>1<<20,'sealed')
    QCow2,partitions,NTFS,RangeStream,denied=cold.w.dependencies()
    rec={}
    with denied(disk)as f:
        ok(not f.writable() and os.path.samestat(os.fstat(f.fileno()),disk.stat()),'read only')
        image=QCow2(f);ok(image.size==24*2**30 and not image.has_backing_file and not image.has_data_file,'ordinary QCOW')
        raw=image.open();mbr=raw.read(512)
        parts=[struct.unpack_from('<B3sB3sII',mbr,446+16*i)for i in range(4)]
        ok(mbr[510:]==b'\x55\xaa'and[p[2]for p in parts]==[7,0,0,0],parts)
        offset,n=parts[0][-2:]
        ok(offset==2048 and (offset+n)*512<=image.size,'partition')
        fs=NTFS(RangeStream(raw,offset*512,n*512))
        ok(fs.volume_name=='S2C8STOCK'and fs.cluster_size==4096,'work volume')
        objs=walk(fs.mft.get(5));logs=walk(objs['logs'])
        out=d/'offline'
        if not out.exists():mkdir(out)
        for name,row in logs.items():
            ok(re.fullmatch(r'[a-zA-Z0-9._-]{1,65}',name)and not row.is_reparse_point()and not row.is_dir() and row.size()<40*2**20,'guest log')
            with row.open()as src:
                data=src.read(row.size())if row.size()else b''
            if not(out/name).exists():write(out/name,data)
            rec[name]=h(out/name)
            ok(rec[name]==digest(data),'original log')
        txt=read(out/'audit.txt').decode('mbcs',errors='replace')
        print(txt[-1040:],flush=True)
        if 'Committed 'not in txt:
            print('incomplete',' '.join(sorted(rec)),flush=True)
            return
        ok(all(any(l.strip()==x['id']+' '+x['name']+' 0'for l in txt.splitlines())for x in NAMES),'all five apps')
        ok('Total media extensions 9'in txt and 'Refused'not in txt,'media')
        node=objs['sv3.wim']
        ok(not node.is_dir()and not node.is_reparse_point() and 5_000_000_000<node.size()<8_000_000_000,'image')
        p=q/'provisioned.wim';outcheck(p)
        acc=hashlib.sha256()
        with node.open()as stream,p.open('xb')as output:
            while b:=stream.read(4<<20):
                ok(output.write(b)==len(b),'NTFS copy')
                acc.update(b)
            output.flush();os.fsync(output.fileno())
        ok(h(p)==acc.hexdigest()!=ln.ORIG3 and p.stat().st_size==node.size(),'fresh servicing')
        res=write(d/'serviced.json',dict(utc=utc(),logs=rec,pin=pin,media=plan['media'],signed=plan['stock'],path=str(p),sha256=h(p),bytes=node.size(),original=ln.ORIG3))
        print(utc(),'image',acc.hexdigest(),res)
if __name__=='__main__':logcheck(*sys.argv[1:])
