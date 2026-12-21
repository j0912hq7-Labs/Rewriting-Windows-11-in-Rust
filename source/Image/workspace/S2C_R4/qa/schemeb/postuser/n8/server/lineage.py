"""Read-only audit of the user's converted 12/11 Server base and original datacenter media."""
from pathlib import Path
import sys,gzip,collections
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'factory'))
from base8 import *
import audit
from preferences import Hive
HOME=V/'server'
IN=HOME/'basis'
LEGACY=R.parent/'S2C_29716_IoTEnterprise_B1_Extreme'
OLD=LEGACY/'inputs/manifest_29716.json'
RECORD=j(V/'legacy/v3.json','cb9400ff5a4f064b7c4d640a04063e235e1c9717c6011e61ac6f1e3f937a67fd')
SERVER=Path(j(OLD)['source_wim']['path'])
BASE3=Path(RECORD['image'])
ORIG='d9e6278d649cb3371236360ea112ae00db2fed58a554aecf80688cbd1a8cfefa'
ORIG3='b607dd8ab83f65b97fab08798d6711226f56963ffeb8848b0989acce547ff25e'
ok(BASE3==D/'legacy3/original.wim'and RECORD['digest']==ORIG3 and SERVER.is_relative_to(R.parent/'29716s')and j(OLD)['source_wim']['sha256'].lower()==ORIG,'input identity')
def call(*argv,output=True):
    run=sp.run([tool(),*map(str,argv)],cwd=HOME,creationflags=sp.CREATE_NO_WINDOW,stdin=sp.DEVNULL,stdout=sp.PIPE if output else sp.DEVNULL,stderr=sp.PIPE)
    ok(run.returncode==0,(argv,run.returncode,run.stderr[:210]))
    return run.stdout
def redisk(img,*argv):return call('extract',img,1,*argv,'--to-stdout')
def data(kind,p,pin):
    if not IN.exists():mkdir(IN)
    d=IN/kind
    if not d.exists():mkdir(d)
    ok(p.stat().st_size==(5137995521 if kind=='server'else 5257347498),'image size')
    sh=utc()
    print(sh,'checking',kind,p,flush=True)
    guard=audit.prior.module(audit.prior.GUARD)
    with ExitStack()as stack:
        guard.handle(stack,p,False)
        ok(h(p)==pin,'physical digest '+kind)
        if not(d/'metadata.xml').exists():
            call('verify',p,output=False)
            write(d/'metadata.xml',call('info',p,'--xml'))
        xml=read(d/'metadata.xml')
        if xml.endswith('</WIM>'.encode('utf-16-le')+b'\r\n\0'):xml=xml[:-3]+b'\n\0'
        win,=ET.fromstring(xml).findall('IMAGE/WINDOWS')
        ok(win.findtext('VERSION/BUILD')=='29716'and win.findtext('VERSION/SPBUILD')=='1001' and win.findtext('LANGUAGES/DEFAULT')=='zh-CN'and win.findtext('EDITIONID')==('ServerDatacenter'if kind=='server'else 'IoTEnterprise'),kind)
        print(utc(),'inventory',kind,flush=True)
        inv,ih=audit.inventory(d,p)
        if kind=='server':
            rows={};groups=collections.defaultdict(list);acc=hashlib.sha256()
            with gzip.open(inv,'rb')as fp:
                for line in fp:
                    acc.update(line);rec=json.loads(line);name=audit.prior.compare.key(rec[0])
                    ok(len(rec)==9 and name not in rows and rec[3]>=1 and (rec[3]==1 or rec[2]),name)
                    rows[name]=rec
                    if rec[2]:groups[rec[2]].append(name)
            ok(len(rows)==143871 and sum(len(v)==1 for v in groups.values())==85,'Server includes singleton IDs')
            ok(all(len(v)==rows[k][3]for v in groups.values()for k in v),'all source links accounted for')
            links={k:v for k,v in groups.items()if len(v)>1};canonical=acc.hexdigest()
        else:rows,links,canonical=audit.prior.compare.read_inventory(inv,ih)
        key=audit.prior.compare.key
        want=[M,SYS,U,'/Windows/System32/config/DEFAULT','/Windows/System32/config/COMPONENTS','/Windows/explorer.exe','/Windows/System32/Taskmgr.exe','/Windows/ImmersiveControlPanel/SystemSettings.exe','/Windows/SystemResources/shell32.dll.mun','/Windows/System32/OptionalFeatures.exe','/Windows/System32/ctfmon.exe','/Windows/System32/TextInputFramework.dll']
        if kind=='converted':
            want+=[ANSWER,'/Windows/System32/s2c-activesetup.cmd']
            want+=[e[0]for k,e in rows.items()if k.startswith(key(UI+'AllSystemSettings_'))and k.endswith('.xml')]
        sec=[r[0]for k,r in rows.items()if 'sechealthui' in k and not r[1]&16]
        profiles=[r[0]for k,r in rows.items()if k.startswith('\\users\\')and k.count('\\')==2]
        counts={t:sum(k.startswith(key('/Windows/'+t) + '\\')and not r[1]&16 for k,r in rows.items())for t in ('WinSxS','servicing/Packages','System32/DriverStore','System32/inputmethod','IME','Fonts')}
        meta={}
        for q in want:
            if key(q)not in rows:continue
            raw=redisk(p,q);row=rows[key(q)]
            ok(['Unnamed data stream:','0x'+hashlib.sha1(raw).hexdigest(),len(raw)]in row[7],q)
            dst=d/Path(q).name
            if not dst.exists():write(dst,raw)
            ok(h(dst)==digest(raw),'export')
            meta[q]=dict(bytes=len(raw),sha256=digest(raw),file=dst.name)
        with Hive(d/'SOFTWARE')as hv:
            hive=r'Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore'
            arr={k:sorted(v for v in hv.children(hive+'\\'+k)if 'sechealthui'in v.lower())for k in ['Applications','Staged','InboxApplications','Deprovisioned']}
            root=r'Microsoft\Windows NT\CurrentVersion'
            edition={k:hv.get(root,k)for k in ['EditionID','InstallationType','CurrentBuild','UBR','BuildLabEx']}
        proof=dict(utc=sh,complete=utc(),kind=kind,image=str(p),bytes=p.stat().st_size,sha256=pin,metadata=h(d/'metadata.xml'),inventory=ih,canonical=canonical,paths=len(rows),groups=len(links),files=meta,securityUIFiles=sec,registration=arr,accounts=profiles,counts=counts,edition=edition)
        ok(h(p)==pin,'media after read')
        if not(d/'verified.json').exists():write(d/'verified.json',proof)
        else:
            stored=j(d/'verified.json')
            ok(stored==proof|dict(utc=stored['utc'],complete=stored['complete']),'consistent previous proof')
        print(utc(),kind,h(d/'verified.json'),len(rows),len(links),counts,len(sec),arr,flush=True)
if __name__=='__main__':
    for k in sys.argv[1:]:
        p,pin={'converted':(BASE3,ORIG3),'server':(SERVER,ORIG)}[k]
        data(k,p,pin)
