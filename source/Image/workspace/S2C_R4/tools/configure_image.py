"""Product-specific offline registry, user setup, and removal rules for S2C R4.

Only private hive handles from offreg.dll are used. There is no host registry import or
mounted operating system. The caller supplies the read-only image extractions.
"""
import re,json,xml.etree.ElementTree as ET
from pathlib import Path
from offline_hive import Hive
NS='urn:schemas-microsoft-com:unattend'
WC='http://schemas.microsoft.com/WMIConfig/2002/State'
ET.register_namespace('',NS)
ET.register_namespace('wcm',WC)
def tag(s):
    return '{'+NS+'}'+s
def check(cond,what):
    if not cond: raise RuntimeError(what)
def blank(parent,*keys):
    for key in keys:
        for child in parent.findall(tag(key)):parent.remove(child)
def answer(source,dest,version):
    tree=ET.parse(source)
    root=tree.getroot()
    oobe=special=False
    for settings in root.findall(tag('settings')):
        for component in settings.findall(tag('component')):
            name=component.get('name')
            if name=='Microsoft-Windows-Setup':
                # Leave disk, edition licensing and product key choices to Windows Setup.
                blank(component,'RunSynchronous','DiskConfiguration','UserData')
                for image in component.iter(tag('OSImage')):
                    blank(image,'InstallTo','InstallToAvailablePartition')
                    ui=image.find(tag('WillShowUI'))
                    if ui is not None:ui.text='Always'
            if settings.get('pass')=='specialize' and name=='Microsoft-Windows-Deployment':
                blank(component,'RunSynchronous')
                run=ET.SubElement(component,tag('RunSynchronous'))
                one=ET.SubElement(run,tag('RunSynchronousCommand'),{f'{{{WC}}}action':'add'})
                ET.SubElement(one,tag('Order')).text='1'
                ET.SubElement(one,tag('Description')).text='Initialize S2C client defaults'
                ET.SubElement(one,tag('Path')).text=rf'cmd.exe /d /c %WINDIR%\System32\s2c-{version}-specialize.cmd'
                special=True
            if settings.get('pass')=='oobeSystem' and name=='Microsoft-Windows-Shell-Setup':
                blank(component,'AutoLogon','UserAccounts','OOBE','FirstLogonCommands')
                initial=ET.SubElement(component,tag('OOBE'))
                for item in ('HideOEMRegistrationScreen','HideOnlineAccountScreens','HideWirelessSetupInOOBE'):
                    ET.SubElement(initial,tag(item)).text='true'
                ET.SubElement(initial,tag('ProtectYourPC')).text='3'
                oobe=True
    check(oobe and special,'missing OOBE or specialize section')
    ET.indent(tree,space='  ')
    tree.write(dest,encoding='utf-8',xml_declaration=True)
    validate_answer(dest)
def validate_answer(path):
    tree=ET.parse(path)
    for name in ('Disk','WillWipeDisk','DiskID','InstallTo','InstallToAvailablePartition',
            'AutoLogon','UserAccounts','AdministratorPassword','ProductKey','AcceptEula','SkipUserOOBE','SkipMachineOOBE'):
        check(not list(tree.iter(tag(name))),f'unsafe or private value in {path.name}: {name}')
    for elem in tree.iter(tag('Path')):
        check(re.fullmatch(r'cmd\.exe /d /c %WINDIR%\\System32\\s2c-(26100|29716)-specialize\.cmd',elem.text or ''),'unexpected setup task')
def script(dest,body):
    dest.write_bytes(body.rstrip().replace('\r\n','\n').replace('\n','\r\n').encode('ascii')+b'\r\n')
def setup_scripts(dest,inputs,version):
    """Return staged files relative to System32. No elevated logon task is created."""
    spec=['@echo off','setlocal EnableExtensions',r'set "sys=%SystemRoot%\System32"',
          r'set "log=%SystemRoot%\Panther\S2C-Provision.log"',
          r'echo S2C client initialization %date% %time% >"%log%"']
    if version=='26100':
        spec.extend([r'"%sys%\s2c-provision.exe" --specialize >>"%log%" 2>&1',
            'if errorlevel 1 exit /b 51',
            r'if not exist "%ProgramData%\S2C\FeatureVault\ledger.json" exit /b 52',
            r'"%sys%\icacls.exe" "%ProgramData%\S2C" /inheritance:r /grant:r "*S-1-5-18:(OI)(CI)(F)" "*S-1-5-32-544:(OI)(CI)(F)" "*S-1-5-32-545:(OI)(CI)(RX)" >>"%log%" 2>&1',
            'if errorlevel 1 exit /b 53',
            r'"%sys%\icacls.exe" "%ProgramData%\S2C\FeatureVault" /T >>"%log%" 2>&1',
            'if errorlevel 1 exit /b 54'])
    spec.extend([r'echo S2C client initialization complete >>"%log%"','exit /b 0'])
    script(dest/f's2c-{version}-specialize.cmd','\n'.join(spec))
    legacy='26100' if version=='26100' else 'schemeb'
    # Only one-time HKCU setup. Default profile holds visual and taskbar defaults.
    user_name=f's2c-{legacy}-userinit.cmd'
    text=(inputs/user_name).read_text('utf-8-sig',errors='strict')
    keep=[]
    for line in text.splitlines():
        if 'TaskbarAl' in line or 'TaskbarGlomLevel' in line or 'UserPreferencesMask' in line:continue
        if 'NoWindowsUpdate' in line or 'NoInstalledUpdates' in line:continue
        if 'UnsupportedHardwareNotificationCache' in line or 'Themes\\Personalize' in line:continue
        keep.append(line)
    script(dest/user_name,'\n'.join(keep))
    # Keep a compatible entry for pre-existing HKCU startup references, with no service, certificate,
    # automatic elevation or automatic update-policy changes.
    script(dest/f's2c-{legacy}-firstlogon.cmd','@echo off\nexit /b 0')
    active=(inputs/'s2c-activesetup.cmd').read_text('utf8')
    active='\n'.join(x for x in active.splitlines() if not re.search(r'TaskbarAl|TaskbarGlomLevel|Themes\\Personalize|NoWindowsUpdate|NoInstalledUpdates',x,re.I))
    script(dest/'s2c-activesetup.cmd',active)

def excluded_files(version,paths):
    if version!='26100':return []
    # Only frontends. defrag.exe, defragsvc, the recovery API, event log, common
    # libraries, WMI providers and ODBC drivers stay regardless of display name.
    entry=['dfrgui','Disk Cleanup','Event Viewer','iSCSI Initiator','Memory Diagnostics Tool',
           'ODBC Data Sources (32-bit)','ODBC Data Sources (64-bit)','RecoveryDrive']
    names={('/ProgramData/Microsoft/Windows/Start Menu/Programs/Administrative Tools/'+n+'.lnk').lower() for n in entry}
    names.add('/users/default/appdata/local/microsoft/windows/winx/group3/07 - event viewer.lnk')
    tool=re.compile(r'^/windows/(system32|syswow64|systemresources)/(?:[a-z]{2}-[a-z]{2}/)?(?:(?:cleanmgr|dfrgui|eventvwr|iscsicpl|mdsched|odbcad32|recoverydrive)\.exe(?:\.mui|\.mun)?|eventvwr\.msc)$')
    payload=re.compile(r'^/programdata/s2c/featurevault/(?:cache|packages|transactions|vault\.lock)(?:/.*)?$')
    return sorted(p for p in paths if p.lower() in names or tool.match(p.lower()) or payload.match(p.lower()))
def configure_hives(version,inputs,stage):
    records={}
    system_dir=inputs/'Windows/System32/config'
    with Hive(system_dir/'SYSTEM') as sys:
        cs='ControlSet%03d'%sys.get('Select','Default',1)
        sk=cs+'\\Services\\'
        sensor=sk+'SensorService'
        triggers=sys.children(sensor+'\\TriggerInfo')
        check(len(triggers)>=1 and sys.get(sensor,'Start') in (3,4),'missing sensor service or triggers')
        # Leave trigger configuration, dependencies and executable unchanged.
        sys.set(sensor,'Start',3)
        check(sys.children(sensor+'\\TriggerInfo')==triggers,'sensor triggers changed')
        for name in ('wuauserv','UsoSvc','WaaSMedicSvc','VSS','swprv'):
            path=sk+name
            if sys.get(path,'Start')==4:sys.set(path,'Start',3)
        for name in ('EventLog','defragsvc','AppXSvc','BITS','CryptSvc','ClipSVC'):
            check(sys.get(sk+name,'Start') in (2,3),name+' unavailable')
        # Keep OS-managed paging on both SKUs.
        paging=cs+r'\Control\Session Manager\Memory Management'
        records['pagefile_before']=sys.get(paging,'PagingFiles')
        if not records['pagefile_before']:
            sys.set(paging,'PagingFiles',r'?:\pagefile.sys',kind=7)
        records['SYSTEM']=sys.export(stage/'SYSTEM')
    with Hive(system_dir/'SOFTWARE') as soft:
        ver=r'Microsoft\Windows NT\CurrentVersion'
        target={'26100':1,'29716':1001}[version]
        check(soft.get(ver,'CurrentBuildNumber')==version and soft.get(ver,'UBR')==target and
            soft.get(ver,'EditionID')=='IoTEnterprise' and soft.get(ver,'InstallationType')=='Client','mismatched image')
        pol=r'Microsoft\Windows\CurrentVersion\Policies\System'
        for key,value in dict(EnableLUA=1,FilterAdministratorToken=1,ConsentPromptBehaviorAdmin=5,PromptOnSecureDesktop=1).items():
            check(soft.get(pol,key)==value,'unexpected UAC policy: '+key)
        logon=ver+'\\Winlogon'
        check(soft.get(logon,'Shell').lower()=='explorer.exe','shell not configured')
        check(soft.get(logon,'AutoAdminLogon') in (None,'0',0),'automatic logon configured')
        # Both legacy images also persisted unattended setup overrides in SOFTWARE.
        # Removing XML directives alone left a first-boot sign-in screen with no created user.
        oobe=r'Microsoft\Windows\CurrentVersion\OOBE'
        for value in ('SkipMachineOOBE','SkipUserOOBE','BypassNRO','HideLocalAccountScreen'):
            soft.remove(oobe,value)
        soft.remove(r'Policies\Microsoft\Windows\OOBE','DisablePrivacyExperience')
        if version=='26100':
            # The 26100.1 LiteWhite hint panel lacks labelResourceId. Restore
            # the stock local account path, leaving the signed OOBE files intact.
            soft.remove(r'Policies\Microsoft\Windows\System','NoLocalPasswordResetQuestions')
        for path in (r'Policies\Microsoft\Windows\WindowsUpdate',r'Policies\Microsoft\Windows\WindowsUpdate\AU'):
            for key in ('UseWUServer','WUServer','WUStatusServer','DoNotConnectToWindowsUpdateInternetLocations','DisableWindowsUpdateAccess'):
                soft.remove(path,key)
        if version=='26100':
            # Keep the browser policy separate. Override only the removed image's
            # blanket block for the WebView2 runtime registered at this product ID.
            edge=r'Policies\Microsoft\EdgeUpdate'
            product='Update{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
            if soft.get(edge,'UpdateDefault')==0 and soft.read(edge,product) is None:
                soft.set(edge,product,1,existing=False)
            cp=r'Microsoft\Windows\CurrentVersion\Explorer\ControlPanel\NameSpace'
            for key in ('{9FE63AFD-59CF-4419-9775-ABCC3849F861}','{A304259D-52B8-4526-8B1A-A1D6CECC8243}'):
                for prefix in ('','WOW6432Node\\'):
                    soft.remove_key(prefix+cp+'\\'+key)
        if soft.ops:records['SOFTWARE']=soft.export(stage/'SOFTWARE')
    with Hive(inputs/'Users/Default/NTUSER.DAT') as default:
        taskbar=r'Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
        default.set(taskbar,'TaskbarAl',1,existing=False)
        records['NTUSER.DAT']=default.export(stage/'NTUSER.DAT')
    return records
def stage_configuration(version,inputs,stage,media):
    stage.mkdir(exist_ok=False,parents=True)
    answer(media/'autounattend.xml',stage/'autounattend.xml',version)
    answer(inputs/'Windows/Panther/unattend.xml',stage/'unattend.xml',version)
    setup_scripts(stage,inputs/'Windows/System32',version)
    records=configure_hives(version,inputs,stage)
    (stage/'registry.json').write_text(json.dumps(records,indent=2,ensure_ascii=False),encoding='utf8')
    if version=='26100':
        (stage/'s2c-setup.once').write_bytes(b'S2C-R4 IoTEnterprise 26100 local shutdown')
    return records
