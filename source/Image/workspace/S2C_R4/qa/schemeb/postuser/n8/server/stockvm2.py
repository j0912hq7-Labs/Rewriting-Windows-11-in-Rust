"""Offline delivery preparation on a private, empty NTFS guest. No host volume mapping."""
from pathlib import Path
import sys,socket,ctypes,struct,time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from stockpe2 import *
PIN='0d4b089103b205cb684e63f9930022d2a3578824cb03de1f2f871c3e3e3f2f8b'
CHECK='527f2730803d89825613ddfb5e9d1f078645ab32903cba088a564fcf43b4cdeb'
Q=Path('C:/Program Files/qemu')
BIN=Q/'qemu-system-x86_64.exe'
IMG=Q/'qemu-img.exe'
FW=Q/'share/edk2-x86_64-code.fd'
VAR=Q/'share/edk2-i386-vars.fd'
LOCK={BIN:'47d57a6072e0bb3bd98f87926eb129eb1736dfe818c67b3b81ef7ce4edd0b3cd',
 IMG:'9d930582d0d574bb106d89982c547688e10b8f356192d302cc3d0ae4e8674534',
 FW:'33090cc07675baa5190d9f1e84bf5176b33bcbfa9bacac522961150cdb6dbb2a',
 VAR:'5d2ac383371b408398accee7ec27c8c09ea5b74a0de0ceea6513388b15be5d1e'}
def signed(media):
    r=j(P/'serverread8/xbox.checked.json',CHECK)
    pieces=[*r['frameworks'].values(),*(a['bundle']for a in r['applications']),*(p for a in r['applications'] for p in a['external'])]
    ok(len(pieces)==379 and all(p['winVerifyTrust']=='0x00000000' for p in pieces),'offline trust')
    m={p['path']:p['sha256']for p in pieces}
    for spec in r['applications']:
        a=spec['license']
        ok(a['envelopedSignatureCheckedWithEmbeddedKey']and a['LicenseUsage']=='Offline'and a['Type']=='Full','paired license')
        m[a['file']]=a['sha256']
    ok(len(m)==384 and m=={k[5:]:v for k,v in media['files'].items()if k.startswith('Apps/') and k!='Apps/list.txt'},'signed file list')
def command(argv,cwd):
    return sp.check_output(list(map(str,argv)),creationflags=sp.CREATE_NO_WINDOW,cwd=cwd,stdin=sp.DEVNULL)
def boot(id):
    ok(re.fullmatch('p[0-9]{2}',id),'work identity')
    media=j(SET/'media2-verified.json',PIN);signed(media)
    iso=Path(media['image'])
    ok(iso==WORK/'provision02.iso'and media['allInputs']==ln.ORIG3 and media['guest']==MEDIA,'approved disc')
    ok(shutil.disk_usage(WORK).free>38*2**30,'guest space')
    ram=ctypes.create_string_buffer(64);struct.pack_into('<I',ram,0,64)
    ok(ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(ram))and struct.unpack_from('<Q',ram,16)[0]>14*2**30,'guest RAM')
    port=47963
    with socket.socket()as s:s.bind(('127.0.0.1',port))
    uid=str(uuid.uuid4())
    guard=audit.prior.module(audit.prior.GUARD)
    with ExitStack()as stack:
        for p,pin in [*LOCK.items(),(iso,media['sha256'])]:
            guard.handle(stack,real(p),False);ok(h(p)==pin,'read-only input '+str(p))
        a=mkdir(SET/id);d=mkdir(WORK/id)
        vars=d/'vars.fd';write(vars,read(VAR,LOCK[VAR]))
        disk=d/'work.qcow2'
        command([IMG,'create','-q','-f','qcow2',disk,'24G'],d)
        info=json.loads(command([IMG,'info','-f','qcow2','--output=json',disk],d))
        ok(info['virtual-size']==24*2**30 and info['format']=='qcow2'and 'backing-filename'not in info and h(disk)and disk.stat().st_size<1024**2,'fresh disk')
        args=[str(BIN),'-name',MEDIA,'-no-user-config','-machine','q35','-uuid',uid,'-smbios','type=1,manufacturer=QEMU,product='+MEDIA+',serial=OFFLINE8-SVC','-accel','whpx','-no-reboot','-cpu','qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt,+cx16,+lahf_lm,-svm','-smp','2','-m','4096','-vga','std','-display','none','-qmp','tcp:127.0.0.1:'+str(port)+',server=on,wait=off','-monitor','none','-serial','file:'+str(d/'serial.log'),'-parallel','none','-nic','none','-rtc','base=localtime,clock=host','-drive','if=pflash,format=raw,readonly=on,file='+str(FW),'-drive','if=pflash,format=raw,file='+str(vars),'-drive','if=none,id=work,format=qcow2,cache=writeback,file='+str(disk),'-device','ide-hd,drive=work,bus=ide.0,bootindex=2,serial=SVSTOCK8057','-drive','if=none,id=disc,media=cdrom,format=raw,readonly=on,file='+str(iso),'-device','ide-cd,drive=disc,bus=ide.1,bootindex=1','-boot','strict=on']
        plan=write(a/'plan.json',dict(created=utc(),media=PIN,stock=CHECK,disk=info,blank=h(disk),args=args,uuid=uid,script=h(Path(__file__))))
        with (d/'stderr.log').open('xb')as err:
            proc=sp.Popen(args,cwd=d,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS|sp.CREATE_NO_WINDOW,stdin=sp.DEVNULL,stdout=err,stderr=sp.STDOUT)
            start=write(a/'started.json',dict(utc=utc(),pid=proc.pid,plan=plan,uuid=uid))
            print(utc(),'PE guest',uid,proc.pid,start,flush=True)
            rc=proc.wait()
        stamp=write(a/'exit.json',dict(utc=utc(),start=start,exit=rc,stderr=h(d/'stderr.log'),size=disk.stat().st_size,serial=h(d/'serial.log')if(d/'serial.log').exists()else None))
        print(utc(),stamp,rc,disk.stat().st_size,flush=True)
if __name__=='__main__':boot(*sys.argv[1:])
