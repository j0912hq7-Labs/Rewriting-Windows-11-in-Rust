//! What a text takes, added up from what its characters take. A service or
//! startup list settles its columns by their widest texts; laying out every
//! text to find them held its page back by 90 ms as it first opened.
use gpui_kit::gpui::LineLayout;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The widths of characters in one font and size.
#[derive(Default)]
pub struct Advances(HashMap<char, f32>);

/// The character that takes the room `c` does. None for one that joins or
/// combines with its neighbours: what it takes depends on them.
fn alike(c: char) -> Option<char> {
    Some(match c {
        // Ideographs take the same room each, and so do Hangul syllables.
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' => '\u{4e00}',
        '\u{ac00}'..='\u{d7a3}' => '\u{ac00}',
        ' '..='\u{2af}'
        | '\u{370}'..='\u{482}'
        | '\u{48a}'..='\u{52f}'
        | '\u{2010}'..='\u{2027}'
        | '\u{3000}'..='\u{3029}'
        | '\u{3030}'..='\u{3096}'
        | '\u{309b}'..='\u{30ff}'
        | '\u{ff01}'..='\u{ffee}' => c,
        _ => return None,
    })
}

impl Advances {
    /// Learns the characters of `texts` that are not known yet, all in one
    /// line laid out by `layout`.
    pub fn learn<'a>(
        &mut self,
        texts: impl Iterator<Item = &'a str>,
        layout: impl FnOnce(&str) -> Arc<LineLayout>,
    ) {
        let new: BTreeSet<char> = texts
            .flat_map(str::chars)
            .filter_map(alike)
            .filter(|c| !self.0.contains_key(c))
            .collect();
        if new.is_empty() {
            return;
        }
        // No two neighbours in the order of the characters' codes make a
        // ligature. The stop gives the last one an end, should it be a space.
        let line: String = new.iter().copied().chain(['.']).collect();
        let layout = layout(&line);
        let mut end = 0;
        let mut from = layout.x_for_index(end);
        for c in new {
            end += c.len_utf8();
            let to = layout.x_for_index(end);
            self.0.insert(c, f32::from(to - from));
            from = to;
        }
    }

    /// What `text` takes; none when only laying it out tells.
    pub fn width(&self, text: &str) -> Option<f32> {
        text.chars().map(|c| self.0.get(&alike(c)?).copied()).sum()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}
