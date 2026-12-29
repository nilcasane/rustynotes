use super::{Draft, Restart, store};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use similar::{DiffTag, TextDiff};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

const DIR: &str = "draft-bases";

fn digest(text: &str) -> String {
    use std::fmt::Write;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        write!(&mut hash, "{byte:02x}").unwrap();
    }
    hash
}

#[derive(Clone, Serialize, Deserialize)]
struct Edit {
    start: usize,
    end: usize,
    insert: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Patch {
    index: usize,
    base: String,
    result: String,
    edits: Vec<Edit>,
    document: Draft,
}

// Line matching separates distant edits. Trim the unchanged ends of each
// changed block at Unicode boundaries, even for single-line documents.
fn trimmed_edit(a: usize, before: &str, after: &str) -> Edit {
    let prefix = before
        .chars()
        .zip(after.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum::<usize>();
    let suffix = before[prefix..]
        .chars()
        .rev()
        .zip(after[prefix..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum::<usize>();
    Edit {
        start: a + prefix,
        end: a + before.len() - suffix,
        insert: after[prefix..after.len() - suffix].to_owned(),
    }
}

// The common typing case doesn't need two full arrays of line slices or
// a time-limited diff. Fall back for insertions, deletions and broad rewrites.
fn sparse_changes(old: &str, new: &str) -> Option<Vec<Edit>> {
    let mut before = old.split_inclusive('\n');
    let mut after = new.split_inclusive('\n');
    let mut edits = Vec::new();
    let mut offset = 0;
    for line in &mut before {
        let other = after.next()?;
        if line != other {
            if edits.len() == 16 || line.ends_with('\n') != other.ends_with('\n') {
                return None;
            }
            edits.push(trimmed_edit(offset, line, other));
        }
        offset += line.len();
    }
    after.next().is_none().then_some(edits)
}

fn changes(old: &str, new: &str) -> Vec<Edit> {
    if let Some(edits) = sparse_changes(old, new) {
        return edits;
    }
    let diff = TextDiff::configure()
        .timeout(Duration::from_millis(25))
        .diff_lines(old, new);
    let mut edits = Vec::new();
    let (mut a, mut b) = (0, 0);
    for op in diff.ops() {
        let end = a + diff.old_slices()[op.old_range()]
            .iter()
            .map(|s| s.len())
            .sum::<usize>();
        let next = b + diff.new_slices()[op.new_range()]
            .iter()
            .map(|s| s.len())
            .sum::<usize>();
        if op.tag() != DiffTag::Equal {
            edits.push(trimmed_edit(a, &old[a..end], &new[b..next]));
        }
        a = end;
        b = next;
    }
    edits
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        crate::i18n::t(crate::i18n::Key::ErrDamagedDraft),
    )
}

impl Restart {
    pub(super) fn compact(&self, home: &Path) -> io::Result<Self> {
        let mut disk = self.clone();
        let dir = home.join(DIR);
        for (index, mut document) in std::mem::take(&mut disk.drafts).into_iter().enumerate() {
            let Some(original) = document.original.take() else {
                disk.drafts.push(document);
                continue;
            };
            let base = digest(&original);
            let path = dir.join(format!("{base}.z"));
            if !path.try_exists()? {
                fs::create_dir_all(&dir)?;
                let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
                encoder.write_all(original.as_bytes())?;
                store::atomic(&path, &encoder.finish()?, false)?;
            }
            let text = std::mem::take(&mut document.text);
            disk.patches.push(Patch {
                index,
                base,
                result: digest(&text),
                edits: changes(&original, &text),
                document,
            });
        }
        Ok(disk)
    }

    pub(super) fn expand(&mut self, home: &Path, library: &store::Store) -> io::Result<()> {
        for patch in std::mem::take(&mut self.patches) {
            if patch.index > self.drafts.len()
                || patch.base.len() != 64
                || !patch.base.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(invalid());
            }
            let path = home.join(DIR).join(format!("{}.z", patch.base));
            let original = match fs::File::open(path) {
                Ok(file) => {
                    let mut original = String::new();
                    ZlibDecoder::new(file).read_to_string(&mut original)?;
                    original.into()
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    library.open(&patch.document.path)?.body
                }
                Err(e) => return Err(e),
            };
            if digest(&original) != patch.base {
                return Err(invalid());
            }
            let mut text = String::with_capacity(original.len());
            let mut pos = 0;
            for edit in patch.edits {
                if edit.start > edit.end {
                    return Err(invalid());
                }
                text.push_str(original.get(pos..edit.start).ok_or_else(invalid)?);
                text.push_str(&edit.insert);
                pos = edit.end;
            }
            text.push_str(original.get(pos..).ok_or_else(invalid)?);
            if digest(&text) != patch.result {
                return Err(invalid());
            }
            let mut draft = patch.document;
            draft.original = Some(original);
            draft.text = text.into();
            self.drafts.insert(patch.index, draft);
        }
        Ok(())
    }

    // Only collect after publishing the primary snapshot. A locked primary
    // or an unreadable backup can still reference an older base.
    pub(super) fn collect_bases(&self, home: &Path) {
        let Ok(entries) = fs::read_dir(home.join(DIR)) else {
            return;
        };
        let Ok(profile) = fs::read_dir(home) else {
            return;
        };
        for entry in profile {
            let Ok(entry) = entry else { return };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == super::PENDING || (name.starts_with("restart-") && name.ends_with(".toml")) {
                return;
            }
        }
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(hash) = name.to_str().and_then(|n| n.strip_suffix(".z"))
                && hash.len() == 64
                && hash.bytes().all(|b| b.is_ascii_hexdigit())
                && !self.patches.iter().any(|p| p.base == hash)
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restart::{FILE, Recovery};

    #[test]
    fn sparse_edits_track_original_offsets_and_fall_back_for_line_breaks() {
        let edits = sparse_changes("a🌍\nb\nc", "hello\nb\nc!").unwrap();
        assert_eq!(edits.len(), 2);
        assert_eq!((edits[0].start, edits[0].end), (0, 5));
        assert_eq!(edits[1].start, "a🌍\nb\nc".len());
        assert!(sparse_changes("a\nb", "a\nnew\nb").is_none());
        assert!(sparse_changes("a", "a\n").is_none());
    }

    #[test]
    fn small_edits_reuse_one_base_and_clear_after_save() -> io::Result<()> {
        let home = std::env::temp_dir().join(format!("rustynotes-delta-{}", store::serial()));
        fs::create_dir(&home)?;
        let original = format!("a🌍\n{}\nlast", "unchanged line\n".repeat(8192));
        let mut state = Restart {
            drafts: vec![Draft {
                library: false,
                suggest_title: false,
                path: home.join("file.txt"),
                original: Some(original.clone().into()),
                text: original.replace('🌍', "🔥").replace("last", "end").into(),
                anchor: 1,
                head: 5,
            }],
            ..Default::default()
        };
        let mut recovery = Recovery::default();
        let library = store::Store(home.join("Notes"));
        for _ in 0..2 {
            recovery.save(&home, &state)?;
            let raw = fs::read_to_string(home.join(FILE))?;
            assert!(raw.len() < 1024 && !raw.contains("unchanged"));
            assert_eq!(fs::read_dir(home.join(DIR))?.count(), 1);
            let mut session: Restart = toml::from_str(&raw).unwrap();
            session.expand(&home, &library)?;
            assert_eq!(session.drafts[0].text, state.drafts[0].text);
            assert_eq!(session.drafts[0].original, state.drafts[0].original);
            state.drafts[0].text = original.replace("last", "").into();
        }
        let mut damaged: Restart = toml::from_str(&fs::read_to_string(home.join(FILE))?).unwrap();
        damaged.patches[0].edits[0].start = usize::MAX;
        assert!(damaged.expand(&home, &library).is_err());
        let raw = fs::read_to_string(home.join(FILE))?;
        fs::remove_file(fs::read_dir(home.join(DIR))?.next().unwrap()?.path())?;
        fs::write(home.join("file.txt"), "different")?;
        assert!(
            toml::from_str::<Restart>(&raw)
                .unwrap()
                .expand(&home, &library)
                .is_err()
        );
        fs::write(home.join("file.txt"), &original)?;
        let mut recovered: Restart = toml::from_str(&raw).unwrap();
        recovered.expand(&home, &library)?;
        assert_eq!(recovered.drafts[0].text, state.drafts[0].text);
        recovery.save(&home, &recovered)?;
        assert_eq!(fs::read_dir(home.join(DIR))?.count(), 1);
        recovery.save(&home, &Restart::default())?;
        assert_eq!(fs::read_dir(home.join(DIR))?.count(), 0);
        fs::remove_dir_all(home)
    }
}
