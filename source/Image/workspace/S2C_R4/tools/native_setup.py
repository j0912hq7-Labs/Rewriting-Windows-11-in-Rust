"""Build the independent 29716.1001 client Windows PE and Setup images.

Use only the checked UUP export (qa/power/export_media.ps1). Do not execute
any conversion kit scripts. No host registry, BCD or mounted image is used.
"""
import re,shutil,sys,hashlib,subprocess as sp
from pathlib import Path
from pack import ROOT,WORK,WIM,CREATE,now,dump,digest,read,check,invoke,write_batch
from offline_hive import Hive

PLATFORM=ROOT.parent/'29716c'
ESD=PLATFORM/'UUPs/professional_zh-cn.esd'
EXPECTED='4dd3580688ee0655c6553d00e6db804694f971febcea2a3cc2b778c148bf2970'
TOOL='01168a00ffc84ebfa1bd3b9c841214ed114b9ae4e9b23d555c0686448fd56bde'
CD=Path('D:/_s2c_r4_qa_20261218/build')
FILES={'bootwim.txt':'0448e6181daef2b9d976d1f6e6f180a1978828294a90ed3d053d2475ccc86366',
       'bootmui.txt':'9ce5438d554b6faeba3757c072e28ef358f9268953958e4f625b072122823ae0'}
NT=r'Microsoft\Windows NT\CurrentVersion'
PE=NT+r'\WinPE'
def info(im,index):
    return sp.check_output([WIM,'info',im,str(index)],creationflags=CREATE).decode('mbcs','replace')
def check_ver(im,index):
    s=info(im,index)
    for k,v in [('Build','29716'),('Service Pack Build','1001'),('Architecture','x86_64'),('Default Language','zh-CN')]:
        check(re.search('(?im)^'+k+':\\s*'+v+'\\s*$',s),f'unexpected {k} in {im}/{index}')
    return s

def safe_path(root,name):
    path=(root/name).resolve()
    check(path.is_relative_to(root.resolve()) and not path.is_symlink() and "'" not in name,'invalid media path '+name)
    return path
def init(trial,tag):
    check(re.fullmatch('native[0-9]+',trial) and re.fullmatch('pe29716[a-z0-9]{1,12}',tag),'trial id')
    orig=ROOT/'evidence/power/q19'/trial
    repo=ROOT/'images/power'/trial
    src=repo/'media'
    winre=repo/'winre.wim'
    check(CD.is_dir() and CD.resolve()==CD and not CD.is_symlink(),'invalid test scratch')
    check(digest(WIM)==TOOL and digest(ESD)==EXPECTED,'wrong UUP or WIM tool')
    manifest=read(orig/'manifest.json')
    check(Path(manifest['media'])==src,'incorrect setup directory')
    proof={Path(x['Path']):x['Hash'].lower() for x in manifest['files']}
    for f in (winre,orig/'medialist.json',ESD):
        check(digest(f)==proof[f],'bad reference hash '+str(f))
    rows=read(orig/'medialist.json')
    check(len(rows)==manifest['count'] and len(rows)>100,'incomplete setup export')
    scratch=WORK/'native'/tag
    disc=CD/tag/'disc'
    record=ROOT/'evidence/media'/tag
    for dest in (scratch,disc,record):
        check(dest.resolve()==dest and not dest.exists(),'choose new empty location '+str(dest))
        dest.mkdir(parents=True,exist_ok=False)
    shutil.copyfile(Path(__file__),record/'native_setup.py')
    for item in rows:
        rel=item['path']
        srcfile=safe_path(src,rel)
        check(not srcfile.is_symlink() and srcfile.is_file() and srcfile.stat().st_size==item['length'],'wrong export')
        if rel.casefold()=='__chunk_data':continue
        check(rel.casefold() not in ('autounattend.xml','unattend.xml','sources\\boot.wim','sources\\install.wim','sources\\install.esd'),'unexpected image in Setup')
        dest=safe_path(disc,rel)
        dest.parent.mkdir(exist_ok=True,parents=True)
        shutil.copyfile(srcfile,dest)
        check(digest(dest)==item['sha256'].lower(),'copy mismatch '+rel)
    sources=disc/'sources'
    boot=sources/'boot.wim'
    check_ver(winre,1)
    shutil.copyfile(winre,boot)
    check(digest(boot)==proof[winre],'changed input')
    invoke(record,'extract_hive',[WIM,'extract',boot,1,'/Windows/System32/config/SOFTWARE','--dest-dir='+str(scratch),'--no-acls','--no-attributes'])
    invoke(record,'extract_xml',[WIM,'extract',ESD,3,'/Windows/System32/xmllite.dll','--dest-dir='+str(scratch),'--no-acls','--no-attributes'])
    extras={'/setup.exe':disc/'setup.exe','/sources/inf/setup.cfg':sources/'inf/setup.cfg'}
    for name,want in FILES.items():
        srcfile=PLATFORM/'bin'/name
        check(digest(srcfile)==want,'wrong setup file list')
        lang='zh-cn/' if name=='bootmui.txt' else ''
        for entry in srcfile.read_text('utf-8-sig').splitlines():
            entry=entry.strip()
            if not entry:continue
            check(re.fullmatch(r'[a-zA-Z0-9._$-]+',entry) and '..' not in entry,'unsafe name '+entry)
            candidate=safe_path(sources,lang+entry)
            if entry.lower()=='xmllite.dll':candidate=scratch/'xmllite.dll'
            if candidate.is_file():extras['/sources/'+lang+entry]=candidate
    check({'/sources/setup.exe','/sources/xmllite.dll'}<=extras.keys() and len(extras)>45,'incomplete setup lists')
    # Setup in this release has no background_cli bitmap. Keep the Microsoft image provided in WinRE.
    edits={}
    for index,title,flag in ((1,'Microsoft Windows PE (amd64)','9'),(2,'Microsoft Windows Setup (amd64)','2')):
        if index==2:invoke(record,'add_setup',[WIM,'export',winre,1,boot,title,title,'--boot'])
        invoke(record,'flags'+str(index),[WIM,'info',boot,index,title,title,'--image-property','FLAGS='+flag]+(['--boot'] if index==2 else []))
        out=scratch/('hive'+str(index))
        with Hive(scratch/'SOFTWARE') as h:
            if index==1:
                h.set(NT,'SystemRoot',r'X:\$windows.~bt\Windows')
                h.set(PE,'InstRoot','X:\\$windows.~bt\\')
            h.set(PE,'CustomBackground',r'%SystemRoot%\System32\winre.jpg',kind=2)
            h.remove(PE,'CustomShell')
            edits[str(index)]=h.export(out)
        batch=["delete '/Windows/System32/winpeshl.ini'",f"add '{out}' '/Windows/System32/config/SOFTWARE'"]
        if index==2:
            batch.extend(f"add '{src}' '{rel}'" for rel,src in extras.items())
        step=record/('index'+str(index))
        step.mkdir()
        invoke(step,'update',[WIM,'update',boot,index,'--no-acls'],write_batch(step,batch))
    dump(record/'registry.json',edits)
    invoke(record,'rebuild',[WIM,'optimize',boot,'--check','--threads=3'])
    invoke(record,'verify',[WIM,'verify',boot])
    invoke(record,'metadata',[WIM,'info',boot])
    m=(record/'metadata.log').read_text('mbcs','replace')
    check(re.search('(?m)^Image Count:\\s*2\\s*$',m) and re.search('(?m)^Boot Index:\\s*2\\s*$',m),'incorrect boot layout')
    for index in (1,2):
        current=check_ver(boot,index)
        check(re.search('(?m)^Flags:\\s*'+('9' if index==1 else '2')+'\\s*$',current),'incorrect flag')
        dest=scratch/('read'+str(index))
        dest.mkdir()
        selection=['/Windows/System32/config/SOFTWARE']
        if index==2:selection+=list(extras)
        invoke(record,'readback'+str(index),[WIM,'extract',boot,index,*selection,'--dest-dir='+str(dest),'--preserve-dir-structure','--no-acls','--no-attributes'])
        check(digest(dest/selection[0][1:])==edits[str(index)]['new'],'hive mismatch')
        if index==2:
            for rel,path in extras.items():check(digest(dest/rel[1:])==digest(path),'setup stream changed '+rel)
        names=sp.check_output([WIM,'dir',boot,str(index),'--path=/Windows/System32'],creationflags=CREATE)
        check(b'\\windows\\system32\\winpeshl.ini' not in names.lower(),'unexpected custom WinPE shell')
    data=dict(utc=now(),build='10.0.29716.1001',language='zh-CN',arch='amd64',disc=str(disc),
        layout_source=trial,original=EXPECTED,setup_files=len(extras),winre=str(winre),winre_sha256=proof[winre],
        boot_sha256=digest(boot),boot_size=boot.stat().st_size,lists=FILES,code=digest(record/'native_setup.py'),
        files={p.relative_to(disc).as_posix():digest(p) for p in disc.rglob('*') if p.is_file()})
    dump(record/'setup.json',data)
    print(data['build'],len(data['files']),len(extras),data['boot_sha256'],flush=True)
if __name__=='__main__':init(*sys.argv[1:])
