"""Isolated offline tests, read through QCOW2/NTFS parsers. No mount."""
from pathlib import Path
import sys,struct
sys.path.insert(0,str(Path(__file__).resolve().parent))
from lab import *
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
    ok(plan['uuid']==start['uuid'] and plan['args'][1]=='-name'and plan['args'][2]==MEDIA,'private work')
    med=j(SET/'media.json',plan['media']);ok(med['testOnly']and med['allInputs']==ARCHIVE and plan['stock']==CHECK and plan['script']==h(HERE/'run.py'),'lab binding')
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
        ok(fs.volume_name=='S2C8LAB'and fs.cluster_size==4096,'work volume')
        objs=walk(fs.mft.get(5));logs=walk(objs['logs'])
        out=d/'offline'
        if not out.exists():mkdir(out)
        for name,row in logs.items():
            ok(re.fullmatch(r'[a-zA-Z0-9._-]{1,65}',name)and not row.is_reparse_point()and not row.is_dir() and row.size()<125*2**20,'guest log')
            with row.open()as src:
                data=src.read(row.size())if row.size()else b''
            if not(out/name).exists():write(out/name,data)
            rec[name]=h(out/name)
            ok(rec[name]==digest(data),'original log')
        return out,rec,med,plan
