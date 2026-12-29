use crate::store::{Note, Store};
use std::{path::PathBuf, sync::Arc};

// Keep byte offsets in the original document, even for case mappings like İ.
pub fn find(
    text: &str,
    query: &str,
    selection: std::ops::Range<usize>,
    previous: bool,
) -> Option<std::ops::Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let query = query.to_lowercase();
    let test = |(i, _): (usize, char)| {
        let mut wanted = query.chars();
        let mut end = i;
        for ch in text[i..].chars() {
            for c in ch.to_lowercase() {
                if wanted.next() != Some(c) {
                    return None;
                }
            }
            end += ch.len_utf8();
            if wanted.as_str().is_empty() {
                return Some(i..end);
            }
        }
        None
    };
    if previous {
        text.char_indices()
            .rev()
            .filter_map(test)
            .find(|r| r.end <= selection.start)
            .or_else(|| text.char_indices().rev().find_map(test))
    } else {
        text.char_indices()
            .filter(|(i, _)| *i >= selection.end)
            .find_map(test)
            .or_else(|| text.char_indices().find_map(test))
    }
}

#[test]
fn find_wraps() {
    let text = "ÀB 🌿 àb";
    let first = find(text, "àB", 0..0, false).unwrap();
    let last = find(text, "Àb", first.clone(), false).unwrap();
    assert_eq!(&text[last.clone()], "àb");
    assert_eq!(find(text, "Àb", last, false), Some(first.clone()));
    assert_eq!(&text[find(text, "àb", first, true).unwrap()], "àb");
}

// Prefer exact substrings, then short gaps between successive query characters.
pub fn score(text: &str, query: &str) -> Option<usize> {
    if query.is_empty() {
        return Some(0);
    }
    if let Some(i) = text.find(query) {
        return Some(10_000 + 1000usize.saturating_sub(i));
    }
    let mut rest = text;
    let mut gaps = 0;
    for c in query.chars() {
        let i = rest.find(c)?;
        gaps += i;
        rest = &rest[i + c.len_utf8()..];
    }
    Some(9000usize.saturating_sub(gaps))
}

enum Source {
    Memory(Arc<str>),
    File(PathBuf),
}

// Keep only shared strings and paths across threads. Never send editor state or
// retain a second, lowercased copy of every document in the library.
pub struct Query {
    needle: String,
    hits: Vec<(std::cmp::Reverse<usize>, usize)>,
    pending: Vec<(usize, Source)>,
}

impl Query {
    pub fn new(notes: &[Note], query: &str, editing: Option<(usize, &str)>) -> Self {
        let needle = query.trim().to_lowercase();
        let mut hits = Vec::new();
        let mut pending = Vec::new();
        for (i, n) in notes.iter().enumerate() {
            if let Some(rank) = score(&n.proposed_name().to_lowercase(), &needle) {
                hits.push((std::cmp::Reverse(rank + 3500), i));
            }
            let source = if let Some((_, text)) = editing.filter(|(active, _)| *active == i) {
                Source::Memory(text.into())
            } else if let Some(d) = &n.draft {
                Source::Memory(d.text.clone())
            } else if n.deferred {
                Source::File(n.path.clone())
            } else {
                Source::Memory(n.body.clone())
            };
            pending.push((i, source));
        }
        hits.sort_unstable();
        Self {
            needle,
            hits,
            pending,
        }
    }

    pub fn titles(&self) -> Vec<usize> {
        self.hits.iter().map(|&(_, i)| i).collect()
    }

    pub fn run(mut self, store: &Store, cancelled: impl Fn() -> bool) -> Vec<usize> {
        let mut ranks = vec![None; self.pending.len()];
        for (rank, i) in self.hits {
            ranks[i] = Some(rank.0);
        }
        for (i, source) in self.pending {
            if cancelled() {
                return Vec::new();
            }
            if ranks[i].is_some_and(|rank| rank >= 11000) {
                continue;
            }
            let text = match source {
                Source::Memory(body) => body,
                Source::File(path) => match store.open(&path) {
                    Ok(n) => n.body,
                    Err(_) => continue,
                },
            };
            ranks[i] = ranks[i].max(score(&text.to_lowercase(), &self.needle));
        }
        self.hits = ranks
            .into_iter()
            .enumerate()
            .filter_map(|(i, rank)| Some((std::cmp::Reverse(rank?), i)))
            .collect();
        self.hits.sort_unstable();
        self.hits.into_iter().map(|(_, i)| i).collect()
    }
}

#[test]
fn ranking() {
    let notes = [
        Note::from_disk("General.txt".into(), "Héllo world".into(), false).unwrap(),
        Note::from_disk("Héllo.md".into(), vec![], false).unwrap(),
    ];
    let search = |q| Query::new(&notes, q, None).run(&Store(PathBuf::new()), || false);
    assert_eq!(search("HÉLO"), [1, 0]);
    assert_eq!(search("wrd"), [0]);
    assert!(search("zzz").is_empty());
}
