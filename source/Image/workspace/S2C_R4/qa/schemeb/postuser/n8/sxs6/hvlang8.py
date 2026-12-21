"""Use an additional authentic Server zh-CN satellite. None of the edition, expiry or activation mechanisms is edited."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvlocal8 import *
ok(h(HOME/'hvlocal8.py')=='97de5b9f2825c4b4b4edb85416a6f41a6028036e595944cf1a2c2a382167bac0','NTFS kit')
PROBE6='432879d0db65b836aab07bddcb37dfff14a6613bc20e580aa6adb4aee1c3271a'
SAT8='Microsoft-Onecore-SPP-VirtualDevice-Package~31bf3856ad364e35~amd64~zh-CN~10.0.29716.1001.mum'
def stage8(label,source,mode):
    doc=j(STUDY/'test6/verified.json',PROBE6)
    diff=j(STUDY/'test6/focus.json',doc['focus'])['delta']
    ok(SAT8.lower()in diff['missing']and len(diff['missing'])==3 and not diff['changed'],'prior optional zh-CN package')
    data=read(CONTROL/'source'/SAT8,PAYLOAD8['files'][SAT8]['sha256'])
    root=ET.fromstring(data)
    package=root.find('{*}package')
    ok(package.get('releaseType')=='Language Pack' and root.find('{*}assemblyIdentity').get('language')=='zh-CN'and package.find('{*}parent').get('disposition')=='detect'and len(package.findall('{*}update'))==1,'localization only')
    old,m=build8(label,source,mode)
    idx=old.index('%OFF% /Get-Features /Format:Table /LogPath:R:\\logs\\table-configured.log')
    chunk=old[old.index('%OFF% /Add-Package /PackagePath:"%BOOT%\\H\\'+m['roots'][2][1]):idx]
    ok(chunk.count('/Add-Package')==1 and chunk.count('add-2-1')==4,'action shape')
    cmd=chunk.replace('add-2-1','add-zh-cn').replace(m['roots'][2][1],SAT8)
    new=old[:idx]+cmd+old[idx:]
    ok(new.count('/Add-Package')==7 and new.count(SAT8)==1 and new.count('/Commit ')==1 and '/Enable-Feature'not in new,'staging')
    m.update(language=SAT8,languageOrigin=PAYLOAD8['files'][SAT8],probe=PROBE6)
    return new,m
def apply8(label,pin,run,boot,model,action):
    source=files8(label,pin)
    body,details=stage8(label,pin,model)
    if action==['boot']:build(boot,model,body,details,more=side)
    elif action[0]=='test'and len(action)==2:
        spec=j(HOME/boot/'verified.json',action[1])
        ok(read(HOME/boot/'src/QA6.CMD')==body.replace('\n','\r\n').encode('ascii')and spec['scenarios']==details and spec['generator']==h(HOME/'hvlocal8.py'),'scenario')
        trial8(run,boot,action[1],model,medium=Path(source['iso']),mediumPin=source['iso_sha256'],sourcePin=pin,gb=32,limit=3100)
    else:raise ValueError('action')
def finish8(run,pin,script,src,label):
    d,x,*_=origin8(run,pin,script,src)
    ok('add-zh-cn 0 'in text8(d,x,'audit.txt')and 'The operation completed successfully.'in text8(d,x,'add-zh-cn.txt'),'language application')
    harvest8(run,pin,src,script,label)
if __name__=='__main__':
    if sys.argv[1]=='read':finish8('run07',sys.argv[2],'hvlang8.py',pilot,'test7')
    else:apply8('pilot',pilot,'run07','boot15','S2C-HV08-LANG-007',sys.argv[1:])
