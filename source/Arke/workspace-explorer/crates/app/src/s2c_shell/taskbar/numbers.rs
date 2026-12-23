//! Win+1 to Win+0: the programs on the taskbar by their place. The button of the files is the
//! first, then come the pins and the windows as they stand. A program counts once, however many
//! windows it has.
use std::path::Path;

use super::super::{ffi::HWND, installation, open_arke_home, taskbar_pins};
use super::{BarHit, Slot, TASKBAR, plan_slots};

/// What opens one more window of a program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Files,
    Pin(usize),
    Window(usize),
}

#[derive(Debug, PartialEq, Eq)]
struct Program {
    source: Source,
    /// Its windows, in the order of their buttons.
    windows: Vec<usize>,
}

fn programs(files: &str, pins: &[&str], tasks: &[&str]) -> Vec<Program> {
    let mut keys = vec![files];
    let mut list = vec![Program {
        source: Source::Files,
        windows: Vec::new(),
    }];
    for slot in plan_slots(pins, tasks) {
        let (key, source, window) = match slot {
            Slot::Pin(pin) => (pins[pin], Source::Pin(pin), None),
            Slot::Window { task, pin } => (
                tasks[task],
                pin.map_or(Source::Window(task), Source::Pin),
                Some(task),
            ),
        };
        // Two programs that nobody could name are not the same one.
        let known = keys
            .iter()
            .position(|other| !key.is_empty() && *other == key);
        let place = known.unwrap_or_else(|| {
            keys.push(key);
            list.push(Program {
                source,
                windows: Vec::new(),
            });
            list.len() - 1
        });
        list[place].windows.extend(window);
    }
    list
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Open,
    /// A click on the button of this window: it comes to the front, or goes away when it is there.
    Click(usize),
}

/// `recent` has the windows of all programs, the last used one first.
fn step(windows: &[usize], front: Option<usize>, recent: &[usize]) -> Step {
    let Some(&first) = windows.first() else {
        return Step::Open;
    };
    let here = front.and_then(|front| windows.iter().position(|window| *window == front));
    Step::Click(match here {
        // Again and again: through all of them.
        Some(at) => windows[(at + 1) % windows.len()],
        None => recent
            .iter()
            .copied()
            .find(|window| windows.contains(window))
            .unwrap_or(first),
    })
}

pub(super) fn press(tray: HWND, place: usize, another: bool) {
    super::sync_task_windows();
    let recent = super::windows_with_button();
    let files = taskbar_pins::normalize_key(Path::new(&installation::shell_icon()));
    let found = TASKBAR.with(|cell| {
        let state = cell.try_borrow().ok()?;
        let st = state.as_ref()?;
        let pins: Vec<&str> = st.pins.iter().map(|pin| pin.key.as_str()).collect();
        let tasks: Vec<&str> = st.tasks.iter().map(|task| task.exe_key.as_str()).collect();
        let program = programs(&files, &pins, &tasks).into_iter().nth(place)?;
        let recent: Vec<usize> = recent
            .iter()
            .filter_map(|hwnd| st.tasks.iter().position(|task| task.hwnd == *hwnd))
            .collect();
        let front = st.tasks.iter().position(|task| task.active);
        let next = if another {
            Step::Open
        } else {
            step(&program.windows, front, &recent)
        };
        Some((program.source, next))
    });
    log::info!("s2c-keys: place={place} another={another}: {found:?}");
    let (hit, new) = match found {
        None => return,
        Some((_, Step::Click(window))) => (BarHit::TaskBtn(window), false),
        Some((Source::Files, Step::Open)) => return open_arke_home(),
        Some((Source::Pin(pin), Step::Open)) => (BarHit::PinBtn(pin), true),
        Some((Source::Window(window), Step::Open)) => (BarHit::TaskBtn(window), true),
    };
    super::activate_button(tray, hit, new);
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILES: &str = r"c:\windows\explorer.exe";

    fn sources(pins: &[&str], tasks: &[&str]) -> Vec<(Source, Vec<usize>)> {
        programs(FILES, pins, tasks)
            .into_iter()
            .map(|program| (program.source, program.windows))
            .collect()
    }

    #[test]
    fn the_files_are_the_first_and_a_program_counts_once() {
        assert_eq!(
            sources(
                &["paint", "note"],
                &["cmd", "note", FILES, "cmd", "note", "calc"]
            ),
            [
                (Source::Files, vec![2]),
                (Source::Pin(0), vec![]),
                (Source::Pin(1), vec![1, 4]),
                (Source::Window(0), vec![0, 3]),
                (Source::Window(5), vec![5]),
            ]
        );
        // The files are pinned too: one place for both.
        assert_eq!(
            sources(&[FILES, "note"], &[FILES]),
            [(Source::Files, vec![0]), (Source::Pin(1), vec![])]
        );
    }

    #[test]
    fn programs_without_a_name_stay_apart() {
        assert_eq!(
            sources(&["", ""], &["", ""]),
            [
                (Source::Files, vec![]),
                (Source::Pin(0), vec![]),
                (Source::Pin(1), vec![]),
                (Source::Window(0), vec![0]),
                (Source::Window(1), vec![1]),
            ]
        );
    }

    #[test]
    fn the_key_opens_shows_and_goes_through_the_windows() {
        assert_eq!(step(&[], Some(3), &[3]), Step::Open);
        // Not in front: the one that was used last.
        assert_eq!(step(&[1, 2], Some(3), &[3, 2, 1]), Step::Click(2));
        assert_eq!(step(&[1, 2], None, &[]), Step::Click(1));
        // In front: the next button, and after the last the first.
        assert_eq!(step(&[1, 2, 5], Some(2), &[2, 1, 5]), Step::Click(5));
        assert_eq!(step(&[1, 2, 5], Some(5), &[5, 2, 1]), Step::Click(1));
        // The only one: a click on its button takes it away.
        assert_eq!(step(&[4], Some(4), &[4]), Step::Click(4));
    }
}
