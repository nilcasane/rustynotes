//! Return to the small native tray after the last GPUI window is gone.
//! The editor's recoverable contents use the normal draft checkpoint. Only
//! transient state travels through private pipes, never arguments or files.
use crate::{
    config::{MarkdownView, Session, Settings, Theme},
    edit::History,
};
use std::{
    io::{self, Read, Write},
    path::PathBuf,
    process::{ChildStdin, Command, Stdio},
};

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) enum QueryKind {
    Search,
    Find,
    Commands,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Query {
    pub kind: QueryKind,
    pub text: String,
    pub anchor: usize,
    pub head: usize,
    pub history: History,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Resume {
    pub settings: Settings,
    pub session: Session,
    pub path: Option<PathBuf>,
    pub blank_files: Vec<PathBuf>,
    pub history: History,
    pub query: Option<Query>,
    pub last_find: String,
    pub suggested: Option<String>,
    pub view: MarkdownView,
    pub last_editor: MarkdownView,
    pub language: Option<String>,
    pub theme: Theme,
    pub look: Option<PathBuf>,
}

const PARENT: &str = "RUSTYNOTES_TRAY_PARENT";
const MAX_TRANSFER: u32 = 512 * 1024;

pub fn parent() -> Option<u32> {
    let pid = std::env::var(PARENT).ok()?;
    // The marker is private to this start. Never propagate it to a child.
    // SAFETY: startup on Windows, before starting any threads.
    unsafe { std::env::remove_var(PARENT) };
    pid.parse().ok()
}

// Dropping the pipe before commit sends EOF and cancels the standby process.
pub struct Standby(ChildStdin);

impl Standby {
    pub fn prepare(resume: Resume) -> io::Result<Self> {
        let data = serde_json::to_vec(&resume)?;
        if data.len() > MAX_TRANSFER as usize {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut child = Command::new(std::env::current_exe()?)
            .arg("--resident")
            .env(PARENT, std::process::id().to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(&(data.len() as u32).to_le_bytes())?;
        pipe.write_all(&data)?;
        let mut reply = [0];
        child.stdout.take().unwrap().read_exact(&mut reply)?;
        if reply != [1] {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self(pipe))
    }

    pub fn commit(mut self) -> bool {
        self.0.write_all(&[1]).is_ok()
    }
}

// Called only after checking the profile owner and executable. At this
// point the successor also holds the profile mutex, but owns no UI or files.
pub fn receive() -> io::Result<Resume> {
    let mut pipe = io::stdin().lock();
    let mut size = [0; 4];
    pipe.read_exact(&mut size)?;
    let len = u32::from_le_bytes(size);
    if len > MAX_TRANSFER {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = vec![0; len as usize];
    pipe.read_exact(&mut data)?;
    let resume = serde_json::from_slice(&data)?;
    let mut output = io::stdout().lock();
    output.write_all(&[1])?;
    output.flush()?;
    let mut commit = [0];
    pipe.read_exact(&mut commit)?;
    if commit != [1] {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(resume)
}
