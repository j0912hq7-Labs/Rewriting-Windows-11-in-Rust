"""Read-only, exact K FOD source for L. Import and hold reusable() across wimupdate.
This protects the original 415 file streams against conflicting ordinary write/delete
opens. A directory share mode cannot deny creation of unrelated names. The change
notification and repeated checks invalidate the entire operation on any such change.
Only the private L audit directory is writable by this module.
"""
from contextlib import contextmanager, ExitStack
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import sys
import time

import pywintypes
import win32api as api
import win32con as con
import win32event as event
import win32file as wf
import win32security as security

__all__ = ['reusable', 'verify_receipt']
ROOT = Path('E:/s2c/S2C_R4')
SELF = ROOT/'qa/schemeb/l_controls/cab_guard.py'
AREA = ROOT/'evidence/schemeb/r4nl29716/controls'
AUDIT = AREA/'cab-guard'
CAB = Path('F:/S2C_R4_Verified/29716-work/media/r4nk29716/extra/S2C/FOD29716')
IMAGE = '/Program Files/S2C/FOD29716/'
BASE = AREA/'k-cab-metadata.json'
PIN = '6049391308219625c4089fa6c82668709ae313b5c83895b2ee39eec07c808b22'
PROPOSAL = 'evidence/schemeb/langrepo/next/proposed-415.json'
EXTRAS = 'evidence/media/r4nk29716/extras.json'
TOTAL = 1050301603
MIB = 1048576
# File/directory names, attributes, size, last write, creation, security. Exclude last access.
CHANGES = (con.FILE_NOTIFY_CHANGE_FILE_NAME | con.FILE_NOTIFY_CHANGE_DIR_NAME |
           con.FILE_NOTIFY_CHANGE_ATTRIBUTES | con.FILE_NOTIFY_CHANGE_SIZE |
           con.FILE_NOTIFY_CHANGE_LAST_WRITE | 0x40 | con.FILE_NOTIFY_CHANGE_SECURITY)
if not __debug__ or Path(__file__).absolute() != SELF:
    raise RuntimeError('L CAB guard source or runtime mismatch')


def check(test, reason):
    if not test:
        raise ValueError('L CAB guard: ' + reason)


def utc():
    return datetime.now(timezone.utc).isoformat()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def direct(path, directory=False):
    check(path.is_absolute() and '..' not in path.parts, 'absolute path')
    for p in (*reversed(path.parents),path):
        info = p.lstat()
        check(not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT, 'reparse point ' + str(p))
        if p == path and not directory:
            check(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, 'expected single regular file ' + str(p))
        else:
            check(stat.S_ISDIR(info.st_mode), 'expected directory ' + str(p))
    check(path.resolve(strict=True) == path, 'path changed ' + str(path))
    return info


def small(path, pin=None):
    check(path.is_relative_to(ROOT) and path.suffix in ('.py','.json'), 'manifest location')
    st = direct(path)
    check(0 < st.st_size < 2*MIB, 'manifest size')
    with path.open('rb') as f:
        check(os.path.samestat(st,os.fstat(f.fileno())), 'manifest handle')
        blob = f.read(2*MIB)
    now = direct(path)
    check(os.path.samestat(st,now) and st.st_size == len(blob) == now.st_size and
          st.st_mtime_ns == now.st_mtime_ns, 'manifest changed')
    check(pin is None or digest(blob) == pin, 'manifest digest ' + str(path))
    return blob


def inputs():
    inv = json.loads(small(BASE,PIN))['inventory']
    check(inv['path'] == str(CAB) and inv['checked'] == inv['unique_ids'] == 415 and
          inv['manifest_bytes'] == TOTAL and inv['kind'] == 'NTFS', 'K inventory')
    data = {name:small(ROOT/name,pin) for name,pin in inv['sources'].items()}
    k = json.loads(data[EXTRAS])
    proposal = json.loads(data[PROPOSAL])
    check(proposal['arch']=='amd64' and proposal['build']=='10.0.29716.1001' and
          proposal['release']=='106c99a8-5620-4b79-b626-1d9aec13da46', 'media identity')
    expected = {}
    for row in proposal['files']:
        name = row['relative']
        check(re.fullmatch(r'[A-Za-z0-9_~.-]+\.cab',name,re.I) and name not in expected and
              re.fullmatch('[a-f0-9]{64}',row['sha256']) and row['outer_trust']=='0x00000000',
              'invalid CAB source row')
        check(k['entries'][IMAGE+name] == dict(bytes=row['bytes'],sha256=row['sha256'],
                                               options='--strict-acls'), 'K name, size or SHA ' + name)
        expected[name] = (row['bytes'],row['sha256'])
    check(len(expected)==len({s.casefold() for s in expected})==len({v[1] for v in expected.values()})==415
          and sum(v[0] for v in expected.values())==TOTAL, 'K member set')
    return inv,dict(sorted(expected.items()))


def handle(stack,path,directory):
    flags = 0x00200000 | (con.FILE_FLAG_BACKUP_SEMANTICS if directory else con.FILE_FLAG_SEQUENTIAL_SCAN)
    h = wf.CreateFile(str(path),con.GENERIC_READ,con.FILE_SHARE_READ,None,con.OPEN_EXISTING,flags,None)
    stack.callback(h.Close)
    return h


def descriptor(h):
    sd = security.GetSecurityInfo(h,security.SE_FILE_OBJECT,7)
    return security.ConvertSecurityDescriptorToStringSecurityDescriptor(sd,1,7)


def pair(h,path,st,inv,isdir):
    meta = wf.GetFileInformationByHandle(h)
    check(wf.GetFinalPathNameByHandle(h,0) == '\\\\?\\'+str(path), 'handle name ' + path.name)
    check(meta[0] == st.st_file_attributes and meta[4] == inv['serial'] and
          ((meta[8]<<32) | meta[9]) == st.st_ino, 'handle identity ' + path.name)
    check(descriptor(h) == inv['directory_acl' if isdir else 'file_acl'], 'handle security ' + path.name)
    if not isdir:
        check(meta[7] == st.st_nlink == 1 and ((meta[5]<<32) | meta[6]) == st.st_size,
              'handle size or links ' + path.name)


def quiet(notification):
    check(event.WaitForSingleObject(notification,0)==event.WAIT_TIMEOUT,
          'FOD directory changed or watch inconclusive')


def root(inv,folder,expected):
    check(wf.GetVolumeNameForVolumeMountPoint('F:\\') == inv['volume'], 'volume GUID')
    _,serial,_,flags,kind = api.GetVolumeInformation('F:\\')
    check(kind=='NTFS' and serial==inv['serial'] and flags&8, 'volume ACL support')
    st = direct(CAB,True)
    check(str(st.st_ino)==inv['dir_oid'] and st.st_mtime_ns==inv['dir_write_ns'], 'directory identity')
    pair(folder,CAB,st,inv,True)
    parent = security.GetFileSecurity(str(CAB.parent),7)
    check(security.ConvertSecurityDescriptorToStringSecurityDescriptor(parent,1,7)==inv['directory_acl'],
          'S2C directory ACL')
    try:
        check(not wf.FindStreams(str(CAB)), 'named directory stream')
    except pywintypes.error as err:
        if err.winerror!=38:  # ERROR_HANDLE_EOF == no streams
            raise
    check(sorted(p.name for p in CAB.iterdir())==list(expected), 'unexpected FOD directory contents')
    return st


def census(inv,expected,folder,watch,files):
    quiet(watch)
    parent = root(inv,folder,expected)
    rows = []
    for name,(size,_) in expected.items():
        path = CAB/name
        st = direct(path)
        check(st.st_dev == parent.st_dev and st.st_size==size and not
              st.st_file_attributes & (0x200|0x400|0x800|0x1000|0x4000), 'unexpected properties ' + name)
        pair(files[name],path,st,inv,False)
        check(wf.FindStreams(str(path))==[(size,'::$DATA')], 'additional stream ' + name)
        rows.append([name,size,str(st.st_ino),st.st_birthtime_ns,st.st_mtime_ns,st.st_file_attributes])
    proof = digest(json.dumps(rows,ensure_ascii=True).encode())
    check(proof==inv['records_digest'] and len({row[2] for row in rows})==415, 'metadata census')
    root(inv,folder,expected)
    quiet(watch)
    return proof


def acquire(stack,inv,expected):
    direct(CAB,True)
    folder = handle(stack,CAB,True)
    watch = wf.FindFirstChangeNotification(str(CAB),False,CHANGES)
    stack.callback(wf.FindCloseChangeNotification,watch)
    root(inv,folder,expected)
    files = {}
    for name in expected:
        direct(CAB/name)
        files[name] = handle(stack,CAB/name,False)
    quiet(watch)
    return folder,watch,files


def payloads(watch,files,expected):
    hashes = {}
    for name,(size,pin) in expected.items():
        sha = hashlib.sha256()
        remain = size
        while remain:
            quiet(watch)
            begin = time.monotonic()
            want = min(remain,MIB)
            status,chunk = wf.ReadFile(files[name],want)
            check(status==0 and len(chunk)==want,'short read '+name)
            sha.update(chunk)
            remain -= want
            # Limit a single sequential pass to 24 MiB/s.
            delay = want/(24*MIB) - (time.monotonic()-begin)
            if delay>0:
                time.sleep(delay)
        hashes[name] = sha.hexdigest()
        check(hashes[name]==pin, 'digest mismatch ' + name)
    quiet(watch)
    return hashes


def resources():
    return dict(available_ram=api.GlobalMemoryStatusEx()['AvailPhys'],
                C_free=shutil.disk_usage('C:\\').free,F_free=shutil.disk_usage('F:\\').free)


def test_budget():
    available = resources()
    check(available['available_ram']>8*(1<<30) and min(available['C_free'],available['F_free'])>4*(1<<30),
          'standalone test needs free C and F over 4 GiB and RAM over 8 GiB')
    return available


def ensure_audit():
    direct(AREA,True)
    AUDIT.mkdir(exist_ok=True)
    direct(AUDIT,True)


def save(target,receipt):
    direct(AUDIT,True)
    check(target.parent==AUDIT and not target.exists() and target.resolve()==target,'fresh L audit path')
    blob = (json.dumps(receipt,sort_keys=True,indent=2,ensure_ascii=False)+'\n').encode('utf-8')
    with target.open('xb') as out:
        check(out.write(blob) == len(blob), 'receipt write')
        out.flush()
        os.fsync(out.fileno())
    check(small(target)==blob,'receipt readback')
    return digest(blob)


def verify_receipt(target):
    """Recheck the small evidence files and 415 computed SHA values. Never open a CAB."""
    target = Path(target)
    check(target.parent==AUDIT and re.fullmatch(r'(?:standalone|run-[0-9]+-[0-9]+)\.json',target.name),
          'receipt path')
    blob = small(target)
    item = json.loads(blob)
    inv,expected = inputs()
    test = target.name=='standalone.json'
    check(item['mode']==('standalone' if test else 'integrated') and item['baseline']==PIN and
          item['script']==digest(small(SELF)) and item['path']==str(CAB), 'receipt identity')
    check(item['ok'] is True and item['body_returned'] is True and item['closed'] is True and
          item['files']==415 and item['bytes']==TOTAL and item['share_mode']=='FILE_SHARE_READ' and
          item['notification_mask']==CHANGES, 'incomplete receipt')
    check(item['metadata_before']==item['metadata_ready']==item['metadata_after']==inv['records_digest'],
          'metadata receipts')
    check(item['hashes']=={name:value for name,(_,value) in expected.items()},'receipt hashes')
    if test:
        for key in ('initial','ready'):
            stats = item[key]
            check(stats['available_ram']>8*(1<<30) and min(stats['C_free'],stats['F_free'])>4*(1<<30),
                  'recorded test budget')
    return digest(blob)


@contextmanager
def _session(test):
    ensure_audit()
    target = AUDIT/('standalone.json' if test else f'run-{os.getpid()}-{time.time_ns()}.json')
    check(not target.exists(), 'existing receipt')
    receipt = dict(start=utc(),pid=os.getpid(),script=digest(small(SELF)),baseline=PIN,path=str(CAB),
                   mode='standalone' if test else 'integrated',body_returned=False,closed=False,ok=False,
                   share_mode='FILE_SHARE_READ',notification_mask=CHANGES,
                   limitation='One local SHA256 pass. Source only. No trust revalidation or WIM acceptance.'
                   ' Directory changes are detected and disqualify this run, not prevented by a directory share mode.')
    stack = ExitStack()
    try:
        try:
            inv,expected = inputs()
            receipt['initial'] = test_budget() if test else resources()
            folder,watch,files = acquire(stack,inv,expected)
            receipt.update(files=len(files),locked=utc())
            receipt['metadata_before'] = census(inv,expected,folder,watch,files)
            if test:
                test_budget()
            hashes = payloads(watch,files,expected)
            receipt.update(bytes=TOTAL,hashes=hashes,hashed=utc())
            receipt['metadata_ready'] = census(inv,expected,folder,watch,files)
            receipt.update(ready=test_budget() if test else resources(),ready_utc=utc())
            try:
                quiet(watch)
                yield CAB
                receipt['body_returned'] = True
            finally:
                receipt['checking_utc'] = utc()
                receipt['metadata_after'] = census(inv,expected,folder,watch,files)
                check(receipt['script']==digest(small(SELF)) and inputs()==(inv,expected), 'changed inputs')
                quiet(watch)
        finally:
            stack.close()
            receipt.update(closed=True,released=utc())
        receipt['ok'] = True
    except BaseException as error:
        # Do not put commands, environment variables, exception text or output of the caller in the receipt.
        receipt.update(error_type=type(error).__name__)
        raise
    finally:
        receipt['end'] = utc()
        saved = save(target,receipt)
        if receipt['ok']:
            check(verify_receipt(target)==saved, 'persisted receipt mismatch')


def reusable():
    """Yield the exact K Path. Never promote output if entry, body, or exit raises."""
    return _session(False)


def cli():
    check(sys.flags.isolated and sys.dont_write_bytecode, 'run with python -I -B -u -X utf8')
    args = sys.argv[1:]
    if args == ['check-locks']:
        inv,expected = inputs()
        print('Test budget',test_budget())
        with ExitStack() as stack:
            folder,watch,files = acquire(stack,inv,expected)
            proof = census(inv,expected,folder,watch,files)
            # Test a compatible independent read-only open, without fetching any payload bytes.
            with ExitStack() as reader:
                for name in (min(files),max(files)):
                    path = CAB/name
                    extra = handle(reader,path,False)
                    pair(extra,path,direct(path),inv,False)
            quiet(watch)
        print('Closed metadata handles',len(files),proof,'payload bytes read',0)
    elif args == ['standalone']:
        print('Test budget',test_budget())
        with _session(True) as source:
            check(source==CAB,'yielded source')
        print('Closed test',verify_receipt(AUDIT/'standalone.json'))
    elif len(args)==2 and args[0]=='check':
        print(verify_receipt(AUDIT/args[1]))
    else:
        raise SystemExit('use check-locks | standalone | check <name.json>')


if __name__=='__main__':
    cli()
