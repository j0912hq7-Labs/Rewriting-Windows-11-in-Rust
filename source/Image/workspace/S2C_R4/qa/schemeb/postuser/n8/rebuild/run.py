"""Offline delivery preparation on a private, empty NTFS guest. No host volume mapping."""
from pathlib import Path
import sys,socket,ctypes,struct,time
sys.path.insert(0,str(Path(__file__).resolve().parent))
from lab import *
ok(h(DRV/'run_lab.py')=='bf467be8d2490e70728a102849880726c75bb3f4ac18a67ee3401a781ceffdc2','launcher')
Q=Path('C:/Program Files/qemu')
BIN=Q/'qemu-system-x86_64.exe'
IMG=Q/'qemu-img.exe'
FW=Q/'share/edk2-x86_64-code.fd'
VAR=Q/'share/edk2-i386-vars.fd'
LOCK={BIN:'47d57a6072e0bb3bd98f87926eb129eb1736dfe818c67b3b81ef7ce4edd0b3cd',
 IMG:'9d930582d0d574bb106d89982c547688e10b8f356192d302cc3d0ae4e8674534',
 FW:'33090cc07675baa5190d9f1e84bf5176b33bcbfa9bacac522961150cdb6dbb2a',
 VAR:'5d2ac383371b408398accee7ec27c8c09ea5b74a0de0ceea6513388b15be5d1e'}
def command(argv,cwd):
    return sp.check_output(list(map(str,argv)),creationflags=sp.CREATE_NO_WINDOW,cwd=cwd,stdin=sp.DEVNULL)
def boot(id,PIN):
    ok(re.fullmatch('p[0-9]{2}',id),'work identity')
    media=j(SET/'media.json',PIN)
    ok(media['testOnly']and media['helper']==h(HERE/'lab.py')=='9f6d0ea2a2f8a993bb2244a2bdd31ca5f19505cc44bd52422f7462ff5dea9b35','test-only disc')
    ok(media['files']['TEST.WIM']==ARCHIVE and media['tests']==h(SET/'tests.json') and media['cmd']==h(SET/'src/LAB.CMD'),'bound inputs')
    ok(read(SET/'src/LAB.CMD')==body()[0].replace('\n','\r\n').encode('ascii'),'actual procedure')
    iso=Path(media['image'])
    ok(iso==WORK/'lab.iso'and media['allInputs']==ARCHIVE and media['guest']==MEDIA,'approved disc')
    ok(shutil.disk_usage(WORK).free>38*2**30,'guest space')
    ram=ctypes.create_string_buffer(64);struct.pack_into('<I',ram,0,64)
    ok(ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(ram))and struct.unpack_from('<Q',ram,16)[0]>14*2**30,'guest RAM')
    with socket.socket()as s:
        s.bind(('127.0.0.1',0));port=s.getsockname()[1]
    uid=str(uuid.uuid4())
    guard=ln.audit.prior.module(ln.audit.prior.GUARD)
    with ExitStack()as stack:
        for p,pin in [*LOCK.items(),(iso,media['sha256'])]:
            guard.handle(stack,real(p),False);ok(h(p)==pin,'read-only input '+str(p))
        a=mkdir(SET/id);d=mkdir(WORK/id)
        vars=d/'vars.fd';write(vars,read(VAR,LOCK[VAR]))
        disk=d/'work.qcow2'
        command([IMG,'create','-q','-f','qcow2',disk,'24G'],d)
        info=json.loads(command([IMG,'info','-f','qcow2','--output=json',disk],d))
        ok(info['virtual-size']==24*2**30 and info['format']=='qcow2'and 'backing-filename'not in info and h(disk)and disk.stat().st_size<1024**2,'fresh disk')
        args=[str(BIN),'-name',MEDIA,'-no-user-config','-machine','q35','-uuid',uid,'-smbios','type=1,manufacturer=QEMU,product='+MEDIA+',serial=S2C8-DIAG89','-accel','whpx','-no-reboot','-cpu','qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt,+cx16,+lahf_lm,-svm','-smp','2','-m','4096','-vga','std','-display','none','-qmp','tcp:127.0.0.1:'+str(port)+',server=on,wait=off','-monitor','none','-serial','file:'+str(d/'serial.log'),'-parallel','none','-nic','none','-rtc','base=localtime,clock=host','-drive','if=pflash,format=raw,readonly=on,file='+str(FW),'-drive','if=pflash,format=raw,file='+str(vars),'-drive','if=none,id=work,format=qcow2,cache=writeback,file='+str(disk),'-device','ide-hd,drive=work,bus=ide.0,bootindex=2,serial=S2C8TEST8951','-drive','if=none,id=disc,media=cdrom,format=raw,readonly=on,file='+str(iso),'-device','ide-cd,drive=disc,bus=ide.1,bootindex=1','-boot','strict=on']
        plan=write(a/'plan.json',dict(created=utc(),media=PIN,stock=CHECK,disk=info,blank=h(disk),args=args,uuid=uid,script=h(Path(__file__))))
        with (d/'stderr.log').open('xb')as err:
            proc=sp.Popen(args,cwd=d,creationflags=sp.BELOW_NORMAL_PRIORITY_CLASS|sp.CREATE_NO_WINDOW,stdin=sp.DEVNULL,stdout=err,stderr=sp.STDOUT)
            start=write(a/'started.json',dict(utc=utc(),pid=proc.pid,plan=plan,uuid=uid))
            print(utc(),'PE guest',uid,proc.pid,start,flush=True)
            rc=proc.wait()
        stamp=write(a/'exit.json',dict(utc=utc(),start=start,exit=rc,stderr=h(d/'stderr.log'),size=disk.stat().st_size,serial=h(d/'serial.log')if(d/'serial.log').exists()else None))
        print(utc(),stamp,rc,disk.stat().st_size,flush=True)
if __name__=='__main__':boot(*sys.argv[1:])
