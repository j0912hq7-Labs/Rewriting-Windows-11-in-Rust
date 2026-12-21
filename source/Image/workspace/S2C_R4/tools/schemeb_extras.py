"""Offline-only 29716.1001 additions, pinned to tested Microsoft FoD and NP04 inputs."""
from __future__ import annotations
import ctypes
from pathlib import Path
import hashlib
import os
import re
import struct
import uuid

import pywintypes
import win32file as wf
import win32security as sec
from offline_hive import write_val, check as or_check
from pack import ROOT, MEDIA_ROOT, check, digest, read, WIM, dump, invoke, attributes

FOD=Path('D:/_s2c_r4_qa_20261218/lang-repo/FOD29716')
EDITOR=ROOT/'evidence/schemeb/notepad3/np04/Notepad3'
BASE='/Program Files/S2C'
SHORTCUT='/ProgramData/Microsoft/Windows/Start Menu/Programs/Notepad3.lnk'
VIEWER='/Program Files/Windows Photo Viewer/PhotoViewer.dll'
EDITOR_TARGET=r'%ProgramFiles%\S2C\Notepad3\Notepad3.exe'
SOURCE_KEY=r'Microsoft\Windows\CurrentVersion\Policies\Servicing'
SOURCE_VALUE=r'%ProgramFiles%\S2C\FOD29716'
MANIFESTS={
    'evidence/schemeb/langrepo/source-all.json':'8bbfc571c50a8197efb89592919a57f3a05c650049676a6e850618aa4c564048',
    'evidence/schemeb/notepad3/np04-payload.json':'0ce8142b7328fbf10eb5698bac9147e5fcec6483ece66b865b882d4c53f8c16c',
    'evidence/schemeb/theme/open-with-values.json':'528d4749368aec603157108fbd69544e38ecac4edfb6c889a380d7424eaee2e1',
}
RIGHTS='(A;{};FA;;;SY)(A;{};FA;;;BA)(A;{};0x1200a9;;;BU)(A;{};0x1200a9;;;AC)(A;{};0x1200a9;;;S-1-15-2-2)'
FILE='O:BAG:BAD:P'+RIGHTS.format(*(['']*5))
DIR='O:BAG:BAD:P'+RIGHTS.format(*(['OICI']*5))
FOLDERS=(BASE, BASE+'/FOD29716', BASE+'/Notepad3', BASE+'/Notepad3/Licenses')
TYPES={'REG_NONE':0, 'REG_SZ':1,'REG_EXPAND_SZ':2}

def manifest(n):
    name=list(MANIFESTS)[n]
    f=ROOT/name
    check(f==f.resolve() and digest(f)==MANIFESTS[name],'input list drift '+name)
    return read(f)

def extra_settings(h, *, change):
    proposal=manifest(2)
    check(not proposal['automatic_default'] and not proposal['applied'],'association policy')
    items=[v for block in [proposal['editor'],*proposal['viewer_candidates']] for v in block['values']]
    check(len(items)==25 and len({(v['key'],v['name']) for v in items})==25,'association list')
    items.append(dict(key=SOURCE_KEY,name='LocalSourcePath',type='REG_EXPAND_SZ',data=SOURCE_VALUE))
    for row in items:
        key,name,kind=row['key'],row['name'],TYPES[row['type']]
        new=dict(type=kind,data=row['data'] if kind else 'hex:')
        old=h.read(key,name)
        if change:
            if key==SOURCE_KEY:
                check(old is None,'preserve any configured repair source')
            check(old in (None,new),'existing registration '+key+' / '+name)
            if old is None:
                parts=key.split('\\')
                for i in range(1,len(parts)):
                    parent='\\'.join(parts[:i])
                    with h.key(parent,optional=True) as current:
                        present=bool(current)
                    if not present:
                        with h.key(parent,create=True):
                            pass
                if kind:
                    h.set(key,name,row['data'],kind,existing=False)
                else:
                    check(key.endswith(r'\OpenWithProgids') and row['data']=='','must be an empty open-with entry')
                    with h.key(key,create=True) as k:
                        or_check(write_val(k,name,0,ctypes.create_string_buffer(1),0),'empty open-with registration')
                    h.ops.append(dict(key=key,name=name,before=None,after=new))
        check(h.read(key,name)==new,'extra registration not stored '+key+' '+name)
    return len(items)

def shortcut_bytes():
    # MS-SHLLINK 2.1 + 2.5.4. No host path, volume identity, user name or network resource.
    clsid=uuid.UUID('00021401-0000-0000-C000-000000000046').bytes_le
    flags=(1<<7)|(1<<9)|(1<<25)
    head=struct.pack('<I16sIIQQQIiIHHII',76,clsid,flags,0x20,0,0,0,0,0,1,0,0,0,0)
    target=EDITOR_TARGET
    block=struct.pack('<II260s520s',0x314,0xa0000001,target.encode('ascii'),target.encode('utf-16-le'))
    return head+block+b'\x00'*4

def validate_shortcut(path):
    import pythoncom
    from win32com.shell import shell
    check(path.read_bytes()==shortcut_bytes(),'unexpected shortcut bytes')
    item=pythoncom.CoCreateInstance(shell.CLSID_ShellLink,None,pythoncom.CLSCTX_INPROC_SERVER,shell.IID_IShellLink)
    item.QueryInterface(pythoncom.IID_IPersistFile).Load(str(path),0)
    raw=item.GetPath(4)[0]
    check(raw.casefold() in {EDITOR_TARGET.casefold(),os.path.expandvars(EDITOR_TARGET).casefold()}
          and not item.GetArguments() and item.GetShowCmd()==1,'IShellLink readback '+repr(raw))

def inputs():
    fod,editor=manifest(0),manifest(1)
    check(FOD.resolve()==FOD and EDITOR.resolve()==EDITOR and
          Path(editor['source'])==EDITOR.relative_to(ROOT) and len(editor['files'])==26,'unexpected editor root')
    check(len(fod['files'])==410 and sum(t['bytes'] for t in fod['files'])==903545539,'FoD receipt')
    check({f.name for f in FOD.iterdir()}=={x['relative'] for x in fod['files']},'FoD file names')
    check({f.relative_to(EDITOR).as_posix() for f in EDITOR.rglob('*') if f.is_file()}==set(editor['files']),'editor names')
    for x in fod['files']:
        name=x['relative']
        check(re.fullmatch(r'[\w.~\-]+\.cab',name,re.ASCII|re.I) and Path(x['source'])==FOD/name
              and x['outer_trust']=='0x00000000','untrusted or misplaced CAB '+name)
        yield BASE+'/FOD29716/'+name,FOD/name,x
    for name,x in editor['files'].items():
        check(re.fullmatch(r'(?:Licenses/)?[\w.\-]+',name,re.ASCII),'editor filename')
        yield BASE+'/Notepad3/'+name,EDITOR/name,x
    b=shortcut_bytes()
    yield SHORTCUT,b,dict(sha256=hashlib.sha256(b).hexdigest(),bytes=len(b))

def protection(sd):
    sa=pywintypes.SECURITY_ATTRIBUTES()
    sa.SECURITY_DESCRIPTOR=sec.ConvertStringSecurityDescriptorToSecurityDescriptor(sd,1)
    return sa

def descriptor(file):
    return sec.ConvertSecurityDescriptorToStringSecurityDescriptor(sec.GetFileSecurity(str(file),7),1,7)

def protected_copy(source,dest,item):
    check(dest==dest.resolve() and not dest.exists() and dest.parent.is_dir(),'unexpected copy destination')
    if isinstance(source,Path):
        check(source==source.resolve() and source.is_file() and source.stat().st_size==item['bytes']
              and digest(source)==item['sha256'],'missing or mismatched source '+str(source))
    h=wf.CreateFile(str(dest),wf.GENERIC_WRITE,0,protection(FILE),wf.CREATE_NEW,wf.FILE_ATTRIBUTE_NORMAL,None)
    def put(b):
        err,count=wf.WriteFile(h,b)
        check(not err and count==len(b),'short write')
    try:
        if isinstance(source,Path):
            with source.open('rb') as f:
                for block in iter(lambda:f.read(1024*1024),b''):
                    put(block)
        else:
            put(source)
        wf.FlushFileBuffers(h)
    finally:
        h.Close()
    check(dest.stat().st_nlink==1 and dest.stat().st_size==item['bytes'] and descriptor(dest)==FILE and
          digest(dest)==item['sha256'],'local readback '+str(dest))

def stage(folder,record,paths):
    check(folder.is_relative_to(MEDIA_ROOT) and folder==folder.resolve() and folder.is_dir(),'private NTFS staging')
    local=folder/'extra'
    check(not local.exists() and local==local.resolve(),'use fresh staging')
    check(all(x in paths for x in ('/Program Files',VIEWER,SHORTCUT.rsplit('/',1)[0])),'missing original parent')
    planned=list(inputs())
    targets=set(FOLDERS)|{dest for dest,_,_ in planned}
    check(len(planned)==437 and len({p.casefold() for p in targets})==441 and
          not {p.casefold() for p in paths}.intersection(p.casefold() for p in targets),'conflicting names')
    local.mkdir()
    tree=local/'S2C'
    for name in FOLDERS:
        sub=local/name.removeprefix('/Program Files/')
        check(not sub.exists() and sub==sub.resolve() and sub.is_relative_to(tree),'private directory')
        wf.CreateDirectory(str(sub),protection(DIR))
        check(descriptor(sub)==DIR,'directory ACL mismatch '+descriptor(sub))
    ids={}
    for name,source,item in planned:
        target=local/('Notepad3.lnk' if name==SHORTCUT else name.removeprefix('/Program Files/'))
        protected_copy(source,target,item)
        ids[name]=dict(bytes=item['bytes'],sha256=item['sha256'],options='--strict-acls')
    link=local/'Notepad3.lnk'
    validate_shortcut(link)
    dump(record/'extras.json',dict(frozen=MANIFESTS,file=FILE,directory=DIR,folders=FOLDERS,
        source=SOURCE_VALUE,entries=ids,ui_verified=False))
    return [f'add --strict-acls "{tree}" "{BASE}"',f'add --strict-acls "{link}" "{SHORTCUT}"'],ids

def readback(im,folder,record,items):
    # Re-read bytes via an independent WIM extraction and permissions from WIM's own directory records.
    import subprocess as sp
    from pack import CREATE
    restore=folder/'extras-verify'
    check(restore.is_relative_to(MEDIA_ROOT) and restore.resolve()==restore and not restore.exists(),'test area')
    restore.mkdir()
    source=sp.check_output([WIM,'dir',im,'1','--path='+BASE,'--detailed'],creationflags=CREATE).decode('mbcs','strict')
    attrs={}
    for line in source.splitlines():
        if '=' not in line:continue
        key,v=(x.strip() for x in line.split('=',1))
        if key=='Full Path':
            p=v.strip('"').replace('\\','/')
            check(p not in attrs,'duplicate added WIM entry')
            attrs[p]={}
        elif key in ('Security Descriptor','Uncompressed size','Hash','Link Count','Attributes'):
            attrs[p][key]=v
    attrs[SHORTCUT]=attributes(im,SHORTCUT)
    check(set(attrs)==set(items)|set(FOLDERS),'missing or extra files')
    invoke(record,'read_extras',[WIM,'extract',im,1,BASE,SHORTCUT,'--strict-acls','--no-attributes',
                                 '--dest-dir='+str(restore)])
    for p,meta in attrs.items():
        directory=p in FOLDERS
        expected=DIR if directory else FILE
        f=restore/('Notepad3.lnk' if p==SHORTCUT else p.removeprefix('/Program Files/'))
        check(f.resolve()==f and f.is_dir()==directory and f.exists() and meta['Security Descriptor']==expected and
              meta['Link Count']=='1' and descriptor(f)==expected,'content ACL/links '+p)
        if not directory:
            check(f.is_file() and f.stat().st_nlink==1 and f.stat().st_size==items[p]['bytes'] and
                  digest(f)==items[p]['sha256'],'added payload verification '+p)
    validate_shortcut(restore/'Notepad3.lnk')
    dump(record/'extras-readback.json',attrs)
    return attrs
