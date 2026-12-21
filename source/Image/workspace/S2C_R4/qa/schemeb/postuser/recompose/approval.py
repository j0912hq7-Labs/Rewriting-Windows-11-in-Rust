"""Pin the N5 ledger, trial metadata, and independent clean WIM before authoring media."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
import recompose as rc
from source_inputs import check,direct,small,jsonread,sha,encode,digest
from source_inputs import ROOT,R,S,D,ANS,SETUP_SHA,EXTERNAL,INTERNAL,WR_SHA,SOURCE_SHA,BASE_SHA
import datetime,hashlib,importlib.util,json,re
LEDGER=ROOT/'qa/schemeb/nn/ledger.py'
LEDGER_HASH='e12e8658b4aac538c5ab9826f2f2f959fcc58450e24c6f0fe76369753f629d50'
REVIEW=S/'acceptance/review.json'
BLANK=ROOT/'evidence/9/labnn/blank.json'
FIRST=S/'installs/nna-first.json'
DIRECT=S/'direct/boot/nn-boot-01/verified.json'
LOCAL=R/'feedback01/local01'
TRIAL='4e6e9cc884b8abd24a8fcd610594b2c53ca53d7f973f0d9941c6a551716cc07a'
TRIAL_SIZE=7072926391
TRIAL_INV='f26200e57ca0216a406a3e35d439c5b7878cd3a25b2940550bac837483b87534'
CAND='fc073fb4cb09fbb89e2fc9432dee564d05a4c3a562f87beb1ab729e1c80ed58e'
LOCAL_HASH='ec7b0cd97976bc8a42109b721713fae6950eae0e54d35c8d176fc835445db89d'
PRECHECK='1634d3ac31102c9476fbe057d85c31871fc0336b54dbd1b595e71c804f03fbb8'
TAG='r4nn29716'
GATES=('startup','desktop','admin','keyboards','features','store','visibility','applications')
def scope():
    check(sys.flags.isolated and sys.dont_write_bytecode and Path.cwd()==ROOT and D==ROOT/'qa/schemeb/postuser/recompose','invoke at project root with python -I -B -X utf8')
    full=jsonread(D/'pre01/evidence.json',PRECHECK)
    check(full['recipe']==rc.scripts() and full['plan']==rc.PLAN_PIN and full['batch']==rc.BATCH_PIN and
          full['prepared']==rc.FEEDBACK_PIN and full['independentQAReference']==LOCAL_HASH,'independent recipe pins')
    small(ROOT/'tools/n29716/n_publish.py','8d8a5789a7b00c3806d731967a95bc544628ca6a81f7d642eb4eb27af240c26d')
def readledger():
    scope()
    src=small(LEDGER,LEDGER_HASH)
    spec=importlib.util.spec_from_file_location('nn_ledger_readonly',LEDGER)
    mod=importlib.util.module_from_spec(spec)
    exec(compile(src,str(LEDGER),'exec',dont_inherit=True),mod.__dict__)
    check(mod.GATES==GATES and mod.ROOT==ROOT and mod.D==REVIEW.parent and mod.Q==BLANK.parent and mod.M==R,'ledger origins')
    return mod
def trial_metadata():
    scope()
    check(jsonread(R/'candidate.json',CAND)==jsonread(ROOT/'candidates'/TAG/'candidate.json',CAND),'trial receipts')
    t=jsonread(R/'candidate.json',CAND)
    x=jsonread(LOCAL/'passed.json',LOCAL_HASH)
    p=jsonread(rc.PREP,rc.FEEDBACK_PIN)
    plan=rc.checked_plan(rc.FEEDBACK_PIN,rc.PLAN_PIN)
    check(t['tag']==TAG and t['version']=='29716' and t['edition']=='IoTEnterprise' and
        t['languages']==['zh-CN'] and t['image']==str(ROOT/'candidates'/TAG/'install.wim') and
        t['image_sha256']==x['sha256']==p['sha256']==TRIAL and t['image_size']==p['assembly']['bytes']==TRIAL_SIZE and
        x['prepared']==rc.FEEDBACK_PIN and x['changed']==p['changed']==t['revision']['only_changed'] and
        p['release']==x['release']==t['revision']['release'] and p['source']==BASE_SHA and
        x['ancestor']==p['candidate']==rc.ORIGINALS['candidate.json'] and x['setup']==p['setup']==t['revision']['answer']==SETUP_SHA and
        x['winre']==p['winre']==WR_SHA and set(x['changed'])==set(rc.LATEST) and
        x['changed']=={k:plan['inserted'][k]['sha256']for k in rc.LATEST},'feedback lineage')
    check(t['proof']['review']=='feedback01/local01' and t['proof']['receipt']==LOCAL_HASH and
          t['proof']['setup']==EXTERNAL and t['proof']['embedded']==INTERNAL and t['proof']['inventory']==TRIAL_INV and
          t['proof']['preserved']==64809 and t['paths']==128764 and t['injected']==453,'trial scope')
    for directory,pins in ((LOCAL,x['files']),(R,t['proof']['files'])):
        for name,pin in pins.items():
            check(Path(name).name==name and Path(name).suffix in ('.xml','.json','.gz'),'metadata only')
            small(directory/name,pin)
    inventory=jsonread(LOCAL/'wim-inventory.json',x['files']['wim-inventory.json'])
    check(inventory['sha256']==TRIAL and inventory['bytes']==TRIAL_SIZE and inventory['compressed']==TRIAL_INV==x['files']['wim-inventory.jsonl.gz'] and
          inventory['inventory']=='wim-inventory.jsonl.gz' and inventory['counts']['streams']==128764,'trial index')
    check(jsonread(LOCAL/'inserted.json',x['files']['inserted.json'])==plan['inserted'],'453 source hashes')
    small(R/'wim-inventory.jsonl.gz',TRIAL_INV)
    setup=jsonread(ANS/'setup.json',SETUP_SHA)
    check(setup['account']=='Administrator'and setup['automatic'] is True and setup['rid']==500 and setup['logon_count']==9999,'nn04 setup record')
    for a,b,h in (('autounattend.xml','setup.xml',EXTERNAL),('unattend.xml','unattend.xml',INTERNAL)):
        check(small(ANS/a,h)==small(R/b,h) and setup['files'][a]['sha256']==h,'nn04 '+a)
    return t
def approved_header(review):
    check(review['tag']==TAG and review['guest']=='9labnn' and review['candidate']==CAND and review['wim']==TRIAL and
          review['approved'] is True and review['blockers']==[] and tuple(review['tests'])==GATES and
          review['records'] and review['scope'].strip() and datetime.datetime.fromisoformat(review['utc']).utcoffset() is not None,'signed-off NN review')
    for name,group in review['tests'].items():
        check(group['result'] in ('passed','accepted-with-limit') and group['evidence'] and group['observed'].strip() and
              (group['result']=='passed' or group['basis'].strip()),'QA gate '+name)
    for field in ('blank','first','reviewed_draft'):rc.checked_pin(review[field])
def account(review,blank,first,boot):
    check(review['uuid']==blank['hardware']['uuid']==first['uuid'] and blank['guest']==first['guest']==boot['guest']=='9labnn' and
          blank['tag']==first['tag']==boot['tag']==TAG and blank['candidate']==first['candidate']==boot['candidate_sha256']==CAND and
          blank['image_sha256']==first['image_sha256']==boot['image_sha256']==TRIAL and blank['image_size']==boot['image_size']==TRIAL_SIZE and
          blank['boot_sha256']==first['boot_sha256']==rc.checked_pin(boot['sha256']) and
          blank['answer_sha256']==boot['answer_sha256']==EXTERNAL and blank['embedded_answer_sha256']==boot['embedded_answer_sha256']==INTERNAL and
          blank['answer_setup_sha256']==boot['answer_setup_sha256']==SETUP_SHA,'one trial and answer pair')
    check(first['sample']=='nna' and first['mode']=='first' and first['account']=='Administrator' and first['sid'].endswith('-500') and
          first['admin'] is True and first['uac']['EnableLUA']==0 and first['integrity']==12288 and not first['additions']['net'],'first installed user')
def approved(review_pin):
    # Recompute the operator's draft with the original ledger. Never call its write methods.
    m=readledger()
    rv=jsonread(REVIEW,rc.checked_pin(review_pin))
    approved_header(rv)
    c=trial_metadata()
    check(m.candidate(CAND)==c,'QA candidate')
    b=jsonread(BLANK,rv['blank']); f=jsonread(FIRST,rv['first'])
    boot=jsonread(DIRECT,rc.checked_pin(b['boot_receipt']))
    account(rv,b,f,boot)
    latest,chain=m.prior(CAND)
    gates=m.summary(latest)
    core={k for k,v in m.PLAN.items()if v[0]in m.GATES}
    check(len(core)==30 and core<=rv['records'].keys() and rv['tests']==gates and
          all(rv['records'][k]==chain[k] for k in core),'eight original QA groups')
    # Optional media or hardware observations may be appended after the draft was signed.
    recorded={m.sha(p):(item['id'],item['wim']) for p in m.LOG.glob('*.json')for item in (m.load(p),)}
    check(all(recorded.get(h)==(k,TRIAL) for k,h in rv['records'].items()),'signed record hashes')
    for k in core:
        row=latest[k]
        check(row['wim']==TRIAL and (row['result']=='pass' or row['basis'].strip()),'trial record '+k)
        if k!='A1' and row['result'] in ('pass','limit'):
            check(any((ROOT/n).is_relative_to(m.Q)or(ROOT/n).is_relative_to(S/'installs')for n in row['evidence']),'missing guest proof '+k)
    draft=dict(tag=TAG,guest='9labnn',uuid=f['uuid'],candidate=CAND,wim=TRIAL,first=m.sha(FIRST),blank=m.sha(BLANK),
               tests=gates,records=rv['records'],blockers=[],scope='新装 WIM 的核心功能实测。扩展设备覆盖和最终介质复验另列。')
    check(sha(m.raw(draft))==rv['reviewed_draft'] and
          m.raw(dict(draft,approved=True,utc=rv['utc'],reviewed_draft=rv['reviewed_draft']))==small(REVIEW,review_pin),'exact ledger submission')
    return dict(review=review_pin,ledger=LEDGER_HASH,trial=TRIAL,candidate=CAND,prepared=rc.FEEDBACK_PIN,local=LOCAL_HASH,
                uuid=rv['uuid'],blank=rv['blank'],first=rv['first'],draft=rv['reviewed_draft'],boot=b['boot_receipt'],gates={k:v['result']for k,v in gates.items()})

def binding(label,record):
    wdir=rc.folder(label)/'wim'
    check(record['image']==str(wdir/'install.wim') and record['mode']=='single clean client rebuild' and
          record['source']==SOURCE_SHA and record['winre']==WR_SHA and record['feedbackReceipt']==rc.FEEDBACK_PIN and
          record['plan']==rc.PLAN_PIN and record['batch']==rc.BATCH_PIN and record['commands']==430 and
          record['scripts']==rc.scripts() and rc.checked_pin(record['imageSha256']) not in (TRIAL,BASE_SHA,SOURCE_SHA,WR_SHA) and
          2**32<record['bytes']<2**34,'rebuild from the independent clean WIM only')
    return wdir
def content(out,item):
    plan=rc.checked_plan(rc.FEEDBACK_PIN,rc.PLAN_PIN)
    inv=out/'wim-inventory.jsonl.gz';invpin=rc.checked_pin(item['inventorySha256'])
    preserved=jsonread(out/'preservation.json',rc.checked_pin(item['proof']))
    check(rc.compare.inspect_result(plan,inv,invpin)==preserved,'repeat preservation check')
    readback=jsonread(out/'readback.json',rc.checked_pin(item['readback']))
    names=(rc.SHELL,rc.M,rc.U,rc.SYS,rc.ANSWER,'/Windows/System32/Taskmgr.exe','/Windows/SysWOW64/Taskmgr.exe',
           '/Windows/SysWOW64/explorer.exe','/Windows/System32/rex-ext-host.exe')
    expected={k:{j:plan['inserted'][k][j]for j in ('sha256','bytes')}for k in names}
    expected[rc.WINRE]={'sha256':WR_SHA,'bytes':725196749}
    check(readback==expected and readback[rc.ANSWER]['sha256']==INTERNAL,'ten stream hashes')
    raw=small(out/'setup.xml',rc.checked_pin(item['setupXml']))
    image,=rc.ET.fromstring(raw).findall('IMAGE')
    win=image.find('WINDOWS')
    check(image.get('INDEX')=='1'and win.findtext('VERSION/BUILD')=='29716'and win.findtext('VERSION/SPBUILD')=='1001'
        and win.findtext('ARCH')=='9'and win.findtext('LANGUAGES/DEFAULT')=='zh-CN'and win.findtext('EDITIONID')=='IoTEnterprise'
        and win.findtext('INSTALLATIONTYPE')=='Client'and [z.text for z in win.findall('LANGUAGES/LANGUAGE')]==['zh-CN'] and
        image.findtext('FLAGS')=='IoTEnterprise'and all(image.findtext(k)=='Windows 11 IoT Enterprise'for k in ('NAME','DISPLAYNAME','DISPLAYDESCRIPTION'))
        and image.findtext('DESCRIPTION')=='S2C 29716.1001 zh-CN','setup identity and language')
def single_update(out):
    receipt=jsonread(out/'single_batch.command.json')
    expected=[str(rc.TOOL),*map(str,rc.update_command(out))]
    check(receipt['command']==expected and receipt['batchSha256']==rc.BATCH_PIN and receipt['exit']==0,'single-batch success')
    small(out/'changes.wim.txt',rc.BATCH_PIN)
    small(out/'complete.json',rc.PLAN_PIN)
    small(out/'autounattend.xml',EXTERNAL)
    small(out/'unattend.xml',INTERNAL)
def locked_file(stack,guard,path,pin,length):
    before=direct(path)
    check(before.st_size==length,'file size '+str(path))
    handle=guard.handle(stack,path,False);data=rc.wf.GetFileInformationByHandle(handle)
    check((data[8]<<32|data[9])==before.st_ino and data[7]==1 and
          rc.wf.GetFinalPathNameByHandle(handle,0).casefold()==('\\\\?\\'+str(path)).casefold() and
          digest(path)['sha256']==rc.checked_pin(pin),'locked digest '+str(path))
def clean(stack,label,clean_pin,qa_pin):
    # Trial files used by approved() are JSON, XML, compressed metadata and raw QA records only.
    q=approved(qa_pin)
    wdir=rc.folder(label)/'wim';direct(wdir,True)
    record=jsonread(wdir/'verified.json',rc.checked_pin(clean_pin))
    check(binding(label,record)==wdir,'WIM directory')
    single_update(wdir)
    guard=rc.module(rc.GUARD);guard.AUDIT=wdir/'cab-guard'
    check(guard.verify_receipt(guard.AUDIT/record['guardFile'])==record['guard'],'original guarded sources')
    wim=wdir/rc.WIM_NAME
    locked_file(stack,guard,wim,record['imageSha256'],record['bytes'])
    content(wdir,record)
    parity=rc.compare.identical(LOCAL/'wim-inventory.jsonl.gz',TRIAL_INV,wdir/'wim-inventory.jsonl.gz',record['inventorySha256'])
    check(parity=={'samePaths':128764,'sameGroups':32444},'trial to clean exact metadata and hard links')
    q.update(cleanReceipt=clean_pin,cleanWim=record['imageSha256'],bytes=record['bytes'],trialParity=parity,
             plan=rc.PLAN_PIN,batch=rc.BATCH_PIN,source=SOURCE_SHA,winre=WR_SHA,guard=record['guard'],
             setup=EXTERNAL,embedded=INTERNAL,nn04=SETUP_SHA)
    return q,record
def unchanged(label,record,qa):
    out=rc.folder(label)/'wim'
    check(jsonread(out/'verified.json',qa['cleanReceipt'])==record and binding(label,record)==out and
        all(qa[k]==v for k,v in approved(qa['review']).items()),'source or review changed')
    single_update(out)

