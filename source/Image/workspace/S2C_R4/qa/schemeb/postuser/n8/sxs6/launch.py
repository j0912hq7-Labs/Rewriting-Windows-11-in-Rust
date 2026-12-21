"""Only QEMU/WHPX with a new empty virtual disk or a private independent delta. No host storage device mapping."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from panel import *
DATASEAL='19ca890a246eb04f20d0fb929141468abd4928032f3f7295f36cf181fd7053a2'
DA=j(POOL/'data.json',DATASEAL)
ok(DA['marker']==IDENTITY and DA['source']=='4c6fa6a6b7d60809dc68b7f8104baea52e9f35db69dbb3c14d574aea71e07aca'and DA['app']['program']==h(HOME/'data.py'),'data')
def memory():
    mem=ctypes.create_string_buffer(64);struct.pack_into('<I',mem,0,64)
    ok(ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(mem))and struct.unpack_from('<Q',mem,16)[0]>12*GIB,'free memory')
def job(d,uid,model,disk,vars,disc,db=None,mem=4096,cpu=2):
    ok(re.fullmatch('[A-Z0-9-]{4,35}',model)and int(cpu)in (2,3,4)and int(mem)in(3072,4096,5120,6144),'machine')
    args=[str(vm.BIN),'-name',model,'-no-user-config','-nodefaults','-machine','q35','-uuid',uid,'-smbios','type=1,manufacturer=QEMU,product='+model+',serial=S2C8-READ6','-accel','whpx','-no-reboot','-cpu','qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt,+cx16,+lahf_lm,-svm','-smp',str(cpu),'-m',str(mem),'-vga','std','-display','none','-monitor','none','-serial','file:'+str(d/'serial.log'),'-parallel','none','-nic','none','-rtc','base=localtime,clock=host','-drive','if=pflash,format=raw,readonly=on,file='+str(vm.FW),'-drive','if=pflash,format=raw,file='+str(vars),'-drive','if=none,id=work,format=qcow2,cache=writeback,file='+str(disk),'-device','ide-hd,drive=work,bus=ide.0,serial=S2C8TEST0615','-drive','if=none,id=disc,media=cdrom,format=raw,readonly=on,file='+str(disc),'-device','ide-cd,drive=disc,bus=ide.1,bootindex=1','-boot','strict=on']
    if db is not None:args+=['-drive','if=none,id=source,media=cdrom,format=raw,readonly=on,file='+str(db),'-device','ide-cd,drive=source,bus=ide.2']
    return args
def execute(d,args,plan,limit):
    with (d/'stderr.log').open('xb')as err:
        p=sp.Popen(args,creationflags=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS,stdin=sp.DEVNULL,stdout=err,stderr=sp.STDOUT,cwd=d)
        try:
            start=write(d/'start.json',dict(at=utc(),plan=plan,pid=p.pid))
            print(utc(),'start',d.name,p.pid,flush=True)
            rc=p.wait(timeout=limit)
        finally:
            if p.poll()is None:p.terminate();p.wait(90)
    return rc,start
def trial(name,which,pin):
    ok(re.fullmatch('lab[0-9]{2}',name) and re.fullmatch('boot[0-9]{2}',which),'scope')
    lab=HOME/which
    disc=lab/'isolated.iso'
    data=j(lab/'verified.json',pin)
    ok(data['panel']==h(HOME/'panel.py')and data['app']['core']==h(HOME/'common.py') and data['script']==h(lab/'src/QA6.CMD')and b'PART6.TXT'in read(lab/'src/QA6.CMD'),'PE inputs')
    if which=='boot01':ok(data['scenarios']==makecases()and data['media']==PEID and data['app']['program']==data['panel'],'fixed features')
    memory();space(HOME,11);space(D,12)
    work=D/'sxs6'
    if not work.exists():mkdir(work)
    with ExitStack()as ctx:
        checked={p:acquire(ctx,p,sha) for p,sha in [*vm.LOCK.items(),(disc,data['iso']),(MED,DA['sha256'])]}
        d=mkdir(HOME/name);a=mkdir(work/name)
        varpath=a/'vars.fd';write(varpath,read(vm.VAR,vm.LOCK[vm.VAR]))
        disk=a/'work.qcow2'
        vm.command([vm.IMG,'create','-q','-f','qcow2',disk,'24G'],a)
        b=json.loads(vm.command([vm.IMG,'info','-f','qcow2','--output=json',disk],a))
        ok(b['virtual-size']==24*GIB and b['format']=='qcow2'and 'backing-filename'not in b and disk.stat().st_size<1024**2,'blank guest scratch')
        uid=str(uuid.uuid4());args=job(d,uid,data['media'],disk,varpath,disc,MED,5120,3)
        plan=write(d/'plan.json',dict(boot=which,stamp=utc(),iso=pin,files=DATASEAL,app=srcset(),name=name,guest=uid,model=data['media'],disk=str(disk),fresh=h(disk),format=b,args=args))
        rc,start=execute(d,args,plan,4200)
        ok(all(sig(p)==v for p,v in checked.items()),'read locked inputs')
        serial=d/'serial.log'
        status=write(d/'exit.json',dict(at=utc(),start=start,plan=plan,rc=rc,stderr=h(d/'stderr.log'),serial=h(serial),bytes=disk.stat().st_size,vars=h(varpath),stat=sig(disk),complete=b'COMPLETE 'in read(serial)))
        print(status,read(serial)[-490:],flush=True)
        ok(rc==0 and b'COMPLETE 'in read(serial),'incomplete')
if __name__=='__main__':trial(*sys.argv[1:])
