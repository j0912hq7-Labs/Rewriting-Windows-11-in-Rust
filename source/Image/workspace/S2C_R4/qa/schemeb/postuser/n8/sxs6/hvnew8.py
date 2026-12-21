"""Apply the preserved original Server role set during an isolated, offline pre-desktop conversion. Never turn it on in the product."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvloop8 import *
from hvmedia8 import TAG8,ROOTMEDIA
ok(h(HOME/'hvmedia8.py')=='a8f49804830148c90ff6e37cb7ac52a525e5416a8540a4bae76020527d54ba12'and h(HOME/'hvloop8.py')=='cb97a25d2a3154330b7b92bad7e5de312a3dba77a2592f3d5eb0e11c304bf47c','servicing')
pilot='3bfd37301190b59590dc8e9be062469a30e90b78a453bf8aa3c67be18651f4bd'
def files8(label,pin):
    d=STUDY/('profile-'+label)
    src=j(d/'source.json',pin)
    origin=j(d/'standalone.json',src['basis'])
    ok(src['program']==h(HOME/'hvmedia8.py')and src['iso']==str(ROOTMEDIA/label/'input.iso')and src['identity']==TAG8[label]and src['sha256']==origin['sha256']and src['origin']==origin['wim'],'fresh material')
    ok(origin['metrics']['totalStreams']==64283 and origin['name']==label and origin['input']!=ARCHIVE,'profile from Server')
    return src
def build8(label,pin,mode):
    src=files8(label,pin)
    body,rec=offline(mode,pin,'QA.WIM',src['sha256'],False)
    verify='if not defined DVD goto fail'
    ok(body.count(verify)==1,'guard')
    body=body.replace(verify,verify+'\n'+r'set /p SOURCEID=<%DVD%\INDEX.ID'+'\nif not "%SOURCEID%"=="'+TAG8[label]+'" goto fail')
    ok(body.count('/Commit ')==1 and body.count('/Enable-Feature')==0 and body.count('/Add-Package ')==6 and not any(n in body.lower()for n in [' /online',' /ignorecheck',' /set-edition',' /productkey',' /remove-package',' /forceunsigned','reg add','reg delete']),'stage only')
    rec.update(label=label,sourceISO=src['iso_sha256'],basis=src['basis'],protected=['Hyper-V','virtual machine management service','Hyper-V administration tools'],commitState='default off')
    return body,rec
def start8(label,pin,run,boot,model,action):
    source=files8(label,pin)
    body,details=build8(label,pin,model)
    if action==['boot']:pe8.build(boot,model,body,details,more=side)
    elif action[0]=='test'and len(action)==2:
        ok(read(HOME/boot/'src/QA6.CMD')==body.replace('\n','\r\n').encode('ascii')and j(HOME/boot/'verified.json',action[1])['scenarios']==details,'scenario')
        trial8(run,boot,action[1],model,medium=Path(source['iso']),mediumPin=source['iso_sha256'],sourcePin=pin,gb=32,limit=3100)
    else:raise ValueError('action')
def harvest8(name,pin,entry,script,sample):
    record=analyze(name,pin,script,entry,False)
    ok(record['preCommitDisabled']and not record['cycleTested'],'unbooted and off')
    a=export8(name,pin,script,entry,sample)
    print(sample,inventory8(sample,a,'IoTEnterprise'),flush=True)
if __name__=='__main__':
    if sys.argv[1]=='read':harvest8('run07',sys.argv[2],pilot,'hvnew8.py','test7')
    else:start8('pilot',pilot,'run07','boot14','S2C-HV08-CLEAN-007',sys.argv[1:])
