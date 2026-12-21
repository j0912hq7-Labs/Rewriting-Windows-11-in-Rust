"""Operating only in the private 29716 N8 build area. Identity binds to the released N7 recipe."""
import datetime as dt,sys,hashlib,json,re,os,stat,subprocess as sp
from pathlib import Path
from contextlib import ExitStack,contextmanager
from xml.etree import ElementTree as ET
R=Path('E:/s2c/S2C_R4')
P=R/'qa/schemeb/postuser'; V=P/'n8'; B=V/'factory'; BASE=P/'recompose7/clean01/wim'
D=Path('D:/_s2c_r4_n8')
F=Path('F:/S2C_R4_Verified/29716-work/media/r4nn29716')
WIM=BASE/'install.wim'
CLIENT=R.parent/'_s2c_r4_core_scratch/qa-20261219/nn-provision/np01/read01/reference.wim'
TOOL=R.parent/'26100c/bin/wimlib-imagex.exe';DLL=TOOL.parent/'libwim-15.dll'
WIMPIN='667ad1d94dedd5f90c64d13ff11045cc585b808e35d321ce9149448015266752'
SOURCE='3d2d94be25563e745f89df691ff8040bc705419a8b48fc0ef60642cd010b9254'
VERIFY='59fa01f3c26a78234640bf8772ebd3a332cf849ddac0e2fe9a92606acb9af012'
BATCH='8f40369103336a7492dafc96f04dffe093a6090b33df1f4b33ccbca8a764ed2b'
PIN='6a3a24ccaf11ebc5e484c24bcf0e528cac8eee4c3240b3599040f30fd3f8a12d'
SHELL='/Windows/explorer.exe'; M='/Windows/System32/config/SOFTWARE'; U='/Users/Default/NTUSER.DAT'; SYS='/Windows/System32/config/SYSTEM'
ANSWER='/Windows/Panther/unattend.xml'
ARGUS='/Windows/System32/Taskmgr.exe'
UI='/Windows/ImmersiveControlPanel/Settings/'
SEC='/Program Files/WindowsApps/Microsoft.SecHealthUI_1000.29716.1001.0_x64__8wekyb3d8bbwe/AppxManifest.xml'
POL='/Windows/PolicyDefinitions/'
RELEASE=R/'release/S2C_29716.1001_x64_zh-CN'
def ok(test,info):
    if not test:raise RuntimeError(str(info))
def real(p,folder=False):
    ok(p.is_absolute()and p.resolve(strict=True)==p and '..'not in p.parts and ':'not in str(p)[2:],'path '+str(p))
    for f in [p,*p.parents]:
        s=f.lstat();ok(not s.st_file_attributes&stat.FILE_ATTRIBUTE_REPARSE_POINT,'redirect '+str(f))
        ok(stat.S_ISDIR(s.st_mode)if f!=p or folder else stat.S_ISREG(s.st_mode)and s.st_nlink==1,'kind '+str(f))
    return p
ok(__debug__ and sys.dont_write_bytecode and sys.flags.isolated and sys.flags.utf8_mode and
   R==Path.cwd()and real(Path(__file__))==B/'base8.py','wrong workspace')
def utc():return dt.datetime.now(dt.timezone.utc).isoformat()
def digest(raw):return hashlib.sha256(raw).hexdigest()
def h(p):
    real(p)
    with p.open('rb')as s:return hashlib.file_digest(s,'sha256').hexdigest()
def read(p,pin=None):
    real(p);ok(p.stat().st_size<145*2**20,p)
    data=p.read_bytes();ok(pin is None or digest(data)==pin,'file changed '+str(p))
    return data
def j(p,pin=None):return json.loads(read(p,pin).decode('utf-8-sig'))
def outcheck(p):
    ok(p.resolve()==p and p.is_absolute()and not os.path.lexists(p)and '..'not in p.parts and ':'not in str(p)[2:],'occupied '+str(p))
    ok(any(p.is_relative_to(d)for d in [V,D,F/'n8']),p)
    real(p.parent,True)
def mkdir(p):
    outcheck(p);p.mkdir();return real(p,True)
def enc(obj):return(json.dumps(obj,ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode('utf-8')
def write(p,data):
    outcheck(p)
    if isinstance(data,str):data=data.encode('utf-8')
    elif not isinstance(data,bytes):data=enc(data)
    with p.open('xb')as f:
        ok(f.write(data)==len(data),p);f.flush();os.fsync(f.fileno())
    ok(h(p)==digest(data),p)
    return digest(data)
def base():
    check=j(BASE/'verified.json',VERIFY)
    a=j(BASE/'complete.json',PIN)
    ok(check['source']==SOURCE==a['original']['sha256']and check['imageSha256']==WIMPIN and check['plan']==PIN and check['batch']==a['batch']==BATCH and check['image']==str(WIM)and a['original']['path']==str(CLIENT),'N7 basis')
    ok(a['pair']==check['pair'] and h(BASE/'changes.wim.txt')==BATCH and len(a['inputs'])==458,'N7 manifest')
    return a
def tool():
    ok(h(DLL)=='e1b005c0f1391b30357e64885a08a09a2d41de93b38acaa25ed7a355f74f56b4','wimlib module')
    ok(h(TOOL)=='01168a00ffc84ebfa1bd3b9c841214ed114b9ae4e9b23d555c0686448fd56bde','wimlib')
    return TOOL
def extract(name,pin=None):
    ok(name.startswith('/')and '..'not in name and not any(q in name for q in ['*','?','\n']),'single resource')
    proc=sp.run([tool(),'extract',real(WIM),'1',name,'--to-stdout'],capture_output=True,cwd=B,creationflags=sp.CREATE_NO_WINDOW,stdin=sp.DEVNULL)
    ok(proc.returncode==0,(name,proc.stderr[:190]))
    ok(pin is None or digest(proc.stdout)==pin,name)
    return proc.stdout
def variant(x):
    ok(re.fullmatch('(pilot|clean)[0-9][0-9]',x),'expected pilotNN or cleanNN')
    return V/x
