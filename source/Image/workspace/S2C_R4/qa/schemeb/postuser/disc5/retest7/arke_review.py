"""Select Arke hotkey and menu lifecycle events from the sealed guest, retaining no typed strings."""
from pathlib import Path
import sys,json,hashlib,re
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE))
from settings import l,m,offline,need
def query(fetch):
    path=r'\Users\Administrator\AppData\Local\Arke\arke.log'
    raw=fetch(path,24*l.MIB)
    need(raw and len(raw)>5,'Arke log needed')
    out=[];skipped=0
    for n,line in enumerate(raw.decode('utf-8-sig',errors='replace').splitlines(),1):
        if not re.search(r's2c-start:|s2c-startup: user desktop ready|s2c-startup: no ordinary token|rejected=Foreground|input_verified|foreground_route|s2c-input:|s2c-gpu-probe:|s2c-fm-worker:|s2c-shell: --s2c-fm-worker|s2c-shell: pure-Win32|WinSpace|s2c-compat|s2c-restart|slow UI phase=start|start\.paint|s2c-shell: hotkey id=8 |OS administrator interactive owner verified=',line,re.I):continue
        if len(line)>850 or re.search(r'credential|password|username=|clipboard=|query=|content=|text=|command=|://',line,re.I):
            skipped+=1;continue
        out.append([n,line])
    program=fetch(r'\Windows\explorer.exe',64*l.MIB)
    need(len(program)==46208512 and l.sha(program)==l.EXE,'expected installed N7b explorer.exe')
    return dict(path=path,bytes=len(raw),sha256=l.sha(raw),installedExplorer=l.sha(program),lines=out,excluded=skipped,scope='Start, foreground, layout switch and file-worker events only. No typed command, screen caption or search content requested.')
def main(pin):
    run='uefi01';ev=l.folder(run);result=l.read(ev/'results.json',l.pin(pin));plan=l.read_plan(run)
    need(result['source']==plan['source'] and result['source']['mode']=='N7'and
         result['uuid']==plan['hardware']['uuid'] and result['source']['desktopPin']==l.DESK and result['source']['desktop']==l.EXE and
         result['boots'][-1]['shutdown']['data']['guest']is True and result['boots'][-1]['reason']=='guest-shutdown'and
         result['boots'][-1]['disk']==l.signature(Path(plan['hardware']['work'])/'blank.qcow2')and
         result['code']==0 and not result['operatorQuit'] and result['trace']==l.digest(ev/'trace.log'),'offline after normal shutdown only')
    doc=offline(run,query)
    doc.update(results=pin,reader=l.digest(HERE/'settings.py'))
    print(l.save(ev/'arke-hotkeys.json',doc),doc['query']['sha256'],len(doc['query']['lines']))
    for n,row in doc['query']['lines'][-24:]:print(n,row)
if __name__=='__main__':main(*sys.argv[1:])

