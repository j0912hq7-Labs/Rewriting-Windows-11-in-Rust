"""Limit the new visibility delta to a single Windows page and one inbox app policy."""
from pathlib import Path
import sys,copy
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'factory'))
from base8 import *
import preferences,catalog
BASE=P/'n8/server/sv03/profile'
EARLIER='d7b7aeb8cba4faae0fa0864da1ab21bf2153473f91a7a35cedb77d525783a520'
REF=j(BASE/'verified.json',EARLIER)
ok(h(B/'catalog.py')=='c0cae8f519cc47d28e37074021b28704c6adf9656a718d6fd0ca2fb9b59760ea','base search step')
OKIDS={'AAA_SettingsPagePrivacySIUFSettings',*('AAA_SystemSettings_Privacy_'+i for i in ('Change_Feedback_Frequency','Change_Feedback_Frequency-2','Device_Delete_2','Diagnostic_Data_Toggle_2','ImproveInkType_Toggle_2','Telemetry_Viewer_Button','Telemetry_Viewer_Toggle_2','Telemetry_Viewer_Toggle_2-2'))}
KEEP={'AAA_SystemSettings_Input_Touch_EnableVisualFeedback','AAA_SystemSettings_Keyboard_IsKeyAudioFeedbackEnabled','AAA_SystemSettings_Privacy_TailoredExperiences2'}
PAGE='privacy-feedback'
POLICY=catalog.policy()[1]+';'+PAGE
PATH=r'Policies\Microsoft\Windows\Appx\RemoveDefaultMicrosoftStorePackages'
FB=PATH+r'\Microsoft.WindowsFeedbackHub_8wekyb3d8bbwe'
DC=r'Policies\Microsoft\Windows\DataCollection'
APPS=r'Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore'
ok(len(OKIDS)==9 and len(set(REF['exclude']))==177 and not(OKIDS&set(REF['exclude'])) and REF['pages']+';'+PAGE==POLICY and len(set(POLICY[5:].split(';')))==45,'exact page')
def extend(tasks):
    slot=preferences.EX,'SettingsPageVisibility'
    app=FB,'RemovePackage'
    ok(tasks[slot]==dict(type=1,data=REF['pages']) and tasks[app]==dict(type=4,data=0),'source settings')
    tasks[slot]=dict(type=1,data=POLICY)
    tasks[app]=dict(type=4,data=1)
def verify(hv):
    ok(hv.get(preferences.EX,'SettingsPageVisibility')==POLICY,'visibility')
    ok(hv.get(PATH,'Enabled')==hv.get(FB,'RemovePackage')==hv.get(DC,'DoNotShowFeedbackNotifications')==1,'feedback defaults')
    for key in ('InboxApplications','Applications','Staged'):
        ok(not any('windowsfeedbackhub' in name.lower()for name in hv.children(APPS+'\\'+key)),'Appx registration')
def select(name):
    old,desc=catalog.select(name)
    ok(desc==REF['catalog'][name]and old==read(BASE/Path(name).name,desc['sha256']),'original projection')
    def records(data):
        items=list(catalog.block.finditer(data))
        keys=[x.findtext('Filename')for x in ET.fromstring(data)]
        ok(len(items)==len(keys)==len(set(keys)),'stable settings order')
        return {k:m.group()for k,m in zip(keys,items,strict=True)}
    before=records(old)
    paths={key for key,raw in before.items()if any(e.text=='SettingsPagePrivacySIUFSettings' and e.tag in ('Node','PageID')for e in ET.fromstring(raw).iter())}
    relevant={key for key,raw in before.items()if b'privacy-feedback'in raw or b'SettingsPagePrivacySIUFSettings'in raw}
    ok(paths==relevant==OKIDS and KEEP<=set(before),'page match')
    def project(m):
        return b'' if ET.fromstring(m.group()).findtext('Filename')in OKIDS else m.group()
    now=catalog.block.sub(project,old)
    after=records(now)
    ok(list(after.items())==[(k,s)for k,s in before.items()if k not in OKIDS] and not(b'privacy-feedback'in now or b'SettingsPagePrivacySIUFSettings'in now),'only feedback index entries')
    return now,dict(desc,bytes=len(now),sha256=digest(now),remaining=len(after),dropped=sorted(OKIDS|set(desc['dropped'])))
def verifydelta(proof):
    ok(proof['programs']==REF['programs']and proof['pages']==POLICY and set(proof['exclude'])==OKIDS|set(REF['exclude']),'bounded update')
    changes=copy.deepcopy(REF['changes'])
    matched=[]
    for row in changes[M]['operations']:
        k=row['key'],row.get('name')
        if k==(preferences.EX,'SettingsPageVisibility'):row['after']=dict(type=1,data=POLICY);matched.append('page')
        if k==(FB,'RemovePackage'):row['after']=dict(type=4,data=1);matched.append('app')
    ok(sorted(matched)==['app','page'],'matched')
    for loc in (M,SYS,U):ok(proof['changes'][loc]['operations']==changes[loc]['operations'],'unrelated preference '+loc)
    proof['feedback']={'reference':EARLIER,'script':h(Path(__file__)),'key':FB,'page':PAGE,'ids':sorted(OKIDS),'notifications':0,'inboxMatches':0}
if __name__=='__main__':
    sys.path.insert(0,str(Path(__file__).resolve().parent))
    import svplain as prior
    catalog.extract=prior.input3
    for n in catalog.NAMES:print(Path(n).name,select(n)[1]['remaining'])
    print(h(Path(__file__)))
