"""Verify file identity, all paths/streams/ACLs/hardlinks, and each modified file in the result."""
from pathlib import Path
import sys,gzip,collections
sys.path.insert(0,str(Path(__file__).resolve().parent))
from base8 import *
import compose as project
prior=project.prior
def examine_header(d,p,kind):
    data=project.cmd(d,'setup_info',['info',p,'--xml'],capture=True)
    r=ET.fromstring(data);img,=r.findall('IMAGE')
    win=img.find('WINDOWS')
    ok(img.get('INDEX')=='1'and win.findtext('VERSION/BUILD')=='29716'and win.findtext('VERSION/SPBUILD')=='1001'and win.findtext('ARCH')=='9'and win.findtext('INSTALLATIONTYPE')=='Client','version')
    ok(img.findtext('FLAGS')==win.findtext('EDITIONID')=='IoTEnterprise'and [e.text for e in win.findall('LANGUAGES/LANGUAGE')]==['zh-CN']and win.findtext('LANGUAGES/DEFAULT')=='zh-CN','SKU')
    ok(img.findtext('NAME')==img.findtext('DISPLAYNAME')==img.findtext('DISPLAYDESCRIPTION')=='Windows 11 IoT Enterprise'and img.findtext('DESCRIPTION')=='S2C 29716.1001 zh-CN','display')
    header=project.cmd(d,'header',['info',p],capture=True)
    if kind=='esd':ok(re.search(rb'(?im)^Compression\s*:\s*LZMS\b',header),'LZMS')
    write(d/'setup.xml',data);write(d/'header.txt',header)
def inventory(d,image):
    inv=d/'wim-inventory.jsonl.gz'
    if not inv.exists():
        mod=prior.module(prior.INVENTORY)
        ok(mod.TOOL==tool(),'inventory binary')
        outcheck(inv)
        with inv.open('xb')as f,gzip.GzipFile(fileobj=f,mode='wb',compresslevel=3,mtime=0) as gz:
            for row in mod.entries(image):
                gz.write(prior.compare.rawrow(row))
    return inv,h(inv)
def eq(prior_folder,old_pin,inv,invpin,new):
    old,ga,ha=prior.compare.read_inventory(prior_folder/'wim-inventory.jsonl.gz',old_pin)
    now,gb,hb=prior.compare.read_inventory(inv,invpin)
    key=prior.compare.key
    ok(old.keys()==now.keys() and len(old)==128764,'all paths')
    allowed={key(k):v for k,v in new.items()}
    catalogs={k for k in allowed if k.startswith(key(UI))}
    aliases={}
    for k in catalogs:
        family=ga[old[k][2]]
        ok(len(family)==2,'two names '+k)
        store,=family-{k}
        ok(store.startswith('\\windows\\winsxs\\')and store.endswith('\\'+Path(k).name),'store link '+k)
        aliases[k]=store
    ok(len(ga)==len(gb)+len(aliases),'only expected link splits')
    store_names=set(aliases.values())
    changed=[];dates=[];issues=[];protected=collections.Counter()
    def issue(k,field):
        if len(issues)<12:issues.append([k,field])
    for k,a in old.items():
        b=now[k]
        if a[:2]!=b[:2] or a[4:6]!=b[4:6] or a[8:]!=b[8:]:issue(k,'names / attributes / ACL / tag')
        if k in catalogs or k in store_names:
            if b[2]!=0 or b[3]!=1:issue(k,'independent catalogs')
        elif a[3]!=b[3] or ga.get(a[2],{k})!=gb.get(b[2],{k}):issue(k,'link membership')
        if a[6]!=b[6]:
            if k not in allowed:issue(k,'timestamp')
            else:dates.append(k)
        if a[7]!=b[7]:
            changed.append(k)
            if k not in allowed:issue(k,'unexpected content')
            elif b[7]!=[['Unnamed data stream:','0x'+allowed[k]['sha1'],allowed[k]['bytes']]]:issue(k,'wrong content')
        if not a[1]&16:
            for root in ('winsxs','servicing\\packages','system32\\driverstore','inputmethod','system32\\inputmethod','ime','system32\\ime','fonts'):
                if k.startswith('\\windows\\'+root+'\\'):protected[root]+=1
    ok(not issues,issues)
    ok(sorted(changed)==sorted(allowed),'stream changes '+str(changed))
    ok(protected['winsxs']==59763 and protected['servicing\\packages']==5046 and protected['system32\\driverstore']==2782,dict(protected))
    return dict(pathCount=len(old),unchangedStreams=len(old)-len(changed),sameACLs=len(old),changed=changed,dates=dates,protected=dict(protected),linksBefore=len(ga),linksAfter=len(gb),detachedCatalogCopies=aliases,inventoryDigest=hb,comparisonDigest=ha)
def verify_readback(d,p,plan):
    test={}
    for logical in sorted(set(plan['new'])|{SHELL,M,U,SYS,ANSWER,ARGUS,'/Windows/SysWOW64/Taskmgr.exe','/Windows/SysWOW64/explorer.exe','/Windows/System32/rex-ext-host.exe',prior.WINRE,SEC}):
        if logical==prior.WINRE:expected=plan['winre']['sha256']
        elif logical==SEC:expected='7ecbbd663b816dc87c494cd28b8b98465e896bed726703648ea4abf13ffe2471'
        else:expected=plan['inputs'][logical]['sha256']
        engine=hashlib.sha256();size=0
        with sp.Popen([tool(),'extract',p,'1',logical,'--to-stdout'],cwd=d,creationflags=sp.CREATE_NO_WINDOW,stdout=sp.PIPE,stdin=sp.DEVNULL)as run:
            while data:=run.stdout.read(4<<20):size+=len(data);engine.update(data)
            ok(run.wait()==0 and engine.hexdigest()==expected,'readback '+logical)
        if logical!=SEC:ok(size==(plan['winre']if logical==prior.WINRE else plan['inputs'][logical])['bytes'],'length '+logical)
        test[logical]=dict(sha256=engine.hexdigest(),bytes=size)
    return test
def check(label,kind,pin):
    ok(kind in('wim','esd'),'format')
    folder=variant(label);d=folder/kind;w=folder/'wim'
    image=d/('install.'+kind)
    assembly=j(d/'assembled.json',pin)
    ok(not(d/'verified.json').exists(),'result already verified')
    if kind=='esd':
        parent=j(w/'verified.json',assembly['sourceWim'])
        ok(parent['imageSha256']==assembly['source']and parent['label']==label and assembly['bytes']<parent['bytes'],'same source')
        src=j(w/'assembled.json',parent['assembled'])
        refdir=w;refpin=parent['inventorySha256']
    else:
        src=assembly;refdir=BASE;refpin=project.REC['inventorySha256']
    report=j(w/'complete.json',src['plan'])
    r,files,raw,rows=project.sources(label,src['stage'])
    ok(raw==read(w/'changes.wim.txt')and digest(raw)==src['batch']==report['batch']and files==report['inputs']and len(raw.splitlines())==433,'source manifest')
    ok(report['original']['sha256']==SOURCE and report['pair']==r['pair']and report['new']==rows['rows']and report['label']==label,'specific image')
    guard=prior.module(prior.GUARD);guard.AUDIT=w/'cab-guard'
    ok(guard.verify_receipt(guard.AUDIT/src['cabFile'])==src['cabReceipt'],'FoD source receipt')
    with ExitStack() as lock:
        guard.handle(lock,image,False)
        ok(real(image).stat().st_size==assembly['bytes'] and h(image)==assembly['sha256']and assembly['sha256']not in (SOURCE,WIMPIN,prior.N6SHA,prior.N5SHA),'new image')
        if not (d/'verify.command.json').exists():project.cmd(d,'verify',['verify',image])
        prev=j(d/'verify.command.json')
        ok(prev['exit']==0 and prev['command']==[str(TOOL),'verify',str(image)]and prev['log']==h(d/'verify.log'),'WIM integrity')
        if not(d/'setup.xml').exists():examine_header(d,image,kind)
        print(utc(),'inventory, ACL and links',flush=True)
        inv,ih=inventory(d,image)
        diff=eq(refdir,refpin,inv,ih,report['new']if kind=='wim'else {})
        print('comparison',diff['unchangedStreams'],diff['linksAfter'],flush=True)
        print(utc(),'checking physical streams',flush=True)
        streams=verify_readback(d,image,report)
        if kind=='esd':ok(streams==j(w/'readback.json',parent['readback']),'ESD/WIM data equivalence')
        ok(h(image)==assembly['sha256'],'stable verification')
    for key,data in [('preservation.json',diff),('readback.json',streams)]:
        if not(d/key).exists():write(d/key,data)
        ok(j(d/key)==data,key)
    audit={p.name:h(p) for p in d.glob('*.command.json')}
    ok(all(j(d/k)['exit']==0 and j(d/k)['log']==h((d/k).with_name(k.replace('.command.json','.log')))for k in audit),'executed operations')
    doc=dict(created=utc(),label=label,format=kind,image=str(image),imageSha256=assembly['sha256'],bytes=assembly['bytes'],source=SOURCE,winre=prior.WR_SHA,assembled=pin,stage=src['stage'],plan=src['plan'],commands=433,batch=src['batch'],guard=src['cabReceipt'],pair=report['pair'],inventorySha256=ih,proof=h(d/'preservation.json'),readback=h(d/'readback.json'),setupXml=h(d/'setup.xml'),operations=audit,comparand=refpin,verifier=h(Path(__file__)),pilot=label.startswith('pilot'),installationTested=False)
    receipt=write(d/'verified.json',doc)
    print(utc(),'VERIFIED',kind,doc['imageSha256'],'receipt',receipt,flush=True)
if __name__=='__main__':check(*sys.argv[1:])
