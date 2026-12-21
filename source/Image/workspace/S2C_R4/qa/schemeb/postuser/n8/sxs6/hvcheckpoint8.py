"""C1a Server lab. The optional server tools in second-pass group 17 are excluded from first-pass servicing."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvroles8 import *
MODEL12='S2C-HV08-C1-005'
FIRST8=STUDY/'first'
PREV8='a01dbc28769f0f31cb8cdf06d75f0e441e1e06dcbda64e8758296616bf0c4b96'
ok(h(HOME/'hvroles8.py')=='3ee1b8006c525505364b44604d2802bd4239e5ec006aafe0f5977840db5882d9','parent')
def prepare8():
    keep,groups,removed=masks()
    later=groups.pop('17');ok(later==STEPS[17]['packages'] and len(later)==14,'second pass')
    first=[n for k in ORDER[:-1] for n in groups[str(k)]]
    ok(first+later==removed and len(first)==309 and not set(first)&set(later),'first pass only')
    spec=dict(first=groups,postponed=later,reserved=keep,origin=SOURCE8,manifest=KEEPPLAN,legacy=PINROLE)
    if FIRST8.exists():
        rec=j(FIRST8/'phase.json')
        ok(rec['selection']==spec and rec['script']==h(Path(__file__))and rec['prepared']==h(FIRST8/'SOFTWARE')and rec['proof']==h(FIRST8/'offline.json'),'phase inputs')
        return rec
    ok(h(REF/'SOFTWARE')==HIVE8,'clean origin')
    mkdir(FIRST8)
    with ln.Hive(REF/'SOFTWARE')as hive:
        for n in first:
            ok(n in removed and n.lower()not in keep and re.fullmatch('[a-z0-9._~-]+',n,re.I),'allowed')
            key=REG+'\\'+n
            ok(hive.get(key,'CurrentState')in (64,112),'state')
            hive.set(key,'Visibility',1)
            hive.remove_key(key+'\\Owners')
        proof=hive.export(FIRST8/'SOFTWARE')
    ok(proof['original']==HIVE8 and h(FIRST8/'SOFTWARE')==proof['new'],'offline transaction')
    with ln.Hive(REF/'SOFTWARE')as one,ln.Hive(FIRST8/'SOFTWARE')as two:
        ok(one.children(REG)==two.children(REG),'package list')
        for n in keep+later:
            path=REG+'\\'+n
            ok(all(one.get(path,k)==two.get(path,k)for k in ['CurrentState','Visibility','InstallName'])and one.children(path)==two.children(path),'reserved package')
    rec=dict(selection=spec,script=h(Path(__file__)),prepared=proof['new'],proof=write(FIRST8/'offline.json',proof))
    print('first',write(FIRST8/'phase.json',rec),flush=True)
    return rec
def place8(kit):
    files=documents()
    files.pop('RB17.TXT')
    files['R8SOFT.DAT']=read(FIRST8/'SOFTWARE',prepare8()['prepared'])
    return {n:write(kit/n,data)for n,data in files.items()}
def step8():
    previous=j(STUDY/'run03/observed.json',PREV8)
    ok(not previous['complete']and b'Only package owners can remove package:'in read(STUDY/'run03/logs/roles-17.log',previous['logs']['roles-17.log']),'trace')
    ph=prepare8()
    b,m=recipe()
    b=b.replace(MODEL10,MODEL12)
    b='\n'.join(s for s in b.split('\n')if not s.startswith('call :selectbatch 17 '))
    first=b.index('%OFF% /Cleanup-Image')
    last=b.index('%D% /Unmount-Image',first)
    block=b[first:last]
    ok(block.count('goto abort')==1,'health')
    b=b[:first]+block.replace('goto abort','echo REVIEW-HEALTH >>%A%')+b[last:]
    ok('RB17'not in b and b.count('call :selectbatch ')==20 and b.count('/Commit ')==1 and b.count('/ScanHealth')==1,'first-pass checkpoint')
    return b,dict(original=SOURCE8,first=h(FIRST8/'phase.json'),prior=PREV8,reserved=m['order'][-1:],order=m['order'][:-1],actions=m['unchanged'])
if __name__=='__main__':
    if sys.argv[1:]==['boot']:pe8.build('boot12',MODEL12,*step8(),more=place8)
    elif sys.argv[1]=='test':
        b,m=step8();ok(read(HOME/'boot12/src/QA6.CMD')==b.replace('\n','\r\n').encode('ascii')and j(HOME/'boot12/verified.json',sys.argv[2])['scenarios']==m,'scenario')
        trial8('run05','boot12',sys.argv[2],MODEL12,gb=32,limit=5600)
    else:raise ValueError('action')
