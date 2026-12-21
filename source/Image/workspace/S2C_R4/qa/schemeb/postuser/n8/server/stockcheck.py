"""Compare the DISM-serviced v3 source and original, without mounting either."""
from pathlib import Path
import sys,gzip
sys.path.insert(0,str(Path(__file__).resolve().parent))
from stock import *
key=audit.prior.compare.key
def collect(src,sha):
    ok(h(src)==sha,'inventory digest')
    records={};members=collections.defaultdict(set)
    with gzip.open(src,'rb')as file:
        for text in file:
            row=json.loads(text)
            k=key(row[0]);ok(k not in records and len(row)==9 and row[3]>=1 and (row[3]==1 or row[2]),k)
            records[k]=row
            if row[2]:members[row[2]].add(k)
    ok(all(len(g)==records[k][3]for g in members.values()for k in g),'all hardlinks')
    return records,{i:v for i,v in members.items()if len(v)>1}
def profile(d):
    ff=j(d/'serviced.json')
    src=real(Path(ff['path']))
    ok(src==WORK/d.name/'provisioned.wim' and ff['original']==ln.ORIG3 and ff['signed']=='527f2730803d89825613ddfb5e9d1f078645ab32903cba088a564fcf43b4cdeb','original inputs')
    with ExitStack()as stack:
        guard=audit.prior.module(audit.prior.GUARD)
        guard.handle(stack,src,False)
        ok(h(src)==ff['sha256'],'physical image')
        print(utc(),'integrity',ff['sha256'],flush=True)
        receipt=d/'integrity.json'
        if not receipt.exists():
            with (d/'verify.log').open('xb')as f:
                rc=sp.run([tool(),'verify',src],stdin=sp.DEVNULL,stdout=f,stderr=sp.STDOUT,cwd=WORK,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS|sp.CREATE_NO_WINDOW).returncode
            ok(rc==0,'integrity failure')
            write(receipt,dict(utc=utc(),image=ff['sha256'],exit=rc,log=h(d/'verify.log')))
        ok(j(receipt)['image']==ff['sha256']and j(receipt)['exit']==0 and j(receipt)['log']==h(d/'verify.log'),'verified')
        print(utc(),'compare',flush=True)
        iv,ip=audit.inventory(d,src)
        b,gb=collect(iv,ip);a,ga=inv()
        plus=sorted(set(b)-set(a));minus=sorted(set(a)-set(b))
        diff=collections.defaultdict(list)
        cols={0:'name',1:'attrs',4:'acl',5:'reparse',6:'date',7:'streams',8:'short'}
        for k in sorted(a.keys()&b.keys()):
            x,y=a[k],b[k]
            for i,caption in cols.items():
                if x[i]!=y[i]:diff[caption].append(k)
            if ga.get(x[2],{k})!=gb.get(y[2],{k}):diff['hardlinks'].append(k)
        files={}
        for loc in [M,U,SYS,'/Windows/System32/config/COMPONENTS','/Windows/System32/config/DEFAULT']:
            if b[key(loc)][7]==a[key(loc)][7]:
                obj=T0['files'][loc];files[loc]=dict(obj,path=str(BS/obj['file']))
            else:
                data=ln.redisk(src,loc)
                ok(b[key(loc)][7]==[['Unnamed data stream:','0x'+hashlib.sha1(data).hexdigest(),len(data)]],'registry readback')
                p=d/Path(loc).name
                if not p.exists():write(p,data)
                ok(h(p)==digest(data),'byte equality')
                files[loc]=dict(bytes=len(data),file=p.name,path=str(p),sha256=h(p))
        result=dict(source=h(d/'serviced.json'),inventory=ip,integrity=h(receipt),before=len(a),after=len(b),groups=len(gb),files=files,image=ff['sha256'],removed=minus,added=plus,modifications=diff)
        out=d/'differences.json'
        if not out.exists():write(out,result)
        ok(result==j(out),'existing comparison')
        print(utc(),h(out),len(a),len(b),len(minus),len(plus),{k:len(v)for k,v in diff.items()},flush=True)
if __name__=='__main__':
    lab=sys.argv[1];ok(re.fullmatch('p[0-9]{2}',lab),'test');profile(SET/lab)
