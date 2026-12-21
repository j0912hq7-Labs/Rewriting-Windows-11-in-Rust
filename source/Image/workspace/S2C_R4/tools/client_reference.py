"""Build an isolated setup disc for the local unmodified Client IoT index.
Preserve original installation and PE streams. No product settings are applied.
Only image selection, locale, and local test OOBE choices are on the auxiliary answer file.
"""
import hashlib,shutil,subprocess as sp,xml.etree.ElementTree as ET,sys
from pathlib import Path
from configure_image import tag,validate_answer
from pack import ROOT,WORK,WIM,SEVEN,OSCDIMG,CREATE,check,read,dump,invoke,digest,now,write_batch
sys.path.insert(0,str(ROOT))
from install import qa_scratch

def copy_checked(source,target):
    check(source.is_file() and not source.is_symlink(),'bad source')
    target.parent.mkdir(parents=True,exist_ok=True)
    start=source.stat()
    expected=hashlib.sha256()
    check(not target.exists(),'already staged')
    with source.open('rb') as a,target.open('xb') as b:
        while body:=a.read(2**22):
            expected.update(body)
            b.write(body)
    check(start.st_mtime_ns==source.stat().st_mtime_ns and start.st_size==target.stat().st_size and digest(target)==expected.hexdigest(),'client source changed')
    return {'sha256':expected.hexdigest(),'bytes':start.st_size}
def add_recovery(record,dest,media,files):
    """Add the matching recovery image omitted by the local SkipWinRE conversion."""
    src=ROOT.parent/'26100c/UUPs/professional_zh-cn.esd'
    re=dest/'winre.wim'
    wim=media/'sources/install.wim'
    invoke(record,'winre_info',[WIM,'info',src,2])
    info=(record/'winre_info.log').read_bytes().decode('mbcs','replace')
    for key,val in [('Edition ID','WindowsPE'),('Architecture','x86_64'),('Default Language','zh-CN'),('Build','26100'),('Service Pack Build','1'),('Name','Microsoft Windows Recovery Environment (amd64)')]:
        check(any(row.startswith(key+':') and row.split(':',1)[1].strip()==val for row in info.splitlines()),'invalid WinRE '+key)
    invoke(record,'export_winre',[WIM,'export',src,2,re,'--compress=LZX','--threads=3','--boot'])
    invoke(record,'winre_verify',[WIM,'verify',re])
    rel='/Windows/System32/Recovery/winre.wim'
    commands=write_batch(record,[f'add "{re}" "{rel}"'])
    invoke(record,'inject_winre',[WIM,'update',wim,'3','--no-acls','--threads=3'],commands)
    invoke(record,'read_winre',[WIM,'extract',wim,'3',rel,'--dest-dir='+str(dest/'extract'),'--no-acls','--no-attributes'])
    check(digest(re)==digest(dest/'extract/winre.wim'),'WinRE readback failed')
    entry=files['sources/install.wim']
    dump(record/'winre.json',{'input':str(src),'input_sha256':digest(src),'winre_sha256':digest(re),'base':entry,'added':rel})
    files['sources/install.wim']=dict(bytes=wim.stat().st_size,sha256=digest(wim))

def prepare(pe_alternate=False,edition_cfg=False,canonical=False,recovery=False):
    label='r4refei26100' if edition_cfg else ('r4refpe26100' if pe_alternate else 'r4ref26100')
    if canonical:
        check(not pe_alternate and not edition_cfg,'UTF-8 comparison is against original PE')
        label='r4refutf26100'
    if recovery:
        check(canonical,'WinRE requires canonical answer')
        label='r4refre26100'
    check(not edition_cfg or pe_alternate,'EI comparison is against the second control')
    record=ROOT/'evidence/media'/label
    dest=qa_scratch('8refa').parents[1]/'controls'/label
    media=dest/'source'
    original=ROOT.parent/'26100c/26100.1.240331-1435.GE_RELEASE_CLIENTMULTI_X64FRE_ZH-CN'
    check(original.is_dir() and not original.is_symlink() and not dest.exists() and not record.exists(),'reference already exists')
    record.mkdir(parents=True)
    media.mkdir(parents=True)
    shutil.copyfile(__file__,record/'client_reference.py')
    invoke(record,'info',[WIM,'info',original/'sources/install.wim','3'])
    txt=(record/'info.log').read_bytes().decode('mbcs','replace')
    for key,val in [('Edition ID','IoTEnterprise'),('Architecture','x86_64'),('Default Language','zh-CN'),('Build','26100'),('Service Pack Build','1')]:
        check(any(row.startswith(key+':') and row.split(':',1)[1].strip()==val for row in txt.splitlines()),'reference identity '+key)
    files={}
    print(now(),'copying client setup',flush=True)
    base=dest.parent/'r4ref26100/source' if pe_alternate or canonical else original
    if pe_alternate:
        previous=read(ROOT/'evidence/media/r4ref26100/source.json')
        from_pe=ROOT/'images/old26100/sources/boot.wim'
        verified=read(ROOT/'evidence/media/r4c26100/candidate.json')['readback']['sources\\boot.wim']
        check(digest(from_pe)==verified,'wrong PE control')
        invoke(record,'alternate_pe_info',[WIM,'info',from_pe,'2'])
    for path in sorted(base.rglob('*')):
        rel=path.relative_to(base)
        if rel.parts[0]=='__chunk_data':continue
        if (pe_alternate or canonical) and rel.as_posix()=='autounattend.xml':continue
        check(path.resolve().is_relative_to(base) and not path.is_symlink(),'unexpected setup link')
        if path.is_dir():continue
        if pe_alternate and rel.as_posix()=='sources/boot.wim':path=from_pe
        files[rel.as_posix()]=copy_checked(path,media/rel)
    if pe_alternate:
        check(files.keys()==previous.keys() and [n for n in files if files[n]!=previous[n]]==['sources/boot.wim'],'unexpected change to control')
    if edition_cfg:
        ei=ROOT/'images/old26100/sources/ei.cfg'
        check(ei.read_text('utf-8-sig').split()==['[EditionID]','IoTEnterprise','[Channel]','OEM','[VL]','0'],'unexpected edition configuration')
        files['sources/ei.cfg']=copy_checked(ei,media/'sources/ei.cfg')
    check(not any(s.casefold() in ('autounattend.xml','sources/unattend.xml','sources/pid.txt') for s in files),'unexpected customization')
    baseline=WORK/'media/r4c26100/config/autounattend.xml'
    check(digest(baseline)==read(ROOT/'evidence/media/r4c26100/candidate.json')['readback']['autounattend.xml'],'modified setup template')
    xml=ET.parse(baseline)
    root=xml.getroot()
    for node in list(root):
        if node.get('pass') not in ('windowsPE','oobeSystem'):root.remove(node)
    value=list(root.iter(tag('Value')))
    check(len(value)==1 and value[0].text=='1' and not list(root.iter(tag('Path'))),'setup template changed')
    value[0].text='3'
    ET.indent(xml,space='  ')
    xml.write(media/'autounattend.xml',encoding='utf-8' if canonical else 'utf8',xml_declaration=True)
    if canonical:
        check(files==read(ROOT/'evidence/media/r4ref26100/source.json'),'control differs')
        check((media/'autounattend.xml').read_bytes()==(base/'autounattend.xml').read_bytes().replace(b"encoding='utf8'",b"encoding='utf-8'",1),'more than declaration changed')
    if recovery:
        add_recovery(record,dest,media,files)
    dump(record/'source.json',files)
    validate_answer(media/'autounattend.xml')
    shutil.copyfile(media/'autounattend.xml',record/'setup.xml')
    iso=dest/'Control_26100_Index3.iso'
    print(now(),'building isolated control',flush=True)
    invoke(record,'verify',[WIM,'verify',media/'sources/install.wim'])
    invoke(record,'oscdimg',[OSCDIMG,'-m','-o','-u2','-udfver102','-lCTRL_26100',
        f'-bootdata:2#p0,e,b{media/"boot/etfsboot.com"}#pEF,e,b{media/"efi/microsoft/boot/efisys.bin"}',media,iso])
    output={}
    for rel in ('sources/install.wim','sources/boot.wim','autounattend.xml'):
        with sp.Popen([SEVEN,'x',iso,rel.replace('/','\\'),'-so','-bb0','-bsp0'],stdout=sp.PIPE,stderr=sp.PIPE,creationflags=CREATE) as p:
            h=hashlib.file_digest(p.stdout,'sha256').hexdigest()
            err=p.stderr.read()
            check(p.wait()==0,'cannot verify control ISO '+str(err[:120]))
        check(h==digest(media/rel),'control readback mismatch')
        output[rel.replace('/','\\')]=h
    res=dict(tag=label,version='26100',edition='IoTEnterprise',image_index=3,iso=str(iso),iso_bytes=iso.stat().st_size,
        iso_sha256=digest(iso),image_sha256=files['sources/install.wim']['sha256'],programs=[],readback=output,
        source=str(original),mastered=now(),setup_pe=str(from_pe) if pe_alternate else 'unmodified',edition_cfg=edition_cfg,
        recovery=recovery,purpose='对照机。使用现有 UUP 转换的客户端映像，未验证其等同微软原版公开 ISO。'+('仅在索引 3 补入同构建 WinRE。' if recovery else ''))
    dump(record/'candidate.json',res)
    dump(dest/'candidate.json',res)
    print(now(),res['iso_sha256'],flush=True)
if __name__=='__main__':prepare('--alternate-pe' in sys.argv,'--edition-cfg' in sys.argv,'--canonical' in sys.argv,'--winre' in sys.argv)
