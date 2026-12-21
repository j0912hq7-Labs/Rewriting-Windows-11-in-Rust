"""Native feature actions, built-in msinfo32 through Arke, and policy-based About visibility. No changes to system resources or preview dates."""
from pathlib import Path
import sys,xml.etree.ElementTree as ET
sys.path.insert(0,str(Path(__file__).resolve().parent))
from profile7 import *
NAV=HOME/'native8'
VIS=r'Microsoft\Windows\CurrentVersion\Policies\Explorer'
HIDE='SettingsPageVisibility'
QOS=r'ControlSet001\Services\storqosflt'
ABOUT='SettingsPageAbout'
NATIVE=r'%windir%\system32\OptionalFeatures.exe'
OLD=r'%windir%\system32\ServerManager.exe -arw'
ARCHIVE8='7baaa34b9e9e90140776e064d31e14ec19a65f9cdeece9085b9b205451a9c5d1'
ok(h(HOME/'profile7.py')=='892ba17383d562d63e927b207e375ecf21e524af8d20361a2a9073b56fee127a' and j(SV/'sv05/stage.json',ARCHIVE8)==REF5,'input program')
SPEC8=j(P/'argus8/expiry7/about.json','d6b0b50a6bfdcdf4c57ae68ebf35974cc516f909670c2970f8796289193f67ad')
ok(h(P/'search8/hv7-planning/service-links.json')=='b358a4fb2fe7209ae868a118f3f8f4abde52ffe68f6083102ba93c5e5c36528b','service dependencies')
def actions(loc,raw):
    task=loc==programs.TASK;ok(task or loc in catalog.NAMES,'routing scope')
    key='sh:command' if task else 'DeepLink'
    def enclose(value):return ('<'+key+'>'+value+'</'+key+'>').encode('ascii')
    ok(raw.count(enclose(OLD))==raw.count(enclose(NATIVE))==1 and b'S2CFeatures.exe'not in raw,'native reference and conditional alternate')
    replaced=raw.replace(enclose(OLD),enclose(NATIVE))
    ok(replaced.count(enclose(NATIVE))==2,'both paths use native')
    a=ET.fromstring(raw);b=ET.fromstring(replaced)
    ok(len(list(a.iter()))==len(list(b.iter())),'native schema')
    diff=[]
    for one,two in zip(a.iter(),b.iter(),strict=True):
        ok(one.tag==two.tag and one.attrib==two.attrib and one.tail==two.tail,'unrelated route')
        if one.text!=two.text:diff.append([one.text,two.text])
    ok(diff==[[OLD,NATIVE]],'one alternate only')
    gone=[];wanted=[]
    if task:
        updated=replaced
    else:
        def keep(m):
            item=m.group(); node=ET.fromstring(item)
            ident=node.findtext('Filename')
            isabout=any(child.text==ABOUT and child.tag in ('Node','PageID') for child in node.iter())
            ok(ident and isabout==(ABOUT.encode()in item),'page id')
            if isabout:
                gone.append(ident);return b''
            wanted.append(item);return item
        updated=catalog.block.sub(keep,replaced)
        ok(len(gone)==len(set(gone))==18 and len(b)==len(gone)+len(wanted),'about records')
        ok(len(ET.fromstring(updated))==len(wanted)and [k.group()for k in catalog.block.finditer(updated)]==wanted,'all other blocks')
    for n in (b's2cfeatures.exe',b's2c-featctl.exe',b'servermanager.exe',b'settingspageabout',b'ms-settings:about'):
        ok(n not in updated.lower(),'stale entry '+repr(n))
    ok(updated.count(enclose(NATIVE))==2,'final feature routes')
    return updated,dict(source=digest(raw),changed=diff,entries=len(ET.fromstring(updated)),excluded=gone,bytes=len(updated),sha256=digest(updated))
def resources():
    catalog.extract=programs.extract=input3
    buf,rec=programs.project()
    sources={programs.TASK:buf}
    for loc in catalog.NAMES:
        file,n=fb.select(loc)
        ok(n==BASE5['catalog'][loc],'baseline settings catalog')
        sources[loc]=file
    routes={};removed=set()
    for loc,data in sources.items():
        ok(digest(data)==REF5['rows'][loc]['sha256'],'prior policy projection')
        updated,info=actions(loc,data)
        target=NAV/Path(loc).name
        if not target.exists():write(target,updated)
        ok(h(target)==info['sha256'] and target.read_bytes()==updated,'saved resources')
        routes[loc]=info
        if loc!=programs.TASK:
            if removed:ok(set(info['excluded'])==removed,'same About entries')
            removed.update(info['excluded'])
    return routes
def amend(hive,location):
    if location==M:
        prior=hive.get(VIS,HIDE)
        ok(prior and prior.startswith('hide:')and len(prior)>700,'Settings policy must already be present')
        leaves=prior[5:].split(';')
        ok('about' not in leaves and all(n not in leaves for n in ['optionalfeatures','appsfeatures','powersleep']),'visible features and power')
        hive.set(VIS,HIDE,prior.rstrip(';')+';about')
    elif location==SYS:
        with Hive(SR/'SYSTEM')as oem:
            start=oem.get(QOS,'Start')
            ok(start==2 and hive.get(QOS,'Start')in(2,4)and hive.get(QOS,'Type')==oem.get(QOS,'Type')==2,'original storage filter')
            hive.set(QOS,'Start',start)
    else:raise ValueError(location)
def verify(hive,location):
    if location==M:
        text=hive.get(VIS,HIDE)
        ok(text.startswith('hide:')and text.endswith(';about')and text[5:].split(';').count('about')==1,'about')
        ok(all(n not in text[5:].split(';')for n in ('optionalfeatures','appsfeatures','powersleep')),'unrelated pages')
        for path in programs.ROOTS:ok(hive.get(path,programs.VALUE)==programs.URL,'native tasks registration')
        ok(hive.get(r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA')==0,'original answer')
        ok(hive.read(r'Policies\Microsoft\WindowsStore','AutoDownload')is None,'Store download policy')
    if location==SYS:ok(hive.get(QOS,'Start')==2,'storage filter')
def model():
    if not NAV.exists():mkdir(NAV)
    routes=resources()
    edits={}
    for loc in [M,SYS]:
        row=REF5['rows'][loc]
        path=Path(row['source']);ok(h(path)==row['sha256'],'fixture')
        with Hive(path)as hive:
            amend(hive,loc);edit=hive.export(NAV/Path(loc).name)
        with Hive(NAV/Path(loc).name)as hive:verify(hive,loc)
        ok(len(edit['operations'])==1 and edit['original']==row['sha256'],'one change')
        edits[loc]=edit
    out=dict(utc=utc(),recipe=h(Path(__file__)),origin=ARCHIVE8,modelOnly=True,visibleAboutPage=False,systemInformation='msinfo32.exe',featureLauncher=NATIVE,previewTermUnchanged=True,registry=edits,routes=routes)
    print(utc(),'native',write(NAV/'model.json',out),flush=True)
if __name__=='__main__':model()
