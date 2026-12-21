"""Recompose the Settings navigation catalog before Windows creates its user databases.
No editing of SQLite/WAL, binary code, AppX registrations, user files or WinSxS."""
from pathlib import Path
import sys,sqlite3
sys.path.insert(0,str(Path(__file__).resolve().parent))
from base8 import *
LIST=P/'visibility/search01/ids.txt'
VIS=P/'visibility/search01/visibility.txt'
PROFILE=Path('C:/_s2c_clean_work/R4/nn7b/src/workspace-explorer/crates/app/src/s2c_shell/settings_search')
CELLS=[
 ('5D052938-DA98-4B1B-A76C-774B04A1E887','ec9039f45672ecb82a92d52e804007e452b93a77b4fdb64ec617435692bd0025',1750),
 ('D6E2A6C6-627C-44F2-8A5C-4959AC0C2B2D','54f82c67027995552e9e48c3d2f2121cc348a1a1c3875d5116bda7ea36735891',1568),
 ('FDB289F3-FCFC-4702-8015-18926E996EC1','6f237a9e873d631c181f655cc0b5dd60438a4f5da8057cb1c631affcb8d09276',1568)]
NAMES={UI+'AllSystemSettings_{'+s+'}.xml':(sha,n)for s,sha,n in CELLS}
PAGES=['privacy-systemaimodels','appactions','security-baseline','security-virusandthreatprotection','security-deviceprotection']
MORE={'AAA_SettingsPagePrivacySystemAIModels','AAA_SystemSettings_CapabilityAccess_SystemAIModels_RecentActivityList',
 'AAA_SettingsPageAppActions','AAA_SystemSettings_DesktopTaskbar_VirtualAssistantsToggle',
 'AAA_SystemSettings_DesktopTaskbar_VirtualAssistantsToggle-2','AAA_SystemSettings_Search_VirtualAssistantsToggle',
 'AAA_SystemSettings_Advanced_BypassMode','AAA_SystemSettings_Advanced_BypassMode-2',
 'AAA_SystemSettings_Start_StartMenuCompanionsList',
 'AAA_SystemSettings_Users_AutomaticSignOnLock',
 'AAA_SettingsGroupDeviceSecurityDetails','AAA_SettingsGroupVirusThreatProtectionDetails',
 'AAA_SettingsPageSecurityBaselineCheck','AAA_SettingsPageSecurityDeviceProtection','AAA_SettingsPageSecurityVirusThreat',
 *('AAA_SystemSettings_Privacy_EnableSmartActionsInSettings'+suffix for suffix in ('','-2','-3','-4'))}
# Retain exact page identities, titles and the other zh-CN and English aliases.
# Only these three resource blocks mix unrelated pages and retired keywords.
SOURCE_KEYS={
 'AAA_SettingsPageDevicesKeyboard':('3435d9b3ef8b2c66b233d6b3f9e4ebf392065df881be007c572ba75254ae2f0e',{'copilot 键'}),
 'AAA_SettingsPageActivate':('d2d8269ae6cfd9cf764edc6d860ee6183afac6e1b792747be14b14967c57b840',{'更新产品密钥','update product key'}),
 'AAA_SettingsPageAccountsPicture':('b19b20bbe4208a284c858377396c8abb692e9b35d2ba1612fb31e358b92fd0fb',
 {'更新图片','更新照片','更新个人资料','update picture','update photo','update profile'})}
MIXED=set(SOURCE_KEYS)
def keywords():
    path=R/'evidence/schemeb/r4nj29716/search-lab/full.db'
    ok(h(path)=='6903c34f8aa8efb4371cd829c208c3bfdf25dd7104d3aa6f188d51caf4227baf','keyword fixture')
    out={}
    with sqlite3.connect(path.as_uri()+'?immutable=1',uri=True) as db:
        db.execute('pragma query_only=on')
        for target,(sha,exclude)in SOURCE_KEYS.items():
            result,=db.execute("select keyword from derivedsynonyms where id=? and instr(keyword,'|')>1",(target,))
            text=result[0];ok(digest(text.encode())==sha and text.endswith('|'),'keyword list '+target)
            words=text.split('|')[:-1]
            ok(len(words)==len(set(words))and exclude<set(words),'aliases '+target)
            retained=[s for s in words if s not in exclude]
            ok(all(x and not re.search(r'更新|update|copilot|[&<>]',x,re.I)for x in retained),'retained terms')
            out[target]=('|'.join(retained)+'|').encode()
    ok(sum(x.count(b'|')for x in out.values())==66,'retained aliases')
    return out
LANG=['AAA_SystemSettings_Language_Add_Profile_Language_Dialog-2','AAA_SystemSettings_Language_Installed_Profiles_Collection','AAA_SystemSettings_Language_CHSPinyinIME_Link']
STOCK={'AAA_SettingsPageRestoreMusUpdate','AAA_SystemSettings_MusUpdate_UpdateActionButton3','AAA_SettingsPageA9','AAA_SettingsPageAIComponents-2','AAA_SettingsPageWindowsDefender','AAA_SystemSettings_AIComponents_AgentToolsLink'}
def baseline():
    pair=[]
    for f,pin in [(LIST,'db72469461df05281f51c4112bc9ad68f780b045f0a16e0437d1161c7a8120f4'),(VIS,'453f82f1f1df5a00fdcde77411f5b774087e1ad3fddfbb107a13dafba01eb11c')]:
        src=read(f,pin)if f.exists()and h(f)==pin else read(PROFILE/f.name,pin)
        pair.append(src.decode('utf8'))
    ids=set(pair[0].splitlines());pages=pair[1]
    ok(len(ids)==137 and STOCK<=ids and not ids&MORE and pages.startswith('hide:')and len(pages.split(';'))==39,'origin')
    return ids,pages
def policy():
    old=baseline()[1]
    new=old+';'+';'.join(PAGES)
    ids=new[5:].split(';')
    ok(len(ids)==len(set(ids))==44 and not set(ids)&{'display','keyboard','regionlanguage','appsfeatures','optionalfeatures','privacy','search','notifications','privacy-general','powersleep','system','activation'},'navigation')
    return old,new
block=re.compile(rb'(?ms)^[ \t]*<SearchableContent\b[^>]*>.*?</SearchableContent>[ \t]*(?:\r?\n)?')
def select(name):
    hs,n=NAMES[name];src=extract(name,hs)
    xml=ET.fromstring(src);ok(xml.tag=='PCSettings'and len(xml)==n and all(x.tag=='SearchableContent'for x in xml),name)
    ids={x.findtext('Filename')for x in xml}
    ok(len(ids)==n and None not in ids and MORE|MIXED<=ids,'ids in '+name)
    standalone={x.findtext('Filename')for x in xml if 'Microsoft.SecHealthUI_8wekyb3d8bbwe?' in ET.tostring(x,encoding='unicode')}
    ok(standalone=={a for a in ids if a.startswith('Defender_')}and len(standalone)==22,'SecHealth UI navigation names')
    old,unused=baseline()
    remove=(old|MORE|standalone)&ids
    ok(len(old&ids)==(137 if n==1750 else 129)and STOCK<=remove and not remove&MIXED,'targets')
    aliases=keywords()
    rows=list(block.finditer(src));ok(len(rows)==len(xml),'raw XML blocks')
    keys=[el.findtext('Filename') for el in xml]
    fragments=[src[:rows[0].start()]];desired=[]
    for i,match in enumerate(rows):
        raw=match.group()
        key=ET.fromstring(raw).findtext('Filename')
        ok(keys[i]==key and raw.count(b'<SearchableContent')==1,'stable mapping')
        if key not in remove:
            if key in MIXED:
                tag=key.removeprefix('AAA_').encode()
                ok(raw.count(b'<HighKeywords>')==1 and b'/'+tag+b'/HighKeywords}' in raw,'mixed target')
                raw,cnt=re.subn(rb'<HighKeywords>[^<]+</HighKeywords>',b'<HighKeywords>'+aliases[key]+b'</HighKeywords>',raw)
                ok(cnt==1 and b'<Description>'in raw and ET.fromstring(raw).findtext('./SettingInformation/HighKeywords')==aliases[key].decode(),'mixed keywords')
            fragments.append(raw);desired.append(raw)
        fragments.append(src[match.end():rows[i+1].start() if i+1<len(rows)else None])
    result=b''.join(fragments);check=ET.fromstring(result)
    ok([m.group()for m in block.finditer(result)]==desired and [e.findtext('Filename')for e in check]==[k for k in keys if k not in remove],'retention and order')
    ok(b'Microsoft.SecHealthUI_'not in result and b'SettingsPageRestoreMusUpdate'not in result and b'MusUpdate_UpdateActionButton'not in result,'search exclusion')
    return result,dict(original=hs,sha256=digest(result),bytes=len(result),originalRows=n,remaining=len(check),dropped=sorted(remove),keywordsOnly=sorted(MIXED),excludedAliases={k:sorted(v[1])for k,v in SOURCE_KEYS.items()},keptAliases={k:v.decode()for k,v in aliases.items()},interface=sorted(standalone))
def preview(names):
    full=R/'evidence/schemeb/r4nj29716/search-lab/full.db'
    ok(h(full)=='6903c34f8aa8efb4371cd829c208c3bfdf25dd7104d3aa6f188d51caf4227baf','zh-CN reference db')
    with sqlite3.connect(full.as_uri()+'?immutable=1',uri=True) as db:
        db.execute('pragma query_only=on')
        catalog=dict(db.execute('select id,displayName from settings'))
        ok(len(catalog)==1100 and all(s in catalog and s not in names for s in LANG+list(MIXED)),'retained keyboard and language')
        ok({'Windows 更新设置','检查更新','Windows 安全中心','AI 组件','应用操作','“文本和图像生成”功能及应用隐私设置'}<={catalog[x]for x in set(catalog)&names},'required zh-CN targets')
        tables={}
        for table,key in [('settings','id'),('synonyms','settingid'),('derivedsynonyms','id')]:
            vals=db.execute(f'select {key} from {table}').fetchall()
            targets=sum(v in names for v, in vals)
            tables[table]={'source':len(vals),'matchedById':targets,'restById':len(vals)-targets}
        return {'fixtureOnly':True,'note':'Independent cache and live UI still require validation. Counts are preflight estimates, not the final database.','database':h(full),'match':tables,'removedLabels':{k:catalog[k]for k in sorted(catalog)if k in names},'retained':{k:catalog[k]for k in LANG+list(MIXED)}}
def main(label):
    base()
    entries={};rows={};outs={}
    for name in NAMES:
        data,entry=select(name);rows[name]=entry;outs[name]=data
    targets=set().union(*(set(x['dropped'])for x in rows.values()))
    proof=preview(targets)
    p=variant(label)
    if not p.exists():mkdir(p)
    path=mkdir(p/'catalog')
    for name,data in outs.items():write(path/Path(name).name,data)
    write(path/'visibility.txt',policy()[1]);write(path/'ids.txt','\n'.join(sorted(targets))+'\n')
    key=write(path/'report.json',dict(utc=utc(),generator=h(Path(__file__)),source='N7 client metadata (unmodified 29716.1001 records)',pages=policy()[1],entryCount=len(targets),files=rows,preview=proof))
    print('catalog',key,'ids',len(targets),'rows',[(x['originalRows'],x['remaining'])for x in rows.values()],'fixture',proof['match'])
if __name__=='__main__':main(*sys.argv[1:])
