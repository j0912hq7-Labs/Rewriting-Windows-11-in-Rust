"""Read only the two setup registry hives. Limit reports to links relevant to the bundled WebView2 updater."""
from pathlib import Path
import sys,hashlib,io,re
sys.path.insert(0,str(Path(__file__).resolve().parent))
from svplain4 import *
reader=R/'qa/power/pe'
ok(h(reader/'power_reg_reader.py')=='46eb4590071f2af92c5afd962e73ba260d713bda49d5254853cb8ca098eb5e8a','offline registry reader')
sys.path.insert(0,str(reader))
from power_reg_reader import enable
ok(enable()['wheel_sha256']=='e9d9c0cd53a780ded1507bfe2e80c86820b6f12d6f8d4f3839d5e0a96e3fe7bc','reader')
from dissect.regf import RegistryHive
P4=SV/'sv04/profile'
EARLY=j(P4/'verified.json','b7be86c159e98bca89c4ff9f507d9a821989622ab053b0676da5a6dddbff31aa')
def inputs(loc):
    blob=read(P4/Path(loc).name,EARLY['changes'][loc]['new'])
    return RegistryHive(io.BytesIO(blob))
def items(root):
    todo=[('',root.root())]
    while todo:
        k,b=todo.pop()
        ok(len(k)<10000,'name')
        vs=list(b.values())
        yield k,vs
        for z in b.subkeys():todo.append((k+'\\'+z.name if k else z.name,z))
def run():
    matches={}
    for which in (M,SYS,U):
        withhold={}
        for k,values in items(inputs(which)):
            hot=re.search('edge[ _-]?update|edge[ _-]?webview|WebView2 Runtime',k,re.I)
            for v in values:
                data=bytes(v.data)
                text=data.decode('utf-16le','ignore').rstrip('\x00')if int(v.type)in(1,2,7)else str(int.from_bytes(data,'little'))if int(v.type)==4 else ''
                if hot or re.search('edge[ _-]?update|edge[ _-]?webview|webview2 runtime',v.name+' '+text,re.I):
                    withhold.setdefault(k,{})[v.name]=text[:230]if len(text)<=450 else 'omitted'
            if hot and not values:withhold.setdefault(k,{})
        matches[which]=withhold
        print(which,len(withhold),flush=True)
    rec=dict(script=h(Path(__file__)),source=h(P4/'verified.json'),found=matches)
    f=SV/'mapping5.json'
    if not f.exists():write(f,rec)
    ok(j(f)==rec,'audit')
    print(h(f))
if __name__=='__main__':run()
