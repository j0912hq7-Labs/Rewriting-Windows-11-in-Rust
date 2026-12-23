#![cfg(windows)]

// The lists tell their widest texts by adding up characters
// (`AutoWidths::apply_list`). The library's test text system lays every
// character out alike; here the system's own does, in the interface's font.
#[path = "../src/frontend/tables/advances.rs"]
mod advances;

use advances::Advances;
use gpui_kit::component::ActiveTheme;
use gpui_kit::gpui::{FontFallbacks, FontFeatures, TextRun, WindowTextSystem, black, px};
use gpui_windows as _;
use std::sync::{Arc, Mutex};

#[test]
fn a_text_takes_what_its_characters_do() {
    let texts = [
        "Windows Update",
        "Background Intelligent Transfer Service",
        "AarSvc_7f3a1",
        "WpnUserService_4c2d9",
        "Internet Connection Sharing (ICS)",
        "TCP/IP NetBIOS Helper, AVA To. Wi-Fi 11.10",
        "远程桌面服务 用户模式端口重定向程序",
        "使你能够检测、下载和安装 Windows 和其他程序的更新。如果此服务被禁用，这台计算机的用户将无法使用“Windows 更新”。",
        "Диспетчер учетных записей",
        "リモート デスクトップ サービス",
        "원격 데스크톱 서비스",
    ];
    let missed = Arc::new(Mutex::new(None));
    let out = missed.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let system = WindowTextSystem::new(cx.text_system().clone());
        let mut font = gpui_kit::font(cx.theme().font_family.clone());
        font.fallbacks = Some(FontFallbacks::from_fonts(vec!["Microsoft YaHei UI".into()]));
        font.features = FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
        let lay_out = |text: &str| {
            let run = TextRun {
                len: text.len(),
                font: font.clone(),
                color: black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            system.layout_line(text, px(13.), &[run], None)
        };
        let mut advances = Advances::default();
        advances.learn(texts.iter().copied(), lay_out);
        *out.lock().unwrap() = Some(
            texts
                .iter()
                .map(|text| {
                    let laid_out = f32::from(lay_out(text).width);
                    (*text, advances.width(text).unwrap(), laid_out)
                })
                .filter(|(_, added, laid_out)| (added - laid_out).abs() > 0.5)
                .collect::<Vec<_>>(),
        );
        assert_eq!(advances.width("خدمة"), None);
        advances.clear();
        assert_eq!(advances.width("a"), None);
        cx.quit();
    });
    assert_eq!(*missed.lock().unwrap(), Some(Vec::new()));
}
