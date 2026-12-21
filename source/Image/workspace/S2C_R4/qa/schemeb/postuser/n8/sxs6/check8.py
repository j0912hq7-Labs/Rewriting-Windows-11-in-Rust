"""Independent stock-vs-desktop comparison. Verify every file stream and original component link group, with exact ESD parity."""
from pathlib import Path
import sys, gzip, json, hashlib, xml.etree.ElementTree as ETree
sys.path.insert(0,str(Path(__file__).resolve().parent))
from assemble8 import *
ASSEMBLER='ef3996c93db94e5abd2ed1e8bb2daa1a77d5c62375216caa1514b0135544953a'
ok(h(HOME/'assemble8.py')==ASSEMBLER,'assembler')
key=prior.compare.key
def inventoryTable(path,pin):
    ok(h(path)==pin,'inventory')
    items={};groups=collections.defaultdict(set);hh=hashlib.sha256();solo=0
    with gzip.open(path,'rb')as stream:
        for raw in stream:
            hh.update(raw)
            row=json.loads(raw);name=key(row[0])
            ok(name not in items and len(row)==9 and row[3]>=1 and (row[3]==1 or row[2]),'unique path '+name)
            items[name]=row
            if row[2]:
                if row[3]>1:groups[row[2]].add(name)
                else:solo+=1
    ok(all(len(v)==items[k][3]for v in groups.values()for k in v),'complete linked streams')
    return items,groups,hh.hexdigest()
def comparison8(label,kind,table,ih,plan,doc,basew):
    p,root,top=config8(label)
    old,ga,ref=inventoryTable(p/'wim-inventory.jsonl.gz',doc['inventory'])
    now,gb,canon=inventoryTable(table,ih)
    ok(len(old)>125700 and len(ga)>29700 and len(ga)==doc['links'],'complete pre-desktop')
    planned={key(k):v for k,v in plan['inputs'].items()};replaced=set(planned)&set(old)
    updated=runtime.verify_files(old,now,key)
    removed=[key(k)for k in [*DESKTOP,runtime.TREE]]
    drop={k for k in old if any(k==r or k.startswith(r+'\\')for r in removed)}
    new=set(planned)-set(old)
    ok(len(drop)==715 and len(replaced)==11 and len(new)==9 and len(planned)==20,'scope '+str([len(drop),len(replaced),len(new),len(planned)]))
    ok(set(now)==(set(old)-drop)|new,('one closed list',list(set(now)-set(old)-new)[:4],list(set(old)-set(now)-drop)[:4]))
    problems=[];acl=[];checked=collections.Counter();peers=[]
    def record(k,field):
        if len(problems)<10:problems.append((k,field))
    for k,b in now.items():
        if k in planned:
            item=planned[k]
            if b[1]!=item['attributes']or b[3]!=1 or b[4]!=item['acl']or b[5]or b[8]:record(k,('metadata',b[1:6]))
            if item['kind']=='file'and b[7]!=[['Unnamed data stream:','0x'+item['sha1'],item['bytes']]]:record(k,'stream')
            if item['kind']=='directory'and b[7]!=[['Unnamed data stream:','0x'+'0'*40,0]]:record(k,'folder')
            if k in old:
                a=old[k]
                if a[4]!=b[4]:acl.append(k)
                if a[0]!=b[0]or a[7]==b[7]or a[1]!=b[1]or a[5]or a[8]:record(k,'replacement')
                if a[3]>1:peers.append([k,sorted(ga[a[2]]-{k})])
            continue
        a=old[k]
        if a[:2]!=b[:2]or a[4:]!=b[4:]:record(k,('unexpected',[i for i in (0,1,4,5,6,7,8)if a[i]!=b[i]]))
        group=ga.get(a[2],{k})-drop-replaced
        if group!=gb.get(b[2],{k})or b[3]!=len(group):record(k,'link membership')
        if not a[1]&16:
            for rootname in ('WinSxS','servicing/Packages','System32/DriverStore','System32/inputmethod','IME','Fonts'):
                if k.startswith(key('/Windows/'+rootname)+'\\'):checked[rootname]+=1
    ok(not problems,problems)
    ok(acl==[key(ANSWER)],'unexpected permission differences '+str(acl))
    aliases={key(k):key(v)for k,v in LINKS['aliases'].items()}
    members=0;single=0
    for n,k in aliases.items():
        ok(n in now and old[n][7]==now[n][7]==old[k][7]and old[n][4]==now[n][4],'WinSxS source '+n)
        if k in replaced|drop:
            ok(k not in now or now[k][7]!=now[n][7],'new desktop peer')
            single+=1
        else:
            ok(k in gb.get(now[n][2],set())and now[k][7]==now[n][7],'preserve link '+n)
            members+=1
    ok(members==144 and single==18,'162 link projections accounted for')
    ok(not any(('sechealthui'in k and not k.endswith('.xml'))or any(x in k for x in ('s2cfeatures','s2c-featctl','feedbackhub','fod29716'))for k in now),'legacy exclusions')
    own={k for k in now if k==key(S2C)or k.startswith(key(S2C)+'\\')}
    ok(own=={key(x)for x in (S2C,programs.REGULAR,programs.TASK,FEATURES,XPS,*CABFILES)},'no custom feature binary')
    originalCabs={k for k in old if k.endswith('.cab')}
    ok({k for k in now if k.endswith('.cab')}==originalCabs|{key(x)for x in CABFILES},'XPS only')
    focus=j(p/'focus.json',doc['focus'])['proof']
    for f in focus['files'].values():
        z=now[key(f['source'])]
        ok(z[7]==[['Unnamed data stream:','0x'+f['sha1'],f['bytes']]],'Hyper-V '+f['name'])
    ok(len(focus['files'])==1078 and focus['packages']==144 and focus['manifests']==445,'source selection')
    for file in ('OptionalFeatures.exe','msinfo32.exe','ntoskrnl.exe','ntdll.dll'):
        k=key('/Windows/System32/'+file);ok(now[k][7]==old[k][7]and now[k][4]==old[k][4],file)
    report=dict(label=label,filesBefore=len(old),filesAfter=len(now),priorCanonical=ref,canonical=canon,changed=sorted(replaced),added=sorted(new),retired=len(drop),acl=acl,linksBefore=len(ga),linksAfter=len(gb),retainedAliases=members,splitAliases=single,updatedPeers=peers,kept=dict(checked),custom=sorted(own),additionalPackages=2,roleFiles=len(focus['files']),rolePackages=focus['packages'],roleManifestCount=focus['manifests'],edge=updated,source=doc['sha256'])
    if kind=='esd':
        before,groups,digest8=inventoryTable(root/'wim/wim-inventory.jsonl.gz',basew['inventorySha256'])
        ok(set(before)==set(now)and len(groups)==len(gb),'ESD membership and link totals')
        for k,a in before.items():
            b=now[k];ok(a[:2]==b[:2] and a[3:]==b[3:]and groups.get(a[2],{k})==gb.get(b[2],{k}),'ESD parity '+k)
        report.update(solidMatchesWim=True,matched=len(now),plainCanonical=digest8)
    return report
def readback8(d,p,rows):
    record={}
    for k,v in sorted(list(rows.items())+[(WINRE,RECOVERY)]):
        if v.get('kind')=='directory':continue
        sha=hashlib.sha256();n=0
        with sp.Popen([TOOL,'extract',p,'1',k,'--to-stdout'],cwd=d,creationflags=sp.CREATE_NO_WINDOW,stdin=sp.DEVNULL,stdout=sp.PIPE)as op:
            while data:=op.stdout.read(4<<20):n+=len(data);sha.update(data)
            ok(op.wait()==0 and n==v['bytes']and sha.hexdigest()==v['sha256'],'readback '+k)
        record[k]=dict(bytes=n,sha256=sha.hexdigest())
    ok(len(record)==18 and set(record)=={M,U,SYS,ANSWER,WINRE,CP,programs.REGULAR,programs.TASK,*PROGS,*catalog.NAMES,*CABFILES},'all custom streams')
    return record
def persistence(d,name,v):
    path=d/name
    if not path.exists():write(path,v)
    ok(j(path)==v,'unchanged '+name)
    return h(path)
def check(label,kind,pin):
    ok(label in ('sv08q','sv08')and kind in ('wim','esd'),'scope')
    q,root,top=config8(label);w=root/'wim';d=root/kind;p=top/kind/('install.'+kind)
    a=j(d/'assembled.json',pin);basew=None
    if kind=='esd':
        basew=j(w/'verified.json',a['sourceWim']);ok(a['source']==basew['imageSha256']and a['bytes']<basew['bytes'],'solid origin')
        b=j(w/'assembled.json',basew['assembled'])
    else:b=a
    plan=j(w/'complete.json',b['plan']);r=j(root/'stage.json',plan['stage'])
    ok(b['script']==plan['generator']==ASSEMBLER and b['source']==plan['pre']==r['basis']and r['label']==label==plan['label']==a['label'],'producer')
    doc=select8(label,plan['pre'])
    ok(plan['directInput']==r['directInput']==doc['sha256']and plan['inputs']==r['rows']and r['batch']==plan['batch']==h(w/'changes.wim.txt')==digest(batch6(r['rows'])),'bound input')
    ok(plan['pair']==r['pair']==REF5['pair']and h(w/'autounattend.xml')==plan['pair']['external']and h(w/'unattend.xml')==plan['pair']['internal'],'answer files')
    ok(r['profile']==h(root/'profile/verified.json')and r['nativeFeatures'] and not plan['featurePanel'],'native registration')
    checkFinal(root/'profile',doc)
    proveMenu()
    with ExitStack()as held:
        guard.handle(held,real(p),False)
        ok(a['image']==str(p)and p.stat().st_size==a['bytes']and h(p)==a['sha256']and a['sha256']not in (ln.ORIG,ln.ORIG3,doc['sha256']),'identity')
        if not(d/'integrity.json').exists():work8(d,'integrity',['verify',p])
        proof=j(d/'integrity.json')
        ok(proof['rc']==0 and proof['args']==[str(TOOL),'verify',str(p)]and proof['log']==h(d/'integrity.log'),'integrity')
        for name,argv,log in [('setup.xml',['info',p,'--xml'],'setup'),('header.txt',['info',p],'header')]:
            if not(d/name).exists():write(d/name,work8(d,log,argv,metadata=True))
        raw=read(d/'setup.xml')
        im,=ETree.fromstring(raw.decode('utf-16',errors='strict'if not len(raw)%2 else'ignore').split('</WIM>')[0]+'</WIM>').findall('IMAGE')
        entry=im.find('WINDOWS')
        ok(im.get('INDEX')=='1'and im.findtext('FLAGS')==entry.findtext('EDITIONID')=='IoTEnterprise'and entry.findtext('VERSION/BUILD')=='29716'and entry.findtext('VERSION/SPBUILD')=='1001'and entry.findtext('ARCH')=='9'and entry.findtext('INSTALLATIONTYPE')=='Client','identity in setup')
        ok([e.text for e in entry.findall('LANGUAGES/LANGUAGE')]==['zh-CN']and entry.findtext('LANGUAGES/DEFAULT')=='zh-CN','zh-CN only')
        ok(im.findtext('NAME')==im.findtext('DISPLAYNAME')=='Windows 11 IoT Enterprise'and im.findtext('DISPLAYDESCRIPTION')==im.findtext('DESCRIPTION')=='S2C 29716.1001 Server conversion - zh-CN','desktop')
        if kind=='esd':ok(re.search(rb'(?im)^Compression\s*:\s*LZMS\b',read(d/'header.txt')),'LZMS')
        print(utc(),kind,'comparing all files and groups',flush=True)
        table,ih=audit.inventory(d,p)
        results=comparison8(label,kind,table,ih,plan,doc,basew)
        differences=persistence(d,'preservation.json',results)
        print(utc(),'verified projection',results['filesAfter'],results['rolePackages'],results['kept'],flush=True)
        stream=readback8(d,p,plan['inputs'])
        if basew:ok(stream==j(w/'readback.json',basew['readback']),'all changed data')
        verified=persistence(d,'readback.json',stream)
        ok(h(p)==a['sha256']and stream[SHELL]['sha256']==ARKE8,'stable readback')
    record=dict(label=label,format=kind,image=str(p),imageSha256=a['sha256'],bytes=a['bytes'],source=ln.ORIG,converted=ln.ORIG3,directInput=doc['sha256'],pre=plan['pre'],profile=r['profile'],servicing=SERV,winre=RECOVERY['sha256'],assembled=pin,stage=b['stage'],plan=b['plan'],commands=17,addedCabs=2,batch=r['batch'],pair=plan['pair'],inventorySha256=ih,proof=differences,readback=verified,setupXml=h(d/'setup.xml'),verifier=h(Path(__file__)),nativePanel=True,aboutHidden=True,previewExpiryUnchanged=True,roleFiles=1078,installationTested=False)
    receipt=persistence(d,'verified.json',record)
    print(utc(),'verified',kind,a['sha256'],'receipt',receipt,flush=True)
if __name__=='__main__':check(*sys.argv[1:])
