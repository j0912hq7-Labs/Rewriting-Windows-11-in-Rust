"""The only high-compression export. The input must be the independently rebuilt and verified production image."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from compare8 import *
COMPARE='16c5ec31da77b8940aa392cc172b94f3664c8157c2b619b724b25cbbc591082c'
def reviewed(pin):
    before,root,top=config8('sv08')
    doc=j(root/'comparison.json',pin)
    ok(pin=='ac1cdec094d2bcfa7157784d71df484877b17ea6fb0805423a389a0c535fd1f4'and doc['release']=='d94b82a9e620d87a9506fc00a1cc29cc84dc4a7ba511cbcdd30193276685bb06','reviewed independent builds')
    ok(not doc['properties']and len(doc['onlyQA'])==len(doc['onlyRelease'])==14 and all(re.fullmatch(r'\\windows\\servicing\\sessions\\\d+_\d+(?:\.back)?\.xml',k)for k in doc['onlyQA']+doc['onlyRelease']),'DISM sessions')
    ok(len(doc['content'])==16 and all(k==r'\users\default\ntuser.dat'or k.startswith(('\\windows\\servicing\\sessions\\','\\windows\\system32\\wbem\\repository\\','\\windows\\system32\\config\\')) for k in doc['content']),'generated state only')
    ok(doc['script']==h(HOME/'compare8.py')==COMPARE and doc['qaDisk']==QAISO and doc['c1']==CASEL1 and doc['qa']==WQ,'provenance')
    w=root/'wim';x=j(w/'verified.json',doc['release'])
    ok(doc['releaseSha256']==x['imageSha256']!=doc['qaSha256'] and doc['paths']==125854 and len(doc['added'])==9 and len(doc['states'])==151,'release only')
    ok(doc['desktopPayloadsEqual']and doc['profileOperationsEqual']and not doc['linkMismatches'],'desktop correspondence')
    ok(x['label']=='sv08'and x['format']=='wim'and x['nativePanel']and x['aboutHidden']and x['previewExpiryUnchanged']and x['roleFiles']==1078 and x['verifier']==CHECK,'SV08')
    prior=j(before/'verified.json',x['pre'])
    ok(x['source']==ln.ORIG and x['directInput']==prior['sha256']and prior['program']==CAPTURE and x['servicing']==SERV,'production lineage')
    proof=j(w/'preservation.json',x['proof']);native=j(w/'native.json')
    ok(native['source']==doc['release'] and native['image']==x['imageSha256'] and native['metadata']['count']==1 and native['script']==MASTER,'native reader')
    ok(proof['filesAfter']==doc['paths']and proof['linksAfter']==doc['groups']and proof['rolePackages']==144 and proof['retainedAliases']==144 and proof['splitAliases']==18,'complete inventory')
    rb=j(w/'readback.json',x['readback'])
    ok(len(rb)==18 and rb[SHELL]['sha256']==ARKE8 and rb[ANSWER]['sha256']==x['pair']['internal'] and x['pair']==REF5['pair'],'checked files')
    return doc,x
def solid(pin):
    doc,x=reviewed(pin)
    _,root,top=config8('sv08')
    image=top/'wim/install.wim';d=root/'esd';dest=top/'esd';target=dest/'install.esd'
    ok(str(image)==x['image']and not d.exists()and not dest.exists()and shutil.disk_usage(top).free>15*1024**3,'fresh space')
    with ExitStack()as lock:
        guard.handle(lock,real(image),False)
        ok(h(image)==x['imageSha256'],'sealed WIM')
        mkdir(d);mkdir(dest);outcheck(target)
        args=['export',image,1,target,'--solid','--solid-compress=LZMS:100','--solid-chunk-size=64M','--recompress','--check','--threads=8']
        work8(d,'compression',args)
        guard.handle(lock,real(target),False)
        ok(target.stat().st_size<x['bytes']and h(image)==x['imageSha256'],'unaltered source, smaller copy')
        rec=dict(utc=utc(),label='sv08',sourceWim=doc['release'],source=x['imageSha256'],bytes=target.stat().st_size,image=str(target),sha256=h(target),script=h(Path(__file__)),comparison=pin,command=h(d/'compression.json'))
        print(utc(),'solid',write(d/'assembled.json',rec),rec['sha256'],rec['bytes'],flush=True)
if __name__=='__main__':solid(*sys.argv[1:])
