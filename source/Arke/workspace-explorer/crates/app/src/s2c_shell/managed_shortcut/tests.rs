use super::super::package_link;
use super::*;

#[test]
fn accept_only_direct_lnk_leaf() {
    for name in [
        "",
        ".",
        "..",
        "Example.txt",
        "target.lnk:zone",
        "paste.lnk.",
        "item.lnk ",
        "con.LnK",
        "NUL.txt.lnk",
        "com¹.lnk",
        "lpt2 .lnk",
        "COM1.lnk",
        "a\0b.lnk",
        r"C:\Example.lnk",
        r".\Entry.lnk",
        "../Entry.lnk",
        "quote\".lnk",
    ] {
        assert!(!shortcut_leaf(name), "{name:?}");
    }
    for name in [
        "7-Zip File Manager.lnk",
        "计算器 (3).LNK",
        "일정.lnk",
        "company.lnk",
    ] {
        assert!(shortcut_leaf(name));
    }
}

#[test]
fn interrupted_scan_resets_confirmation_and_identities_are_separate() {
    let at = Instant::now();
    let empty = Pending::default();
    let mut first = Pending::default();
    assert!(!first.observe("a", &empty, at));
    let mut second = Pending::default();
    assert!(!second.observe("a", &first, at + Duration::from_secs(1)));
    assert!(!second.observe("b", &first, at + Duration::from_secs(3)));
    let mut third = Pending::default();
    assert!(third.observe("a", &second, at + GRACE));
    assert!(!third.observe("b", &second, at + GRACE));
    let mut restart = Pending::default();
    assert!(!restart.observe("a", &empty, at + GRACE + GRACE));
}

fn trial() -> (tempfile::TempDir, String, Vec<u8>) {
    // Only the QA replay supplies an explicit local fixture root. Never use
    // the actual profile Desktop, Programs or pinned shortcuts in these tests.
    let base =
        PathBuf::from(std::env::var_os("S2C_QA_NTFS_DIR").expect("isolated QA NTFS directory"));
    assert!(base.is_absolute() && base.is_dir());
    let tmp = tempfile::Builder::new()
        .prefix("arke-shortcut-")
        .tempdir_in(base)
        .unwrap();
    let bytes =
        fs::read(std::env::var_os("S2C_QA_PIN_BYTES").expect("inert captured bytes")).unwrap();
    assert_eq!(
        hash(&bytes),
        "fbba4cb33f5d30e81215cb1fe2464040148e03179bf50102963adafbe631aea7"
    );
    assert_eq!(
        package_link::decode(&bytes).as_deref(),
        Some(r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
    );
    // The QA runner can be elevated, which can change the default owner of
    // a new file. Take the real owner of a disposable file for this fixture.
    let sample = tempfile::NamedTempFile::new_in(tmp.path()).unwrap();
    let account = local_file::owner(sample.as_file()).unwrap();
    assert!(!account.is_empty());
    (tmp, account, bytes)
}

#[test]
#[ignore = "requires isolated local NTFS and captured QA link"]
fn exact_unmodified_object_archives_without_overwrite() {
    let (tmp, user, bytes) = trial();
    let guard = Directory::open(tmp.path()).unwrap();
    let original_id = guard.identity().unwrap();
    let path = tmp.path().join("sample.lnk");
    let copy = tmp.path().join("user copy.lnk");
    let saved = tmp.path().join("sample.lnk.saved");
    let stamp = local_file::create(&path, &bytes, &user).unwrap().unwrap();
    assert!(local_file::create(&path, b"other", &user).is_err());
    fs::copy(&path, &copy).unwrap();
    assert!(local_file::unchanged(&path, &user, &stamp));
    assert!(!local_file::unchanged(&copy, &user, &stamp));
    assert!(local_file::checked(&copy, &user, &stamp).is_err());
    assert!(local_file::checked(&path, "unknown", &stamp).is_err());
    fs::write(&saved, b"existing saved object").unwrap();
    {
        let fd = local_file::checked(&path, &user, &stamp).unwrap();
        assert!(local_file::archive(&fd, &saved).is_err());
    }
    assert_eq!(fs::read(&saved).unwrap(), b"existing saved object");
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let archive = tmp.path().join("verified.lnk.saved");
    {
        let fd = local_file::checked(&path, &user, &stamp).unwrap();
        local_file::archive(&fd, &archive).unwrap();
    }
    assert_eq!(guard.identity().unwrap(), original_id);
    assert!(fs::symlink_metadata(&path).is_err());
    assert_eq!(fs::read(&archive).unwrap(), bytes);
    assert_eq!(fs::read(&copy).unwrap(), bytes);
    println!("NTFS receipt exact object moved, existing names preserved");
}

#[test]
#[ignore = "requires isolated local NTFS and captured QA link"]
fn replacements_hard_links_and_modified_bytes_are_preserved() {
    let (tmp, user, bytes) = trial();
    let path = tmp.path().join("sample.lnk");
    let prior = tmp.path().join("earlier.lnk");
    let stamp = local_file::create(&path, &bytes, &user).unwrap().unwrap();
    fs::rename(&path, &prior).unwrap();
    fs::copy(&prior, &path).unwrap();
    assert!(local_file::checked(&path, &user, &stamp).is_err());
    let original = tmp.path().join("original.lnk");
    let hard = tmp.path().join("hard.lnk");
    let hard_stamp = local_file::create(&original, &bytes, &user)
        .unwrap()
        .unwrap();
    fs::hard_link(&original, &hard).unwrap();
    assert!(local_file::checked(&original, &user, &hard_stamp).is_err());
    assert!(local_file::checked(&hard, &user, &hard_stamp).is_err());
    let edited = tmp.path().join("edited.lnk");
    let before = local_file::create(&edited, &bytes, &user).unwrap().unwrap();
    let mut changed = bytes.clone();
    changed[40] ^= 1;
    fs::write(&edited, &changed).unwrap();
    assert!(local_file::checked(&edited, &user, &before).is_err());
    assert_eq!(fs::read(&edited).unwrap(), changed);
    for p in [&prior, &path, &original, &hard] {
        assert_eq!(fs::read(p).unwrap(), bytes);
    }
}

#[test]
#[ignore = "requires isolated local NTFS and captured QA link"]
fn busy_source_and_unknown_creator_remain_at_original_path() {
    use std::os::windows::fs::OpenOptionsExt;
    let (tmp, user, bytes) = trial();
    let path = tmp.path().join("keep.lnk");
    let stamp = local_file::create(&path, &bytes, &user).unwrap().unwrap();
    let writer = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    assert!(local_file::checked(&path, &user, &stamp).is_err());
    drop(writer);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let unknown = tmp.path().join("unknown.lnk");
    assert!(
        local_file::create(&unknown, &bytes, "unverified")
            .unwrap()
            .is_none()
    );
    assert_eq!(fs::read(&unknown).unwrap(), bytes);
}

#[test]
#[ignore = "requires isolated local NTFS and captured QA link"]
fn receipt_tampering_and_non_owned_same_target_are_ignored() {
    let (tmp, user, bytes) = trial();
    let folder = Directory::open(tmp.path()).unwrap();
    let parent = folder.identity().unwrap();
    let store = Store {
        dir: tmp.path().to_owned(),
        account: Account {
            user: user.clone(),
            files: user.clone(),
        },
        _guard: folder,
    };
    let name = "sample.lnk";
    let output = local_file::create(&tmp.path().join(name), &bytes, &user)
        .unwrap()
        .unwrap();
    let origin = Origin::Package {
        aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
        family: "Microsoft.WindowsCalculator_8wekyb3d8bbwe".into(),
        full_name: "fixture".into(),
        publisher: "fixture".into(),
    };
    let mut receipt = Receipt {
        product: PRODUCT.into(),
        created_by: user,
        shell_pid: std::process::id(),
        shell_build: env!("S2C_WINDOWS_BUILD").into(),
        source_id: source_id().into(),
        slot: Slot::Desktop,
        name: name.into(),
        parent,
        output,
        origin,
    };
    let id = store.save(&receipt).unwrap();
    assert_eq!(store.load(&id).as_ref(), Some(&receipt));
    assert!(store.load("../x").is_none());
    assert!(
        !receipt
            .origin
            .removed(&receipt.output.sha256, &HashMap::new(), false)
    );
    receipt.shell_pid = 0;
    let unspecified = store.save(&receipt).unwrap();
    assert!(store.load(&unspecified).is_none());
    receipt.shell_pid = std::process::id();
    receipt.source_id.push('0');
    let stale = store.save(&receipt).unwrap();
    assert!(store.load(&stale).is_none());
    receipt.source_id = source_id().into();
    receipt.created_by = "not the same user".into();
    let forged = store.save(&receipt).unwrap();
    assert!(store.load(&forged).is_none());
    fs::write(store.dir.join(format!("{id}.json")), b"{}").unwrap();
    assert!(store.load(&id).is_none());
    assert_eq!(fs::read(store.dir.join(name)).unwrap(), bytes);
}

#[test]
#[ignore = "requires isolated local NTFS and captured QA link"]
fn direct_bytes_are_readable_without_launching_the_target() {
    let (tmp, _, _) = trial();
    let _apartment = super::super::taskbar_pins::ComGuard::init();
    let path = tmp.path().join("七 zip inert.exe");
    let text = b"QA text only";
    fs::write(&path, text).unwrap();
    let bytes = origin::direct_bytes(&path).unwrap();
    let moved = tmp.path().join("renamed.txt");
    fs::rename(&path, &moved).unwrap();
    assert_eq!(
        origin::machine_target(&bytes).as_deref(),
        Some(path.as_path())
    );
    assert!(!path.exists());
    assert_eq!(fs::read(&moved).unwrap(), text);
}

/// With an administrator's full rights, which every administrator has where the prompt is switched
/// off, Windows gives new files to the group Administrators: the receipt names the user, the files
/// their owner.
#[test]
fn an_administrators_shortcuts_are_managed_too() {
    let tmp = tempfile::Builder::new()
        .prefix("arke-shortcut-")
        .tempdir()
        .unwrap();
    let sample = tempfile::NamedTempFile::new_in(tmp.path()).unwrap();
    let files = local_file::owner(sample.as_file()).unwrap();
    let account = Account {
        user: "S-1-5-21-20-30-40-500".into(),
        files,
    };
    let folder = Directory::open(tmp.path()).unwrap();
    let parent = folder.identity().unwrap();
    let store = Store {
        dir: tmp.path().to_owned(),
        account: account.clone(),
        _guard: folder,
    };
    let path = tmp.path().join("sample.lnk");
    let output = local_file::create(&path, b"link", &account.files)
        .unwrap()
        .unwrap();
    let receipt = Receipt {
        product: PRODUCT.into(),
        created_by: account.user.clone(),
        shell_pid: std::process::id(),
        shell_build: env!("S2C_WINDOWS_BUILD").into(),
        source_id: source_id().into(),
        slot: Slot::Desktop,
        name: "sample.lnk".into(),
        parent,
        output,
        origin: Origin::Package {
            aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
            family: "Microsoft.WindowsCalculator_8wekyb3d8bbwe".into(),
            full_name: "fixture".into(),
            publisher: "fixture".into(),
        },
    };
    let id = store.save(&receipt).unwrap();
    assert_eq!(store.load(&id).as_ref(), Some(&receipt));
    assert!(local_file::unchanged(
        &path,
        &account.files,
        &receipt.output
    ));
    // The other administrators of this PC make files with the same owner.
    let other = Account {
        user: "S-1-5-21-20-30-40-1001".into(),
        ..account
    };
    let store = Store {
        account: other,
        ..store
    };
    assert!(store.load(&id).is_none());
}

fn captured(build: &str, expected: &str) -> Vec<u8> {
    let path = std::env::var_os(format!("S2C_QA_PIN_{build}")).unwrap();
    let data = std::fs::read(path).unwrap();
    assert_eq!(hash(&data), expected);
    data
}

#[test]
#[ignore = "requires the verified DevToys pin byte fixture"]
fn devtoys_mirrored_aumid_is_checked_in_full() {
    let data = captured(
        "29716",
        "f0f9e36f1608c4cae431c6642a17f7cdca14c10e51a4532054de06c35ab02fdd",
    );
    let expected = r"shell:AppsFolder\64360VelerSoftware.DevToys_j80j2txgjg9dj!App";
    assert_eq!(package_link::decode(&data).as_deref(), Some(expected));
    assert_eq!(data.len(), 1548);
    let offset = 78 + usize::from(u16::from_le_bytes([data[76], data[77]]));
    assert_eq!(data.len() - offset, 153);
    for n in 0..data.len() {
        assert!(package_link::decode(&data[..n]).is_none(), "length {n}");
    }
    for n in offset..data.len() {
        let mut malformed = data.clone();
        malformed[n] ^= 1;
        assert!(package_link::decode(&malformed).is_none(), "byte {n}");
    }
    let mut duplicate = data[..data.len() - 4].to_vec();
    duplicate.extend(&data[offset..]);
    assert!(package_link::decode(&duplicate).is_none());
    println!("DevToys 1548 prefixes, 153 single byte changes, duplicate mirror all rejected");
}

#[test]
#[ignore = "requires the verified common 7-Zip pin byte fixture"]
fn seven_zip_archived_input_is_verified_without_invocation() {
    let data = captured(
        "26100",
        "f9e8812f5b79549dbd6fd9bb6f2d878c8f5eabb83648aedf71ff54e81e5cf457",
    );
    let _apartment = super::super::taskbar_pins::ComGuard::init();
    assert!(package_link::decode(&data).is_none());
    let exe = Path::new(r"C:\Program Files\7-Zip\7zFM.exe");
    assert_eq!(origin::machine_target(&data).as_deref(), Some(exe));
    println!("7-Zip recorded shortcut raw target verified");
}

#[test]
#[ignore = "requires isolated local NTFS and captured QA link"]
fn modified_attributes_without_a_content_change_are_still_preserved() {
    let (tmp, user, bytes) = trial();
    let path = tmp.path().join("kept.lnk");
    let stamp = local_file::create(&path, &bytes, &user).unwrap().unwrap();
    let original = fs::metadata(&path).unwrap().permissions();
    let mut protected = original.clone();
    protected.set_readonly(true);
    fs::set_permissions(&path, protected).unwrap();
    let same = local_file::unchanged(&path, &user, &stamp);
    let accepted = local_file::checked(&path, &user, &stamp).is_ok();
    fs::set_permissions(&path, original).unwrap();
    assert!(!same && !accepted);
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn only_explicit_local_drive_paths_are_eligible() {
    for text in [
        r"\\qa\share\example.exe",
        r"\\?\C:\Apps\example.exe",
        r"\\.\C:\Apps\example.exe",
        r"\Apps\example.exe",
        r"C:example.exe",
        r"C:\Linked\..\Apps\example.exe",
        r"C:\Apps\example.exe:alternate",
    ] {
        assert!(!local_file::local(Path::new(text)), "{text}");
    }
}

/// Installers put many shortcuts right into the Programs folder of the Start menu.
#[test]
fn a_shortcut_may_be_right_in_the_programs_folder() {
    let menu = Path::new(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs");
    for inside in ["Tool.lnk", r"Tool\Tool.LNK"] {
        assert!(origin::installed_link(&menu.join(inside), menu), "{inside}");
    }
    assert!(!origin::installed_link(&menu.join("Tool.exe"), menu));
    let elsewhere = Path::new(r"C:\Users\Public\Desktop\Tool.lnk");
    assert!(!origin::installed_link(elsewhere, menu));
}

#[test]
fn observed_machine_location_trailing_separator_is_not_a_new_directory() {
    let exe = Path::new(r"C:\Program Files\7-Zip\7zFM.exe");
    assert_eq!(exe.parent(), Some(Path::new(r"C:\Program Files\7-Zip\")));
    assert_ne!(
        exe.parent(),
        Some(Path::new(r"C:\Program Files\7-Zip Other\"))
    );
}
