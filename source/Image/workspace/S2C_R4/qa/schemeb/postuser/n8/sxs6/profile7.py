"""Recreate desktop integration from the original 29716 conversion, with the XPS source, tested sign-in policy and feature links. No installed image or test WIM as input."""
from pathlib import Path
import sys, re, xml.etree.ElementTree as xml
HOME=Path(__file__).resolve().parent
sys.path.insert(0,str(HOME.parent/'server'))
from prepareplain5 import *
ROOT=HOME/'production'
HERE6=ROOT/'profile'
INTER=HERE6/'base'
DERIVED=ROOT/'wim/install.wim'
PLAN6='8159ee0bd59abc78c81ae32b6e6a0432b1200c94308c9a8554ef2de16c690f63'
SOURCE6=j(ROOT/'exported.json',PLAN6)
ok(SOURCE6['app']['program']==h(HOME/'project6.py') and SOURCE6['plan']=='c671067a51d3fa43d63c4da95eb5feef80c391626bf3b0f758c2dd84605a4516','layout')
SCHEME=j(ROOT/'selection.json',SOURCE6['plan'])
ok(SCHEME['source']==SOURCE2 and SCHEME['origin']==ln.ORIG and SCHEME['app']==SOURCE6['app'],'identity')
LINKS=j(ROOT/'layout.json',SCHEME['layout'])
ok(len(LINKS['aliases'])==162 and len(LINKS['directories'])==15 and SOURCE6['stats']==LINKS['stats'],'scope')
ok(h(SV/'svplain5.py')=='cbb13aeeabd2a30d2516a74d784fe2b37cdd1db1e8862708634b7c6fc7a2afa2' and h(SV/'prepareplain5.py')=='bbbe12922c85454f9db40fa82907d6b549bb2e198634feb81e40ae38a6bc5e0e' and h(V/'factory/stage.py')=='cfd5a0c8288f3d923949f46dba61b4d13037c93acc3eacbab7a04825309a03cd','recipe')
TEMPLATE='7baaa34b9e9e90140776e064d31e14ec19a65f9cdeece9085b9b205451a9c5d1'
REF5=j(SV/'sv05/stage.json',TEMPLATE)
BASE5=j(SV/'sv05/profile/verified.json','98ca88fe15f76fa6c13769fa04abd38d0a6feff72567e857e2a397064eeccef8')
ok(BASE5['generator']==REF5['profileScript']==h(SV/'svplain5.py') and REF5['pair']==base()['pair'] and REF5['directInput']==SOURCE2 and REF5['binding']==BIND,'reference recipe')
SHELLTEST='94896cdca24af47f3cc3187d1efa0b1a7df3e12ade89123186792a6f4b9e160e'
j(P/'search8/shell6/verified.json',SHELLTEST)
MANAGER=r'Policies\Microsoft\Windows\Server\ServerManager'
LOCAL=r'C:\Program Files\S2C\Features\XPS'
LAUNCH=r'C:\Program Files\S2C\S2CFeatures.exe'
VALUES={(SERVICING,'LocalSourcePath'):dict(type=2,data=LOCAL),(MANAGER,'DoNotOpenAtLogon'):dict(type=4,data=1)}
FEATURES=S2C+'/Features'
XPS=FEATURES+'/XPS'
PANEL6=S2C+'/S2CFeatures.exe'
XR=Path('D:/_s2c_r4_qa_20261218/lang-repo/FOD29716')
CABS={'FoDMetadata_Client.cab':'38d7cbc1abe50f608178833653f2440b3b0b9d5762e72b65a1f86d6bb941061f',
'Microsoft-Windows-Xps-Xps-Viewer-Opt-Package~31bf3856ad364e35~amd64~~.cab':'34de24798975098ef17e293d6fba0036deea420f6fd05ba3c398e5339a5ceaeb'}
ok('C:'+XPS.replace('/','\\')==LOCAL and 'C:'+PANEL6.replace('/','\\')==LAUNCH,'destinations')
def check_hive(path,pin):
    ok(h(path)==pin,'offline SOFTWARE')
    with Hive(path)as hv:
        runtime.expect(hv,M,before=False);fb.verify(hv)
        for (key,name),v in VALUES.items():ok(hv.read(key,name)==v,'persisted '+name)
        for key in programs.ROOTS:ok(hv.get(key,programs.VALUE)==programs.URL,'tasks')
        for n,v in T0['edition'].items():ok(hv.get(r'Microsoft\Windows NT\CurrentVersion',n)==v,'edition')
        ok(hv.get(r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA')==0,'answer compatibility')
        ok(hv.read(r'Policies\Microsoft\WindowsStore','AutoDownload')is None,'store')
    ok(h(path)==pin,'immutable')
def route(loc,raw):
    old=REF5['rows'][loc]
    ok(digest(raw)==old['sha256'],'input resource '+loc)
    tag='sh:command' if loc==programs.TASK else 'DeepLink'
    def wrap(t):return ('<'+tag+'>'+t+'</'+tag+'>').encode('ascii')
    targets=[r'%windir%\system32\OptionalFeatures.exe',r'%windir%\system32\ServerManager.exe -arw']
    for ident in [b'{91BA8E01-F854-4418-A108-E63323DDAE60}',b'{7F8B6C83-2A89-47A0-B334-AA58D042CDEC}']:
        ok(raw.count(ident)==2,'conditional Windows feature entry')
    ok(all(raw.count(wrap(x))==1 for x in targets),'two conditional commands')
    token=wrap('&quot;'+LAUNCH+'&quot;')
    new=raw.replace(wrap(targets[0]),token).replace(wrap(targets[1]),token)
    ok(new.count(token)==2 and b'servermanager.exe' not in new.lower()and b'optionalfeatures.exe' not in new.lower(),'routes')
    a=xml.fromstring(raw);b=xml.fromstring(new)
    ok(len(list(a.iter()))==len(list(b.iter())) and a.tag==b.tag,'schema')
    delta=[]
    for one,two in zip(a.iter(),b.iter()):
        ok(one.tag==two.tag and one.attrib==two.attrib and one.tail==two.tail,'non-command field')
        if one.text!=two.text:delta.append((one.text,two.text))
    ok(sorted(delta)==sorted((t,'"'+LAUNCH+'"')for t in targets),'only feature actions')
    out=HERE6/Path(loc).name
    return dict(path=str(out),reference=digest(raw),sha256=write(out,new),bytes=len(new),actions=delta)
def build():
    if not HERE6.exists():mkdir(HERE6)
    if not INTER.exists():mkdir(INTER)
    ok(not(HERE6/'verified.json').exists() and h(DERIVED)==SOURCE6['wim'],'fresh image')
    catalog.extract=programs.extract=input3
    raw,rec=programs.project()
    blobs={programs.TASK:raw};files={}
    for loc in catalog.NAMES:
        data,desc=fb.select(loc)
        files[loc]=desc;blobs[loc]=data
    ids=sorted(set.union(*(set(v['dropped'])for v in files.values())))
    ok(ids==BASE5['exclude']and len(ids)==186 and len(rec['kept'])==9,'same filters')
    # Resume only if the previous local file is byte-identical to this projection.
    routes={}
    for loc,raw in blobs.items():routes[loc]=route(loc,raw)
    changes={}
    for loc in (U,SYS,M):
        dest=INTER if loc==M else HERE6
        z=settings(dest,loc)
        ok(z['original']==BASE5['changes'][loc]['original']and z['operations']==BASE5['changes'][loc]['operations'],'recreated from original '+loc)
        changes[loc]=z
    soft=HERE6/'SOFTWARE'
    with Hive(INTER/'SOFTWARE')as hv:
        for (key,name),val in VALUES.items():
            ok(hv.read(key,name)is None,'fresh value '+name)
            apply_value(hv,key,name,val)
        edit=hv.export(soft)
    ok(len(edit['operations'])==2 and edit['original']==changes[M]['new'],'two specific servicing policies')
    check_hive(soft,edit['new'])
    for file,pin in CABS.items():ok(h(XR/file)==pin,'XPS '+file)
    ok(sum((XR/file).stat().st_size for file in CABS)==4059681,'only XPS and metadata')
    proof=dict(utc=utc(),label='sv07',recipe=h(Path(__file__)),converted=ln.ORIG3,server=ln.ORIG,export=PLAN6,reference=TEMPLATE,verification=SHELLTEST,base=changes,programs=rec,catalog=files,excluded=ids,routes=routes,policies=edit,cabinets=CABS,actualSource=LOCAL,desktop=LAUNCH,definition='regenerated from conversion inputs, no installed state imported')
    print(utc(),write(HERE6/'verified.json',proof),flush=True)
if __name__=='__main__':build()
