use crate::store::Note;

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

pub fn matches(notes: &[Note], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return (0..notes.len()).collect();
    }
    let mut results: Vec<_> = notes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let title = score(&n.proposed_name().to_lowercase(), &q).map(|s| s + 3500);
            let content = match &n.draft {
                Some(draft) => score(&draft.text.to_lowercase(), &q),
                None => score(&n.index, &q),
            };
            title
                .into_iter()
                .chain(content)
                .max()
                .map(|rank| (std::cmp::Reverse(rank), i))
        })
        .collect();
    results.sort_unstable();
    results.into_iter().map(|(_, i)| i).collect()
}

#[test]
fn ranking() {
    let notes = [
        Note::from_disk("General.txt".into(), "Héllo world".into(), false).unwrap(),
        Note::from_disk("Héllo.md".into(), vec![], false).unwrap(),
    ];
    assert_eq!(matches(&notes, "HÉLO"), [1, 0]);
    assert_eq!(matches(&notes, "wrd"), [0]);
    assert!(matches(&notes, "zzz").is_empty());
}
