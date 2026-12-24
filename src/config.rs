use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, PartialEq, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    System,
    Light,
    Dark,
    Black,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub notes_dir: PathBuf,
    pub default_extension: String,
    pub hotkey: String,
    pub theme: Theme,
    pub mica: bool,
    pub startup: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            notes_dir: "Notes".into(),
            default_extension: "txt".into(),
            hotkey: "Ctrl+Alt+N".into(),
            theme: Theme::Auto,
            mica: true,
            startup: false,
        }
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub bounds: Option<[f32; 4]>,
    pub last_note: Option<String>,
    pub sidebar: bool,
    pub pinned: bool,
}

// Keep existing notes, the single-instance lock and the optional startup entry together.
const LEGACY_PROFILE: &str = "HyperNotes";

pub fn profile_name(home: &Path) -> &'static str {
    if home.ends_with(LEGACY_PROFILE) {
        LEGACY_PROFILE
    } else {
        "RustyNotes"
    }
}

pub fn home() -> Result<PathBuf, String> {
    env::var_os("RUSTYNOTES_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let base = PathBuf::from(env::var_os("APPDATA")?);
            let default = base.join("RustyNotes");
            let legacy = base.join(LEGACY_PROFILE);
            if !default.exists() && legacy.join("settings.toml").is_file() {
                Some(legacy)
            } else {
                Some(default)
            }
        })
        .ok_or("APPDATA is unavailable".into())
}

pub fn load(home: &Path) -> Result<(Settings, Session), String> {
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let path = home.join("settings.toml");
    let mut settings: Settings = match fs::read_to_string(&path) {
        Ok(s) => toml::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let defaults = Settings::default();
            crate::store::atomic(
                &path,
                toml::to_string_pretty(&defaults).unwrap().as_bytes(),
                false,
            )
            .map_err(|e| e.to_string())?;
            defaults
        }
        Err(e) => return Err(e.to_string()),
    };
    if settings.notes_dir.as_os_str().is_empty() {
        return Err("Specify a notes_dir in settings.toml".into());
    }
    settings.notes_dir =
        std::path::absolute(home.join(settings.notes_dir)).map_err(|e| e.to_string())?;
    settings.default_extension = settings
        .default_extension
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if !matches!(settings.default_extension.as_str(), "md" | "txt") {
        return Err("default_extension must be md or txt".into());
    }
    let session = fs::read_to_string(home.join("session.toml"))
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default();
    Ok((settings, session))
}

pub fn color(value: &toml::Value) -> Option<u32> {
    let s = value.as_str()?.trim().trim_start_matches('#');
    (s.len() == 6)
        .then(|| u32::from_str_radix(s, 16).ok())
        .flatten()
}
/// Compatibility with older RustyFiles versions that predate look.json.
pub fn legacy_look() -> crate::look::Look {
    let dir = env::var_os("RUSTYFILES_CONFIG_DIR")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("APPDATA").map(|p| PathBuf::from(p).join("rustyfiles")));
    let read = |path: PathBuf| {
        fs::read_to_string(path)
            .ok()?
            .trim_start_matches('\u{feff}')
            .parse::<toml::Table>()
            .ok()
    };
    let t = dir
        .as_ref()
        .and_then(|p| read(p.join("settings.toml")))
        .unwrap_or_default();
    let str_of = |k: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or("").trim();
    let folder = str_of("theme_folder");
    let colors = dir
        .filter(|_| crate::store::validate(folder).is_ok())
        .and_then(|p| read(p.join("themes").join(folder).join("theme.toml")))
        .unwrap_or_default();
    let scale = t
        .get("text_percent")
        .and_then(|v| v.as_integer())
        .filter(|n| *n > 0)
        .unwrap_or(100)
        .clamp(75, 125) as f32
        / 100.;
    crate::look::Look {
        theme: t.get("theme").and_then(|v| v.clone().try_into().ok()),
        accent: t.get("accent_color").and_then(color),
        backdrop: str_of("backdrop").into(),
        font: Some(str_of("font").into()).filter(|s: &String| !s.is_empty()),
        reduce_motion: str_of("animations") == "off",
        legacy: colors,
        scale,
        ..Default::default()
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Request {
    #[default]
    Show,
    Toggle,
    Create(String),
    Open(String, PathBuf),
    Files(Vec<PathBuf>),
    Search(String),
    Quit,
    Restart(u32),
    Uninstall,
    Resident,
    Preferences,
}

#[derive(Default, Debug)]
pub struct Launch {
    pub request: Request,
    pub theme: Option<Theme>,
    pub owner: Option<u32>,
    pub look_path: Option<PathBuf>,
}

pub fn parse(args: Vec<String>) -> Result<Launch, String> {
    parse_at(args, &env::current_dir().map_err(|e| e.to_string())?)
}

pub fn parse_at(args: Vec<String>, cwd: &Path) -> Result<Launch, String> {
    let mut launch = Launch::default();
    let mut args = args
        .into_iter()
        .flat_map(|arg| {
            if let Some((flag, value)) = arg.split_once('=')
                && matches!(flag, "--theme" | "--lang" | "--quit-with")
            {
                vec![flag.to_owned(), value.to_owned()]
            } else {
                vec![arg]
            }
        })
        .peekable();
    let mut action = None;
    while let Some(arg) = args.next() {
        let required = |v: Option<String>| {
            v.filter(|s| !s.starts_with("--"))
                .ok_or_else(|| format!("{arg} needs a value"))
        };
        let cmd = match arg.as_str() {
            "--theme" => {
                launch.theme = Some(match required(args.next())?.as_str() {
                    "black" => Theme::Black,
                    "light" => Theme::Light,
                    "dark" => Theme::Dark,
                    "system" => Theme::System,
                    _ => return Err("Unknown theme".into()),
                });
                continue;
            }
            "--lang" => {
                required(args.next())?;
                continue;
            }
            "--quit-with" => {
                launch.owner = Some(
                    required(args.next())?
                        .parse()
                        .map_err(|_| "Invalid process ID")?,
                );
                continue;
            }
            "--create" | "create" => {
                Request::Create(args.next_if(|s| !s.starts_with("--")).unwrap_or_default())
            }
            "--open" | "open" => {
                let name = required(args.next())?;
                if name.contains(['/', '\\', ':']) {
                    Request::Files(vec![cwd.join(name)])
                } else {
                    Request::Open(name, cwd.to_owned())
                }
            }
            "--search" | "search" => Request::Search(required(args.next())?),
            "--toggle" => Request::Toggle,
            "--quit" => Request::Quit,
            "--prepare-restart" => Request::Restart(
                required(args.next())?
                    .parse()
                    .map_err(|_| "Invalid process ID")?,
            ),
            "--uninstall" => Request::Uninstall,
            "--resident" => Request::Resident,
            "--settings" => Request::Preferences,
            _ if !arg.starts_with('-') => {
                let mut paths = vec![cwd.join(arg)];
                while let Some(p) = args.next_if(|v| !v.starts_with('-')) {
                    paths.push(cwd.join(p))
                }
                Request::Files(paths)
            }
            // Future RustyFiles flags must not open their value as a document.
            _ => {
                if !arg.contains('=') {
                    args.next_if(|v| !v.starts_with('-'));
                }
                continue;
            }
        };
        if action.replace(cmd).is_some() {
            return Err("Choose one command".into());
        }
    }
    launch.request = action.unwrap_or_default();
    Ok(launch)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_notes_default_to_txt_unless_configured() {
        let legacy: Settings = toml::from_str("notes_dir = 'Notes'").unwrap();
        let markdown: Settings = toml::from_str("default_extension = 'md'").unwrap();
        assert_eq!(Settings::default().default_extension, "txt");
        assert_eq!(legacy.default_extension, "txt");
        assert_eq!(markdown.default_extension, "md");
        assert_eq!(
            crate::store::filename("Plan.md", &legacy.default_extension),
            "Plan.md"
        );
    }

    #[test]
    fn open_with_uses_callers_directory() {
        let cwd = Path::new(r"C:\work");
        let args = vec!["one.txt".into(), "café.log".into()];
        assert_eq!(
            parse_at(args, cwd).unwrap().request,
            Request::Files(vec![cwd.join("one.txt"), cwd.join("café.log")])
        );
        assert_eq!(
            parse_at(vec!["--open".into(), r"data\a.csv".into()], cwd)
                .unwrap()
                .request,
            Request::Files(vec![cwd.join(r"data\a.csv")])
        );
    }
    #[test]
    fn unknown_host_flags_are_ignored() {
        let l = parse(
            ["--future", "on", "--other=42", "--theme", "dark"]
                .map(String::from)
                .to_vec(),
        )
        .unwrap();
        assert_eq!(l.request, Request::Show);
        assert_eq!(l.theme, Some(Theme::Dark));
    }

    #[test]
    fn host_and_cli() {
        let l = parse(
            ["--theme", "black", "--open", "Daily log", "--lang", "en-US"]
                .map(String::from)
                .to_vec(),
        )
        .unwrap();
        assert_eq!(l.theme, Some(Theme::Black));
        assert_eq!(
            l.request,
            Request::Open("Daily log".into(), env::current_dir().unwrap())
        );
        assert!(parse(vec!["--search".into()]).is_err());
    }
}
