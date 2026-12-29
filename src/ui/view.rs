use super::*;
mod live;
mod pages;
pub(super) use pages::Pages;
mod popup;
mod preferences;
mod preview;
use crate::{
    config::color,
    markdown::{self, Kind},
};
pub(super) use live::LiveLayout;
pub(super) use preferences::{
    capture_global, open_preferences, pin_preferences, refresh_preferences,
};
pub(super) use preview::ReadingView;
use std::ops::Range;

#[derive(Clone, Copy)]
struct Palette {
    bg: Hsla,
    content: Hsla,
    rail: Hsla,
    panel: Hsla,
    text: Hsla,
    muted: Hsla,
    accent: Hsla,
    hover: Hsla,
    selected: Hsla,
    danger: Hsla,
}

impl Palette {
    fn new(app: &Notes, w: &Window) -> Self {
        let dark = app.dark(w);
        let colors = app.look.legacy.get(if dark { "dark" } else { "light" });
        let host = |key: &str| -> Option<Hsla> {
            if app.look.theme != Some(app.theme) {
                return None;
            }
            app.look.colors.get(key).map(|&v| rgba(v).into())
        };
        let get = |key: &str, default: u32| -> Hsla {
            host(key).unwrap_or_else(|| {
                let old = match key {
                    "window" => "window_bg",
                    "sidebar" => "sidebar_bg",
                    "card" => "card_bg",
                    _ => key,
                };
                rgb(colors
                    .and_then(|t| t.get(old))
                    .and_then(color)
                    .unwrap_or(default))
                .into()
            })
        };
        let base = if app.theme == Theme::Black {
            0x000000
        } else if dark {
            0x202126
        } else {
            0xfcfbf8
        };
        let mut bg = get("window", base);
        let mut content = host("content").unwrap_or(Hsla { a: 0., ..bg });
        if app.theme == Theme::Black {
            bg = rgb(0).into();
            content = bg;
        } else if app.look.background(app.theme, app.settings.mica)
            == WindowBackgroundAppearance::Opaque
        {
            bg.a = 1.;
        } else if app.glass.as_ref().is_some_and(|g| g.ready) {
            (bg.a, content.a) = app.look.glass.washes(dark);
        } else if host("window").is_none() {
            bg.a = if dark { 0.88 } else { 0.95 };
        }
        let text = get("text", if dark { 0xf2f1ef } else { 0x26272b });
        let accent = get(
            "accent",
            app.look
                .accent
                .unwrap_or(if dark { 0xffc96b } else { 0xa85a09 }),
        );
        Self {
            bg,
            content,
            rail: host("sidebar").unwrap_or_else(|| {
                get("sidebar", if dark { 0x17181c } else { 0xf2f1ee }).opacity(0.86)
            }),
            panel: get("card", if dark { 0x2d2e33 } else { 0xffffff }),
            text,
            muted: get("text_secondary", if dark { 0xaaaab3 } else { 0x6a6b71 }),
            accent,
            hover: host("hover").unwrap_or_else(|| text.opacity(0.075)),
            selected: host("selection")
                .unwrap_or_else(|| accent.opacity(if dark { 0.16 } else { 0.12 })),
            danger: get("danger", if dark { 0xff9990 } else { 0xb8312a }),
        }
    }
}

fn icon(name: &str) -> Svg {
    let path = match name {
        "grip" => "M9 5H9.2M15 5H15.2M9 12H9.2M15 12H15.2M9 19H9.2M15 19H15.2",
        "plus" => "M5 12H19M12 5V19",
        "add-row" => "M3 4H21V11H3ZM12 14V22M8 18H16",
        "add-col" => "M4 3H11V21H4ZM14 12H22M18 8V16",
        "header-row" => "M3 4H21V20H3ZM3 10H21M6 7H18M12 10V20",
        "promote" => "M4 4H20M12 20V8M7 13L12 8L17 13",
        "align-left" => "M4 5H20M4 10H14M4 15H20M4 20H14",
        "align-center" => "M4 5H20M7 10H17M4 15H20M7 20H17",
        "align-right" => "M4 5H20M10 10H20M4 15H20M10 20H20",
        "trash" => "M3 6H21M9 6V3H15V6M6 6L7 21H17L18 6M10 10V17M14 10V17",
        "slash" => "M17 3L7 21",
        "link" => "M10 13L14 9M9 8L11 6A5 5 0 0 1 18 13L16 15M15 16L13 18A5 5 0 0 1 6 11L8 9",
        "table" => "M3 4H21V20H3ZM3 9H21M3 14.5H21M12 9V20",
        "live" => "M4 5H13M4 10H10M4 15H7M10 20L11 16L19 8L22 11L14 19ZM17 10L20 13",
        "source" => "M5 2H15L20 7V22H5ZM14 2V8H20M10 12L7.5 15L10 18M15 12L17.5 15L15 18",
        "preview" => "M2 12Q12 -3 22 12Q12 27 2 12ZM15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12",
        "open" => {
            "M3 17V6Q3 4 5 4H10L13 7H19Q21 7 21 9V10M3 19L6 11H22L19 19Q19 20 17 20H5Q3 20 3 19Z"
        }
        "sidebar" => "M5 4H19Q21 4 21 6V18Q21 20 19 20H5Q3 20 3 18V6Q3 4 5 4ZM9 4V20",
        "new" => {
            "M12 5H5Q3 5 3 7V19Q3 21 5 21H17Q19 21 19 19V12M10 14L11 10L19 2L22 5L14 13ZM17 4L20 7"
        }
        "pin" => "M8 3H16M9 3V9L5 14V15H19V14L15 9V3M12 15V22",
        "close" => "M6 6L18 18M6 18L18 6",
        "search" => "M17 10A7 7 0 1 1 3 10A7 7 0 1 1 17 10M15 15L21 21",
        "menu" => "M4 12H4.4M11.8 12H12.2M19.6 12H20",
        "preferences" => {
            "M3 7H6M12 7H21M3 17H12M18 17H21M6 7A3 3 0 1 0 12 7A3 3 0 1 0 6 7M12 17A3 3 0 1 0 18 17A3 3 0 1 0 12 17"
        }
        "check" => "M4 12L9 17L20 6",
        "bold" => "M6 4H13A4 4 0 0 1 13 12H6M7 4V20M6 20H14A4 4 0 0 0 14 12H7",
        "italic" => "M10 4H20M4 20H14M15 4L9 20",
        "heading" => "M4 5V19M15 5V19M4 12H15M18 13L20 11V19",
        "bullet" => "M4 6H5M4 12H5M4 18H5M10 6H21M10 12H21M10 18H21",
        "checklist" => "M2 6L4 8L8 4M2 16L4 18L8 14M12 6H22M12 16H22",
        "code" => "M7 7L2 12L7 17M17 7L22 12L17 17M14 4L10 20",
        "reset" => {
            "M3 4V10H9M3 10C4 6 7.5 3.5 12 3.5C17 3.5 21 7.3 21 12.2C21 17 17 21 12 21C8.5 21 5.5 19 4 16"
        }
        "theme" => "M12 2A10 10 0 1 0 12 22A10 10 0 1 0 12 2M12 2V22M15 5V19M18 7V17",
        "keyboard" => {
            "M3 5H21V19H3ZM6 9H7M10 9H11M14 9H15M18 9H18.1M6 12H7M10 12H11M14 12H15M18 12H18.1M8 15H16"
        }
        _ => "M6 3H18Q20 3 20 5V15L14 21H6Q4 21 4 19V5Q4 3 6 3ZM14 21V15H20M8 8H16M8 12H13",
    };
    let width = match name {
        "menu" | "grip" => 3.2,
        "bold" => 2.9,
        _ => 1.7,
    };
    svg().data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" stroke="black" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#).as_bytes()).size(px(17.))
}

pub(super) struct SourceText {
    text: SharedString,
    spans: Vec<markdown::Span>,
    highlighted: bool,
}

fn styled(
    text: SharedString,
    spans: &[(Range<usize>, Kind)],
    selected: Range<usize>,
    p: Palette,
) -> StyledText {
    let mut highlights = Vec::new();
    let mut fonts = Vec::new();
    let mut pos = 0;
    let mut add = |r: Range<usize>, k: Kind| {
        if r.is_empty() {
            return;
        }
        let mut h = HighlightStyle::default();
        match k {
            Kind::Marker => h.color = Some(p.muted),
            Kind::Link => {
                h.color = Some(p.accent);
                h.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(p.accent),
                    wavy: false,
                });
            }
            Kind::Heading => {
                h.font_weight = Some(FontWeight::BOLD);
                h.color = Some(p.accent)
            }
            Kind::Strong => h.font_weight = Some(FontWeight::BOLD),
            Kind::Emphasis => h.font_style = Some(FontStyle::Italic),
            Kind::Code => {
                h.background_color = Some(p.hover);
                fonts.push((r.clone(), SharedString::from("Cascadia Mono")));
            }
            Kind::Done => {
                h.color = Some(p.muted);
                h.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(p.muted),
                })
            }
            Kind::Plain => {}
        }
        let a = r.start.max(selected.start);
        let b = r.end.min(selected.end);
        if a < b {
            if r.start < a {
                highlights.push((r.start..a, h))
            }
            highlights.push((
                a..b,
                HighlightStyle {
                    background_color: Some(p.selected),
                    ..h
                },
            ));
            if b < r.end {
                highlights.push((b..r.end, h))
            }
        } else {
            highlights.push((r, h))
        }
    };
    for (r, kind) in spans {
        if pos < r.start {
            add(pos..r.start, Kind::Plain)
        }
        add(r.clone(), *kind);
        pos = r.end;
    }
    if pos < text.len() {
        add(pos..text.len(), Kind::Plain)
    }
    StyledText::new(text)
        .with_highlights(highlights)
        .with_font_family_overrides(fonts)
}

struct Hint(Palette, &'static str, SharedString);
impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let Self(p, label, ref keys) = *self;
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(7.))
            .shadow_md()
            .border_1()
            .border_color(p.hover)
            .bg(Hsla { a: 1., ..p.panel })
            .text_color(p.text)
            .text_size(px(12.))
            .child(label)
            .when(!keys.is_empty(), |d| {
                d.child(div().text_color(p.muted).child(keys.clone()))
            })
    }
}

fn hint(
    p: Palette,
    label: &'static str,
    keys: &'static str,
) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |_, cx| cx.new(|_| Hint(p, label, keys.into())).into()
}

fn action_hint(
    settings: &Settings,
    p: Palette,
    cmd: Cmd,
    active: bool,
) -> impl Fn(&mut Window, &mut App) -> AnyView + use<> {
    let keys = SharedString::from(cmd.key(settings).to_owned());
    let label = match cmd {
        Cmd::Headings => i18n::t(Key::HintHeadings),
        Cmd::TableMenu => i18n::t(Key::HintTableOptions),
        Cmd::Pin if active => i18n::t(Key::HintUnpinWindow),
        Cmd::Pin => i18n::t(Key::HintKeepOnTop),
        Cmd::Sidebar if active => i18n::t(Key::HintHideSidebar),
        Cmd::Sidebar => i18n::t(Key::HintShowSidebar),
        _ => cmd.label(),
    };
    move |_, cx| cx.new(|_| Hint(p, label, keys.clone())).into()
}

fn pending_dot(p: Palette) -> Div {
    div()
        .flex_shrink_0()
        .size(px(6.))
        .rounded_full()
        .bg(p.accent)
}

impl Notes {
    // Routine background writes should not flash a warning on each edit.
    fn show_pending(&self) -> bool {
        self.dirty && (self.manual() || self.save_failed)
    }

    fn button(
        &self,
        id: &'static str,
        cmd: Cmd,
        active: bool,
        p: Palette,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .tooltip(action_hint(&self.settings, p, cmd, active))
            .size(px(30.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(if active { p.accent } else { p.muted })
            .when(active, |d| d.bg(p.selected))
            .hover(move |d| d.bg(p.hover).text_color(p.text))
            .cursor_pointer()
            .child(icon(id).text_color(if active { p.accent } else { p.muted }))
            .on_click(cx.listener(move |s, _, w, cx| {
                if matches!(cmd, Cmd::Headings | Cmd::TableMenu) {
                    let at = w.mouse_position();
                    s.menu_anchor = (point(at.x - px(12.), at.y - px(14.)), px(28.));
                }
                s.run(cmd, cx)
            }))
    }
    fn format_bar(&self, p: Palette, compact: bool, cx: &Context<Self>) -> Div {
        let mut row = div()
            .flex()
            .items_start()
            .flex_shrink_0()
            .pr(px(6.))
            .gap(px(3.));
        if self.preview.is_some() {
            row = row.child(
                div()
                    .flex_1()
                    .pl(px(16.))
                    .py(px(9.))
                    .text_color(p.muted)
                    .child(i18n::t(Key::ViewPreview)),
            );
        } else {
            row = row.child(self.format_controls(p, compact, cx));
        }
        if self.markdown() {
            for mode in MarkdownView::ALL {
                let label = mode.label();
                let glyph = match mode {
                    MarkdownView::Live => "live",
                    MarkdownView::Source => "source",
                    MarkdownView::Preview => "preview",
                };
                let active = mode == self.view_mode;
                row = row.child(
                    div()
                        .id(("view", mode as usize))
                        .mt(px(4.))
                        .size(px(if compact { 25. } else { 28. }))
                        .flex_shrink_0()
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .tooltip(hint(p, label, ""))
                        .when(active, |d| d.bg(p.selected))
                        .when(!active, |d| d.hover(move |d| d.bg(p.hover)))
                        .child(icon(glyph).text_color(if active { p.accent } else { p.muted }))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if s.view_mode != mode {
                                s.set_view(mode);
                                cx.notify();
                            }
                        })),
                );
            }
        }
        row
    }
    fn format_controls(&self, p: Palette, compact: bool, cx: &Context<Self>) -> Div {
        let selection = self.body.selection();
        let text = &self.body.text;
        let wrapped = |start: &str, end: &str| {
            text[..selection.start].ends_with(start) && text[selection.end..].starts_with(end)
        };
        let line = &text[self.body.line()];
        let task = ["- [ ] ", "- [x] ", "- [X] "]
            .iter()
            .any(|m| line.trim_start().starts_with(m));
        let bold = wrapped("**", "**");
        let mut bar = div()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .py(px(4.))
            .pl(px(if compact { 6. } else { 19. }))
            .gap(px(2.));
        for (id, cmd, active) in [
            ("heading", Cmd::Headings, line.starts_with('#')),
            ("bold", Cmd::Bold, bold),
            (
                "italic",
                Cmd::Italic,
                wrapped("*", "*") && (!bold || wrapped("***", "***")),
            ),
            ("bullet", Cmd::Bullet, line.starts_with("- ") && !task),
            ("checklist", Cmd::Check, task),
            ("code", Cmd::Code, wrapped("```\n", "\n```")),
            ("link", Cmd::Link, false),
            (
                "table",
                if self.markdown() && !self.can_run(Cmd::Table) {
                    Cmd::TableMenu
                } else {
                    Cmd::Table
                },
                false,
            ),
        ] {
            if !self.can_run(cmd) {
                continue;
            }
            if matches!(cmd, Cmd::Bullet | Cmd::Code) {
                bar = bar.child(
                    div()
                        .mx(px(3.))
                        .w(px(1.))
                        .h(px(14.))
                        .bg(p.text.opacity(0.14)),
                );
            }
            bar = bar.child(
                self.button(id, cmd, self.markdown() && active, p, cx)
                    .size(px(if compact { 27. } else { 30. })),
            );
        }
        bar
    }

    fn header(&self, name: String, p: Palette, cx: &Context<Self>) -> Div {
        let title_action = if self.external() {
            Cmd::SaveAs
        } else {
            Cmd::Rename
        };
        div()
            .h(px(48.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(3.))
            .flex_shrink_0()
            .child(self.button("sidebar", Cmd::Sidebar, self.session.sidebar, p, cx))
            .child(self.button("new", Cmd::New, false, p, cx))
            .child(self.button("open", Cmd::OpenFile, false, p, cx))
            .child(self.button("preferences", Cmd::Settings, false, p, cx))
            .child(
                div()
                    .h_full()
                    .flex_1()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .id("title")
                    .tooltip(action_hint(&self.settings, p, title_action, false))
                    .max_w(relative(0.29))
                    .px(px(10.))
                    .py(px(5.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(p.hover))
                    .font_weight(FontWeight::SEMIBOLD)
                    // Balance the trailing indicator so the title never shifts.
                    .child(div().size(px(6.)).flex_shrink_0())
                    .child(div().min_w_0().truncate().child(name))
                    .child(pending_dot(p).when(!self.show_pending(), |d| d.invisible()))
                    .on_click(cx.listener(move |s, _, _, cx| s.run(title_action, cx))),
            )
            .child(
                div()
                    .h_full()
                    .flex_1()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(self.button("pin", Cmd::Pin, self.session.pinned, p, cx))
            .child(self.button("menu", Cmd::Palette, false, p, cx))
            .child(self.button("close", Cmd::window_close(&self.settings), false, p, cx))
    }
    fn editor(&mut self, body: bool, p: Palette, w: &Window, cx: &Context<Self>) -> Div {
        let active = if body { self.mode == Mode::Write } else { true };
        let b = if body { &self.body } else { &self.field };
        let placeholder = if body {
            i18n::t(Key::PlaceholderStartWriting)
        } else {
            i18n::t(match self.mode {
                Mode::Search => Key::PlaceholderSearchNotes,
                Mode::Rename => Key::PlaceholderFilename,
                Mode::Find => Key::PlaceholderFindText,
                Mode::Palette => match self.menu {
                    Menu::Blocks => Key::PlaceholderInsertBlock,
                    Menu::Headings => Key::PlaceholderHeadingLevel,
                    Menu::Table => Key::PlaceholderTableOptions,
                    Menu::All => Key::PlaceholderTypeCommand,
                },
                _ => Key::PlaceholderTypeCommand,
            })
        };
        let highlight =
            body && self.markdown() && self.settings.editor_options().source_highlighting;
        let (text, spans): (SharedString, &[markdown::Span]) = if b.text.is_empty() {
            (placeholder.into(), &[])
        } else if body {
            if self
                .source
                .as_ref()
                .is_some_and(|s| s.highlighted != highlight)
            {
                self.source = None;
            }
            // Moving the caret or repainting chrome must not reparse or copy the file.
            let source = self.source.get_or_insert_with(|| {
                let text = if b.text.ends_with('\n') {
                    // GPUI needs a glyph on the final empty line for hit testing.
                    let mut padded = String::with_capacity(b.text.len() + 1);
                    padded.push_str(&b.text);
                    padded.push(' ');
                    SharedString::from(padded)
                } else {
                    SharedString::from(b.text.snapshot())
                };
                let spans = if highlight {
                    markdown::spans(&text)
                } else {
                    vec![]
                };
                SourceText {
                    text,
                    spans,
                    highlighted: highlight,
                }
            });
            (source.text.clone(), &source.spans)
        } else {
            (SharedString::from(&*b.text), &[])
        };
        let selection = if active { b.selection() } else { 0..0 };
        let show_caret =
            active && !self.sidebar_focused && selection.is_empty() && w.is_window_active();
        let styled = styled(text, spans, selection, p);
        let layout = styled.layout().clone();
        let pos = b.head;
        let mut content = div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .cursor_text()
            .text_color(if b.text.is_empty() {
                p.muted.opacity(0.75)
            } else {
                p.text
            })
            .when(body, |d| {
                d.text_size(px(16. * self.look.scale))
                    .line_height(px(26. * self.look.scale))
            })
            .when(!body, |d| {
                d.text_size(px(14. * self.look.scale))
                    .line_height(px(24.))
                    .whitespace_nowrap()
                    .overflow_hidden()
            })
            .child(styled);
        if active {
            self.layout = Some(layout.clone());
            let entity = cx.entity();
            let focus = self.focus.clone();
            let scroll = self.scroll.clone();
            let reveal = std::mem::take(&mut self.reveal);
            content = content
                .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, w, cx| {
                            w.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, entity.clone()),
                                cx,
                            );
                            if let Some(at) = layout.position_for_index(pos) {
                                let h = layout.line_height();
                                if show_caret {
                                    w.paint_quad(fill(
                                        Bounds::new(
                                            point(at.x, at.y + px(2.)),
                                            size(px(1.6), h - px(4.)),
                                        ),
                                        p.accent,
                                    ))
                                }
                                if body && reveal {
                                    let viewport = scroll.bounds();
                                    let delta = if at.y < viewport.top() {
                                        viewport.top() - at.y
                                    } else if at.y + h > viewport.bottom() {
                                        viewport.bottom() - at.y - h
                                    } else {
                                        px(0.)
                                    };
                                    if delta != px(0.) {
                                        scroll.set_offset(scroll.offset() + point(px(0.), delta));
                                        w.on_next_frame(move |_, cx| cx.notify(entity.entity_id()))
                                    }
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
        }
        content
    }
    fn sidebar_width(w: &Window, preferred: Option<f32>) -> Pixels {
        let width = f32::from(w.viewport_size().width);
        let default = if width < 520. { 162. } else { 210. };
        px(preferred
            .unwrap_or(default)
            .clamp(150., (width - 218.).max(150.)))
    }

    pub(super) fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.dragging = false;
        if self.sidebar_drag_offset.take().is_some() {
            self.persist();
            cx.notify();
        }
    }

    fn sidebar(&mut self, p: Palette, w: &Window, cx: &Context<Self>) -> Div {
        let searching = self.mode == Mode::Search;
        let mut field = div()
            .id("search")
            .tooltip(action_hint(&self.settings, p, Cmd::Search, false))
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(9.))
            .h(px(34.))
            .rounded(px(9.))
            .bg(p.hover)
            .cursor_text()
            .text_color(p.muted)
            .child(icon("search").text_color(p.muted));
        if searching {
            field = field.child(div().flex_1().min_w_0().child(self.editor(false, p, w, cx)))
        } else {
            field = field
                .child(i18n::t(Key::PlaceholderSearchNotes))
                .on_click(cx.listener(|s, _, _, cx| s.run(Cmd::Search, cx)))
        }
        let count = if searching {
            self.results.len()
        } else {
            self.notes.len()
        };
        let entity = cx.entity();
        let rows = if count == 0 {
            div()
                .p(px(12.))
                .text_color(p.muted)
                .child(if searching && self.searching.is_some() {
                    i18n::t(Key::StatusLoading)
                } else if searching {
                    i18n::t(Key::SidebarNoMatches)
                } else {
                    i18n::t(Key::SidebarNoSavedNotes)
                })
                .into_any_element()
        } else {
            uniform_list("notes", count, move |range, _, cx| {
                let app = entity.read(cx);
                let mut requests = Vec::new();
                let rows = range
                    .map(|i| {
                        let index = if searching { app.results[i] } else { i };
                        let note = &app.notes[index];
                        let pending = if app.active == Some(index) {
                            app.show_pending()
                        } else {
                            note.draft.is_some()
                        };
                        let chosen = if searching {
                            app.cursor == i
                        } else {
                            app.active == Some(index)
                        };
                        let previews = app.settings.editor_options().note_previews;
                        if previews && note.needs_preview.replace(false) {
                            requests.push((index, note.path.clone()));
                        }
                        let height = (if previews { 60. } else { 39. })
                            + 36. * (app.look.scale - 1.).max(0.);
                        div().h(px(height + 3.)).child(
                            div()
                                .id(("note", i))
                                .rounded(px(9.))
                                .p(px(9.))
                                .border_1()
                                .border_color(p.accent.opacity(0.))
                                .h(px(height))
                                .cursor_pointer()
                                .when(chosen, |d| d.bg(p.selected))
                                .when(chosen && app.sidebar_focused, |d| d.border_color(p.accent))
                                .when(!chosen, |d| d.hover(move |d| d.bg(p.hover)))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(7.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(
                                            div().min_w_0().truncate().child(
                                                app.settings
                                                    .display_title(note.proposed_name())
                                                    .to_owned(),
                                            ),
                                        )
                                        .when(!pending, |d| d.child(pending_dot(p).invisible()))
                                        .when(pending, |d| {
                                            d.child(pending_dot(p).id(("draft", i)).tooltip(hint(
                                                p,
                                                i18n::t(Key::HintUnsavedChanges),
                                                "",
                                            )))
                                        }),
                                )
                                .when(previews, |d| {
                                    d.child(
                                        div()
                                            .mt(px(3.))
                                            .text_size(px(12. * app.look.scale))
                                            .truncate()
                                            .text_color(p.muted)
                                            .child(if note.scratch {
                                                i18n::t(Key::SidebarNewFile).to_owned()
                                            } else if note.external {
                                                note.path
                                                    .parent()
                                                    .map(|p| p.display().to_string())
                                                    .unwrap_or_default()
                                            } else if note.preview.is_empty() {
                                                i18n::t(Key::SidebarEmptyNote).to_owned()
                                            } else {
                                                note.preview.clone()
                                            }),
                                    )
                                })
                                .on_click({
                                    let this = entity.clone();
                                    let path = note.path.clone();
                                    move |_, _, cx| {
                                        this.update(cx, |s, cx| {
                                            s.queue(
                                                Action::Select(
                                                    path.clone(),
                                                    SelectionSource::Sidebar,
                                                ),
                                                cx,
                                            )
                                        })
                                    }
                                }),
                        )
                    })
                    .collect();
                if !requests.is_empty() {
                    let _ = app.tx.send(Job::Previews(requests));
                }
                rows
            })
            .flex_1()
            .min_h_0()
            .track_scroll(&self.note_list)
            .into_any_element()
        };
        let width = Self::sidebar_width(w, self.session.sidebar_width);
        let grip = div()
            .id("sidebar-resize")
            .absolute()
            .right_0()
            .top_0()
            .h_full()
            .w(px(9.))
            .cursor_col_resize()
            .group("sidebar-resize")
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(1.))
                    .h(px(36.))
                    .when(self.sidebar_drag_offset.is_some(), |d| {
                        d.bg(p.accent.opacity(0.3))
                    })
                    .group_hover("sidebar-resize", move |d| d.bg(p.accent.opacity(0.18))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if e.click_count == 2 {
                        s.session.sidebar_width = None;
                        s.persist();
                    } else {
                        s.sidebar_drag_offset = Some(e.position.x - width);
                    }
                    cx.notify();
                }),
            );
        div()
            .relative()
            .w(width)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .p(px(10.))
            .gap(px(10.))
            .bg(p.rail)
            .rounded(px(13.))
            .ml(px(10.))
            .child(field)
            .child(rows)
            .child(grip)
    }
    fn dialog(&mut self, p: Palette, w: &Window, cx: &Context<Self>) -> AnyElement {
        if self.mode == Mode::Palette && self.menu != Menu::All {
            return self.context_popup(p, w, cx);
        }
        let mut card = div()
            .id("card")
            .flex()
            .flex_col()
            .w(relative(0.86))
            .max_w(px(430.))
            .max_h(relative(0.84))
            .bg(p.panel)
            .rounded(px(16.))
            .shadow_lg()
            .p(px(10.))
            .gap(px(6.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if self.mode == Mode::Palette {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(8.))
                    .text_color(p.muted)
                    .child(
                        icon(match self.menu {
                            Menu::Blocks => "slash",
                            Menu::Headings => "heading",
                            Menu::Table => "table",
                            Menu::All => "search",
                        })
                        .text_color(p.muted),
                    )
                    .child(div().flex_1().min_w_0().child(self.editor(false, p, w, cx))),
            );
            let mut list = div()
                .id("commands")
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.list);
            if self.results.is_empty() {
                list = list.child(
                    div()
                        .p(px(12.))
                        .text_color(p.muted)
                        .child(i18n::t(Key::DialogNoMatchingCommands)),
                )
            }
            for (i, &which) in self.results.iter().enumerate() {
                let (cmd, _, label, _) = COMMANDS[which];
                let key = cmd.key(&self.settings).to_owned();
                list = list.child(
                    div()
                        .id(("command", which))
                        .flex()
                        .items_center()
                        .justify_between()
                        .px(px(12.))
                        .h(px(35.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .when(i == self.cursor, |d| d.bg(p.selected))
                        .hover(move |d| d.bg(p.hover))
                        .when(
                            matches!(
                                cmd,
                                Cmd::Delete
                                    | Cmd::Grid(
                                        TableAction::DeleteRow
                                            | TableAction::DeleteColumn
                                            | TableAction::DeleteTable
                                    )
                            ),
                            |d| d.text_color(p.danger),
                        )
                        .child(i18n::t(label))
                        .child(
                            div()
                                .text_size(px(12. * self.look.scale))
                                .text_color(p.muted)
                                .child(key),
                        )
                        .on_click(cx.listener(move |s, _, _, cx| s.run(cmd, cx))),
                )
            }
            card = card.child(list)
        } else {
            let delete = self.mode == Mode::Delete;
            let convert = matches!(self.mode, Mode::Convert(_));
            let discard = self.mode == Mode::Discard;
            let find = self.mode == Mode::Find;
            card = card.p(px(18.)).gap(px(14.)).child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(16. * self.look.scale))
                    .child(if convert {
                        i18n::t(Key::DialogConvertTitle)
                    } else if discard {
                        i18n::t(Key::DialogDiscardTitle)
                    } else if find {
                        i18n::t(Key::DialogFindTitle)
                    } else if delete {
                        i18n::t(Key::DialogDeleteTitle)
                    } else {
                        i18n::t(Key::DialogRenameTitle)
                    }),
            );
            if convert {
                let message = match self.current() {
                    Some(n) if n.suggested.is_some() => i18n::t(Key::DialogConvertDraft).to_owned(),
                    Some(n) if n.external => {
                        i18n::fmt(Key::DialogConvertExternal, &[("stem", n.stem())])
                    }
                    Some(n) => i18n::fmt(Key::DialogConvertLibrary, &[("stem", n.stem())]),
                    None => i18n::t(Key::DialogConvertNew).to_owned(),
                };
                card = card.child(div().text_color(p.muted).child(message))
            } else if discard {
                card = card.child(
                    div()
                        .text_color(p.muted)
                        .child(i18n::t(Key::DialogDiscardBody)),
                )
            } else if delete {
                card = card
                    .child(
                        div()
                            .truncate()
                            .child(self.current().map_or_else(String::new, |n| n.title.clone())),
                    )
                    .child(
                        div()
                            .text_color(p.muted)
                            .child(i18n::t(Key::DialogDeleteBody)),
                    )
            } else {
                card = card.child(
                    div()
                        .p(px(9.))
                        .rounded(px(8.))
                        .bg(p.hover)
                        .child(self.editor(false, p, w, cx)),
                )
            }
            card = card.child(
                div()
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .id("cancel")
                            .tooltip(hint(p, i18n::t(Key::HintCancel), "Esc"))
                            .px(px(10.))
                            .py(px(7.))
                            .cursor_pointer()
                            .child(i18n::t(Key::DialogCancel))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.cancel(cx);
                                cx.notify()
                            })),
                    )
                    .child(
                        div()
                            .id("accept")
                            .tooltip(hint(p, i18n::t(Key::HintConfirm), "Enter"))
                            .rounded(px(8.))
                            .bg(p.hover)
                            .px(px(14.))
                            .py(px(7.))
                            .cursor_pointer()
                            .text_color(if delete || discard {
                                p.danger
                            } else {
                                p.accent
                            })
                            .child(if delete {
                                i18n::t(Key::DialogDelete)
                            } else if convert {
                                i18n::t(Key::DialogConvert)
                            } else if discard {
                                i18n::t(Key::DialogDiscard)
                            } else if find {
                                i18n::t(Key::DialogFindNext)
                            } else {
                                i18n::t(Key::DialogSave)
                            })
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.accept(cx);
                                cx.notify()
                            })),
                    ),
            )
        }
        let outer = div()
            .id("overlay")
            .absolute()
            .inset_0()
            .occlude()
            .bg(black().opacity(0.22))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(42.))
            .child(card)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.cancel(cx);
                    cx.notify()
                }),
            );
        if self.look.reduce_motion || cx.reduce_motion() {
            outer.into_any_element()
        } else {
            outer
                .with_animation(
                    "appear",
                    Animation::new(Duration::from_millis(120)),
                    |d, t| d.opacity(1. - (1. - t).powi(3)),
                )
                .into_any_element()
        }
    }
}
impl Render for Notes {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .settings
            .display_title(&self.proposed_name())
            .to_owned();
        let title = format!(
            "{name}{} — RustyNotes",
            if self.show_pending() { " *" } else { "" }
        );
        if title != self.caption {
            w.set_window_title(&title);
            self.caption = title
        }
        if !self.native.visible() {
            return div().id("rustynotes").track_focus(&self.focus);
        }
        self.start_search(cx);
        let p = Palette::new(self, w);
        let mut root = div()
            .id("rustynotes")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(p.bg)
            .font_family(self.look.font.clone().unwrap_or_else(|| "Segoe UI".into()))
            .text_size(px(13. * self.look.scale))
            .text_color(p.text)
            .track_focus(&self.focus)
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| s.open_paths(paths.paths(), cx)))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if let Some(offset) = s.sidebar_drag_offset {
                    if e.pressed_button == Some(MouseButton::Left) {
                        let width = Self::sidebar_width(w, Some((e.position.x - offset).into()));
                        let width = Some(width.into());
                        if s.session.sidebar_width != width {
                            s.session.sidebar_width = width;
                            cx.notify();
                        }
                    } else {
                        s.end_drag(cx);
                    }
                } else {
                    s.drag(e, w, cx);
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, cx| s.end_drag(cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, cx| s.end_drag(cx)));
        root = root.child(self.header(name, p, cx));
        let mut main = div().flex().flex_1().min_h_0();
        let mut editor_width = w.viewport_size().width;
        if self.session.sidebar || self.mode == Mode::Search {
            editor_width -= Self::sidebar_width(w, self.session.sidebar_width) + px(10.);
            main = main.child(self.sidebar(p, w, cx))
        }
        let markdown = self.markdown();
        if markdown && self.view_mode == MarkdownView::Preview {
            self.preview
                .get_or_insert_with(|| ReadingView::new(&self.body.text));
        } else {
            self.preview = None;
        }
        self.live.clear();
        let mut document = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(p.content)
            .rounded(px(10.));
        let options = self.settings.editor_options();
        if options.toolbar && (markdown || options.text_toolbar) && self.can_run(Cmd::Bold) {
            document = document.child(self.format_bar(p, editor_width < px(400.), cx));
        }
        let paged = !markdown && (self.body.text.len() >= 16 * 1024 || self.pages.is_some());
        let editor = if let Some(preview) = &mut self.preview {
            preview::render(preview, p, self.look.scale, cx)
        } else if self.view_mode == MarkdownView::Live && markdown {
            self.live_editor(p, w, cx)
        } else if paged {
            self.paged_editor(p, w, cx)
        } else {
            self.pages = None;
            let write = self.editor(true, p, w, cx);
            div()
                .id("editor")
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .px(px(26.))
                .py(px(12.))
                .cursor_text()
                .child(write)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e, w, cx| {
                        if s.mode == Mode::Search {
                            s.cancel(cx);
                            cx.notify()
                        } else if s.mode == Mode::Write && !s.dragging {
                            s.mouse(e, w, cx)
                        }
                    }),
                )
        };
        let status_key = if self.busy == Busy::Loading {
            Key::StatusLoading
        } else if !self.manual() && !self.show_pending() {
            Key::StatusAutosaveOn
        } else if self.busy == Busy::Saving {
            Key::StatusSaving
        } else if self.dirty {
            Key::StatusUnsaved
        } else if self.current().is_some_and(|n| n.scratch) {
            Key::StatusNewFile
        } else if self.active.is_none() {
            Key::StatusNewNote
        } else {
            Key::StatusSaved
        };
        let label = i18n::t(status_key);
        let mut footer = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .min_h(px(35.))
            .px(px(19.))
            .text_color(p.muted)
            .text_size(px(12. * self.look.scale));
        if let Some(msg) = self.error.clone() {
            footer = footer.child(
                div()
                    .id("error")
                    .cursor_pointer()
                    .text_color(p.danger)
                    .child(msg)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.error = None;
                        cx.notify()
                    })),
            )
        } else {
            footer = footer
                .child(
                    div()
                        .id("save-status")
                        .tooltip(action_hint(&self.settings, p, Cmd::Save, false))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .when(status_key == Key::StatusSaved, |d| {
                            d.child(icon("check").size(px(14.)).text_color(p.muted))
                        })
                        .child(label)
                        .when(
                            self.current().is_some()
                                && w.viewport_size().width >= px(450. * self.look.scale),
                            |d| {
                                let f = self.current().unwrap().format;
                                d.child(format!("  ·  {}  ·  {}", f.label(), f.newline()))
                            },
                        ),
                )
                .child(
                    div()
                        .id("keys")
                        .tooltip(action_hint(&self.settings, p, Cmd::Palette, false))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .hover(move |d| d.text_color(p.text))
                        .child(i18n::t(Key::StatusCommands))
                        .child(
                            div()
                                .rounded(px(5.))
                                .px(px(5.))
                                .py(px(2.))
                                .bg(p.hover)
                                .child(Cmd::Palette.key(&self.settings).replace('+', " ")),
                        )
                        .on_click(cx.listener(|s, _, _, cx| s.run(Cmd::Palette, cx))),
                )
        }
        root = root
            .child(main.child(document.child(editor)))
            .when(options.status_bar || self.error.is_some(), |d| {
                d.child(footer)
            });
        if matches!(
            self.mode,
            Mode::Palette
                | Mode::Rename
                | Mode::Delete
                | Mode::Convert(_)
                | Mode::Discard
                | Mode::Find
        ) {
            root = root.child(self.dialog(p, w, cx))
        }
        root
    }
}
