use super::*;

pub(super) fn commands() -> impl Iterator<Item = (Cmd, &'static str, Key, &'static str)> {
    COMMANDS
        .iter()
        .copied()
        .chain([(Cmd::Palette, "Command palette", Key::CmdPalette, "Ctrl+K")])
}

impl Cmd {
    fn binding(self) -> (&'static str, Key, &'static str) {
        commands()
            .find(|&(cmd, _, _, _)| cmd == self)
            .map(|(_, canonical, label, key)| (canonical, label, key))
            .unwrap_or(("", Key::CmdPalette, ""))
    }

    pub(super) fn label(self) -> &'static str {
        i18n::t(self.binding().1)
    }

    pub(super) fn key(self, settings: &Settings) -> &str {
        let (canonical, _, default) = self.binding();
        settings
            .shortcuts
            .get(canonical)
            .map_or(default, String::as_str)
    }
}

pub(super) fn chord(key: &str, m: Modifiers) -> Option<String> {
    let function = key
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=24).contains(&n));
    if !(function || m.control || m.alt || m.platform) {
        return None;
    }
    let mut spec = String::new();
    for (down, label) in [
        (m.control, "Ctrl+"),
        (m.alt, "Alt+"),
        (m.platform, "Win+"),
        (m.shift, "Shift+"),
    ] {
        if down {
            spec.push_str(label);
        }
    }
    match key {
        "enter" => spec.push_str("Enter"),
        "space" | " " => spec.push_str("Space"),
        k if function || (k.len() == 1 && k != "+") => spec.push_str(&k.to_ascii_uppercase()),
        _ => return None,
    }
    Some(spec)
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
        || windows::hotkey(a).is_some_and(|key| Some(key) == windows::hotkey(b))
}

pub(super) fn assign(
    settings: &mut Settings,
    target: Option<Cmd>,
    key: Option<String>,
) -> Result<(), String> {
    let default = target.map_or(crate::config::DEFAULT_HOTKEY, |cmd| cmd.binding().2);
    let name = key.as_deref().unwrap_or(default);
    if !name.is_empty() {
        if matches!(
            name,
            "Ctrl+A"
                | "Ctrl+C"
                | "Ctrl+V"
                | "Ctrl+X"
                | "Ctrl+Y"
                | "Ctrl+Z"
                | "Ctrl+Shift+Z"
                | "F3"
                | "Shift+F3"
                | "Alt+F4"
        ) {
            return Err(i18n::t(Key::ErrShortcutReserved).to_owned());
        }
        if target.is_some() && same(settings.global_key(), name) {
            return Err(i18n::t(Key::ErrShortcutLauncherConflict).to_owned());
        }
        if (target.is_some() || settings.hotkey_enabled)
            && let Some((_, _, label, _)) = commands()
                .find(|&(cmd, _, _, _)| Some(cmd) != target && same(cmd.key(settings), name))
        {
            return Err(i18n::fmt(
                Key::ErrShortcutUsedBy,
                &[("command", i18n::t(label))],
            ));
        }
    }
    match target {
        Some(cmd) => {
            let label = cmd.binding().0;
            if name == default {
                settings.shortcuts.remove(label);
            } else {
                settings.shortcuts.insert(label.into(), name.into());
            }
        }
        None => settings.hotkey = name.into(),
    }
    Ok(())
}

impl Notes {
    pub(super) fn shortcut(&self, key: &str, m: Modifiers) -> Option<Cmd> {
        let spec = if key == "escape" && m == Modifiers::default() {
            "Esc".into()
        } else {
            chord(key, m)?
        };
        commands().find_map(|(cmd, canonical, _, default)| {
            if self.mode != Mode::Write
                && matches!(
                    cmd,
                    Cmd::Check
                        | Cmd::Heading(_)
                        | Cmd::Grid(_)
                        | Cmd::Bullet
                        | Cmd::Bold
                        | Cmd::Italic
                        | Cmd::Code
                        | Cmd::Link
                        | Cmd::Table
                        | Cmd::Preview
                )
            {
                return None;
            }
            let key = self
                .settings
                .shortcuts
                .get(canonical)
                .map_or(default, String::as_str);
            key.eq_ignore_ascii_case(&spec).then_some(cmd)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Cmd, Settings, assign};

    #[test]
    fn window_close_uses_the_selected_action_and_its_shortcut() {
        let mut settings = Settings::default();
        assert_eq!(Cmd::window_close(&settings), Cmd::Hide);
        assert_eq!(Cmd::window_close(&settings).key(&settings), "Esc");

        assign(&mut settings, Some(Cmd::Quit), Some("Ctrl+Shift+Q".into())).unwrap();
        settings.minimize_to_tray_on_close = false;
        assert_eq!(Cmd::window_close(&settings), Cmd::Quit);
        assert_eq!(Cmd::window_close(&settings).key(&settings), "Ctrl+Shift+Q");
        assert_eq!(Cmd::Hide.key(&settings), "Esc");
    }

    #[test]
    fn shortcut_overrides_reset_and_reject_duplicates() {
        let mut settings = Settings::default();
        assert!(assign(&mut settings, Some(Cmd::Save), Some("Ctrl+O".into())).is_err());
        assert!(assign(&mut settings, Some(Cmd::Save), Some("Shift+Win+N".into())).is_err());
        assign(&mut settings, Some(Cmd::Save), Some("F7".into())).unwrap();
        assert_eq!(Cmd::Save.key(&settings), "F7");
        assert_eq!(settings.shortcuts["Save"], "F7");
        assign(&mut settings, Some(Cmd::Save), None).unwrap();
        assert_eq!(Cmd::Save.key(&settings), "Ctrl+S");
    }
}
