"""Metadata-only Windows reader for sv01 and sv02. No mount, deployment, image load, extraction or scratch area."""
import sys,os,hashlib,json,re,ctypes as ct,time,xml.etree.ElementTree as ET
from pathlib import Path
R=Path('E:/s2c/S2C_R4')
D=R/'qa/schemeb/postuser/osai8'
V=D.parent/'n8/server'
if not (__debug__ and sys.flags.dont_write_bytecode and sys.flags.isolated and Path(__file__).resolve()==D/'sv_meta.py'):
 raise SystemExit('Use python -I -B -X utf8')
sys.path.insert(0,str(D))
from collect import check,need,digest,write
from guest import PE,PINS
need(all(digest(p)==pin for p,pin in PINS.items()),'pinned dependency')
sys.path.insert(0,str(PE))
from closed import denied_writers
DLL=Path('C:/Windows/System32/wimgapi.dll')
API='4f39618427c6131ad6b6654a59fa7c9da32e43eb94dd284877925c17018ac0c5'
SOURCE='d9e6278d649cb3371236360ea112ae00db2fed58a554aecf80688cbd1a8cfefa'
CONVERTED='b607dd8ab83f65b97fab08798d6711226f56963ffeb8848b0989acce547ff25e'
FIRST='ccb85576403b1048d152480f9c77b89b4e18b3346df6bf4c37ce8d4942de0ac9'
FIRST_IMAGE='a3af9b0fb7cef719e0c55228f7c50a22337a5f00b150155cb723925c11555574'
RATE=50_000_000
def hx(b):return hashlib.sha256(b).hexdigest()
def read(p,pin):
 check(p)
 need(p.stat().st_size<=2<<20 and re.fullmatch('[0-9a-f]{64}',pin),'small receipt')
 b=p.read_bytes();need(hx(b)==pin,'receipt '+p.name)
 return b
def j(p,pin):return json.loads(read(p,pin))
def parse(b):
 if b.endswith('</WIM>'.encode('utf-16-le')+b'\r\n\0'):b=b[:-3]+b'\n\0'
 xml=ET.fromstring(b.decode('utf-16').strip('\0 \r\n'))
 need(xml.tag=='WIM','WIM metadata')
 node,=xml.findall('IMAGE')
 need(node.get('INDEX')=='1','index')
 x,=node.findall('WINDOWS')
 def pick(z,name):
  item,=z.findall(name);return item.text
 app={key:pick(node,key)for key in ('FLAGS','NAME','DISPLAYNAME','DESCRIPTION','DISPLAYDESCRIPTION')}
 win={key:pick(x,key)for key in ('EDITIONID','ARCH','INSTALLATIONTYPE','PRODUCTTYPE','VERSION/MAJOR','VERSION/MINOR','VERSION/BUILD','VERSION/SPBUILD','VERSION/BRANCH','LANGUAGES/DEFAULT')}
 langs=[e.text for e in x.findall('LANGUAGES/LANGUAGE')]
 fallbacks=[(e.get('LANGUAGE')or '')+' -> '+str(e.text)for e in x.findall('LANGUAGES/FALLBACK')]
 need(list(win.values())==['IoTEnterprise','9','Client','WinNT','10','0','29716','1001','rs_flight','zh-CN']and langs==['zh-CN'],'single zh-CN IoTEnterprise')
 need(app['FLAGS']==win['EDITIONID']and app['NAME']==app['DISPLAYNAME']=='Windows 11 IoT Enterprise' and
      app['DESCRIPTION']==app['DISPLAYDESCRIPTION']=='S2C 29716.1001 Server conversion - zh-CN','identity')
 counts={k:int(pick(node,k)) for k in ('TOTALBYTES','HARDLINKBYTES','FILECOUNT','DIRCOUNT')}
 return dict(count=1,index=1,windows=win,languages=langs,fallbacks=fallbacks,setup=app,statistics=counts)
def native(image):
 need(DLL.resolve()==DLL and not DLL.lstat().st_file_attributes&1024 and hx(DLL.read_bytes())==API,'system reader')
 api=ct.WinDLL(str(DLL),winmode=0x800,use_last_error=True)
 kernel=ct.WinDLL('kernel32.dll',winmode=0x800,use_last_error=True)
 def declare(lib,name,dst,*args):
  fn=getattr(lib,name);fn.restype=dst;fn.argtypes=list(args);return fn
 def good(x):
  if not x:raise ct.WinError(ct.get_last_error())
  return x
 U=ct.c_uint32;B=ct.c_int32;P=ct.c_void_p;W=ct.c_wchar_p;ptr=ct.POINTER
 buf=ct.create_unicode_buffer(1024)
 good(declare(kernel,'GetModuleFileNameW',U,P,W,U)(api._handle,buf,1024))
 need(Path(buf.value)==DLL,'system library path')
 create=declare(api,'WIMCreateFile',P,W,U,U,U,U,ptr(U))
 count=declare(api,'WIMGetImageCount',U,P)
 info=declare(api,'WIMGetImageInformation',B,P,ptr(P),ptr(U))
 close=declare(api,'WIMCloseHandle',B,P)
 release=declare(kernel,'LocalFree',P,P)
 mode=U()
 w=good(create(str(image),0x80000000,3,0,0,ct.byref(mode)))
 try:
  need(mode.value==1 and good(count(w))==1,'existing single index')
  data=P();n=U()
  good(info(w,ct.byref(data),ct.byref(n)))
  try:
   need(data.value and 0<n.value<=2<<20 and n.value%2==0,'container XML')
   return ct.string_at(data,n.value)
  finally:need(not release(data),'LocalFree')
 finally:good(close(w))
def metadata(lab,kind,pin,sha):
 need((lab,kind)in (('sv01','wim'),('sv02','wim'),('sv02','esd')),'fixed inputs')
 folder=V/lab/kind;f=folder/('install.'+kind)
 r=j(folder/'verified.json',pin)
 need(r['label']==lab and r['format']==kind and r['source']==SOURCE and r['converted']==r['directInput']==CONVERTED and
      r['image']==str(f)and r['imageSha256']==sha and r['pilot']==(lab=='sv01')and len(sha)==64 and r['installationTested']is False,'bound receipt')
 if lab=='sv01':need(pin==FIRST and sha==FIRST_IMAGE and r['bytes']==6323879153,'sv01 pin')
 assembled=j(folder/'assembled.json',r['assembled'])
 need(assembled['sha256']==sha and assembled['bytes']==r['bytes'],'assembled')
 if kind=='esd':
  w,_,_=metadata(lab,'wim',assembled['sourceWim'],assembled['source'])
  need(w['bytes']>r['bytes']and all(w[k]==r[k]for k in ('plan','stage','batch','readback','pair','commands')),'source WIM')
 need(j(folder/'verify.command.json',r['operations']['verify.command.json'])['exit']==0,'wimlib receipt')
 return r,f,parse(read(folder/'setup.xml',r['setupXml']))
def metered(f,total):
 h=hashlib.sha256();start=time.monotonic();done=0;next_mark=1_000_000_000
 while done<total:
  t=time.monotonic();b=f.read(min(1_000_000,total-done));need(b,'unexpected EOF')
  done+=len(b);h.update(b)
  left=len(b)/RATE-(time.monotonic()-t)
  if left>0:time.sleep(left)
  if done>=next_mark:
   print(done,'of',total,'bytes checked',flush=True);next_mark+=1_000_000_000
 need(not f.read(1) and time.monotonic()-start>=total/RATE,'rate and byte count')
 print('seconds',round(time.monotonic()-start,2),flush=True)
 return h.hexdigest()
def main(lab,kind,pin,sha):
 r,f,meta=metadata(lab,kind,pin,sha)
 check(f);result=D/(lab+'-'+kind+'-native.json')
 check(D,True);need(not os.path.lexists(result),'fresh receipt')
 with denied_writers(f)as src:
  before=f.stat()
  need(not src.writable()and os.path.samestat(before,os.fstat(src.fileno())) and before.st_size==r['bytes'],'read lock')
  blob=native(f);actual=parse(blob)
  need(actual==meta,'wimlib/native agreement')
  print('WIMGAPI',actual,flush=True)
  need(metered(src,r['bytes'])==sha,'physical SHA-256')
  after=f.stat();need(os.path.samestat(before,after)and before.st_mtime_ns==after.st_mtime_ns and before.st_size==after.st_size,'stable media')
  need((r,f,meta)==metadata(lab,kind,pin,sha),'stable results')
  out=dict(label=lab,format=kind,verified=pin,image=str(f),imageSha256=sha,bytes=r['bytes'],source=SOURCE,converted=CONVERTED,
           assembled=r['assembled'],wimlibXml=r['setupXml'],reader=digest(Path(__file__)),wimgapi=API,nativeXmlSha256=hx(blob),
           metadata=actual,agrees=True,hashRateLimitBps=RATE,extractedFiles=0,installationTested=False,metadataOnly=True)
  if kind=='esd':out['sourceWim']=j(f.parent/'assembled.json',r['assembled'])['sourceWim']
  id=write(result,out);need(j(result,id)==out,'saved hash')
  print('native receipt',id,'tool',out['reader'],flush=True)
if __name__=='__main__':main(*sys.argv[1:])
