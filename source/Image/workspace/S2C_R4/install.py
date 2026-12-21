"""Boot one verified R4 ISO on an isolated, newly created UEFI disk. Never pass through disks.
Developer QA uses an additional pair of QMP sockets restricted to localhost.
The portable launchers use a visible display, with no monitor and no inbound ports.
"""
import uuid
import argparse, datetime as dt, hashlib, json, os, re, shutil, socket, subprocess as sp, time
from pathlib import Path

ROOT=Path(__file__).resolve().parent
Q=Path(os.environ.get("QEMU_DIR",r"C:\Program Files\qemu"))
GUESTS=Path("C:/_s2c_clean_work/R4/guests")
FLAGS=sp.CREATE_NO_WINDOW | sp.BELOW_NORMAL_PRIORITY_CLASS

def qa_scratch(label):
    if not re.fullmatch('[1-9][a-z0-9]{1,28}',label):raise ValueError('invalid QA label')
    if re.fullmatch('[45789](?:ref|lab)[a-z0-9]+',label):
        return Path('D:/_s2c_r4_qa_20261218/guests')/label
    return GUESTS/label

def now():return dt.datetime.now(dt.timezone.utc).isoformat(timespec="milliseconds")
def sha(p):
    with p.open("rb") as src:return hashlib.file_digest(src,"sha256").hexdigest()
def check(b,msg):
    if not b:raise RuntimeError(msg)
def save(f,data):
    with f.open("x",encoding="utf8") as out:json.dump(data,out,ensure_ascii=False,indent=2)
def load(f):return json.loads(f.read_text(encoding="utf-8-sig"))
def append(f,**items):
    with f.open("a",encoding="utf8") as out:print(json.dumps(dict(time=now(),**items),ensure_ascii=False),file=out)

def installation_rtc(events):
    """Keep the UTC-to-local RTC correction made by OOBE across WHPX process restarts.

    A fresh VM starts with QEMU's UTC default. Replaying the small startup offsets from
    each restarted process would silently lose the prior correction. Only latch a
    stable quarter-hour correction made during installation, never change host time.
    """
    if not events.is_file():return 0
    last=None
    for line in events.read_text(encoding="utf8").splitlines():
        try:msg=json.loads(line)
        except json.JSONDecodeError:continue
        if not isinstance(msg,dict):continue
        event=msg.get("event",{})
        if not isinstance(event,dict) or event.get("event")!="RTC_CHANGE":continue
        offset=event.get("data",{}).get("offset")
        if not isinstance(offset,int):continue
        corrected=round(offset/900)*900
        if abs(corrected-offset)>5 or not (-12*3600<=corrected<=14*3600) or not corrected:
            last=None
            continue
        if last==corrected:return corrected
        last=corrected
    return 0

def protocol(conn,events):
    """Observe actual guest requests, never infer reboot from an unexpected process exit."""
    with conn,conn.makefile("rwb",buffering=0) as channel:
        hello=json.loads(channel.readline())
        check("QMP" in hello,"unexpected QEMU banner")
        channel.write(b'{"execute":"qmp_capabilities"}\n')
        for line in channel:
            msg=json.loads(line)
            if "event" in msg:
                append(events,event=msg)
                if msg["event"]=="SHUTDOWN":
                    return msg.get("data",{}).get("reason")
    return None

def vm_identity(value):
    """Assign each new blank machine its own persistent virtual hardware."""
    unique=uuid.UUID(value)
    check(unique.version==4 and str(unique)==value,'invalid VM identifier')
    serial=unique.hex.upper()
    return {'uuid':value,'system':'S2C-'+serial[:20],'disk':'R4'+serial[14:],
            'mac':'02:'+unique.bytes[-5:].hex(':')}

def machine_args(record):
    # Older test captures retain the exact default hardware they booted with.
    if 'hardware' not in record:
        return [],'',''
    h=record['hardware']
    check(h==vm_identity(h['uuid']),'inconsistent VM hardware')
    return (['-uuid',h['uuid'],'-smbios','type=1,serial='+h['system']],
            ',serial='+h['disk'],',mac='+h['mac'])

def launcher(args, *, on_first_start=None):
    # Developer QA can request a UTC+08:00 guest clock for a Chinese installation.
    # Never apply this option to the portable launcher or modify the host clock.
    china_time=getattr(args,'qa_utc8',False)
    check(not china_time or not args.portable,'fixed RTC is restricted to QA')
    if on_first_start is not None:
        check(not (args.portable or args.resume or args.no_iso),'DVD callback requires a new isolated disk')
    if args.portable:
        check(not args.name and not args.tag,"portable uses candidate.json next to launcher")
        dist=ROOT
        ident=load(dist/"candidate.json")
        tag=ident["tag"]
        check(re.fullmatch("[a-z0-9]{2,32}",tag),"bad candidate tag")
        label="Standalone-"+tag
        scratch=dist/"VM"
        out=dist/"VM-logs"
        resume=(scratch/"system.qcow2").is_file()
    else:
        check(args.tag and re.fullmatch("[a-z0-9]{2,32}",args.tag),"bad tag")
        check(args.name and re.fullmatch("[45789][a-z0-9]{1,28}",args.name),"reserved slot or bad name")
        slot=int(args.name[0]);name=args.name[1:]
        tag=args.tag
        dist=ROOT/"candidates"/tag
        if tag.startswith('r4ref'):
            check(re.fullmatch('[89]ref[a-z0-9]+',args.name),'client control guest ID')
            dist=qa_scratch(args.name).parents[1]/"controls"/tag
        ident=load(dist/"candidate.json")
        check(ident==load(ROOT/"evidence/media"/tag/"candidate.json"),"inconsistent records")
        label=args.name
        scratch=qa_scratch(label)
        out=ROOT/"evidence"/str(slot)/name
        resume=args.resume
        for port in [46420+slot,46520+slot]:
            with socket.socket() as s:
                s.bind(("127.0.0.1",port))
    check(ident["tag"]==tag and ident["version"] in ("26100","29716"),"bad media")
    iso=dist/Path(ident["iso"]).name
    check(iso.is_file() and iso.resolve().parent==dist.resolve() and not iso.is_symlink(),"invalid ISO path")
    check(not any("," in str(p) for p in (scratch,Q,iso)),"QEMU filename cannot contain a comma")
    code=Q/"share/edk2-x86_64-code.fd"
    blank=Q/"share/edk2-i386-vars.fd"
    emu=Q/"qemu-system-x86_64.exe"
    qimg=Q/"qemu-img.exe"
    check(all(p.is_file() for p in (code,blank,emu,qimg)),"missing QEMU executable or OVMF")
    disk=scratch/"system.qcow2"
    uefi=scratch/"vars.fd"
    manifest=scratch/"origin.json"
    check(not scratch.is_symlink() and scratch.resolve().parent==scratch.parent.resolve(),"unexpected scratch parent")
    if not resume:
        check(not scratch.exists() and not out.exists(),"use a new guest ID for a blank installation")
        check(shutil.disk_usage(scratch.anchor).free>13*1024**3,"insufficient disk space for a clean installation")
    else:
        check(manifest.exists() and disk.is_file() and uefi.is_file(),"incomplete guest, original data retained")
        check(all(p.resolve().parent==scratch.resolve() and not p.is_symlink() for p in (disk,uefi,manifest)),"unexpected link")
        check(load(manifest)["iso_sha256"]==ident["iso_sha256"] and load(manifest)["guest"]==label,"refusing to change test baseline")
    check(not args.no_iso or resume,"cold boot without installation media requires a prior installation")
    if not args.no_iso:
        print(now(),"checking",iso,flush=True)
        check(iso.stat().st_size==ident["iso_bytes"] and sha(iso)==ident["iso_sha256"],"ISO hash failed")
    if not resume:
        scratch.mkdir(parents=True,exist_ok=False)
        out.mkdir(parents=True,exist_ok=False)
        sp.run([qimg,"create","-q","-f","qcow2",disk,"64G"],check=True,creationflags=FLAGS)
        shutil.copyfile(blank,uefi)
    info=json.loads(sp.check_output([qimg,"info","--output=json",disk],creationflags=FLAGS))
    check(info["format"]=="qcow2" and info["virtual-size"]==64*1024**3 and not info.get("backing-filename"),"disk isn't standalone")
    if not resume:
        record=dict(utc=now(),guest=label,hardware=vm_identity(str(uuid.uuid4())),iso=str(iso),iso_sha256=ident["iso_sha256"],tag=tag,firmware_sha256=sha(code),
            vars_initial_sha256=sha(uefi),disk=info,qemu=sp.check_output([emu,"--version"],text=True,creationflags=FLAGS).splitlines()[0])
        if china_time:record["qa_rtc_seconds"]=8*3600
        save(manifest,record)
        save(out/"blank.json",record)
    check(load(manifest)["firmware_sha256"]==sha(code),"firmware changed")
    parent_rtc=0
    if not args.portable and resume and load(manifest).get('derived_from'):
        # A cold fault-test clone has no RTC_CHANGE installation events of its own.
        branch=load(manifest)
        parent=branch['derived_from']
        allowed = '[89]ref' if tag.startswith('r4ref') else '[4579]lab'
        check(re.fullmatch(allowed+'[a-z0-9]+',parent) and branch==load(out/'branch.json'),'unexpected QA parent')
        parent_dir=ROOT/'evidence'/parent[0]/parent[1:]
        check(load(parent_dir/'blank.json')['iso_sha256']==ident['iso_sha256'],'different source ISO')
        parent_rtc=installation_rtc(parent_dir/'qemu-events.jsonl')
    manifest_record=load(manifest)
    qa_rtc=manifest_record.get("qa_rtc_seconds",0) if not args.portable else 0
    check(qa_rtc in (0,28800),'invalid guest clock')
    if china_time:qa_rtc=8*3600
    hw,hd_serial,nic_mac=machine_args(manifest_record)
    cmd=[str(emu),"-name","S2C-R4-"+label,"-machine","q35",*hw]
    whpx=not args.portable and args.accel=="whpx"
    if whpx:cmd+=["-accel","whpx","-no-reboot"]
    else:cmd+=["-accel","tcg,thread=multi"]
    svm=getattr(args,'qa_svm',False)
    cpu="qemu64,+ssse3,+sse4.1,+sse4.2,+popcnt,+cx16,+lahf_lm,-svm"
    if svm:
        check(not args.portable and not whpx and args.offline and resume and
              (out/'branch.json').exists() and load(manifest).get('derived_from'),'isolated CPU comparison only')
        cpu="max,vendor=AuthenticAMD,family=23,model=1,+svm,+npt,+nx"
    ram=getattr(args,'qa_ram',4096)
    if ram!=4096:
        check(not args.portable and resume and tag.startswith('r4ref') and (out/'branch.json').exists(),'QA memory change only for control clones')
    cmd+=["-cpu",cpu,"-smp","4","-m",str(ram),"-vga","std"]
    if not args.portable:
        cmd+=["-display","none","-qmp",f"tcp:127.0.0.1:{46420+slot},server=on,wait=off"]
        cmd+=["-qmp",f"tcp:127.0.0.1:{46520+slot},server=on,wait=off"]
    cmd+=["-monitor","none","-serial","file:"+str(scratch/"serial.log"),"-audiodev",("dsound" if args.portable else "none")+",id=snd0",
          "-device","ich9-intel-hda","-device","hda-duplex,audiodev=snd0","-device","qemu-xhci,id=xhci","-device","usb-kbd,bus=xhci.0",
          "-device","usb-tablet,bus=xhci.0","-drive",f"if=pflash,format=raw,readonly=on,file={code}","-drive",f"if=pflash,format=raw,file={uefi}",
          "-drive",f"if=none,id=hd0,file={disk},format=qcow2,cache=writeback","-device","ide-hd,drive=hd0,bus=ide.0,bootindex=1"+hd_serial]
    if not args.no_iso:cmd+=["-drive",f"if=none,id=cd0,file={iso},format=raw,media=cdrom,readonly=on","-device","ide-cd,drive=cd0,bus=ide.1,bootindex=2"]
    if args.offline:cmd+=["-nic","none"]
    else:cmd+=["-netdev","user,id=net0","-device","e1000e,netdev=net0"+nic_mac]
    events=out/"qemu-events.jsonl"
    with (out/"qemu.log").open("a",encoding="utf8") as log:
        for attempt in range(16):
            args_vm=cmd.copy()
            offset=qa_rtc or ((installation_rtc(events) or parent_rtc) if whpx else 0)
            if offset:
                rtc=dt.datetime.now(dt.timezone.utc)+dt.timedelta(seconds=offset)
                args_vm+=["-rtc","base="+rtc.strftime("%Y-%m-%dT%H:%M:%S")+",clock=host"]
            elif args.portable:
                args_vm+=["-rtc","base=localtime,clock=host"]
            p=sp.Popen(args_vm,cwd=scratch,creationflags=FLAGS,stdin=sp.DEVNULL,stdout=log,stderr=log)
            rec=dict(utc=now(),pid=p.pid,tag=tag,iso_sha256=ident["iso_sha256"],args=args_vm,rtc_correction_seconds=offset,resume=resume or attempt>0)
            save(out/f"boot_{p.pid}_{time.time_ns()}.json",rec)
            print(now(),"PID",p.pid, "tag",tag,"guest",label,flush=True)
            if not attempt and on_first_start is not None:
                on_first_start(manifest_record)
            reason=None
            if not args.portable:
                for i in range(150):
                    if p.poll() is not None:break
                    try:
                        conn=socket.create_connection(("127.0.0.1",46520+slot),timeout=.45)
                    except OSError:
                        time.sleep(.1)
                        continue
                    conn.settimeout(None)
                    try:reason=protocol(conn,events)
                    except OSError as e:append(events,error=str(e))
                    break
            codeval=p.wait()
            append(events,pid=p.pid,returncode=codeval,reason=reason)
            print(now(),"guest ended",codeval,reason,flush=True)
            if codeval!=0 or reason!="guest-reset":return codeval
        raise RuntimeError("too many guest resets")
if __name__=="__main__":
    ap=argparse.ArgumentParser()
    ap.add_argument("name",nargs="?");ap.add_argument("tag",nargs="?")
    ap.add_argument("--portable",action="store_true")
    ap.add_argument("--resume",action="store_true")
    ap.add_argument("--no-iso",action="store_true")
    ap.add_argument("--offline",action="store_true")
    ap.add_argument("--qa-utc8",action="store_true",help=argparse.SUPPRESS)
    ap.add_argument("--qa-svm",action="store_true",help=argparse.SUPPRESS)
    ap.add_argument("--qa-ram",type=int,choices=(4096,5120),default=4096,help=argparse.SUPPRESS)
    ap.add_argument("--accel",choices=["tcg","whpx"],default="tcg")
    raise SystemExit(launcher(ap.parse_args()))

