"""Offline Server image recipe for a shared WebView2 install without the separate updater.
Scope is the one private converted image. No host registry, system service, shell task or mounted image is opened.
"""
from pathlib import Path
import sys,copy
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'factory'))
from base8 import *
BASE=V/'server/sv04'
ORIGIN='b7be86c159e98bca89c4ff9f507d9a821989622ab053b0676da5a6dddbff31aa'
PREV=j(BASE/'profile/verified.json',ORIGIN)
MAP='324fc0e3c496224d77c625677ca2995eb3752bac2bb98f7156d66999c91aac3a'
SOURCE=j(BASE.parent/'mapping5.json',MAP)
ok(SOURCE['source']==ORIGIN and SOURCE['script']==h(BASE.parent/'maps5.py'),'registry provenance')
APPROOT=r'Wow6432Node\Microsoft\EdgeUpdate'
ARP=r'Wow6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
UPDATER='{F3C4FE00-EFD5-403B-9569-398A20F1BA4A}'
WEBVIEW='{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
PREFIXES=[APPROOT+'\\'+branch+'\\'for branch in ('Clients','ClientState')]
SERVICES=[r'ControlSet001\Services\edgeupdate'+s for s in ('','m')]
APPKEY=ARP+'\\Microsoft Edge Update'
DROP={M:[APPKEY]+[k+UPDATER for k in PREFIXES],SYS:SERVICES,U:[]}
ATTRIBUTES=SOURCE['found'][M][APPROOT]
REQUIRED='142.0.3595.90'
CANDIDATE='1.3.207.5'
TREE='/Program Files (x86)/Microsoft/EdgeUpdate'
WEB='/Program Files (x86)/Microsoft/EdgeWebView'
ok(ATTRIBUTES=={'path':r'X:\Program Files (x86)\Microsoft\EdgeUpdate\MicrosoftEdgeUpdate.exe','version':CANDIDATE,'UninstallCmdLine':r'"X:\Program Files (x86)\Microsoft\EdgeUpdate\MicrosoftEdgeUpdate.exe" /uninstall'},'optional updater attributes')
def expect(hive,loc,*,before):
    if loc==M:
        for k in PREFIXES:
            ok(set(hive.children(k[:-1]))==({WEBVIEW,UPDATER}if before else {WEBVIEW}),'only updater product removed')
            ok(hive.get(k+WEBVIEW,'pv')==REQUIRED,'WebView registration preserved')
            for n,v in SOURCE['found'][M][k+WEBVIEW].items():
                ok(hive.get(k+WEBVIEW,n)==v,'WebView paths preserved')
        ok(hive.get(ARP+'\\Microsoft EdgeWebView','DisplayVersion')==REQUIRED,'runtime retained')
        for name,value in ATTRIBUTES.items():
            ok(hive.get(APPROOT,name)==(value if before else None),'updater property '+name)
    for k in DROP[loc]:
        if before:
            ok(hive.children(k)==[],'known leaf only')
            if loc==M:
                ok(hive.get(k,'DisplayVersion'if k==APPKEY else 'pv')==CANDIDATE,'known optional version')
            elif loc==SYS:
                ok(hive.get(k,'Start')==4 and hive.get(k,'ImagePath')==SOURCE['found'][SYS][k]['ImagePath'],'only original unused services')
        else:
            with hive.key(k,optional=True)as value:ok(value is None,'retired updater registration')
def apply(hive,loc):
    expect(hive,loc,before=True)
    if loc==M:
        for name in sorted(ATTRIBUTES):hive.remove(APPROOT,name)
    for key in DROP[loc]:hive.remove_key(key)
    expect(hive,loc,before=False)
def review(proof,fb):
    reference=copy.deepcopy(proof)
    for loc in (M,U,SYS):
        delta=[dict(key=APPROOT,name=n,before=dict(type=1,data=ATTRIBUTES[n]),after=None)for n in sorted(ATTRIBUTES)]if loc==M else []
        delta.extend(dict(key=k,removed_key=True)for k in DROP[loc])
        expected=PREV['changes'][loc]['operations']
        ok(proof['changes'][loc]['operations']==expected+delta,'all previous changes plus selected updater only '+loc)
        reference['changes'][loc]['operations']=expected
    fb.verifydelta(reference)
    proof['feedback']=reference['feedback']
    proof['runtime']=dict(policy='Keep WebView2 registration and payload. Omit the standalone updater.',mapped=MAP,version=REQUIRED,product=WEBVIEW,remove=UPDATER,tree=TREE,code=h(Path(__file__)),reference=ORIGIN)
def verify_files(old,now,key):
    branch=lambda path,tree:{k for k in tree if k==key(path)or k.startswith(key(path)+'\\')}
    out=branch(TREE,old)
    ok(len(out)==105 and sum(old[k][7][0][2]for k in out)==10163524 and not branch(TREE,now),'complete updater file inventory')
    ok(not any('edgeupdate'in k.lower()or 'edge update' in k.lower() for k in now),'no other updater paths')
    kept=branch(WEB,old)|branch('/Program Files (x86)/Microsoft/EdgeCore',old)
    ok(len(kept)>100 and any(k.endswith('msedgewebview2.exe')for k in kept)and all(old[k][7]==now[k][7] and old[k][4]==now[k][4]for k in kept),'runtime payload and shared dependency data')
    return dict(excludedCount=len(out),excludedList=digest(enc(sorted(out))),remainingSharedPaths=len(kept),retainedList=digest(enc(sorted(kept))),policy=h(Path(__file__)))
