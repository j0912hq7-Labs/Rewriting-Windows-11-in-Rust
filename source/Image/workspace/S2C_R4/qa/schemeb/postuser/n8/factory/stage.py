"""Verify and stage sealed streams, carrying forward source ACLs onto new NTFS files."""
from pathlib import Path
import sys,struct
sys.path.insert(0,str(Path(__file__).resolve().parent))
from base8 import *
import catalog,preferences
import win32file as wf,win32security as sec
ok(h(R/'tools/schemeb_files.py')=='f3711490b4b5083b1518b2fe8ef5157b3735d185fc51ddf965557cd63e73d87b','scope tool')
from schemeb_files import restore_scope,EXE_SD
def files(d,build=None):
    rows={}
    cats=j(d/'catalog/report.json')
    ok(cats['generator']==h(B/'catalog.py') and cats['pages']==catalog.policy()[1],'catalog identity')
    for ix,(name,(pin,n))in enumerate(catalog.NAMES.items()):
        raw,details=catalog.select(name);ok(details==cats['files'][name]and raw==read(d/'catalog'/Path(name).name,details['sha256']),'XML '+name)
        original=sp.check_output([tool(),'dir',WIM,'1','--path='+name,'--detailed'],cwd=B,creationflags=sp.CREATE_NO_WINDOW).decode('mbcs').replace('\r','')
        ok('Security Descriptor = '+EXE_SD+'\n'in original and 'Link Count          = 2'in original, 'catalog rights')
        rows[name]=('catalog'+str(ix)+'.xml',d/'catalog'/Path(name).name,details['sha256'])
    cfg=j(d/'preferences/changes.json')
    ok(cfg['source']==h(B/'preferences.py')and cfg['catalog']==h(d/'catalog/report.json') and cfg['admx']==preferences.ADMX,'policy inputs')
    for key in (M,U):
        rec=cfg['changes'][key];filename=Path(key).name
        src=d/'preferences'/filename
        ok(rec['original']==base()['inputs'][key]['sha256']and h(src)==rec['new'],'policy stream')
        with preferences.Hive(src) as hv:
            for op in rec['operations']:ok(hv.read(op['key'],op['name'])==op['after'],'setting')
            for k,n,v in preferences.keep(filename):ok(hv.get(k,n)==v,'collateral settings')
        rows[key]=(filename,src,rec['new'])
    if build:
        ok(re.fullmatch(r'r[0-9]{2}',build),'build id')
        hand=j(V/'desktop'/build/'binding.json')
        ok(hand['scope']=='S2C-29716.1001 N8'and hand['build']==build,'N8 desktop')
        for key,code in [(SHELL,'arke'),(ARGUS,'argus')]:
            src=Path(hand[code]['path']);pin=hand[code]['sha256']
            ok(src.is_relative_to(V/'desktop'/build)and h(src)==pin and src.stat().st_size==hand[code]['bytes']and src.stat().st_size>14*2**20,'program')
            binary=read(src);off=struct.unpack_from('<I',binary,60)[0]
            ok(binary[:2]==b'MZ'and binary[off:off+6]==b'PE\0\0\x64\x86'and pin!=base()['inputs'][key]['sha256'],'x64')
            rows[key]=(code+'.exe',src,pin)
    return rows
def save_file(target,source,pin,desc):
    data=read(source,pin)
    attr=sec.SECURITY_ATTRIBUTES();attr.bInheritHandle=False
    attr.SECURITY_DESCRIPTOR=sec.ConvertStringSecurityDescriptorToSecurityDescriptor(desc,1)
    outcheck(target)
    with restore_scope():
        fh=wf.CreateFile(str(target),wf.GENERIC_WRITE,0,attr,wf.CREATE_NEW,wf.FILE_ATTRIBUTE_NORMAL|wf.FILE_FLAG_BACKUP_SEMANTICS,None)
        try:
            err,n=wf.WriteFile(fh,data);ok(err==0 and n==len(data),'new file');wf.FlushFileBuffers(fh)
        finally:fh.Close()
        wanted=15 if 'S:(' in desc else 7
        check=sec.ConvertSecurityDescriptorToStringSecurityDescriptor(sec.GetFileSecurity(str(target),wanted),1,wanted)
    ok(check==desc and target.stat().st_file_attributes==32 and h(target)==pin,'NTFS readback '+str(target))
    return dict(path=str(target),source=str(source),bytes=len(data),sha256=pin,sha1=hashlib.sha1(data).hexdigest(),acl=digest(desc.encode('ascii')))
def run(label,build=None):
    d=variant(label)
    ok(bool(build)==label.startswith('clean'),'pilot or release')
    rows=files(d,build)
    acl=j(P/'recompose/contract/descriptor_expectations.json','48394f353797709d5cafafbc4e100ba0ed9de1bee6c63b826849e927af7fdc70')
    if not(F/'n8').exists():mkdir(F/'n8')
    target=mkdir(F/'n8'/label)
    staged={key:save_file(target/name,source,pin,acl.get(key,EXE_SD)) for key,(name,source,pin) in rows.items()}
    record=dict(label=label,build=build,utc=utc(),rows=staged,script=h(Path(__file__)),catalog=h(d/'catalog/report.json'),preferences=h(d/'preferences/changes.json'))
    if build:record['binding']=h(V/'desktop'/build/'binding.json')
    print('staged',len(staged),write(d/'stage.json',record))
if __name__=='__main__':run(*sys.argv[1:])
