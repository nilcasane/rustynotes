//! RustyFiles publishes a resolved palette beside its add-ons. This file is read-only.
use crate::config::Theme;
use gpui::WindowBackgroundAppearance as Background;
use serde::Deserialize;
use std::{
    collections::HashMap,
    env,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Default, PartialEq)]
pub struct Look {
    pub theme: Option<Theme>,
    pub accent: Option<u32>,
    pub backdrop: String,
    pub font: Option<String>,
    pub language: Option<String>,
    pub reduce_motion: bool,
    pub legacy: toml::Table,
    pub scale: f32,
    pub colors: HashMap<String, u32>,
    pub glass: Glass,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Published {
    theme: Option<Theme>,
    font: String,
    accent: String,
    language: Option<String>,
    text_percent: Option<u16>,
    material: String,
    colors: HashMap<String, String>,
    glass: Option<Glass>,
}

#[derive(Deserialize, PartialEq, Clone, Copy)]
#[serde(default)]
pub struct Glass {
    frost: f32,
    tint: f32,
    refraction: f32,
    saturation: f32,
    surface: f32,
}

impl Default for Glass {
    fn default() -> Self {
        let p = rf_glass::LookParams::DEFAULT;
        Self {
            frost: p.frost,
            tint: p.tint,
            refraction: p.refraction,
            saturation: p.saturation,
            surface: 50.,
        }
    }
}

impl Glass {
    pub fn params(self) -> rf_glass::LookParams {
        rf_glass::LookParams {
            frost: self.frost,
            tint: self.tint,
            refraction: self.refraction,
            saturation: self.saturation,
        }
        .clamped()
    }

    /// Match the host's two surface layers at 0, 50 and 100 percent.
    pub fn washes(self, dark: bool) -> (f32, f32) {
        let (mid, end) = if dark {
            ((0.18, 0.22), (0.40, 0.45))
        } else {
            ((0.20, 0.35), (0.30, 0.50))
        };
        let strength = self.surface.clamp(0., 100.) / 50.;
        let alpha = |half: f32, full: f32| {
            half * strength.min(1.) + (full - half) * (strength - 1.).max(0.)
        };
        (alpha(mid.0, end.0), alpha(mid.1, end.1))
    }
}

fn rgba(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some((n << 8) | 0xff),
        8 => Some(n),
        _ => None,
    }
}

impl Look {
    fn parse(text: &str) -> Option<Self> {
        let p: Published = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let theme = p.theme?;
        if !matches!(theme, Theme::Light | Theme::Dark | Theme::Black) {
            return None;
        }
        Some(Self {
            theme: Some(theme),
            accent: rgba(&p.accent).map(|c| c >> 8),
            backdrop: p.material,
            font: (!p.font.trim().is_empty()).then_some(p.font),
            language: p
                .language
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty()),
            scale: p.text_percent.unwrap_or(100).clamp(75, 125) as f32 / 100.,
            colors: p
                .colors
                .into_iter()
                .filter_map(|(name, value)| Some((name, rgba(&value)?)))
                .collect(),
            glass: p.glass.unwrap_or_default(),
            ..Default::default()
        })
    }

    pub fn read(path: &Path) -> Option<Self> {
        let mut text = String::new();
        File::open(path)
            .ok()?
            .take(256 * 1024)
            .read_to_string(&mut text)
            .ok()?;
        Self::parse(&text)
    }

    pub fn background(&self, theme: Theme, enabled: bool) -> Background {
        if !enabled || theme == Theme::Black {
            return Background::Opaque;
        }
        match self.backdrop.as_str() {
            "solid" => Background::Opaque,
            "mica_alt" | "micaalt" => Background::MicaAltBackdrop,
            "acrylic" | "glass" => Background::Blurred,
            _ => Background::MicaBackdrop,
        }
    }
}

pub fn host_path() -> Option<PathBuf> {
    env::var_os("RUSTYFILES_LOOK")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

pub fn default_path() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    if let Some(root) = exe.parent().and_then(Path::parent)
        && root
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case(std::ffi::OsStr::new("rustynotes")))
        && let Some(addons) = root.parent()
    {
        return Some(addons.join("look.json"));
    }
    if let Some(custom) = env::var_os("RUSTYFILES_CONFIG_DIR").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(custom).join("addons/look.json"));
    }
    Some(PathBuf::from(env::var_os("LOCALAPPDATA")?).join("rustyfiles-addons/look.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_palette_keeps_alpha_and_known_fields() {
        let look = Look::parse(
            r##"{"theme":"dark","material":"glass","font":"Segoe UI","language":"ko-KR","text_percent":112,
            "accent":"#29F7FF","colors":{"window":"#20202066","text":"#ffffff","bad":"#123"},
            "glass":{"frost":101,"surface":50},"future":1}"##,
        )
        .unwrap();
        assert_eq!(look.colors["window"], 0x20202066);
        assert_eq!(look.colors["text"], 0xffffffff);
        assert!(!look.colors.contains_key("bad"));
        assert_eq!(look.accent, Some(0x29f7ff));
        assert_eq!(look.language.as_deref(), Some("ko-KR"));
        assert_eq!(look.scale, 1.12);
        assert_eq!(look.glass.params().frost, 100.);
        assert_eq!(look.glass.washes(true), (0.18, 0.22));
        assert_eq!(look.background(Theme::Black, true), Background::Opaque);
    }

    #[test]
    fn incomplete_snapshot_does_not_replace_the_last_look() {
        assert!(Look::parse("{}").is_none());
        assert!(Look::parse("{").is_none());
        let look =
            Look::parse(r#"{"theme":"light","glass":null,"language":null,"material":"mica_alt"}"#)
                .unwrap();
        assert_eq!(look.language, None);
        assert_eq!(
            look.background(Theme::Light, true),
            Background::MicaAltBackdrop
        );
        assert_eq!(look.background(Theme::Light, false), Background::Opaque);
    }
}
