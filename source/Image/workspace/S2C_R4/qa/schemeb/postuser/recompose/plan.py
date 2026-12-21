"""Read-only input checks and one 430-command plan for N5 clean composition."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from source_inputs import *

FEEDBACK_PIN='1eb5ca5d1f7d9fe89374e4a707fa2a03dd63a38bf31ddecf29f77f651d922a57'
BATCH_PIN='14c03014440d4135b19948dd49b881c1ecd359d70e1e981fe1c3263c53b503bb'
EXPECTED_HIVES={U:'d11db77b8366d649ba7b371d69345efdeb7858aaf9594406d7474a6c94d06150',M:'51bb7a4368fa2de043e7f93cb97b477fb3cead413e4c3a48cc769981515d223f'}
FEEDBACK='0c072c987baa2a3f71feed29ab7aab4ff556ce05631b4ca5d3f05eb28465b573'
AR_RELEASE='9117f3782824e0d173f0a6302663b9a88fb119a3cf5b26b3f2b10e13ebad55c7'
AR_TREE='2de794219ccd1e6be38d5198ce73757d96ec26ee884a5cf185f608675c17dad6'
PREP02=S/'staging/prep02'
TOOLS=ROOT/'tools/n29716'
REFERENCES={'n_safeos.py':'6093b36337e1e2579385cc2bb55d21eb1f9620464238563a6b60b0f7edcae49d',
'n_safeos_proof.py':'df62dfe9b68f0eb56971f7a8214722ba33861f263237f7ed554454fe35bf63f2',
'n_feedback.py':FEEDBACK,
'n_feedback_review.py':'7e4a331a4c87e4e42ffd734142818fccd676dac3d6ebd889ad4d4dd20216e2ec'}
def code():
    b=meta('build.json')
    check(len(b['inputs'])==77,'historical recipe')
    for k,v in b['inputs'].items():
        p=ROOT/k;check(p.is_relative_to(ROOT) and p.suffix in ('.py','.rs','.in','.json','.txt'),'non-recipe '+k)
        small(p,v)
    for k,v in REFERENCES.items():small(TOOLS/k,v)
    return {**b['inputs'],**{'tools/n29716/'+k:v for k,v in REFERENCES.items()}}
def read_receipt(pin):
    check(pin==FEEDBACK_PIN,'only the pinned N5 feedback receipt')
    rec=jsonread(PREP,pin)
    check(rec['candidate']==ORIGINALS['candidate.json'] and rec['source']==BASE_SHA and rec['code']==FEEDBACK and
          rec['setup']==SETUP_SHA and rec['winre']==WR_SHA and rec['visibility']==PINS[VIS] and rec['answer']==ANSWER,'feedback ancestry')
    check(rec['paths']=={k:str(v)for k,v in LATEST.items()}and set(rec['changed'])==set(LATEST),'exact F: paths')
    delta=jsonread(VIS,PINS[VIS])
    check(delta['host_mounted']is False and delta['baseline']==BASE_SHA and set(delta['outputs'])==set(EXPECTED_HIVES),'visibility')
    old=meta('inserted.json')
    for name,pin_hive in EXPECTED_HIVES.items():
        check(delta['outputs'][name]['new']==rec['changed'][name]==pin_hive and delta['outputs'][name]['original']==old[name]['sha256'],'hive pin '+name)
    check(rec['release']==AR_RELEASE,'sealed Arke receipt')
    ar=jsonread(ARK/'release.json',AR_RELEASE)
    owner=ROOT/'qa/schemeb/postuser/owner'
    small(owner/'freeze.py',ar['tool']);small(owner/'buildb.py',ar['files']['build.py'])
    for k,v in ar['files'].items():
        check(k==Path(k).name and Path(k).suffix in ('.log','.py','.json','.exe'),'Arke manifest filename')
        if k!='explorer.exe':check(digest(ARK/k)['sha256']==v,'Arke record '+k)
    check(ar['source']==AR_TREE and ar['version']=='0.12.3' and ar['variant']=='feedback01' and ar['source_count']==1571 and
          ar['changed']==21 and ar['tests'] and all(int(a[1])==0 for a in ar['tests']) and sum(int(a[0])for a in ar['tests'])>=377 and
          ar['pe']['pe_version']=='10.0.29716.1001' and ar['files']['explorer.exe']==ar['pe']['sha256']==ar['exe']==rec['changed'][SHELL] and
          ar['exe']!=old[SHELL]['sha256'] and len(ar['files'])==10,'Arke receipt')
    inp=jsonread(ARK/'inputs.json',ar['files']['inputs.json'])
    check(inp['tree']==AR_TREE and len(inp['files'])==1571 and inp['original']==ar['prior'] and len(inp['delta'])==21 and
          sha(json.dumps(inp['files'],sort_keys=True,separators=(',',':')).encode())==AR_TREE,'source manifest')
    for k,v in inp['inputs'].items():
        p=Path(k)
        check(p.is_relative_to(ROOT) and p.suffix in ('.zip','.patch','.json'),'unrelated source archive')
        check(digest(p)['sha256']==v,'desktop source '+k)
    check(len(inp['inputs'])==7,'desktop inputs')
    return rec
def quoted(p):
    p=str(p); check(not any(c in p for c in ('\x00','\n','\r','"')),'invalid batch path')
    return '"'+p+'"'
def inventory_paths():
    old=contract('operations/changes.wim.txt')
    lines=old.decode('mbcs','strict').splitlines()
    check(len(lines)==429 and lines[-2:]==['delete --recursive '+quoted(k)for k in REMOVE] and
          ('\r\n'.join(lines)+'\r\n').encode('mbcs')==old,'old batch')
    pairs=[]
    for line in lines[:-2]:
        m=re.fullmatch(r'add --strict-acls "([^"]+)" "([^"]+)"',line)
        check(m is not None,'unexpected original directive')
        path,dest=m.groups(); p=Path(path)
        check(p.is_relative_to(F) or (p.parent==CAB and dest==CAB_DST+p.name),'unapproved input location')
        check('..'not in p.parts and p.drive=='F:'and str(p)==path,'path normalization')
        pairs.append((dest,p))
    check(len(dict(pairs))==427 and pairs[4]==(PAN,F/'prep02/Panther')and pairs[10]==(TREE,F/'prep02/extra/S2C')
          and pairs[11]==(LINK,F/'prep02/extra/Notepad3.lnk') and all(p.parent==CAB for k,p in pairs[12:]),'fixed positions')
    b=meta('build.json');ready=jsonread(PREP02/'ready.json',b['pin'])
    check(ready['source']==SOURCE_SHA and ready['verified']==PINS[REF/'verified.json'] and
          jsonread(PREP02/'additional.json',ready['commands'])==lines[10:-2],'original 417 additional commands')
    for k,p in pairs[:5]:
        target,path=(ANSWER,p/'unattend.xml') if k==PAN else (k,p)
        check(ready['inputs'][target]['path']==str(path),'prepared path '+k)
    check(contract('extreme01/changes.wim.txt').decode('mbcs').splitlines()==['add --strict-acls '+quoted(F/'extreme01/unattend.xml')+' '+quoted(ANSWER)],'nn04 Panther source')
    guard=module(GUARD);_,cabs=guard.inputs()
    check(guard.CAB==CAB and len(cabs)==415 and {p.name for _,p in pairs[12:]}==set(cabs),'415 CAB sources')
    inserted=meta('inserted.json')
    check(all(cabs[p.name]==(inserted[k]['bytes'],inserted[k]['sha256'])for k,p in pairs[12:]),'CAB hash agreement')
    return pairs,ready
def selected(pairs,rec):
    out=[]
    for dest,p in pairs:
        if dest==PAN:p=F/'extreme01'
        if rec and dest in LATEST:p=Path(rec['paths'][dest])
        out.append((dest,p))
    return out
def build_batch(pairs,rec):
    check(rec is not None and rec['paths']=={k:str(v)for k,v in LATEST.items()} and rec['release']==AR_RELEASE and
          rec['setup']==SETUP_SHA and rec['winre']==WR_SHA and rec['candidate']==ORIGINALS['candidate.json'],'never generate from predecessor streams')
    b=selected(pairs,rec)
    check([(k,p)for k,p in b if k in LATEST]==list(LATEST.items())and dict(b)[PAN]==F/'extreme01','pinned replacements')
    directives=['add --strict-acls '+quoted(p)+' '+quoted(k) for k,p in b]
    directives+=['delete --recursive '+quoted(k)for k in REMOVE]
    directives+=['add --no-acls '+quoted(WR)+' '+quoted(WINRE)]
    check(len(directives)==430 and len(set(directives))==430,'one transaction')
    txt='\r\n'.join(directives)+'\r\n'
    raw=txt.encode('mbcs','strict');check(raw.decode('mbcs')==txt,'batch encoding')
    check(sha(raw)==BATCH_PIN,'approved 430-line batch digest')
    return raw
def files(pairs):
    dirs={};sources={}
    sec=meta('descriptor_expectations.json'); inserted=meta('inserted.json')
    for k,p in pairs:
        if k==PAN:
            dirs[k]=p;sources[ANSWER]=p/'unattend.xml'
            check(set(p.iterdir())=={sources[ANSWER]},'exclusive Panther')
        elif k==TREE:
            for name in sec:
                if name==TREE or (name.startswith(TREE+'/') and not name.startswith(CAB_DST)):
                    item=p/name.removeprefix(TREE).lstrip('/')
                    (sources if name in inserted else dirs)[name]=item
            check(set(p.rglob('*'))=={v for v in (*dirs.values(),*sources.values())if v.is_relative_to(p) and v!=p},'S2C directory additions')
        else:sources[k]=p
    check(set(sources)==set(inserted)and len(sources)==453 and len(dirs)==5 and set(sources)|set(dirs)==set(sec) and
          len(set(sources.values()))==len(sources) and not set(sources).intersection(dirs),'unique 453 + 5 profile')
    check(set(CAB.iterdir())=={p for p in sources.values()if p.parent==CAB},'CAB directory changed')
    return sources,dirs
def auth(p,k,expected):
    sd=security.ConvertSecurityDescriptorToStringSecurityDescriptor(security.GetFileSecurity(str(p),7),1,7)
    check(sd==expected.split('S:(',1)[0],'owner, group or DACL '+k)
    return sha(sd.encode('ascii'))
def audit_files(pairs,rec,legacy=False):
    sources,dirs=files(selected(pairs,rec))
    attributes=meta('attributes_after.json');sec=meta('descriptor_expectations.json')
    entries=meta('inserted.json')
    check(len(attributes)==458 and set(attributes)==set(sec),'attribute entries')
    report={}
    for name,p in {**dirs,**sources}.items():
        d=name in dirs
        st=direct(p,d)
        a=attributes[name]
        check(p.drive=='F:' and sec[name]==a['Security Descriptor'] and st.st_file_attributes==int(a['Attributes'],16) and a['Link Count']=='1','ACL or attributes '+name)
        row={'path':str(p),'kind':'directory'if d else 'file','daclOwnerGroupSha256':auth(p,name,sec[name]),
            'attributes':st.st_file_attributes,'saclRequiresImageReadback':'S:(' in sec[name]}
        if not d:
            actual=digest(p);entry=entries[name]
            if rec and name in LATEST:
                entry.update(sha256=rec['changed'][name],bytes=actual['bytes'])
                check(a['Hash']!='0x'+actual['sha1'],'expected change '+name)
            else:check(a['Hash']=='0x'+actual['sha1'] and a['Uncompressed size']==str(actual['bytes'])+' bytes','prior stream '+name)
            check(entry==dict(bytes=actual['bytes'],sha256=actual['sha256'],options='--strict-acls'),'file digest '+name)
            row.update(actual)
        report[name]=row
    check(entries[ANSWER]['sha256']==INTERNAL and sum(int(x['saclRequiresImageReadback']) for x in report.values())==4,'native ACL profiles')
    return report,entries
def verify_client():
    src=digest(SOURCE)
    check(src['sha256']==SOURCE_SHA and src['bytes']==5188719471 and src['mtime_ns']==meta('build.json')['source']['stamp']['mtime_ns'],'original client digest')
    wr=digest(WR);check(wr['sha256']==WR_SHA and wr['sha1']==WR_SHA1 and wr['bytes']==725196749 and wr['attributes']==32,'original WinRE')
    return src,wr
def project(pin=None):
    inspect_contract();sources=code();pairs,ready=inventory_paths()
    receipt=read_receipt(pin)if pin else None
    audited,entries=audit_files(pairs,receipt)
    print('verified',len(audited),'F: paths,',len(sources),'source hashes',flush=True)
    extras={}
    if pin is None:
        prior=F/'prep02/Panther/unattend.xml'
        check(direct(prior.parent,True) and set(prior.parent.iterdir())=={prior},'old Panther')
        prev=digest(prior)
        check(prev['sha256']==ready['inputs'][ANSWER]['sha256'] and prev['bytes']==ready['inputs'][ANSWER]['bytes'],'old answer')
        extras['replacedOriginalAnswer']=prev|{'path':str(prior)}
    src,wr=verify_client()
    result={'stage':'complete'if pin else 'historical-input-check-only','feedbackPin':pin,'original':src|{'path':str(SOURCE)},'winre':wr|{'path':str(WR)},
         'sources':sources,'inputs':audited,'inserted':entries,**extras}
    if receipt:
        b=build_batch(pairs,receipt); result.update(batch=sha(b),commands=len(b.splitlines()),release=receipt['release'])
    else:b=None
    return result,b
if __name__=='__main__':
    check(sys.argv[1:]==['history']or (len(sys.argv)==3 and sys.argv[1]=='check'),'history | check PREPARED_SHA')
    p=sys.argv[2]if len(sys.argv)==3 else None
    report,batch=project(p)
    name=('complete-'+p[:12]if p else 'historical-'+FEEDBACK[:8])+'.json'
    target=D/name;data=encode(report)
    if target.exists():check(target.read_bytes()==data,'prior evidence differs')
    else:put(target,data)
    print(report['stage'],name,sha(data),report.get('batch','no executable batch without a pinned receipt'),flush=True)

