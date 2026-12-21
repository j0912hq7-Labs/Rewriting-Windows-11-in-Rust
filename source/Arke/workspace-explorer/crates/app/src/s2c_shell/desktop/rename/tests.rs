use super::*;

#[test]
fn plain_initial_f2_only() {
    assert!(shortcut(false, false, 0x71, 0));
    assert!(!shortcut(false, false, 0x71, 1 << 30));
    assert!(!shortcut(false, false, 0x71, 1 << 29));
    assert!(!shortcut(true, false, 0x71, 0));
    assert!(!shortcut(false, true, 0x71, 0));
    assert!(!shortcut(false, false, 0x72, 0));
}

#[test]
fn hidden_suffix_and_visible_stem_use_utf16() -> io::Result<()> {
    for hide in [false, true] {
        let edit = Edit::new("测🦊.tar.gz", false, hide);
        assert_eq!(edit.selection, 7);
        assert_eq!(
            edit.text,
            if hide {
                "测🦊.tar"
            } else {
                "测🦊.tar.gz"
            }
        );
        let value = if hide { "文档.tar" } else { "文档.tar.gz" };
        assert_eq!(edit.proposed(value)?.as_deref(), Some("文档.tar.gz"));
        assert!(!edit.changes_extension("文档.tar.gz"));
        assert_eq!(edit.proposed(edit.text)?, None);
    }
    let visible = Edit::new("RESULT.ZIP", false, false);
    assert!(visible.changes_extension("result.txt"));
    assert!(!visible.changes_extension("result.zip"));
    assert_eq!(
        visible.proposed("result.zip")?.as_deref(),
        Some("result.zip")
    );
    Ok(())
}

#[test]
fn shortcut_only_edits_the_leaf() -> io::Result<()> {
    for hidden in [false, true] {
        let edit = Edit::new("Shortcut.LnK", false, hidden);
        assert_eq!(edit.text, "Shortcut");
        assert_eq!(edit.proposed("名称")?.as_deref(), Some("名称.LnK"));
        assert_eq!(edit.proposed("名称.exe")?.as_deref(), Some("名称.exe.LnK"));
    }
    assert!(
        Edit::new("file.txt", false, false)
            .proposed("x.lnk")
            .is_err()
    );
    Ok(())
}

#[test]
fn folders_and_dot_files_keep_the_full_name() -> io::Result<()> {
    let dir = Edit::new("Release.1", true, true);
    assert_eq!(dir.selection, 9);
    assert_eq!(dir.proposed("Release.2")?.as_deref(), Some("Release.2"));
    assert!(!dir.changes_extension("Release.2"));
    let dot = Edit::new(".gitignore", false, true);
    assert_eq!(dot.selection, 10);
    assert_eq!(dot.proposed(".config")?.as_deref(), Some(".config"));
    Ok(())
}

#[test]
fn no_change_or_cancel_preserves_identity() -> io::Result<()> {
    let edit = Edit::new("RESULT.zip", false, true);
    for value in ["", "  ", "RESULT"] {
        assert_eq!(edit.proposed(value)?, None);
    }
    Ok(())
}

#[test]
fn path_and_stream_input_never_escape_the_parent() {
    for hide in [false, true] {
        let edit = Edit::new("RESULT.zip", false, hide);
        for bad in [
            ".",
            "..",
            r"..\else",
            "a/b",
            r"C:\abc",
            "name:x",
            "bad?",
            "name.",
            "name ",
            "nul",
            "CON.out",
            "COM¹",
            "LPT².foo",
            "A\u{0}B",
            "conin$",
            "PRN",
            "a\nb",
        ] {
            assert!(edit.proposed(bad).is_err(), "{bad:?}");
        }
    }
    assert!(!valid("Desktop.INI"));
}

#[test]
fn hidden_suffix_counts_against_the_component_limit() {
    let edit = Edit::new("sample.zip", false, true);
    assert!(edit.proposed(&"字".repeat(251)).is_ok());
    assert!(edit.proposed(&"字".repeat(252)).is_err());
    assert!(edit.proposed(&"🦊".repeat(126)).is_err());
}
