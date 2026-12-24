//! Session snapshots for open files and untitled documents.
//! Manual edits stay separate from the original file until the user saves.
use crate::store::{self, Note, Store};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

const FILE: &str = "restart.toml";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    pub path: PathBuf,
    pub text: Arc<str>,
    // None denotes an untitled buffer that has no backing file.
    pub original: Option<Arc<str>>,
    pub anchor: usize,
    pub head: usize,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Restart {
    pub files: Vec<PathBuf>,
    pub active: Option<PathBuf>,
    pub drafts: Vec<Draft>,
    // Also accepts single-document snapshots from earlier builds.
    pub untitled: bool,
    pub draft: Option<String>,
    pub original: Option<String>,
    pub anchor: usize,
    pub head: usize,
}

impl Restart {
    pub fn save(&self, home: &Path, replace: bool) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        store::atomic(&home.join(FILE), text.as_bytes(), replace)
    }

    pub fn load(
        home: &Path,
        library: &Store,
        notes: &mut Vec<Note>,
        warning: &mut Option<String>,
    ) -> io::Result<Option<Box<Self>>> {
        let text = match fs::read_to_string(home.join(FILE)) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut state: Self =
            toml::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        for path in &state.files {
            if notes.iter().any(|n| store::same_path(&n.path, path)) {
                continue;
            }
            match library.open(path) {
                Ok(n) => notes.push(n),
                Err(e) => *warning = Some(format!("Could not reopen {}: {e}", path.display())),
            }
        }
        let selected = state.active.clone();
        for mut draft in state.drafts.drain(..) {
            let existing = notes
                .iter_mut()
                .find(|n| n.external && !n.scratch && store::same_path(&n.path, &draft.path));
            if let Some(n) = existing {
                if draft.text == n.body {
                    // A save completed just before the previous checkpoint.
                    continue;
                }
                if draft.original.as_ref() == Some(&n.body) {
                    n.draft = Some(Box::new(draft));
                    continue;
                }
            }
            // Missing, changed or moved into the library: recover without a save target.
            if draft.original.is_some() {
                *warning = Some("The original changed or is unavailable. Recovered edits as an untitled document.".into());
            }
            let ext = if crate::document::markdown(&draft.path) {
                "md"
            } else {
                "txt"
            };
            let mut n = Note::scratch(notes, ext);
            if draft.original.is_none()
                && let Some(title) = draft.path.to_str()
                && draft.path.file_name() == Some(draft.path.as_os_str())
                && !notes
                    .iter()
                    .any(|other| other.title.eq_ignore_ascii_case(title))
            {
                n.title = title.to_owned();
                n.path = draft.path.clone();
            }
            if selected.as_ref() == Some(&draft.path) {
                state.active = Some(n.path.clone());
            }
            n.suggest_from(&draft.text);
            draft.path = n.path.clone();
            draft.original = None;
            n.draft = Some(Box::new(draft));
            notes.push(n);
        }
        // A missing or externally changed file must never become the new save
        // target of an older draft, even if the notes directory also changed.
        if state.draft.is_some() && !state.untitled {
            let unchanged = notes.iter().any(|n| {
                n.external
                    && Some(&n.path) == state.active.as_ref()
                    && Some(&*n.body) == state.original.as_deref()
            });
            if !unchanged {
                state.untitled = true;
                state.active = None;
                *warning = Some(
                    "Could not safely restore the original. Your edits opened as a new document."
                        .into(),
                );
            }
        }
        Ok(Some(Box::new(state)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_preserves_draft_without_overwriting_external_file() -> io::Result<()> {
        let home = std::env::temp_dir().join(format!("rustynotes-restart-{}", std::process::id()));
        fs::create_dir(&home)?;
        let library = Store(home.join("Notes"));
        let path = home.join("example.log");
        fs::write(&path, "original")?;
        let state = Restart {
            active: Some(path.clone()),
            files: vec![path.clone()],
            original: Some("original".into()),
            draft: Some("text\n🌍".into()),
            head: 5,
            ..Default::default()
        };
        state.save(&home, false)?;
        assert!(state.save(&home, false).is_err());
        let mut notes = Vec::new();
        let loaded = Restart::load(&home, &library, &mut notes, &mut None)?.unwrap();
        assert_eq!(loaded.draft, state.draft);
        assert_eq!(loaded.head, 5);
        assert!(!loaded.untitled);
        assert_eq!(fs::read_to_string(&path)?, "original");
        fs::write(&path, "another editor")?;
        let recovered = Restart::load(&home, &library, &mut Vec::new(), &mut None)?.unwrap();
        assert!(recovered.untitled);
        assert_eq!(recovered.draft, state.draft);
        assert_eq!(fs::read_to_string(&path)?, "another editor");
        fs::remove_file(home.join(FILE))?;
        assert!(Restart::load(&home, &library, &mut notes, &mut None)?.is_none());
        fs::remove_dir_all(home)
    }

    #[test]
    fn pending_files_and_untitled_buffers_survive_multiple_launches() -> io::Result<()> {
        let home = std::env::temp_dir().join(format!("rustynotes-drafts-{}", std::process::id()));
        fs::create_dir(&home)?;
        let library = Store(home.join("Notes"));
        let path = home.join("source.txt");
        fs::write(&path, "original")?;
        let mut snapshot = Restart {
            active: Some(path.clone()),
            files: vec![path.clone()],
            drafts: vec![
                Draft {
                    path: path.clone(),
                    text: "pending 🌍".into(),
                    original: Some("original".into()),
                    anchor: 0,
                    head: 7,
                },
                Draft {
                    path: "Untitled 2.md".into(),
                    text: "# Heading".into(),
                    original: None,
                    anchor: 2,
                    head: 9,
                },
                Draft {
                    path: "Untitled.txt".into(),
                    text: "third".into(),
                    original: None,
                    anchor: 1,
                    head: 1,
                },
            ],
            ..Default::default()
        };
        snapshot.save(&home, false)?;
        snapshot.drafts[0].text = "new draft 🌍".into();
        snapshot.save(&home, true)?;
        for _ in 0..2 {
            let mut notes = Vec::new();
            let loaded = Restart::load(&home, &library, &mut notes, &mut None)?.unwrap();
            assert_eq!(loaded.active, Some(path.clone()));
            assert_eq!(notes.len(), 3);
            assert_eq!(&*notes[0].draft.as_ref().unwrap().text, "new draft 🌍");
            assert!(notes[1].scratch && notes[1].markdown());
            assert_eq!(notes[1].draft.as_ref().unwrap().head, 9);
            assert_eq!(notes[2].display_title(), "third");
        }
        assert_eq!(fs::read_to_string(&path)?, "original");
        fs::write(&path, "external edit")?;
        let mut notes = Vec::new();
        let recovered = Restart::load(&home, &library, &mut notes, &mut None)?.unwrap();
        assert!(notes[0].draft.is_none());
        assert!(notes[1].scratch);
        assert_eq!(recovered.active.as_ref(), Some(&notes[1].path));
        assert_eq!(&*notes[1].draft.as_ref().unwrap().text, "new draft 🌍");
        assert_eq!(fs::read_to_string(&path)?, "external edit");
        fs::remove_dir_all(home)
    }
}
