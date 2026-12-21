"""Read closed WinPE laboratory disks offline. No host drives mounted. Compare all DISM feature states."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvtrial8 import *
from logs import cold,walk
ok(h(HERE/'logs.py')=='0eaf99b67819e99dfa18338cba3ecaaf933a480be381ef7e52b9e9ecaacfb373','cold inspector')
def inspect(run,pin,allow=False,source=SOURCE8,script='hvtrial8.py',checkwim=True):
    ok(re.fullmatch('run[0-9]{2}',run),'label')
    d=STUDY/run
    x=j(d/'exit.json',pin);s=j(d/'start.json',x['start']);plan=j(d/'plan.json',x['plan'])
    ok(s['plan']==x['plan']and plan['name']==run and x['serial']==h(d/'serial.log') and x['stderr']==h(d/'stderr.log')and x['rc']==0,'closed')
    ok(x['complete'] and b'COMPLETE 'in read(d/'serial.log')or allow,'PE finish')
    pe=j(HOME/plan['boot']/'verified.json',plan['iso'])
    ok(pe['media']==plan['model']and plan['files']==source and plan['app']['program']==h(HOME/script),'cold binding')
    p=D/'sxs6'/('hv08'+run)/'work.qcow2'
    ok(str(p)==plan['disk'] and x['stat']==sig(p)and h(p.parent/'vars.fd')==x['vars'],'fresh disk')
    qc,parts,ntfs,rang,locked=cold.w.dependencies()
    table={}
    with locked(p)as f:
        ok(not f.writable()and os.path.samestat(os.fstat(f.fileno()),real(p).stat()),'read only')
        im=qc(f);ok(im.size==plan['format']['virtual-size'] and not im.has_backing_file and not im.has_data_file,'unbacked')
        raw=im.open();mbr=raw.read(512)
        rows=[struct.unpack_from('<B3sB3sII',mbr,446+16*i)for i in range(4)]
        ok(mbr[510:]==b'\x55\xaa' and [r[2]for r in rows]==[7,0,0,0],'one NTFS volume')
        offset,n=rows[0][-2:];ok(offset==2048 and (offset+n)*512<=im.size,'range')
        fs=ntfs(rang(raw,offset*512,n*512));ok(fs.volume_name=='S2CF6LAB'and fs.cluster_size==4096,'volume')
        root=walk(fs.mft.get(5));logs=walk(root['logs'])
        out=d/'logs'
        if not out.exists():mkdir(out)
        ok(len(logs)<2000,'log files')
        for k,v in logs.items():
            ok(re.fullmatch('[a-zA-Z0-9_-]{1,92}\\.(log|txt|xml|csv|ini|json)',k)and not v.is_reparse_point()and not v.is_dir()and v.size()<130*2**20,'name '+k)
            with v.open()as stream:raw=stream.read(v.size())if v.size()else b''
            ok(len(raw)==v.size(),'short read')
            q=out/k
            if not q.exists():write(q,raw)
            table[k]=h(q);ok(table[k]==digest(raw),'log hash')
        ok(set(out.iterdir())=={out/k for k in table},'inventory')
        hash0=None
        if checkwim and x['complete']:
            w=root['QA.WIM']
            ok(not w.is_reparse_point()and not w.is_dir()and w.size()==ORIG[0]['bytes'],'original copy')
            with w.open()as stream:
                ch=hashlib.sha256()
                while b:=stream.read(4<<20):ch.update(b)
                hash0=ch.hexdigest()
            ok(hash0==PIN8,'discard restores OEM input')
        diskpin=h(p);ok(sig(p)==x['stat'],'cold snapshot')
    doc=dict(utc=utc(),script=h(Path(__file__)),run=run,exit=pin,iso=plan['iso'],source=plan['files'],disk=diskpin,logs=table,afterDiscard=hash0,complete=x['complete'])
    proof=write(d/'observed.json',doc)
    print(utc(),'observed',proof,len(table),flush=True)
    return proof
def results(run,pin):
    d=STUDY/run;items=j(d/'observed.json',pin);logs=d/'logs'
    ok(items['complete']and items['afterDiscard']==PIN8 and run=='run01','source')
    def text(k):return read(logs/(k+'.txt'),items['logs'][k+'.txt']).decode('utf-8-sig','replace').replace('\r','')
    def table(k):
        s=text('table-'+k);ok('10.0.29716.1001'in s and 'The operation completed successfully.'in s,'query')
        return {a.strip():b.strip()for l in s.splitlines()if ' | 'in l and not l.startswith(('-','Feature Name'))for a,b in [l.split('|',1)]}
    phases={k:table(k)for k in ('oem','desktop','role','tools','restored')}
    ok(all(set(t)==set(phases['oem'])for t in phases.values()),'same feature names')
    changed={k:{n:[phases['desktop'][n],v]for n,v in rows.items()if phases['desktop'][n]!=v}for k,rows in phases.items()}
    selected={k:{n:r.get(n)for n in ROLE+TOOLS+DEP+KEEP}for k,r in phases.items()}
    audit=text('audit')
    _,actions=recipe8()
    code={s[0]:int(s[1])for l in audit.splitlines()if len((s:=l.split()))>=2 and s[0]in actions['action']}
    ok(set(code)==set(actions['action']),'all commands')
    targets=re.findall(r'Target Edition\s*:\s*(\S+)',text('targets'))
    passed=all(selected['tools'][n]=='Enabled'and selected['oem'][n]==selected['desktop'][n]==selected['restored'][n]=='Disabled'for n in ROLE+TOOLS) and not changed['restored']and all(r['HostGuardian']=='Disabled'for r in selected.values())
    print('role cycle',passed,'features',len(phases['oem']),'errors',{k:v for k,v in code.items()if v},'available targets',targets,flush=True)
    print('after',changed['restored'],'enabled',list(changed['tools']),flush=True)
    print('proof',write(d/'summary.json',dict(observed=pin,script=h(Path(__file__)),size=len(phases['oem']),editions=targets,states=selected,changed=changed,codes=code,roleCycle=passed,activeGuest=False,nestedVM=False,converted=False)),flush=True)
if __name__=='__main__':
    run,pin=sys.argv[1:3]
    if len(sys.argv)==4 and sys.argv[3]=='analyze':results(run,pin)
    else:
        out=inspect(run,pin,len(sys.argv)>3 and sys.argv[3]=='failed')
        if len(sys.argv)==3:results(run,out)
