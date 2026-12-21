"""S2C Scheme B: build on a single .1001 client export, preserving Windows binaries.
All inputs are immutable. Only private, pre-checked NTFS staging hives are writable.
"""
import argparse,re,sys,shutil,hashlib,zipfile
from pathlib import Path
from pack import (ROOT,WORK,MEDIA_ROOT,WIM,disc_path,check,digest,invoke,read,dump,now,
    filepaths,attributes,write_batch,add_binary,master,Hive,validate_answer)
from native_media import PROOF,new_tree,copy_client,answer,digest_wire
from native_setup import check_ver
import argus_product

VERSION='29716'
EDITION='IoTEnterprise'
SHELL_KEY=r'Microsoft\Windows NT\CurrentVersion\Winlogon'
SHELL=r'C:\Windows\Arke.exe'
SOFTWARE='/Windows/System32/config/SOFTWARE'
TM='/Windows/System32/Taskmgr.exe'
EX='/Windows/explorer.exe'
MAPPER={'/Windows/Arke.exe':('29716-arke.exe','29716.json',EX),
        '/Windows/System32/rex-ext-host.exe':('29716-rex-ext-host.exe','29716-ext.json',TM),
        '/Windows/System32/Argus.exe':('argus.exe','argus.json',TM)}
def new_program(stage,exe,idx):
    # Only brand-new S2C paths. No modification to the original Windows file or its ACL.
    import win32security as sec,win32file as wf,pywintypes
    target=stage/('app-'+str(idx)+'.exe')
    check(stage.resolve()==stage and stage.is_relative_to(MEDIA_ROOT) and target.resolve()==target and not target.exists(),'not a new NTFS program')
    sd='O:BAG:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;0x1200a9;;;BU)(A;;0x1200a9;;;AC)(A;;0x1200a9;;;S-1-15-2-2)'
    sa=pywintypes.SECURITY_ATTRIBUTES()
    sa.SECURITY_DESCRIPTOR=sec.ConvertStringSecurityDescriptorToSecurityDescriptor(sd,1)
    h=wf.CreateFile(str(target),wf.GENERIC_WRITE,0,sa,wf.CREATE_NEW,wf.FILE_ATTRIBUTE_NORMAL,None)
    try:
        with exe.open('rb') as src:
            for block in iter(lambda:src.read(1048576),b''):
                err,n=wf.WriteFile(h,block)
                check(not err and n==len(block),'short write')
        wf.FlushFileBuffers(h)
    finally:h.Close()
    actual=sec.ConvertSecurityDescriptorToStringSecurityDescriptor(sec.GetFileSecurity(str(target),7),1,7)
    check(actual==sd,'new program descriptor '+actual)
    return target,sd
def snapshot(record):
    sources=['tools/'+n+'.py' for n in ['native_pack','native_media','app_guard','native_setup','client_reference','offline_hive','configure_image','pack']]
    sources+=['install.py','src/power/q19_guard.py','tools/argus_product.py']
    sources+=[str(p.relative_to(ROOT)).replace('\\','/') for p in (ROOT/'src/power').glob('q19*.py') if p.name!='q19_guard.py']
    inputs={}
    with zipfile.ZipFile(record/'build-inputs.zip','x',zipfile.ZIP_DEFLATED) as z:
        for name in sorted(set(sources)):
            b=(ROOT/name).read_bytes()
            z.writestr(name,b)
            inputs[name]=hashlib.sha256(b).hexdigest()
    return inputs
def check_config(h,shell):
    ver=r'Microsoft\Windows NT\CurrentVersion'
    check(str(h.get(ver,'CurrentBuildNumber'))==VERSION and h.get(ver,'EditionID')==EDITION and h.get(ver,'UBR')==1001,'wrong client')
    check(h.get(ver,'BuildLabEx').lower()=='29716.1001.amd64fre.rs_prerelease.261118-1702','different branch')
    check(h.get(SHELL_KEY,'Shell','').casefold()==shell.casefold(),'unexpected shell '+str(h.get(SHELL_KEY,'Shell')))
    check(h.get(r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA')==1,'UAC baseline')
def product(tag,arke_log,compact,provisioned=False,argus_variant=None):
    check(re.fullmatch('r4[a-z][a-z0-9]{1,16}29716',tag) and not tag.startswith('r4ref'),'build tag')
    check(re.fullmatch(r'[0-9]{8}T[0-9]{6}Z-[a-z0-9]+',arke_log),'Arke ID')
    arke=ROOT/'evidence/arke'/arke_log
    argus,argus_meta=argus_product.collect(VERSION,argus_variant)
    sources={}
    for dest,(binname,info,template) in MAPPER.items():
        root=argus if binname=='argus.exe' else arke
        details=read(root/info)
        check(details['build']==VERSION and details['pe_version']=='10.0.29716.1001'
              and details['sha256']==digest(root/binname) and details['dependent_load_flags']=='0x800','invalid or mismatched product executable '+dest)
        sources[dest]=(root/binname,root/info,template)
    check(read(arke/'29716.json')['source_digest']==read(arke/'29716-ext.json')['source_digest'],'mismatched shell build')
    folder=MEDIA_ROOT/tag
    folder.mkdir(exist_ok=False,parents=True)
    disc=disc_path(folder)
    record,pe=new_tree(tag,disc)
    inputs=snapshot(record)
    im,meta=copy_client(record,pe,disc,EDITION,provisioned=provisioned)
    answer(disc,record,compact)
    print(now(),tag,'installing approved files on private copy',flush=True)
    current=filepaths(im)
    before={p.casefold() for p in current}
    check(len(before)==len(current) and not any(p.casefold() in before for p in sources),'colliding names')
    preserve=[EX,TM,'/Windows/System32/control.exe','/Windows/System32/userinit.exe','/Windows/System32/config/SYSTEM']
    protected={p:dict(sha256=digest_wire(im,p),**attributes(im,p)) for p in preserve}
    dump(record/'native_originals.json',protected)
    expectation={SOFTWARE:attributes(im,SOFTWARE)}
    pending={}
    programs=[]
    stage=folder/'ntfs'
    stage.mkdir()
    invoke(record,'hive_copy',[WIM,'extract',im,'1',SOFTWARE,'--dest-dir='+str(stage),'--strict-acls','--no-attributes'])
    hive=stage/'SOFTWARE'
    h0=digest(hive)
    with Hive(hive) as h:
        check_config(h,'explorer.exe')
        h.set(SHELL_KEY,'Shell',SHELL)
        h.export(stage/'client.hive')
        changes=list(h.ops)
    check(len(changes)==1,'extra hive changes')
    shutil.copyfile(stage/'client.hive',hive)
    with Hive(hive) as h:check_config(h,SHELL)
    dump(record/'registry.json',dict(SOFTWARE=dict(original=h0,after=digest(hive),edits=changes)))
    pending[SOFTWARE]=str(hive)
    for idx,(dest,(exe,info,template)) in enumerate(sources.items()):
        program=add_binary(pending,record,stage,dest,exe,info)
        programs.append(program)
        f,sd=new_program(stage,exe,idx)
        check(digest(f)==program['sha256'],'staging mismatch')
        pending[dest]=str(f)
        expectation[dest]={'Security Descriptor':sd,'template':'S2C user-readable executable'}
    dump(record/'descriptor_expectations.json',expectation)
    dump(record/'remove.json',[])
    check(any(p['path']=='/Windows/System32/Argus.exe' and p['sha256']==argus_meta['executable'] for p in programs),'staged Argus')
    dump(record/'programs.json',programs)
    commands=[]
    identity={}
    for dest,local in pending.items():
        f=Path(local)
        check(f.resolve()==f and stage in f.parents and dest in (SOFTWARE,*MAPPER),'unexpected insertion')
        commands.append(f'add --strict-acls "{f}" "{dest}"')
        identity[dest]=dict(sha256=digest(f),bytes=f.stat().st_size,options='--strict-acls')
    dump(record/'inserted.json',identity)
    invoke(record,'update',[WIM,'update',im,'1','--rebuild','--threads=3'],write_batch(record,commands))
    invoke(record,'verify',[WIM,'verify',im])
    check_ver(im,1)
    after=filepaths(im)
    (record/'wim_paths.txt').write_text('\n'.join(after)+'\n',encoding='utf8')
    check({p.casefold() for p in after}==before|{p.casefold() for p in MAPPER} and len(after)==len(current)+3,'unexpected path changes')
    for p,baseline in protected.items():
        check(digest_wire(im,p)==baseline['sha256'] and attributes(im,p).get('Security Descriptor')==baseline.get('Security Descriptor'),'original modified '+p)
    sd={p:attributes(im,p) for p in expectation}
    dump(record/'attributes_after.json',sd)
    for dest,item in identity.items():
        check(digest_wire(im,dest)==item['sha256'] and sd[dest].get('Security Descriptor')==expectation[dest]['Security Descriptor'],'file or descriptor readback '+dest)
    validate_answer(disc/'autounattend.xml')
    guard=ROOT/'src/power/q19_guard.py'
    contract=PROOF/'client_iot_contract.json'
    invoke(record,'contract',[sys.executable,'-B',guard,'--contract',contract,'--wim',im,'--scratch',folder/'compare'])
    observation=read(folder/'compare/comparison.json')
    dump(record/'comparison.json',observation)
    sha=digest(im)
    reference=meta.get('component_reference',meta['sha256'])
    check(observation['static_match'] and observation['candidate_sha256'].lower()==sha and observation['source_sha256'].lower()==reference,'CBS and component comparison failed')
    if provisioned:
        from app_guard import manifests
        meta['app_manifest_hash']=manifests(im,record,folder)
    result=dict(tag=tag,version=VERSION,created=now(),source=meta['sha256'],image_sha256=sha,
        image_size=im.stat().st_size,packer=inputs['tools/native_pack.py'],inputs=inputs,mgmt=None,programs=programs,
        arke_log=arke_log,compact=compact,recovery_log=None,injected=len(identity),removed=0,paths=len(after),
        edition=EDITION,material=meta,contract=digest(contract),status='未验证',argus=argus_meta,
        scope='客户端导出诊断候选，预配应用差异另计。未通过零精简及容量验收。')
    if provisioned:
        result['scope']='含 50 个同构建 Professional 配置的预配应用和 8 个框架的 IoT 客户端。需另验安装、运行和功能覆盖。'
    dump(record/'image.json',result)
    master(tag,VERSION,folder,record,result)
if __name__=='__main__':
    p=argparse.ArgumentParser()
    p.add_argument('tag')
    p.add_argument('arke')
    p.add_argument('--argus')
    p.add_argument('--compact',action='store_true')
    p.add_argument('--provisioned',action='store_true')
    a=p.parse_args()
    product(a.tag,a.arke,a.compact,a.provisioned,a.argus)
