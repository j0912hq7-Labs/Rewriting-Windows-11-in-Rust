"""Recompose only the r04 desktop, using the pinned nn8a builder and its existing offline cache."""
from pathlib import Path
import sys, json, importlib.util, hashlib, io, zipfile, difflib, os, shutil, time
HERE = Path(__file__).resolve().parent
V = HERE.parents[2]
R = Path('E:/s2c/S2C_R4')
P = R/'qa/schemeb/postuser'
assert __debug__ and sys.flags.isolated and sys.dont_write_bytecode and Path.cwd() == R == R.resolve()
assert V == P/'n8' and HERE == V/'sxs6/arke/native8' and not HERE.is_junction()
PIN = '9950b35ca173e352f463f629bc8f2beb610c3ceb60041786ef4633432d2a005e'
BASE = '8b795043f190459f2495763c55f88c296f9d0fcbd3e420c4b4bef742f5d64da3'
ROUTE = '4ff4ff6c193247119ce4fd86f665fd581470b9861c3b9c92d2d6971d73346077'
RECIPE = HERE.parent/'rebuild.py'
LOADER = V/'desktop/build4.py'
assert hashlib.sha256(RECIPE.read_bytes()).hexdigest() == '885f559ba45f89bfc1b578d895a40a58c8240ec0049007212ef23a27425228ce'
assert hashlib.sha256(LOADER.read_bytes()).hexdigest() == '9e8aa788905c3e77f9ee63ccb88e87fe8575bcfe1bd405823d9d53da2686f459'
spec = importlib.util.spec_from_file_location('native8_loader', LOADER)
source = importlib.util.module_from_spec(spec)
spec.loader.exec_module(source)
b = source.b
W = b.W
POOL = W/'feature6/menu08'
OUT = HERE/'menu08'
assert W == Path('C:/_s2c_clean_work/R4/nn8a') and POOL.resolve() == POOL and OUT.resolve() == OUT
SHELL = 'workspace-explorer/crates/app/src/s2c_shell'
NATIVE = SHELL+'/native_tools.rs'
def put(dest, data):
    assert dest.is_relative_to(OUT) and '..' not in dest.parts and dest.resolve() == dest
    assert dest.parent.is_dir()
    if not dest.exists():
        with dest.open('xb') as f:
            assert f.write(data) == len(data)
    assert dest.stat().st_nlink == 1 and dest.read_bytes() == data
def change(raw, edits):
    eol = '\r\n' if b'\r\n' in raw else '\n'
    code = raw.decode().replace('\r\n', '\n')
    assert code.replace('\n', eol).encode() == raw and '\r' not in code
    for first, last, text in edits:
        assert code.count(first) == 1, (first,code.count(first))
        start = code.index(first)
        end = code.index(last, start + len(first)) if last else start + len(first)
        assert 0 < end - start < 1300
        code = code[:start] + text + code[end:]
    return code.replace('\n', eol).encode()
def changes(raw):
    root = SHELL+'.rs'
    menu = SHELL+'/start_menu.rs'
    bar = SHELL+'/taskbar.rs'
    desk = SHELL+'/desktop.rs'
    control = SHELL+'/control_route.rs'
    assert NATIVE not in raw and b.digest(raw[desk]) == 'f8e7cbd3868c2a67c69d92fafcd5ece744ee6ecded8007026a2f64bebfe11e34'
    changed = {NATIVE:b.fixed(HERE/'native_tools.rs', ROUTE).read_bytes()}
    changed[root] = change(raw[root], [('pub mod start_menu;', None, 'mod native_tools;\npub mod start_menu;')])
    changed[menu] = change(raw[menu], [
        ('            optional_features: Path::new(', '            event_viewer:', r'''            optional_features: if super::native_tools::applies() {
                super::native_tools::features_present()
            } else {
                Path::new(&format!(r"{sys32}\OptionalFeatures.exe")).exists()
            },
'''),
        ('    // 5. Windows Features (prefers s2c-featctl.exe, else OptionalFeatures.exe)', '        places.push(MenuItem {', '''    // 5. Windows Features uses the same native target as the Win+X menu.
    if (caps.s2c_featctl || caps.optional_features)
        && let Some(exe) = super::native_tools::features(&caps)
    {
'''),
        ('            vector_icon: ArgusIcon::Blocks,\n            search_target: None,\n            action: ItemTarget::Exec {\n                file: exe.into(),', None, '''            vector_icon: ArgusIcon::Blocks,
            search_target: None,
            action: ItemTarget::Exec {
                file: exe,'''),
        ('    #[test]\n    fn inactive_search_never_displays_an_input_caret()',None,'''    #[test]
    fn native_feature_place_uses_one_system_program_and_never_a_stray_manager() {
        if !super::super::native_tools::applies() {
            return;
        }
        let lang = ShellLang::ZhHans;
        let title = l10n::tr_for(lang, "place.windows_features");
        let full = right_column_places_with_caps(lang, StartMenuCapabilities::full());
        let selected: Vec<_> = full.iter().filter(|p| p.title == title).collect();
        assert_eq!(selected.len(), 1);
        let system = super::super::session::system_directory().unwrap();
        assert_eq!(selected[0].action, ItemTarget::Exec {
            file: Path::new(&system).join("OptionalFeatures.exe").to_str().unwrap().to_owned(),
            params: String::new(),
        });
        let trimmed = right_column_places_with_caps(lang, StartMenuCapabilities::trimmed_no_bluetooth());
        assert!(trimmed.iter().all(|p| p.title != title));
    }

    #[test]
    fn inactive_search_never_displays_an_input_caret()'''),
        ('        // Save deterministic 144-DPI PNGs when output dirs exist on this workstation', '\n    }\n}', '''        // Keep preview round trips local to this test's private temporary directory.
        let preview = tempfile::tempdir().unwrap();
        for (name, frame) in [
            ("pinned.png", &png_pinned_dark),
            ("all.png", &png_all_zh_dark),
            ("power.png", &png_power_dark),
            ("trimmed.png", &png_trimmed_light),
        ] {
            let path = preview.path().join(name);
            std::fs::write(&path, frame).unwrap();
            assert_eq!(&std::fs::read(&path).unwrap(), frame);
        }'''),
    ])
    changed[bar] = change(raw[bar], [
        ('fn show_winx_menu(hwnd: HWND, previous: Option<Window>) {\n    cancel_chord(hwnd);',None,'''fn show_winx_menu(hwnd: HWND, previous: Option<Window>) {
    cancel_chord(hwnd);
    let show_features = !super::native_tools::applies()
        || start_menu::StartMenuCapabilities::detect_live().optional_features;'''),
        ('        AppendMenuW(menu, MF_STRING, 9, wide(l10n::tr("place.windows_features")).as_ptr());',None,'''        if show_features {
            AppendMenuW(menu, MF_STRING, 9, wide(l10n::tr("place.windows_features")).as_ptr());
        }'''),
        ('            if caps.s2c_featctl {','        }\n        10 => open_run_dialog','''            if let Some(file) = super::native_tools::features(&caps) {
                shell_launch(&file, "");
            }
'''),
        ('                HK_WIN_PAUSE => {',None,'''                HK_WIN_PAUSE if super::native_tools::applies() => {
                    super::control_route::Setting::About.open();
                }
                HK_WIN_PAUSE => {'''),
    ])
    changed[desk] = change(raw[desk], [
        ('        DesktopTarget::ThisPc => {\n            let has_cpl = system32("sysdm.cpl").is_file();',None,'''        DesktopTarget::ThisPc if super::native_tools::applies() => {
            super::control_route::Setting::About.open();
        }
        DesktopTarget::ThisPc => {
            let has_cpl = system32("sysdm.cpl").is_file();'''),
    ])
    changed[control] = change(raw[control], [
        ('        Ok(system) => destination(page, uses_rust_management(), Path::new(&system)),',None,'''        Ok(system) if page == Page::Settings(Setting::About) && super::native_tools::applies() => {
            super::native_tools::information(&system)
        }
        Ok(system) => destination(page, uses_rust_management(), Path::new(&system)),'''),
        ('    #[test]\n    fn managed_pages_require_an_exact_single_uri_for_the_rust_product()',None,'''    #[test]
    fn native_about_is_internal_only_and_does_not_redirect_other_uris() {
        if !super::super::native_tools::applies() {
            return;
        }
        let system = session::system_directory().unwrap();
        let info = Path::new(&system).join("msinfo32.exe");
        let expected = if info.is_file() {
            VirtualAction::Launch {
                app: info.to_str().unwrap().to_owned(),
                args: String::new(),
            }
        } else {
            VirtualAction::Blocked
        };
        assert_eq!(current(Page::Settings(Setting::About)), expected);
        assert_eq!(managed_settings("ms-settings:about"), None);
        assert_eq!(managed_settings("ms-settings:optionalfeatures"), None);
        for setting in [
            Setting::Home, Setting::Taskbar, Setting::Display, Setting::Network,
            Setting::Personalization, Setting::Bluetooth, Setting::Power,
        ] {
            assert_eq!(current(Page::Settings(setting)), VirtualAction::Launch {
                app: setting.uri().to_owned(),
                args: String::new(),
            });
        }
    }

    #[test]
    fn managed_pages_require_an_exact_single_uri_for_the_rust_product()'''),
    ])
    assert all(k == NATIVE or v != raw[k] for k,v in changed.items())
    return changed
def baseline():
    assert W.resolve() == W and (W/'src').resolve() == W/'src'
    inp = json.loads(b.fixed(V/'desktop/r04/inputs.json', PIN).read_bytes())
    b.fixed(W/'active.json',PIN)
    assert len(inp['files']) == 1571 and b.tree_id(inp['files']) == BASE == inp['tree']
    prev = b.S
    try:
        b.S = W/'src'
        assert b.read_tree() == inp['files']
    finally:
        b.S = prev
    return inp
def archive(items):
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED) as z:
        for k,data in sorted(items.items()):
            z.writestr(zipfile.ZipInfo(k,date_time=(2026,12,21,0,0,0)),data,compress_type=zipfile.ZIP_DEFLATED)
    blob=buf.getvalue()
    with zipfile.ZipFile(io.BytesIO(blob)) as z:
        assert len(z.namelist())==len(items) and all(z.read(k)==data for k,data in items.items())
    return blob
def project():
    inp=baseline()
    read={k:b.fixed(W/'src'/k,d).read_bytes() for k,d in inp['files'].items()}
    new=changes(read)
    files=read|new
    assert len(new)==6 and len(files)==1572
    assert all((POOL/'src'/k).is_relative_to(POOL/'src') and k==Path(k).as_posix() and '..'not in Path(k).parts and ':'not in k for k in files)
    hashes={k:b.digest(v)for k,v in files.items()}
    diff=[]
    for k,v in sorted(new.items()):
        diff.extend(difflib.unified_diff(read.get(k,b'').decode().splitlines(True),v.decode().splitlines(True),fromfile='a/'+k if k in read else '/dev/null',tofile='b/'+k))
    assert OUT.resolve()==OUT and POOL.resolve()==POOL
    OUT.mkdir(exist_ok=True)
    b.S=POOL/'src'
    for k,data in files.items():b.put(b.S/k,data)
    assert b.read_tree()==hashes
    b.TREE=b.tree_id(hashes)
    assert b.TREE!=BASE
    put(OUT/'changes.zip',archive(new))
    put(OUT/'diff.patch',''.join(diff).encode())
    proof=dict(label='menu08',locked=PIN,tree=b.TREE,files=hashes,base=BASE,recipe=b.sha(Path(__file__)),
        changed=sorted(new),delta=b.sha(OUT/'changes.zip'),diff=b.sha(OUT/'diff.patch'),rust=ROUTE,
        inputs={str(q):b.sha(q) for q in (LOADER,source.SCRIPT,RECIPE,W/'active.json',V/'desktop/r04/inputs.json')})
    put(OUT/'inputs.json',b.raw(proof))
    print('source',b.TREE,'receipt',b.sha(OUT/'inputs.json'),flush=True)
def main(action):
    assert action in ('check','release','test','both')
    project()
    if action=='check':return
    for q in ['imm/libimm32.a','seed.json','profile/local','profile/roam','target','tmp','home','artifacts','logs']:
        path=W/q
        assert path.resolve()==path and path.exists()
    # Keep any test-only profile output private to this source tree.
    original_env=b.env
    def local_env():
        env=original_env()
        profile=POOL/'profile'
        for key,sub in [('USERPROFILE',''),('HOME',''),('APPDATA','roam'),('LOCALAPPDATA','local')]:
            dest=profile/sub
            assert dest.resolve()==dest
            dest.mkdir(exist_ok=True,parents=True)
            env[key]=str(dest)
        return env
    b.env=local_env
    limit=b.job()
    for mode in {'release':['meta','release'],'test':['test'],'both':['meta','release','test']}[action]:
        previous=set((W/'logs').glob(mode+'-*.success.json'))
        b.run(mode,limit)
        now=set((W/'logs').glob(mode+'-*.success.json'))
        matches=[m for m in now-previous if json.loads(m.read_bytes())['source']==b.TREE]
        assert len(matches)==1
        p=matches[0]
        record=json.loads(p.read_bytes())
        assert record['script']==b.sha(source.SCRIPT) and record['rc']==0
        assert record['source']==b.TREE and b.sha(Path(record['log']))==record['logsha']
        assert record['environment']['ARKE_COMMIT']==b.TREE[:12] and record['environment']['S2C_WINDOWS_BUILD']=='29716'
        if mode=='release':
            q=W/'artifacts'/b.TREE/'explorer.exe'
            assert b.sha(q)==record['exe']==b.sha(W/'target/release/arke.exe')
            put(OUT/q.name,q.read_bytes())
            print('release',q.stat().st_size,b.sha(q),flush=True)
        if mode=='test':
            assert sum(int(n)for n,_,_ in record['results'])>=393
        put(OUT/(mode+'.json'),p.read_bytes())
        put(OUT/(mode+'.log'),Path(record['log']).read_bytes())
        assert baseline()['tree']==BASE and b.tree_id(b.read_tree())==b.TREE
        print('result',mode,b.sha(OUT/(mode+'.json')),flush=True)
if __name__=='__main__':main(*sys.argv[1:])
