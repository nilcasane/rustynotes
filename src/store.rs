use crate::config::Session;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

static SERIAL: AtomicU64 = AtomicU64::new(0);
fn serial() -> String {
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

fn move_file(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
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
    atomic_checked(path, data, replace, || Ok(()))
}

fn atomic_checked(
    path: &Path,
    data: &[u8],
    replace: bool,
    check: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let tmp = path.with_file_name(format!(".rustynotes-{}.tmp", serial()));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let result = (|| {
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        check()?;
        move_file(&tmp, path, replace)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[derive(Clone, Debug)]
pub struct Note {
    pub title: String,
    pub body: Arc<str>,
    pub index: Arc<str>,
    pub preview: String,
    // Keep the exact disk representation for optimistic concurrency. Most notes
    // share this allocation with the normalized editor text.
    original: Arc<str>,
    crlf: bool,
    bom: bool,
}
impl Note {
    pub fn from_disk(title: String, raw: String) -> Self {
        let original: Arc<str> = raw.into();
        let bom = original.starts_with('\u{feff}');
        let text = original.strip_prefix('\u{feff}').unwrap_or(&original);
        let crlf = text
            .split_once('\n')
            .is_some_and(|(first, _)| first.ends_with('\r'));
        let body: Arc<str> = if bom || text.contains("\r\n") {
            text.replace("\r\n", "\n").into()
        } else {
            original.clone()
        };
        let preview = body
            .lines()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .chars()
            .take(70)
            .collect();
        let lower = body.to_lowercase();
        Self {
            title,
            index: if lower == *body {
                body.clone()
            } else {
                lower.into()
            },
            preview,
            original,
            body,
            crlf,
            bom,
        }
    }
    fn encode(&self, text: &str) -> String {
        let mut out = if self.bom {
            "\u{feff}".to_owned()
        } else {
            String::new()
        };
        if self.crlf {
            out.push_str(&text.replace('\n', "\r\n"))
        } else {
            out.push_str(text)
        }
        out
    }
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
            "Choose a valid Windows filename (1–230 characters)",
        ));
    }
    Ok(())
}

pub enum Job {
    Load,
    Create(String, Arc<str>),
    Save(Note, Arc<str>),
    Rename(Note, String),
    Trash(Note),
    State(Session),
    Stop,
}
pub enum Reply {
    Loaded(Vec<Note>, Option<String>),
    Created(Note),
    Saved(Note),
    Renamed(String, Note),
    Trashed(String),
    StateError(String),
    Failed(String),
    Stopped,
}
pub struct Store(pub PathBuf);
impl Store {
    fn path(&self, title: &str) -> PathBuf {
        self.0.join(format!("{title}.md"))
    }
    fn load(&self) -> io::Result<Reply> {
        fs::create_dir_all(&self.0)?;
        let mut notes = Vec::new();
        let mut skipped = 0;
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("md"))
            {
                continue;
            }
            let Some(title) = path.file_stem().and_then(|s| s.to_str()) else {
                skipped += 1;
                continue;
            };
            if !entry.file_type()?.is_file() || validate(title).is_err() {
                skipped += 1;
                continue;
            }
            match fs::read_to_string(&path) {
                Ok(raw) => notes.push((
                    entry.metadata()?.modified()?,
                    Note::from_disk(title.into(), raw),
                )),
                Err(_) => skipped += 1,
            }
        }
        notes.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
        Ok(Reply::Loaded(
            notes.into_iter().map(|(_, n)| n).collect(),
            (skipped > 0).then(|| format!("Skipped {skipped} unreadable or unsupported files")),
        ))
    }
    fn check(&self, n: &Note) -> io::Result<PathBuf> {
        validate(&n.title)?;
        let path = self.path(&n.title);
        if !fs::symlink_metadata(&path)?.is_file() || fs::read(&path)? != n.original.as_bytes() {
            return Err(io::Error::other(
                "File changed on disk. Use Ctrl+D to keep your edits in a copy.",
            ));
        }
        Ok(path)
    }
    fn run(&self, job: Job) -> io::Result<Reply> {
        match job {
            Job::Load => self.load(),
            Job::Create(title, body) => {
                let title = if title.is_empty() { "Untitled" } else { &title };
                validate(title)?;
                for count in 1..=10000 {
                    let name = if count == 1 {
                        title.into()
                    } else {
                        format!("{title} {count}")
                    };
                    validate(&name)?;
                    match atomic(&self.path(&name), body.as_bytes(), false) {
                        Ok(()) => {
                            return Ok(Reply::Created(Note::from_disk(name, body.to_string())));
                        }
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                        Err(e) => return Err(e),
                    }
                }
                Err(io::Error::other("Too many duplicate names"))
            }
            Job::Save(n, body) => {
                let raw = n.encode(&body);
                validate(&n.title)?;
                atomic_checked(&self.path(&n.title), raw.as_bytes(), true, || {
                    self.check(&n).map(drop)
                })?;
                Ok(Reply::Saved(Note::from_disk(n.title, raw)))
            }
            Job::Rename(mut n, title) => {
                validate(&title)?;
                move_file(&self.check(&n)?, &self.path(&title), false)?;
                let old = std::mem::replace(&mut n.title, title);
                Ok(Reply::Renamed(old, n))
            }
            Job::Trash(n) => {
                let dir = self.0.join(".trash");
                fs::create_dir_all(&dir)?;
                let dst = dir.join(format!(
                    "{}-{}.md",
                    serial(),
                    n.title.chars().take(100).collect::<String>()
                ));
                move_file(&self.check(&n)?, &dst, false)?;
                Ok(Reply::Trashed(n.title))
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
        let store = Store(dir);
        for job in rx {
            let reply = match job {
                Job::State(state) => {
                    match toml::to_string(&state)
                        .map_err(io::Error::other)
                        .and_then(|s| atomic(&home.join("session.toml"), s.as_bytes(), true))
                    {
                        Ok(()) => continue,
                        Err(e) => Reply::StateError(e.to_string()),
                    }
                }
                Job::Stop => {
                    let _ = out.send_blocking(Reply::Stopped);
                    break;
                }
                j => store
                    .run(j)
                    .unwrap_or_else(|e| Reply::Failed(e.to_string())),
            };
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
    fn mixed_line_endings_and_bom() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        fs::create_dir(&d)?;
        let raw = "\u{feff}one\r\ntwo\n";
        fs::write(s.path("Mixed"), raw)?;
        let n = Note::from_disk("Mixed".into(), raw.into());
        assert_eq!(&*n.body, "one\ntwo\n");
        let Reply::Renamed(_, n) = s.run(Job::Rename(n, "Renamed".into()))? else {
            panic!()
        };
        assert_eq!(fs::read_to_string(s.path("Renamed"))?, raw);
        s.run(Job::Save(n, "ok\n".into()))?;
        assert_eq!(fs::read_to_string(s.path("Renamed"))?, "\u{feff}ok\r\n");
        fs::remove_dir_all(d)
    }
    #[test]
    fn failed_commit_leaves_original() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        fs::create_dir(&d)?;
        let file = d.join("Note.md");
        fs::write(&file, b"safe")?;
        assert!(atomic_checked(&file, b"new", true, || Err(io::Error::other("aborted"))).is_err());
        assert_eq!(fs::read(&file)?, b"safe");
        assert_eq!(fs::read_dir(&d)?.count(), 1);
        fs::remove_dir_all(d)
    }
    #[test]
    fn lifecycle() -> io::Result<()> {
        let d = std::env::temp_dir().join(serial());
        let s = Store(d.clone());
        s.load()?;
        let Reply::Created(n) = s.run(Job::Create("A".into(), "first".into()))? else {
            panic!()
        };
        let Reply::Created(copy) = s.run(Job::Create("A".into(), n.body.clone()))? else {
            panic!()
        };
        assert_eq!(copy.title, "A 2");
        assert!(s.run(Job::Rename(copy.clone(), "A".into())).is_err());
        let Reply::Saved(n) = s.run(Job::Save(n, "second".into()))? else {
            panic!()
        };
        let Reply::Renamed(_, n) = s.run(Job::Rename(n, "B".into()))? else {
            panic!()
        };
        fs::write(s.path("B"), "external")?;
        assert!(s.run(Job::Save(n, "lost".into())).is_err());
        assert_eq!(fs::read_to_string(s.path("B"))?, "external");
        s.run(Job::Trash(copy))?;
        assert_eq!(fs::read_dir(d.join(".trash"))?.count(), 1);
        assert_eq!(fs::read_dir(&d)?.count(), 2);
        fs::remove_dir_all(d)
    }
}
