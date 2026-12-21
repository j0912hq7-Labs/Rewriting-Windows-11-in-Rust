"""Non-destructive S2C R4 candidate image builder. Native NTFS staging, WIM and UDF.

Run tools/stage_inputs.py first. All existing media are read only. No drive is mounted, no
disk is partitioned, no user credentials are embedded and no original image is overwritten.
"""
from pathlib import Path
import argparse,json,re,os,shutil,hashlib,subprocess as sp,datetime as dt,sys
from configure_image import stage_configuration,excluded_files,validate_answer,check
from offline_hive import digest,Hive
ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'evidence/baseline'
WORK=Path(os.environ.get('S2C_R4_WORK','C:/_s2c_clean_work/R4')).resolve()
MEDIA_ROOT=WORK/'media'
def disc_path(folder):
    # Metadata and hives must stay on NTFS for strict ACL extraction. Only
    # complete file streams in the UDF source tree can reside on exFAT.
    alt=os.environ.get('S2C_R4_DISC')
    root=Path(alt).resolve()/folder.name if alt else folder
    check(root==root.resolve() and not (root/'disc').is_symlink(),'unexpected disc location')
    return root/'disc'
WIM=Path(os.environ.get('WIMLIB_IMAGEX',ROOT.parent/'26100c/bin/wimlib-imagex.exe'))
OSCDIMG=Path(os.environ.get('OSCDIMG',ROOT.parent/'Toolkit_v12.4/Bin/x64/oscdimg.exe'))
SEVEN=Path(os.environ.get('SEVENZIP','D:/7z/7-Zip/7z.exe'))
CREATE=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS
SCRIPTS={n:(ROOT/n).read_bytes() for n in ('tools/configure_image.py','tools/offline_hive.py','tools/pack.py','install.py')}
IDENTITY={n:hashlib.sha256(body).hexdigest() for n,body in SCRIPTS.items()}
def snapshot(record,phase='build-inputs'):
    import zipfile
    target=record/(phase+'.zip')
    if not target.exists():
        with zipfile.ZipFile(target,'x',zipfile.ZIP_DEFLATED) as src:
            for n,b in SCRIPTS.items():src.writestr(n,b)
    with zipfile.ZipFile(target) as src:
        check(all(SCRIPTS[n]==src.read(n) for n in SCRIPTS),'mismatched build script snapshot')
def now():return dt.datetime.now(dt.timezone.utc).isoformat()
def dump(path,obj):path.write_text(json.dumps(obj,ensure_ascii=False,indent=2)+'\n',encoding='utf8')
def read(path):return json.loads(path.read_text(encoding='utf-8-sig'))
def dumpstep(record,name,**kwargs):
    with (record/'commands.jsonl').open('a',encoding='utf8') as f:
        print(json.dumps(dict(utc=now(),step=name,**kwargs),ensure_ascii=False),file=f)
def invoke(record,key,cmd,stdin=None):
    cmd=list(map(str,cmd))
    dumpstep(record,key,command=cmd)
    with (record/(key+'.log')).open('wb') as log:
        result=sp.run(cmd,input=stdin,stdout=log,stderr=sp.STDOUT,creationflags=CREATE)
    dumpstep(record,key,exit=result.returncode)
    check(result.returncode==0,'failed '+key+' at '+str(record))
def sha_bytes(data):return hashlib.sha256(data).hexdigest()
def write_batch(record,commands):
    for line in commands:
        check('\r' not in line and '\n' not in line and '\x00' not in line,'bad path in WIM directive')
    text='\r\n'.join(commands)+'\r\n'
    # wimlib-imagex for Windows reads redirected update commands in the local ANSI codepage.
    # Localized shortcut names must survive without any lossy path conversion.
    b=text.encode('mbcs',errors='strict')
    check(b.decode('mbcs')==text,'non-roundtripping WIM command input')
    (record/'changes.wim.txt').write_bytes(b)
    return b
def filepaths(im):
    raw=sp.check_output([WIM,'dir',im,'1'],creationflags=CREATE)
    return [line.strip().replace('\\','/') for line in raw.decode('mbcs',errors='replace').splitlines() if line.startswith('\\')]
def attributes(im,dest):
    text=sp.check_output([WIM,'dir',im,'1','--path='+dest,'--detailed','--one-file-only'],creationflags=CREATE)
    attrs={}
    for line in text.decode('mbcs',errors='replace').splitlines():
        if '=' in line:
            key,val=line.split('=',1)
            if key.strip() in ('Security Descriptor','Uncompressed size','Link Count','Hash'):attrs[key.strip()]=val.strip()
    return attrs
def fresh_setup(v,record):
    old=ROOT/'images'/('old'+v)
    orig=read(BASE/('media'+v+'.json'))
    ext='esd' if v=='26100' else 'wim'
    path=old/'sources'/('install.'+ext)
    actual=digest(path)
    check(actual==orig['files']['sources\\install.'+ext]['sha256'],'legacy image changed')
    inputs=WORK/'inputs'/v
    inputs.mkdir(exist_ok=True,parents=True)
    patterns=['/Windows/System32/config/SOFTWARE','/Windows/System32/config/SYSTEM','/Windows/System32/s2c*.cmd',
        '/Users/Default/NTUSER.DAT','/Windows/Panther/unattend.xml','/ProgramData/S2C/FeatureVault/ledger.json']
    invoke(record,'extract_config',[WIM,'extract',path,1,*patterns,'--dest-dir='+str(inputs),'--preserve-dir-structure','--no-acls','--no-attributes','--nullglob'])
    if v=='26100':
        # Export every live stream. This is an intermediate non-solid WIM, never part of the ISO.
        expanded=inputs/'old_non_solid.wim'
        hashref=BASE/'expanded26100.json'
        if not expanded.exists():
            invoke(record,'expand_base',[WIM,'export',path,'1',expanded,'--compress=LZX:20','--threads=3','--recompress','--check'])
            dump(hashref,dict(Hash=digest(expanded),Path=str(expanded),esd=actual))
        check(expanded.is_file() and hashref.is_file() and digest(expanded)==read(hashref)['Hash'].lower(),'expanded WIM changed')
        check(read(hashref).get('esd',actual)==actual,'expanded WIM input mismatch')
        path=expanded
    return old,orig,inputs,path

def copy_media(v,old,orig,media):
    media.mkdir(parents=True,exist_ok=False)
    copied=0
    for rel,data in orig['files'].items():
        if rel.lower() in ('sources\\install.wim','sources\\install.esd','autounattend.xml'):continue
        s=old/rel
        check(s.resolve().is_relative_to(old.resolve()) and not s.is_symlink(),'unexpected media path')
        f=media/rel
        f.parent.mkdir(exist_ok=True,parents=True)
        shutil.copyfile(s,f)
        check(f.stat().st_size==data['size'] and digest(f)==data['sha256'],'copy failed: '+rel)
        copied+=1
    return copied

def cbs_sample(acl,record,scenario='q17'):
    # This metadata is from the OS base that already owns NetFx3-Server-OC in this
    # 26100 S2C build. It is a controlled experiment, never a generic substitute SKU.
    source,expected={'q17':('core/q17-cbs/q17metab',103),'q20':('core/q20-cbs/q20metaa',86),'q20all':('vmp/all',221)}[scenario]
    ref=read(ROOT/'evidence'/source/'audit.json')
    check(ref['build']=='10.0.26100.1' and ref['sku']=='ServerDatacenter' and ref['lang']=='zh-CN' and len(ref['candidates'])==expected,'bad CBS reference')
    if scenario=='q20all':
        audit=read(ROOT/'evidence/7/vmpb/vmpb-map.json')
        comparison={x['name']:x['sha256'] for x in audit['entries']}
        check(audit['previous']==86 and audit['add']==135 and len(comparison)==expected,'wrong metadata experiment')
        check(all(comparison.get(Path(x['path']).name)==x['sha256'] for x in ref['candidates']),'VMP comparison changed')
        check(sum(x['bytes'] for x in ref['candidates'])==199519,'VMP metadata extent')
        dump(record/'vmp_identity_check.json',audit)
    paths=[entry['path'].replace('\\','/') for entry in ref['candidates']]
    for path in paths:check(re.fullmatch('/Windows/WinSxS/Manifests/[a-zA-Z0-9._~-]+[.]manifest',path),'not a component manifest')
    invoke(record,scenario+'_metadata_extract',[WIM,'extract',ref['source'],ref['index'],*paths,'--dest-dir='+str(acl),'--strict-acls','--no-attributes'])
    result={}
    for entry,path in zip(ref['candidates'],paths):
        f=acl/Path(path).name
        check(digest(f)==entry['sha256'].lower(),'mismatched CBS source '+path)
        result[path]=f
    dump(record/(scenario+'_metadata.json'),ref)
    return result

def vmp_diagnostics(acl,record):
    # Only metadata present in both client & package-owner images and in the
    # pinned 26100.1 CAB, explicitly reported missing by CSI on the test machine.
    evidence=ROOT/'evidence/4/labd/service_16732'
    table=read(evidence/'csi_map.json')
    check(table['iso']==read(ROOT/'evidence/media/r4d26100/candidate.json')['iso_sha256']
          and table['source_log_sha']==digest(evidence/'CBS.log'),'inconsistent CSI sample')
    check(table['cab']=='0b68c5e61ce1655fc7d6594d02b664bc83bdad249d4f725ff24899b3dadff749','wrong VMP package')
    missing=[item for item in table['not_in_candidate'] if item['found_by_csi'] and item['owner'] and item['client']]
    check(len(missing)==16 and sum('dual_' in item['path'] for item in missing)==9,'unexpected CSI set')
    expected={Path(x['path']).name:x['sha256'] for x in missing}
    for name in expected:
        check(re.fullmatch(r'amd64_[a-z0-9._~-]+_31bf3856ad364e35_10\.0\.26100\.1_none_[0-9a-f]{16}\.manifest',name),'unexpected CSI metadata')
    drivers=read(ROOT/'evidence/core/q20-cbs/q20driversa/driver-audit.json')['drivers']
    check(len(drivers)==8 and all(s['type']=='dualModeDriver' and len(s['cabManifests'])==1 and
          expected.get(Path(s['cabManifests'][0]['path']).name)==s['cabManifests'][0]['sha256'] for s in drivers),'driver closure')
    client=read(ROOT/'evidence/media/r4ref26100/candidate.json')
    wim=Path(client['iso']).parent/'source/sources/install.wim'
    check(table['client']==client['image_sha256'] and digest(wim)==table['client'],'client baseline changed')
    names=['/Windows/WinSxS/Manifests/'+key for key in sorted(expected)]
    invoke(record,'csi_client',[WIM,'extract',wim,'3',*names,'--dest-dir='+str(acl),'--strict-acls','--no-attributes'])
    ref=read(ROOT/'evidence/vmp/all/audit.json')
    invoke(record,'csi_owner',[WIM,'extract',ref['source'],'1',*names,'--dest-dir='+str(acl/'owner'),'--no-acls','--no-attributes'])
    for name,sha in expected.items():
        check(digest(acl/name)==digest(acl/'owner'/name)==sha,'CBS metadata identity conflict '+name)
    dump(record/'csi_provenance.json',dict(parent=table['iso'],client=client['image_sha256'],cab=table['cab'],
         source_log_sha=table['source_log_sha'],manifests=expected,drivers=drivers))
    return {key:acl/Path(key).name for key in names}

STACK='amd64_microsoft-windows-s..-installers-onecore_31bf3856ad364e35_10.0.26100.1_none_e8b018f40df304c9'
STACK_DIR='/Windows/WinSxS/'+STACK
MOF='amd64_microsoft-windows-s..ck-mof-onecoreadmin_31bf3856ad364e35_10.0.26100.1_none_16b591ba97a26d05'
def installer_stack(acl,record,known,mof=False):
    """Use the original installer component for the network AI. No optional packages."""
    cause=ROOT/'evidence/7/labtestallui/service_14992'
    events=(cause/'CBS.log').read_text('utf-8-sig')
    check('Found corrupt manifest Microsoft-Windows-ServicingStack-Installers-OneCore, version 10.0.26100.1' in events
          and 'Installer: Network Drivers' in events and 'ERROR_MOD_NOT_FOUND' in events,'missing CBS evidence')
    manifest='/Windows/WinSxS/Manifests/'+STACK+'.manifest'
    check(STACK_DIR.lower() not in known and manifest.lower() not in known,'unexpected preexisting installer')
    client=read(ROOT/'evidence/media/r4ref26100/candidate.json')
    source=Path(client['iso']).parent/'source/sources/install.wim'
    parent=read(ROOT/'evidence/vmp/all/audit.json')
    check(parent['build']=='10.0.26100.1' and parent['sku']=='ServerDatacenter' and parent['index']==1 and
          digest(source)==client['image_sha256'],'unexpected source')
    own=Path(parent['source'])
    acl.mkdir(exist_ok=False)
    keys=[STACK]
    proof={'network':digest(cause/'CBS.log')}
    if mof:
        trace=ROOT/'evidence/4/labh/service_13344/installer_trace.log'
        text=trace.read_text('utf8')
        check('Found corrupt manifest Microsoft-Windows-ServicingStack-Mof-onecoreadmin, version 10.0.26100.1' in text
              and 'Installer: Mof' in text and '\\mofinstall.dll' in text,'missing WMI installer evidence')
        keys.append(MOF)
        proof['mof']=digest(trace)
    inputs=['/Windows/WinSxS/'+k for k in keys]+['/Windows/WinSxS/Manifests/'+k+'.manifest' for k in keys]
    check(not any(p.lower() in known for p in inputs),'unexpected preexisting installer')
    for profile,image,index in [('client',source,'3'),('owner',own,'1')]:
        invoke(record,'stack_'+profile,[WIM,'extract',image,index,*inputs,'--dest-dir='+str(acl/profile),'--strict-acls' if profile=='owner' else '--no-acls','--no-attributes'])
    owner=acl/'owner'
    inserted={}
    for key in keys:
        dlls=sorted((owner/key).iterdir())
        count,required=(20,'NetSetupAI.dll') if key==STACK else (9,'mofinstall.dll')
        check(len(dlls)==count and required in [p.name for p in dlls] and all(p.suffix.lower()=='.dll' and p.is_file() for p in dlls),'incomplete AI component')
        inserted['/Windows/WinSxS/Manifests/'+key+'.manifest']=owner/(key+'.manifest')
        inserted.update({'/Windows/WinSxS/'+key+'/'+p.name:p for p in dlls})
    hashes={}
    for dest,file in inserted.items():
        h=digest(file)
        check(dest.lower() not in known and h==digest(acl/'client'/file.relative_to(owner)),'conflicting network installer component '+dest)
        hashes[dest]=dict(sha256=h,bytes=file.stat().st_size)
    acl_check={p:attributes(own,p) for p in [*inputs[:len(keys)],*inserted]}
    check(all(e.get('Security Descriptor') for e in acl_check.values()),'incomplete ACL data')
    dump(record/'stack.json',dict(cbs=proof,keys=keys,owner=str(own),client=client['image_sha256'],payload=hashes,acl=acl_check))
    return inserted
def prepare(v,tag,lab,vmp=False):
    folder=MEDIA_ROOT/tag
    record=ROOT/'evidence/media'/tag
    check(not folder.exists() and not record.exists(),'new label required')
    record.mkdir(exist_ok=False,parents=True)
    snapshot(record)
    folder.mkdir(parents=True)
    print(now(),'preparing',v,tag,flush=True)
    old,orig,inputs,source=fresh_setup(v,record)
    cfg=folder/'config'
    changes=stage_configuration(v,inputs,cfg,old)
    dump(record/'registry.json',changes)
    media=disc_path(folder)
    count=copy_media(v,old,orig,media)
    shutil.copyfile(cfg/'autounattend.xml',media/'autounattend.xml')
    dst=media/'sources/install.wim'
    shutil.copyfile(source,dst)
    check(digest(dst)==digest(source),'private WIM clone failed')
    targets=filepaths(dst)
    remove=excluded_files(v,targets)
    if v=='26100':
        check(len([p for p in remove if p.lower().endswith(('.s2cpkg','.s2clang'))])==13,'unexpected baseline vault')
    else:check(not remove,'zero-trim product cannot use extreme removal rules')
    dump(record/'remove.json',remove)
    pub=folder/'protected';pub.mkdir()
    # Pre-extract security descriptors to NTFS before changing file contents.
    # Preserving only inherited rights would be wrong for the registry hives.
    replace=['/Windows/System32/config/SYSTEM','/Windows/System32/config/SOFTWARE','/Users/Default/NTUSER.DAT','/Windows/Panther/unattend.xml',
             '/Windows/System32/Taskmgr.exe','/Windows/System32/TaskmgrSvc.exe']
    if v=='26100':
        replace+=['/Windows/System32/'+n+'.exe' for n in ('s2c-control','s2c-featctl','s2c-settings')]
    known={p.lower():p for p in targets}
    replace+=[known['/windows/system32/'+p.name.lower()] for p in cfg.glob('*.cmd') if '/windows/system32/'+p.name.lower() in known]
    invoke(record,'security_sources',[WIM,'extract',dst,'1',*replace,'--dest-dir='+str(pub),'--strict-acls','--no-attributes'])
    pending={}
    for path in replace:
        f=cfg/Path(path).name
        if f.exists():
            shutil.copyfile(f,pub/f.name)
            pending[path]=str(pub/f.name)
    other={str(f.name):str(f) for f in cfg.glob('*.cmd') if not (pub/f.name).exists()}
    for n,p in other.items():pending['/Windows/System32/'+n]=p
    if lab or vmp:
        check(v=='26100' and '/windows/servicing/packages/microsoft-windows-netfx3-server-oc-package~31bf3856ad364e35~amd64~~10.0.26100.1.mum' in known,'metadata requires same 26100 server servicing owner')
        meta=folder/'metab';meta.mkdir()
        for scenario,selected in (('q17',lab),('q20all' if vmp in ('all','drivers','stack','mof') else 'q20',vmp)):
            if not selected:continue
            for p,f in cbs_sample(meta,record,scenario).items():
                check(p.lower() not in known and p not in pending,'existing manifest conflict')
                pending[p]=str(f)
        if vmp in ('drivers','stack','mof'):
            for p,f in vmp_diagnostics(meta,record).items():
                check(p.lower() not in known and p not in pending,'existing VMP driver conflict')
                pending[p]=str(f)
        if vmp in ('stack','mof'):
            for p,f in installer_stack(meta/'stack',record,known,vmp=='mof').items():
                check(p not in pending,'duplicate installer component')
                pending[p]=str(f)
    prior={path:attributes(dst,path) for path in replace}
    dump(record/'attributes_before.json',prior)
    provenance=dict(tag=tag,version=v,old_iso=orig['sha256'],old_image=digest(source),copied_files=count,remove_count=len(remove),
                    cbs_experiment=lab,vmp_experiment=vmp,prepared=now(),pending=pending,protect=replace,
                    script_hashes=IDENTITY)
    dump(record/'prepared.json',provenance)
    print(now(),tag,'prepared',len(pending),'pending changes,',len(remove),'removals',flush=True)
def add_binary(pending,record,protected,dest,source,meta=None):
    check(source.is_file(),str(source)+' is missing')
    if meta:
        info=read(meta)
        check(digest(source)==info['sha256'].lower(),'binary changed '+str(source))
    else:info={}
    name=Path(dest).name
    stage=protected/name
    if stage.is_file():shutil.copyfile(source,stage)
    else:stage=source
    pending[dest]=str(stage)
    return dict(path=dest,source=str(source.relative_to(ROOT)),sha256=digest(stage),metadata=info)

def routing(v,folder,record,pending,enable):
    if not enable:return
    from configure_image import check
    src=Path(pending['/Windows/System32/config/SOFTWARE'])
    staged=folder/'routes.hive'
    if staged.exists():
        proof=read(record/'folder_options_registry.json')
        check(proof['new']==digest(staged) and proof['original']==digest(folder/'config/SOFTWARE'),'stale routing cache')
        shutil.copyfile(staged,src)
        return
    with Hive(folder/'config/SOFTWARE') as sw:
        routing_key=r'CLSID\{6DFD7C5C-2451-11D3-A299-00C04F8EF6AF}\shell'
        for root in (r'Classes',r'Classes\Wow6432Node'):
            for verb in ('open','runas'):
                key=root+'\\'+routing_key+'\\'+verb+'\\command'
                old=sw.read(key,'')
                if old and 'options_rundll' in old['data'].lower():
                    sw.set(key,'',r'"%SystemRoot%\explorer.exe" --s2c-folder-options general',kind=2)
        check(any(r'\open\command' in item['key'] for item in sw.ops),'missing folder options routing')
        result=sw.export(staged)
    dump(record/'folder_options_registry.json',result)
    # Overwrite the contents of the original protected staging file, keeping its ACL.
    shutil.copyfile(staged,src)
def recovery_products(tag,stamp):
    """Bind the worker and its signed SDK loader to one recorded build.
    No runtime, bootstrap installer, MSIX payload, or downloaded repair package is staged.
    """
    check(re.fullmatch('[0-9]{8}T[0-9]{6}Z',stamp),'invalid recovery build')
    origin=ROOT/'evidence/recovery'/stamp
    build=read(origin/'build.json')
    check(len(build['commands'])==4 and all(t['exit']==0 for t in build['commands']),'incomplete recovery build')
    check(build['loader']['version']=='1.0.3800.47' and build['loader']['sha256']=='86545b66cdb0603bc26b626fb9ad610cb6e71f28d468f5ea66df23b03dda96d5','SDK id')
    dest=ROOT/'dist/snapshots'/tag/'recovery'
    dest.mkdir(parents=True,exist_ok=True)
    result=[]
    for path,expected in [('s2c-recovery.exe',build),('S2C/WebView2Loader.dll',build['loader'])]:
        name=Path(path).name
        src=origin/name
        out=dest/name
        check(src.stat().st_size==expected['bytes'] and digest(src)==expected['sha256'],'stale SDK/worker archive')
        if not out.exists():shutil.copyfile(src,out)
        check(digest(out)==expected['sha256'],'recovery snapshot mismatch')
        result.append(('/Windows/System32/'+path,out))
    return result

def protect_new_programs(pending,program,record,protected,original,inputs):
    """Use an existing read-only-for-users System32 executable as the DACL template.
    The staging filesystem must be NTFS. Never copy host security descriptors into an image.
    """
    source='/Windows/System32/s2c-featctl.exe'
    template=inputs[source]
    check(template.get('Security Descriptor') and ';;;BU)' in template['Security Descriptor'],'no security template')
    for i,item in enumerate(program):
        dest=item['path']
        if dest in inputs:continue
        p=protected/('new-'+str(i))
        p.mkdir(exist_ok=False)
        invoke(record,'new_acl_'+str(i),[WIM,'extract',original,'1',source,'--dest-dir='+str(p),'--strict-acls','--no-attributes'])
        f=p/Path(source).name
        shutil.copyfile(pending[dest],f)
        check(digest(f)==item['sha256'],'program changed in ACL staging')
        pending[dest]=str(f)
        inputs[dest]={'Security Descriptor':template['Security Descriptor'],'template':source}

def finish(v,tag,mgmt,options,arke_log=None,recovery_log=None):
    folder=MEDIA_ROOT/tag
    record=ROOT/'evidence/media'/tag
    prepared=read(record/'prepared.json')
    snapshot(record,'finish-inputs')
    for name in ('tools/configure_image.py','tools/offline_hive.py'):
        check(prepared['script_hashes'][name]==IDENTITY[name],'inconsistent image configuration')
    dumpstep(record,'finish_sources',prepare=prepared['script_hashes'],finish=IDENTITY)
    check(prepared['version']==v and prepared['tag']==tag,'wrong stage')
    check(not (record/'candidate.json').exists(),'tag already published')
    protected=folder/'protected'
    pending=prepared['pending']
    inputs=read(record/'attributes_before.json')
    original=disc_path(folder)/'sources/install.wim'
    check(digest(original)==prepared['old_image'],'already altered stage')
    extra=['/Windows/System32/rex-ext-host.exe']
    if v=='29716':extra.append('/Windows/explorer.exe')
    invoke(record,'shell_acl',[WIM,'extract',original,'1',*extra,'--dest-dir='+str(protected),'--strict-acls','--no-attributes'])
    inputs.update({path:attributes(original,path) for path in extra})
    dump(record/'attributes_before_complete.json',inputs)
    program=[]
    cli=ROOT/'dist/mgmt'/mgmt
    arke=ROOT/'dist/arke'/v
    if arke_log:
        check(re.fullmatch(r'[0-9]{8}T[0-9]{6}Z-[a-z0-9]+',arke_log),'invalid shell build log')
        arke=ROOT/'dist/snapshots'/tag/'arke'
        arke.mkdir(parents=True,exist_ok=True)
        for label,binary in [('', 'arke'),('-ext','rex-ext-host')]:
            origin=ROOT/'evidence/arke'/arke_log
            info=read(origin/(v+label+'.json'))
            target=arke/(binary+'.exe')
            if not target.exists():shutil.copyfile(origin/(v+'-'+binary+'.exe'),target)
            check(info['build']==v and info['sha256']==digest(target),'invalid shell archive')
            dump(arke/(binary+'.json'),info)
            target.with_suffix('.exe.sha256').write_text(info['sha256']+'  '+target.name+'\n',encoding='ascii')
    argus=ROOT/'dist/argus'/v
    check(read(arke/'arke.json')['build']==v and read(argus/'argus.json')['build']==v and
          read(argus/'TaskmgrSvc.json')['build']==v,'invalid PE target ID')
    program.append(add_binary(pending,record,protected,'/Windows/explorer.exe',arke/'arke.exe',arke/'arke.json'))
    aux=arke/'rex-ext-host.exe'
    check(digest(aux)==aux.with_suffix('.exe.sha256').read_text().split()[0].lower(),'incorrect extension host')
    program.append(add_binary(pending,record,protected,'/Windows/System32/rex-ext-host.exe',aux))
    for exe,target in [('argus','Taskmgr'),('TaskmgrSvc','TaskmgrSvc')]:
        program.append(add_binary(pending,record,protected,'/Windows/System32/'+target+'.exe',argus/(exe+'.exe'),argus/(exe+'.json')))
    check(v=='26100' or not recovery_log,'recovery is only for 26100')
    if v=='26100':
        flag=folder/'config/s2c-setup.once'
        check(flag.read_bytes()==b'S2C-R4 IoTEnterprise 26100 local shutdown','wrong provisioning marker')
        pending['/Windows/System32/s2c-setup.once']=str(flag)
        hashes=ROOT/'evidence/core'/mgmt/'binaries.sha256'
        expected={x.split()[-1]:x.split()[0].lower() for x in hashes.read_text(encoding='utf-8-sig').splitlines() if x.strip()}
        for exe in ('s2c-control.exe','s2c-featctl.exe','s2c-settings.exe'):
            check(expected.get(exe)==digest(cli/exe),'management hash mismatch '+exe)
            program.append(add_binary(pending,record,protected,'/Windows/System32/'+exe,cli/exe))
        program.append(add_binary(pending,record,protected,'/Windows/System32/s2c-provision.exe',ROOT/'dist/provision/s2c-provision.exe',ROOT/'dist/provision/s2c-provision.json'))
        if recovery_log:
            for dest,src in recovery_products(tag,recovery_log):
                check(dest not in pending and dest not in inputs,'duplicate component')
                program.append(add_binary(pending,record,protected,dest,src))
        protect_new_programs(pending,program,record,protected,original,inputs)
    stack=prepared.get('vmp_experiment') in ('stack','mof')
    if stack:
        component=read(record/'stack.json')
        check(all(digest(Path(pending[p]))==x['sha256'] for p,x in component['payload'].items()),'installer bytes changed')
        inputs.update(component['acl'])
    dump(record/'descriptor_expectations.json',inputs)
    dump(record/'programs.json',program)
    routing(v,folder,record,pending,options)
    for path,name in pending.items():
        p=Path(name).resolve(strict=True)
        check(p.is_relative_to(folder) or p.is_relative_to(ROOT/'dist'),'unknown source '+str(p))
        # Servicing manifest filenames contain a literal ".." to abbreviate component names.
        # Reject traversal components, alternate separators and streams, not that abbreviation.
        check(not any(c in path+str(p) for c in '"\r\n') and not any(c in path for c in '\\:\0')
              and all(x not in ('','.','..') and not x.endswith((' ','.')) for x in path.split('/')[1:])
              and path.startswith(('/Windows/','/Users/Default/')),'invalid destination '+path)
    remove=read(record/'remove.json')
    media=disc_path(folder)
    image=media/'sources/install.wim'
    check(remove==excluded_files(v,filepaths(image)),'unexpected removal rules')
    commands=[]
    for path in remove:
        if any(path.startswith(p+'/') for p in remove):continue
        commands.append('delete --recursive "'+path+'"')
    identity={}
    if stack:
        keys=component['keys']
        check(keys==([STACK,MOF] if prepared['vmp_experiment']=='mof' else [STACK]),'installer identifiers')
        for key in keys:
            directory=folder/'metab/stack/owner'/key
            target='/Windows/WinSxS/'+key
            check({target+'/'+f.name for f in directory.iterdir()}=={k for k in pending if k.startswith(target+'/')},'unrecorded installer file')
            commands.append(f'add --strict-acls "{directory}" "{target}"')
    for dest,path in sorted(pending.items()):
        path=Path(path)
        opts='--strict-acls' if path.is_relative_to(protected) or path.is_relative_to(folder/'metab') else '--no-acls'
        if not stack or not any(dest.startswith('/Windows/WinSxS/'+key+'/') for key in keys):
            commands.append(f'add {opts} "{path}" "{dest}"')
        identity[dest]=dict(sha256=digest(path),bytes=path.stat().st_size,sha1=hashlib.sha1(path.read_bytes()).hexdigest(),options=opts)
    batch=write_batch(record,commands)
    dump(record/'inserted.json',identity)
    print(now(),tag,'rebuilding',len(identity),'files',flush=True)
    invoke(record,'update',[WIM,'update',image,'1','--rebuild','--threads=3'],batch)
    verify_stage(v,tag,mgmt,options,arke_log,recovery_log)
def verify_stage(v,tag,mgmt,options,arke_log,recovery_log):
    """Resume only integrity verification and mastering, never re-apply mutations."""
    folder=MEDIA_ROOT/tag
    record=ROOT/'evidence/media'/tag
    media=disc_path(folder)
    image=media/'sources/install.wim'
    check(not (record/'candidate.json').exists() and not (ROOT/'candidates'/tag).exists(),'refuse to overwrite published artifacts')
    history=[json.loads(t) for t in (record/'commands.jsonl').read_text(encoding='utf8').splitlines()]
    check([r.get('exit') for r in history if r['step']=='update' and 'exit' in r]==[0],'expected one successful rebuild')
    finishes=[r for r in history if r['step']=='finish_sources']
    check(len(finishes)==1,'ambiguous source record')
    finish_inputs=finishes[0]['finish']
    check(all(finish_inputs[k]==h for k,h in IDENTITY.items() if k!='tools/pack.py'),'non-packer input changed')
    snapshot(record,'verify-'+IDENTITY['tools/pack.py'][:12])
    prepared=read(record/'prepared.json')
    check(prepared['tag']==tag and prepared['version']==v,'unrelated source stage')
    inputs=read(record/'descriptor_expectations.json')
    identity=read(record/'inserted.json')
    remove=read(record/'remove.json')
    program=read(record/'programs.json')
    check(options==(record/'folder_options_registry.json').exists(),'folder options declaration')
    for p in program:
        check(p['sha256']==identity[p['path']]['sha256'],'unrelated body in program manifest')
        check(p['sha256']==digest(ROOT/p['source']),'binary changed '+p['source'])
        if p['path']=='/Windows/System32/s2c-featctl.exe':
            check(Path(p['source']).parent.name==mgmt,'unrelated management build')
        if arke_log and p['path']=='/Windows/explorer.exe':
            check(re.fullmatch('[0-9]{8}T[0-9]{6}Z-[a-z0-9]+',arke_log) and
                read(ROOT/'evidence/arke'/arke_log/(v+'.json'))['sha256']==p['sha256'],'wrong shell archive')
    check(bool(recovery_log)==('/Windows/System32/s2c-recovery.exe' in identity),'recovery declaration')
    if recovery_log:
        for dest,src in recovery_products(tag,recovery_log):
            check(identity[dest]['sha256']==digest(src),'wrong recovery release')
    # Rebuild, even for removals, to omit obsolete blobs and indexes.
    invoke(record,'info',[WIM,'info',image,'1'])
    invoke(record,'verify',[WIM,'verify',image])
    print(now(),tag,'verifying injected bytes and descriptors',flush=True)
    after=filepaths(image)
    normalized={p.lower() for p in after}
    (record/'wim_paths.txt').write_text('\n'.join(after)+'\n',encoding='utf8')
    check(not any(path.lower() in normalized for path in remove),'removed entries still present')
    if v=='26100':
        check(not any(x.endswith(('.s2cpkg','.s2clang')) or '/s2c_vault/' in x for x in normalized),'recovery packages present')
        vault=sorted(x for x in normalized if x.startswith('/programdata/s2c/featurevault/'))
        check(vault==['/programdata/s2c/featurevault/ledger.json'],str(vault))
        for module in ('wevtapi.dll','wevtsvc.dll','defragsvc.dll','defrag.exe','odbc32.dll','iscsidsc.dll','recovery.dll','control.exe','appwiz.cpl','sysdm.cpl'):
            check('/windows/system32/'+module in normalized,'missing protected interface '+module)
    else:
        original=read(BASE/'media29716.json')['files']
        check('sources\\install.wim' in original and len(remove)==0,'invalid zero trim')
        known={x.lower() for x in filepaths(ROOT/'images/old29716/sources/install.wim')}
        check(not known.difference(normalized),'unexpected removed paths in 29716')
    index=sum(r['step']=='readback' and 'command' in r for r in history)
    verify=folder/('verify' if not index else 'verify-'+str(index))
    verify.mkdir(exist_ok=False)
    # Use a path list so even multi-hundred manifest experiments stay below
    # CreateProcessW's command-line length ceiling.
    request=record/('readback-'+str(index)+'.lst')
    check(all(p.startswith(('/Windows/','/Users/Default/')) and
          not any(x in p for x in '\n\r*?"\\:') and '..' not in p.split('/') for p in identity),'unsafe extraction list')
    request.write_text(''.join(p.replace('/','\\')+'\n' for p in identity),encoding='utf8')
    invoke(record,'readback',[WIM,'extract',image,'1','@'+str(request),'--no-attributes','--no-acls','--preserve-dir-structure','--dest-dir='+str(verify)])
    for path,expected in identity.items():
        actual=verify/path[1:]
        check(actual.is_file() and actual.stat().st_size==expected['bytes'] and digest(actual)==expected['sha256'],'WIM hash mismatch '+path)
    descriptors={path:attributes(image,path) for path in inputs}
    dump(record/'attributes_after.json',descriptors)
    for path,old in inputs.items():
        expected=old.get('Security Descriptor')
        if expected:check(descriptors[path].get('Security Descriptor')==expected,'descriptor mismatch '+path)
    answer=verify/'Windows/Panther/unattend.xml'
    validate_answer(answer)
    validate_answer(media/'autounattend.xml')
    with Hive(verify/'Windows/System32/config/SYSTEM') as system:
        key=r'ControlSet001\Services\SensorService'
        check(system.get(key,'Start')==3 and len(system.children(key+r'\TriggerInfo'))>=1,'sensor state')
    with Hive(verify/'Windows/System32/config/SOFTWARE') as software:
        check(software.get(r'Microsoft\Windows NT\CurrentVersion','CurrentBuildNumber')==v,'mismatched image build')
        check(software.get(r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA')==1,'UAC disabled')
        for key in ('SkipMachineOOBE','SkipUserOOBE','BypassNRO','HideLocalAccountScreen'):
            check(software.read(r'Microsoft\Windows\CurrentVersion\OOBE',key) is None,'setup override '+key)
        if v=='26100':
            check(software.read(r'Policies\Microsoft\Windows\System','NoLocalPasswordResetQuestions') is None,'local user OOBE not restored')
            edge=r'Policies\Microsoft\EdgeUpdate'
            if software.get(edge,'UpdateDefault')==0:
                check(software.get(edge,'Update{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}')==1,'runtime update policy disabled')
    result=dict(tag=tag,version=v,created=now(),source=prepared['old_iso'],image_sha256=digest(image),image_size=image.stat().st_size,packer=IDENTITY['tools/pack.py'],inputs=IDENTITY,
        prepare_inputs=prepared['script_hashes'],finish_inputs=finish_inputs,cbs_experiment=prepared['cbs_experiment'],vmp_experiment=prepared.get('vmp_experiment',False),folder_options=options,mgmt=mgmt if v=='26100' else None,programs=program,
        arke_log=arke_log,recovery_log=recovery_log,injected=len(identity),removed=len(remove),paths=len(after),status='未验证')
    dump(record/'image.json',result)
    master(tag,v,folder,record,result)
def master(tag,v,folder,record,result):
    media=disc_path(folder)
    out=ROOT/'candidates'/tag
    out.mkdir(parents=True,exist_ok=True)
    iso=out/('S2C_R4_'+v+'_'+('Extreme' if v=='26100' else 'SchemeB')+'_'+tag+'.iso')
    check(not iso.exists(),'new ISO filename required')
    bios=media/'boot/etfsboot.com'
    efi=media/'efi/microsoft/boot/efisys.bin'
    check(efi.exists() and bios.exists(),'missing boot image')
    check(all(not p.is_symlink() for p in media.rglob('*')),'unexpected link in media')
    print(now(),tag,'mastering',iso,flush=True)
    invoke(record,'oscdimg',[OSCDIMG,'-m','-o','-u2','-udfver102','-lS2C_R4_'+v,
        f'-bootdata:2#p0,e,b{bios}#pEF,e,b{efi}',media,iso])
    invoke(record,'iso_list',[SEVEN,'l','-slt',iso])
    # Verify bytes extracted from the real UDF filesystem, independently of the staging tree.
    recovered={}
    for rel in ('sources\\install.wim','sources\\boot.wim','autounattend.xml'):
        with sp.Popen([str(SEVEN),'x',str(iso),rel,'-so','-bb0','-bsp0'],stdout=sp.PIPE,stderr=sp.PIPE,creationflags=CREATE) as p:
            actual=hashlib.file_digest(p.stdout,'sha256').hexdigest()
            err=p.stderr.read()
            check(p.wait()==0,'UDF readback failed '+str(err[:220]))
        want=result['image_sha256'] if rel=='sources\\install.wim' else digest(media/rel)
        check(want==actual,'incorrect ISO stream '+rel)
        recovered[rel]=actual
    check(not any(p.suffix.lower() in ('.s2cpkg','.s2clang') for p in media.rglob('*')),'stray package on disc')
    result.update(iso=str(iso),iso_bytes=iso.stat().st_size,iso_sha256=digest(iso),readback=recovered,mastered=now())
    iso.with_suffix('.iso.sha256').write_text(result['iso_sha256']+'  '+iso.name+'\n',encoding='ascii')
    dump(record/'candidate.json',result)
    dump(out/'candidate.json',result)
    launchers(out,v)
    print(now(),tag,result['iso_sha256'],flush=True)

def launchers(out,v):
    (out/'install.py').write_bytes(SCRIPTS['install.py'])
    # Visible launcher only. A missing Python or QEMU cannot silently fall through to another build.
    launcher=out/('Start-S2C-'+v+'.cmd')
    launcher.write_bytes(b'\r\n'.join([
        b'@echo off',b'setlocal EnableExtensions DisableDelayedExpansion',b'pushd "%~dp0" || exit /b 1',
        b'echo S2C '+v.encode()+b' - ISO verification and isolated QEMU boot. Press Space at the DVD prompt.',
        b'python -B "%~dp0install.py" --portable',b'set "result=%errorlevel%"',
        b'if not "%result%"=="0" echo Startup failed. Check Python 3.12, QEMU_DIR, free space and VM-logs.',
        b'popd',b'exit /b %result%',b'']))
    (out/'SHA256SUMS.txt').write_text(''.join(digest(f)+'  '+f.name+'\n' for f in sorted(out.iterdir())
        if f.is_file() and f.name!='SHA256SUMS.txt'),encoding='utf8')
if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('action',choices=['prepare','finish','verify','all'])
    parser.add_argument('version',choices=['26100','29716'])
    parser.add_argument('tag',type=str)
    parser.add_argument('--cbs-test',action='store_true')
    parser.add_argument('--vmp-test',action='store_true')
    parser.add_argument('--vmp-all',action='store_true')
    parser.add_argument('--vmp-drivers',action='store_true')
    parser.add_argument('--vmp-stack',action='store_true')
    parser.add_argument('--vmp-mof',action='store_true')
    parser.add_argument('--mgmt',default='q17a')
    parser.add_argument('--folder-options',action='store_true')
    parser.add_argument('--arke-log')
    parser.add_argument('--recovery-log')
    args=parser.parse_args()
    check(re.fullmatch('[a-z0-9]{2,32}',args.tag) and re.fullmatch('[a-z0-9]{2,32}',args.mgmt),'invalid build tag')
    check(sum([args.vmp_all,args.vmp_test,args.vmp_drivers,args.vmp_stack,args.vmp_mof])<=1,'choose one VMP experiment')
    if args.action in ('prepare','all'):prepare(args.version,args.tag,args.cbs_test,'mof' if args.vmp_mof else 'stack' if args.vmp_stack else 'drivers' if args.vmp_drivers else 'all' if args.vmp_all else args.vmp_test)
    if args.action in ('finish','all'):finish(args.version,args.tag,args.mgmt,args.folder_options,args.arke_log,args.recovery_log)
    if args.action=='verify':verify_stage(args.version,args.tag,args.mgmt,args.folder_options,args.arke_log,args.recovery_log)
