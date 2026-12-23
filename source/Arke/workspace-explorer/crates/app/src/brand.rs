//! Arke's mark in the UI: 16 px at the top of the sidebar and a larger 62 px mark on the About page.
//!
//! Rendered as crisp stacked vector SVG layers (`Icon::Brand*` via GPUI's monochrome mask pipeline,
//! matching `assets::tinted` and `uac_shield`) so both the sidebar mark and About mark render with
//! full color and infinite DPI sharpness on Frame 0 across every GPU and software renderer. The
//! layers follow `assets/brand/arke-small.svg`: its shapes, colors and place on the canvas (#1012).

use gpui::{AnyElement, Hsla, IntoElement, ParentElement, Pixels, Styled, div, rgb, svg};

use crate::assets::Icon;
use crate::theme;

const BRAND_LAYERS: &[(Icon, u32)] = &[
    (Icon::BrandFolderBack, 0x8C301B),
    (Icon::BrandFolderFront, 0xCF5A3D),
    (Icon::BrandFolderEdge, 0xE98260),
    (Icon::BrandWing, 0xF39A65),
];

fn brand_mark(size: Pixels) -> AnyElement {
    let mut stack = div().relative().size(size).flex_none();
    for &(icon, hex) in BRAND_LAYERS {
        let color: Hsla = rgb(hex).into();
        stack = stack.child(
            svg()
                .absolute()
                .top_0()
                .left_0()
                .size(size)
                .path(icon.path())
                .text_color(color),
        );
    }
    stack.into_any_element()
}

/// Sidebar mark: 16 px, centered on the sidebar's icon column (the Home row and the tree icons
/// below it), with a little more room before the back button than between the nav buttons.
pub(crate) fn sidebar_mark() -> impl IntoElement {
    div()
        .flex_none()
        .ml(theme::s_4())
        .mr(theme::s_8())
        .child(brand_mark(theme::icon()))
}

/// About page mark, shown next to the app name and version. 62 px: the drawing sits within its
/// canvas with more room around it since it was centered for the taskbar (#1012), and at 56 px it
/// looked smaller than before; 62 gives it the area it had (its box 88×73 of 96 against 93×84).
pub(crate) fn about_mark() -> AnyElement {
    brand_mark(theme::scaled_px(62.))
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource as _;

    use super::*;
    use crate::assets::Assets;

    #[test]
    fn brand_vector_layers_load_from_embedded_svg_assets() {
        assert_eq!(BRAND_LAYERS.len(), 4);
        for &(icon, _hex) in BRAND_LAYERS {
            let bytes = Assets
                .load(icon.path())
                .expect("asset load must succeed")
                .expect("brand SVG layer must exist in embedded Assets");
            let text = std::str::from_utf8(&bytes).expect("brand SVG must be valid UTF-8");
            assert!(
                text.contains("<svg") && text.contains("viewBox=\"0 0 32 32\""),
                "unexpected SVG content for {}: {text}",
                icon.path()
            );
        }
    }
}
