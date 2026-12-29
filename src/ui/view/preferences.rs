use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Default)]
struct Form {
    draft: Settings,
    recording: Option<Target>,
    waiting: bool,
    error: Option<String>,
}

impl Form {
    fn new(draft: Settings) -> Self {
        Self {
            draft,
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy)]
enum Change {
    SimpleEditor,
    SlashCommands,
    Toolbar,
    StatusBar,
    NotePreviews,
    DefaultApps,
    Section(usize),
    AutoSave,
    Markdown(MarkdownView),
    HideDefaultExtension,
    HideAllExtensions,
    Language(&'static str),
    Theme(Theme),
    Transparency,
    Extension(&'static str),
    Folder,
    Record(Target),
    Reset(Target),
    Enabled(bool),
    Startup,
    MinimizeToTray,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Global,
    Local(Cmd),
}
impl Target {
    fn command(self) -> Option<Cmd> {
        match self {
            Self::Global => None,
            Self::Local(cmd) => Some(cmd),
        }
    }
}

// Windows routes registered chords through WM_HOTKEY instead of KeyDown.
pub(in crate::ui) fn capture_global(cx: &mut App) -> bool {
    let Some(window) = cx
        .windows()
        .iter()
        .find_map(|w| w.downcast::<Preferences>())
    else {
        return false;
    };
    window
        .update(cx, |s, w, cx| {
            if !w.is_window_active() {
                return false;
            }
            let Some(target) = s.preferences.recording.take() else {
                return false;
            };
            s.preferences.error = (target != Target::Global)
                .then(|| i18n::t(Key::ErrShortcutLauncherConflict).to_owned());
            cx.notify();
            true
        })
        .unwrap_or(false)
}

struct Preferences {
    owner: WindowHandle<Notes>,
    settings: Settings,
    preferences: Form,
    home: PathBuf,
    focus: FocusHandle,
    section: usize,
    caption: String,
}

pub(in crate::ui) fn refresh_preferences(cx: &mut App) {
    if let Some(window) = cx
        .windows()
        .iter()
        .find_map(|w| w.downcast::<Preferences>())
    {
        let _ = window.update(cx, |_, _, cx| cx.notify());
    }
}

pub(in crate::ui) fn pin_preferences(cx: &mut App, pinned: bool) {
    if let Some(window) = cx
        .windows()
        .iter()
        .find_map(|w| w.downcast::<Preferences>())
    {
        let _ = window.update(cx, |_, w, _| {
            if let Ok(handle) = HasWindowHandle::window_handle(&*w)
                && let RawWindowHandle::Win32(handle) = handle.as_raw()
            {
                windows::Native::pin_window(handle.hwnd.get() as _, pinned);
            }
        });
    }
}

pub(in crate::ui) fn open_preferences(cx: &mut App) {
    let windows = cx.windows();
    if let Some(window) = windows.iter().find_map(|w| w.downcast::<Preferences>())
        && window.update(cx, |_, w, _| w.activate_window()).is_ok()
    {
        return;
    }
    let Some(owner) = windows.iter().find_map(|w| w.downcast::<Notes>()) else {
        return;
    };
    let Ok(notes) = owner.read(cx) else { return };
    let settings = notes.settings.clone();
    let home = notes.home.clone();
    let display = owner
        .update(cx, |_, w, cx| w.display(cx).map(|d| d.id()))
        .ok()
        .flatten();
    let bounds = Bounds::centered(display, size(px(740.), px(510.)), cx);
    let title = i18n::t(Key::PrefsWindowTitle);
    let options = WindowOptions {
        kind: WindowKind::Normal,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(590.), px(385.))),
        ..Default::default()
    };
    if let Err(e) = cx.open_window_sync(options, move |w, cx| {
        if let Ok(handle) = HasWindowHandle::window_handle(&*w)
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
            && let Ok(notes) = owner.read(cx)
        {
            notes.native.apply_window_icons(handle.hwnd.get() as _);
            if notes.session.pinned {
                windows::Native::pin_window(handle.hwnd.get() as _, true);
            }
        }
        cx.new(|cx: &mut Context<Preferences>| {
            let focus = cx.focus_handle();
            w.focus(&focus, cx);
            let weak = cx.weak_entity();
            w.on_window_should_close(cx, move |_, cx| {
                weak.update(cx, |s, _| !s.preferences.waiting)
                    .unwrap_or(true)
            });
            Preferences {
                owner,
                home,
                preferences: Form::new(settings.clone()),
                settings,
                focus,
                section: 0,
                caption: title.to_owned(),
            }
        })
    }) {
        let _ = owner.update(cx, |notes, _, cx| {
            notes.error = Some(e.to_string());
            cx.notify();
        });
    }
}

impl Preferences {
    fn preference_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.is_held || self.preferences.waiting {
            return;
        }
        let m = e.keystroke.modifiers;
        let key = e.keystroke.key.as_str();
        if let Some(target) = self.preferences.recording {
            let prefs = &mut self.preferences;
            prefs.error = None;
            if key == "escape" {
                prefs.recording = None;
                return;
            }
            let Some(spec) = shortcuts::chord(key, m) else {
                prefs.error = Some(i18n::t(Key::ErrShortcutModifierLocal).to_owned());
                return;
            };
            if target == Target::Global && windows::hotkey(&spec).is_none() {
                prefs.error = Some(i18n::t(Key::ErrShortcutModifierGlobal).to_owned());
                return;
            }
            match shortcuts::assign(&mut prefs.draft, target.command(), Some(spec)) {
                Ok(()) => {
                    prefs.recording = None;
                    self.apply(cx);
                }
                Err(e) => prefs.error = Some(e),
            }
        } else {
            match key {
                "escape" => self.change_preference(Change::Close, w, cx),
                "w" if m.control => w.remove_window(),
                "1" | "2" | "3" | "4" if m.control => {
                    self.section = (key.as_bytes()[0] - b'1') as usize
                }
                "tab" => self.section = (self.section + if m.shift { 3 } else { 1 }) % 4,
                _ => {}
            }
        }
    }

    fn change_preference(&mut self, action: Change, w: &mut Window, cx: &mut Context<Self>) {
        if self.preferences.waiting {
            return;
        }
        let prefs = &mut self.preferences;
        prefs.error = None;
        let recording = prefs.recording;
        prefs.recording = None;
        match action {
            Change::DefaultApps => {
                cx.open_url("ms-settings:defaultapps?registeredAppUser=RustyNotes");
                cx.notify();
                return;
            }
            Change::Section(section) => self.section = section,
            Change::SimpleEditor => prefs.draft.simple_editor = !prefs.draft.simple_editor,
            Change::SlashCommands => {
                prefs.draft.editor.slash_commands = !prefs.draft.editor.slash_commands
            }
            Change::Toolbar => prefs.draft.editor.toolbar = !prefs.draft.editor.toolbar,
            Change::StatusBar => prefs.draft.editor.status_bar = !prefs.draft.editor.status_bar,
            Change::NotePreviews => {
                prefs.draft.editor.note_previews = !prefs.draft.editor.note_previews
            }
            Change::AutoSave => prefs.draft.autosave = !prefs.draft.autosave,
            Change::Markdown(view) => prefs.draft.markdown_view = view,
            Change::HideDefaultExtension => {
                prefs.draft.hide_default_extension = !prefs.draft.hide_default_extension
            }
            Change::HideAllExtensions => {
                prefs.draft.hide_all_extensions = !prefs.draft.hide_all_extensions
            }
            Change::Language(code) => prefs.draft.language = code.to_owned(),
            Change::Theme(t) => prefs.draft.theme = t,
            Change::Transparency => prefs.draft.mica = !prefs.draft.mica,
            Change::Extension(ext) => prefs.draft.default_extension = ext.into(),
            Change::Startup => prefs.draft.startup = !prefs.draft.startup,
            Change::MinimizeToTray => {
                prefs.draft.minimize_to_tray_on_close = !prefs.draft.minimize_to_tray_on_close
            }
            Change::Record(target) => {
                prefs.recording = (recording != Some(target)).then_some(target)
            }
            Change::Reset(target) => {
                prefs.error = shortcuts::assign(&mut prefs.draft, target.command(), None).err()
            }
            Change::Enabled(on) => {
                prefs.draft.hotkey_enabled = on;
                let spec = prefs.draft.hotkey.clone();
                if let Err(e) = shortcuts::assign(&mut prefs.draft, None, Some(spec)) {
                    prefs.draft.hotkey_enabled = false;
                    prefs.error = Some(e);
                }
            }
            Change::Close => w.remove_window(),
            Change::Folder => {
                prefs.waiting = true;
                let dialog = cx.prompt_for_paths(PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some(i18n::t(Key::PrefsChooseFolder).into()),
                });
                cx.spawn(async move |this, cx| {
                    let result = dialog.await;
                    let _ = this.update(cx, |s, cx| {
                        s.preferences.waiting = false;
                        match result {
                            Ok(Ok(Some(mut paths))) => {
                                if let Some(path) = paths.pop() {
                                    s.preferences.draft.notes_dir = path;
                                    s.apply(cx);
                                }
                            }
                            Ok(Ok(None)) => {}
                            _ => {
                                s.preferences.error =
                                    Some(i18n::t(Key::ErrFolderPickerFailed).to_owned())
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        self.apply(cx);
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.preferences.waiting || self.preferences.draft == self.settings {
            return;
        }
        let draft = self.preferences.draft.clone();
        let old = self.settings.clone();
        let home = self.home.clone();
        let hotkey = windows::hotkey(old.global_key()) != windows::hotkey(draft.global_key());
        let folder = draft.notes_dir != old.notes_dir;
        if hotkey {
            let reserved = self
                .owner
                .update(cx, |editor, _, _| {
                    editor.native.reserve_hotkey(draft.global_key())
                })
                .unwrap_or_else(|_| Err(i18n::t(Key::ErrEditorUnavailable).to_owned()));
            if let Err(e) = reserved {
                self.preferences.error = Some(e);
                self.preferences.draft = old;
                return;
            }
        }
        self.preferences.waiting = true;
        let folder_result = folder.then(|| {
            let (done, result) = async_channel::bounded(1);
            let _ = self.owner.update(cx, |editor, _, cx| {
                editor.queue(Action::ChangeFolder(draft.notes_dir.clone(), done), cx);
            });
            result
        });
        cx.spawn(async move |this, cx| {
            let result = if let Some(result) = folder_result {
                result
                    .recv()
                    .await
                    .unwrap_or_else(|_| Err(i18n::t(Key::ErrSwitchFoldersFailed).to_owned()))
            } else {
                let new = draft.clone();
                cx.background_executor()
                    .spawn(async move { crate::config::apply_preferences(&home, &old, &new) })
                    .await
            };
            let _ = this.update(cx, |s, cx| {
                s.preferences.waiting = false;
                let _ = s.owner.update(cx, |editor, window, cx| {
                    if hotkey {
                        editor.native.finish_hotkey(result.is_ok());
                    }
                    if result.is_ok() && !folder {
                        let appearance = editor.settings.theme != draft.theme
                            || editor.settings.mica != draft.mica;
                        if editor.settings.theme != draft.theme {
                            editor.theme = match draft.theme {
                                Theme::Auto => editor.look.theme.unwrap_or(Theme::System),
                                theme => theme,
                            };
                        }
                        let resume = draft.autosave && !editor.settings.autosave;
                        if editor.settings.editor_view() != draft.editor_view()
                            || editor.settings.simple_editor != draft.simple_editor
                        {
                            editor.set_view(draft.editor_view());
                        }
                        if !draft.editor_options().slash_commands && editor.menu == Menu::Blocks {
                            editor.mode(Mode::Write, "");
                        }
                        let lang_changed = editor.settings.language != draft.language;
                        editor.settings = draft.clone();
                        if lang_changed {
                            editor.refresh_language(cx);
                        }
                        if appearance {
                            editor.apply_material(window, cx);
                        }
                        if resume && !editor.external() {
                            editor.flush(cx);
                        }
                        cx.notify();
                    }
                });
                match result {
                    Ok(()) => s.settings = draft,
                    Err(e) => {
                        s.preferences.error = Some(e);
                        s.preferences.draft = s.settings.clone();
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Preferences {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Ok(editor) = self.owner.read(cx) else {
            w.request_animation_frame();
            return div().id("preferences-window");
        };
        let title = i18n::t(Key::PrefsWindowTitle);
        if self.caption != title {
            w.set_window_title(title);
            self.caption = title.to_owned();
        }
        let p = Palette::new(editor, w);
        let font = editor
            .look
            .font
            .clone()
            .unwrap_or_else(|| "Segoe UI".into());
        let base = Hsla { a: 1., ..p.bg };
        let rail = Hsla { a: 1., ..p.rail };
        let line = p.text.opacity(0.08);
        let prefs = &self.preferences;
        let draft = &prefs.draft;

        let button = |id: &'static str, action: Change, active: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .gap(px(5.))
                .h(px(29.))
                .px(px(10.))
                .rounded(px(7.))
                .flex_shrink_0()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { p.accent } else { p.text })
                .bg(if active { p.selected } else { p.hover })
                .cursor_pointer()
                .hover(move |d| d.bg(p.accent.opacity(0.18)))
                .on_click(cx.listener(move |s, _, w, cx| s.change_preference(action, w, cx)))
        };
        let toggle = |id: &'static str, action: Change, on: bool| {
            div()
                .id(id)
                .flex()
                .items_center()
                .w(px(34.))
                .h(px(20.))
                .px(px(3.))
                .rounded_full()
                .bg(if on { p.accent } else { p.muted.opacity(0.35) })
                .when(on, |d| d.justify_end())
                .cursor_pointer()
                .child(div().size(px(14.)).rounded_full().bg(if on {
                    Hsla { a: 1., ..p.bg }
                } else {
                    p.text
                }))
                .on_click(cx.listener(move |s, _, w, cx| s.change_preference(action, w, cx)))
        };
        let group = |name: &'static str| {
            div()
                .mt(px(17.))
                .mb(px(8.))
                .ml(px(3.))
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(name)
        };
        let card = || {
            div()
                .flex()
                .flex_col()
                .rounded(px(12.))
                .bg(p.panel)
                .flex_shrink_0()
                .px(px(13.))
                .py(px(4.))
        };
        let row = |name: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .min_h(px(48.))
                .child(div().flex_1().min_w_0().child(name))
        };
        let mut themes = div().flex().gap(px(5.)).pt(px(6.)).pb(px(4.));
        for (theme, name, bg, rail) in [
            (Theme::Auto, i18n::t(Key::PrefsThemeAuto), p.bg, p.accent),
            (
                Theme::System,
                i18n::t(Key::PrefsThemeSystem),
                rgb(0xdde5ee).into(),
                rgb(0x394252).into(),
            ),
            (
                Theme::Light,
                i18n::t(Key::PrefsThemeLight),
                rgb(0xfaf9f5).into(),
                rgb(0xdad7ce).into(),
            ),
            (
                Theme::Dark,
                i18n::t(Key::PrefsThemeDark),
                rgb(0x36373e).into(),
                rgb(0x24252a).into(),
            ),
            (
                Theme::Black,
                i18n::t(Key::PrefsThemeBlack),
                rgb(0x060607).into(),
                rgb(0x171719).into(),
            ),
        ] {
            let selected = draft.theme == theme;
            let ink = if bg.l > 0.5 {
                rgb(0x46484d)
            } else {
                rgb(0xf2f2f5)
            };
            let sample = div()
                .h(px(62.))
                .w_full()
                .rounded(px(6.))
                .overflow_hidden()
                .flex()
                .items_center()
                .gap(px(7.))
                .bg(Hsla { a: 1., ..bg })
                .child(div().h_full().w(relative(0.24)).bg(rail))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .flex_1()
                        .mr(px(6.))
                        .child(div().h(px(3.)).w(relative(0.62)).rounded_full().bg(ink))
                        .child(
                            div()
                                .h(px(2.))
                                .rounded_full()
                                .bg(Hsla::from(ink).opacity(0.42)),
                        ),
                );
            themes = themes.child(
                div()
                    .id(("theme", theme as usize))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .p(px(4.))
                    .gap(px(4.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(p.accent.opacity(if selected { 1. } else { 0. }))
                    .when(selected, |d| d.bg(p.selected))
                    .hover(move |d| d.bg(p.hover))
                    .text_color(if selected { p.accent } else { p.text })
                    .text_size(px(11.))
                    .cursor_pointer()
                    .child(sample)
                    .child(name)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.change_preference(Change::Theme(theme), w, cx)
                    })),
            );
        }
        let binding = |i: usize, label: &'static str, target: Target, key: &str| {
            let listening = prefs.recording == Some(target);
            let text = if listening {
                i18n::t(Key::PrefsPressKeys).to_owned()
            } else if key.is_empty() {
                i18n::t(Key::PrefsSetShortcut).to_owned()
            } else {
                key.replace('+', " + ")
            };
            row(label)
                .child(
                    div()
                        .id(("bind", i))
                        .cursor_pointer()
                        .rounded(px(6.))
                        .bg(if listening { p.selected } else { p.hover })
                        .text_color(if listening { p.accent } else { p.text })
                        .px(px(9.))
                        .py(px(6.))
                        .text_size(px(12.))
                        .hover(move |d| d.bg(p.selected))
                        .child(text)
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.change_preference(Change::Record(target), w, cx)
                        })),
                )
                .child(
                    div()
                        .id(("reset", i))
                        .cursor_pointer()
                        .size(px(28.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(p.hover)
                        .hover(move |d| d.bg(p.selected))
                        .tooltip(hint(p, i18n::t(Key::PrefsRestoreDefault), ""))
                        .child(icon("reset").size(px(16.)).text_color(p.text))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.change_preference(Change::Reset(target), w, cx)
                        })),
                )
        };
        let shortcut = div()
            .flex()
            .flex_col()
            .child(row(i18n::t(Key::PrefsLauncherShortcut)).child(toggle(
                "global-enabled",
                Change::Enabled(!draft.hotkey_enabled),
                draft.hotkey_enabled,
            )))
            .child(div().h(px(1.)).bg(line))
            .child(binding(
                0,
                i18n::t(Key::PrefsShowOrHide),
                Target::Global,
                &draft.hotkey,
            ));
        let folder = div()
            .flex()
            .items_center()
            .min_h(px(52.))
            .gap(px(9.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(i18n::t(Key::PrefsNotesFolder))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(p.muted)
                            .child(draft.notes_dir.display().to_string()),
                    ),
            )
            .child(
                button("folder", Change::Folder, false)
                    .child(
                        icon("open")
                            .size(px(16.))
                            .flex_shrink_0()
                            .text_color(p.text),
                    )
                    .child(i18n::t(Key::PrefsChoose)),
            );

        let divider = || div().h(px(1.)).bg(line);
        let mut general = card();
        let language = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .min_h(px(48.))
            .py(px(6.))
            .child(div().flex_shrink_0().child(i18n::t(Key::PrefsLanguage)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .justify_end()
                    .flex_wrap()
                    .gap(px(5.))
                    .child(
                        button(
                            "lang-auto",
                            Change::Language("auto"),
                            draft.language.eq_ignore_ascii_case("auto"),
                        )
                        .child(i18n::t(Key::PrefsAuto)),
                    )
                    .children(i18n::locales().iter().map(|locale| {
                        button(
                            locale.code,
                            Change::Language(locale.code),
                            draft.language.eq_ignore_ascii_case(locale.code),
                        )
                        .child(locale.name)
                    })),
            );
        general = general.child(language).child(divider());
        if std::env::var_os("RUSTYNOTES_HOME").is_none() {
            general = general
                .child(row(i18n::t(Key::PrefsStartWithWindows)).child(toggle(
                    "startup",
                    Change::Startup,
                    draft.startup,
                )))
                .child(divider());
        }
        let general = general
            .child(row(i18n::t(Key::PrefsMinimizeToTray)).child(toggle(
                "minimize-to-tray",
                Change::MinimizeToTray,
                draft.minimize_to_tray_on_close,
            )))
            .child(divider());
        let auto =
            div()
                .flex()
                .items_center()
                .min_h(px(65.))
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(i18n::t(Key::PrefsAutosave))
                        .child(div().text_size(px(12.)).text_color(p.muted).child(
                            if draft.autosave {
                                i18n::t(Key::PrefsAutosaveOnDesc).to_owned()
                            } else {
                                i18n::fmt(
                                    Key::PrefsAutosaveOffDesc,
                                    &[("key", Cmd::Save.key(draft))],
                                )
                            },
                        )),
                )
                .child(toggle("autosave", Change::AutoSave, draft.autosave));
        let format = row(i18n::t(Key::PrefsDefaultFormat))
            .child(
                button(
                    "txt",
                    Change::Extension("txt"),
                    draft.default_extension == "txt",
                )
                .child(i18n::t(Key::PrefsFormatPlain)),
            )
            .child(
                button(
                    "md",
                    Change::Extension("md"),
                    draft.default_extension == "md",
                )
                .child(i18n::t(Key::PrefsFormatMarkdown)),
            );
        let pages = [
            (i18n::t(Key::PrefsNavGeneral), "preferences"),
            (i18n::t(Key::PrefsNavAppearance), "theme"),
            (i18n::t(Key::PrefsNavShortcuts), "keyboard"),
            (i18n::t(Key::PrefsNavEditor), "live"),
        ];
        let mut nav = div().flex().flex_col().gap(px(4.)).px(px(10.)).pt(px(16.));
        for (i, (label, glyph)) in pages.iter().copied().enumerate() {
            let active = self.section == i;
            nav = nav.child(
                div()
                    .id(("section", i))
                    .flex()
                    .items_center()
                    .h(px(36.))
                    .gap(px(9.))
                    .px(px(9.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(p.hover))
                    .when(active, |d| {
                        d.bg(p.text.opacity(0.11)).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(
                        div()
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .bg(if active { p.selected } else { p.hover })
                            .child(icon(glyph).size(px(16.)).text_color(if active {
                                p.accent
                            } else {
                                p.muted
                            })),
                    )
                    .child(label)
                    .on_click(cx.listener(move |s, _, w, cx| {
                        s.change_preference(Change::Section(i), w, cx)
                    })),
            );
        }
        let mut content = div().flex().flex_col().w_full().flex_shrink_0().pb(px(18.));
        content = match self.section {
            0 => content
                .pt(px(16.))
                .child(
                    general.child(shortcut).child(divider()).child(
                        row(i18n::t(Key::PrefsDefaultTextEditor)).child(
                            button("default-apps", Change::DefaultApps, false)
                                .child(i18n::t(Key::PrefsChooseInWindows)),
                        ),
                    ),
                )
                .child(group(i18n::t(Key::PrefsGroupNotes)))
                .child(
                    card()
                        .child(row(i18n::t(Key::PrefsShowAllExt)).child(toggle(
                            "show-all-extensions",
                            Change::HideAllExtensions,
                            !draft.hide_all_extensions,
                        )))
                        .child(divider())
                        .child(row(i18n::t(Key::PrefsShowDefaultExt)).child(toggle(
                            "show-default-extension",
                            Change::HideDefaultExtension,
                            !draft.hide_default_extension,
                        )))
                        .child(divider())
                        .child(format)
                        .child(divider())
                        .child(auto)
                        .child(divider())
                        .child(folder),
                ),
            1 => content
                .child(group(i18n::t(Key::PrefsGroupColorTheme)))
                .child(
                    card().child(themes).child(
                        div()
                            .py(px(9.))
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child(i18n::t(match draft.theme {
                                Theme::Auto => Key::PrefsThemeAutoDesc,
                                Theme::System => Key::PrefsThemeSystemDesc,
                                Theme::Black => Key::PrefsThemeBlackDesc,
                                _ => Key::PrefsThemeFixedDesc,
                            })),
                    ),
                )
                .child(group(i18n::t(Key::PrefsGroupMarkdown)))
                .when(draft.simple_editor, |d| {
                    d.child(
                        card().child(
                            row(i18n::t(Key::PrefsDefaultView)).child(
                                div()
                                    .text_color(p.muted)
                                    .child(i18n::t(Key::PrefsSourceSimpleMode)),
                            ),
                        ),
                    )
                })
                .when(!draft.simple_editor, |d| {
                    d.child(card().child(row(i18n::t(Key::PrefsDefaultView)).children(
                        MarkdownView::ALL.map(|view| {
                            let id = match view {
                                MarkdownView::Live => "md-live",
                                MarkdownView::Source => "md-source",
                                MarkdownView::Preview => "md-preview",
                            };
                            button(id, Change::Markdown(view), draft.markdown_view == view)
                                .child(view.label())
                        }),
                    )))
                })
                .child(group(i18n::t(Key::PrefsGroupWindow)))
                .child(
                    card().child(row(i18n::t(Key::PrefsTransparency)).child(toggle(
                        "mica",
                        Change::Transparency,
                        draft.mica,
                    ))),
                )
                .child(
                    div()
                        .mt(px(9.))
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(i18n::t(Key::PrefsTransparencyDesc)),
                ),
            3 => content
                .pt(px(16.))
                .child(
                    card()
                        .child(row(i18n::t(Key::PrefsSimpleMode)).child(toggle(
                            "simple-editor",
                            Change::SimpleEditor,
                            draft.simple_editor,
                        )))
                        .child(
                            div()
                                .pb(px(10.))
                                .text_size(px(12.))
                                .text_color(p.muted)
                                .child(i18n::t(Key::PrefsSimpleModeDesc)),
                        ),
                )
                .when(!draft.simple_editor, |d| {
                    d.child(
                        card()
                            .mt(px(14.))
                            .child(row(i18n::t(Key::PrefsSlashCommands)).child(toggle(
                                "slash-commands",
                                Change::SlashCommands,
                                draft.editor.slash_commands,
                            )))
                            .child(divider())
                            .child(row(i18n::t(Key::PrefsFormattingToolbar)).child(toggle(
                                "format-toolbar",
                                Change::Toolbar,
                                draft.editor.toolbar,
                            )))
                            .child(divider())
                            .child(row(i18n::t(Key::PrefsStatusBar)).child(toggle(
                                "status-bar",
                                Change::StatusBar,
                                draft.editor.status_bar,
                            )))
                            .child(divider())
                            .child(row(i18n::t(Key::PrefsNotePreviews)).child(toggle(
                                "note-previews",
                                Change::NotePreviews,
                                draft.editor.note_previews,
                            ))),
                    )
                }),
            _ => {
                let mut keys = card();
                for (i, (cmd, _, label, _)) in shortcuts::commands().enumerate() {
                    if i > 0 {
                        keys = keys.child(divider());
                    }
                    keys = keys.child(binding(
                        i + 1,
                        i18n::t(label),
                        Target::Local(cmd),
                        cmd.key(draft),
                    ));
                }
                content
                    .child(group(i18n::t(Key::PrefsGroupLauncher)))
                    .child(card().child(shortcut))
                    .child(group(i18n::t(Key::PrefsGroupInApp)))
                    .child(keys)
            }
        };
        let margin = 18.;
        let left = if w.viewport_size().width < px(670.) {
            155.
        } else {
            188.
        };
        div()
            .id("preferences-window")
            .size_full()
            .flex()
            .flex_col()
            .bg(base)
            .text_color(p.text)
            .font_family(font)
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                s.preference_key(e, w, cx);
                w.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(43.))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(line)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .pl(px(17.))
                            .w(px(left))
                            .h_full()
                            .bg(rail)
                            .border_r_1()
                            .border_color(line)
                            .window_control_area(WindowControlArea::Drag)
                            .text_color(p.muted)
                            .child(i18n::t(Key::PrefsHeader)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .pl(px(18.))
                            .h_full()
                            .window_control_area(WindowControlArea::Drag)
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(self.section != 0, |d| d.child(pages[self.section].0)),
                    )
                    .child(
                        div()
                            .id("close-preferences")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(31.))
                            .mr(px(6.))
                            .cursor_pointer()
                            .rounded(px(7.))
                            .hover(move |d| d.bg(p.hover))
                            .child(icon("close").text_color(p.muted))
                            .on_click(
                                cx.listener(|s, _, w, cx| {
                                    s.change_preference(Change::Close, w, cx)
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w(px(left))
                            .h_full()
                            .bg(rail)
                            .border_r_1()
                            .border_color(line)
                            .child(nav)
                            .child(div().flex_1())
                            .child(
                                div()
                                    .px(px(17.))
                                    .pb(px(18.))
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(concat!("RustyNotes  ", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .flex_col()
                            .h_full()
                            .when_some(prefs.error.clone(), |d, error| {
                                d.child(
                                    div()
                                        .px(px(margin))
                                        .pt(px(10.))
                                        .text_size(px(12.))
                                        .text_color(p.danger)
                                        .child(error),
                                )
                            })
                            .child(
                                div()
                                    .id(("page", self.section))
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .px(px(margin))
                                    .child(content),
                            ),
                    ),
            )
    }
}
