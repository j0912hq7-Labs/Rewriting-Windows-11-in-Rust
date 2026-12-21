"""Microsoft DISM offline application servicing on the original conversion, before desktop integration."""
from pathlib import Path
import sys,collections
sys.path.insert(0,str(Path(__file__).resolve().parent))
import stockcheck as s
from base8 import *
from stock import SET,WORK,ln,inv,BS,SR,T0,TS,B3,B0,audit,Hive
PROV='ca57bbb4c0f4ee078937c81f40bdf282d6302603d3f58fc12195a427a86d5136'
DIFF='a9e8d56d1fe7a29047207a9615db6f4cf53b304a76124ecadf6cd510aee3983c'
INHASH='61278c4cead9308989b4440842bb7db5d00de5a07fb90e2b3cf7eaa549b2b4a6'
CP='/Windows/System32/Container.Policy.Manager.dll'
CPPIN='0764ee8c0c988dbd2341d2dd9dbbc1a449c5a2f5f85a8e2545fcdb618a06bebc'
Q=SET/'p02';SOFT=j(Q/'serviced.json',PROV)
BASIS=j(Q/'differences.json',DIFF)
INPUT=real(Path(SOFT['path']))
ok(INPUT==WORK/'p02/provisioned.wim'and SOFT['original']==ln.ORIG3 and SOFT['sha256']==INHASH==BASIS['image']and BASIS['source']==PROV,'stock service chain')
ok(SOFT['media']=='0d4b089103b205cb684e63f9930022d2a3578824cb03de1f2f871c3e3e3f2f8b' and SOFT['signed']=='527f2730803d89825613ddfb5e9d1f078645ab32903cba088a564fcf43b4cdeb','PE and official inputs')
def index():
    a,g,canon=audit.prior.compare.read_inventory(Q/'wim-inventory.jsonl.gz',BASIS['inventory'])
    ok(len(a)==89844==BASIS['after']and len(g)==7823==BASIS['groups'],'stock state')
    return a,g
def check():
    before,groups=inv();after,new=index()
    key=audit.prior.compare.key
    exact=[k for k in T0['counts']]
    proof={}
    for root in exact:
        prefix=key('/Windows/'+root)+'\\'
        names={k for k in before if k.startswith(prefix)}
        ok(names=={k for k in after if k.startswith(prefix)},'names '+root)
        count=0;attrs=0
        for k in names:
            a,b=before[k],after[k]
            ok(a[0]==b[0]and a[3:]==b[3:]and groups.get(a[2],{k})==new.get(b[2],{k}),('preserve',k))
            if a[1]!=b[1]:ok((a[1],b[1])==(128,32),'archive');attrs+=1
            if not a[1]&16:count+=1
        ok(count==T0['counts'][root],'preservation')
        proof[root]=dict(files=count,archiveBitOnly=attrs,paths=len(names))
    LOG=Q/'offline'
    for name,pin in SOFT['logs'].items():ok(h(LOG/name)==pin,'servicing record '+name)
    ok(h(LOG/'f1.txt')==h(LOG/'f2.txt')=='9ba3c01e28d4295a2a733d08e5110cbc8cfb2cfe734925d267183469052b2914','same features')
    names=lambda p:[l.split(':',1)[1].strip()for l in read(LOG/p).decode('mbcs').splitlines()if l.startswith('DisplayName')]
    a,b=names('before.txt'),names('after.txt')
    plus=set(b)-set(a);minus=set(a)-set(b)
    ok(len(a)==14 and len(b)==10 and plus=={m['name']for m in s.NAMES} and len(minus)==9 and all('Extension'in x for x in minus),'package set')
    ok({'Microsoft.WindowsStore','Microsoft.StorePurchaseApp','Microsoft.DesktopAppInstaller','Microsoft.PowerShell','Microsoft.WindowsTerminal'}==set(b)-plus,'retained programs')
    for kind,allowed in [('removed',minus),('added',plus)]:
        for item in BASIS[kind]:
            if item.startswith('\\program files\\windowsapps\\'):ok(item.split('\\')[3].split('_')[0]in {x.lower()for x in allowed},item)
            elif item.startswith('\\programdata\\microsoft\\windows\\clipsvc\\install\\apps\\'):ok(any(x.lower()in item for x in allowed),item)
            else:ok(kind=='added' and re.fullmatch(r'\\windows\\system32\\config\\(software|system)\.log[12]',item),item)
    delta=BASIS['modifications']
    ok(all([before[x][1],after[x][1]]==[128,32]for x in delta['attrs'])and len(delta['attrs'])==29341,'WIMMount archive normalization')
    ok(delta['acl']==[key('/ProgramData/Microsoft/Windows/Start Menu/Programs/desktop.ini')]and not delta.get('hardlinks'),'inherited desktop.ini')
    for x in delta['streams']:
        ok(x.startswith('\\windows\\system32\\config\\')or x.startswith('\\windows\\system32\\smi\\store\\machine\\schema.dat')or x.startswith('\\users\\default\\ntuser.dat')or x=='\\programdata\\microsoft\\windows\\appxprovisioning.xml',x)
    ok(len(delta['streams'])==17,'DISM hive and Appx metadata')
    ok(not any('sechealthui' in k and not k.endswith('.xml') for k in after),'v3 app identity')
    stages={}
    with Hive(Path(BASIS['files'][M]['path']))as hv:
        root=r'Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore'
        tables=hv.children(root+'\\Staged')
        for name in b:
            stages[name]=[x for x in tables if x.casefold().startswith(name.casefold()+'_')]
        ok(all(stages[k] for k in plus|{'Microsoft.WindowsStore','Microsoft.StorePurchaseApp'}),'staged packages')
        ok(all(hv.get(r'Microsoft\Windows NT\CurrentVersion',k)==v for k,v in T0['edition'].items()),'unchanged type')
    doc=dict(provenance=PROV,manifest=DIFF,directInput=INHASH,code=h(Path(__file__)),server=B0,converted=B3,added=sorted(plus),removed=sorted(minus),after=b,staged=stages,retained=proof,archiveBitOnly=len(delta['attrs']),featureList=h(LOG/'f1.txt'),featureCount=142)
    p=Q/'accept.json'
    if not p.exists():write(p,doc)
    ok(j(p)==doc,'output');
    print(h(p),proof,flush=True)
if __name__=='__main__':check()
