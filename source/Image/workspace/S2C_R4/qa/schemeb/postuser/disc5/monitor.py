"""A QMP peer for one freshly launched local child and a chained, append-only frame journal."""
from pathlib import Path
import ctypes,socket,struct,json,time,os,re,zlib
import layout as l
from layout import need
def owners(port):
    need(port in l.PORTS.values(),'fixed QMP port')
    # Same GetExtendedTcpTable ownership check as n_direct/first.py, narrowed to our own endpoints.
    fn=ctypes.WinDLL('iphlpapi').GetExtendedTcpTable
    size=ctypes.c_ulong()
    need(fn(None,ctypes.byref(size),0,socket.AF_INET,5,0)==122,'TCP table sizing')
    for _ in range(5):
        need(4<=size.value<=32*l.MIB,'TCP table size')
        buf=ctypes.create_string_buffer(size.value)
        code=fn(buf,ctypes.byref(size),0,socket.AF_INET,5,0)
        if code==122:continue
        need(code==0,'TCP ownership unavailable')
        count=struct.unpack_from('<I',buf)[0]
        need(4+24*count<=len(buf),'TCP table length')
        result=set()
        for i in range(count):
            state,ip,loc,peer,_,pid=struct.unpack_from('<6I',buf,4+24*i)
            if state in (2,5)and socket.ntohs(loc&65535)==port:
                need(ip==0x0100007f and (state!=5 or peer==0x0100007f),'nonlocal endpoint')
                result.add(pid)
        return result
    raise ValueError('changing TCP table')
def available(port):
    need(not owners(port),'QMP port already in use')
    with socket.socket(socket.AF_INET,socket.SOCK_STREAM)as test:
        test.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
        test.bind(('127.0.0.1',port))
def check_pci(rows):
    values=[]
    def descend(devices):
        for dev in devices:
            n=dev['class_info']['class']
            need(type(n)is int and 0<=n<=0xffffff and (n>>8 if n<=65535 else n>>16)!=2,'unexpected network adapter')
            values.append(n)
            if 'pci_bridge'in dev:descend(dev['pci_bridge'].get('devices',[]))
    for row in rows:descend(row['devices'])
    need(values,'empty PCI table')
    return values
def check_media(plan,rows):
    h=plan['hardware'];d=Path(h['work']);iso=Path(plan['source']['isoPath'])
    want={d/'blank.qcow2':('hd0','qcow2',False),iso:('nncd','raw',True)}
    if h['mode']=='uefi':want.update({l.CODE:(None,'raw',True),d/'vars.fd':(None,'raw',False)})
    seen=set()
    for row in rows:
        ins=row.get('inserted')
        if not ins:continue
        entry=ins['image'];p=Path(ins['file'])
        need(p in want and p not in seen and Path(entry['filename'])==p,'unexpected or duplicate block path')
        slot,drv,ro=want[p]
        need((slot is None or row['device']==slot)and ins['drv']==entry['format']==drv and ins['ro']is ro,'block role mismatch')
        need(not ins.get('backing_file')and not ins.get('backing_file_depth') and
             not any(entry.get(k)for k in ('backing-filename','backing-image','full-backing-filename','data-file','encrypted')),'nested medium')
        if p==iso:
            need(row.get('removable')is True and row.get('tray_open')is False and
                 entry.get('virtual-size',plan['source']['isoSize'])==plan['source']['isoSize'],'mounted read-only ISO')
        if slot=='hd0':need(entry['virtual-size']==64*l.GIB,'64 GiB guest drive')
        seen.add(p)
    need(seen==set(want),'missing disk, optical drive or UEFI variables')
def png(data):
    need(data.startswith(b'\x89PNG\r\n\x1a\n')and 32<len(data)<=48*l.MIB,'PNG signature or size')
    n=8;chunks=[]
    while n<len(data):
        need(n+12<=len(data),'PNG header')
        count,kind=struct.unpack_from('>I4s',data,n)
        end=n+8+count
        need(end+4<=len(data)and zlib.crc32(data[n+4:end])==struct.unpack_from('>I',data,end)[0],'PNG chunk or CRC')
        chunks.append(kind);n=end+4
    need(chunks[0]==b'IHDR'and chunks[-1]==b'IEND'and b'IDAT'in chunks,'image chunks')
    width,height=struct.unpack_from('>II',data,16)
    need(0<width<=8192 and 0<height<=4320,'capture dimensions')
    return width,height
class Journal:
    def __init__(self,ev):
        self.path=l.new(ev/'trace.log')
        self.path.open('xb').close()
        self.start=time.monotonic()
        self.n=0;self.head=None
    def add(self,kind,**fields):
        row=dict(seq=self.n+1,utc=l.now(),elapsed=round(time.monotonic()-self.start,3),kind=kind,previous=self.head,data=fields)
        data=(json.dumps(row,sort_keys=True,separators=(',',':'),ensure_ascii=True)+'\n').encode('ascii')
        l.safe(self.path)
        with self.path.open('ab')as f:
            need(f.write(data)==len(data),'trace append')
            f.flush()
            if kind not in ('frame','qmp-event'):os.fsync(f.fileno())
        self.n+=1;self.head=l.sha(data)
        return self.head
class FramePending(ValueError):pass
class Link:
    def __init__(self,proc,plan,journal):
        self.proc=proc;self.plan=plan;self.log=journal;self.hw=plan['hardware']
        self.port=self.hw['port'];self.number=0;self.resets=0;self.final=False;self.bound=False
    def owner(self):
        need(self.proc.poll()is None and self.conn.getpeername()==('127.0.0.1',self.port)and owners(self.port)=={self.proc.pid},'own isolated QEMU child only')
    def read(self):
        line=self.pipe.readline(4*l.MIB)
        if not line:raise EOFError('monitor closed')
        need(len(line)<4*l.MIB,'oversize monitor response')
        return json.loads(line,object_pairs_hook=l.unique)
    def call(self,op,**opts):
        allowed=('qmp_capabilities','query-commands','query-block','query-pci','query-status','query-name','query-uuid',
                 'screendump','stop','cont','input-send-event','system_powerdown','quit')
        need(op in allowed and (self.bound or op in ('qmp_capabilities','query-name','query-uuid')),'command boundary')
        self.owner()
        self.number+=1
        item={'execute':op,'id':self.number}
        if opts:item['arguments']=opts
        self.conn.sendall((json.dumps(item)+'\r\n').encode('ascii'))
        while True:
            msg=self.read()
            if 'event'in msg:
                self.log.add('qmp-event',event=msg)
                if msg['event']=='RESET':self.resets+=1
                if msg['event']=='SHUTDOWN':self.final=True
                continue
            if op=='screendump'and msg.get('id')==self.number and 'error'in msg:
                raise FramePending('temporary display state '+str(msg['error'])[:160])
            need(msg.get('id')==self.number and 'return'in msg and 'error'not in msg,'QMP '+op+' '+str(msg.get('error',''))[:180])
            return msg['return']
    def open(self,stack):
        deadline=time.monotonic()+65
        while self.proc.poll()is None and time.monotonic()<deadline:
            if owners(self.port)=={self.proc.pid}:
                try:conn=socket.create_connection(('127.0.0.1',self.port),timeout=4)
                except OSError:pass
                else:break
            time.sleep(.15)
        else:raise RuntimeError('no private QMP endpoint, inspect stderr.log')
        self.conn=stack.enter_context(conn);self.conn.settimeout(25)
        self.pipe=stack.enter_context(conn.makefile('rb'))
        self.owner();self.version=self.read()['QMP']['version']
        self.call('qmp_capabilities');self.identity()
        commands={x['name']for x in self.call('query-commands')}
        need({'query-pci','query-block','screendump','stop','cont','input-send-event','system_powerdown','quit'}<=commands,'QMP capabilities')
        return self.attest('prelaunch')
    def identity(self):
        need(self.call('query-name')['name']==self.hw['guest'] and self.call('query-uuid')['UUID'].lower()==self.hw['uuid'],'wrong guest')
        self.bound=True
    def attest(self,expected=None):
        self.identity()
        blocks=self.call('query-block')
        check_media(self.plan,blocks)
        pci=check_pci(self.call('query-pci'))
        stat=self.call('query-status')
        if expected:need(stat['status']==expected,'expected '+expected)
        self.owner()
        return {'owner':self.proc.pid,'uuid':self.hw['uuid'],'status':stat,'blocks':blocks,'classes':pci,'version':self.version}
    def capture(self,path):
        l.new(path)
        self.call('screendump',filename=str(path),format='png')
        data=l.blob(path,48*l.MIB)
        width,height=png(data)
        return {'file':path.relative_to(l.ROOT).as_posix(),'sha256':l.sha(data),'bytes':len(data),'width':width,'height':height}

