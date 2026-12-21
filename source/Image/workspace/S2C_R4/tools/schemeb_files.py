"""Strictly private NTFS staging. Restore a source descriptor only onto a newly created file."""
from __future__ import annotations
from contextlib import contextmanager
from pathlib import Path
import hashlib
import re
import shutil

from pack import ROOT, MEDIA_ROOT, WIM, dump, invoke, check, digest, attributes, write_batch
from native_media import digest_wire
from schemeb_config import START, FILES, SOFTWARE, NTUSER, SYSTEM

EX = '/Windows/explorer.exe'
TM = '/Windows/System32/Taskmgr.exe'
WOWEX = '/Windows/SysWOW64/explorer.exe'
WOWTM = '/Windows/SysWOW64/Taskmgr.exe'
EXT = '/Windows/System32/rex-ext-host.exe'
EXEC = (EX, TM, WOWEX, WOWTM)
SHELLHOST = START.tree+'/StartMenuExperienceHost.exe'
SERVICE = 'S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464'
EXE_SD = ('O:'+SERVICE+'G:'+SERVICE+'D:P(A;;FA;;;'+SERVICE+')(A;;0x1200a9;;;BA)(A;;0x1200a9;;;SY)'
          '(A;;0x1200a9;;;BU)(A;;0x1200a9;;;AC)(A;;0x1200a9;;;S-1-15-2-2)S:(AU;SAFA;DCLCRPCRSDWDWO;;;WD)')
BASELINE = {EX:'b4a013788192d7420a841725cadb42d8a6a941bf4d5a5b758afcb5eb09c8fa9e',
            TM:'477f6b57738a8ef314c719ec86de697eb2c9102f8a0587c8e33060d92b268b12',
            WOWEX:'aa1300fdf334fb2f352b5adc4ec59a39d8e0b84d44d6b74f02bd6b14b6859d9d',
            WOWTM:'bb40b094a13e8a167b6915acaea9bd7392b2b073565b6dfcd905ee1b5eee9428',
            SHELLHOST:'19784379292cf4eff72b92ee493a650fcb49014da2499d50acbaa5978bf59c13'}


@contextmanager
def restore_scope():
    # Backup semantics are needed to carry the owner and audit ACL from the source image.
    # Do not take ownership, edit an existing SD or change account rights.
    import win32security as sec
    import win32api
    import win32con
    token = sec.OpenProcessToken(win32api.GetCurrentProcess(),
                                 win32con.TOKEN_QUERY|win32con.TOKEN_ADJUST_PRIVILEGES)
    try:
        privileges = [sec.LookupPrivilegeValue(None,n) for n in ('SeRestorePrivilege','SeSecurityPrivilege')]
        start = dict(sec.GetTokenInformation(token, sec.TokenPrivileges))
        check(all(p in start for p in privileges), 'NTFS backup and audit rights required')
        old = sec.AdjustTokenPrivileges(token,False,[(p,win32con.SE_PRIVILEGE_ENABLED) for p in privileges])
        try:
            yield
        finally:
            sec.AdjustTokenPrivileges(token,False,old)
            end = dict(sec.GetTokenInformation(token, sec.TokenPrivileges))
            check(all(end[p]&2 == start[p]&2 for p in privileges), 'backup scope not restored')
    finally:
        token.Close()


def stage_exe(folder, dest, source, expected, original, area='native-programs'):
    import win32security as sec
    import win32file as wf
    import pywintypes
    check(MEDIA_ROOT == Path('C:/_s2c_clean_work/R4/media') and folder.parent == MEDIA_ROOT
          and re.fullmatch('r4[a-z][a-z0-9]{1,15}29716',folder.name) and folder == folder.resolve(),
          'unknown NTFS candidate')
    check(dest in EXEC and original.get('Security Descriptor')==EXE_SD and original.get('Link Count')=='2',
          'unexpected desktop executable descriptor')
    check(source.is_relative_to(ROOT) and source == source.resolve() and source.is_file()
          and source.suffix.lower()=='.exe' and 1024 < source.stat().st_size < 180*2**20, 'not a local PE input')
    body = source.read_bytes()
    check(body[:2]==b'MZ' and hashlib.sha256(body).hexdigest()==expected, 'wrong input program')
    check(re.fullmatch(r'native-programs|rehearsal\d+',area), 'unrecognized staging area')
    leaf = folder/area/('program-'+str(EXEC.index(dest))+'.exe')
    check(leaf.resolve()==leaf and not leaf.exists() and not leaf.is_symlink(), 'untrusted or existing destination')
    leaf.parent.mkdir(exist_ok=True)
    sa=pywintypes.SECURITY_ATTRIBUTES()
    sa.SECURITY_DESCRIPTOR=sec.ConvertStringSecurityDescriptorToSecurityDescriptor(EXE_SD,1)
    with restore_scope():
        check(leaf.resolve()==leaf and not leaf.exists(), 'private path changed')
        h=wf.CreateFile(str(leaf),wf.GENERIC_WRITE,0,sa,wf.CREATE_NEW,
                        wf.FILE_ATTRIBUTE_NORMAL|wf.FILE_FLAG_BACKUP_SEMANTICS,None)
        try:
            code, count = wf.WriteFile(h,body)
            check(not code and count == len(body),'short write')
            wf.FlushFileBuffers(h)
        finally:
            h.Close()
        measured=sec.ConvertSecurityDescriptorToStringSecurityDescriptor(sec.GetFileSecurity(str(leaf),15),1,15)
    check(measured==EXE_SD and leaf.stat().st_nlink==1 and digest(leaf)==expected,'isolated staging mismatch')
    return leaf


def find_siblings(paths):
    out = {}
    for name in (*EXEC, SHELLHOST):
        arch = 'wow64' if name.startswith('/Windows/SysWOW64/') else 'amd64'
        family = ('advancedtaskmanager' if name.lower().endswith('/taskmgr.exe') else
                  's..riencehost.appxmain' if name == SHELLHOST else 'explorer')
        start = '/Windows/WinSxS/'+arch+'_microsoft-windows-'+family+'_31bf3856ad364e35_10.0.29716.1001_none_'
        found=[p for p in paths if p.startswith(start) and p.endswith('/'+Path(name).name)]
        check(len(found)==1,'missing or ambiguous component backup '+name)
        out[name]=found[0]
    return out


def originals(im, paths, stage, record):
    siblings = find_siblings(paths)
    protected = list(siblings)+list(siblings.values())+[SOFTWARE, NTUSER, SYSTEM,
        '/Windows/System32/control.exe','/Windows/System32/userinit.exe','/Windows/System32/config/DEFAULT',
        '/Program Files/Windows Photo Viewer/PhotoViewer.dll','/Windows/ImmersiveControlPanel/SystemSettings.exe',
        '/Windows/SystemApps/MicrosoftWindows.Client.CBS_cw5n1h2txyewy/AppxManifest.xml',
        '/Windows/SystemApps/Microsoft.Windows.FileExplorer_cw5n1h2txyewy/AppxManifest.xml']
    check(stage==stage.resolve() and stage.is_relative_to(MEDIA_ROOT) and not stage.exists(),
          'private source extract required')
    stage.mkdir()
    invoke(record,'extract_originals',[WIM,'extract',im,'1',*protected,'--dest-dir='+str(stage),
        '--preserve-dir-structure','--strict-acls','--no-attributes'])
    proof = {}
    for path in protected:
        file = stage/path.lstrip('/')
        check(file.is_file() and file.resolve()==file, 'missing original '+path)
        proof[path]=dict(sha256=digest(file),bytes=file.stat().st_size,**attributes(im,path))
    for name, copy in siblings.items():
        left, right = proof[name], proof[copy]
        check(left==right and left['sha256']==BASELINE[name] and
              left['Security Descriptor']==EXE_SD and left['Link Count']=='2' and
              (stage/name.lstrip('/')).samefile(stage/copy.lstrip('/')), 'component link or hash '+name)
    dump(record/'native_originals.json', proof)
    dump(record/'native_siblings.json',siblings)
    return proof,siblings


def check_unchanged(im, original, siblings, changed):
    report = {}
    for path, before in original.items():
        if path in changed:
            continue
        after = attributes(im,path)
        sha = digest_wire(im,path)
        count = '1' if any(b == path and a in changed for a,b in siblings.items()) else before['Link Count']
        check(sha==before['sha256'] and after['Security Descriptor']==before['Security Descriptor']
              and after['Link Count']==count,'stock payload, links or SD changed '+path)
        report[path]=dict(sha256=sha,**after)
    return report
