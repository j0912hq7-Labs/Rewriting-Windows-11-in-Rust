"""Cold, non-mounted copy from the dedicated virtual disk. Validate feature records and compare against the original OEM Server set."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvsxs8 import *
from hvread8 import cold,walk
GRAPH8='494916534202dd3f682f356b53e11acc8b14c84804a952ced557d423a9fc8dde'
ORIGINAL=j(PLAN8/'server.json',j(PLAN8/'graph.json',GRAPH8)['proofs']['server'])
KEY8=r'Microsoft\Windows NT\CurrentVersion'
def text8(d,x,name):
    return read(d/'logs'/name,x['logs'][name]).decode('utf-8-sig','replace').replace('\r','')
def rows8(s):
    ok('10.0.29716.1001'in s and 'The operation completed successfully.'in s,'DISM feature query')
    rows=[(a.strip(),b.strip())for l in s.splitlines()if ' | 'in l and not l.startswith(('-','Feature Name'))for a,b in [l.split('|',1)]]
    ok(len(rows)==len(dict(rows)) and len(rows)>=95,'feature records')
    return dict(rows)
def origin8(run,pin,script,src):
    ok(re.fullmatch('run[0-9]{2}',run),'run id')
    d=STUDY/run
    proof=j(d/'observed.json',pin);done=j(d/'exit.json',proof['exit']);plan=j(d/'plan.json',done['plan'])
    ok(proof['run']==run and proof['complete']and proof['source']==src and done['rc']==0 and done['complete']and done['serial']==h(d/'serial.log'),'completed')
    ok(proof['script']==h(HOME/'hvread8.py')and plan['app']['program']==h(HOME/script)and plan['files']==src and plan['iso']==proof['iso'],'lab inputs')
    ok(j(HOME/plan['boot']/'verified.json',proof['iso'])['script']==h(HOME/plan['boot']/'src/QA6.CMD'),'recipe')
    ok(all(h(d/'logs'/k)==v for k,v in proof['logs'].items()),'evidence files')
    return d,proof,done,plan
def export8(run,pin,script,src,label,name='QA.WIM',marker='COMMITTED ',expected=None):
    ok(re.fullmatch('[a-z0-9]{2,12}',label)and re.fullmatch('[a-zA-Z0-9_-]{1,25}\\.WIM',name),'output')
    d,x,done,plan=origin8(run,pin,script,src)
    ok(marker in read(d/'serial.log').decode('ascii','replace'),'commit step')
    disk=D/'sxs6'/('hv08'+run)/'work.qcow2'
    ok(str(disk)==plan['disk']and sig(disk)==done['stat']and h(disk.parent/'vars.fd')==done['vars'],'closed disk')
    qc,parts,ntfs,rang,locked=cold.w.dependencies()
    with locked(disk)as f:
        ok(not f.writable() and os.path.samestat(os.fstat(f.fileno()),real(disk).stat())and h(disk)==x['disk'],'source digest')
        im=qc(f);ok(im.size==plan['format']['virtual-size']and not im.has_backing_file and not im.has_data_file,'unbacked')
        buf=im.open();mbr=buf.read(512)
        rows=[struct.unpack_from('<B3sB3sII',mbr,446+16*i)for i in range(4)]
        offset,n=rows[0][-2:]
        ok(mbr[510:]==b'\x55\xaa'and [r[2]for r in rows]==[7,0,0,0]and offset==2048 and (offset+n)*512<=im.size,'volume')
        fs=ntfs(rang(buf,offset*512,n*512));ok(fs.volume_name=='S2CF6LAB'and fs.cluster_size==4096,'NTFS')
        entry=walk(fs.mft.get(5))[name]
        count=entry.size()
        ok(not entry.is_reparse_point()and not entry.is_dir()and 3*GIB<count<13*GIB,'WIM size')
        lab=mkdir(STUDY/label);space(D,count/GIB+12)
        target=mkdir(D/'sxs6'/('hv08'+label));tree=mkdir(target/'ref')
        dst=tree/'QA.WIM';outcheck(dst)
        result=hashlib.sha256()
        with entry.open()as srcfile,dst.open('xb')as fp:
            while block:=srcfile.read(8<<20):
                ok(fp.write(block)==len(block),'WIM copy')
                result.update(block)
            fp.flush();os.fsync(fp.fileno())
        ok(sig(disk)==done['stat']and dst.stat().st_size==count and h(dst)==result.hexdigest(),'stable copy')
    if expected:ok(result.hexdigest()==expected,'expected input')
    out=dict(at=utc(),observed=pin,source=src,disk=x['disk'],name=run,file=name,sha256=result.hexdigest(),bytes=count,program=h(Path(__file__)),image=str(dst))
    receipt=write(lab/'copy.json',out)
    print(utc(),label,'clean copy',receipt,count,flush=True)
    return receipt
def inventory8(label,pin,edition,extra=()):
    ok(re.fullmatch('[a-z0-9]{2,12}',label),'label')
    lab=STUDY/label
    doc=j(lab/'copy.json',pin)
    w=D/'sxs6'/('hv08'+label)/'ref/QA.WIM'
    ok(doc['image']==str(w)and w.stat().st_size==doc['bytes'],'image')
    with ExitStack()as held:
        sig0=acquire(held,w,doc['sha256'])
        if not (lab/'verify.json').exists():cmd([tool(),'verify',w],lab,'verify')
        v=j(lab/'verify.json');ok(v['rc']==0 and h(lab/'verify.log')==v['sha256']and v['argv']==list(map(str,[tool(),'verify',w])),'verify')
        data=ln.call('info',w,'--xml')
        if not (lab/'metadata.xml').exists():write(lab/'metadata.xml',data)
        ok(read(lab/'metadata.xml')==data,'metadata')
        xml=data.decode('utf-16',errors='ignore').split('</WIM>')[0]+'</WIM>'
        win,=ET.fromstring(xml).findall('IMAGE/WINDOWS')
        ok(win.findtext('VERSION/BUILD')=='29716' and win.findtext('VERSION/SPBUILD')=='1001' and win.findtext('LANGUAGES/DEFAULT')=='zh-CN','version')
        print(utc(),'wim flags',win.findtext('EDITIONID'),flush=True)
        if not(lab/'wim-inventory.jsonl.gz').exists():
            inv,ih=ln.audit.inventory(lab,w)
            write(lab/'tree.json',dict(hash=ih,source=pin))
        inv=lab/'wim-inventory.jsonl.gz';ih=h(inv)
        ok(j(lab/'tree.json')==dict(hash=ih,source=pin),'inventory hash')
        want=[M,SYS,U,'/Windows/System32/config/DEFAULT','/Windows/System32/config/COMPONENTS',*extra]
        key=ln.audit.prior.compare.key
        paths={key(p):p for p in want};found={};groups=collections.defaultdict(list)
        def readrows():
            with gzip.open(inv,'rb')as fp:
                for line in fp:
                    rec=json.loads(line);n=key(rec[0])
                    if n in paths:found[n]=rec
                    if rec[3]>1:groups[rec[2]].append((n,rec[3]))
                    yield rec
        focal=take(readrows())
        ok(all(len(v)==size for v in groups.values()for k,size in v),'consistent hardlinks')
        diff=delta(ORIGINAL,focal);det={'proof':focal,'delta':diff}
        if not(lab/'focus.json').exists():write(lab/'focus.json',det)
        ok(j(lab/'focus.json')==det,'comparison')
        meta={}
        for name,q in paths.items():
            raw=ln.redisk(w,q)
            ok(['Unnamed data stream:','0x'+hashlib.sha1(raw).hexdigest(),len(raw)]in found[name][7],'file '+q)
            dst=lab/Path(q).name
            if not dst.exists():write(dst,raw)
            ok(h(dst)==digest(raw),'same readback')
            meta[q]=dict(bytes=len(raw),sha256=digest(raw),file=dst.name)
        with ln.Hive(lab/'SOFTWARE')as hive:
            values={k:hive.get(KEY8,k)for k in ['EditionID','InstallationType','BuildLabEx','DisplayVersion']}
            cbs={n.lower():n for n in hive.children(REG)}
            state={k:(hive.get(REG+'\\'+cbs[k],'CurrentState')if k in cbs else None) for k in sorted(n[:-4]for n in PAIRS if n.endswith('.mum'))}
        with ln.Hive(lab/'SYSTEM')as hv:
            drivers={k:hv.get('ControlSet001\\Services\\'+k,'Start')for k in ['storqosflt','vmms','vmcompute','hns','vmswitch','vmicvss']}
        ok(values['EditionID']==edition and values['BuildLabEx'].startswith('29716.1001.')and sig(w)==sig0,'edition')
        print('members',focal['kinds'],'missing',diff['missingKinds'],'modified',len(diff['changed']),'link differences',len(diff['lostLinks']),'CBS states',dict(collections.Counter(state.values())),'services',drivers,flush=True)
        z=dict(origin=pin,program=h(Path(__file__)),metadata=h(lab/'metadata.xml'),image=str(w),sha256=doc['sha256'],bytes=doc['bytes'],inventory=ih,links=len(groups),focus=h(lab/'focus.json'),files=meta,edition=values,packageStates=state,packageCount=len(cbs),services=drivers,verify=h(lab/'verify.json'))
        return write(lab/'verified.json',z)

def controls8():
    from hvcontrol8 import CARRIERPIN
    recorded={}
    for run,pin,script,source in [('run03','a01dbc28769f0f31cb8cdf06d75f0e441e1e06dcbda64e8758296616bf0c4b96','hvroles8.py',SOURCE8),('run04','ce29c5fb4734258333b1c497b60d4fd4d9b479c9106ead0b10447dd3f0340c0a','hvcontrol8.py',CARRIERPIN)]:
        d=STUDY/run
        x=j(d/'observed.json',pin);exit=j(d/'exit.json',x['exit'])
        ok(exit['rc']==0 and x['source']==source and all(h(d/'logs'/k)==v for k,v in x['logs'].items()),'records')
        ok('The operation completed successfully.'in text8(d,x,'discard.txt'),'no commit')
        if run=='run03':
            raw=text8(d,x,'roles-17.log')
            hits=[s.split('package: ')[1].split(':')[0]for s in raw.splitlines()if 'Only package owners can remove package: 'in s]
            ok(not x['complete']and len(hits)==14 and 'GROUP-13 post 0'in read(d/'serial.log').decode('ascii','replace'),'first attempt')
            info=dict(reason='package owners',items=hits,error='0x80070005')
        else:
            origin8(run,pin,script,source)
            rows=[rows8(text8(d,x,'table-'+k+'.txt'))for k in ('before','added','enabled')]
            added=set(rows[1])-set(rows[0]);changed={n for n,v in rows[1].items()if rows[2][n]!=v}
            ok(list(map(len,rows))==[142,151,151]and all(rows[1][n]==rows[2][n]==v for n,v in rows[0].items()),'no state drift')
            ok(changed==set(ROLE+TOOLS+DEP) and all(rows[1][n]=='Disabled'for n in added) and all(rows[2][n]=='Enabled'for n in changed),'role')
            audit=text8(d,x,'audit.txt')
            ok(all('enabled '+f in audit for f in ['vmms.exe','virtmgmt.msc','vmconnect.exe','vmwp.exe','OptionalFeatures.exe'])and 'unmodified -2146498548 'in audit,'payload')
            info=dict(stages=rows,count=list(map(len,rows)),added=sorted(added),enabled=sorted(changed),previousLookup='0x800f080c',online=False)
        recorded[run]=dict(receipt=pin,source=source,exit=x['exit'],disk=x['disk'],bytes=exit['bytes'],complete=x['complete'],logs=len(x['logs']),analysis=info)
    print('analysis',write(STUDY/'controls34.json',dict(utc=utc(),script=h(Path(__file__)),cases=recorded,noCommit=True)))
def first8(pin):
    d,x,*_=origin8('run05',pin,'hvcheckpoint8.py',SOURCE8)
    before,after=[rows8(text8(d,x,k+'.txt'))for k in ('before','after')]
    audit=text8(d,x,'audit.txt')
    state={k:after.get(k)for k in ROLE+TOOLS+DEP+KEEP+BASIC}
    ok(len(before)==314 and all(after[n]=='Disabled'for n in ROLE+TOOLS+DEP)and all(after[n]=='Enabled'for n in BASIC),'first phase features')
    ok(all('GROUP-%d post 0 '%k in audit for k in range(4,14))and 'GROUP-17'not in audit and 'desktop 0 'in audit and 'COMMITTED 'in read(d/'serial.log').decode('ascii','replace'),'first phase')
    health=text8(d,x,'check.txt')
    summary=dict(origin=pin,before=len(before),after=len(after),selected=state,checks=health[-440:],healthy='No component store corruption detected.'in health,script=h(Path(__file__)))
    print('first',summary,flush=True)
    if not(d/'summary.json').exists():write(d/'summary.json',summary)
    ok(j(d/'summary.json')==summary,'summary')
    a=export8('run05',pin,'hvcheckpoint8.py',SOURCE8,'c1')
    print('C1',inventory8('c1',a,'ServerDatacenter'),flush=True)
if __name__=='__main__':
    if sys.argv[1:]==['controls']:controls8()
    elif sys.argv[1]=='first':first8(sys.argv[2])
    elif sys.argv[1]=='tree':print('receipt',inventory8(sys.argv[2],sys.argv[3],sys.argv[4]))
    else:raise ValueError('mode')
