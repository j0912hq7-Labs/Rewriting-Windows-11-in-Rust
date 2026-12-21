"""Fresh C1 role-preserving Server conversion. Release servicing is performed once in a clean WinPE instance."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from hvlang8 import *
C1VER='c4a3c33a52679237c592c8420b9e2e14b3c46d0ce65e158361846191d58e9214'
C1RECEIPT=j(STUDY/'c1/verified.json',C1VER)
C1COLD=j(STUDY/'c1/copy.json',C1RECEIPT['origin'])
SELECTED=j(STUDY/'c1/focus.json',C1RECEIPT['focus'])
C1SUMMARY=j(STUDY/'run05/summary.json')
ok(h(HOME/'hvlang8.py')=='1d8e0686660f525ca98f21447ab8a34b30d7a229ac08d246a65b81e800702b40'and C1COLD['source']==SOURCE8 and C1COLD['name']=='run05'and C1COLD['observed']==C1SUMMARY['origin']and C1SUMMARY['healthy'],'C1 receipt')
ok(C1SUMMARY['before']==314 and C1SUMMARY['after']==152 and all(C1SUMMARY['selected'][n]=='Disabled'for n in ROLE+TOOLS+DEP+['HostGuardian']),'disabled OEM role set')
ok(not any(SELECTED['delta'][k] for k in ('missing','lostLinks','changed'))and len(SELECTED['proof']['files'])==1078 and SELECTED['proof']['packages']==144,'original Server role closure')
fresh='c4e9649b39d1696dd9f2e622ac42b910207823fcf6582527801f48d7b7a1466a'
basis=files8('fresh',fresh)
finalsource=j(STUDY/'profile-fresh/standalone.json',basis['basis'])
ok(finalsource['input']==C1VER and finalsource['metrics']['sha256']==C1RECEIPT['sha256']and finalsource['metrics']['serverStreams']==61740 and finalsource['metrics']['profileStreams']==2543,'new C1 and distinct stock component data only')
ok(finalsource['metadata']=='90a4987d33237b3c424bc5fb54dec72ba22542ac'and finalsource['sha256']!=files8('pilot',pilot)['sha256'],'new export')
if __name__=='__main__':
    if sys.argv[1]=='read':finish8('run08',sys.argv[2],'hvfinal8.py',fresh,'test8')
    else:apply8('fresh',fresh,'run08','boot16','S2C-HV08-PROD-008',sys.argv[1:])
