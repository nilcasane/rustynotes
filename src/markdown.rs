pub mod live;
mod preview;
use crate::edit::list_marker;
pub(crate) use preview::web_url;
pub use preview::{Block, Line, Preview};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Kind {
    #[default]
    Plain,
    Heading,
    Strong,
    Emphasis,
    Marker,
    Code,
    Done,
    Link,
}
pub type Span = (Range<usize>, Kind);

pub fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut fence = None;
    let mut offset = 0;
    for line in text.split('\n') {
        let start = offset;
        offset += line.len() + 1;
        let s = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|mark| s.starts_with(mark));
        if let Some(close) = fence {
            if marker == Some(close) {
                fence = None;
            }
            out.push((start..start + line.len(), Kind::Code));
            continue;
        }
        if marker.is_some() {
            fence = marker;
            out.push((start..start + line.len(), Kind::Code));
            continue;
        }
        let hashes = s.bytes().take_while(|c| *c == b'#').count();
        let mut i = 0;
        let mut base = Kind::Plain;
        if (1..=6).contains(&hashes) && s[hashes..].starts_with(' ') {
            i = line.len() - s.len() + hashes;
            base = Kind::Heading;
        } else if let Some((len, _)) = list_marker(line) {
            i = len;
            if s.starts_with("- [x] ") || s.starts_with("- [X] ") {
                base = Kind::Done
            }
        }
        if i > 0 {
            out.push((start..start + i, Kind::Marker))
        }
        let mut plain = i;
        while i < line.len() {
            let rest = &line[i..];
            let Some((delim, kind)) = [
                ("`", Kind::Code),
                ("**", Kind::Strong),
                ("__", Kind::Strong),
                ("*", Kind::Emphasis),
                ("_", Kind::Emphasis),
            ]
            .into_iter()
            .find(|(d, _)| rest.starts_with(d)) else {
                i += rest.chars().next().unwrap().len_utf8();
                continue;
            };
            let j = i + delim.len();
            if !line[..i].ends_with('\\')
                && let Some(n) = line[j..].find(delim)
                && n > 0
            {
                if plain < i {
                    out.push((start + plain..start + i, base))
                }
                out.push((start + i..start + j, Kind::Marker));
                out.push((start + j..start + j + n, kind));
                i = j + n + delim.len();
                out.push((start + j + n..start + i, Kind::Marker));
                plain = i;
            } else {
                i = j
            }
        }
        if plain < line.len() {
            out.push((start + plain..start + line.len(), base))
        }
    }
    out
}

#[test]
fn formatting_is_ordered() {
    let text = "# Héllo\n- [x] done\n**bold** and *italic*\n```rs\n*raw*\n```";
    let parts = spans(text);
    for pair in parts.windows(2) {
        assert!(pair[0].0.end <= pair[1].0.start)
    }
    for (word, kind) in [
        (" Héllo", Kind::Heading),
        ("done", Kind::Done),
        ("bold", Kind::Strong),
        ("italic", Kind::Emphasis),
        ("*raw*", Kind::Code),
    ] {
        assert!(
            parts
                .iter()
                .any(|(r, k)| *k == kind && &text[r.clone()] == word)
        );
    }
}
