//! Session snapshots for open files and untitled documents.
//! Manual edits stay separate from the original file until the user saves.
mod delta;
use crate::{
    i18n::{self, Key},
    store::{self, Note, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

const FILE: &str = "restart.toml";
const PENDING: &str = "restart.pending.toml";

/// Only the storage worker writes snapshots. A pending snapshot always wins
/// over the older, locked file, regardless of modification times.
#[derive(Default, PartialEq, Debug)]
pub(crate) enum Recovery {
    #[default]
    New,
    Primary,
    Pending,
    Blocked,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draft {
    #[serde(default)]
    pub library: bool,
    #[serde(default)]
    pub suggest_title: bool,
    pub path: PathBuf,
    pub text: Arc<str>,
    // None denotes an untitled buffer that has no backing file.
    pub original: Option<Arc<str>>,
    pub anchor: usize,
    pub head: usize,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Restart {
    pub files: Vec<PathBuf>,
    pub active: Option<PathBuf>,
    pub drafts: Vec<Draft>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) patches: Vec<delta::Patch>,
    // Also accepts single-document snapshots from earlier builds.
    pub untitled: bool,
    pub draft: Option<String>,
    pub original: Option<String>,
    pub anchor: usize,
    pub head: usize,
}

fn replacement_blocked(error: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION,
    };
    matches!(
        error.raw_os_error().map(|code| code as u32),
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_ACCESS_DENIED)
    )
}

impl Recovery {
    pub fn save(&mut self, home: &Path, snapshot: &Restart) -> io::Result<()> {
        if *self == Self::Blocked {
            // Leave an unreadable session untouched. Once all new edits are
            // on disk, quitting is safe even if that file is still locked.
            if snapshot.drafts.is_empty() && snapshot.draft.is_none() {
                return Ok(());
            }
            return Err(io::Error::other(i18n::t(
                Key::ErrPreviousSessionUnavailable,
            )));
        }
        let disk = snapshot.compact(home)?;
        let text = toml::to_string(&disk).map_err(io::Error::other)?;
        self.commit(home, &text)?;
        if *self == Self::Primary {
            disk.collect_bases(home);
        }
        Ok(())
    }

    fn commit(&mut self, home: &Path, text: &str) -> io::Result<()> {
        let path = home.join(FILE);
        let pending = home.join(PENDING);
        if *self == Self::Pending {
            // Commit the newer data first. If promotion fails, the pending
            // file is still authoritative and safe to restore on startup.
            store::atomic(&pending, text.as_bytes(), true)?;
            if store::move_file(&pending, &path, true).is_ok() {
                *self = Self::Primary;
            }
            return Ok(());
        }
        let replace = *self == Self::Primary;
        store::atomic_checked(&path, text.as_bytes(), |tmp| {
            match store::move_file(tmp, &path, replace) {
                Ok(()) => *self = Self::Primary,
                Err(e) if replace && replacement_blocked(&e) => {
                    // Reuse the already synced temporary file. Never replace
                    // an unknown draft or modify a handle held by another app.
                    store::move_file(tmp, &pending, false)?;
                    *self = Self::Pending;
                }
                Err(e) => return Err(e),
            }
            Ok(())
        })
    }

    pub fn load(
        &mut self,
        home: &Path,
        library: &Store,
        notes: &mut Vec<Note>,
        warning: &mut Option<String>,
    ) -> io::Result<Option<Box<Restart>>> {
        *self = Self::Blocked;
        for (file, slot) in [(PENDING, Self::Pending), (FILE, Self::Primary)] {
            let path = home.join(file);
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => {
                    return Err(io::Error::other(i18n::fmt(
                        Key::ErrRecoveryReadFailed,
                        &[("file", file), ("error", &e.to_string())],
                    )));
                }
            };
            let Some(mut state) = std::str::from_utf8(&bytes)
                .ok()
                .and_then(|text| toml::from_str::<Restart>(text).ok())
            else {
                let backup = format!("restart-{}.toml", store::serial());
                store::move_file(&path, &home.join(&backup), false).map_err(|e| {
                    io::Error::other(i18n::fmt(
                        Key::ErrRecoveryPreserveFailed,
                        &[("file", file), ("error", &e.to_string())],
                    ))
                })?;
                *warning = Some(i18n::fmt(
                    Key::ErrRecoveryUnreadable,
                    &[("backup", &backup)],
                ));
                continue;
            };
            state.expand(home, library).map_err(|e| {
                io::Error::other(i18n::fmt(
                    Key::ErrRecoveryCannot,
                    &[("file", file), ("error", &e.to_string())],
                ))
            })?;
            *self = slot;
            state.restore(library, notes, warning);
            return Ok(Some(Box::new(state)));
        }
        *self = Self::New;
        Ok(None)
    }
}

impl Restart {
    fn restore(&mut self, library: &Store, notes: &mut Vec<Note>, warning: &mut Option<String>) {
        for path in &self.files {
            if notes.iter().any(|n| store::same_path(&n.path, path)) {
                continue;
            }
            let file = if self.active.as_deref() == Some(path) {
                library.open(path)
            } else {
                library.reopen_inactive(path)
            };
            match file {
                Ok(n) => notes.push(n),
                Err(e) => {
                    *warning = Some(i18n::fmt(
                        Key::ErrRecoveryReopenFailed,
                        &[
                            ("path", &path.display().to_string()),
                            ("error", &e.to_string()),
                        ],
                    ));
                }
            }
        }
        let selected = self.active.clone();
        if let Some(n) = notes
            .iter_mut()
            .find(|n| n.deferred && Some(&n.path) == selected.as_ref())
        {
            match library.open(&n.path) {
                Ok(full) => *n = full,
                Err(e) => *warning = Some(format!("{}: {e}", n.title)),
            }
        }
        for mut draft in self.drafts.drain(..) {
            let mut existing = notes.iter_mut().find(|n| {
                !n.scratch && n.external != draft.library && store::same_path(&n.path, &draft.path)
            });
            if let Some(n) = existing.as_deref_mut()
                && n.deferred
                && let Ok(full) = library.open(&n.path)
            {
                *n = full;
            }
            if let Some(n) = existing
                && !n.deferred
            {
                if draft.text == n.body {
                    // A save completed just before the previous checkpoint.
                    continue;
                }
                if draft.original.as_ref() == Some(&n.body) {
                    // Recovery decoded the same baseline from the draft and
                    // the backing file. Keep a single allocation after validation.
                    draft.original = Some(n.body.clone());
                    if draft.library && draft.suggest_title {
                        n.suggest_from(&draft.text);
                    }
                    n.draft = Some(Box::new(draft));
                    continue;
                }
            }
            // Missing, changed or moved into the library: recover without a save target.
            if draft.original.is_some() {
                *warning = Some(i18n::t(Key::ErrRecoveryChanged).to_owned());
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
                self.active = Some(n.path.clone());
            }
            n.suggest_from(&draft.text);
            draft.path = n.path.clone();
            draft.original = None;
            n.draft = Some(Box::new(draft));
            notes.push(n);
        }
        // A missing or externally changed file must never become the new save
        // target of an older draft, even if the notes directory also changed.
        if self.draft.is_some() && !self.untitled {
            let unchanged = notes.iter().any(|n| {
                n.external
                    && Some(&n.path) == self.active.as_ref()
                    && Some(&*n.body) == self.original.as_deref()
            });
            if !unchanged {
                self.untitled = true;
                self.active = None;
                *warning = Some(i18n::t(Key::ErrRecoveryNotSafe).to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    #[test]
    fn restore_defers_even_small_external_files_except_active_and_drafts() -> io::Result<()> {
        let home = std::env::temp_dir().join(store::serial());
        fs::create_dir(&home)?;
        let library = Store(home.join("Notes"));
        let files = ["active.log", "background.log", "draft.log"].map(|name| home.join(name));
        let text = "sample".repeat(4);
        for path in &files {
            fs::write(path, &text)?;
        }
        let mut session = Restart {
            files: files.to_vec(),
            active: Some(files[0].clone()),
            drafts: vec![Draft {
                library: false,
                suggest_title: false,
                path: files[2].clone(),
                original: Some(text.clone().into()),
                text: "pending".into(),
                anchor: 0,
                head: 0,
            }],
            ..Default::default()
        };
        let mut notes = Vec::new();
        let mut warning = None;
        session.restore(&library, &mut notes, &mut warning);
        assert!(warning.is_none());
        assert_eq!(&*notes[0].body, text);
        assert!(notes[1].deferred && notes[1].body.is_empty());
        assert_eq!(&*library.open(&notes[1].path)?.body, text);
        assert_eq!(&*notes[2].body, text);
        assert!(Arc::ptr_eq(
            &notes[2].body,
            notes[2].draft.as_ref().unwrap().original.as_ref().unwrap()
        ));
        assert_eq!(&*notes[2].draft.as_ref().unwrap().text, "pending");
        fs::remove_dir_all(home)
    }

    #[test]
    fn restore_compares_drafts_against_the_entire_file() -> io::Result<()> {
        let home = std::env::temp_dir().join(store::serial());
        fs::create_dir(&home)?;
        let library = Store(home.clone());
        let path = home.join("Large.txt");
        let original = "abc".repeat(6000);
        fs::write(&path, &original)?;
        let mut notes = vec![library.open(&path)?];
        notes[0].unload();
        let mut session = Restart {
            drafts: vec![Draft {
                library: true,
                suggest_title: false,
                path: path.clone(),
                original: Some(original.clone().into()),
                text: "pending".into(),
                anchor: 0,
                head: 0,
            }],
            ..Default::default()
        };
        session.restore(&library, &mut notes, &mut None);
        store::trim_library(&mut notes, None);
        assert_eq!(notes.len(), 1);
        assert!(!notes[0].deferred);
        assert_eq!(&*notes[0].draft.as_ref().unwrap().text, "pending");
        assert_eq!(fs::read_to_string(path)?, original);
        fs::remove_dir_all(home)
    }

    #[test]
    fn manual_library_draft_restores_without_writing_the_note() -> io::Result<()> {
        let home = std::env::temp_dir().join(format!("rustynotes-manual-{}", store::serial()));
        fs::create_dir(&home)?;
        let library = Store(home.clone());
        let path = home.join("Untitled.txt");
        fs::write(&path, "")?;
        let mut notes = vec![library.open(&path)?];
        let mut session = Restart {
            drafts: vec![Draft {
                library: true,
                suggest_title: true,
                path: path.clone(),
                text: "Meeting\nPending".into(),
                original: Some("".into()),
                anchor: 0,
                head: 0,
            }],
            ..Default::default()
        };
        session.restore(&library, &mut notes, &mut None);
        assert_eq!(notes.len(), 1);
        assert_eq!(
            crate::config::Settings::default().display_title(notes[0].proposed_name()),
            "Meeting"
        );
        assert!(notes[0].draft.is_some());
        assert_eq!(fs::read_to_string(path)?, "");
        fs::remove_dir_all(home)
    }

    #[test]
    fn locked_snapshot_survives_restart_and_returns_to_primary() -> io::Result<()> {
        let home = std::env::temp_dir().join(format!("rustynotes-lock-{}", store::serial()));
        fs::create_dir(&home)?;
        let library = Store(home.join("Notes"));
        let mut recovery = Recovery::default();
        let mut session = Restart {
            untitled: true,
            draft: Some("first".into()),
            ..Default::default()
        };
        recovery.save(&home, &session)?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(home.join(FILE))?;
        let first = fs::read(home.join(FILE))?;
        for draft in ["second", "latest 🌍"] {
            session.draft = Some(draft.into());
            recovery.save(&home, &session)?;
            assert_eq!(recovery, Recovery::Pending);
            assert_eq!(fs::read(home.join(FILE))?, first);
        }
        let mut next = Recovery::default();
        let restored = next
            .load(&home, &library, &mut Vec::new(), &mut None)?
            .unwrap();
        assert_eq!(restored.draft, session.draft);
        assert_eq!(next, Recovery::Pending);
        drop(lock);
        next.save(&home, &Restart::default())?;
        assert_eq!(next, Recovery::Primary);
        assert!(!home.join(PENDING).exists());
        let saved = Recovery::default()
            .load(&home, &library, &mut Vec::new(), &mut None)?
            .unwrap();
        assert!(saved.draft.is_none());
        fs::remove_dir_all(home)
    }

    #[test]
    fn unreadable_pending_file_cannot_be_overwritten() -> io::Result<()> {
        let home = std::env::temp_dir().join(format!("rustynotes-unreadable-{}", store::serial()));
        fs::create_dir(&home)?;
        let library = Store(home.join("Notes"));
        let mut recovery = Recovery::default();
        let path = home.join(PENDING);
        fs::write(&path, "draft = 'pending'")?;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)?;
        assert!(
            recovery
                .load(&home, &library, &mut Vec::new(), &mut None)
                .is_err()
        );
        let unsaved = Restart {
            draft: Some("new edits".into()),
            ..Default::default()
        };
        assert!(recovery.save(&home, &unsaved).is_err());
        recovery.save(&home, &Restart::default())?;
        drop(lock);
        assert_eq!(fs::read_to_string(path)?, "draft = 'pending'");
        assert!(!home.join(FILE).exists());
        fs::remove_dir_all(home)
    }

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
        Recovery::default().save(&home, &state)?;
        assert!(Recovery::default().save(&home, &state).is_err());
        let mut notes = Vec::new();
        let loaded = Recovery::default()
            .load(&home, &library, &mut notes, &mut None)?
            .unwrap();
        assert_eq!(loaded.draft, state.draft);
        assert_eq!(loaded.head, 5);
        assert!(!loaded.untitled);
        assert_eq!(fs::read_to_string(&path)?, "original");
        fs::write(&path, "another editor")?;
        let recovered = Recovery::default()
            .load(&home, &library, &mut Vec::new(), &mut None)?
            .unwrap();
        assert!(recovered.untitled);
        assert_eq!(recovered.draft, state.draft);
        assert_eq!(fs::read_to_string(&path)?, "another editor");
        fs::remove_file(home.join(FILE))?;
        assert!(
            Recovery::default()
                .load(&home, &library, &mut notes, &mut None)?
                .is_none()
        );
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
                    library: false,
                    suggest_title: false,
                    path: path.clone(),
                    text: "pending 🌍".into(),
                    original: Some("original".into()),
                    anchor: 0,
                    head: 7,
                },
                Draft {
                    library: false,
                    suggest_title: false,
                    path: "Untitled 2.md".into(),
                    text: "# Heading".into(),
                    original: None,
                    anchor: 2,
                    head: 9,
                },
                Draft {
                    library: false,
                    suggest_title: false,
                    path: "Untitled.txt".into(),
                    text: "third".into(),
                    original: None,
                    anchor: 1,
                    head: 1,
                },
            ],
            ..Default::default()
        };
        let mut recovery = Recovery::default();
        recovery.save(&home, &snapshot)?;
        snapshot.drafts[0].text = "new draft 🌍".into();
        recovery.save(&home, &snapshot)?;
        for _ in 0..2 {
            let mut notes = Vec::new();
            let loaded = Recovery::default()
                .load(&home, &library, &mut notes, &mut None)?
                .unwrap();
            assert_eq!(loaded.active, Some(path.clone()));
            assert_eq!(notes.len(), 3);
            assert_eq!(&*notes[0].draft.as_ref().unwrap().text, "new draft 🌍");
            assert!(notes[1].scratch && notes[1].markdown());
            assert_eq!(notes[1].draft.as_ref().unwrap().head, 9);
            assert_eq!(
                crate::config::Settings::default().display_title(notes[2].proposed_name()),
                "third"
            );
        }
        assert_eq!(fs::read_to_string(&path)?, "original");
        fs::write(&path, "external edit")?;
        let mut notes = Vec::new();
        let recovered = Recovery::default()
            .load(&home, &library, &mut notes, &mut None)?
            .unwrap();
        assert!(notes[0].draft.is_none());
        assert!(notes[1].scratch);
        assert_eq!(recovered.active.as_ref(), Some(&notes[1].path));
        assert_eq!(&*notes[1].draft.as_ref().unwrap().text, "new draft 🌍");
        assert_eq!(fs::read_to_string(&path)?, "external edit");
        fs::remove_dir_all(home)
    }
}
