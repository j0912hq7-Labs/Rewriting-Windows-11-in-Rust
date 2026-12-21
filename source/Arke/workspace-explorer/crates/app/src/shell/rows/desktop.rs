//! The desktop shares filtering with the file window. All routing identifiers
//! live only for one popup and are scoped to one host session.
use super::{EXPLORER_ONLY_VERBS, ShellMenuEntry, covered, names::Captions};
use crate::shell::Access;
use std::collections::HashSet;

pub(crate) type Row = (u64, ShellMenuEntry);

#[derive(Default)]
pub(crate) struct Plan {
    pub(crate) first: Vec<Row>,
    pub(crate) rest: Vec<Row>,
    pub(crate) covered: usize,
    pub(crate) repeated: usize,
    pub(crate) overflow: usize,
    pub(crate) ambiguous: usize,
}

/// A literal caption cannot inject access keys, extra fields or control chars.
/// Each menu entry may claim only its own validated access key. Byte offsets
/// are relative to the original label, not to its UTF-16 representation.
pub(crate) fn caption(label: &str, access: Option<Access>) -> String {
    let mut text = String::with_capacity(label.len());
    let access = access.filter(|key| key.key.is_alphanumeric());
    for (offset, ch) in label.char_indices() {
        if access.is_some_and(|a| a.at == Some(offset) && a.matches(ch)) {
            text.push('&');
        }
        if ch == '&' {
            text.push('&');
        }
        text.push(
            if ch.is_control() || matches!(ch,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
                ' '
            } else {
                ch
            },
        );
    }
    if let Some(Access { key, at: None }) = access {
        text.push_str("(&");
        text.push(key);
        text.push(')');
    }
    text
}

/// Win32 still measures and places the actual native menu. Keep overflow
/// commands reachable without repositioning a popup that is already visible.
pub(crate) fn room(height: i32, dpi: i32, native_rows: usize) -> usize {
    let physical = i64::from(height.max(0));
    let row = (i64::from(dpi.clamp(48, 768)) * 25 + 95) / 96;
    let usable = (physical.saturating_sub(18).max(0) / row) as usize;
    usable.saturating_sub(native_rows.saturating_add(2)).min(18)
}

/// Filter only the root. Equal captions alone never establish semantic identity.
/// The first group is the classic menu, followed by separately queried packaged
/// handlers. A second provider with the same label stays in More, with its own ID.
pub(crate) fn plan(mut rows: Vec<Row>, local: &[&str], max_rows: usize) -> Plan {
    let mut ids = HashSet::new();
    let mut visible = Captions::default();
    let mut result = Plan::default();
    // Prefer enabled branches on a short screen. Keep provider order within
    // the same kind, without inspecting the program's product name.
    if rows.len() > max_rows {
        rows.sort_by_key(|(_, row)| match row {
            ShellMenuEntry::Submenu { enabled: true, .. } => 0,
            ShellMenuEntry::Item { enabled: true, .. } => 1,
            _ => 2,
        });
    }
    for (session, row) in rows {
        let name = match &row {
            ShellMenuEntry::Separator => continue,
            ShellMenuEntry::Item {
                id,
                verb,
                label,
                enabled,
                checked,
                default,
                ..
            } => {
                if verb
                    .as_deref()
                    .is_some_and(|v| covered(v, local) || covered(v, EXPLORER_ONLY_VERBS))
                {
                    result.covered += 1;
                    continue;
                }
                if !ids.insert((
                    session,
                    *id,
                    verb.clone(),
                    label.clone(),
                    *enabled,
                    *checked,
                    *default,
                )) {
                    result.repeated += 1;
                    continue;
                }
                label
            }
            ShellMenuEntry::Submenu { label, .. } => label,
        };
        if result.first.len() >= max_rows {
            result.overflow += 1;
            result.rest.push((session, row));
        } else if visible.conflict(name, local) {
            result.ambiguous += 1;
            result.rest.push((session, row));
        } else {
            result.first.push((session, row));
        }
    }
    result
}

#[cfg(test)]
mod tests;
