//! One-shot draft recovery across updates, local rebuilds and removal.
//! Manual edits stay separate from the original file until the user saves.
use crate::store::{self, Note, Store};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

const FILE: &str = "restart.toml";

#[derive(Default, Serialize, Deserialize)]
pub struct Restart {
    pub files: Vec<PathBuf>,
    pub active: Option<PathBuf>,
    pub untitled: bool,
    pub draft: Option<String>,
    pub original: Option<String>,
    pub anchor: usize,
    pub head: usize,
}

impl Restart {
    pub fn save(&self, home: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        // Never replace an unrecovered draft.
        store::atomic(&home.join(FILE), text.as_bytes(), false)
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
        let mut state: Self = toml::from_str(&text).map_err(io::Error::other)?;
        for path in &state.files {
            if notes.iter().any(|n| store::same_path(&n.path, path)) {
                continue;
            }
            match library.open(path) {
                Ok(n) => notes.push(n),
                Err(e) => *warning = Some(format!("Could not reopen {}: {e}", path.display())),
            }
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

    pub fn acknowledge(home: &Path) -> io::Result<()> {
        fs::remove_file(home.join(FILE))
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
        state.save(&home)?;
        assert!(state.save(&home).is_err());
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
        Restart::acknowledge(&home)?;
        assert!(Restart::load(&home, &library, &mut notes, &mut None)?.is_none());
        fs::remove_dir_all(home)
    }
}
