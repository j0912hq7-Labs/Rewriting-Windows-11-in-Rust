//! An extension of the tests: registered in this process only, it notes what it is given.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Duration;

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, ERROR_CANCELLED};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoRegisterClassObject, CoRevokeClassObject, DVASPECT_CONTENT, FORMATETC,
    IClassFactory, IClassFactory_Impl, IDataObject, REGCLS_MULTIPLEUSE, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{CF_HDROP, ReleaseStgMedium};
use windows::Win32::System::Registry::HKEY;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    CMINVOKECOMMANDINFO, DragQueryFileW, HDROP, IContextMenu, IContextMenu_Impl, IShellExtInit,
    IShellExtInit_Impl, SHGetInstanceExplorer,
};
use windows::Win32::UI::WindowsAndMessaging::{HMENU, InsertMenuW, MF_BYPOSITION, MF_STRING};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, PSTR, Ref, w};

use super::*;

static CLASS: GUID = GUID::from_u128(0x7c1f0a52_33de_4f0b_9a51_2b7d1c0e8f19);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Given {
    files: Vec<PathBuf>,
    folder: bool,
    key: bool,
    flags: u32,
}

thread_local! {
    static GIVEN: RefCell<Vec<Given>> = const { RefCell::new(Vec::new()) };
}

/// The rows, by number: one that works, one that fails, one the user cancels, one that goes on.
const WORKS: u32 = 0;
const FAILS: u32 = 1;
const CANCELLED: u32 = 2;
const GOES_ON: u32 = 3;
const GOES_ON_FOR: Duration = Duration::from_millis(1200);
/// What the first row is called by programs.
const VERB: &str = "works";

#[windows::core::implement(IShellExtInit, IContextMenu)]
struct Noting;

fn files_of(items: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: a complete description of what is asked for.
    let mut medium = unsafe { items.GetData(&raw const format) }.unwrap();
    // SAFETY: a CF_HDROP comes as global memory.
    let drop = HDROP(unsafe { medium.u.hGlobal }.0);
    // SAFETY: a list of files, valid until the medium is released.
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    let files = (0..count)
        .map(|n| {
            let mut name = [0u16; 1024];
            // SAFETY: as above, with a buffer of its own.
            let len = unsafe { DragQueryFileW(drop, n, Some(&mut name)) } as usize;
            PathBuf::from(String::from_utf16(&name[..len]).unwrap())
        })
        .collect();
    // SAFETY: released once.
    unsafe { ReleaseStgMedium(&raw mut medium) };
    files
}

impl IShellExtInit_Impl for Noting_Impl {
    fn Initialize(
        &self,
        folder: *const ITEMIDLIST,
        items: Ref<IDataObject>,
        key: HKEY,
    ) -> windows::core::Result<()> {
        GIVEN.with(|given| {
            given.borrow_mut().push(Given {
                files: files_of(items.ok()?),
                folder: !folder.is_null(),
                key: !key.is_invalid(),
                flags: 0,
            });
            Ok(())
        })
    }
}

impl IContextMenu_Impl for Noting_Impl {
    fn QueryContextMenu(&self, menu: HMENU, at: u32, first: u32, _: u32, flags: u32) -> HRESULT {
        GIVEN.with(|given| given.borrow_mut().last_mut().unwrap().flags = flags);
        for (n, text) in [w!("&Works"), w!("Fails"), w!("Cancelled"), w!("Goes on")]
            .into_iter()
            .enumerate()
        {
            let n = n as u32;
            // SAFETY: the menu is the caller's; the text is static.
            unsafe {
                InsertMenuW(
                    menu,
                    at + n,
                    MF_BYPOSITION | MF_STRING,
                    (first + n) as usize,
                    text,
                )
            }
            .unwrap();
        }
        HRESULT(4)
    }

    fn InvokeCommand(&self, command: *const CMINVOKECOMMANDINFO) -> windows::core::Result<()> {
        // SAFETY: the caller's command, valid during the call.
        match unsafe { &*command }.lpVerb.0 as usize as u32 {
            WORKS => Ok(()),
            FAILS => Err(E_FAIL.into()),
            CANCELLED => Err(ERROR_CANCELLED.to_hresult().into()),
            GOES_ON => {
                // As `SHCreateThread` does it with `CTF_PROCESS_REF`.
                // SAFETY: a plain question.
                let held = unsafe { SHGetInstanceExplorer() }?.into_raw() as usize;
                std::thread::spawn(move || {
                    std::thread::sleep(GOES_ON_FOR);
                    // SAFETY: the reference from above, which may be let go of on any thread.
                    drop(unsafe { IUnknown::from_raw(held as *mut _) });
                });
                Ok(())
            }
            _ => Err(E_INVALIDARG.into()),
        }
    }

    fn GetCommandString(
        &self,
        row: usize,
        what: u32,
        _: *const u32,
        text: PSTR,
        room: u32,
    ) -> windows::core::Result<()> {
        let verb = VERB.encode_utf16();
        if row != WORKS as usize || what != GCS_VERBW || (room as usize) < VERB.len() {
            return Err(E_NOTIMPL.into());
        }
        // Without the zero at the end, as badly made ones do it.
        for (n, unit) in verb.enumerate() {
            // SAFETY: inside the caller's buffer, see above.
            unsafe { text.0.cast::<u16>().add(n).write(unit) };
        }
        Ok(())
    }
}

#[windows::core::implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        _: Ref<IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        let made: IUnknown = Noting.into();
        // SAFETY: COM's own pointers for this call.
        unsafe { made.query(iid, object) }.ok()
    }

    fn LockServer(&self, _: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Runs `work` on a thread of its own with OLE and the extension; gives what it was given, too.
fn with_the_extension<R: Send + 'static>(
    work: impl FnOnce(&Asked) -> R + Send + 'static,
) -> (R, Vec<Given>) {
    std::thread::spawn(move || {
        // SAFETY: the first OLE call of this thread, which ends with the test.
        assert!(unsafe { super::OleInitialize(null_mut()) } >= 0);
        let factory: IClassFactory = Factory.into();
        // SAFETY: the factory lives until it is revoked below, on this thread.
        let registered = unsafe {
            CoRegisterClassObject(
                &raw const CLASS,
                &factory,
                CLSCTX_INPROC_SERVER,
                REGCLS_MULTIPLEUSE,
            )
        }
        .unwrap();
        let asked = Asked {
            clsid: Some(format!("{{{CLASS:?}}}")),
            key: Some("*".to_owned()),
            extended: false,
        };
        let result = work(&asked);
        // SAFETY: what was registered above.
        unsafe { CoRevokeClassObject(registered) }.unwrap();
        (result, GIVEN.with(|given| given.borrow().clone()))
    })
    .join()
    .unwrap()
}

/// A folder of the test's own with these files in it, gone at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[&str]) -> Self {
        let dir = std::env::temp_dir().join(format!("s2c-ext-host-{name}-{}", std::process::id()));
        for file in files {
            let file = dir.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "x").unwrap();
        }
        Self(std::fs::canonicalize(&dir).map_or(dir, |long| {
            PathBuf::from(long.to_string_lossy().trim_start_matches(r"\\?\"))
        }))
    }

    fn paths(&self, files: &[&str]) -> Vec<PathBuf> {
        files.iter().map(|file| self.0.join(file)).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_extension_gets_every_selected_item() {
    let names = ["a b.txt", "二.txt", "c&d.txt"];
    let apart = ["one\\x.txt", "two\\y.txt"];
    let folder = Folder::new("all", &[&names[..], &apart[..]].concat());
    let (same, different) = (folder.paths(&names), folder.paths(&apart));
    let (rows, given) = with_the_extension({
        let (same, different) = (same.clone(), different.clone());
        move |asked| {
            [same, different].map(|paths| {
                let items = Items::open(&paths).unwrap();
                let clsid = asked.clsid.as_deref().unwrap();
                Extension::load(clsid, asked, &items).unwrap().read(clsid)
            })
        }
    });
    assert_eq!(given.len(), 2);
    assert_eq!(given[0].files, same, "all of one folder, in their order");
    assert_eq!(given[1].files, different, "from several folders, too");
    for given in &given {
        assert!(
            !given.folder,
            "the folder is only for its empty space (#1368)"
        );
        assert!(given.key, "the key it is registered under");
        assert_eq!(
            given.flags, CMF_EXPLORE,
            "never without a flag, as Explorer"
        );
    }
    // Both used to be lost here: the access key, and the verb that says what a row is for.
    let [WireNode::Item(first), WireNode::Item(second), _, _] = &rows[0][..] else {
        panic!("{rows:?}");
    };
    assert_eq!((&*first.label, &*first.verb), ("&Works", VERB));
    assert_eq!((&*second.label, &*second.verb), ("Fails", ""));
    assert_eq!(rows[1].len(), 4);
}

#[test]
fn a_command_gets_every_item_and_says_how_it_went() {
    let names = ["1.txt", "2.txt"];
    let folder = Folder::new("run", &names);
    let paths = folder.paths(&names);
    let (went, given) = with_the_extension({
        let paths = paths.clone();
        move |asked| {
            let gone = [paths[0].clone(), paths[0].with_file_name("gone.txt")];
            (
                [WORKS, FAILS, CANCELLED].map(|row| run_command(asked, row, &paths)),
                run_command(asked, WORKS, &gone),
                run_command(&Asked::default(), WORKS, &paths),
            )
        }
    });
    let ([works, fails, cancelled], gone, nobody) = went;
    assert_eq!(works, Ok(()));
    assert_eq!(
        fails,
        Err(Failed {
            step: RUN,
            code: E_FAIL.0
        })
    );
    assert_eq!(
        cancelled,
        Err(Failed {
            step: RUN,
            code: 0x8007_04C7_u32 as i32
        })
    );
    assert!(given.iter().all(|given| given.files == paths), "{given:?}");
    assert_eq!(given.len(), 3);
    // One item is gone: the command must not run for the others alone.
    assert_eq!(gone.unwrap_err().step, "items");
    assert_eq!(nobody.unwrap_err().step, "class");
}

#[test]
fn a_command_that_goes_on_keeps_the_process() {
    let _alone = stay::tests::ALONE.lock();
    let folder = Folder::new("on", &["1.txt"]);
    let paths = folder.paths(&["1.txt"]);
    let (took, _) = with_the_extension(move |asked| {
        stay::hold();
        let began = Instant::now();
        run_command(asked, GOES_ON, &paths).unwrap();
        let answered = began.elapsed();
        stay::while_it_goes_on(Duration::from_millis(200), Duration::ZERO);
        (answered, began.elapsed())
    });
    assert!(took.0 < GOES_ON_FOR, "it says how it went at once");
    assert!(took.1 >= GOES_ON_FOR, "{took:?}");
}

#[test]
fn what_the_caller_says_arrives() {
    let names = [
        r"C:\a b\二&%PATH%.txt",
        r"\\?\UNC\server\share\x",
        "line\nend.txt",
    ];
    let paths = names.map(PathBuf::from);
    assert_eq!(items::decode(&encoded(&paths)), paths);
    // A name that is no Unicode text: half of a pair.
    let odd: Vec<u8> = [0x41u16, 0xD800, 0x42, 0]
        .iter()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    assert_eq!(encoded(&items::decode(&odd)), odd);
    assert!(items::decode(&[]).is_empty());

    let args = |args: &[&str]| args.iter().map(|&arg| arg.to_owned()).collect::<Vec<_>>();
    assert_eq!(
        Asked::from_args(&args(&["x", "--clsid={A}", "--key=", "--extended"])),
        Asked {
            clsid: Some("{A}".into()),
            key: None,
            extended: true
        }
    );
    assert_eq!(
        Asked::from_args(&args(&["x", "--key=.zip"])).flags(),
        CMF_EXPLORE
    );
}
