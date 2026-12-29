use std::{
    collections::VecDeque,
    ops::{Deref, Range},
    sync::Arc,
};
const HISTORY_BYTES: usize = 8 * 1024 * 1024;
use unicode_segmentation::UnicodeSegmentation;

/// The on-disk baseline, a clean editor and any views can share one allocation.
/// Detach only on the first write, then keep String's amortized growth.
#[derive(Debug)]
pub enum Text {
    Shared(Arc<str>),
    Editing(String),
}

impl Default for Text {
    fn default() -> Self {
        Self::Editing(String::new())
    }
}

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        match self {
            Self::Shared(s) => s,
            Self::Editing(s) => s,
        }
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        &**self == *other
    }
}

impl Text {
    pub fn snapshot(&self) -> Arc<str> {
        match self {
            Self::Shared(s) => s.clone(),
            Self::Editing(s) => s.as_str().into(),
        }
    }

    fn replace_range(&mut self, r: Range<usize>, value: &str) {
        match self {
            Self::Editing(text) => text.replace_range(r, value),
            Self::Shared(text) => {
                let mut next = String::with_capacity(text.len() - r.len() + value.len() + 32);
                next.push_str(&text[..r.start]);
                next.push_str(value);
                next.push_str(&text[r.end..]);
                *self = Self::Editing(next);
            }
        }
    }
}

#[derive(Default)]
pub struct Buffer {
    pub text: Text,
    pub anchor: usize,
    pub head: usize,
    pub marked: Option<Range<usize>>,
    undo: VecDeque<Change>,
    redo: VecDeque<Change>,
    undo_bytes: usize,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Change {
    at: usize,
    removed: String,
    inserted: String,
}
impl Change {
    fn bytes(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

/// In-memory only. A tray transition must not put deleted text in restart.toml.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct History {
    digest: Option<[u8; 32]>,
    undo: VecDeque<Change>,
    redo: VecDeque<Change>,
}

impl Buffer {
    pub(crate) fn history(&self) -> Option<History> {
        use sha2::{Digest, Sha256};
        // Keep oversized histories in the existing editor instead of copying them.
        let has_edits = !self.undo.is_empty() || !self.redo.is_empty();
        if self.marked.is_some()
            || (has_edits && self.text.len() > 4 * 1024 * 1024)
            || self.undo_bytes + self.redo.iter().map(Change::bytes).sum::<usize>() > 256 * 1024
        {
            return None;
        }
        Some(History {
            // Opening a large log without editing it should neither scan its
            // contents on hide nor keep the whole editor resident.
            digest: has_edits.then(|| Sha256::digest(self.text.as_bytes()).into()),
            undo: self.undo.clone(),
            redo: self.redo.clone(),
        })
    }

    pub(crate) fn restore_history(&mut self, history: History) -> bool {
        use sha2::{Digest, Sha256};
        let Some(expected) = history.digest else {
            return history.undo.is_empty() && history.redo.is_empty();
        };
        if expected != <[u8; 32]>::from(Sha256::digest(self.text.as_bytes())) {
            return false;
        }
        self.undo = history.undo;
        self.redo = history.redo;
        self.undo_bytes = self.undo.iter().map(Change::bytes).sum();
        true
    }

    pub fn new(text: &str) -> Self {
        Self {
            text: Text::Editing(text.to_owned()),
            ..Self::default()
        }
    }
    pub fn shared(text: Arc<str>) -> Self {
        Self {
            text: Text::Shared(text),
            ..Self::default()
        }
    }
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.head.max(self.anchor)
    }
    pub fn select(&mut self, range: Range<usize>) {
        self.anchor = range.start;
        self.head = range.end;
        self.marked = None;
    }
    pub fn go(&mut self, p: usize, extend: bool) {
        self.head = p.min(self.text.len());
        self.head = self.text.floor_char_boundary(self.head);
        if !extend {
            self.anchor = self.head
        }
        self.marked = None;
    }
    pub fn line(&self) -> Range<usize> {
        let start = self.text[..self.head].rfind('\n').map_or(0, |p| p + 1);
        let end = self.text[self.head..]
            .find('\n')
            .map_or(self.text.len(), |i| self.head + i);
        start..end
    }
    pub fn step(&self, right: bool, word: bool) -> usize {
        let after = &self.text[self.head..];
        let before = &self.text[..self.head];
        match (right, word) {
            (true, true) => after
                .unicode_word_indices()
                .find(|(i, _)| *i > 0)
                .map_or(self.text.len(), |(i, _)| self.head + i),
            (false, true) => before
                .unicode_word_indices()
                .next_back()
                .map_or(0, |(i, _)| i),
            (true, false) => self.head + after.graphemes(true).next().map_or(0, str::len),
            (false, false) => before
                .grapheme_indices(true)
                .next_back()
                .map_or(0, |(i, _)| i),
        }
    }
    pub fn replace(&mut self, r: Range<usize>, s: &str) {
        let change = Change {
            at: r.start,
            removed: self.text[r.clone()].into(),
            inserted: s.into(),
        };
        self.undo_bytes += change.bytes();
        self.undo.push_back(change);
        // Even a paste larger than the budget must remain undoable.
        while self.undo.len() > 1 && (self.undo.len() > 500 || self.undo_bytes > HISTORY_BYTES) {
            self.undo_bytes -= self.undo.pop_front().unwrap().bytes();
        }
        self.redo.clear();
        let end = r.start + s.len();
        self.text.replace_range(r, s);
        self.go(end, false)
    }
    pub fn insert(&mut self, s: &str) {
        self.replace(self.selection(), s)
    }
    pub fn link(&mut self) {
        let r = self.selection();
        let text = &self.text[r.clone()];
        let url_selected = text.starts_with("https://") || text.starts_with("http://");
        let label = if text.is_empty() || url_selected {
            "Link".to_owned()
        } else {
            text.replace('\\', "\\\\")
                .replace('[', "\\[")
                .replace(']', "\\]")
        };
        let url = if url_selected { text } else { "https://" };
        let value = format!("[{label}]({url})");
        let start = r.start + 1;
        let select = if url_selected {
            start..start + label.len()
        } else {
            let pos = start + label.len() + 2;
            pos..pos + url.len()
        };
        self.replace(r, &value);
        self.select(select);
    }

    pub fn table(&mut self) {
        let r = self.selection();
        if crate::markdown::live::Document::parse(&self.text)
            .intersects_table(&self.text, r.clone())
        {
            return;
        }
        let mut table = String::new();
        if r.start > 0 && !self.text[..r.start].ends_with('\n') {
            table.push('\n');
        }
        table.push_str("| ");
        let start = r.start + table.len();
        table.push_str("Column 1 | Column 2 |\n| --- | --- |\n");
        let selected = &self.text[r.clone()];
        for line in selected.lines().chain(selected.is_empty().then_some("")) {
            let (left, right) = line.split_once('\t').unwrap_or((line, ""));
            table.push_str(&format!(
                "| {} | {} |\n",
                left.replace('|', "\\|"),
                right.replace('|', "\\|")
            ));
        }
        table.push('\n');
        self.replace(r, &table);
        self.select(start..start + "Column 1".len());
    }
    pub fn undo(&mut self, redo: bool) {
        let Some(c) = (if redo { &mut self.redo } else { &mut self.undo }).pop_back() else {
            return;
        };
        let (old, new) = if redo {
            (&c.removed, &c.inserted)
        } else {
            (&c.inserted, &c.removed)
        };
        let range = c.at..c.at.saturating_add(old.len());
        if self.text.get(range.clone()) != Some(old.as_str()) {
            self.undo.clear();
            self.redo.clear();
            self.undo_bytes = 0;
            return;
        }
        self.text.replace_range(range, new);
        self.go(c.at + new.len(), false);
        if redo {
            self.undo_bytes += c.bytes();
            self.undo.push_back(c);
        } else {
            self.undo_bytes -= c.bytes();
            self.redo.push_back(c);
        }
    }
    pub fn wrap(&mut self, marker: &str) {
        let r = self.selection();
        let p = &self.text[r.clone()];
        let (open, close) = if marker == "```" {
            ("```\n", "\n```")
        } else {
            (marker, marker)
        };
        if self.text[..r.start].ends_with(open) && self.text[r.end..].starts_with(close) {
            let start = r.start - open.len();
            let end = start + p.len();
            let inner = p.to_owned();
            self.replace(start..r.end + close.len(), &inner);
            self.select(start..end);
            return;
        }
        let start = r.start + open.len();
        let end = start + p.len();
        self.replace(r, &format!("{open}{p}{close}"));
        self.select(start..end)
    }
    pub fn heading(&mut self, level: usize) {
        let line = self.line();
        let raw = &self.text[line.clone()];
        let hashes = raw.bytes().take_while(|c| *c == b'#').count();
        let old = if (1..=6).contains(&hashes) && raw[hashes..].starts_with(' ') {
            hashes + 1
        } else {
            0
        };
        let prefix = if level == 0 || old == level + 1 {
            String::new()
        } else {
            format!("{} ", "#".repeat(level))
        };
        let offset = self.head.saturating_sub(line.start + old);
        self.replace(line.start..line.start + old, &prefix);
        self.go(line.start + prefix.len() + offset, false);
    }
    pub fn prefix(&mut self, mark: &str) {
        let start = self.line().start;
        let head = self.head;
        if self.text[start..].starts_with(mark) {
            self.replace(start..start + mark.len(), "");
            self.go(head.saturating_sub(mark.len()).max(start), false);
        } else {
            self.replace(start..start, mark);
            self.go(head + mark.len(), false);
        }
    }
    pub fn checklist(&mut self) {
        let start = self.line().start;
        let s = &self.text[start..];
        let indent = s.len() - s.trim_start_matches([' ', '\t']).len();
        let i = start + indent;
        let t = &s[indent..];
        let (len, new) = if t.starts_with("- [ ] ") {
            (6, "- [x] ")
        } else if t.starts_with("- [x] ") || t.starts_with("- [X] ") {
            (6, "- [ ] ")
        } else if t.starts_with("- ") {
            (2, "- [ ] ")
        } else {
            (0, "- [ ] ")
        };
        let head = self.head;
        self.replace(i..i + len, new);
        self.go((head.max(i + len) - len) + new.len(), false)
    }
    pub fn enter(&mut self) {
        let line = self.line();
        let before = &self.text[line.start..self.head];
        if self.selection().is_empty()
            && let Some((len, next)) = list_marker(before)
        {
            if len == before.len() {
                self.replace(line.start..self.head, "");
                return;
            }
            self.insert(&format!("\n{next}"));
            return;
        }
        self.insert("\n")
    }
    pub fn to_utf16(&self, r: Range<usize>) -> Range<usize> {
        let i = self.text[..r.start].encode_utf16().count();
        i..i + self.text[r].encode_utf16().count()
    }
    pub fn bytes(&self, r: Range<usize>) -> Range<usize> {
        utf8(&self.text, r.start)..utf8(&self.text, r.end)
    }
}

pub fn utf8(text: &str, offset: usize) -> usize {
    let mut unit = 0;
    for (i, c) in text.char_indices() {
        unit += c.len_utf16();
        if unit > offset {
            return i;
        }
    }
    text.len()
}

pub fn list_marker(line: &str) -> Option<(usize, String)> {
    let s = line.trim_start_matches([' ', '\t']);
    let pad = &line[..line.len() - s.len()];
    for mark in ["- [ ] ", "- [x] ", "- [X] ", "* ", "- ", "+ "] {
        if s.starts_with(mark) {
            return Some((
                pad.len() + mark.len(),
                format!("{pad}{}", if mark.len() == 6 { "- [ ] " } else { mark }),
            ));
        }
    }
    let (n, _) = s.split_once(". ")?;
    Some((
        pad.len() + n.len() + 2,
        format!("{pad}{}. ", n.parse::<u32>().ok()?.checked_add(1)?),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn views_share_a_clean_document_until_edited() {
        let original: Arc<str> = "📌 café".into();
        let mut b = Buffer::shared(original.clone());
        assert!(Arc::ptr_eq(&original, &b.text.snapshot()));
        b.replace(0..4, "✎");
        assert_eq!(&*original, "📌 café");
        assert_eq!(b.text, "✎ café");
        b.undo(false);
        assert_eq!(b.text, &*original);
    }
    #[test]
    fn tray_preserves_both_history_stacks_only_for_matching_text() {
        let mut b = Buffer::default();
        b.insert("Café");
        b.insert(" 🌱");
        b.undo(false);
        let wire = serde_json::to_vec(&b.history().unwrap()).unwrap();
        let mut changed = Buffer::new("Cafe");
        assert!(!changed.restore_history(serde_json::from_slice(&wire).unwrap()));
        changed.undo(false);
        assert_eq!(changed.text, "Cafe");
        let mut restored = Buffer::new("Café");
        assert!(restored.restore_history(serde_json::from_slice(&wire).unwrap()));
        restored.undo(false);
        assert!(restored.text.is_empty());
        restored.undo(true);
        restored.undo(true);
        assert_eq!(restored.text, "Café 🌱");
    }

    #[test]
    fn tray_can_release_a_large_log_without_edits() {
        let mut b = Buffer::new(&"x".repeat(4 * 1024 * 1024 + 1));
        let history = b.history().unwrap();
        assert!(history.digest.is_none());
        assert!(b.restore_history(history));
        b.insert("a");
        assert!(b.history().is_none());
    }

    #[test]
    fn tray_keeps_an_active_composition_or_large_history_in_memory() {
        let mut b = Buffer::new("test");
        b.marked = Some(0..4);
        assert!(b.history().is_none());
        b.marked = None;
        b.insert(&"x".repeat(256 * 1024 + 1));
        b.undo(false);
        assert!(b.history().is_none());
        b.undo(true);
        assert_eq!(b.text.len(), 256 * 1024 + 5);
    }

    #[test]
    fn history_limits_bytes_and_keeps_the_last_paste() {
        let mut b = Buffer::default();
        b.insert("a");
        b.insert(&"x".repeat(HISTORY_BYTES));
        assert_eq!(b.undo.len(), 1);
        b.undo(false);
        assert_eq!(b.text, "a");
        assert_eq!(b.undo_bytes, 0);
        b.undo(true);
        assert_eq!(b.undo_bytes, HISTORY_BYTES);
        b.undo(false);
        b.insert("b");
        b.undo(true);
        assert_eq!(b.text, "ab");
        assert_eq!(b.undo_bytes, 1);
    }
    #[test]
    fn format_and_unformat() {
        let mut b = Buffer::new("one\né");
        b.select(4..6);
        b.wrap("**");
        assert_eq!(b.text, "one\n**é**");
        b.wrap("**");
        assert_eq!(b.text, "one\né");
        b.prefix("# ");
        assert_eq!(b.text, "one\n# é");
        b.prefix("# ");
        assert_eq!(b.head, b.text.len());
    }
    #[test]
    fn heading_replaces_existing_level() {
        let mut b = Buffer::new("## Cafè");
        b.go(b.text.len(), false);
        b.heading(6);
        assert_eq!(b.text, "###### Cafè");
        b.heading(0);
        assert_eq!(b.text, "Cafè");
        assert_eq!(b.head, b.text.len());
    }
    #[test]
    fn markdown_insertions_preserve_selection_and_undo() {
        let mut b = Buffer::new("Cafè");
        b.select(0..b.text.len());
        b.link();
        assert_eq!(b.text, "[Cafè](https://)");
        assert_eq!(&b.text[b.selection()], "https://");
        b.undo(false);
        assert_eq!(b.text, "Cafè");
        b.select(0..b.text.len());
        b.table();
        assert!(b.text.contains("| Cafè |  |"));
        assert_eq!(&b.text[b.selection()], "Column 1");
        b.undo(false);
        assert_eq!(b.text, "Cafè");
    }

    #[test]
    fn unicode_edit() {
        let mut b = Buffer::new("a👋🏽é");
        b.go(1, false);
        assert_eq!(b.step(true, false), 9);
        let r = b.bytes(1..5);
        assert_eq!(&b.text[r.clone()], "👋🏽");
        assert_eq!(b.to_utf16(r.clone()), 1..5);
        b.replace(r, "🌱");
        b.undo(false);
        assert_eq!(b.text, "a👋🏽é");
        b.undo(true);
        assert_eq!(b.text, "a🌱é");
    }
    #[test]
    fn lists() {
        let mut b = Buffer::default();
        b.insert("  - [x] Item");
        b.enter();
        assert_eq!(b.text, "  - [x] Item\n  - [ ] ");
        b.enter();
        b.insert("9. End");
        b.enter();
        assert!(b.text.ends_with("\n10. "));
        b.insert("Hello");
        b.checklist();
        assert!(b.text.ends_with("- [ ] 10. Hello"));
    }
}
