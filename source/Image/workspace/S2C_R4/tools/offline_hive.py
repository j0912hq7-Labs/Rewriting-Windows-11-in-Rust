"""Windows offline hive operations. Does not mount a hive into the host registry."""
import ctypes as c, os, json, hashlib,sys
from pathlib import Path
from contextlib import contextmanager

lib=c.WinDLL('offreg.dll',winmode=0x800)
P,U,W=c.c_void_p,c.c_uint32,c.c_wchar_p
def routine(name,*param):
    fn=getattr(lib,name);fn.argtypes=param;fn.restype=U
    return fn
open_hive=routine("OROpenHive",W,c.POINTER(P))
close_hive=routine("ORCloseHive",P)
open_key=routine("OROpenKey",P,W,c.POINTER(P))
create_key=routine("ORCreateKey",P,W,W,U,P,c.POINTER(P),c.POINTER(U))
close_key=routine("ORCloseKey",P)
read_val=routine("ORGetValue",P,W,W,c.POINTER(U),P,c.POINTER(U))
write_val=routine("ORSetValue",P,W,U,P,U)
delete_val=routine("ORDeleteValue",P,W)
delete_key=routine("ORDeleteKey",P,W)
enum_key=routine("OREnumKey",P,U,W,c.POINTER(U),W,c.POINTER(U),P)
save_hive=routine("ORSaveHive",P,W,U,U)
def check(code,what):
    if code:raise OSError(code,what+': '+c.FormatError(code))
def digest(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
class Hive:
    def __init__(self,src):
        self.path=Path(src).resolve(strict=True)
        self.handle=P()
        self.ops=[]
        check(open_hive(str(self.path),c.byref(self.handle)),'OROpenHive '+str(self.path))
    def __enter__(self):return self
    def __exit__(self,t,v,tb):
        h,self.handle=self.handle,None
        check(close_hive(h),'ORCloseHive')
    @contextmanager
    def key(self,path,create=False,optional=False):
        assert self.handle and not path.startswith(('HKLM','HKCU','\\'))
        k=P()
        if create:
            ret=create_key(self.handle,path,None,0,None,c.byref(k),c.byref(U()))
        else:ret=open_key(self.handle,path,c.byref(k))
        if ret==2 and optional:
            yield None
            return
        check(ret,'open key '+path)
        try:yield k
        finally:check(close_key(k),'close key')
    def children(self,path):
        with self.key(path,optional=True) as k:
            if not k:return []
            out=[]
            buf=c.create_unicode_buffer(4096)
            while True:
                n=U(len(buf))
                ret=enum_key(k,len(out),buf,c.byref(n),None,None,None)
                if ret==259:return out
                check(ret,'enum key '+path)
                out.append(buf.value)
    def read(self,path,name):
        assert self.handle
        ty=U();size=U()
        ret=read_val(self.handle,path,name,c.byref(ty),None,c.byref(size))
        if ret in (2,3):return None
        if ret not in (0,234):check(ret,'read '+path+'/'+name)
        buf=c.create_string_buffer(max(size.value,1))
        check(read_val(self.handle,path,name,c.byref(ty),buf,c.byref(size)),'read '+path+'/'+name)
        raw=buf.raw[:size.value]
        if ty.value==4:val=int.from_bytes(raw,'little')
        elif ty.value in (1,2,7):val=raw.decode('utf-16le').rstrip('\x00')
        else:val='hex:'+raw.hex()
        return {'type':ty.value,'data':val}
    def get(self,path,name,default=None):
        value=self.read(path,name)
        return value['data'] if value else default
    def set(self,path,name,value,kind=None,existing=True):
        old=self.read(path,name)
        if kind is None:kind=4 if isinstance(value,int) else 1
        new=dict(type=kind,data=value)
        if old==new:return
        if kind==4:raw=value.to_bytes(4,'little')
        elif kind in (1,2):raw=(value+'\0').encode('utf-16le')
        elif kind==7:raw=(value+'\0\0').encode('utf-16le')
        else:raise ValueError(kind)
        with self.key(path,create=not existing) as k:
            check(write_val(k,name,kind,c.create_string_buffer(raw),len(raw)),'write '+path+'/'+name)
        if self.read(path,name)!=new:raise RuntimeError('hive readback '+path+'/'+name)
        self.ops.append(dict(key=path,name=name,before=old,after=new))
    def remove(self,path,name):
        old=self.read(path,name)
        if old is None:return
        with self.key(path) as k:check(delete_val(k,name),'ORDeleteValue '+path+'/'+name)
        if self.read(path,name) is not None:raise RuntimeError('delete verification')
        self.ops.append(dict(key=path,name=name,before=old,after=None))
    def remove_key(self,path):
        with self.key(path,optional=True) as k:
            if k is None:return
        check(delete_key(self.handle,path),'ORDeleteKey '+path)
        self.ops.append(dict(key=path,removed_key=True))
    def export(self,dest):
        dest=Path(dest).resolve()
        if dest.exists() or not dest.parent.is_dir():raise FileExistsError(dest)
        check(save_hive(self.handle,str(dest),6,1),'ORSaveHive '+str(dest))
        with Hive(dest) as verify:
            for op in self.ops:
                if op.get('removed_key'):
                    with verify.key(op['key'],optional=True) as k:
                        if k:raise RuntimeError('key removal not persisted: '+op['key'])
                elif verify.read(op['key'],op['name'])!=op['after']:raise RuntimeError('edit not persisted: '+op['key'])
        return dict(original=digest(self.path),new=digest(dest),operations=self.ops)
def inspect(base):
    out={}
    for version in ('26100','29716'):
        folder=base/version/'Windows'/'System32'/'config'
        with Hive(folder/'SYSTEM') as system,Hive(folder/'SOFTWARE') as software:
            sets=system.children('Select')
            basekey='ControlSet%03d\\Services\\'%system.get('Select','Default',1)
            svc={n:dict(start=system.get(basekey+n,'Start'),triggers=system.children(basekey+n+'\\TriggerInfo')) for n in (
            'SensorService','SensrSvc','SensorDataService','DPS','TrustedInstaller','wuauserv','UsoSvc','WaaSMedicSvc','BITS','InstallService','AppXSvc','TokenBroker','LicenseManager','CryptSvc','ClipSVC','DoSvc','StateRepository','EventLog','MSiSCSI','defragsvc','wuauserv','edgeupdate','edgeupdatem','vmms','vmcompute','VSS','swprv','TabletInputService','TextInputManagementService','lfsvc','Schedule','AppReadiness')}
            ver=r'Microsoft\Windows NT\CurrentVersion'
            pol=r'Microsoft\Windows\CurrentVersion\Policies\System'
            control=r'Microsoft\Windows\CurrentVersion\Explorer\ControlPanel\NameSpace'
            out[version]=dict(services=svc,
                image={k:software.get(ver,k) for k in ('EditionID','CurrentBuildNumber','UBR','InstallationType','ProductName','BuildLabEx')},
                security={k:software.get(pol,k) for k in ('EnableLUA','ConsentPromptBehaviorAdmin','FilterAdministratorToken','PromptOnSecureDesktop')},
                desktop={k:software.get(ver+'\\Winlogon',k) for k in ('Shell','Userinit','AutoAdminLogon')},
                applets={k:dict(display=software.get(control+'\\'+k,''),name=software.get('Classes\\CLSID\\'+k,'System.ApplicationName'),command=software.get('Classes\\CLSID\\'+k+'\\Shell\\Open\\Command','')) for k in software.children(control)})
    return out
if __name__=='__main__':
    result=inspect(Path(sys.argv[1]))
    out=Path(__file__).resolve().parents[1]/'evidence/baseline/offline.json'
    out.write_text(json.dumps(result,indent=2,ensure_ascii=False),encoding='utf8')
    for n,v in result.items():
        print(n,v['image'],v['security'],v['services']['SensorService'],len(v['applets']))
        print({k:m['start'] for k,m in v['services'].items()})
        print({k:m['display'] for k,m in v['applets'].items() if any(t in str(m).lower() for t in ('odbc','memorydiagnostic','recovery','iscsi','folderoptions','fileexplorer','defrag','cleanup','eventvwr'))})
