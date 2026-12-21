"""Read-only, offline check. Use python -I -B -X utf8 check.py [--iso path-to.iso]."""
from pathlib import Path, PurePosixPath
import sys, re, json, os, hashlib, argparse, stat
ROOT=Path(__file__).resolve().parent
def need(ok,where):
    if not ok:raise SystemExit('未通过校验  '+str(where))
def safe(root,name):
    key=PurePosixPath(name)
    need(str(key)==name and not key.is_absolute() and '..'not in key.parts and ':'not in name and '\\'not in name and name.strip()==name,name)
    p=root
    for part in key.parts:
        p/=part
        need(p.exists()and not p.is_symlink()and not getattr(p.lstat(),'st_file_attributes',0)&1024,p)
    need(p.is_file() and p.resolve()==p and p.is_relative_to(root),name)
    return p
def digest(p):
    with p.open('rb')as f:
        s=hashlib.sha256()
        while chunk:=f.read(4<<20):s.update(chunk)
        return s.hexdigest()
def main():
    ap=argparse.ArgumentParser(description='核对 SV08 源码及可选的 ISO。')
    ap.add_argument('--iso',type=Path)
    opts=ap.parse_args()
    names=set()
    for line in safe(ROOT,'SHA256SUMS').read_text('utf-8').splitlines():
        sha,name=line.split('  ',1)
        need(re.fullmatch('[a-f0-9]{64}',sha)and name.casefold()not in names,name)
        need(digest(safe(ROOT,name))==sha,name);names.add(name.casefold())
    need(len(names)>3900,'缺少源码或记录')
    doc=json.loads(safe(ROOT,'Image/Release.json').read_text('utf-8'))
    need(doc['build']=='29716.1001'and doc['edition']=='IoTEnterprise'and doc['previewExpiryUnchanged']and doc['iso']['members']==981,'版本')
    files=json.loads(safe(ROOT,'Image/SetupFiles.json').read_text('utf-8'))
    need(len(files)==981 and [k for k in files if k.lower().startswith('sources/install.')]==['sources/install.esd'],'安装映像')
    need(files['sources/install.esd']==doc['esd']['sha256']and files['autounattend.xml']==doc['answers']['external'],'安装来源')
    print('清单内的文件已通过校验',len(names))
    print('安装映像为 29716.1001，内含一份 LZMS 固实压缩的 install.esd')
    if opts.iso is not None:
        iso=opts.iso.resolve(strict=True)
        need(iso.is_file()and iso.stat().st_size==doc['iso']['bytes']and digest(iso)==doc['iso']['sha256'],iso)
        print('ISO 大小和 SHA-256 一致',doc['iso']['sha256'])
    else:print('未指定 --iso，本次只核对源码包。')
if __name__=='__main__':main()
