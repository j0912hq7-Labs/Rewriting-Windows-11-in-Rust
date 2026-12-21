use super::*;
use crate::shell::rows::without_blocked;
fn item(id: u32, text: &str, verb: Option<&str>) -> ShellMenuEntry {
    ShellMenuEntry::Item {
        id,
        label: text.into(),
        verb: verb.map(str::to_owned),
        access: None,
        enabled: true,
        default: false,
        checked: false,
        icon: None,
    }
}
fn sub(text: &str, children: Vec<ShellMenuEntry>, lazy: Option<u32>) -> ShellMenuEntry {
    ShellMenuEntry::Submenu {
        label: text.into(),
        access: None,
        enabled: true,
        children,
        lazy,
        icon: None,
    }
}
#[test]
fn unknown_label_twins_never_alias_or_destroy_a_command() {
    let print = item(97, "打印", Some("print"));
    let result = plan(
        vec![
            (9, print.clone()),
            (9, print.clone()),
            (8, print),
            (9, item(98, "打印", None)),
            (10, item(1, "打印", Some("{123}"))),
        ],
        &[],
        9,
    );
    assert_eq!((result.repeated, result.ambiguous), (1, 3));
    assert_eq!(result.first.len(), 1);
    assert_eq!(
        result.rest.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        [8, 9, 10]
    );
}

#[test]
fn local_verb_coverage_needs_a_real_matching_action() {
    let list = vec![
        (1, item(1, "Open", Some("OPEN"))),
        (1, item(2, "打开", None)),
        (1, item(3, "Run as admin", Some("runas"))),
        (1, item(4, "重命名", Some("rename"))),
        (1, item(5, "pin", Some("pintohomefile"))),
    ];
    let result = plan(list, &["open", "rename"], 8);
    assert_eq!(result.covered, 3);
    assert_eq!(result.first.len(), 1);
    assert_eq!(result.rest.len(), 1);
    assert!(matches!(
        result.rest[0].1,
        ShellMenuEntry::Item { id: 2, .. }
    ));
    assert!(matches!(
        result.first[0].1,
        ShellMenuEntry::Item { id: 3, .. }
    ));
}

#[test]
fn caption_collisions_keep_distinct_provider_commands_in_more() {
    let menu = plan(
        vec![
            (20, item(1, " Open ", None)),
            (20, item(2, "Print", None)),
            (20, item(3, "打印", Some("custom-print"))),
            (20, item(4, "Open file with editor", Some("custom-open"))),
        ],
        &["open"],
        9,
    );
    assert_eq!(menu.ambiguous, 2);
    assert_eq!(menu.first.len(), 2);
    assert!(matches!(menu.rest[0].1, ShellMenuEntry::Item { id: 1, .. }));
    assert!(matches!(menu.rest[1].1, ShellMenuEntry::Item { id: 3, .. }));
    assert_eq!(caption("A\u{202e}B\u{2069}C", None), "A B C");
}
#[test]
fn recursive_policy_preserves_lazy_and_distinct_handlers() {
    let blocked = "{00000000-0000-0000-0000-000000000abc}";
    let filter = vec![blocked.to_ascii_uppercase()];
    let rows = without_blocked(
        vec![
            sub(
                "扩展",
                vec![
                    item(44, "打开", Some("open")),
                    item(45, "过滤", Some(blocked)),
                ],
                None,
            ),
            sub("延迟读取", vec![], Some(17)),
            sub("无子项", vec![item(46, "过滤", Some(blocked))], None),
        ],
        &filter,
    );
    let result = plan(rows.into_iter().map(|r| (42, r)).collect(), &["open"], 2);
    assert!(result.rest.is_empty());
    assert_eq!(result.first.len(), 2);
    assert!(matches!(&result.first[0].1,ShellMenuEntry::Submenu{children,..}if children.len()==1));
    assert!(matches!(
        result.first[1].1,
        ShellMenuEntry::Submenu { lazy: Some(17), .. }
    ));
}

#[test]
fn menu_height_compensates_for_dpi_and_native_rows() {
    assert_eq!(room(0, 96, 14), 0);
    assert_eq!(room(752, 96, 14), 13);
    assert_eq!(room(1128, 144, 14), 13);
    assert!(room(752, 144, 14) < room(752, 96, 14));
    assert_eq!(room(i32::MAX, 0, 0), 18);
    assert_eq!(room(i32::MAX, 768, usize::MAX), 0);
    let result = plan(
        vec![
            (1, item(1, "打印", Some("print"))),
            (2, sub("压缩", vec![item(77, "添加", None)], None)),
        ],
        &[],
        1,
    );
    assert!(matches!(result.first[0].1, ShellMenuEntry::Submenu { .. }));
    assert_eq!(result.rest.len(), 1);
}
#[test]
fn access_key_uses_utf8_offsets_and_escapes_literal_ampersands() {
    let key = Some(Access {
        key: 'A',
        at: Some("文".len()),
    });
    assert_eq!(caption("文a&本", key), "文&a&&本");
    assert_eq!(
        caption(
            "文a&本",
            Some(Access {
                key: 'a',
                at: Some(2)
            })
        ),
        "文a&&本"
    );
    assert_eq!(
        caption("文件", Some(Access { key: 'F', at: None })),
        "文件(&F)"
    );
    assert_eq!(caption("A&&B\0\t文字\r\n", None), "A&&&&B  文字  ");
    assert_eq!(caption("Mark", Some(Access { key: '&', at: None })), "Mark");
}
