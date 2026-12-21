"""Compare the fresh product to an independently built QA image. Content changes must be listed and classified before packing."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from master8 import *
QAISO='a06c973e84774552427fc5c3d96614298c8c9a3cbab817d6dde84b0793c7569e'
CASEL1='c4a3c33a52679237c592c8420b9e2e14b3c46d0ce65e158361846191d58e9214'
MASTER='dc823d0327a69df6e37ca92e0b3cecd3c7985500bb8c11f27fda2a49b473553d'
ok(h(HOME/'master8.py')==MASTER,'recipe')
def compare8(pin):
    native8('sv08','wim',pin)
    tests=j(KIT8/'sv08q/iso01/verified.json',QAISO)
    ok(tests['verifiedSource']==WQ and tests['testOnly'],'boot image')
    qa,pr=[j(HOME/label/'wim/verified.json',p) for label,p in [('sv08q',WQ),('sv08',pin)]]
    ok(tests['sourceWim']==qa['imageSha256']and pr['format']==qa['format']=='wim'and pr['imageSha256']!=qa['imageSha256'],'independent outputs')
    ok(all(qa[k]==pr[k]for k in ['source','pair','winre','verifier','commands','addedCabs','nativePanel','roleFiles','servicing']),'same source policies')
    root0=HOME/'sv08q';root=HOME/'sv08'
    c1=j(STUDY8/'c1/verified.json',CASEL1)
    audit1=j(STUDY8/'run05/summary.json','af7f4e64b5cf50eeeaf51b6742178e5c8900e2ad20b638ddf392b6be4bd94aa4')
    ok(audit1['healthy']and audit1['before']==314 and audit1['after']==152,'C1 role approval')
    setups=[];inputs=[];tables=[];profiles=[]
    for label,w,n in [('sv08q',qa,'run07'),('sv08',pr,'run08')]:
        d,r,x=config8(label)
        doc=j(d/'verified.json',w['pre'])
        witness=j(d/'copy.json',doc['origin'])
        ok(witness['name']==n and witness['sha256']==w['directInput']and witness['program']==CAPTURE,'clean preparation')
        source='fresh'if label=='sv08'else'pilot'
        z=STUDY8/('profile-'+source)
        header=j(z/'source.json',witness['source'])
        rendered=j(z/'standalone.json',header['basis'])
        ok(rendered['metrics']['sha256']==(c1['sha256']if label=='sv08'else ln.ORIG)and rendered['input']==(CASEL1 if label=='sv08'else'oem'),'actual sources')
        summary=j(STUDY8/n/'summary.json')
        ok(summary['preCommitDisabled'] and not summary['cycleTested']and summary['observed']==witness['observed'],'default off')
        ok(all(summary['states']['configured'][k]=='Disabled' for k in summary['added'])and len(summary['states']['configured'])==151 and len(summary['added'])==9,'nine optional nodes disabled')
        tables.append(summary['states'])
        ok(doc['packageStates']==c1['packageStates']and len(doc['packageStates'])==144,'Server package states preserved')
        focus=j(d/'focus.json',doc['focus'])
        ok(not focus['delta']['missing']and not focus['delta']['changed'],'OEM components')
        inputs.append(dict(wim=w['imageSha256'],pre=w['pre'],origin=witness['source'],basis=header['basis'],parent=rendered['input'],disjoint=rendered['metrics'],metadata=rendered['metadata'],states=doc['packageStates'],dism=summary['observed'],linksComparedToOEM=focus['delta']['lostLinks']))
        setups.append(j(r/'stage.json',w['stage']))
        profiles.append(j(r/'profile/verified.json',w['profile']))
        ok(j(r/'wim/native.json')['image']==w['imageSha256'],'reader')
    ok(inputs[0]['metadata']==inputs[1]['metadata']and inputs[0]['linksComparedToOEM']==inputs[1]['linksComparedToOEM']and tables[0]==tables[1],'role equivalence')
    ok(all(profiles[0][k]==profiles[1][k]for k in ['program','desktop','desktopTree','routes','features','information','aboutPolicy','serviceStart']),'identical desktop recipe')
    for attr,keys in [('changes',[M,SYS,U]),('extra',[M,SYS])]:
        for loc in keys:ok(profiles[0][attr][loc]['operations']==profiles[1][attr][loc]['operations'],'identical operations '+loc)
    ra,rb=[k['rows']for k in setups]
    ok(ra.keys()==rb.keys()and all(ra[k]['acl']==rb[k]['acl']and ra[k]['kind']==rb[k]['kind']and (k in (M,SYS,U)or ra[k].get('sha256')==rb[k].get('sha256'))for k in ra),'identical inputs except regenerated hives')
    a0,ga,ca=inventoryTable(root0/'wim/wim-inventory.jsonl.gz',qa['inventorySha256'])
    b0,gb,cb=inventoryTable(root/'wim/wim-inventory.jsonl.gz',pr['inventorySha256'])
    names0=set(a0)-set(b0);names1=set(b0)-set(a0)
    content=[];properties=[];links=[];clockCount=0
    for k in sorted(a0.keys()&b0.keys()):
        lhs=a0[k];rhs=b0[k]
        if lhs[7]!=rhs[7]:content.append(k)
        if lhs[6]!=rhs[6]:clockCount+=1
        if lhs[:2]!=rhs[:2]or lhs[4:6]!=rhs[4:6]or lhs[8:]!=rhs[8:]:properties.append(k)
        if lhs[3]!=rhs[3]or ga.get(lhs[2],{k})!=gb.get(rhs[2],{k}):links.append(k)
    report=dict(script=h(Path(__file__)),c1=CASEL1,qa=WQ,release=pin,qaDisk=QAISO,qaSha256=qa['imageSha256'],releaseSha256=pr['imageSha256'],inputs=inputs,states=tables[0]['configured'],added=sorted(set(tables[0]['configured'])-set(tables[0]['before'])),content=content,onlyQA=sorted(names0),onlyRelease=sorted(names1),properties=properties,linkMismatches=links,timeDifferences=clockCount,paths=len(b0),groups=len(gb),profileOperationsEqual=True,desktopPayloadsEqual=True)
    print('crosscheck',persistence(root,'comparison.json',report),'files',len(b0),'new',len(names1),'gone',len(names0),'changes',len(content),'meta',len(properties),'links',len(links),'times',clockCount,flush=True)
    print('content',content[:18],'new',sorted(names1)[:8],'gone',sorted(names0)[:8],'attrs',properties[:5],flush=True)
if __name__=='__main__':compare8(sys.argv[1])
