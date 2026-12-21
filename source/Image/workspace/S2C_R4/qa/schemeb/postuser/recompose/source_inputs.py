"""Pinned clean-source inventory. No candidate or trial image path is opened here."""
from pathlib import Path
from contextlib import ExitStack,contextmanager
import hashlib,os,re,json,sys,stat,datetime,collections,subprocess,importlib.util
from xml.etree import ElementTree as ET
import win32file as wf,win32security as security,win32con
D=Path(__file__).resolve().parent
ROOT=Path('E:/s2c/S2C_R4')
R=ROOT/'evidence/media/r4nn29716'
S=ROOT/'evidence/schemeb/r4nn29716'
F=Path('F:/S2C_R4_Verified/29716-work/media/r4nn29716')
CAB=F.parent/'r4nk29716/extra/S2C/FOD29716'
PREP=R/'feedback01/prepared.json'
ANS=S/'answers/nn04'
REF=S/'reference/scan02'
VIS=ROOT/'qa/schemeb/postuser/visibility/hives01/delta.json'
ARK=ROOT/'evidence/arke/feedback01'
MANIFEST=ROOT/'evidence/power/q19/native1/manifest.json'
SOURCE=ROOT.parent/'_s2c_r4_core_scratch/qa-20261219/nn-provision/np01/read01/reference.wim'
WR=ROOT/'images/power/native1/winre.wim'
TOOL=ROOT.parent/'26100c/bin/wimlib-imagex.exe'
DLL=TOOL.with_name('libwim-15.dll')
GUARD=ROOT/'qa/schemeb/l_controls/cab_guard.py'
INVENTORY=ROOT/'tools/l29716/wim_inventory.py'
SOURCE_SHA='3d2d94be25563e745f89df691ff8040bc705419a8b48fc0ef60642cd010b9254'
WR_SHA='6b75e69d1a4129704a6992312c58a0641d22d219a066a732712ab67606a60efa'
WR_SHA1='4337e986dc8ac48290775fb51a8c48818921416f'
SETUP_SHA='272af5ee2a64f2b4805062cbc426d9d9f26ceb05b07df184359d46feaa9f6374'
INTERNAL='24f5434f7786349318d4feef0804f2c7d20ca32c2a90087fa952acdaa09b227f'
EXTERNAL='c49d9171880353699d6971eeee58cde283e8fc64f59ef2a5c76277d276856103'
BASE_SHA='a6e33cd61e596770aaf9b2ec8d380728e97751759febd207dad84829178508e4'
PAN='/Windows/Panther';ANSWER=PAN+'/unattend.xml'
SHELL='/Windows/explorer.exe';M='/Windows/System32/config/SOFTWARE';U='/Users/Default/NTUSER.DAT';SYS='/Windows/System32/config/SYSTEM'
WINRE='/Windows/System32/Recovery/winre.wim'
CAB_DST='/Program Files/S2C/FOD29716/'
TREE='/Program Files/S2C'
LINK='/ProgramData/Microsoft/Windows/Start Menu/Programs/Notepad3.lnk'
LATEST={M:F/'feedback01/SOFTWARE',U:F/'feedback01/NTUSER.DAT',SHELL:F/'rehearsal51/program-0.exe'}
REMOVE=['/Windows/SystemApps/Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy','/Windows/SystemApps/MicrosoftWindows.Client.FileExp_cw5n1h2txyewy']
ORIGINALS={
'candidate.json':'6e18fb8eb5db777b2540bb7d188c195c2303b180c66962887e6db05496dd73de',
'build.json':'a40971457c2b1fca2201ae9e30a0a54b30039db967d761d0b9060642a53601f2',
'operations/changes.wim.txt':'fd920b666f67e97ea44586d69dbb9603f9d02a2013f78316b26c618f61cdd1a0',
'extreme01/changes.wim.txt':'25900f7fd1d6a43eaf10ae7a99c64aaf850ebb9b4854bffa8db6ddd3fe909b14',
'inserted.json':'84a009c250b0ad8d5225fb1bad7618655edac19364fc5dc38420c0c46f0dc222',
'attributes_after.json':'ced1a3210ad7feb97878b318dafee6fb2285b9ba1c3bacab42f41d3f905cdbf3',
'descriptor_expectations.json':'48394f353797709d5cafafbc4e100ba0ed9de1bee6c63b826849e927af7fdc70',
'link_pairs.json':'656d9641284ac66b26688377d5804e74a190f69a871dfdf61c09c9d2dcc54684',
'remove.json':'4aa09decb502961d6d57d1d8e415252e696c60de77b99d7af95a7bc63c45f675',
}
PINS={
 TOOL:'01168a00ffc84ebfa1bd3b9c841214ed114b9ae4e9b23d555c0686448fd56bde',
 DLL:'e1b005c0f1391b30357e64885a08a09a2d41de93b38acaa25ed7a355f74f56b4',
 GUARD:'2a0d696c069ee20a994ab09d8baf2546c78407d17d47fb3965509388b9daafa2',
 INVENTORY:'959bcf8720e2268bce8dbfa5ffd93e7ab82257f27f81755dd8c906f1cc28dd4e',
 MANIFEST:'aa71bd51b716a2dd1f5f8a8fa85d39b572bfce563b88ae6d6ca7fede754e3c82',
 REF/'verified.json':'15b4a38b0567ace5e97a11649a76a6766e2055b8d9a6ffa12382356f736b1a91',
 REF/'wim-inventory.json':'1062949e5b4e1e6c0e0bc061e9df629c03c0d821f4d1df87bae026b03c9fc791',
 REF/'wim-inventory.jsonl.gz':'bd8b24e02bf20cdefa4cd503ab586d88effc33f2b68f490b7ea305dfb1b0370d',
 ANS/'setup.json':SETUP_SHA,ANS/'unattend.xml':INTERNAL,ANS/'autounattend.xml':EXTERNAL,
 VIS:'897259b621d13c8b33679f90962f43ef19ab5c9b5a875fe8eb2200db406ee87f',
}
def check(ok,why):
    if not ok:raise ValueError(why)
check(__debug__ and sys.flags.dont_write_bytecode and D==ROOT/'qa/schemeb/postuser/recompose','use python -I -B -X utf8 from the fixed QA directory')
def sha(b):return hashlib.sha256(b).hexdigest()
def encode(o):return (json.dumps(o,indent=2,ensure_ascii=False,sort_keys=True)+'\n').encode()
def instant():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def direct(p,directory=False):
    check(p.is_absolute() and '..' not in p.parts and not any(':'in part for part in p.parts[1:]),'unexpected path '+str(p))
    for a in (*reversed(p.parents),p):
        info=a.lstat()
        check(not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,'reparse '+str(a))
        if a==p and not directory:check(stat.S_ISREG(info.st_mode) and info.st_nlink==1,'not a unique regular file '+str(a))
        else:check(stat.S_ISDIR(info.st_mode),'not a directory '+str(a))
    check(p.resolve(strict=True)==p,'unresolved path '+str(p))
    return info
def put(p,b):
    check(p.is_relative_to(D) and p.parent.resolve()==p.parent and p.resolve()==p and not p.exists(),'output must be new '+str(p))
    direct(p.parent,True)
    with p.open('xb')as f:
        check(f.write(b)==len(b),'short write')
        f.flush();os.fsync(f.fileno())
    check(p.read_bytes()==b,'write/read mismatch')
def small(p,pin=None):
    check(direct(p).st_size<24*2**20,'oversize record '+str(p))
    b=p.read_bytes()
    if pin is not None:check(sha(b)==pin,'record drift '+str(p))
    return b
def jsonread(p,pin=None):return json.loads(small(p,pin))
def freeze():
    for name,pin in ORIGINALS.items():
        dst=D/'contract'/name
        if not dst.exists():
            dst.parent.mkdir(parents=True,exist_ok=True)
            put(dst,small(R/name,pin))
        small(dst,pin)
def contract(k):
    p=D/'contract'/k
    return small(p,ORIGINALS[k])
def meta(k):return json.loads(contract(k))
def module(path):
    small(path,PINS[path])
    spec=importlib.util.spec_from_file_location(path.stem,path)
    m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
    return m
def digest(p):
    before=direct(p)
    h=hashlib.sha256();h1=hashlib.sha1()
    with p.open('rb')as f:
        check(os.path.samestat(before,os.fstat(f.fileno())),'file changed '+str(p))
        while data:=f.read(4<<20):h.update(data);h1.update(data)
    end=p.stat()
    check(os.path.samestat(before,end)and before.st_size==end.st_size and before.st_mtime_ns==end.st_mtime_ns,'unstable '+str(p))
    return {'sha256':h.hexdigest(),'bytes':before.st_size,'sha1':h1.hexdigest(),'attributes':before.st_file_attributes,'mtime_ns':before.st_mtime_ns}
def inspect_contract():
    for k in ORIGINALS:contract(k)
    for p,h in PINS.items():small(p,h)
    c=meta('candidate.json');b=meta('build.json')
    m=c['material'];q=jsonread(REF/'verified.json',PINS[REF/'verified.json'])
    check(c['image_sha256']==BASE_SHA and c['proof']['preserved']==64809 and c['paths']==128764 and c['injected']==453,'N4 metadata')
    check(m['original']==str(SOURCE)==b['source']['stamp']['path'] and m['bytes']==5188719471 and m['sha256']==SOURCE_SHA==q['sha256'] and
        q==b['source'] and b['label']=='prep02' and b['batch']==ORIGINALS['operations/changes.wim.txt'] and
        c['proof']['embedded']==INTERNAL and c['proof']['setup']==EXTERNAL and m['winre']==WR_SHA and
        c['tools'][str(TOOL)]==PINS[TOOL] and c['tools'][str(DLL)]==PINS[DLL],'original reference provenance')
    check(c['links']['sha256']==ORIGINALS['link_pairs.json']and c['proof']['files']['link_pairs.json']==c['links']['sha256'],'alias ledger')
    raw=jsonread(MANIFEST,PINS[MANIFEST]); idx={v['Path']:v['Hash'].lower()for v in raw['files']}
    check(idx[str(WR)]==WR_SHA and idx[str(TOOL)]==PINS[TOOL] and raw['count']==979,'original WinRE provenance')
    check(direct(SOURCE).st_size==5188719471 and direct(WR).st_size==725196749,'source size')
    return c
if __name__=='__main__':
    check(sys.argv[1:]==['freeze-metadata'],'freeze-metadata')
    freeze(); print('metadata only',len(ORIGINALS),inspect_contract()['material']['sha256'])

