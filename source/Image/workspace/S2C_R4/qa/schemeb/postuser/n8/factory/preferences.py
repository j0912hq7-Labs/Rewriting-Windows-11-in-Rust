"""Policies for the private N8 SOFTWARE and Default-user exports only."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from base8 import *
import catalog
ok(h(R/'tools/offline_hive.py')=='7c857a572c900eea404c7d2a9f56f0187c5b894f800da1a48edb1f596c6bcf0c','offline reader')
sys.path.insert(0,str(R/'tools'))
from offline_hive import Hive
ADMX={
'WindowsDefenderSecurityCenter.admx':'31ad065882f4081825b8aa1be5b6173b0640c7c9ea63a4b4e41f600fb78ef60f',
'AppPrivacy.admx':'2a99e832c9ee5418afe84549401726f86ef0e596016bd5820dc34b0d020cf8cc',
'WindowsCopilot.admx':'5b75f3c022ba5e83c8a7fdf96c738919be738fa97109e144c44d71637025f200',
'AppxPackageManager.admx':'06d8bb126f625ad720e0d9750b8e8548dc0d65b9a3264983d5fe5e07113086f5',
'WindowsUpdate.admx':'e691d6b5a3c3a94fc94e1f1e3bf86162bb0242be5aad669561eacf18a3eaac9f'}
BASELINE={'SOFTWARE':'51bb7a4368fa2de043e7f93cb97b477fb3cead413e4c3a48cc769981515d223f',
'NTUSER.DAT':'d11db77b8366d649ba7b371d69345efdeb7858aaf9594406d7474a6c94d06150'}
EX=r'Microsoft\Windows\CurrentVersion\Policies\Explorer'
UX=r'Policies\Microsoft\Windows Defender Security Center'
AI=r'Policies\Microsoft\Windows\WindowsAI'
PRIV=r'Policies\Microsoft\Windows\AppPrivacy'
PKG=r'Policies\Microsoft\Windows\Appx\RemoveDefaultMicrosoftStorePackages'
WU=r'Policies\Microsoft\Windows\WindowsUpdate'
CHS=r'Software\Microsoft\InputMethod\Settings\CHS'
SHARED=r'Software\Microsoft\InputMethod\Settings\Shared'
SECTIONS=['Account protection','App and Browser protection','Device performance and health','Device security','Emerging risks','Family options','Firewall and network protection','Virus and threat protection']
def policies():
    index={}
    for f,pin in ADMX.items():
        raw=extract(POL+f,pin)
        xml=ET.fromstring(raw)
        for node in xml.iter():
            if node.tag.endswith('}policy'):index[node.get('name')]=node
    panels=sorted([p.get('key').split('\\')[-1]for p in index.values() if p.get('valueName')=='UILockdown'and p.get('key','').lower().startswith('software\\'+UX.lower()+'\\')and p.get('class')=='Machine'and [i.get('value')for i in p.findall('./{*}enabledValue/{*}decimal')]==['1']])
    ok(panels==SECTIONS,'29716 panel identities '+str(panels))
    for pol,k,v in [('AllowRecallEnablement',AI,'AllowRecallEnablement'),('RemoveMicrosoftCopilotApp',AI,'RemoveMicrosoftCopilotApp'),('DisableUXWUAccess',WU,'SetDisableUXWUAccess'),('Systray_HideSystray',UX+'\\Systray','HideSystray'),('RemoveDefaultMicrosoftStorePackages',PKG,'Enabled')]:
        item=index[pol];ok(item.get('key').lower()=='software\\'+k.lower()and item.get('valueName')==v and item.get('class')in ('Both','Machine'),pol)
    privacy=index['LetAppsAccessSystemAIModels']
    ok(privacy.get('key').lower()=='software\\'+PRIV.lower() and any(x.get('valueName')=='LetAppsAccessSystemAIModels'and any('ForceDeny'in u.get('displayName','')and u.find('./{*}value/{*}decimal').get('value')=='2'for u in x.findall('./{*}item')) for x in privacy.findall('.//{*}enum')),'matching 29716 model permissions')
    pubs={n.get('id'):n.get('key').split('\\')[-1]for n in index['RemoveDefaultMicrosoftStorePackages'].iter()if n.get('valueName')=='RemovePackage' and n.get('key','').lower().startswith('software\\'+PKG.lower()+'\\')}
    ok(len(pubs)==25 and pubs['Copilot']=='Microsoft.Copilot_8wekyb3d8bbwe'and pubs['MicrosoftOfficeHub']=='Microsoft.MicrosoftOfficeHub_8wekyb3d8bbwe',pubs)
    # The in-box policy is a multi-selection. Preserve every other checkbox.
    prefs=[(EX,'SettingsPageVisibility',catalog.policy()[1]),(WU,'SetDisableUXWUAccess',1),
           (AI,'AllowRecallEnablement',0),(AI,'RemoveMicrosoftCopilotApp',1),(PRIV,'LetAppsAccessSystemAIModels',2),
           (UX+'\\Systray','HideSystray',1)]
    prefs.extend((UX+'\\'+n,'UILockdown',1)for n in panels)
    prefs.extend((PKG+'\\'+p,'RemovePackage',int(title in {'Copilot','MicrosoftOfficeHub'}))for title,p in sorted(pubs.items()))
    prefs.append((PKG,'Enabled',1))
    return prefs
def keep(which):
    if which=='NTUSER.DAT':
        return [(CHS,'Enable Cloud Candidate',0),(r'Software\Policies\Microsoft\Windows\WindowsCopilot','TurnOffWindowsCopilot',1),
         (r'Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced','ShowCopilotButton',0)]
    return [(AI,'DisableAIDataAnalysis',1),(AI,'DisableClickToDo',1),(AI,'ConfigureAgentConnectors',2),(AI,'DisableSettingsAgent',1),(AI,'AllowRecallExport',0),
       (r'Microsoft\Windows\CurrentVersion\Policies\System','EnableLUA',0),(UX+'\\Notifications','DisableNotifications',None),
       (UX+'\\Notifications','DisableEnhancedNotifications',None),(r'Microsoft\Windows\CurrentVersion\Run','SecurityHealth',r'%windir%\system32\SecurityHealthSystray.exe'),
       (r'Policies\Microsoft\Windows\Windows Search','AllowCloudSearch',0),(r'Policies\Microsoft\Windows\Windows Search','DisableWebSearch',1),
       (r'Policies\Microsoft\Windows\CloudContent','DisableWindowsConsumerFeatures',1),(r'Policies\Microsoft\Windows\CloudContent','DisableCloudOptimizedContent',1)]
def apply(name,src,output,targets):
    ok(h(src)==BASELINE[name],'prior hive')
    outcheck(output)
    with Hive(src)as hv:
        for k,n,v in keep(name):ok(hv.get(k,n)==v,('baseline',k,n))
        for key,n,v in targets:
            ok((name=='SOFTWARE' and (key==EX or key.startswith('Policies\\')))or (name=='NTUSER.DAT'and key in (CHS,SHARED)),'scope '+key)
            current=hv.get(key,n)
            if n=='SettingsPageVisibility':ok(current==catalog.policy()[0],'original visibility')
            else:ok(current in(None,v),('before',key,n,current))
            if current==v:continue
            elements=key.split('\\')
            for i in range(1,len(elements)+1):
                p='\\'.join(elements[:i])
                with hv.key(p,optional=True)as exists:
                    if exists:continue
                with hv.key(p,create=True):pass
            hv.set(key,n,v)
        proof=hv.export(output)
    with Hive(output)as hv:
        for k,n,v in targets+keep(name):ok(hv.get(k,n)==v,('persistence',k,n))
    ok(h(src)==BASELINE[name]==proof['original'] and h(output)==proof['new']and h(src)!=h(output),'hive changed')
    return proof
def main(label):
    d=variant(label)
    report=j(d/'catalog/report.json')
    ok(report['pages']==catalog.policy()[1],'navigation')
    entries=base()['inputs']
    plan=policies()
    dest=mkdir(d/'preferences')
    entries_out={}
    for loc,prefs in ((M,plan),(U,[(SHARED,'Enable Cloud Candidate',0)])):
        f=Path(entries[loc]['path']);ok(f==F/'feedback01'/Path(loc).name,loc)
        entries_out[loc]=apply(f.name,f,dest/f.name,prefs)
    proof=write(dest/'changes.json',dict(utc=utc(),changes=entries_out,admx=ADMX,source=h(Path(__file__)),catalog=h(d/'catalog/report.json'),kept={a:keep(a)for a in BASELINE}))
    print(utc(),proof,[(x,len(y['operations']))for x,y in entries_out.items()])
if __name__=='__main__':main(*sys.argv[1:])
