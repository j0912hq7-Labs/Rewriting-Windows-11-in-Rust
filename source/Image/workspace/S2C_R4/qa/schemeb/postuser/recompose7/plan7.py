"""Construct one pure N7 build input from the pinned 430-line recipe."""
from source_inputs7 import *
FEEDBACK_PIN=prior6.FEEDBACK_PIN
read_receipt=prior6.read_receipt
inventory_paths=prior6.inventory_paths
files=prior6.files
auth=prior6.auth
quoted=prior6.quoted
code=prior6.code
def selected(pairs,rec):
    picked=prior6.selected(pairs,rec)
    check(picked[4]==(PAN,F/'extreme01')and len(picked)==427,'Panther replacement position')
    picked[4]=(PAN,N6STAGE)
    check(picked[5]==(SHELL,F/'rehearsal51/program-0.exe'),'prior desktop source')
    picked[5]=(SHELL,N7STAGE)
    return picked
def build_batch(pairs,rec):
    n6_ref()
    old=small(N6W/'changes.wim.txt',N6BATCH)
    lines=old.decode('mbcs').splitlines()
    check(lines[4]=='add --strict-acls '+quoted(N6STAGE)+' '+quoted(PAN) and
          lines[5]=='add --strict-acls '+quoted(F/'rehearsal51/program-0.exe')+' '+quoted(SHELL),'verified N6 sources')
    lines[5]='add --strict-acls '+quoted(N7STAGE)+' '+quoted(SHELL)
    rows=['add --strict-acls '+quoted(p)+' '+quoted(k)for k,p in selected(pairs,rec)]
    rows+=['delete --recursive '+quoted(k)for k in REMOVE]
    rows+=['add --no-acls '+quoted(WR)+' '+quoted(WINRE)]
    raw=('\r\n'.join(lines)+'\r\n').encode('mbcs','strict')
    check(lines==rows and len(lines)==len(set(lines))==430 and
          [idx for idx,(x,y)in enumerate(zip(raw.splitlines(),old.splitlines()))if x!=y]==[5] and
          raw.replace(quoted(N7STAGE).encode('mbcs'),quoted(F/'rehearsal51/program-0.exe').encode('mbcs'))==old,
          'exactly one desktop executable source changed')
    return raw
def audit_files(pairs,rec,pair):
    sources,dirs=files(selected(pairs,rec))
    attributes=meta('attributes_after.json');sec=meta('descriptor_expectations.json')
    entries=meta('inserted.json')
    check(len(attributes)==458 and set(attributes)==set(sec),'attribute entries')
    report={}
    for name,p in {**dirs,**sources}.items():
        d=name in dirs
        st=direct(p,d)
        a=attributes[name]
        check(p.drive=='F:' and sec[name]==a['Security Descriptor'] and st.st_file_attributes==int(a['Attributes'],16) and a['Link Count']=='1','ACL or attributes '+name)
        row={'path':str(p),'kind':'directory'if d else 'file','daclOwnerGroupSha256':auth(p,name,sec[name]),
            'attributes':st.st_file_attributes,'saclRequiresImageReadback':'S:(' in sec[name]}
        if not d:
            actual=digest(p);entry=entries[name]
            if name==ANSWER:
                check(actual['sha256']==pair['internal']and actual['bytes']==pair['internalBytes']and
                      a['Hash']!='0x'+actual['sha1'],'N7 answer stream')
                entry.update(sha256=actual['sha256'],bytes=actual['bytes'])
            elif name==SHELL:
                info=desk7()
                check(actual['sha256']==info['exe'] and actual['bytes']==info['bytes'] and
                      p==N7STAGE and actual['sha256']!=N6EXE,'new shell stream')
                entry.update(sha256=actual['sha256'],bytes=actual['bytes'])
            elif rec and name in LATEST:
                entry.update(sha256=rec['changed'][name],bytes=actual['bytes'])
                check(a['Hash']!='0x'+actual['sha1'],'expected change '+name)
            else:check(a['Hash']=='0x'+actual['sha1'] and a['Uncompressed size']==str(actual['bytes'])+' bytes','prior stream '+name)
            check(entry==dict(bytes=actual['bytes'],sha256=actual['sha256'],options='--strict-acls'),'file digest '+name)
            row.update(actual)
        report[name]=row
    check(entries[ANSWER]['sha256']==pair['internal'] and sum(int(x['saclRequiresImageReadback']) for x in report.values())==4,'native ACL profiles')
    return report,entries
def verify_client():
    src=digest(SOURCE)
    check(src['sha256']==SOURCE_SHA and src['bytes']==5188719471 and src['mtime_ns']==meta('build.json')['source']['stamp']['mtime_ns'],'original client digest')
    wr=digest(WR);check(wr['sha256']==WR_SHA and wr['sha1']==WR_SHA1 and wr['bytes']==725196749 and wr['attributes']==32,'original WinRE')
    return src,wr
def exact_plan(report,batch,pair):
    base=jsonread(N6W/'complete.json',N6PLAN)
    a=desk7(report['desktopPin'])
    check(pair==pair6(pair['internal'],pair['external'])and report['pair']==base['pair']==pair and
          report['batch']==sha(batch) and report['stage']=='complete' and report['commands']==430 and
          report['desktop']==a and report['release']==a['receipt'],'bound N7 inputs')
    check({k:v for k,v in report.items()if k not in ('batch','inputs','inserted','release','desktop','desktopPin')}==
          {k:v for k,v in base.items()if k not in ('batch','inputs','inserted','release')},'all common N6 sources')
    for section in ('inputs','inserted'):
        old=base[section];new=report[section]
        check(old.keys()==new.keys()and {k for k in old if old[k]!=new[k]}=={SHELL},'source isolation '+section)
        x,y=old[SHELL],new[SHELL]
        check(x.keys()==y.keys()and all(x[n]==y[n]for n in x if n not in
              ('path','sha256','sha1','bytes','mtime_ns')),'ACL and type parity '+section)
    check(report['inputs'][SHELL]['path']==str(N7STAGE)and
          report['inserted'][SHELL]==dict(sha256=a['exe'],bytes=a['bytes'],options='--strict-acls'),
          'new desktop bytes')
    return True
def project(rec,pair):
    inspect_contract();sources=code();pairs,_=inventory_paths()
    check(read_receipt(FEEDBACK_PIN)==rec,'feedback inputs')
    audited,entries=audit_files(pairs,rec,pair)
    print(instant(),'verified 453 NTFS files, 5 directories and pinned source records',flush=True)
    src,wr=verify_client()
    batch=build_batch(pairs,rec)
    result=dict(stage='complete',feedbackPin=FEEDBACK_PIN,original=src|dict(path=str(SOURCE)),winre=wr|dict(path=str(WR)),
        sources=sources,inputs=audited,inserted=entries,pair=pair,batch=sha(batch),commands=430,release=desk7()['receipt'],desktop=desk7(),desktopPin=sha(small(N7FILE)))
    exact_plan(result,batch,pair)
    return result,batch
