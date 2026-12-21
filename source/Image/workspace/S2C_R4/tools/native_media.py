"""Construct a clean reference from a verified, single-index .1001 client.
Product builds reuse only the checked PE tree and client input, before edits.
"""
import sys,shutil,re,hashlib,subprocess as sp,xml.etree.ElementTree as ET
from pathlib import Path
from pack import ROOT,WORK,WIM,CREATE,SEVEN,OSCDIMG,dump,read,now,check,digest,invoke,write_batch,validate_answer
from configure_image import tag
from native_setup import CD,EXPECTED,TOOL,check_ver,safe_path
from client_reference import copy_checked

PROOF=ROOT/'evidence/power/q19'
SEED='pe29716a'
REFERENCE=CD.parent/'controls'
def new_tree(name,dest):
    record=ROOT/'evidence/media'/name
    check(not record.exists() and not dest.exists() and dest.resolve()==dest,'stage already in use')
    record.mkdir(parents=True)
    dest.mkdir(parents=True)
    shutil.copyfile(__file__,record/'native_media.py')
    pe=read(ROOT/'evidence/media'/SEED/'setup.json')
    root=CD/SEED/'disc'
    check(digest(WIM)==TOOL and pe['original']==EXPECTED and pe['build']=='10.0.29716.1001','wrong PE family')
    check(root==Path(pe['disc']) and root.resolve()==root and len(pe['files'])>900,'unexpected media')
    for rel,sha in pe['files'].items():
        src=safe_path(root,rel)
        check(src.is_file() and not src.is_symlink(),'invalid layout')
        check(copy_checked(src,safe_path(dest,rel))['sha256']==sha,'modified PE file '+rel)
    check(not any((dest/s).exists() for s in ('autounattend.xml','sources/install.wim','sources/ei.cfg','sources/pid.txt','sources/unattend.xml')),'unplanned setup option')
    return record,pe

def select(edition):
    code={'Professional':'pro','IoTEnterprise':'client_iot'}[edition]
    gate=read(PROOF/('gate_'+code+'.json'))
    source=Path(gate['image'])
    identity=gate['identity']
    check(not gate['identity_mismatch'] and identity['CurrentBuildNumber']=='29716' and identity['UBR']==1001,'build mismatch')
    check(identity['BuildLabEx'].lower()=='29716.1001.amd64fre.rs_prerelease.261118-1702','different branch')
    check(identity['EditionID']==edition and identity['InstallationType']=='Client','wrong SKU')
    check(gate['index']==1 and gate['catalog_total']>0 and gate['wimlib_sha256'].lower()==TOOL,'client audit not complete')
    expected=gate['sha256'].lower()
    check(len(expected)==64 and source.is_file() and source.resolve()==source,'WIM source path')
    if edition=='Professional':check(expected=='5d136d2b7fecdb6223f6e4144206cee4914fc3234e61ce93a5a727d746c18187','wrong Pro conversion')
    if edition=='IoTEnterprise':check(expected=='1fea764909baadaf149a0f8e392331101638d33225f83b0c1a90e490788128ac','unrecognized Client IoT export')
    return source,expected,identity

def copy_client(record,pe,disc,edition,*,provisioned=False):
    original,base,identity=select(edition)
    profile=None
    if provisioned:
        from app_guard import approved
        check(edition=='IoTEnterprise','app profile tested on only one edition')
        original,base,profile=approved(base)
    im=disc/'sources/install.wim'
    print(now(),edition,'staging',original,flush=True)
    entry=copy_checked(original,im)
    check(entry['sha256']==base,'changed client input')
    invoke(record,'before',[WIM,'info',im])
    txt=(record/'before.log').read_text('mbcs','replace')
    check(re.search(r'(?m)^Image Count:\s*1\s*$',txt),'single-index image required')
    s=check_ver(im,1)
    check(re.search(r'(?m)^Edition ID:\s*'+edition+r'\s*$',s),'image identity differs from registry')
    if edition=='IoTEnterprise':
        invoke(record,'setup_identity',[WIM,'info',im,'1','--image-property=FLAGS=IoTEnterprise',
            '--image-property=DISPLAYNAME=Windows 11 IoT Enterprise',
            '--image-property=DISPLAYDESCRIPTION=Windows 11 IoT Enterprise'])
        xml=ET.fromstring(sp.check_output([WIM,'info',im,'--xml'],creationflags=CREATE))
        check(xml.findtext('./IMAGE/FLAGS')==edition and xml.findtext('./IMAGE/WINDOWS/EDITIONID')==edition,'incorrect flags')
    r=Path(pe['winre'])
    check(r==ROOT/'images/power'/pe['layout_source']/'winre.wim' and digest(r)==pe['winre_sha256'],'invalid WinRE')
    rel='/Windows/System32/Recovery/winre.wim'
    listing=sp.check_output([WIM,'dir',im,'1','--path=/Windows/System32/Recovery'],creationflags=CREATE)
    check(b'\\winre.wim' not in listing.lower(),'unplanned WinRE replacement')
    invoke(record,'add_winre',[WIM,'update',im,'1','--no-acls','--threads=3'],write_batch(record,[f'add "{r}" "{rel}"']))
    check(digest_wire(im,rel)==pe['winre_sha256'],'WinRE readback')
    meta=dict(original=str(original),sha256=base,bytes=entry['bytes'],identity=identity,winre=pe['winre_sha256'],boot=pe['boot_sha256'])
    if profile is not None:meta.update(profile)
    dump(record/'provenance.json',meta)
    return im,meta

def digest_wire(im,rel):
    with sp.Popen([WIM,'extract',im,'1',rel,'--to-stdout'],stdout=sp.PIPE,stderr=sp.PIPE,creationflags=CREATE) as wire:
        h=hashlib.file_digest(wire.stdout,'sha256').hexdigest()
        err=wire.stderr.read()
        check(wire.wait()==0,'image readback '+str(err[:250]))
        return h

def answer(disc,record,compact):
    # XML settings are independent of the PE and install image. No system file is reused from 26100.
    src=ROOT/'evidence/media/r4refre26100'
    check(digest(src/'setup.xml')==read(src/'candidate.json')['readback']['autounattend.xml'],'answer sheet changed')
    xml=ET.parse(src/'setup.xml')
    root=xml.getroot()
    check(set(x.get('pass') for x in root)=={'windowsPE','oobeSystem'},'unplanned pass')
    check(not list(root.iter(tag('Path'))) and not list(root.iter(tag('RunSynchronous'))),'unplanned command')
    values=list(root.iter(tag('Value')))
    check(len(values)==1 and values[0].text=='3','unexpected image selection')
    values[0].text='1'
    if compact:
        node=list(root.iter(tag('OSImage')))[0]
        ET.SubElement(node,tag('Compact')).text='true'
    ET.indent(xml,space='  ')
    xml.write(disc/'autounattend.xml',encoding='utf-8',xml_declaration=True)
    validate_answer(disc/'autounattend.xml')
    shutil.copyfile(disc/'autounattend.xml',record/'setup.xml')

def reference(edition,name,compact=False):
    check(re.fullmatch('r4ref[a-z0-9]+29716',name),'invalid reference name')
    dest=REFERENCE/name
    disc=dest/'source'
    record,pe=new_tree(name,disc)
    im,meta=copy_client(record,pe,disc,edition)
    answer(disc,record,compact)
    image=digest(im)
    check(image!=meta['sha256'],'missing recovery image')
    iso=dest/('Control_29716_'+edition+'.iso')
    invoke(record,'verify',[WIM,'verify',im])
    invoke(record,'oscdimg',[OSCDIMG,'-m','-o','-u2','-udfver102','-lCTRL_29716',
        f'-bootdata:2#p0,e,b{disc/"boot/etfsboot.com"}#pEF,e,b{disc/"efi/microsoft/boot/efisys.bin"}',disc,iso])
    matches={}
    for rel,want in [('sources/install.wim',image),('sources/boot.wim',meta['boot']),('autounattend.xml',digest(record/'setup.xml'))]:
        key=rel.replace('/','\\')
        with sp.Popen([SEVEN,'x',iso,key,'-so','-bb0','-bsp0'],stdout=sp.PIPE,stderr=sp.PIPE,creationflags=CREATE) as p:
            actual=hashlib.file_digest(p.stdout,'sha256').hexdigest()
            err=p.stderr.read()
            check(p.wait()==0 and actual==want,'media readback '+rel+' '+str(err[:130]))
            matches[key]=actual
    res=dict(tag=name,version='29716',edition=edition,image_index=1,iso=str(iso),iso_bytes=iso.stat().st_size,
        iso_sha256=digest(iso),image_sha256=image,programs=[],readback=matches,source=meta['original'],mastered=now(),
        compact=compact,setup_pe=SEED,recovery=True,purpose='UUP 客户端技术对照。保留 Windows 桌面、任务管理器与系统原生管理界面，不作为 S2C 产品。')
    dump(dest/'candidate.json',res)
    dump(record/'candidate.json',res)
    print(now(),res['iso_sha256'],flush=True)
if __name__=='__main__':
    import argparse
    ap=argparse.ArgumentParser()
    ap.add_argument('edition',choices=['Professional','IoTEnterprise'])
    ap.add_argument('name')
    ap.add_argument('--compact',action='store_true')
    a=ap.parse_args()
    reference(a.edition,a.name,a.compact)
