"""The N5 trial proves the existing desktop. A separate receipt binds new PE/Setup behavior."""
from pathlib import Path
import sys,re,json,hashlib,os
sys.path.insert(0,str(Path(__file__).resolve().parent))
from source_inputs import check,direct,small,jsonread,sha,ROOT,R,S,D,ANS,EXTERNAL,INTERNAL,SETUP_SHA,ET
from recompose import checked_pin
BASE=D.parent/'pe5'
FOLDER=BASE/'manual01'
XML=FOLDER/'autounattend.xml'
PE_RECEIPT=FOLDER/'verified.json'
LEGACY='0e4e714dd4cf1068bdf446d4499eb99b7af681830c2e6df6b3daf91f630cb27f'
PE_TOOL='6041b1aa18391bf8bcb54a700de7b3f358b96b75fa201d6070e83fe1807c4c59'
PE_PIN='888d9065eafc2e07e913e2400aff2e8c4d1e48b0e85009765e5aab153542ebf2'
SETUP='e27f7f657850b40cc8294232711c99469595f680bac859c0153e7fff379921b4'
SCHEMA='052d1d816d7f0f976426ecc3c30416c4a81d59a948d43626523fceb45956edc9'
TRIAL=S/'acceptance/iso-first.json'
GATES=('blank','manualDisk','skipKey','skipEula','firstLogin')
def xml_policy(before,after):
    old,new=ET.fromstring(before),ET.fromstring(after)
    ns='{urn:schemas-microsoft-com:unattend}'
    check(new.tag==old.tag==ns+'unattend' and
          [(c.tag,c.get('pass')) for c in new]==[(ns+'settings',k)for k in ('windowsPE','specialize','oobeSystem')],'trusted PE structure')
    def tree(el):
        return el.tag,sorted(el.attrib.items()),(el.text or '').strip(),[tree(x)for x in el]
    for i in (1,2):
        check(tree(old[i])==tree(new[i]),'only windowsPE may change')
    setup,=[x for x in new[0] if x.get('name')=='Microsoft-Windows-Setup']
    def text(path,expected):
        nodes=setup.findall('/'.join(ns+k for k in path.split('/')))
        check(len(nodes)==1 and nodes[0].text==expected,'manual PE '+path)
    text('DynamicUpdate/Enable','false')
    text('UserData/AcceptEula','true')
    text('UserData/ProductKey/WillShowUI','Never')
    text('ImageInstall/OSImage/WillShowUI','Always')
    text('ImageInstall/OSImage/Compact','true')
    text('ImageInstall/OSImage/InstallFrom/MetaData/Key','/IMAGE/INDEX')
    text('ImageInstall/OSImage/InstallFrom/MetaData/Value','1')
    check(not setup.findall(ns+'UserData/'+ns+'ProductKey/'+ns+'Key')and
          not any(el.tag.split('}')[-1] in ('DiskConfiguration','InstallTo','InstallToAvailablePartition','WillWipeDisk','RunSynchronous','RunAsynchronous')for el in new[0].iter()),'manual disk and omitted key')
def approved():
    # No candidate can be authored until the independent PE work has produced pinned receipts.
    check(None not in (PE_TOOL,PE_PIN,SETUP),'new external PE answer not yet pinned')
    small(BASE/'answer.py',checked_pin(PE_TOOL))
    item=jsonread(PE_RECEIPT,checked_pin(PE_PIN))
    raw=small(XML,checked_pin(SETUP))
    previous=small(ANS/'autounattend.xml',EXTERNAL)
    small(ANS/'unattend.xml',INTERNAL);small(ANS/'setup.json',SETUP_SHA)
    check(item['schema']==1 and item['name']=='manual01' and item['base']==EXTERNAL and item['legacy']==LEGACY and
          item['sha256']==SETUP and SETUP not in (EXTERNAL,INTERNAL,LEGACY)and len(raw)==item['bytes']and
          item['manual_disk']is True and item['accept_eula']is True and item['compact']is True and
          item['product_key']=='omitted' and item['dynamic_update']is False and item['guest_tested']is False,'PE candidate metadata')
    check(item['product_ui']=='Never' and item['image_index']==1 and item['insert_byte']==1330 and item['insert_bytes']==163 and
          raw[:1330]+raw[1493:]==previous and sha(raw[1330:1493])==item['insert_sha256'] and
          sha(previous[1363:])==sha(raw[1526:])==item['specialize_through_eof_sha256'],'only the approved 163 PE bytes')
    xml_policy(previous,raw)
    return dict(answer=SETUP,receipt=PE_PIN,tool=PE_TOOL,unchangedInternal=INTERNAL,trialAnswer=EXTERNAL,bytes=len(raw))
def manifest():
    obj=jsonread(D/'iso-first.schema.json',SCHEMA)
    check(tuple(obj['properties']['tests']['required'])==GATES,'ISO test schema')
    return obj
def proof_path(name):
    rule=manifest()['$defs']['observation']['properties']['evidence']['propertyNames']['pattern']
    check(type(name)is str and re.fullmatch(rule,name)and Path(name).as_posix()==name and
          not any(x in ('.','..')or x.endswith((' ','.'))or Path(x).is_reserved()for x in name.split('/')),'evidence path syntax')
    p=ROOT/name
    check(p!=TRIAL and p.is_relative_to(ROOT/'evidence')and
          not re.search('password|credential|secret|recoverykey|dpapi|security[_-]question|oobe[_-]pass',p.name,re.I),'evidence boundary')
    return p
def evidence(name,pin):
    p=proof_path(name)
    old=direct(p)
    check(old.st_size>0,'empty evidence '+name)
    with p.open('rb')as f:
        check(os.path.samestat(old,os.fstat(f.fileno()))and hashlib.file_digest(f,'sha256').hexdigest()==checked_pin(pin),'evidence digest '+name)
    end=direct(p)
    check(os.path.samestat(old,end)and (old.st_size,old.st_mtime_ns)==(end.st_size,end.st_mtime_ns),'evidence changed '+name)
def first_header(doc,q,disc):
    check(type(doc['schema'])is int and doc['schema']==1 and doc['approved']is True and doc['blockers']==[]and
        doc['isoReceipt']==disc['receipt'] and doc['iso']==disc['sha256']and doc['cleanReceipt']==q['cleanReceipt']and
        doc['wim']==q['cleanWim']and doc['review']==q['review']and doc['setup']==SETUP and doc['embedded']==INTERNAL and
        all(type(doc[k])is str and doc[k].strip()for k in ('guest','uuid'))and set(GATES)<=doc['tests'].keys(),'ISO trial identity and five required gates')
    for key,group in doc['tests'].items():
        check(group['result']=='passed' and type(group['observed'])is str and group['observed'].strip()and
              type(group['evidence'])is dict and group['evidence'],'guest result '+key)
def first(q,disc,pin):
    manifest();approved()
    raw=small(TRIAL,checked_pin(pin))
    def unique(pairs):
        check(len(dict(pairs))==len(pairs),'duplicate object key')
        return dict(pairs)
    doc=json.loads(raw,object_pairs_hook=unique)
    first_header(doc,q,disc)
    seen={}
    for key,group in doc['tests'].items():
        for name,h in group['evidence'].items():
            check(seen.setdefault(name,h)==h,'inconsistent evidence hash')
    for name,h in seen.items():evidence(name,h)
    check(raw==small(TRIAL,pin),'ISO review changed')
    return dict(isoFirst=pin,guest=doc['guest'],uuid=doc['uuid'],gates=list(doc['tests']),distinctEvidence=len(seen),schema=SCHEMA)

