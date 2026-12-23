use crate::store::Note;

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
            let title = score(&n.title.to_lowercase(), &q).map(|s| s + 3500);
            title
                .into_iter()
                .chain(score(&n.index, &q))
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
        Note::from_disk("General".into(), "Héllo world".into()),
        Note::from_disk("Héllo".into(), "".into()),
    ];
    assert_eq!(matches(&notes, "HÉLO"), [1, 0]);
    assert_eq!(matches(&notes, "wrd"), [0]);
    assert!(matches(&notes, "zzz").is_empty());
}
