"""Post-shutdown N7 Arke evidence, including a CompactOS WOF stream when present."""
from contextlib import ExitStack
from collections import Counter
from pathlib import Path
import os,sys,struct
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE))
from settings import l,m,need,dependencies,offline
import arke_review as ar
RUN='uefi01'
PE=l.ROOT/'qa/power/pe'
TOOLS={HERE/'settings.py':'d99613fe447df87f41888d7989ee23ae8b6f97417ebb0036dcaa24bb4b16166d',
       HERE/'arke_review.py':'3da30335303489cada88e57fbdef263f53713e67ca5eaaeabef6b788132035f3',
       PE/'lzx_files.py':'5bfdb575f20078cdf3550f46a3257d7324a7b2dfb75372a0c1223f5df331bfeb',
       PE/'cost_inventory.py':'2289978a1efa06f402aac889cf329a2fdcc605934b0d3c90684d95b5060193ed',
       PE/'power_stream_measure.py':'f0e010ea6e35003e80e2172fdf68b0bfbcc3097db4cb1439146464c027699842'}
def inputs():
    need(Path.cwd()==l.ROOT and HERE==l.HERE and __debug__ and sys.flags.isolated and sys.dont_write_bytecode,'local isolated mode')
    for p,h in TOOLS.items():need(l.sha(l.blob(p))==h,str(p))
    dependencies()
    from lzx_files import Decoder,EXPECTED
    from power_stream_measure import record_data,SIZE
    need(EXPECTED=='B8F1F4A0A74BF2B009DCFA8854FD9146CD061AD39B78DA24ABBED5D9396759F0','approved decoder')
    return Decoder,record_data,SIZE
def program(plan):
    Decoder,record_data,SIZE=inputs()
    QCow2,partitions,NTFS,RangeStream,denied_writers=dependencies()
    p=Path(plan['hardware']['work'])/'blank.qcow2'
    before=l.signature(p)
    need(before['ino']==plan['disk']['file']['ino'] and before['dev']==plan['disk']['file']['dev'] and not m.owners(47631),'detached disk')
    with ExitStack()as ctx:
        f=ctx.enter_context(denied_writers(p))
        need(not f.writable()and os.path.samestat(os.fstat(f.fileno()),p.stat()),'read-only source')
        disk=QCow2(f)
        need(disk.size==64*l.GIB and not disk.has_backing_file and not disk.has_data_file,'private disk')
        stream=disk.open();guid,parts=partitions(stream,disk.size)
        partition,=[d for d in parts if d['sectors']>100*l.MIB and d['type']=='ebd0a0a2-b9e5-4433-87c0-68b6b72699c7']
        fs=NTFS(RangeStream(stream,partition['first']*512,partition['sectors']*512))
        need(fs.cluster_size==4096 and fs.sector_size==512,'geometry')
        node=fs.mft.get(5)
        for part in ('Windows','explorer.exe'):
            need(node.is_dir()and not node.is_reparse_point(),'real parent only')
            entry,=[e for e in node.iterdir(ignore_dos=True)if e.attribute.file_name.casefold()==part.casefold()]
            node=entry.dereference()
            need(node.header.SequenceNumber==entry.header.FileReference.SequenceNumber,'live directory entry')
        need(not node.is_dir()and node.size()==46208512,'pinned payload size')
        r=record_data(node,partition['sectors']//8,[]);streams=r['streams']
        need(r['record']==node.segment and streams[0][1]==node.size(),'file record')
        method=r['algorithm'];stats=Counter()
        if method in SIZE:
            need(node.is_reparse_point()and [s[0]for s in streams]==['','WofCompressedData']and streams[0][2]==0,'WOF only')
            tag,n,flags,v,provider,fv,algorithm=struct.unpack('<IHHIIII',bytes.fromhex(r['reparse']))
            need((tag,n,flags,v,provider,fv)==(0x80000017,16,0,1,2,1)and
                 {0:'xpress4k',1:'lzx',2:'xpress8k',3:'xpress16k'}[algorithm]==method,'WOF header')
            length=streams[1][1];need(0<length<=64*l.MIB,'WOF extent')
            with node.open('WofCompressedData')as src:raw=src.read(length)
            need(len(raw)==length,'complete stream')
            data=b''.join(Decoder(ctx).chunks(method,raw,node.size(),stats))
        else:
            need(not node.is_reparse_point()and len(streams)==1,'plain file')
            with node.open()as src:raw=data=src.read(node.size())
        need(len(data)==node.size()and l.sha(data)==l.EXE and l.signature(p)==before,'installed N7b explorer content')
        return data,dict(guid=guid,serial=f'{fs.serial:016x}',record=int(node.segment),method=method,bytes=len(data),
                         sha256=l.sha(data),storedBytes=len(raw),storedSha256=l.sha(raw),blocks=dict(stats))
def main(pin):
    ev=l.folder(RUN);result=l.read(ev/'results.json',l.pin(pin));plan=l.read_plan(RUN)
    disk=Path(plan['hardware']['work'])/'blank.qcow2'
    need(result['blank']==l.digest(ev/'blank.json')and result['source']==plan['source'] and
         result['source']['mode']=='N7' and result['uuid']==plan['hardware']['uuid'] and
         result['source']['desktopPin']==l.DESK and result['source']['desktop']==l.EXE and
         result['boots'][-1]['shutdown']['data']['guest']is True and result['boots'][-1]['reason']=='guest-shutdown'and
         result['boots'][-1]['disk']==l.signature(disk)and result['code']==0 and not result['operatorQuit']and
         result['trace']==l.digest(ev/'trace.log')and not m.owners(47631),'after normal shutdown only')
    exe,proof=program(plan)
    def query(fetch):
        return ar.query(lambda path,limit:exe if path==r'\Windows\explorer.exe'and limit==64*l.MIB else fetch(path,limit))
    doc=offline(RUN,query)
    need(doc['guid']==proof['guid']and doc['serial']==proof['serial'] and doc['disk']==result['boots'][-1]['disk']==l.signature(disk),'same closed disk')
    doc.update(results=pin,reader=l.digest(HERE/'settings.py'),program=proof,dependencies={p.name:h for p,h in TOOLS.items()})
    print('receipt',l.save(ev/'arke-hotkeys.json',doc),doc['query']['sha256'],len(doc['query']['lines']),proof)
if __name__=='__main__':
    if sys.argv[1:]==['test']:
        Decoder,record_data,SIZE=inputs()
        with ExitStack()as ctx:Decoder(ctx)
        print('Pinned WOF decoder and dependencies only, no disk opened')
    else:main(*sys.argv[1:])
