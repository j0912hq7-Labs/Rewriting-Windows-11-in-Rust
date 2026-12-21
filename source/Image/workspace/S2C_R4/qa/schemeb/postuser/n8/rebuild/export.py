"""Generate a new, standalone WIM from the sealed pre-desktop stock and its validated name projection."""
import sys,shutil
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from meta import *
import pair
SEL='2cb77ec6fc21b95b0282713a18830223d1dc5042cdd1e93c1303153a8cb55b4f'
STAGE=HERE/'full'
DELTA=STAGE/'tree.wim'
ROOT=D/'relink01'
IMAGE=ROOT/'restored.wim'
def run(name,args):
    print(utc(),name,flush=True)
    proc=sp.run(args,cwd=STAGE,stdin=sp.DEVNULL,capture_output=True,creationflags=sp.CREATE_NO_WINDOW|sp.BELOW_NORMAL_PRIORITY_CLASS)
    log=write(STAGE/(name+'.log'),proc.stdout+b'\r\n----STDERR----\r\n'+proc.stderr)
    print(name,proc.returncode,proc.stdout[-144:],proc.stderr[-200:],log,flush=True)
    ok(not proc.returncode,name)
    return log
def main():
    stage=j(STAGE/'stage.json',SEL)
    ok(h(HERE/'pair.py')==stage['script']and stage['base']==STOCK['sha256'] and h(STAGE/'aliases.json')==stage['aliases'],'stage')
    ok(shutil.disk_usage(D).free>27*2**30,'storage')
    mkdir(ROOT);outcheck(IMAGE)
    with ExitStack() as stack:
        guard=ln.audit.prior.module(ln.audit.prior.GUARD)
        for p in (DELTA,TARGET,tool(),DLL):guard.handle(stack,real(p),False)
        ok(h(DELTA)==stage['projection']and h(TARGET)==stage['base'],'sources')
        export=run('export',[tool(),'export',DELTA,'1',IMAGE,'--ref='+str(TARGET),'--check','--threads=3'])
        guard.handle(stack,real(IMAGE),False)
        image=h(IMAGE)
        verify=run('verify',[tool(),'verify',IMAGE])
        details=run('details',[tool(),'info',IMAGE,'--header','--xml'])
        dism=Path(os.environ['SystemRoot'])/'System32/dism.exe'
        dismlog=STAGE/'dism.log';outcheck(dismlog)
        native=run('native',[real(dism),'/English','/Get-WimInfo','/WimFile:'+str(IMAGE),'/Index:1','/LogPath:'+str(dismlog)])
        ok(b'completed successfully' in read(STAGE/'native.log',native),'native reader')
        print(write(STAGE/'standalone.json',dict(utc=utc(),image=str(IMAGE),sha256=image,bytes=IMAGE.stat().st_size,source=SEL,export=export,integrity=verify,header=details,dism=native,log=h(dismlog),script=h(Path(__file__)))),flush=True)
if __name__=='__main__':main()
