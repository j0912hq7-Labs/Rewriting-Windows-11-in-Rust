"""Recreate the release layout using an extracted, already licensed installation tree. No writes to that tree."""
from pathlib import Path, PurePosixPath
import argparse, subprocess, json, hashlib, os, sys
HERE=Path(__file__).resolve().parent
def require(ok,item):
    if not ok:raise SystemExit('校验失败  '+str(item))
def digest(p):
    with p.open('rb')as f:return hashlib.file_digest(f,'sha256').hexdigest()
def normal(p):
    s=p.lstat();require(not (p.is_symlink()or getattr(s,'st_file_attributes',0)&1024) and p.resolve()==p,p);return p
def inspect(root):
    manifest=json.loads((HERE/'SetupFiles.json').read_text('utf-8'))
    require(len(manifest)==981 and [n for n in manifest if n.lower().startswith('sources/install.')]==['sources/install.esd'],'安装清单')
    declared={x.casefold():x for x in manifest}
    expected={str(d).casefold()for k in manifest for d in PurePosixPath(k).parents if str(d)!='.'}
    found=set();seen=set()
    for d,subs,files in os.walk(root,followlinks=False,onerror=lambda e:require(False,e)):
        for s in subs:
            p=normal(Path(d)/s);k=p.relative_to(root).as_posix().casefold()
            require(k in expected and k not in seen,k);seen.add(k)
        for f in files:
            p=normal(Path(d)/f);k=p.relative_to(root).as_posix().casefold()
            require(p.is_file()and k in declared and k not in found and digest(p)==manifest[declared[k]],p)
            found.add(k)
    require(found==set(declared)and seen==expected,'需提供 ISO 根目录全部安装文件，不能混入其他项目')
    print('已核对全部',len(found),'份安装文件')
def main():
    ap=argparse.ArgumentParser(description='校验或重新制作同内容的 Windows 安装介质。需要 Python 3.11 或以上。')
    ap.add_argument('layout',type=Path,help='独立目录中的完整安装文件树')
    ap.add_argument('--oscdimg',type=Path,help='本地经信任的 oscdimg.exe 路径')
    ap.add_argument('--output',type=Path,help='尚不存在的输出目录')
    a=ap.parse_args()
    root=normal(a.layout.resolve(strict=True))
    require(root.is_dir()and root.parent!=root and '#'not in str(root),root)
    inspect(root)
    if a.output is None and a.oscdimg is None:return
    require(a.output is not None and a.oscdimg is not None and os.name=='nt','请同时提供制盘工具和新的输出目录')
    tool=normal(a.oscdimg.resolve(strict=True))
    spec=json.loads((HERE/'Release.json').read_text('utf-8'))
    require(tool.name.lower()=='oscdimg.exe' and not tool.is_relative_to(root)and digest(tool)==spec['oscdimg'],'需使用原构建所用版本的制盘工具')
    target=a.output.absolute()
    require(target.resolve()==target and not os.path.lexists(target)and not target.is_relative_to(root)and target.parent.is_dir(),target)
    target.mkdir();dest=target/spec['iso']['file']
    require(dest.parent==target and dest.name=='S2C_29716.1001_x64_zh-CN.iso',dest)
    boot='-bootdata:2#p0,e,b'+str(root/'boot/etfsboot.com')+'#pEF,e,b'+str(root/'efi/microsoft/boot/efisys.bin')
    subprocess.run([tool,'-m','-o','-u2','-udfver102','-lS2C_29716',boot,root,dest],check=True,cwd=target)
    print('已生成新的安装介质',dest)
    print('SHA-256',digest(dest))
    print('打包时间及文件时间可能改变新 ISO 的字节摘要。')
if __name__=='__main__':main()
