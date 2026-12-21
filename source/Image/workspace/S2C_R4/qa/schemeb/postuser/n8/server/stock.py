"""Inputs for a private PE work disk. Microsoft 29716 media, original v3, licensed stock game packages."""
from pathlib import Path
import sys,shutil,uuid
sys.path.insert(0,str(Path(__file__).resolve().parent))
from sv import *
D0=SV/'sv01/iso01'
MFT=j(D0/'manifest.json','1141a5f65f4ebdd206d988afc8abeb973ef0b590d6c5f614e9ab50bc7ae0ff87')
RAW=R.parent/'29716c/UUPs/Apps'
NP=R/'evidence/schemeb/r4nn29716/provision/np01'
NAMES=j(NP/'selection.json','23ede403998631b97536df7fb1f2a0be367e9eaaf80a211ffa9036038005b91a')['kept'][-5:]
LINES=read(NP/'input/APPS.TXT','5625727bcc0f3041e73a34df230ae103ed7f14e6f09bbcf049003d62be5a09d1').decode('ascii').splitlines()[-5:]
WORK=D/'stock8';TREE=WORK/'tree'
SET=SV/'stock8'
def copy(target,source,sha=None):
    outcheck(target);real(source)
    engine=hashlib.sha256()
    with source.open('rb')as i,target.open('xb')as o:
        while data:=i.read(4<<20):
            engine.update(data);ok(o.write(data)==len(data),'complete file')
        o.flush();os.fsync(o.fileno())
    pin=engine.hexdigest()
    ok((not sha or pin==sha)and h(target)==pin and not source.samefile(target),'copy '+str(source))
    return pin
def stage0():
    for p in (SET,WORK,TREE):mkdir(p)
    print(utc(),'source WIM from untouched conversion',flush=True)
    hashes={'sv3.wim':copy(TREE/'sv3.wim',SRC,ln.ORIG3)}
    paths={}
    for k,pin in MFT.items():
        if k.lower().startswith(('boot/','efi/'))or k.lower()in('bootmgr','bootmgr.efi','sources/boot.wim'):
            paths[k]=(D0/'disc'/k,pin)
    for i,(spec,line)in enumerate(zip(NAMES,LINES)):
        ok(spec['id']=='A'+str(27+i)and spec['name']in ('Microsoft.GamingApp','Microsoft.Xbox.TCUI','Microsoft.XboxIdentityProvider','Microsoft.XboxSpeechToTextOverlay','Microsoft.XboxGamingOverlay'),'approved identities')
        ok(line.startswith(spec['id']+' '+spec['name']+' /PackagePath:')and '/LicensePath:'in line and not any(x in line for x in '&|%><^!;\n'),'standard command')
        for file in (RAW/spec['family']).rglob('*'):
            if file.is_file():paths['Apps/'+file.relative_to(RAW).as_posix()]=(file,None)
        for part in line.split():
            if ':'in part:
                f=part.split(':',1)[1]
                if f not in ('all','InstallFull'):
                    candidate=real(RAW/f)
                    ok(candidate.is_relative_to(RAW)and candidate.relative_to(RAW).parts[0]in ('MSIXFramework',spec['family']),'relative package input')
                    paths['Apps/'+Path(f).as_posix()]=(candidate,None)
    ok('sources/boot.wim'in paths and 'efi/microsoft/boot/efisys_noprompt.bin'in paths,'boot')
    for k,(src,pin)in sorted(paths.items()):
        p=TREE/k
        for f in reversed(p.parents):
            if f.is_relative_to(TREE)and not f.exists():mkdir(f)
        hashes[k]=copy(p,src,pin)
    hashes['Apps/list.txt']=write(TREE/'Apps/list.txt','\r\n'.join(LINES)+'\r\n')
    msg=dict(utc=utc(),files=hashes,command=h(Path(__file__)),packageIDs=[x['id']for x in NAMES],source=ln.ORIG3,raw=str(RAW))
    print(utc(),write(SET/'stock.json',msg),len(hashes),flush=True)
if __name__=='__main__':stage0()
