"""Create a fresh, separately verifiable install.wim. All physical image work is under an explicit private NTFS directory."""
from pathlib import Path
import sys,shutil,os,time,subprocess as sp
sys.path.insert(0,str(Path(__file__).resolve().parent))
from desktop8 import *
guard=prior.module(prior.GUARD)
ok(h(HOME/'desktop8.py')=='b68a8d58c6d3a66644179699f133f8c542d19b5622df5e00cce3f507d9644ebd','profile generator')
def inputs8(root,profile):
    files={}
    keys=[M,U,SYS,*catalog.NAMES,SHELL,ARGUS,*PROGS[2:],programs.REGULAR,CP,ANSWER,programs.TASK]
    ok(set(keys)==set(REF5['rows'])-{S2C} and len(keys)==15,'target locations')
    for loc in keys:
        if loc in profile['hives']:files[loc]=(root/'profile'/Path(loc).name,profile['hives'][loc])
        elif loc in profile['routes']:files[loc]=(root/'profile'/Path(loc).name,profile['routes'][loc]['sha256'])
        elif loc==SHELL:files[loc]=(MENU8/'explorer.exe',ARKE8)
        else:
            v=REF5['rows'][loc];files[loc]=(Path(v['source']),v['sha256'])
    bind=j(APP/'binding.json',BIND)
    ok(files[ARGUS]==(Path(bind['argus']['path']),bind['argus']['sha256'])and bind['build']=='r04','Argus')
    ok(files[ANSWER]==(Path(REF5['pair']['internalFile']),REF5['pair']['internal']),'answer file')
    for name,digest8 in CABS.items():files[XPS+'/'+name]=(XR/name,digest8)
    for loc,(p,v) in files.items():
        ok(not p.is_relative_to(SV/'sv05')and p.suffix.lower()not in('.wim','.esd','.qcow2','.iso')and h(p)==v and 's2cfeatures'not in loc.lower(),'independent input '+loc)
    return files
def inventory8(rows,tree):
    ok(set(rows)==set(REF5['rows'])|{FEATURES,XPS}|set(CABFILES),'declared desktop only')
    ok({k:v['sha256']for k,v in rows.items()if k.lower().endswith('.cab')}==CABFILES and sum(rows[k]['bytes']for k in CABFILES)==4059681,'just XPS and metadata')
    ok({k for k,v in rows.items() if v['kind']=='directory'}=={S2C,FEATURES,XPS},'scoped directory roots')
    ok({p for p in real(tree,True).rglob('*')}=={Path(v['path'])for v in rows.values()},'no extra staged files')
    for k,v in rows.items():
        p=Path(v['path']);folder=v['kind']=='directory'
        ok(p.is_relative_to(tree) and p.stat().st_file_attributes==v['attributes']and real(p,folder)and(folder or h(p)==v['sha256'] and p.stat().st_size==v['bytes']),'staged '+k)
    return True
def stage8(label,pin):
    ok(label in ('sv08q','sv08'),'new image only')
    q,root,top=config8(label)
    baseDoc=select8(label,pin)
    profile=replay8(label,pin)
    proof=h(root/'profile/verified.json')
    ok(REF5['pair']==base()['pair'],'owner answer')
    tree=top/'payload';program=tree/'S2C'
    sources=inputs8(root,profile)
    for k in ('internal','external'):
        p=Path(REF5['pair'][k+'File'])
        ok(h(p)==REF5['pair'][k]and p.stat().st_size==REF5['pair'][k+'Bytes'],'answer digest')
    desc=j(P/'recompose/contract/descriptor_expectations.json','48394f353797709d5cafafbc4e100ba0ed9de1bee6c63b826849e927af7fdc70')
    descriptions={}
    for k in sources:
        sd=desc[programs.REGULAR] if k==programs.TASK or k in CABFILES else desc.get(k,stage.EXE_SD)
        if k in REF5['rows']:ok(digest(sd.encode('ascii'))==REF5['rows'][k]['acl'],'expected permissions '+k)
        descriptions[k]=sd
    if not top.exists():mkdir(top)
    out=root/'stage.json'
    if not out.exists():
        ok(not tree.exists(),'empty stage')
        mkdir(tree)
        rows={}
        for k,path in [(S2C,program),(FEATURES,program/'Features'),(XPS,program/'Features/XPS')]:
            rows[k]=makedir(path,desc[S2C])
        for i,(k,(source,v))in enumerate(sources.items()):
            target=program/k[len(S2C)+1:]if k.startswith(S2C+'/')else tree/('p%02d-'%i+source.name)
            rows[k]=dict(stage.save_file(target,source,v,descriptions[k]),kind='file',attributes=32)
        inventory8(rows,tree)
        script=batch6(rows)
        ok(len(script.splitlines())==17 and b'S2CFeatures'not in script,'no legacy launcher')
        m=write(root/'changes.wim.txt',script)
        data=dict(utc=utc(),label=label,fromServer=ln.ORIG,profile=proof,directInput=baseDoc['sha256'],basis=pin,stagePolicy=TEMPLATE,script=h(Path(__file__)),rows=rows,batch=m,pair=REF5['pair'],packagesSupplied=2,desktop=COMPILER8,commands=17,nativeFeatures=True)
        write(out,data)
    sealed=j(out)
    ok(sealed['label']==label and sealed['script']==h(Path(__file__))and sealed['basis']==pin and sealed['directInput']==baseDoc['sha256']and sealed['profile']==proof and sealed['pair']==REF5['pair'],'staging')
    inventory8(sealed['rows'],tree)
    print('staged',h(out),flush=True)
    return sealed
def work8(d,tag,argv,stdin=None,metadata=False):
    ok(argv[0]in('export','info','update','verify')and re.fullmatch('[a-z0-9_-]+',tag),'tool scope')
    log=d/(tag+'.log');outcheck(log)
    a=[str(TOOL),*map(str,argv)]
    print(utc(),tag,'start',flush=True)
    if metadata:
        op=sp.run(a,cwd=d,stdin=sp.DEVNULL,stdout=sp.PIPE,stderr=sp.PIPE,creationflags=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS)
        write(log,op.stderr);payload=op.stdout
    else:
        with log.open('xb')as fp:op=sp.run(a,cwd=d,input=stdin,stdout=fp,stderr=sp.STDOUT,creationflags=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS)
        payload=None
    write(d/(tag+'.json'),dict(utc=utc(),rc=op.returncode,args=a,log=h(log),stdin=digest(stdin)if stdin else None))
    ok(op.returncode==0,(tag,op.returncode,read(log)[-300:]))
    return payload
def assemble8(label,pin):
    ok(label in ('sv08q','sv08'),'fresh integration')
    q,root,top=config8(label)
    doc=select8(label,pin);source=Path(doc['image']);r=stage8(label,pin)
    d=root/'wim';folder=top/'wim'
    if not d.exists():mkdir(d)
    if not folder.exists():mkdir(folder)
    target=folder/'install.wim'
    outcheck(target);ok(not(d/'complete.json').exists()and shutil.disk_usage(folder).free>16*2**30,'clean output')
    script=read(root/'changes.wim.txt',r['batch'])
    ok(script==batch6(r['rows'])and len(r['rows'])==20 and len(script.splitlines())==17,'one integration')
    pair=r['pair']
    with ExitStack()as held:
        for p in (source,TOOL,Path(pair['internalFile']),Path(pair['externalFile'])):guard.handle(held,real(p),False)
        for row in r['rows'].values():
            foldertype=row['kind']=='directory'
            guard.handle(held,real(Path(row['path']),foldertype),foldertype)
        inventory8(r['rows'],top/'payload')
        ok(h(source)==doc['sha256']and source.stat().st_size==doc['bytes']and r['directInput']==doc['sha256'],'cold WIM origin')
        write(d/'autounattend.xml',read(Path(pair['externalFile']),pair['external']))
        write(d/'unattend.xml',read(Path(pair['internalFile']),pair['internal']))
        write(d/'changes.wim.txt',script)
        plan=write(d/'complete.json',dict(started=utc(),label=label,server=ln.ORIG,pre=pin,directInput=doc['sha256'],stage=h(root/'stage.json'),profile=r['profile'],tool=h(TOOL),generator=h(Path(__file__)),batch=r['batch'],inputs=r['rows'],pair=pair,commands=17,featurePanel=False))
        work8(d,'base-export',['export',source,1,target,'--check','--threads=5'])
        desc='S2C 29716.1001 Server conversion - zh-CN'
        work8(d,'identity',['info',target,1,'--image-property=NAME=Windows 11 IoT Enterprise','--image-property=DISPLAYNAME=Windows 11 IoT Enterprise','--image-property=DISPLAYDESCRIPTION='+desc,'--image-property=DESCRIPTION='+desc])
        work8(d,'one-pass',['update',target,1,'--rebuild','--check','--threads=5'],script)
        guard.handle(held,real(target),False)
        inventory8(r['rows'],top/'payload')
        ok(h(source)==doc['sha256']and j(root/'stage.json')==r,'unchanged inputs')
        item=dict(utc=utc(),label=label,plan=plan,stage=h(root/'stage.json'),source=pin,script=h(Path(__file__)),image=str(target),bytes=target.stat().st_size,sha256=h(target),pair=pair,priorInstallationUsed=False)
        print('assembled',write(d/'assembled.json',item),item['sha256'],item['bytes'],flush=True)
if __name__=='__main__':
    if sys.argv[1]=='stage':stage8(sys.argv[2],sys.argv[3])
    elif sys.argv[1]=='assemble':assemble8(sys.argv[2],sys.argv[3])
    else:raise ValueError('mode')
