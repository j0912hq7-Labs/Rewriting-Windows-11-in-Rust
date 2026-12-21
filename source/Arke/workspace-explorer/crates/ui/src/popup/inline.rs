//! Preserve the physical origin of the visible commands while the system
//! loads extension rows. Existing context-menu overflow handles scrolling.
use super::{Monitor, ScreenRect, place_at};

pub(super) fn height(limit: f32, monitor: Monitor, prior: Option<ScreenRect>) -> f32 {
    let Some(prior) = prior else { return limit };
    if !(monitor.work.top..monitor.work.bottom).contains(&prior.top) {
        return limit;
    }
    let room = monitor.work.bottom - prior.top;
    let logical = room as f32 / monitor.scale;
    // The panel's physical extent rounds up. Keep fractional display scales
    // from adding a pixel to the next frame and moving the menu upward.
    let cap = if (logical * monitor.scale).ceil() as i32 > room {
        logical.next_down()
    } else {
        logical
    };
    limit.min(cap)
}

pub(super) fn place(
    at: (i32, i32),
    size: (i32, i32),
    work: ScreenRect,
    prior: Option<ScreenRect>,
) -> ScreenRect {
    let Some(prior) = prior else {
        return place_at(at, size, work);
    };
    // A changed work area or a wider label may still require the smallest
    // possible move to keep the full panel on screen. Never flip it again.
    let left = prior
        .left
        .clamp(work.left, (work.right - size.0).max(work.left));
    let top = prior
        .top
        .clamp(work.top, (work.bottom - size.1).max(work.top));
    ScreenRect::new(left, top, size.0, size.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: ScreenRect = ScreenRect::new(0, 0, 1280, 755);

    fn display(scale: f32) -> Monitor {
        Monitor {
            bounds: WORK,
            work: WORK,
            scale,
        }
    }

    #[test]
    fn delayed_photo_extensions_keep_the_original_commands_under_the_pointer() {
        let at = (367, 184);
        let first = place(at, (240, 542), WORK, None);
        assert_eq!((first.left, first.top), at);
        assert_eq!(place_at(at, (252, 688), WORK).top, 67);
        let available = height(699., display(1.), Some(first));
        let loaded = place(at, (252, available.ceil() as i32), WORK, Some(first));
        assert_eq!(loaded, ScreenRect::new(367, 184, 252, 571));
        assert_eq!(loaded.bottom, WORK.bottom);
        let shorter = place(at, (240, 390), WORK, Some(loaded));
        assert_eq!((shorter.left, shorter.top), at);
    }

    #[test]
    fn a_menu_opened_upward_stays_above_its_first_row() {
        let at = (1270, 710);
        let first = place(at, (250, 520), WORK, None);
        assert_eq!(first, place_at(at, (250, 520), WORK));
        let shorter = place(at, (250, 32), WORK, Some(first));
        assert_eq!(shorter.top, first.top);
        let wider = place(at, (285, 520), WORK, Some(shorter));
        assert_eq!((wider.right, wider.top), (WORK.right, first.top));
    }

    #[test]
    fn negative_monitor_origins_and_changed_work_areas_are_clamped() {
        let work = ScreenRect::new(-1920, -512, 1920, 1040);
        let at = (-1730, -377);
        let first = place(at, (360, 640), work, None);
        assert_eq!((first.left, first.top), at);
        assert_eq!(place(at, (360, 640), work, Some(first)), first);
        let moved = place(at, (360, 640), WORK, Some(first));
        assert_eq!((moved.left, moved.top), (0, 0));
        assert_eq!(height(699., display(1.), Some(first)), 699.);
    }

    #[test]
    fn fractional_dpi_does_not_move_an_inline_menu_by_one_pixel() {
        for scale in [1., 1.1, 1.25, 1.4, 1.5, 1.75, 2., 2.25] {
            let monitor = display(scale);
            let full = WORK.height() as f32 / scale - 56.;
            assert_eq!(height(full, monitor, None), full);
            for y in 0..WORK.bottom {
                let prior = ScreenRect::new(0, y, 240, 1);
                let limit = height(full, monitor, Some(prior));
                let physical = (limit * scale).ceil() as i32;
                assert!(physical > 0 && physical <= WORK.bottom - y);
                let loaded = place((0, y), (244, physical), WORK, Some(prior));
                assert_eq!(loaded.top, y);
            }
        }
    }
}
