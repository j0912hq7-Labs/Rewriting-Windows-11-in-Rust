"""Strict manifest. Only approved desktop, four existing XML routes, two local XPS files, regenerated settings and the two unchanged answer files."""
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from profile7 import *
PENDING=P/'argus8/sxs6/panel6/r02/product3'
MENU=HOME/'arke/menu01'
PROFILE6='90c67535e342ad2b3a1b920de3b2226d2d15f518a476777f8d0ff228335984ff'
AKRELEASE='77233629a66c7f6d3029e8a51305bd64f5352109c4169788749d4e8584c64a4d'
AKTEST='04bd720fd1ce7bacf989ded428ba0f1b4a9e14b2bf52139736143d867dfb5e49'
AKINPUT='5eadf7cb72be9e7892e041c308c7aa197a242d17dbdf7f6fc0d6ccc8cd058935'
TREE=F/'n8/sv07'
PROGRAM=TREE/'S2C'
CABSET={XPS+'/'+name:pin for name,pin in CABS.items()}
def desktop():
    r=j(MENU/'release.json',AKRELEASE);t=j(MENU/'test.json',AKTEST);a=j(MENU/'inputs.json',AKINPUT)
    ok(r['rc']==t['rc']==0 and t['results']==[['387','0','14']]and r['source']==t['source']==a['tree'],'targeted tests')
    ok(h(MENU/'changes.zip')==a['delta']and h(MENU/'diff.patch')==a['diff']and h(MENU/'explorer.exe')==r['exe'] and a['recipe']==h(HOME/'arke/rebuild.py'),'Arke compilation')
    for log in (r,t):ok(h(Path(log['log']))==log['logsha'],'actual compiler/test log')
    ok(re.search(rb'test result: ok\. 387 passed; 0 failed; 14 ignored;',read(Path(t['log']))),'shell tests')
    ok(len(a['changed'])==4 and all(k.startswith('workspace-explorer/crates/app/src/s2c_shell') for k in a['changed']),'isolated change')
    return r
def source_set(profile,exe,sha):
    ins={};keys=[M,U,SYS,*catalog.NAMES,SHELL,ARGUS,*PROGS[2:],programs.REGULAR,CP,ANSWER,programs.TASK]
    ok(set(keys)==set(REF5['rows'])-{S2C} and len(keys)==15,'known staged paths')
    for loc in keys:
        if loc in (M,U,SYS):
            ins[loc]=(HERE6/Path(loc).name,profile['policies']['new']if loc==M else profile['base'][loc]['new'])
        elif loc in profile['routes']:
            ins[loc]=(HERE6/Path(loc).name,profile['routes'][loc]['sha256'])
        elif loc==SHELL:
            ins[loc]=(MENU/'explorer.exe',desktop()['exe'])
        else:
            r=REF5['rows'][loc]
            ins[loc]=(Path(r['source']),r['sha256'])
        f,p=ins[loc]
        ok(not f.is_relative_to(SV/'sv05') and f.suffix.lower()not in ('.wim','.esd','.qcow2','.iso') and h(f)==p,'fresh input '+loc)
    a=j(APP/'binding.json',BIND)
    ok(ins[ARGUS]==(Path(a['argus']['path']),a['argus']['sha256']) and a['build']=='r04','original Argus')
    ok(ins[ANSWER]==(Path(REF5['pair']['internalFile']),REF5['pair']['internal']),'internal answer')
    ins[PANEL6]=(exe,sha)
    for file,pin in CABS.items():ins[XPS+'/'+file]=(XR/file,pin)
    return ins
def inventory(rows):
    ok(set(rows)==set(REF5['rows'])|{FEATURES,XPS,PANEL6}|set(CABSET),'scoped files')
    ok({k:v['sha256']for k,v in rows.items()if k.lower().endswith('.cab')}==CABSET and sum(rows[k]['bytes']for k in CABSET)==4059681,'two XPS files only')
    ok({k for k,v in rows.items() if v['kind']=='directory'}=={S2C,FEATURES,XPS},'three own directories')
    ok({p for p in real(TREE,True).rglob('*')}=={Path(v['path'])for v in rows.values()},'no other staging files')
    for k,v in rows.items():
        path=Path(v['path']); isdir=v['kind']=='directory'
        ok(path.is_relative_to(TREE) and path.stat().st_file_attributes==v['attributes'] and real(path,isdir)and(isdir or h(path)==v['sha256'] and path.stat().st_size==v['bytes']),'staged '+k)
    return True
def batch6(rows):
    # Keep the original proven list and order. Mapping of source names is regenerated.
    a=read(SV/'sv05/changes.wim.txt',REF5['batch']).decode('mbcs').splitlines()
    out=[];present=[]
    for l in a[:-3]:
        match=re.fullmatch('add --strict-acls "([^"]+)" "([^"]+)"',l)
        ok(match,'batch')
        f,k=match.groups()
        ok(f==REF5['rows'][k]['path'] and k in rows,'stage name '+k)
        out.append('add --strict-acls "'+rows[k]['path']+'" "'+k+'"')
        present.append(k)
    ok(set(present)=={k for k in rows if k==S2C or not k.startswith(S2C+'/')}and len(present)==len(set(present))==14,'all publish roots')
    tail=['delete --recursive "'+k+'"'for k in [*DESKTOP,runtime.TREE]]
    ok(a[-3:]==tail,'existing desktop and updater scope')
    return ('\r\n'.join(out+tail)+'\r\n').encode('mbcs','strict')
def prepare(exedir,buildpin,binarypin):
    ok(re.fullmatch(r'b[0-9]{2}',exedir)and all(re.fullmatch(r'[0-9a-f]{64}',v) for v in (buildpin,binarypin)),'product')
    btn=PENDING/exedir
    build=j(btn/'build.json',buildpin);exe=btn/'S2CFeatures.exe'
    ok(build['binary']==exe.name and build['sha256']==h(exe)==binarypin and exe.stat().st_size==build['bytes'] and build['machine']=='AMD64 .NET Framework WinForms','feature panel')
    ok(build['protected']=='T134' and build['visible']==139 and build['hiddenCodes']==['T010','T110','T134'] and binarypin=='9bc13fac3f59783c10c9bda3441c97550495b4c86d68736a0268c69f5d86520c' and build['controlRows']==142,'visibility')
    receipt=j(HERE6/'verified.json',PROFILE6)
    ok(receipt['recipe']==h(HOME/'profile7.py') and receipt['export']==PLAN6 and receipt['policies']['original']==receipt['base'][M]['new']and receipt['cabinets']==CABS,'policy')
    check_hive(HERE6/'SOFTWARE',receipt['policies']['new'])
    ins=source_set(receipt,exe,binarypin)
    acl=j(P/'recompose/contract/descriptor_expectations.json','48394f353797709d5cafafbc4e100ba0ed9de1bee6c63b826849e927af7fdc70')
    descs={}
    for k in ins:
        desc=acl[programs.REGULAR] if k==programs.TASK or k in CABSET else acl.get(k,stage.EXE_SD)
        if k in REF5['rows']:ok(digest(desc.encode('ascii'))==REF5['rows'][k]['acl'],'target ACL '+k)
        descs[k]=desc
    ok(not (ROOT/'stage.json').exists() and not TREE.exists(),'unused stage')
    mkdir(TREE)
    rows={}
    for k,t in [(S2C,PROGRAM),(FEATURES,PROGRAM/'Features'),(XPS,PROGRAM/'Features/XPS')]:
        rows[k]=makedir(t,acl[S2C])
    for i,(k,(src,pin))in enumerate(ins.items()):
        dst=PROGRAM/k[len(S2C)+1:] if k.startswith(S2C+'/')else TREE/('p%02d-'%i+src.name)
        rows[k]=dict(stage.save_file(dst,src,pin,descs[k]),kind='file',attributes=32)
    inventory(rows)
    script=batch6(rows)
    support=dict(utc=utc(),files=2,bytes=4059681,policyValue=LOCAL,format=2,items=CABSET,paths=sorted(rows),verified=SHELLTEST,scope='XPS viewer payload + metadata. No full optional feature library or server installers.')
    guard=write(ROOT/'repository.json',support)
    batch=write(ROOT/'changes.wim.txt',script)
    entry=dict(utc=utc(),label='sv07',source=ln.ORIG,converted=ln.ORIG3,servicing=SERV,original=SOURCE2,directInput=SOURCE6['wim'],export=PLAN6,profile=PROFILE6,rows=rows,script=h(Path(__file__)),profileScript=receipt['recipe'],pair=REF5['pair'],batch=batch,guard=guard,packagesSupplied=2,commands=17,build='menu01',binding=BIND,desktop=[AKINPUT,AKRELEASE,AKTEST],panel=dict(exe=binarypin,batch=buildpin,path=str(btn)))
    print(utc(),write(ROOT/'stage.json',entry),len(rows),'entries',len(script.splitlines()),'commands')
if __name__=='__main__':prepare(*sys.argv[1:])
