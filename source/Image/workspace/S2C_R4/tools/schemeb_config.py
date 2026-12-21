"""29716.1001 only. Edit fresh copies of two offline hives, never the workstation."""
from __future__ import annotations
from dataclasses import dataclass
from pathlib import Path

from native_pack import check_config
from offline_hive import Hive, digest
from pack import MEDIA_ROOT, check
from schemeb_extras import extra_settings

SOFTWARE = '/Windows/System32/config/SOFTWARE'
NTUSER = '/Users/Default/NTUSER.DAT'
SYSTEM = '/Windows/System32/config/SYSTEM'
VER = r'Microsoft\Windows NT\CurrentVersion'
CV = r'Microsoft\Windows\CurrentVersion'
POL = CV + r'\Policies'
WU = r'Policies\Microsoft\Windows\WindowsUpdate'
STORE = r'Policies\Microsoft\WindowsStore'
APPX = CV + r'\Appx\AppxAllUserStore'
USER = 'Software\\' + CV
REG_UI = POL + r'\Explorer'
CARD_POLICY = VER + r'\Containers\Policy'
CARD_PROFILE = '9B35C9B4-3E67-4D0C-A5C7-2C7C6D24A8F1'
CARD_KEY = CARD_POLICY + '\\D285CF5B-E55D-4A7A-AF84-5C675F95A38C\\' + CARD_PROFILE
CLSID = '{7E4B9A10-3C2D-4F58-9B1A-2D8E6F0C4A91}'
HOME = r'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}'
OPTIONS = r'CLSID\{6DFD7C5C-2451-11D3-A299-00C04F8EF6AF}\shell'
DEFAULT_DELEGATE = '{11dbb47c-a525-400b-9e80-a54615a090c0}'
FOLDER = r'Classes\Folder\shell\open\command'
APP_PATH = r'"%SystemRoot%\explorer.exe"'
FAMILIES = [
    ('Folder', ('open','explore','opennewwindow','opennewtab','opennewprocess')),
    ('Directory', ('open','explore','opennewwindow','opennewtab')),
    ('Drive', ('open','explore')), (HOME, ('open','OpenNewWindow'))]
# Present in the 29716.1001 SystemSettings.dll URI table, plus older deep links.
UPDATE_PAGES = (
    'windowsupdate','windowsupdate-action','windowsupdate-activehours','windowsupdate-anotheruser',
    'windowsupdate-history','windowsupdate-ipu','windowsupdate-optionalupdates','windowsupdate-options',
    'windowsupdate-restartoptions','windowsupdate-uninstallupdates','windowsupdate-seekerondemand',
    'windowsupdate-ux','windowsupdate-allowupdateservice','windowsinsider','windowsinsider-optin',
    'delivery-optimization','delivery-optimization-activity','delivery-optimization-advanced')
VISIBILITY = 'hide:' + ';'.join(UPDATE_PAGES)
NEEDED = ('home','optionalfeatures','appsfeatures','regionlanguage','regionlanguage-adddisplaylanguage',
          'regionlanguage-setdisplaylanguage','regionlanguage-languageoptions','powersleep','display',
          'personalization','troubleshoot','recovery','windowsdefender')
SERVICES = ('TrustedInstaller','wuauserv','UsoSvc','WaaSMedicSvc','DoSvc','BITS','InstallService',
            'LicenseManager','ClipSVC','CryptSvc','AppXSvc','AppReadiness','StateRepository','WSearch',
            'TextInputManagementService','TokenBroker','Schedule','EventLog')
UNTOUCHED = {
    WU: ('DisableWindowsUpdateAccess','DoNotConnectToWindowsUpdateInternetLocations',
         'SetDisableUXWUAccess','WUServer','WUStatusServer','DisableDualScan'),
    WU+r'\AU': ('NoAutoUpdate','UseWUServer','AUOptions'),
    STORE: ('DisableStoreApps','RemoveWindowsStore','AutoDownload','RequirePrivateStoreOnly'),
    r'Microsoft\Windows\CurrentVersion\Policies\Servicing': ('RepairContentServerSource','UseWindowsUpdate'),
    REG_UI: ('NoWindowsUpdate','NoControlPanel','NoAutoUpdate','DisallowRun'),
    POL+r'\Programs': ('NoWindowsFeatures','NoProgramsAndFeatures'),
    POL+r'\System': ('EnableLUA','ConsentPromptBehaviorAdmin','PromptOnSecureDesktop','FilterAdministratorToken'),
    VER+r'\Winlogon': ('Shell','Userinit','AutoAdminLogon'),
    FOLDER: ('','DelegateExecute'),
    r'Classes\PhotoViewer.FileAssoc.Tiff\shell\open\command': ('',),
    **{r'Classes\.'+suffix: ('','Content Type','PerceivedType') for suffix in
       ('txt','jpg','jpeg','png','bmp','tif','tiff')},
}


@dataclass(frozen=True)
class SystemApp:
    name: str
    suffix: str
    phase: int

    @property
    def family(self):
        return self.name + '_cw5n1h2txyewy'

    @property
    def full(self):
        return self.name + '_' + self.suffix + '_cw5n1h2txyewy'

    @property
    def tree(self):
        return '/Windows/SystemApps/' + self.family

    def keys(self):
        return (APPX+'\\Config\\'+self.family, APPX+'\\InboxApplications\\'+self.full)

    def values(self):
        return ({'type':4,'data':self.phase},
                {'type':1,'data':'X:'+self.tree.replace('/','\\')+r'\AppxManifest.xml'})


START = SystemApp('Microsoft.Windows.StartMenuExperienceHost','10.0.29716.1001_neutral_neutral',1031)
FILES = SystemApp('MicrosoftWindows.Client.FileExp','1000.26100.12.0_x64_',1063)
CBS = SystemApp('MicrosoftWindows.Client.CBS','1000.26100.492.0_x64_',1063)


def exists(h, key):
    with h.key(key, optional=True) as obj:
        return bool(obj)


def make_parents(h, key):
    """ORCreateKey expects the immediate parent to exist."""
    parts = key.split('\\')
    for i in range(1,len(parts)):
        parent = '\\'.join(parts[:i])
        if not exists(h, parent):
            with h.key(parent, create=True):
                pass


def protected(h):
    check_config(h,'explorer.exe')
    check(h.get(FOLDER, 'DelegateExecute','').lower() == DEFAULT_DELEGATE, 'native virtual folders changed')
    state = {path: {name:h.read(path,name) for name in names} for path,names in UNTOUCHED.items()}
    for app in (CBS,):
        check_app(h, app)
        for k,n in zip(app.keys(), ('SetupPhase','Path')):
            state[k] = {n:h.read(k,n)}
    return state


def check_app(h, app):
    for k,n,expected in zip(app.keys(), ('SetupPhase','Path'), app.values()):
        check(h.read(k,n) == expected and not h.children(k), 'unexpected inbox registration '+k)


def custom_shell(h):
    check(not exists(h, 'Classes\\CLSID\\'+CLSID) and not exists(h, 'Classes\\AppID\\'+CLSID),
          'existing application registration')
    for view in ('Classes', 'Classes\\WOW6432Node'):
        key = view + '\\CLSID\\' + CLSID
        for k,n,val,kind in ((key,'','Arke Folder Delegate',1), (key,'AppID',CLSID,1),
                             (key+r'\LocalServer32','', APP_PATH+' -Embedding',2)):
            check(h.read(k,n) is None,'duplicate class')
            h.set(k,n,val,kind,existing=False)
        for verb in ('open','runas'):
            k = '\\'.join((view,OPTIONS,verb,'command'))
            v = h.read(k,'')
            check(v and v['type']==2 and v['data'].lower() ==
                  r'%systemroot%\system32\rundll32.exe %systemroot%\system32\shell32.dll,options_rundll 0',
                  'unexpected folder options handler')
            h.set(k,'',APP_PATH+' --s2c-folder-options general',2)
    key = 'Classes\\AppID\\' + CLSID
    h.set(key, '', 'Arke Folder Delegate', existing=False)
    h.set(key, 'RunAs', 'Interactive User')


def configure_machine(h, remove):
    check(tuple(remove) in ((),(START,), (START,FILES)), 'no shared AppX deletions')
    before = protected(h)
    for app in (START,FILES):
        check_app(h, app)
    for app in remove:
        for key in app.keys():
            h.remove_key(key)
            check(not exists(h, key), 'pre-registration remained')
    custom_shell(h)
    check(h.read(REG_UI,'SettingsPageVisibility') is None, 'preserve preexisting page policy')
    check(len(UPDATE_PAGES) == len(set(UPDATE_PAGES)) and not set(NEEDED).intersection(UPDATE_PAGES),
          'visibility collision')
    # Build-specific UI only. No service, Store, network or servicing restrictions.
    # 7labtestnfapp b058 and b062 isolate the effect of the original component DLL.
    h.set(REG_UI, 'SettingsPageVisibility', VISIBILITY, existing=False)
    check(not exists(h, CARD_POLICY), 'cannot replace an existing container policy')
    make_parents(h, CARD_KEY)
    h.set(CARD_POLICY, 'Profile', '{'+CARD_PROFILE+'}', existing=False)
    h.set(CARD_KEY,'IsVisible',0,existing=False)
    check(extra_settings(h,change=True)==26,'open-with and signed local source')
    check(before == protected(h), 'baseline changed outside policy')
    return before


def user_protected(h):
    keep = {
        USER+r'\Policies\Programs': ['NoWindowsFeatures','NoProgramsAndFeatures'],
        USER+r'\Policies\Explorer': ['NoWindowsUpdate','NoControlPanel','NoAutoUpdate'],
        r'Software\Policies\Microsoft\WindowsStore': ['AutoDownload','RemoveWindowsStore','DisableStoreApps'],
        USER+r'\Run': ['Arke','Argus','S2C'],
    }
    return {k: {n:h.read(k,n) for n in names} for k,names in keep.items()}


def configure_user(h):
    before = user_protected(h)
    for path in (r'\Themes\Personalize',r'\Explorer\Advanced',r'\Policies\Programs'):
        make_parents(h,USER+path)
    for name in ('AppsUseLightTheme','SystemUsesLightTheme'):
        h.set(USER+r'\Themes\Personalize',name,0,existing=False)
    for name,value in (('TaskbarAl',0),('TaskbarGlomLevel',2),('MMTaskbarGlomLevel',2)):
        h.set(USER+r'\Explorer\Advanced',name,value,existing=False)
    h.set(USER+r'\Policies\Programs','NoInstalledUpdates',1,existing=False)
    # New profile only. Verify HKCU\Software\Classes again after user profile creation,
    # since UsrClass.dat may supersede these values on a given build.
    for family,verbs in FAMILIES:
        line = APP_PATH+(' --home' if family == HOME else ' "%1"')
        for v in verbs:
            k = '\\'.join((r'Software\Classes',family,'shell',v,'command'))
            check(h.read(k,'DelegateExecute') is None and h.read(k,'') is None,'user already has an association')
            make_parents(h,k)
            h.set(k,'',line,kind=2,existing=False)
            h.set(k,'DelegateExecute',CLSID)
    check(before == user_protected(h), 'unrelated user settings changed')
    return before


def verify_pair(machine, user, remove, untouched):
    with Hive(machine) as h:
        check(extra_settings(h,change=False)==26,'open-with and local source verification')
        check(protected(h) == untouched[SOFTWARE], 'unexpected system or servicing changes')
        check(h.read(REG_UI,'SettingsPageVisibility') == {'type':1,'data':VISIBILITY},'Settings visibility')
        check(h.read(CARD_POLICY,'Profile') == {'type':1,'data':'{'+CARD_PROFILE+'}'} and
              h.read(CARD_KEY,'IsVisible') == {'type':4,'data':0},'update status card')
        for app in (START,FILES,CBS):
            if app in remove:
                check(all(not exists(h,k) for k in app.keys()), 'registration unexpectedly restored')
            else:
                check_app(h,app)
        for view in ('Classes','Classes\\WOW6432Node'):
            key = view+'\\CLSID\\'+CLSID
            check(h.read(key+r'\LocalServer32','') == {'type':2,'data':APP_PATH+' -Embedding'}
                  and h.get(key,'AppID') == CLSID, 'COM registration')
            for verb in ('open','runas'):
                check(h.get('\\'.join((view,OPTIONS,verb,'command')),'') ==
                      APP_PATH+' --s2c-folder-options general','folder options')
        check(h.get('Classes\\AppID\\'+CLSID,'RunAs') == 'Interactive User', 'COM server context')
    with Hive(user) as u:
        check(untouched[NTUSER] == user_protected(u), 'unexpected profile changes')
        check(u.get(USER+r'\Policies\Programs','NoInstalledUpdates') == 1, 'updates CPL')
        for name in ('AppsUseLightTheme','SystemUsesLightTheme'):
            check(u.get(USER+r'\Themes\Personalize', name) == 0, 'dark theme')
        for name, val in (('TaskbarAl',0),('TaskbarGlomLevel',2),('MMTaskbarGlomLevel',2)):
            check(u.get(USER+r'\Explorer\Advanced',name) == val,'taskbar layout')
        for family,verbs in FAMILIES:
            for v in verbs:
                key = '\\'.join((r'Software\Classes',family,'shell',v,'command'))
                check(u.get(key,'DelegateExecute') == CLSID and u.get(key,'') ==
                      APP_PATH+(' --home' if family==HOME else ' "%1"'), 'user folder route')


def service_inventory(path):
    with Hive(path) as h:
        ctl = 'ControlSet%03d\\Services\\' % h.get('Select','Default')
        return {n:dict(start=h.get(ctl+n,'Start'), image=h.get(ctl+n,'ImagePath'),
                       trigger=h.children(ctl+n+r'\TriggerInfo')) for n in SERVICES}


def prepare_hives(untouched_tree: Path, tmp: Path, remove):
    check(untouched_tree.is_relative_to(MEDIA_ROOT) and tmp.is_relative_to(MEDIA_ROOT)
          and tmp == tmp.resolve() and untouched_tree == untouched_tree.resolve() and
          not tmp.exists() and untouched_tree.is_dir(), 'private staging required')
    tmp.mkdir()
    baseline = {}
    changes = {}
    paths = {}
    for rel, fn in ((SOFTWARE, lambda h: configure_machine(h,remove)), (NTUSER,configure_user)):
        src = untouched_tree/rel.lstrip('/')
        check(src.resolve() == src and src.is_file(), 'unexpected hive location')
        exported = tmp/(src.name+'.new')
        sha = digest(src)
        with Hive(src) as h:
            baseline[rel] = fn(h)
            changes[rel] = h.export(exported)
        check(digest(src)==sha==changes[rel]['original'] and digest(exported)!=sha, 'hive provenance')
        paths[rel] = exported
    verify_pair(paths[SOFTWARE],paths[NTUSER],remove,baseline)
    return paths,dict(baseline=baseline,changes=changes,services=service_inventory(
        untouched_tree/SYSTEM.lstrip('/')),hidden=list(UPDATE_PAGES),visible=list(NEEDED),
        removed=[a.full for a in remove], fully_verified_in_guest=False)
