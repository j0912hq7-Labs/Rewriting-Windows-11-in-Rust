"""Private 29716 Programs and Features search tasks. Never modify the source PE or its resources."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from base8 import *
TASK='/Program Files/S2C/ProgramTasks.xml'
REGULAR='/Program Files/S2C/LICENSE-WinRust-MIT.txt'
URL='C:'+TASK.replace('/','\\')
GUID='{7B81BE6A-CE2B-4676-A29E-EB907A5126C5}'
ROOTS=[p+GUID for p in ['Classes\\CLSID\\','Classes\\Wow6432Node\\CLSID\\']]
VALUE='System.Software.TasksFileUrl'
MEDIA='/Windows/SystemResources/shell32.dll.mun'
MEDIA_PIN='c78b9649513001f05a2c1d4eed4e41f038b2cc5c7a60ed588d686780a24181a5'
XML_PIN='2628de1b3190f0e0cd56a43aa52d2a04bfd98c06c1c1dcbd22b018134ceb4cdd'
EXCLUDE={
 '{A7160DE5-E591-4D98-9BB0-0CAC99D5F2D5}':b'::{D450A8A1-9568-45C7-9C0E-B4F9FB4537BD}',
 '{29B87534-19A8-4A39-AA81-2148E7DE5894}':b'msdt.exe -id PCWDiagnostic'}
def project():
    data=extract(MEDIA,MEDIA_PIN)
    start=data.index(b'<applications xmlns=')
    end=data.index(b'</applications>',start)+len(b'</applications>')
    raw=data[start:end]
    ok(digest(raw)==XML_PIN,'29716 task table')
    tree=ET.fromstring(raw)
    ok(len(tree)==42,'table length')
    group,=[x for x in tree if x.get('id')==GUID]
    ok(len(group)==12 and group[-1].get('id')=='8','programs')
    start=raw.index(b'<application id="'+GUID.encode()+b'">')
    end=raw.index(b'</application>',start)+len(b'</application>')
    piece=raw[start:end]
    for guid,flag in EXCLUDE.items():
        exp=rb'<sh:task id="'+re.escape(guid.encode())+rb'".*?</sh:task>'
        task,=re.findall(exp,piece,flags=re.S)
        ok(flag in task and task.count(b'<sh:task ')==1 and piece.count(guid.encode())==2,'task '+guid)
        piece=piece.replace(task,b'')
        piece,count=re.subn(rb'<sh:task idref="'+re.escape(guid.encode())+rb'"\s*/>',b'',piece)
        ok(count==1 and guid.encode() not in piece,'reference')
    xml=b'<?xml version="1.0" encoding="utf-8"?>\r\n'+raw[:raw.index(b'>')+1]+b'\r\n'+piece+b'\r\n</applications>\r\n'
    selected,=ET.fromstring(xml)
    ok(selected.get('id')==GUID and len(selected)==10,'new task table')
    old={x.get('id'):ET.tostring(x).strip()for x in group[:-1]if x.get('id')not in EXCLUDE}
    new={x.get('id'):ET.tostring(x).strip()for x in selected[:-1]}
    ok(old==new and len(old)==9,'preserved tasks')
    kept=[i.get('idref') for i in group[-1] if i.get('idref')not in EXCLUDE]
    ok(kept==[i.get('idref')for i in selected[-1]] and set(kept)<=new.keys(),'category')
    ok(b'OptionalFeatures.exe'in xml and b'@shell32.dll,-24111'in xml and b'@shell32.dll,-24114'not in xml and b'msdt.exe'not in xml,'Windows Features')
    return xml,dict(source=MEDIA,original=MEDIA_PIN,schema=XML_PIN,path=TASK,registry=ROOTS,field=VALUE,url=URL,bytes=len(xml),sha256=digest(xml),removed=list(EXCLUDE),kept={k:digest(v)for k,v in new.items()},category8=kept,generator=h(Path(__file__)))
def main(label):
    d=variant(label)
    ok(d.is_dir()and d.resolve()==d,'image folder')
    data,receipt=project()
    write(d/'ProgramTasks.xml',data)
    print(receipt['sha256'],len(data),write(d/'programs.json',receipt))
if __name__=='__main__':main(*sys.argv[1:])
