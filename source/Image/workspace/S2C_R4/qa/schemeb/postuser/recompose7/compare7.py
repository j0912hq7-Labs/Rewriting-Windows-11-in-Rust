"""Compare each WIM or ESD result against the original 29716 reference and the approved sources."""
from pathlib import Path
import sys,gzip,collections
sys.path.insert(0,str(Path(__file__).resolve().parent))
from source_inputs7 import *

def key(s):return s.replace('/','\\').casefold()
def rawrow(r):return (json.dumps(r,separators=(',',':'),ensure_ascii=False)+'\n').encode('utf-8')
def read_inventory(path,pin):
    check(sha(small(path))==pin,'inventory pin '+str(path))
    items={};groups=collections.defaultdict(set);h=hashlib.sha256()
    with gzip.open(path,'rb')as src:
        for line in src:
            h.update(line); r=json.loads(line); name=key(r[0])
            check(name not in items and len(r)==9 and r[0].startswith('\\')and r[3]>=1 and bool(r[2])==(r[3]>1),'unique row '+name)
            items[name]=r
            if r[2]:groups[r[2]].add(name)
    check(all(items[k][3]==len(v) for v in groups.values()for k in v),'incomplete alias groups')
    return items,groups,h.hexdigest()
def inspect_result(report,inv,pin):
    old_meta=jsonread(REF/'wim-inventory.json',PINS[REF/'wim-inventory.json'])
    check(old_meta['sha256']==report['original']['sha256']==SOURCE_SHA and old_meta['image']==str(SOURCE),'ref metadata')
    a,ga,h=read_inventory(REF/'wim-inventory.jsonl.gz',PINS[REF/'wim-inventory.jsonl.gz'])
    check(h==old_meta['uncompressed'] and len(a)==128922 and len(ga)==33024,'original inventory')
    b,gb,hb=read_inventory(inv,pin)
    check(len(b)==128764 and len(gb)==32444,'result inventory')
    orig=meta('inserted.json');sec=meta('descriptor_expectations.json')
    ins=report['inserted'];info=report['inputs']
    check(len(ins)==453 and len(sec)==458 and set(orig)==set(ins) and set(info)==set(sec),'input record coverage')
    check(all(item==orig[k] for k,item in ins.items() if k not in LATEST and k!=ANSWER)and ins[ANSWER]['sha256']==report['pair']['internal'],'frozen payload')
    dirs={key(name)for name in sec if name not in ins}
    ledger=meta('link_pairs.json')
    gone={key(n)for n in meta('remove.json')}
    leaves={key(row['active'])for row in ledger}
    retained={key(row['retained'])for row in ledger}
    check(len(ledger)==len(leaves)==len(retained)==599 and len(gone)==610 and a.keys()-b.keys()==gone,'approved removals')
    native={key(n)for n in (SHELL,'/Windows/System32/Taskmgr.exe','/Windows/SysWOW64/explorer.exe','/Windows/SysWOW64/Taskmgr.exe')}
    check((a.keys() & leaves)-gone==native,'active native slots')
    replaced=native|{key(n)for n in (M,U,SYS)}
    fresh={key(n)for n in ins}-replaced|{key(WINRE)}
    check(len(fresh)==447 and len(dirs)==5 and b.keys()-a.keys()==fresh|dirs,'exact additions')
    check({k for k,r in b.items()if r[4] is None}=={key(WINRE)},'single no-ACL resource')
    win=b[key(WINRE)]
    check(win[1:6]==[32,0,1,None,''] and not win[8] and win[7]==[['Unnamed data stream:','0x'+WR_SHA1,725196749]] and
          report['winre']['sha256']==WR_SHA,'same WinRE stream')
    for name,sd in sec.items():
        current=b[key(name)];r=info[name];d=name not in ins
        check(current[1]==r['attributes'] and bool(current[1]&16)==d and current[2:5]==[0,1,sha(sd.encode('ascii'))] and not current[8],'ACL, attributes or file kind '+name)
        if not d:check(ins[name]==dict(sha256=r['sha256'],bytes=r['bytes'],options='--strict-acls'),'plan entry '+name)
        stream=['Unnamed data stream:','0x'+('0'*40 if d else r['sha1']),0 if d else r['bytes']]
        check(current[7]==[stream],'stream for '+name)
    common=a.keys()&b.keys()
    check(len(common)==128312 and sum(bool(a[k][1]&16) for k in gone)==15,'preexisting and removed folders')
    switched=set()
    for k in common:
        x,y=a[k],b[k]
        check(x[:2]==y[:2] and x[4:6]==y[4:6] and x[8:]==y[8:],'name, attribute, ACL, short name or reparse '+k)
        if k in replaced:
            check(y[7]!=x[7] and y[2:4]==[0,1],'replacement not detached '+k)
        else:
            check(x[6:8]==y[6:8],'date or unrelated data changed '+k)
            check(ga.get(x[2],{k})-(gone|native)==gb.get(y[2],{k}),'hard-link neighbourhood '+k)
        if x[3]!=y[3]:switched.add(k)
    extra=switched-retained-replaced
    check(len(switched)==709 and retained<=switched and len(extra)==106 and all(k.startswith('\\windows\\systemapps\\')for k in extra),'alias accounting')
    for row in ledger:
        k,q=key(row['retained']),key(row['active'])
        check(q in ga[a[k][2]] and a[k][3]==b[k][3]+1 and q not in gb.get(b[k][2],()) and
             a[k][3]==row['before'] and b[k][3]==row['after'] and b[k][7][0][1:]==[row['source_resource'],row['bytes']] and
             a[q][7]==a[k][7] and (q not in b or b[q][7]!=a[k][7]),'native alias '+q)
    roots={'winsxs':59763,'servicing\\packages':5046,'system32\\driverstore':2782,'fonts':346,
           'system32\\ime':60,'ime':15,'inputmethod':71,'system32\\inputmethod':22}
    for root,n in roots.items():
        prefix='\\windows\\'+root+'\\'
        paths={k for k in a if k.startswith(prefix)}
        check(paths=={k for k in b if k.startswith(prefix)}and not paths&replaced and sum(not a[k][1]&16 for k in paths)==n,'protected '+root)
    keep=sorted(k for k in common-replaced if not a[k][1]&16)
    proof=hashlib.sha256()
    for k in keep:
        row=b[k]
        proof.update(rawrow([row[0],row[1],row[4:],sorted(gb.get(row[2],{k}))]))
    check(len(keep)==106334 and proof.hexdigest()=='e17d8b15e52f4b518f0948cb893b32d6ec1478e24269e57eb232ac9e1eac13b5','preservation digest')
    return dict(originalPaths=len(a),resultPaths=len(b),hardlinkGroups=len(gb),aliasPairs=len(ledger),preservedFiles=len(keep),
        protected=roots,modified=sorted(replaced),newFiles=len(fresh),newFolders=len(dirs),droppedPaths=len(gone),
        sameExistingACL=len(common),preservationSha256=proof.hexdigest(),inventoryRowsSha256=hb,fullDescriptors=len(sec))
def identical(a_path,a_hash,b_path,b_hash):
    a,ga,_=read_inventory(a_path,a_hash);b,gb,_=read_inventory(b_path,b_hash)
    check(a.keys()==b.keys() and len(a)==128764 and len(ga)==len(gb)==32444,'WIM to ESD path list')
    for k,r in a.items():
        q=b[k]
        check(r[:2]==q[:2] and r[3:]==q[3:] and (not r[2]or ga[r[2]]==gb[q[2]]),'WIM to ESD exact metadata '+k)
    return {'samePaths':len(a),'sameGroups':len(ga)}
def snapshot(image,folder):
    check(folder.is_relative_to(D) and image.parent==folder and image.name in ('install.wim','install.esd'),'private output only')
    before=direct(image);direct(folder,True)
    tool=module(INVENTORY)
    check(tool.TOOL==TOOL,'inventory executable')
    out=folder/'wim-inventory.jsonl.gz'
    check(not out.exists() and out.resolve()==out,'exclusive metadata')
    with out.open('xb')as sink,gzip.GzipFile(fileobj=sink,mode='wb',compresslevel=3,mtime=0)as gz:
        for row in tool.entries(image):gz.write(rawrow(row))
    after=direct(image)
    check(os.path.samestat(before,after) and before.st_size==after.st_size and before.st_mtime_ns==after.st_mtime_ns,'unstable result')
    return out,sha(small(out))
def against_clean01(path,pin,report,proof):
    old=n6_ref()
    a,ga,ha=read_inventory(N6W/'wim-inventory.jsonl.gz',old['inventorySha256'])
    b,gb,hb=read_inventory(path,pin)
    prior=jsonread(N6W/'preservation.json',old['proof'])
    check(ha==prior['inventoryRowsSha256'] and hb==proof['inventoryRowsSha256'] and
          dict(prior,inventoryRowsSha256=hb)==proof,'unchanged system preservation')
    check(len(a)==len(b)==128764 and a.keys()==b.keys() and len(ga)==len(gb)==32444,'N6 path and group sets')
    times=[];changed=[]
    for k,x in a.items():
        y=b[k]
        check(x[:2]==y[:2]and x[3:6]==y[3:6]and x[8:]==y[8:]and
              (not x[2] or ga[x[2]]==gb[y[2]]),'N7 file, links, ACL, short name, reparse '+k)
        if x[6]!=y[6]:
            check(k==key(SHELL),'unexpected timestamp '+k)
            times.append(y[0])
        if x[7]!=y[7]:
            check(k==key(SHELL)and y[7]==[['Unnamed data stream:','0x'+report['inputs'][SHELL]['sha1'],
                  report['desktop']['bytes']]],'unexpected content '+k)
            changed.append(y[0])
    check(len(changed)==1 and key(changed[0])==key(SHELL),'only explorer.exe changes')
    return dict(reference=N6PIN,referenceInventory=old['inventorySha256'],samePaths=len(a),sameGroups=len(ga),
                sameACL=len(a),sameStreams=len(a)-1,streamChanges=changed,dateChanges=sorted(times),
                newInventory=pin,baseArke=N6EXE,newArke=report['desktop']['exe'])
