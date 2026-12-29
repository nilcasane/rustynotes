use crate::i18n::{self, Key};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_HOTKEY: &str = "Win+Shift+N";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarkdownView {
    #[default]
    Live,
    Source,
    Preview,
}
impl MarkdownView {
    pub const ALL: [Self; 3] = [Self::Live, Self::Source, Self::Preview];

    pub fn label(self) -> &'static str {
        i18n::t(match self {
            Self::Live => Key::ViewLive,
            Self::Source => Key::ViewSource,
            Self::Preview => Key::ViewPreview,
        })
    }
}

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

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorOptions {
    pub toolbar: bool,
    pub text_toolbar: bool,
    pub status_bar: bool,
    pub note_previews: bool,
    pub table_controls: bool,
    pub slash_commands: bool,
    pub continue_lists: bool,
    pub clickable_tasks: bool,
    pub source_highlighting: bool,
    pub indent_with_spaces: bool,
}
impl EditorOptions {
    const fn uniform(enabled: bool) -> Self {
        Self {
            toolbar: enabled,
            text_toolbar: enabled,
            status_bar: enabled,
            note_previews: enabled,
            table_controls: enabled,
            slash_commands: enabled,
            continue_lists: enabled,
            clickable_tasks: enabled,
            source_highlighting: enabled,
            indent_with_spaces: enabled,
        }
    }
}
impl Default for EditorOptions {
    fn default() -> Self {
        Self::uniform(true)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub simple_editor: bool,
    pub editor: EditorOptions,
    pub notes_dir: PathBuf,
    pub default_extension: String,
    pub markdown_view: MarkdownView,
    pub hide_default_extension: bool,
    pub hide_all_extensions: bool,
    pub hotkey: String,
    pub hotkey_enabled: bool,
    pub shortcuts: std::collections::BTreeMap<String, String>,
    pub theme: Theme,
    pub language: String,
    pub mica: bool,
    pub startup: bool,
    pub minimize_to_tray_on_close: bool,
    pub autosave: bool,
}
impl Settings {
    pub fn editor_options(&self) -> EditorOptions {
        if self.simple_editor {
            EditorOptions::uniform(false)
        } else {
            self.editor
        }
    }
    pub fn editor_view(&self) -> MarkdownView {
        if self.simple_editor {
            MarkdownView::Source
        } else {
            self.markdown_view
        }
    }
    pub fn display_title<'a>(&self, name: &'a str) -> &'a str {
        let path = Path::new(name);
        if self.hide_all_extensions
            || (self.hide_default_extension
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(&self.default_extension)))
        {
            return path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
        }
        name
    }

    pub fn global_key(&self) -> &str {
        if self.hotkey_enabled {
            &self.hotkey
        } else {
            ""
        }
    }
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            notes_dir: "Notes".into(),
            simple_editor: false,
            editor: EditorOptions::default(),
            default_extension: "txt".into(),
            markdown_view: MarkdownView::Live,
            hide_default_extension: true,
            hide_all_extensions: false,
            hotkey: DEFAULT_HOTKEY.into(),
            hotkey_enabled: true,
            shortcuts: Default::default(),
            theme: Theme::Auto,
            language: "auto".into(),
            mica: true,
            startup: false,
            minimize_to_tray_on_close: true,
            autosave: true,
        }
    }
}

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub bounds: Option<[f32; 4]>,
    pub last_note: Option<String>,
    pub sidebar: bool,
    pub sidebar_width: Option<f32>,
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
        .ok_or_else(|| i18n::t(Key::ErrAppdataUnavailable).to_owned())
}

pub fn load(home: &Path) -> Result<(Settings, Session), String> {
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let path = home.join("settings.toml");
    let settings: Settings = match fs::read_to_string(&path) {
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
    let settings = normalize(home, settings)?;
    let session = fs::read_to_string(home.join("session.toml"))
        .ok()
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default();
    Ok((settings, session))
}

fn normalize(home: &Path, mut settings: Settings) -> Result<Settings, String> {
    if let Some(binding) = settings.shortcuts.remove("Toggle heading") {
        settings
            .shortcuts
            .entry("Heading 1".into())
            .or_insert(binding);
    }
    if settings.hotkey.is_empty() {
        settings.hotkey_enabled = false;
        settings.hotkey = DEFAULT_HOTKEY.into();
    } else if settings.hotkey.eq_ignore_ascii_case("Shift+Win+N") {
        settings.hotkey = DEFAULT_HOTKEY.into();
    }
    if settings.notes_dir.as_os_str().is_empty() {
        return Err(i18n::t(Key::ErrSpecifyNotesDir).to_owned());
    }
    settings.notes_dir =
        std::path::absolute(home.join(settings.notes_dir)).map_err(|e| e.to_string())?;
    settings.language = i18n::preference_code(&settings.language).into();
    settings.default_extension = settings
        .default_extension
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if !matches!(settings.default_extension.as_str(), "md" | "txt") {
        return Err(i18n::t(Key::ErrDefaultExtInvalid).to_owned());
    }
    Ok(settings)
}

pub fn apply_preferences(home: &Path, old: &Settings, new: &Settings) -> Result<(), String> {
    save_preferences(home, old, new)?;
    if old.startup != new.startup && env::var_os("RUSTYNOTES_HOME").is_none() {
        let marker = home.join(".startup");
        let update = || -> std::io::Result<()> {
            if new.startup {
                fs::write(&marker, [])?;
                if let Err(e) = crate::windows::enable_startup(home) {
                    let _ = fs::remove_file(&marker);
                    return Err(e);
                }
            } else if marker.try_exists()?
                && crate::windows::remove_startup(home)?
                && let Err(e) = fs::remove_file(&marker)
            {
                crate::windows::enable_startup(home)?;
                return Err(e);
            }
            Ok(())
        };
        if let Err(e) = update() {
            save_preferences(home, new, old)?;
            return Err(i18n::fmt(
                Key::ErrChangeStartup,
                &[("error", &e.to_string())],
            ));
        }
    }
    Ok(())
}

pub fn save_preferences(home: &Path, old: &Settings, new: &Settings) -> Result<(), String> {
    let path = home.join("settings.toml");
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut table = text.parse::<toml::Table>().map_err(|e| e.to_string())?;
    let disk: Settings = toml::from_str(&text).map_err(|e| e.to_string())?;
    if normalize(home, disk)? != *old {
        return Err(i18n::t(Key::ErrSettingsChangedOutside).to_owned());
    }
    if new.notes_dir != old.notes_dir && !new.notes_dir.is_dir() {
        return Err(i18n::t(Key::ErrChooseAvailableFolder).to_owned());
    }
    let previous = toml::Table::try_from(old).map_err(|e| e.to_string())?;
    for (key, value) in toml::Table::try_from(new).map_err(|e| e.to_string())? {
        if previous.get(&key) != Some(&value)
            || (key == "hotkey" && old.hotkey_enabled != new.hotkey_enabled)
        {
            if key == "editor"
                && let Some(toml::Value::Table(stored)) = table.get_mut(&key)
                && let toml::Value::Table(options) = value
            {
                stored.extend(options);
            } else {
                table.insert(key, value);
            }
        }
    }
    let updated = toml::to_string_pretty(&table).map_err(|e| e.to_string())?;
    crate::store::atomic_checked(&path, updated.as_bytes(), |tmp| {
        if fs::read(&path)? != text.as_bytes() {
            return Err(std::io::Error::other(i18n::t(
                Key::ErrSettingsChangedWhileSaving,
            )));
        }
        crate::store::move_file(tmp, &path, true)
    })
    .map_err(|e| e.to_string())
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
    Hotkey,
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
    pub lang: Option<String>,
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
                .ok_or_else(|| i18n::fmt(Key::ErrFlagNeedsValue, &[("flag", &arg)]))
        };
        let cmd = match arg.as_str() {
            "--theme" => {
                launch.theme = Some(match required(args.next())?.as_str() {
                    "black" => Theme::Black,
                    "light" => Theme::Light,
                    "dark" => Theme::Dark,
                    "system" => Theme::System,
                    _ => return Err(i18n::t(Key::ErrUnknownTheme).to_owned()),
                });
                continue;
            }
            "--lang" => {
                launch.lang = Some(required(args.next())?);
                continue;
            }
            "--quit-with" => {
                launch.owner = Some(
                    required(args.next())?
                        .parse()
                        .map_err(|_| i18n::t(Key::ErrInvalidPid).to_owned())?,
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
                    .map_err(|_| i18n::t(Key::ErrInvalidPid).to_owned())?,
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
            return Err(i18n::t(Key::ErrChooseOneCommand).to_owned());
        }
    }
    launch.request = action.unwrap_or_default();
    Ok(launch)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simple_editor_keeps_custom_options() {
        let mut settings: Settings = toml::from_str("[editor]\nslash_commands = false").unwrap();
        assert!(settings.editor_options().note_previews);
        assert!(settings.editor_options().toolbar);
        assert!(!settings.editor_options().slash_commands);
        settings.simple_editor = true;
        assert!(!settings.editor_options().note_previews);
        assert!(!settings.editor_options().toolbar);
        assert_eq!(settings.editor_view(), MarkdownView::Source);
        settings.simple_editor = false;
        assert!(settings.editor_options().note_previews);
        assert_eq!(settings.editor_view(), MarkdownView::Live);
        assert!(settings.editor_options().toolbar);
        assert!(!settings.editor_options().slash_commands);
    }
    #[test]
    fn extension_visibility_follows_preferences() {
        let mut settings = Settings::default();
        assert_eq!(settings.display_title("a.b.TXT"), "a.b");
        settings.default_extension = "md".into();
        assert_eq!(settings.display_title("a.txt"), "a.txt");
        assert_eq!(settings.display_title("a.MD"), "a");
        settings.hide_default_extension = false;
        assert_eq!(settings.display_title("a.md"), "a.md");
        settings.hide_all_extensions = true;
        assert_eq!(settings.display_title("a.b.log"), "a.b");
        assert_eq!(settings.display_title(".env"), ".env");
    }

    #[test]
    fn new_notes_default_to_txt_unless_configured() {
        let legacy: Settings = toml::from_str("notes_dir = 'Notes'").unwrap();
        let markdown: Settings = toml::from_str("default_extension = 'md'").unwrap();
        assert_eq!(Settings::default().default_extension, "txt");
        assert_eq!(legacy.default_extension, "txt");
        assert_eq!(legacy.language, "auto");
        assert_eq!(markdown.default_extension, "md");
        assert_eq!(
            crate::store::filename("Plan.md", &legacy.default_extension),
            "Plan.md"
        );
    }

    #[test]
    fn visual_preferences_preserve_custom_fields_and_reject_stale_edits() -> Result<(), String> {
        let home = env::temp_dir().join(format!("rustynotes-prefs-{}", crate::store::serial()));
        fs::create_dir(&home).unwrap();
        let path = home.join("settings.toml");
        fs::write(
            &path,
            "notes_dir = 'Writing'\ncustom = 42\n[editor]\nextra = true\n",
        )
        .unwrap();
        let (old, _) = load(&home)?;
        assert!(old.minimize_to_tray_on_close);
        assert!(old.editor_options().note_previews);
        let mut new = old.clone();
        new.language = "pt-BR".into();
        new.theme = Theme::Dark;
        new.minimize_to_tray_on_close = false;
        new.default_extension = "md".into();
        new.editor.slash_commands = false;
        new.editor.note_previews = false;
        save_preferences(&home, &old, &new)?;
        assert!(load(&home)?.0 == new);
        let text = fs::read_to_string(&path).unwrap();
        let table = text.parse::<toml::Table>().unwrap();
        assert_eq!(table["notes_dir"].as_str(), Some("Writing"));
        assert_eq!(table["custom"].as_integer(), Some(42));
        assert_eq!(table["editor"]["extra"].as_bool(), Some(true));
        assert!(save_preferences(&home, &old, &new).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), text);
        fs::remove_dir_all(home).unwrap();
        Ok(())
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
        assert_eq!(l.lang.as_deref(), Some("en-US"));
        assert_eq!(
            l.request,
            Request::Open("Daily log".into(), env::current_dir().unwrap())
        );
        assert!(parse(vec!["--search".into()]).is_err());
    }
}
