"""Read-only transport for offline conversions and hardware-isolated boot tests. No boot sector and no product installation payload."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvprofile8 import *
ROOTMEDIA=F/'n8/hv08'
TAG8={'pilot':'S2C-HV8-PILOT-29716-1','fresh':'S2C-HV8-FRESH-29716-1','rehearsal':'S2C-HV8-TRY-29716-1','test6':'S2C-HV8-TEST6-29716-1','c1':'S2C-HV8-C1-29716-1','test7':'S2C-HV8-TEST7-29716-1','test8':'S2C-HV8-TEST8-29716-1'}
ok(h(HOME/'hvprofile8.py')=='be9cb4689d98573bb51a8695a36031fc39bccbc606e46876c0ea50dd494d4e88','producer')
def media8(label,pin):
    mark=TAG8[label]
    if label in ('pilot','rehearsal','fresh'):
        d=STUDY/('profile-'+label);rec=j(d/'standalone.json',pin)
        src=MATERIAL/label
        ok(rec['program']==h(HOME/'hvprofile8.py')and rec['name']==label and rec['wim']==str(src/'ref/QA.WIM'),'new material')
        output=ROOTMEDIA/label
        if not output.exists():mkdir(output)
        iso=output/'input.iso'
    else:
        d=STUDY/label;rec=j(d/'verified.json',pin)
        src=D/'sxs6'/('hv08'+label)
        ok(rec['program']==h(HOME/'hvcapture8.py')and rec['image']==str(src/'ref/QA.WIM'),'cold copy')
        iso=src/'input.iso'
    reserve=5.8 if iso.is_relative_to(F)else 12
    space(iso.parent,reserve+5.5)
    w=src/'ref/QA.WIM';q=src/'ref/INDEX.ID'
    ok(re.fullmatch('[a-z0-9]{2,14}',label)and len(mark)<=30,'marker')
    with ExitStack()as held:
        token=acquire(held,w,rec['sha256'])
        if not q.exists():write(q,mark+'\r\n')
        ok(read(q)==(mark+'\r\n').encode('ascii')and set(real(src/'ref',True).iterdir())=={w,q},'only two files')
        marker=h(q);acquire(held,q,marker)
        md=ln.call('info',w,'--xml')
        if not (d/'metadata.xml').exists():write(d/'metadata.xml',md)
        xmlpin=h(d/'metadata.xml');ok(xmlpin==digest(md),'same image metadata')
        info,=ET.fromstring(md.decode('utf-16',errors='ignore').split('</WIM>')[0]+'</WIM>').findall('IMAGE')
        ok(info.get('INDEX')=='1'and info.findtext('WINDOWS/VERSION/BUILD')=='29716'and info.findtext('WINDOWS/VERSION/SPBUILD')=='1001' and info.findtext('WINDOWS/EDITIONID')==('ServerDatacenter'if label=='c1'else'IoTEnterprise'),'edition')
        acquire(held,pe.osc,'f85ea8e2b46b59b13ea3cf9b5a9489e092ecd51b2c3ea3ca28cd3ed5d0df3e76')
        outcheck(iso)
        cmd([pe.osc,'-m','-u2','-udfver102','-lS2CHV8',src/'ref',iso],d,'master')
        ok(0<iso.stat().st_size-w.stat().st_size<8388608 and token==sig(w)and marker==h(q),'media')
        data=dict(utc=utc(),origin=str(w),sha256=rec['sha256'],iso=str(iso),iso_sha256=h(iso),size=iso.stat().st_size,metadata=xmlpin,marker=marker,identity=mark,program=h(Path(__file__)),source=token,cmd=h(d/'master.json'),basis=pin,edition=info.findtext('WINDOWS/EDITIONID'),trial=True)
        print('SOURCE',write(d/'source.json',data),data['iso'],data['iso_sha256'],flush=True)
if __name__=='__main__':media8(*sys.argv[1:])
