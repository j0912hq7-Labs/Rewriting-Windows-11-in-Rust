"""Read physical media without mounting or executing its payload."""
from pathlib import Path
import sys,subprocess as sp,hashlib,os,re
sys.path.insert(0,str(Path(__file__).resolve().parent.parent/'factory'))
from base8 import *
HERE=V/'legacy'
OLD=R.parent/'S2C_29716_IoTEnterprise_B1_Extreme'
V3=R.parent/'Win11_29716_S2C_v3_IoTEnterprise_0Strip_ExtremeOpt_MBWinSxS.iso'
pin='53cac5cd064419dd0902649789e40fc0fb2a354260664a51df7030c56a158a85'
seven=Path('D:/7z/7-Zip/7z.exe')
z=D/'legacy3';out=z/'original.wim'
def run(*a):
    return sp.check_output([str(q)for q in a],cwd=z,creationflags=sp.CREATE_NO_WINDOW).decode('mbcs',errors='replace').replace('\r','')
def main():
    ok(V3.resolve()==V3 and V3.stat().st_size==6234275840 and read(V3.with_suffix('.iso.sha256')).decode('utf8').split()[0].lower()==pin,'V3 media')
    ok(h(seven)=='dc0493429fe28136fcb177a0e77c9875cbb3b0bff5f2f8eeba4df302e98cef76' and h(seven.with_suffix('.dll'))=='5a29a81b8b4fe800a22ca8a499a102b0df5017e86fd46d92eaebfc4faae7d174','7z')
    if not z.exists():mkdir(z)
    listing=run(seven,'l','-slt',V3,r'sources\install.wim')
    size=int(re.search(r'(?mi)^Path = sources\\install\.wim\nFolder = -\nSize = (\d+)',listing).group(1))
    print(utc(),'legacy entry',size,flush=True)
    outcheck(out)
    with out.open('xb')as f:
        sp.run([seven,'x','-so',V3,r'sources\install.wim'],stdout=f,check=True,stderr=sp.PIPE,cwd=z,creationflags=sp.CREATE_NO_WINDOW)
        f.flush();os.fsync(f.fileno())
    ok(size==out.stat().st_size,'physical size')
    print(utc(),'checking ISO',flush=True)
    ok(h(V3)==pin,'original checksum')
    wimp=h(out)
    rows=run(tool(),'dir',out,1).splitlines()
    keyset=[x for x in rows if re.search(r'(?i)(\\Microsoft\.SecHealthUI|\\SecHealthUI\.exe|\\SecurityHealthSystray\.exe|\\SecurityHealthService\.exe|\\MicrosoftWindows.Client.CoreAI|\\Microsoft.AIFabric)',x)]
    meta=dict(iso=str(V3),image=str(out),bytes=out.stat().st_size,isoDigest=pin,digest=wimp,count=len(rows),matches=keyset,verification=h(OLD/'out/verification/verify_extreme_report.md'),when=utc())
    write(HERE/'v3.json',meta);print('legacy wim',wimp,len(rows),len(keyset))
    for k in ['SecHealthUI','SecurityHealthSystray.exe','SecurityHealthService.exe','CoreAI','AIFabric']:
        print(k,len([x for x in keyset if k.lower()in x.lower()]),[x for x in keyset if k.lower()in x.lower()][:1])
if __name__=='__main__':main()
