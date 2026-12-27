use crate::{
    config::Session,
    document::{self, Format},
    restart::{Draft, Recovery, Restart},
};
use std::{
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW,
};

static SERIAL: AtomicU64 = AtomicU64::new(0);
pub(crate) fn serial() -> String {
    format!(
        "{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    )
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
pub(crate) fn move_file(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    let flags = MOVEFILE_WRITE_THROUGH
        | if replace {
            MOVEFILE_REPLACE_EXISTING
        } else {
            0
        };
    // Both names are terminated and live through the synchronous same-volume move.
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), flags) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub fn atomic(path: &Path, data: &[u8], replace: bool) -> io::Result<()> {
    atomic_checked(path, data, |tmp| move_file(tmp, path, replace))
}

pub(crate) fn atomic_checked(
    path: &Path,
    data: &[u8],
    commit: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let tmp = path.with_file_name(format!(".rustynotes-{}.tmp", serial()));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        commit(&tmp)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[derive(Clone, Debug)]
pub struct Note {
    pub title: String,
    // The on-disk name stays stable while autosaves run. Only new unnamed notes
    // and unsaved scratch documents have a live filename suggestion.
    pub suggested: Option<String>,
    pub body: Arc<str>,
    pub index: Arc<str>,
    pub preview: String,
    pub path: PathBuf,
    pub external: bool,
    pub scratch: bool,
    pub draft: Option<Box<Draft>>,
    pub format: Format,
    original: Option<Arc<[u8]>>,
}
impl Note {
    pub fn from_disk(path: PathBuf, raw: Vec<u8>, external: bool) -> io::Result<Self> {
        let title = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other(crate::i18n::strings().err_invalid_filename))?
            .to_owned();
        let (format, text) = Format::decode(&raw)?;
        let original = (text.as_bytes() != raw).then(|| raw.into());
        let body: Arc<str> = text.into();
        let preview = body
            .lines()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or_default()
            .chars()
            .take(70)
            .collect();
        let lower = body.to_lowercase();
        let index = if lower == *body {
            body.clone()
        } else {
            lower.into()
        };
        Ok(Self {
            title,
            suggested: None,
            path,
            body,
            index,
            preview,
            original,
            format,
            external,
            scratch: false,
            draft: None,
        })
    }
    pub fn scratch(notes: &[Note], ext: &str) -> Self {
        let mut number = 1;
        loop {
            let name = if number == 1 {
                format!("Untitled.{ext}")
            } else {
                format!("Untitled {number}.{ext}")
            };
            if !notes.iter().any(|n| n.title.eq_ignore_ascii_case(&name)) {
                let mut note =
                    Self::from_disk(name.into(), Vec::new(), true).expect("valid empty document");
                note.scratch = true;
                note.suggest_from("");
                note.format = Format::plain();
                return note;
            }
            number += 1;
        }
    }
    pub fn plain_text(&self) -> bool {
        self.path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(OsStr::new("txt")))
    }
    pub fn suggest_from(&mut self, text: &str) {
        let ext = self
            .path
            .extension()
            .and_then(OsStr::to_str)
            .unwrap_or("txt");
        self.suggested = Some(first_line_name(text, ext).unwrap_or_else(|| self.title.clone()));
    }
    pub fn proposed_name(&self) -> &str {
        self.suggested.as_deref().unwrap_or(&self.title)
    }
    pub fn markdown(&self) -> bool {
        document::markdown(&self.path)
    }
    fn bytes(&self) -> &[u8] {
        self.original.as_deref().unwrap_or(self.body.as_bytes())
    }
    pub fn stem(&self) -> &str {
        self.path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&self.title)
    }
}
pub fn same_path(a: &Path, b: &Path) -> bool {
    a == b || a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}
pub fn filename(name: &str, default: &str) -> String {
    let name = if name.is_empty() { "Untitled" } else { name };
    if Path::new(name).extension().is_some() {
        name.to_owned()
    } else {
        format!("{name}.{default}")
    }
}

/// Keep the document's extension even when the heading contains dots.
pub fn first_line_name(text: &str, ext: &str) -> Option<String> {
    // Bound the work per keystroke, even for large single-line documents.
    let text = &text[..text.floor_char_boundary(text.len().min(512))];
    let line = text.split(['\r', '\n']).next()?.trim_start();
    let line = if ext == "md" {
        let heading = line.trim_start_matches('#');
        if heading.starts_with(char::is_whitespace) {
            heading.trim_start()
        } else {
            line
        }
    } else {
        line
    };
    let mut name = String::new();
    let mut separator = false;
    for ch in line.chars().take(80) {
        if ch.is_control() || ch.is_whitespace() || r#"<>:"/\|?*"#.contains(ch) {
            separator = !name.is_empty();
            continue;
        }
        if separator {
            name.push(' ');
        }
        name.push(ch);
        separator = false;
    }
    let stem = name.trim_matches([' ', '.']);
    if stem.is_empty() {
        return None;
    }
    let mut filename = format!("{stem}.{ext}");
    if validate(&filename).is_err() {
        // Reserved Windows device names such as CON and COM1.
        filename.insert(0, '_');
    }
    Some(filename)
}
pub fn validate(title: &str) -> io::Result<()> {
    let base = title
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || (base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|s| s.chars().count() == 1 && "123456789¹²³".contains(s)));
    if title.is_empty()
        || title.trim() != title
        || title.ends_with('.')
        || title.encode_utf16().count() > 230
        || reserved
        || title
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            crate::i18n::strings().err_valid_windows_filename,
        ));
    }
    Ok(())
}

fn library_name(title: &str) -> io::Result<()> {
    validate(title)?;
    if !document::library_file(Path::new(title)) {
        return Err(io::Error::other(
            crate::i18n::strings().err_extension_not_indexed,
        ));
    }
    Ok(())
}

fn markdown_error(e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::AlreadyExists {
        io::Error::other(crate::i18n::strings().err_markdown_exists)
    } else {
        e
    }
}

pub type FolderResult = async_channel::Sender<Result<(), String>>;
pub enum Job {
    ChangeFolder(Box<crate::config::Settings>, PathBuf, FolderResult),
    Load,
    Open(PathBuf),
    SaveAs(PathBuf, Arc<str>, Format),
    MarkdownCopy(Note, Arc<str>),
    Create(String, Arc<str>),
    Save(Note, Arc<str>),
    FinalizeName(Note, String),
    Rename(Note, String),
    Trash(Note),
    State(Session),
    Restart(Session, Box<Restart>),
    Checkpoint(Box<Restart>),
}
pub enum Reply {
    ChangedFolder(PathBuf, Vec<Note>, Option<String>, FolderResult),
    Loaded(Vec<Note>, Option<String>, Option<Box<Restart>>),
    Created(Note),
    Opened(Note),
    OpenFailed(String),
    SavedAs(Note),
    Saved(Note),
    Renamed(PathBuf, Note),
    Trashed(PathBuf),
    StateError(String),
    Failed(String),
    Stopped,
}
pub struct Store(pub PathBuf);
impl Store {
    fn unique_name<T>(
        &self,
        name: String,
        mut write: impl FnMut(PathBuf) -> io::Result<T>,
    ) -> io::Result<T> {
        library_name(&name)?;
        let path = Path::new(&name);
        let stem = path.file_stem().unwrap().to_string_lossy();
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        for count in 1..=10000 {
            let filename = if count == 1 {
                name.clone()
            } else {
                format!("{stem} {count}{ext}")
            };
            validate(&filename)?;
            match write(self.0.join(filename)) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                result => return result,
            }
        }
        Err(io::Error::other(
            crate::i18n::strings().err_too_many_duplicates,
        ))
    }

    fn external(&self, path: &Path) -> bool {
        !path.parent().is_some_and(|p| same_path(p, &self.0)) || !document::library_file(path)
    }
    pub(crate) fn open(&self, path: &Path) -> io::Result<Note> {
        let path = std::path::absolute(path)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file() {
            return Err(io::Error::other(
                crate::i18n::strings().err_select_regular_text,
            ));
        }
        let external = self.external(&path);
        // Avoid allocating an entire large binary dragged in from Explorer.
        let data = if metadata.len() > 8192 {
            let mut file = fs::File::open(&path)?;
            let mut data = Vec::with_capacity(8192);
            Read::by_ref(&mut file).take(8192).read_to_end(&mut data)?;
            Format::check_prefix(&data)?;
            file.read_to_end(&mut data)?;
            data
        } else {
            fs::read(&path)?
        };
        Note::from_disk(path, data, external)
    }
    fn load(&self) -> io::Result<Reply> {
        fs::create_dir_all(&self.0)?;
        let mut notes = Vec::new();
        let mut skipped = 0;
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            let path = entry.path();
            if !document::library_file(&path) {
                continue;
            }
            match self.open(&path) {
                Ok(n) => notes.push((entry.metadata()?.modified()?, n)),
                Err(_) => skipped += 1,
            }
        }
        notes.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
        Ok(Reply::Loaded(
            notes.into_iter().map(|(_, n)| n).collect(),
            (skipped > 0).then(|| crate::i18n::fmt_skipped_files(skipped)),
            None,
        ))
    }
    fn check(&self, n: &Note) -> io::Result<()> {
        let metadata = fs::symlink_metadata(&n.path)?;
        if !metadata.is_file()
            || metadata.len() != n.bytes().len() as u64
            || fs::read(&n.path)? != n.bytes()
        {
            return Err(io::Error::other(
                crate::i18n::strings().err_file_changed_on_disk,
            ));
        }
        Ok(())
    }
    fn save(&self, n: &Note, body: &str, format: Format) -> io::Result<Note> {
        let mut saved = Note::from_disk(n.path.clone(), format.encode(body)?, n.external)?;
        if &*saved.body != body {
            return Err(io::Error::other(
                crate::i18n::strings().err_ambiguous_encoding,
            ));
        }
        // A single line or ASCII-only revision carries no evidence of the original format.
        saved.format = format;
        // A writable parent does not imply write access to this document.
        OpenOptions::new().write(true).open(&n.path)?;
        atomic_checked(&n.path, saved.bytes(), |tmp| {
            self.check(n)?;
            // Replace an existing document, retaining its Windows ACL and alternate streams.
            // Both UTF-16 paths live through the synchronous call. No optional arguments.
            let ok = unsafe {
                ReplaceFileW(
                    wide(&n.path).as_ptr(),
                    wide(tmp).as_ptr(),
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        })?;
        Ok(saved)
    }
    fn run(&self, job: Job) -> io::Result<Reply> {
        match job {
            Job::Load => self.load(),
            Job::Open(path) => Ok(match self.open(&path) {
                Ok(n) => Reply::Opened(n),
                Err(e) => Reply::OpenFailed(format!(
                    "{}: {e}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                )),
            }),
            Job::Create(name, body) => self.unique_name(name, |dest| {
                let n = Note::from_disk(dest, body.as_bytes().to_vec(), false)?;
                atomic(&n.path, n.bytes(), false)?;
                Ok(Reply::Created(n))
            }),
            Job::FinalizeName(mut n, name) => {
                if n.external {
                    return Err(io::Error::other(
                        crate::i18n::strings().err_save_as_external,
                    ));
                }
                self.check(&n)?;
                let dest = self.unique_name(name, |dest| {
                    if n.path != dest {
                        move_file(&n.path, &dest, false)?;
                    }
                    Ok(dest)
                })?;
                n.title = dest.file_name().unwrap().to_string_lossy().into_owned();
                n.suggested = None;
                Ok(Reply::Renamed(std::mem::replace(&mut n.path, dest), n))
            }
            Job::Save(n, body) => {
                if n.scratch {
                    return Err(io::Error::other(
                        crate::i18n::strings().err_choose_filename_save_as,
                    ));
                }
                self.save(&n, &body, n.format).map(Reply::Saved)
            }
            Job::MarkdownCopy(n, body) => {
                let path = n.path.with_extension("md");
                let format = n.format.utf8_copy();
                let mut copy = Note::from_disk(path, format.encode(&body)?, true)?;
                if copy.body != body {
                    return Err(io::Error::other(
                        crate::i18n::strings().err_markdown_copy_preserve,
                    ));
                }
                copy.format = format;
                atomic(&copy.path, copy.bytes(), false).map_err(markdown_error)?;
                Ok(Reply::SavedAs(copy))
            }
            Job::SaveAs(path, body, format) => {
                let path = std::path::absolute(path)?;
                let format = format.utf8_copy();
                let saved = if path.try_exists()? {
                    // The Windows Save As dialog already confirms overwrites. Never replace
                    // a binary file, a symbolic link or a file changed during the write.
                    self.save(&self.open(&path)?, &body, format)?
                } else {
                    let external = self.external(&path);
                    let mut n = Note::from_disk(path, format.encode(&body)?, external)?;
                    n.format = format;
                    atomic(&n.path, n.bytes(), false)?;
                    n
                };
                Ok(Reply::SavedAs(saved))
            }
            Job::Rename(mut n, name) => {
                if n.external {
                    return Err(io::Error::other(
                        crate::i18n::strings().err_save_as_external,
                    ));
                }
                library_name(&name)?;
                self.check(&n)?;
                let dest = self.0.join(&name);
                move_file(&n.path, &dest, false).map_err(|e| {
                    if n.plain_text() && document::markdown(&dest) {
                        markdown_error(e)
                    } else {
                        e
                    }
                })?;
                let old = std::mem::replace(&mut n.path, dest);
                n.title = name;
                Ok(Reply::Renamed(old, n))
            }
            Job::Trash(n) => {
                if n.external {
                    return Err(io::Error::other(
                        crate::i18n::strings().err_external_no_trash,
                    ));
                }
                self.check(&n)?;
                let dir = self.0.join(".trash");
                fs::create_dir_all(&dir)?;
                let dst = dir.join(format!("{}-{}", serial(), n.title));
                move_file(&n.path, &dst, false)?;
                Ok(Reply::Trashed(n.path))
            }
            _ => unreachable!(),
        }
    }
}

pub fn worker(
    home: PathBuf,
    dir: PathBuf,
) -> (std::sync::mpsc::Sender<Job>, async_channel::Receiver<Reply>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (out, events) = async_channel::unbounded();
    std::thread::spawn(move || {
        let mut store = Store(dir);
        let mut initial = true;
        let mut recovery = Recovery::default();
        let persist = |state: Session| {
            let text = toml::to_string(&state).map_err(io::Error::other)?;
            atomic(&home.join("session.toml"), text.as_bytes(), true)
        };
        for job in rx {
            let mut reply = match job {
                Job::ChangeFolder(old, path, done) => {
                    let next = Store(path.clone());
                    let prepare = || -> Result<_, String> {
                        if !path.is_dir() {
                            return Err(crate::i18n::strings().err_choose_notes_folder.into());
                        }
                        let Reply::Loaded(notes, warning, _) =
                            next.load().map_err(|e| e.to_string())?
                        else {
                            unreachable!()
                        };
                        let mut settings = (*old).clone();
                        settings.notes_dir = path.clone();
                        crate::config::save_preferences(&home, &old, &settings)?;
                        Ok((notes, warning))
                    };
                    match prepare() {
                        Ok((notes, warning)) => {
                            store = next;
                            Reply::ChangedFolder(path, notes, warning, done)
                        }
                        Err(e) => {
                            let _ = done.try_send(Err(e.clone()));
                            Reply::Failed(e)
                        }
                    }
                }
                Job::State(state) => match persist(state) {
                    Ok(()) => continue,
                    Err(e) => Reply::StateError(e.to_string()),
                },
                Job::Restart(session, snapshot) => match recovery.save(&home, &snapshot) {
                    Ok(()) => {
                        // Window geometry is secondary to recovering the user's work.
                        let _ = persist(session);
                        let _ = out.send_blocking(Reply::Stopped);
                        break;
                    }
                    Err(e) => Reply::Failed(crate::i18n::fmt_save_for_restart(e)),
                },
                Job::Checkpoint(snapshot) => match recovery.save(&home, &snapshot) {
                    Ok(()) => continue,
                    Err(e) => Reply::StateError(crate::i18n::fmt_preserve_drafts(e)),
                },
                j => store
                    .run(j)
                    .unwrap_or_else(|e| Reply::Failed(e.to_string())),
            };
            if initial && let Reply::Loaded(notes, warning, snapshot) = &mut reply {
                initial = false;
                match recovery.load(&home, &store, notes, warning) {
                    Ok(state) => *snapshot = state,
                    Err(e) => *warning = Some(e.to_string()),
                }
            }
            if out.send_blocking(reply).is_err() {
                break;
            }
        }
    });
    (tx, events)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filenames() {
        for name in [
            "", "..", "a/b", "C:evil", "com1.txt", "Lpt²", "AUX", " a", "a.", "a\nb",
        ] {
            assert!(validate(name).is_err(), "{name}")
        }
        assert!(validate("Résumé 📝").is_ok());
    }
    #[test]
    fn first_line_suggestions() {
        assert_eq!(
            first_line_name("  Reunió:  demà?  \r\ntext", "txt").as_deref(),
            Some("Reunió demà.txt")
        );
        assert_eq!(first_line_name("  \nnext", "txt"), None);
        assert_eq!(first_line_name("CON", "txt").as_deref(), Some("_CON.txt"));
        assert_eq!(
            first_line_name("## Project v1.2\nbody", "md").as_deref(),
            Some("Project v1.2.md")
        );
        assert_eq!(
            first_line_name(&"📝".repeat(150), "txt").unwrap(),
            format!("{}.txt", "📝".repeat(80))
        );
    }

    #[test]
    fn live_name_becomes_a_unique_filename_on_save() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        s.load()?;
        s.run(Job::Create("Plans.txt".into(), "original".into()))?;
        let Reply::Created(mut n) =
            s.run(Job::Create("Untitled.txt".into(), "Plans\nbody".into()))?
        else {
            panic!()
        };
        n.suggest_from("P");
        assert_eq!(
            crate::config::Settings::default().display_title(n.proposed_name()),
            "P"
        );
        n.suggest_from("Plans\nbody");
        assert_eq!(
            crate::config::Settings::default().display_title(n.proposed_name()),
            "Plans"
        );
        assert_eq!(n.title, "Untitled.txt");
        let name = n.proposed_name().to_owned();
        let Reply::Renamed(old, saved) = s.run(Job::FinalizeName(n, name))? else {
            panic!()
        };
        assert!(!old.exists());
        assert!(saved.suggested.is_none());
        assert_eq!(saved.title, "Plans 2.txt");
        assert_eq!(fs::read_to_string(saved.path)?, "Plans\nbody");
        assert_eq!(fs::read_to_string(d.join("Plans.txt"))?, "original");
        fs::remove_dir_all(d)
    }

    #[test]
    fn shared_stem_and_library_extensions() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        s.load()?;
        s.run(Job::Create(filename("Plan", "md"), "markdown".into()))?;
        s.run(Job::Create(filename("Plan.txt", "md"), "plain".into()))?;
        let Reply::Loaded(notes, None, None) = s.load()? else {
            panic!()
        };
        assert_eq!(notes.len(), 2);
        let plain = notes.into_iter().find(|n| !n.markdown()).unwrap();
        assert_eq!(plain.title, "Plan.txt");
        assert_eq!(
            crate::config::Settings::default().display_title(plain.proposed_name()),
            "Plan"
        );
        assert!(s.run(Job::Rename(plain.clone(), "Plan.md".into())).is_err());
        assert_eq!(fs::read_to_string(d.join("Plan.txt"))?, "plain");
        assert!(!plain.external);
        assert!(
            s.run(Job::Rename(plain.clone(), "Plan.unknown".into()))
                .is_err()
        );
        s.run(Job::Trash(plain))?;
        assert_eq!(fs::read_to_string(d.join("Plan.md"))?, "markdown");
        let entry = fs::read_dir(d.join(".trash"))?.next().unwrap()?;
        assert!(entry.file_name().to_string_lossy().ends_with("-Plan.txt"));
        fs::remove_dir_all(d)
    }

    #[test]
    fn markdown_copy_keeps_original_and_never_replaces_existing_file() -> io::Result<()> {
        let dir = std::env::temp_dir().join(serial());
        let store = Store(dir.join("Notes"));
        store.load()?;
        let path = dir.join("a.b.TXT");
        fs::write(&path, "original")?;
        let note = store.open(&path)?;
        assert_eq!(
            crate::config::Settings::default().display_title(note.proposed_name()),
            "a.b"
        );
        let Reply::SavedAs(copy) =
            store.run(Job::MarkdownCopy(note.clone(), "**draft**".into()))?
        else {
            panic!()
        };
        assert_eq!(
            crate::config::Settings::default().display_title(copy.proposed_name()),
            "a.b.md"
        );
        assert!(copy.markdown() && copy.external);
        assert!(store.run(Job::MarkdownCopy(note, "other".into())).is_err());
        assert_eq!(fs::read_to_string(&copy.path)?, "**draft**");
        assert_eq!(fs::read_to_string(path)?, "original");
        fs::remove_dir_all(dir)
    }

    #[test]
    fn standalone_round_trip_and_save_as() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.join("Notes"));
        s.load()?;
        let path = d.join("custom.xyz");
        fs::write(&path, b"caf\xe9\r\n")?;
        let Reply::Opened(n) = s.run(Job::Open(path.clone()))? else {
            panic!()
        };
        assert!(n.external && !n.markdown());
        assert!(s.run(Job::Trash(n.clone())).is_err());
        assert!(s.run(Job::Rename(n.clone(), "new.txt".into())).is_err());
        let Reply::Saved(n) = s.run(Job::Save(n, "ascii".into()))? else {
            panic!()
        };
        let Reply::Saved(n) = s.run(Job::Save(n, "notes\n€".into()))? else {
            panic!()
        };
        assert!(s.run(Job::Save(n.clone(), "🌍".into())).is_err());
        let copy = d.join("README");
        let Reply::SavedAs(new) = s.run(Job::SaveAs(copy.clone(), "notes\n🌍".into(), n.format))?
        else {
            panic!()
        };
        assert!(new.external);
        assert_eq!(fs::read_to_string(&copy)?, "notes\r\n🌍");
        assert_eq!(fs::read(&path)?, b"notes\r\n\x80");
        assert_eq!(fs::read_dir(&s.0)?.count(), 0);
        fs::remove_dir_all(d)
    }

    #[test]
    fn large_text_and_binary_prefixes() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        s.load()?;
        let path = d.join("trace.log");
        let text = format!("{}💬", "a".repeat(8191));
        fs::write(&path, &text)?;
        assert_eq!(&*s.open(&path)?.body, text);
        fs::write(&path, vec![0; 16384])?;
        assert!(s.open(&path).is_err());
        fs::remove_dir_all(d)
    }

    #[test]
    fn binary_files_are_never_replaced() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        s.load()?;
        let path = d.join("picture.txt");
        let binary = b"\x89PNG\r\n\x1a\n";
        fs::write(&path, binary)?;
        assert!(matches!(
            s.run(Job::Open(path.clone()))?,
            Reply::OpenFailed(_)
        ));
        assert!(
            s.run(Job::SaveAs(path.clone(), "data".into(), Format::plain()))
                .is_err()
        );
        assert_eq!(fs::read(&path)?, binary);
        fs::remove_dir_all(d)
    }

    #[test]
    fn mixed_line_endings_and_bom() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        fs::create_dir(&d)?;
        let raw = "\u{feff}one\r\ntwo\n";
        fs::write(d.join("Mixed.md"), raw)?;
        let n = s.open(&d.join("Mixed.md"))?;
        assert_eq!(&*n.body, "one\ntwo\n");
        let Reply::Renamed(_, n) = s.run(Job::Rename(n, "Renamed.md".into()))? else {
            panic!()
        };
        assert_eq!(fs::read_to_string(d.join("Renamed.md"))?, raw);
        s.run(Job::Save(n, "ok\n".into()))?;
        assert_eq!(fs::read_to_string(d.join("Renamed.md"))?, "\u{feff}ok\r\n");
        fs::remove_dir_all(d)
    }
    #[test]
    fn failed_commit_leaves_original() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        fs::create_dir(&d)?;
        let file = d.join("Note.md");
        fs::write(&file, b"safe")?;
        assert!(atomic_checked(&file, b"new", |_| Err(io::Error::other("aborted"))).is_err());
        assert_eq!(fs::read(&file)?, b"safe");
        assert_eq!(fs::read_dir(&d)?.count(), 1);
        fs::remove_dir_all(d)
    }
    #[test]
    fn lifecycle() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        s.load()?;
        let Reply::Created(n) = s.run(Job::Create("A.md".into(), "first".into()))? else {
            panic!()
        };
        let Reply::Created(copy) = s.run(Job::Create("A.md".into(), n.body.clone()))? else {
            panic!()
        };
        assert_eq!(copy.title, "A 2.md");
        assert!(s.run(Job::Rename(copy.clone(), "A.md".into())).is_err());
        let Reply::Saved(n) = s.run(Job::Save(n, "second".into()))? else {
            panic!()
        };
        let Reply::Renamed(_, n) = s.run(Job::Rename(n, "B.md".into()))? else {
            panic!()
        };
        fs::write(d.join("B.md"), "external")?;
        assert!(s.run(Job::Save(n, "lost".into())).is_err());
        assert_eq!(fs::read_to_string(d.join("B.md"))?, "external");
        s.run(Job::Trash(copy))?;
        assert_eq!(fs::read_dir(d.join(".trash"))?.count(), 1);
        assert_eq!(fs::read_dir(&d)?.count(), 2);
        fs::remove_dir_all(d)
    }
}
