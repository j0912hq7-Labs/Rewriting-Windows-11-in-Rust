"""Read WIM directory objects using libwim's public LZX codec and an independent consistency check.
Input images always stay read-only. Scope is a single standard non-solid x64 installation index.
Format notes: Microsoft Windows Imaging File Format white paper, wimlib v1.14.1 src/dentry.c.
"""
from pathlib import Path
import sys,ctypes as ct,struct,collections,hashlib,os,uuid
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'server'))
import lineage as ln
from base8 import *
ok(__debug__ and HERE==V/'rebuild'and sys.flags.isolated and sys.dont_write_bytecode,'repository')
SP=V/'server/stock8/p02'
STOCK=j(SP/'serviced.json','ca57bbb4c0f4ee078937c81f40bdf282d6302603d3f58fc12195a427a86d5136')
SV=V/'server'
SERVER=j(SV/'basis/server/verified.json','cc8ba7fa034efacf555acc277e6103b91eb83d86b28855bc3e9540efd42d3abb')
CV=j(SV/'basis/converted/verified.json','11391daf8c6d24b3e41507b6472d68303ff0ef79d8c46900fdaf259a69ab363f')
TARGET=D/'stock8/p02/provisioned.wim'
OEM=Path(SERVER['image'])
RAW=D/'legacy3/original.wim'
PINS={TARGET:(STOCK['sha256'],'823affb9b7715d69a3e17ca7f8655ab4f3f83658'),OEM:(SERVER['sha256'],'4bc1272699500e9cfab0d45eb8df7251bc6da67b'),RAW:(CV['sha256'],'f6943c8e8204bbc9fb53fdd1eb434f1cb4d31167')}
ok(STOCK['sha256']=='61278c4cead9308989b4440842bb7db5d00de5a07fb90e2b3cf7eaa549b2b4a6'and OEM.is_relative_to(R.parent/'29716s'),'source pins')
def get64(b,k):return struct.unpack_from('<Q',b,k)[0]
def get32(b,k):return struct.unpack_from('<I',b,k)[0]
def aligned(n):return (n+7)&~7
def resource(hdr,offset):
    s,o,n=struct.unpack_from('<QQQ',hdr,offset)
    return s&((1<<56)-1),o,n,s>>56
def decompress(data,total,block=32768):
    ok(1024**2<total<48*1024**2 and block==32768 and len(data)<total,'LZX scope')
    DLL=R.parent/'Toolkit_v12.4/Bin/x64/libwim-15.dll'
    ok(h(DLL)=='d45410402e79df165f4c3dfd2ba00826c6ac5955511e7e4b3eda55fc29a061cf','pinned x64 wimlib')
    api=ct.CDLL(str(real(DLL)),winmode=0x900)
    c=ct.c_void_p;t=ct.c_size_t
    api.wimlib_create_decompressor.argtypes=[ct.c_int,t,ct.POINTER(c)]
    api.wimlib_decompress.argtypes=[c,t,c,t,c]
    api.wimlib_free_decompressor.argtypes=[c];api.wimlib_free_decompressor.restype=None
    ptr=c()
    ok(api.wimlib_create_decompressor(2,block,ct.byref(ptr))==0 and ptr.value,'LZX codec')
    try:
        count=(total+block-1)//block
        offsets=[0,*struct.unpack_from('<'+str(count-1)+'I',data),len(data)-4*(count-1)]
        dst=ct.create_string_buffer(total)
        for i,(a,b)in enumerate(zip(offsets,offsets[1:])):
            size=min(total-i*block,block)
            ok(0<=a<b<=a+size and b<=offsets[-1],'chunks')
            part=data[4*(count-1)+a:4*(count-1)+b]
            start=ct.byref(dst,i*block)
            if b-a==size:ct.memmove(start,part,size)
            else:ok(api.wimlib_decompress(part,b-a,start,size,ptr)==0,'chunk '+str(i))
        return dst.raw
    finally:api.wimlib_free_decompressor(ptr)
def inspect_image(path,extra=None):
    pin=PINS.get(path,extra);ok(pin and len(pin)==2,'identity')
    with real(path).open('rb')as f:
        size=os.fstat(f.fileno()).st_size
        def fetch(off,n):
            ok(0< n <=64*2**20 and 0<=off and off+n<=size,'read bounds')
            f.seek(off);data=f.read(n);ok(len(data)==n,'short resource');return data
        b=fetch(0,208)
        ok(b[:8]==b'MSWIM\0\0\0'and struct.unpack_from('<IIII',b,8)==(208,0x10d00,0x40082,32768)and struct.unpack_from('<HHI',b,40)==(1,1,1)and get32(b,120)==0,'standard LZX image')
        length,loc,plain,flags=resource(b,48)
        ok(length==plain and not length%50 and flags==2,'lookup')
        index=fetch(loc,length)
        length,loc,plain,flags=resource(index,0)
        ok(flags==6 and struct.unpack_from('<HI',index,24)==(1,1),'metadata record')
        ok(not pin[1]or index[30:50].hex()==pin[1],'directory sha')
        raw=decompress(fetch(loc,length),plain)
        ok(hashlib.sha1(raw).digest()==index[30:50],'decompressed archive metadata')
        length,loc,plain,flags=resource(b,72);ok(length==plain and flags==2,'XML')
        xml=fetch(loc,plain)
    return raw,index,xml
class Directory:
    def __init__(self,raw):
        self.buf=raw
        self.table={};self.children={};self.identities=collections.defaultdict(list);self.order=[]
        length=get32(raw,0);count=get32(raw,4);off=8+8*count
        ok(1<=count<=45000 and off<length<=len(raw),'descriptors')
        self.acls=[]
        for i in range(count):
            n=get64(raw,8+i*8);ok(16<=n<=65536 and off+n<=length,'security descriptors')
            self.acls.append(raw[off:off+n]);off+=n
        ok(aligned(length)==aligned(off),'padded total')
        self.security=raw[:aligned(length)]
        self.walk(aligned(length),'',True)
    def walk(self,start,parent,root=False):
        ok(start>0 and start%8==0 and start<len(self.buf) and len(self.table)<200000,'offset')
        b=self.buf;offset=start;kids=[]
        while True:
            size=get64(b,offset)
            if not size:break
            ok(102<=size<=2**18,'record size')
            attr=get32(b,offset+8);acl=get32(b,offset+12);children=get64(b,offset+16)
            extra,short,long=struct.unpack_from('<HHH',b,offset+96)
            ok(long%2==short%2==0 and 102+long+short<=size and (acl<len(self.acls)or acl==0xffffffff),'fields')
            filename=b[offset+102:offset+102+long].decode('utf-16-le')
            ok((not filename)==root and filename not in ('.','..')and not any(c in filename for c in '/\\:\0'),'name')
            path='/' if root else (parent.rstrip('/')+'/'+filename.casefold())
            ok(path not in self.table and len(path)<2048,'duplicate '+path)
            end=offset+aligned(size)
            for _ in range(extra):
                other=get64(b,end);ok(38<=other<=2**18,'attached stream')
                end+=aligned(other)
            ok(end<=len(b) and (not children or attr&16),'extent')
            self.table[path]=b[offset:end];self.order.append(path);kids.append(path)
            if not (attr&0x410):
                group=get64(b,offset+88)
                if group:self.identities[group].append(path)
            if children:self.walk(children,path)
            elif attr&16:self.children[path]=[]
            offset=end
            if root:break
        if not root:self.children[parent]=kids
def main():
    for p in (OEM,RAW,TARGET):
        raw,index,xml=inspect_image(p)
        tree=Directory(raw)
        print(p.name,len(raw),len(tree.table),len(tree.acls),len(tree.identities),len(tree.children),len(xml),'links',sum(len(v)>1 for v in tree.identities.values()),flush=True)
if __name__=='__main__':main()
