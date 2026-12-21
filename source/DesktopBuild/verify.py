"""Check the extracted desktop subset. Optional final argument = Arke source root.
Run python -I -B -X utf8 DesktopBuild/verify.py from the archive root.
No build tools, installation, user profile or network calls.
"""
import hashlib,os,stat,sys,json
from pathlib import Path, PurePosixPath
HERE=Path(__file__).resolve().parent
def need(ok,label):
 if not ok:raise SystemExit('Check failed: '+str(label))
def file(root,name):
 path=PurePosixPath(name)
 need(not path.is_absolute()and '..'not in path.parts and ':'not in name and '\\'not in name and str(path)==name,name)
 p=root.joinpath(*path.parts)
 need(p.is_file()and p.resolve()==p and p.is_relative_to(root),name)
 return p.read_bytes()
def sha(b):return hashlib.sha256(b).hexdigest()
def verify(root,listing):
 found=set()
 for line in file(HERE,listing).decode('utf-8').splitlines():
  h,name=line.split('  ',1)
  need(name.casefold()not in found and sha(file(root,name))==h,name)
  found.add(name.casefold())
 return len(found)
if __name__=='__main__':
 need(len(sys.argv)in(1,2),'expected zero arguments or a single Arke directory')
 count=verify(HERE.parent,'SHA256SUMS')
 print('Desktop source files verified:',count,'(+ the checksum list itself)')
 if len(sys.argv)==2:
  arke=Path(sys.argv[1]).resolve()
  print('Arke companion source files verified:',verify(arke,'ArkeCompanions.sha256'))
  win='workspace-explorer/crates/app/src/s2c_shell/keyboard/winrust_input.rs'
  need(file(arke,win)==file(HERE.parent,'WinRust/adapted/winrust_input.rs'),win)
  lic='workspace-explorer/LICENSE-WinRust-MIT.txt'
  need(file(arke,lic)==file(HERE.parent,'WinRust/upstream/LICENSE-MIT'),lic)
  print('WinRust adaptation and MIT text match the supplied Arke tree.')
