"""Reproducible Arke candidate build, with a per-image source manifest and PE verification.

Run from a Windows PowerShell with Rust x86_64-pc-windows-gnu, Python 3.12+
and MinGW binutils installed. The build never starts Explorer.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess as sp
import sys
import zipfile

BASE=Path(__file__).resolve().parent
WORKSPACE=BASE/'workspace-explorer'
ROOT=BASE.parents[2]
DEFAULT_MINGW=ROOT.parent/'toolchain/mingw-winlibs-gcc16.2.0-msvcrt-r3/mingw64/bin'
VERSIONS={'26100':'10.0.26100.1','29716':'10.0.29716.1001'}
FLAGS=sp.BELOW_NORMAL_PRIORITY_CLASS

def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()

def snapshot(zipout: Path|None=None) -> tuple[str,dict[str,str]]:
    files={}
    packages=[BASE/'shared',WORKSPACE]
    excluded={'.git','target','__pycache__','node_modules','.ohmyrust'}
    paths=[p for directory in packages for p in directory.rglob('*')
        if p.is_file() and not excluded.intersection(p.relative_to(BASE).parts)]
    paths.append(Path(__file__).resolve())
    archive=zipfile.ZipFile(zipout,'x',zipfile.ZIP_DEFLATED,compresslevel=2) if zipout else None
    try:
        for p in sorted(paths):
            data=p.read_bytes()
            key=p.relative_to(BASE).as_posix()
            files[key]=sha(data)
            if archive: archive.writestr(key,data)
    finally:
        if archive: archive.close()
    return sha(json.dumps(files,sort_keys=True,separators=(',',':')).encode()),files

def pe(data: bytes,build: str) -> dict:
    off=struct.unpack_from('<I',data,0x3c)[0]
    if data[off:off+4] != b'PE\0\0': raise ValueError('missing PE header')
    machine,count=struct.unpack_from('<HH',data,off+4)
    size=struct.unpack_from('<H',data,off+20)[0]
    opt=off+24
    if machine!=0x8664 or struct.unpack_from('<H',data,opt)[0]!=0x20b: raise ValueError('not x64 PE32+')
    sections={}
    for n in range(count):
        start=opt+size+n*40
        name=data[start:start+8].split(b'\0',1)[0].decode('ascii',errors='replace')
        virt,rva,raw,ptr=struct.unpack_from('<IIII',data,start+8)
        sections[name]=(rva,ptr,raw,virt)
    def section(name):
        _,ptr,raw,_=sections[name]
        return data[ptr:ptr+raw]
    if (VERSIONS[build]+'\0').encode('utf-16-le') not in section('.rsrc'):
        raise ValueError('PE version mismatch '+build)
    delay=struct.unpack_from('<I',data,opt+112+13*8)[0]
    dllchar=struct.unpack_from('<H',data,opt+70)[0]
    load=struct.unpack_from('<I',data,opt+112+10*8)[0]
    dependent=None
    for rva,ptr,raw,virt in sections.values():
        if rva<=load<rva+min(raw,virt):
            dependent=struct.unpack_from('<H',data,ptr+(load-rva)+78)[0]
    return {'build':build,'pe_version':VERSIONS[build],'bytes':len(data),'sha256':sha(data),
            'text_sha256':sha(section('.text')),'dll_characteristics':hex(dllchar),
            'delay_import_rva':delay,'dependent_load_flags':hex(dependent) if dependent is not None else None}

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--build',nargs='+',choices=VERSIONS,default=list(VERSIONS))
    parser.add_argument('--target-dir',type=Path,default=Path(r'C:\_s2c_clean_work\R4\arke'))
    parser.add_argument('--out',type=Path,default=ROOT/'dist/arke')
    parser.add_argument('--evidence',type=Path,default=ROOT/'evidence/arke')
    parser.add_argument('--jobs',type=int,choices=range(1,5),default=4)
    parser.add_argument('--mingw',type=Path,default=DEFAULT_MINGW)
    parser.add_argument('--label',default='candidate')
    parser.add_argument('--source-zip',action='store_true')
    parser.add_argument('--with-ext-host',action='store_true')
    args=parser.parse_args()
    if not args.label.replace('-','').replace('_','').isalnum(): parser.error('unsafe label')
    stamp=dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%SZ')
    log=(args.evidence/f'{stamp}-{args.label}').resolve()
    log.mkdir(parents=True)
    env=os.environ.copy()
    if args.mingw.is_dir():
        env['PATH']=str(args.mingw)+os.pathsep+env['PATH']
    env['CARGO_TARGET_DIR']=str(args.target_dir.resolve())
    env['CARGO_BUILD_JOBS']=str(args.jobs)
    if not shutil.which('dlltool.exe',path=env['PATH']): raise RuntimeError('MinGW dlltool missing')
    def probe(cmd): return sp.check_output(cmd,env=env,cwd=WORKSPACE,text=True).strip()
    source_hash,files=snapshot(log/'source.zip' if args.source_zip else None)
    (log/'tree.sha256').write_text(''.join(f'{d}  {k}\n' for k,d in sorted(files.items())),encoding='utf-8')
    cmd=['cargo','build','--locked','--offline','--release','-p','arke-app','--bin','arke']
    env.update(ARKE_COMMIT=source_hash[:12],ARKE_CHANNEL='stable',ARKE_RELEASES_REPO='')
    metadata={'timestamp_utc':stamp,'source_digest':source_hash,'cwd':str(WORKSPACE),
            'command':cmd,'toolchains':[probe(['cargo','-Vv']),probe(['rustc','-Vv'])],
            'env':{key:env[key] for key in ('CARGO_TARGET_DIR','CARGO_BUILD_JOBS','ARKE_COMMIT','ARKE_CHANNEL')},
            'binutils':shutil.which('dlltool.exe',path=env['PATH'])}
    host_cmd=['cargo','build','--locked','--offline','--release','-p','rex-ext-host','--bin','rex-ext-host']
    if args.with_ext_host:
        metadata['extension_command']=host_cmd
    (log/'build.json').write_text(json.dumps(metadata,indent=2),encoding='utf-8')
    for build in args.build:
        env['S2C_WINDOWS_BUILD']=build
        print('Building',build,'from',source_hash,'logs',log,flush=True)
        with (log/(build+'.log')).open('wb') as f:
            proc=sp.run(cmd,cwd=WORKSPACE,env=env,stdout=f,stderr=sp.STDOUT,creationflags=FLAGS)
        if proc.returncode: raise SystemExit(proc.returncode)
        binary=args.target_dir/'release/arke.exe'
        raw=binary.read_bytes()
        summary=pe(raw,build)
        if snapshot()[0]!=source_hash: raise RuntimeError('source changed during compilation')
        summary.update(source_digest=source_hash,build_log=str(log))
        (log/(build+'.json')).write_text(json.dumps(summary,indent=2),encoding='utf8')
        dest=(args.out/build)
        dest.mkdir(parents=True,exist_ok=True)
        (log/(build+'-arke.exe')).write_bytes(raw)
        temp=dest/'arke.exe.building'
        temp.write_bytes(raw)
        temp.replace(dest/'arke.exe')
        (dest/'arke.exe.sha256').write_text(summary['sha256']+'  arke.exe\n',encoding='ascii')
        (dest/'arke.json').write_text(json.dumps(summary,indent=2),encoding='utf-8')
        print(json.dumps(summary),flush=True)
        if args.with_ext_host:
            with (log/(build+'-ext.log')).open('wb') as f:
                proc=sp.run(host_cmd,cwd=WORKSPACE,env=env,stdout=f,stderr=sp.STDOUT,creationflags=FLAGS)
            if proc.returncode: raise SystemExit(proc.returncode)
            helper='rex-ext-host.exe'
            data=(args.target_dir/'release'/helper).read_bytes()
            result=pe(data,build)
            if snapshot()[0]!=source_hash: raise RuntimeError('source changed during helper compilation')
            result.update(source_digest=source_hash,build_log=str(log))
            (log/(build+'-ext.json')).write_text(json.dumps(result,indent=2),encoding='utf8')
            (log/(build+'-'+helper)).write_bytes(data)
            temp=dest/(helper+'.building')
            temp.write_bytes(data)
            temp.replace(dest/helper)
            (dest/(helper+'.sha256')).write_text(result['sha256']+'  '+helper+'\n',encoding='ascii')
            (dest/'rex-ext-host.json').write_text(json.dumps(result,indent=2),encoding='utf8')
            print(json.dumps(result),flush=True)

if __name__=='__main__':
    main()
