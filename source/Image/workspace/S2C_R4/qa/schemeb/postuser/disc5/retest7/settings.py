import os,sys,hashlib,re,json
from pathlib import Path
HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE))
from retest import l,m,need
def dependencies():
    pe=l.ROOT/'qa/power/pe'
    for n,h in [('closed.py','5ad576c54b7051adafae1fbe67a100829e6b110af2eeb7c20a3515e54f92db25'),
                ('ntfs_meter.py','a7ad59e557360725fdfdadc5d1ae5447e5997ec931c578cb1ac818b9561a580d')]:
        need(l.sha(l.blob(pe/n))==h,'NTFS parser '+n)
    sys.path.insert(0,str(pe))
    from closed import QCow2,partitions,NTFS,RangeStream,denied_writers
    return QCow2,partitions,NTFS,RangeStream,denied_writers
def offline(run,query):
    ev=l.folder(run);plan=l.read_plan(run);hw=plan['hardware']
    p=Path(hw['work'])/'blank.qcow2'
    need(Path.cwd()==l.ROOT and __debug__ and HERE==l.HERE and sys.flags.dont_write_bytecode and sys.flags.isolated,'isolated parser')
    need(not m.owners(hw['port'])and hw['port']==47631,'guest monitor still open')
    first=l.signature(p)
    need(first['ino']==plan['disk']['file']['ino'] and first['dev']==plan['disk']['file']['dev'] and
         plan['disk']['info']['virtual-size']==64*l.GIB,'detached disk identity')
    QCow2,partitions,NTFS,RangeStream,denied_writers=dependencies()
    def read_file(root,path,limit):
        cur=root.mft.get(5)
        for comp in path.strip('\\').split('\\'):
            need(cur.is_dir() and not cur.is_reparse_point() and comp not in ('','.','..'),'guest path components')
            hits=[v for v in cur.iterdir(ignore_dos=True)if v.attribute.file_name.casefold()==comp.casefold()]
            if not hits:return None
            one,=hits;cur=one.dereference()
        need(not cur.is_dir()and not cur.is_reparse_point()and 0<=cur.size()<=limit,'ordinary guest file')
        raw=cur.open().read(cur.size())if cur.size()else b''
        need(len(raw)==cur.size(),'guest file length')
        return raw
    with denied_writers(p)as f:
        need(not f.writable()and os.path.samestat(os.fstat(f.fileno()),p.stat()),'deny writers')
        disk=QCow2(f)
        need(disk.size==64*l.GIB and not disk.has_backing_file and not disk.has_data_file,'independent blank installation')
        stream=disk.open();guid,parts=partitions(stream,disk.size)
        data,=[q for q in parts if q['sectors']>100*l.MIB and q['type']=='ebd0a0a2-b9e5-4433-87c0-68b6b72699c7']
        fs=NTFS(RangeStream(stream,data['first']*512,data['sectors']*512))
        need(fs.cluster_size==4096 and fs.sector_size==512,'NTFS features')
        result=query(lambda path,limit:read_file(fs,path,limit))
        need(first==l.signature(p),'same file after read')
        return dict(utc=l.now(),disk=first,uuid=hw['uuid'],source=plan['source'],blank=l.digest(ev/'blank.json'),
                    serial=f'{fs.serial:016x}',guid=guid,parts=parts,partition=data['number'],script=l.digest(Path(__file__).resolve()),query=result)

import io,struct,operator,functools
def reg_library():
    pe=l.ROOT/'qa/power/pe'
    need(l.sha(l.blob(pe/'power_reg_reader.py'))=='46eb4590071f2af92c5afd962e73ba260d713bda49d5254853cb8ca098eb5e8a','REGF support')
    from power_reg_reader import enable
    need(enable()['wheel_sha256']=='e9d9c0cd53a780ded1507bfe2e80c86820b6f12d6f8d4f3839d5e0a96e3fe7bc','verified local REGF reader')
    from dissect.regf import RegistryHive
    from dissect.regf.exceptions import RegistryKeyNotFoundError
    return RegistryHive,RegistryKeyNotFoundError
def read_hive(fetch,path,parser):
    need(path in (r'\Windows\System32\config\SOFTWARE',r'\Users\Administrator\NTUSER.DAT'),'guest hive boundary')
    raw=fetch(path,512*l.MIB)
    need(raw and raw[:4]==b'regf'and len(raw)>=4096,'registry hive')
    primary,secondary=struct.unpack_from('<II',raw,4)
    checksum,=struct.unpack_from('<I',raw,508)
    calculated=functools.reduce(operator.xor,struct.unpack_from('<127I',raw))
    if calculated in (0,0xffffffff):calculated^=1
    hive=parser(io.BytesIO(raw))
    need(checksum==calculated and primary==secondary and not hive.in_transaction,'dirty hive '+path)
    return hive,dict(path=path,bytes=len(raw),sha256=l.sha(raw),primary=primary,secondary=secondary,checksum=checksum,calculated=calculated)
def query_hives(fetch):
    parser,none_exception=reg_library()
    soft,soft_info=read_hive(fetch,r'\Windows\System32\config\SOFTWARE',parser)
    user,user_info=read_hive(fetch,r'\Users\Administrator\NTUSER.DAT',parser)
    paths={'uac':r'Microsoft\Windows\CurrentVersion\Policies\System',
           'tray':r'Policies\Microsoft\Windows Defender Security Center\Systray',
           'login':r'Microsoft\Windows NT\CurrentVersion\Winlogon',
           'lastUser':r'Microsoft\Windows\CurrentVersion\Authentication\LogonUI',
           'profiles':r'Microsoft\Windows NT\CurrentVersion\ProfileList',
           'pinyin':r'Software\Microsoft\InputMethod\Settings\CHS',
           'suggestions':r'Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'}
    def get(hive,key):
        try:return hive.open(key)
        except none_exception:return None
    def val(key,name):
        if key is None:return None
        found=[v for v in key.values() if v.name.casefold()==name.casefold()]
        if not found:return None
        one,=found
        need(one.type in (1,2,4),'string or DWORD')
        value=one.value
        if one.type==4:
            need(len(one.data)==4 and int(value)==int.from_bytes(one.data,'little') and type(value) is not bool,'REG_DWORD')
            value=int(value)
        need(type(value)in (int,str),'scalar')
        return value
    selections={
     'uac':['EnableLUA'],
     'tray':['HideSystray'],
     'login':['AutoAdminLogon','DefaultUserName','AutoLogonCount','ForceAutoLogon'],
     'lastUser':['LastLoggedOnUserSID','LastLoggedOnSAMUser','LastLoggedOnDisplayName'],
     'pinyin':['Enable Cloud Candidate'],
     'suggestions':['ContentDeliveryAllowed','SoftLandingEnabled','SystemPaneSuggestionsEnabled','SubscribedContent-338388Enabled','SubscribedContent-338389Enabled','SubscribedContent-353694Enabled','SubscribedContent-353696Enabled','SubscribedContent-310093Enabled','SubscribedContent-338393Enabled','SilentInstalledAppsEnabled','OemPreInstalledAppsEnabled','PreInstalledAppsEnabled']}
    values={}
    for group,names in selections.items():
        key=get(user if group in ('pinyin','suggestions')else soft,paths[group])
        values[group]={n:val(key,n)for n in names}
    pkey=get(soft,paths['profiles'])
    need(pkey is not None,'profile list')
    profiles={}
    for entry in pkey.subkeys():
        if re.fullmatch(r'S-1-5-21-\d+-\d+-\d+-\d+',entry.name):
            profiles[entry.name]=val(entry,'ProfileImagePath')
    matching={sid:path for sid,path in profiles.items()if sid.endswith('-500')and path and path.strip('\x00').casefold().endswith(r'\users\administrator')}
    checks=dict(enableLuaZero=values['uac']['EnableLUA']==0,trayHidden=values['tray']['HideSystray']==1,
                pinyinCloudOff=values['pinyin']['Enable Cloud Candidate']==0,deliveryOff=values['suggestions']['ContentDeliveryAllowed']==0,
                autoLogon=str(values['login']['AutoAdminLogon']).strip('\x00')=='1',
                userIsAdministrator=str(values['login']['DefaultUserName']).strip('\x00').casefold()=='administrator',
                singleLocalProfile=len(profiles)==len(matching)==1,
                lastSidBoundToAdministrator=str(values['lastUser']['LastLoggedOnUserSID']).strip('\x00') in matching)
    return dict(hives=[soft_info,user_info],registryPaths=paths,selected=values,localProfileCount=len(profiles),administratorProfile=matching,
                checks=checks,scope='Selected settings from two private guest hives after shutdown. Last-login values, profile ownership and setup images require joint human review. No token elevation claim.')
def main(mode,*args):
    need(Path.cwd()==l.ROOT and HERE==l.HERE and __debug__ and sys.flags.dont_write_bytecode and sys.flags.isolated,'isolated reader')
    if mode=='test':
        need(not args,'no test inputs')
        dependencies();reg_library()
        print('local offline reader libraries verified, no disk opened')
        return
    need(mode in ('inspect','save')and len(args)==1,'inspect|save RESULTS_SHA')
    run='uefi01';ev=l.folder(run)
    result=l.read(ev/'results.json',l.pin(args[0]))
    need(result['source']['mode']=='N7'and result['source']['desktopPin']==l.DESK and result['source']['desktop']==l.EXE and result['source']['nativeReader']==l.SCRIPT
         and result['blank']==l.digest(ev/'blank.json')and result['trace']==l.digest(ev/'trace.log')and
         result['operatorQuit']is False and result['code']==0 and result['resets']>=2 and 'desktop'in result['marks'],'only stopped N7 desktop')
    plan=l.read_plan(run)
    need(plan['source']==result['source'] and plan['hardware']['uuid']==result['uuid'] and result['boots'][-1]['vars']==l.digest(Path(plan['hardware']['work'])/'vars.fd') and
         result['boots'][-1]['disk']==l.signature(Path(plan['hardware']['work'])/'blank.qcow2'),'post-shutdown disk identity')
    for n,boot in enumerate(result['boots'],1):
        need(boot['sequence']==n and boot['uuid']==result['uuid']and boot['exit']==0 and
             boot['shutdown']['data']['guest']is True and boot['shutdown']['data']['reason']==boot['reason']==
             ('guest-shutdown' if n==len(result['boots'])else'guest-reset'),'guest-directed boots only')
    doc=offline(run,query_hives);doc['results']=args[0];doc['boots']=len(result['boots'])
    print(json.dumps(doc['query'],ensure_ascii=False,indent=2))
    if mode=='save':print('evidence',l.save(ev/'offline-settings.json',doc))
if __name__=='__main__':main(*sys.argv[1:])

