//! One physical-pixel layout for painting, hit testing and pin reordering.
//! Coordinates are client-relative, including on monitors left of the primary.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    pub start_x: i32,
    pub pin_width: i32,
    pub task_width: i32,
    pub gap: i32,
    pub end_x: i32,
}

pub(super) fn buttons(
    dpi: i32,
    width: i32,
    tray_x: i32,
    centered: bool,
    pins: usize,
    tasks: usize,
) -> Layout {
    let s = |dip| (dpi * dip + 48) / 96;
    let left = s(4);
    let right = (tray_x - s(4)).clamp(left, width.max(left));
    // Mirror the per-element DIP rounding used by the drawing code.
    let launchers = s(38) + s(4) + s(36) + 2 * s(6);
    let count = pins.saturating_add(tasks);
    let pin_count = i32::try_from(pins.min(65_535)).unwrap_or(65_535);
    let task_count = i32::try_from(tasks.min(65_535)).unwrap_or(65_535);
    let gaps = (pin_count + task_count - 1).max(0);
    // Reserve equal space on both sides when centered. Only let the row
    // slide to the left if even icon-only buttons cannot fit symmetrically.
    let full = (right - left - launchers).max(0);
    let symmetric = (right * 2 - width - launchers).clamp(0, full);
    let minimum = gaps * s(2) + (pin_count + task_count) * s(30);
    let capacity = if centered && symmetric >= minimum {
        symmetric
    } else {
        full
    };
    let gap = if gaps * s(4) + (pin_count + task_count) * s(36) <= capacity {
        s(4)
    } else {
        s(2)
    };
    let available = (capacity - gaps * gap).max(0);
    let compact = if count > 0 {
        available / (pin_count + task_count)
    } else {
        s(44)
    };
    let pin_width = compact.clamp(s(30), s(44));
    let task_width = if task_count > 0 {
        ((available - pin_count * pin_width) / task_count).clamp(s(30), s(176))
    } else {
        s(176)
    };
    let span = launchers + gaps * gap + pin_count * pin_width + task_count * task_width;
    let start_x = if centered {
        ((width - span) / 2).clamp(left, (right - span).max(left))
    } else {
        left
    };
    Layout {
        start_x,
        pin_width,
        task_width,
        gap,
        end_x: start_x + span,
    }
}

/// How many buttons of a row fit before `end`. When not all do, a small one stays free after them
/// for the list of the others.
pub(super) fn fitting(widths: &[i32], start: i32, end: i32, gap: i32, small: i32) -> usize {
    let count = |end: i32| {
        let mut left = start;
        widths
            .iter()
            .take_while(|&&width| {
                let right = left + width;
                left = right + gap;
                right <= end
            })
            .count()
    };
    let all = count(end);
    if all == widths.len() {
        all
    } else {
        count(end - gap - small)
    }
}

pub(super) fn start_menu_x(left: i32, right: i32, width: i32, margin: i32, centered: bool) -> i32 {
    let min = left + margin;
    let max = (right - width - margin).max(min);
    if centered {
        (left + (right - left - width) / 2).clamp(min, max)
    } else {
        min
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_launchers_center_together_on_the_monitor_not_the_free_strip() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let width = 1920 * dpi / 96;
            let tray = width - 260 * dpi / 96;
            for (pins, tasks) in [(0, 0), (3, 0), (1, 4), (5, 4)] {
                let row = buttons(dpi, width, tray, true, pins, tasks);
                assert!((row.start_x + row.end_x - width).abs() <= 1);
                assert!(row.end_x < tray);
                assert_eq!(
                    buttons(dpi, width, tray, false, pins, tasks).start_x,
                    (4 * dpi + 48) / 96
                );
            }
        }
    }

    #[test]
    fn centered_row_prefers_shorter_labels_over_drifting_to_the_left() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let width = 1280 * dpi / 96;
            let tray = width - 234 * dpi / 96;
            for (pins, tasks) in [(0, 5), (4, 5), (6, 9), (0, 21)] {
                let row = buttons(dpi, width, tray, true, pins, tasks);
                assert!((row.start_x + row.end_x - width).abs() <= 1);
                assert!(row.end_x < tray);
                assert!(row.task_width >= (dpi * 30 + 48) / 96);
            }
        }
    }

    #[test]
    fn tight_bars_clamp_center_and_shrink_labels_before_overlapping_the_tray() {
        for (width, tray, dpi, pins, tasks) in [
            (1024, 780, 96, 4, 7),
            (1366, 980, 144, 4, 9),
            (800, 530, 120, 3, 5),
        ] {
            let row = buttons(dpi, width, tray, true, pins, tasks);
            assert!(row.start_x > 0 && row.end_x < tray);
            assert!(row.task_width >= (dpi * 30 + 48) / 96);
        }
    }

    #[test]
    fn every_button_is_shown_or_listed_and_none_reaches_the_tray() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let s = |dip: i32| (dpi * dip + 48) / 96;
            for (width, tray) in [(1024, 700), (1366, 1000), (1920, 1500), (800, 450)] {
                let (width, tray) = (s(width), s(tray));
                for centered in [false, true] {
                    for count in 0..60 {
                        let (pins, tasks) = (count / 3, count - count / 3);
                        let row = buttons(dpi, width, tray, centered, pins, tasks);
                        let mut widths = vec![row.pin_width; pins];
                        widths.resize(count, row.task_width);
                        let start = row.start_x + s(38) + s(4) + s(36) + 2 * s(6);
                        let end = tray - s(4);
                        let shown = fitting(&widths, start, end, row.gap, s(30));
                        let used: i32 = widths[..shown].iter().map(|w| w + row.gap).sum();
                        if row.end_x <= end {
                            assert_eq!(shown, count, "{dpi} {width} {count}");
                        } else {
                            assert!(shown < count);
                            assert!(start + used + s(30) <= end, "{dpi} {width} {count}");
                            // One more would not have fitted beside the list.
                            assert!(start + used + widths[shown] + row.gap + s(30) > end);
                        }
                    }
                }
            }
        }
        assert_eq!(fitting(&[30; 5], 0, 10, 2, 30), 0);
    }

    #[test]
    fn negative_monitor_coordinates_and_left_alignment_are_preserved() {
        assert_eq!(start_menu_x(-1920, 0, 464, 8, true), -1192);
        assert_eq!(start_menu_x(-1920, 0, 464, 8, false), -1912);
        assert_eq!(start_menu_x(1920, 3840, 464, 8, true), 2648);
    }
}
