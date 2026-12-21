"""Stage the approved desktop payload, v3-derived hives, search resources and answer only."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from svplain5 import *
import stage,win32security as sec,win32file as wf
def makedir(p,s):
    attr=sec.SECURITY_ATTRIBUTES();attr.bInheritHandle=False
    attr.SECURITY_DESCRIPTOR=sec.ConvertStringSecurityDescriptorToSecurityDescriptor(s,1)
    outcheck(p)
    with stage.restore_scope():
        wf.CreateDirectory(str(p),attr)
        check=sec.ConvertSecurityDescriptorToStringSecurityDescriptor(sec.GetFileSecurity(str(p),7),1,7)
    ok(s==check and real(p,True).stat().st_file_attributes==16,'directory security')
    return dict(kind='directory',attributes=16,path=str(p),acl=digest(s.encode()))
def plan(label,pin):
    d=folder(label);q=d/'profile'; f=F/'n8'/label
    b=j(q/'verified.json',pin); ok(b['generator']==h(SV/'svplain5.py')and b['source']==ln.ORIG3 and b['label']==label,'profile')
    a=j(APP/'binding.json',BIND);ok(a['build']=='r04','desktop')
    conf=base();ref=conf['inputs'];acl=j(P/'recompose/contract/descriptor_expectations.json','48394f353797709d5cafafbc4e100ba0ed9de1bee6c63b826849e927af7fdc70')
    ins={}
    for loc in (M,U,SYS):ins[loc]=(q/Path(loc).name,b['changes'][loc]['new'])
    for loc in catalog.NAMES:ins[loc]=(q/Path(loc).name,b['catalog'][loc]['sha256'])
    for k,name in [(SHELL,'arke'),(ARGUS,'argus')]:
        p=Path(a[name]['path']);ok(p.parent==APP,'bound desktop')
        ins[k]=(p,a[name]['sha256'])
    ok(ref[CP]['sha256']==sdk.CPPIN and CP not in ins,'Microsoft container policy component')
    for k in [*PROGS[2:],programs.REGULAR,CP]:
        ins[k]=(Path(ref[k]['path']),ref[k]['sha256'])
    ins[ANSWER]=(Path(conf['pair']['internalFile']),conf['pair']['internal'])
    ins[programs.TASK]=(q/Path(programs.TASK).name,b['programs']['sha256'])
    iv={v[0].replace('\\','/').lower():v for v in inv()[0].values()}
    ok(all(k.lower()in iv for k in DESKTOP)and S2C.lower()not in iv,'v3 shell paths')
    ok(b['packagesSupplied']==0 and b['directInput']==SOURCE2 and b['servicing']==SERV,'no external repository')
    ok(not any(k.lower().endswith('.cab')or 'fod29716'in k.lower()or p.parent==audit.prior.CAB for k,(p,sha)in ins.items()),'no feature payload')
    if not(F/'n8').exists():mkdir(F/'n8')
    mkdir(f)
    t=f/'S2C'
    rows={S2C:makedir(t,acl[S2C])}
    for i,(k,(p,sha))in enumerate(ins.items()):
        desc=acl.get(k,stage.EXE_SD)
        if k==programs.TASK:desc=acl[programs.REGULAR]
        if k.lower()in iv and k!=ANSWER:ok(digest(desc.encode())==iv[k.lower()][4],'v3 native ACL '+k)
        target=t/p.name if k.startswith(S2C+'/')else f/('p%02d-'%i+p.name)
        rows[k]=dict(stage.save_file(target,p,sha,desc),kind='file',attributes=32)
    ok(len(rows)==16,'stage count '+str(len(rows)))
    lines=['add --strict-acls "'+item['path']+'" "'+k+'"'for k,item in rows.items() if k==S2C or not k.startswith(S2C+'/')]
    lines+=['delete --recursive "'+k+'"' for k in [*DESKTOP,runtime.TREE]]
    ok(lines[-1]=='delete --recursive "/Program Files (x86)/Microsoft/EdgeUpdate"','only standalone updater')
    raw=('\r\n'.join(lines)+'\r\n').encode('mbcs','strict')
    ok(len(lines)==len(set(lines))==17 and not any(s in raw for s in (b'install.wim',b'install.esd')),'closed assembly list')
    contract=dict(utc=utc(),files=0,bytes=0,policyValue=None,source=SOURCE2,profile=pin,proof='No separately supplied Features On Demand repository. OS-integral packages are unaffected.',paths=sorted(rows))
    guard=write(d/'repository.json',contract)
    batch=write(d/'changes.wim.txt',raw)
    rec=write(d/'stage.json',dict(label=label,utc=utc(),source=ln.ORIG,converted=ln.ORIG3,directInput=SOURCE2,servicing=SERV,build=a['build'],binding=BIND,profile=pin,rows=rows,script=h(Path(__file__)),profileScript=b['generator'],pair=conf['pair'],batch=batch,pack=None,packagesSupplied=0,guard=guard,commands=len(lines)))
    print(utc(),'staged',rec,len(rows),len(lines))
if __name__=='__main__':plan(*sys.argv[1:])
