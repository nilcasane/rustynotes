use super::*;
mod preferences;
use crate::{
    config::color,
    markdown::{self, Kind},
};
pub(super) use preferences::{capture_global, open_preferences};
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
        "reset" => {
            "M3 4V10H9M3 10C4 6 7.5 3.5 12 3.5C17 3.5 21 7.3 21 12.2C21 17 17 21 12 21C8.5 21 5.5 19 4 16"
        }
        "theme" => "M12 2A10 10 0 1 0 12 22A10 10 0 1 0 12 2M12 2V22M15 5V19M18 7V17",
        "keyboard" => {
            "M3 5H21V19H3ZM6 9H7M10 9H11M14 9H15M18 9H18.1M6 12H7M10 12H11M14 12H15M18 12H18.1M8 15H16"
        }
        _ => "M6 3H18Q20 3 20 5V15L14 21H6Q4 21 4 19V5Q4 3 6 3ZM14 21V15H20M8 8H16M8 12H13",
    };
    let width = if name == "menu" { 3.2 } else { 1.7 };
    svg().data(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" fill="none" stroke="black" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"><path d="{path}"/></svg>"#).as_bytes()).size(px(17.))
}

fn styled(
    text: &str,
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
    StyledText::new(text.to_owned())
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
    let label = shortcuts::commands()
        .find(|&(c, _, _)| c == cmd)
        .map_or("RustyNotes", |(_, label, _)| label);
    let keys = SharedString::from(cmd.key(settings).to_owned());
    let label = match cmd {
        Cmd::Pin if active => "Unpin window",
        Cmd::Pin => "Keep on top",
        Cmd::Sidebar if active => "Hide sidebar",
        Cmd::Sidebar => "Show sidebar",
        _ => label,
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
            .on_click(cx.listener(move |s, _, _, cx| s.run(cmd, cx)))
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
                    .when(self.dirty, |d| d.child(pending_dot(p)))
                    .child(div().min_w_0().truncate().child(name))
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
            .child(self.button("close", Cmd::Hide, false, p, cx))
    }
    fn editor(&mut self, body: bool, p: Palette, w: &Window, cx: &Context<Self>) -> Div {
        let active = if body { self.mode == Mode::Write } else { true };
        let b = if body { &self.body } else { &self.field };
        let placeholder = if body {
            "Start writing…"
        } else {
            match self.mode {
                Mode::Search => "Search notes",
                Mode::Rename => "Filename",
                Mode::Find => "Find text",
                _ => "Type a command…",
            }
        };
        let mut text = if b.text.is_empty() {
            placeholder.to_owned()
        } else {
            b.text.clone()
        };
        // A final space gives the caret a measurable last line after Enter.
        if text.ends_with('\n') {
            text.push(' ')
        }
        let spans = if body && self.markdown() {
            markdown::spans(&text)
        } else {
            vec![]
        };
        let selection = if active { b.selection() } else { 0..0 };
        let show_caret =
            active && !self.sidebar_focused && selection.is_empty() && w.is_window_active();
        let styled = styled(&text, &spans, selection, p);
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
                .child("Search notes")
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
                .child(if searching {
                    "No matches"
                } else {
                    "No saved notes"
                })
                .into_any_element()
        } else {
            uniform_list("notes", count, move |range, _, cx| {
                let app = entity.read(cx);
                range
                    .map(|i| {
                        let index = if searching { app.results[i] } else { i };
                        let note = &app.notes[index];
                        let pending = if app.active == Some(index) {
                            app.dirty
                        } else {
                            note.draft.is_some()
                        };
                        let chosen = if searching {
                            app.cursor == i
                        } else {
                            app.active == Some(index)
                        };
                        let height = 60. + 36. * (app.look.scale - 1.).max(0.);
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
                                            div()
                                                .min_w_0()
                                                .truncate()
                                                .child(note.display_title().to_owned()),
                                        )
                                        .when(pending, |d| {
                                            d.child(pending_dot(p).id(("draft", i)).tooltip(hint(
                                                p,
                                                "Unsaved changes",
                                                "",
                                            )))
                                        }),
                                )
                                .child(
                                    div()
                                        .mt(px(3.))
                                        .text_size(px(12. * app.look.scale))
                                        .truncate()
                                        .text_color(p.muted)
                                        .child(if note.scratch {
                                            "New file".to_string()
                                        } else if note.external {
                                            note.path
                                                .parent()
                                                .map(|p| p.display().to_string())
                                                .unwrap_or_default()
                                        } else if note.preview.is_empty() {
                                            "Empty note".to_string()
                                        } else {
                                            note.preview.clone()
                                        }),
                                )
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
                    .collect()
            })
            .flex_1()
            .min_h_0()
            .track_scroll(&self.note_list)
            .into_any_element()
        };
        div()
            .w(px(if w.viewport_size().width < px(520.) {
                162.
            } else {
                210.
            }))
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
    }
    fn dialog(&mut self, p: Palette, w: &Window, cx: &Context<Self>) -> AnyElement {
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
                    .child(icon("search").text_color(p.muted))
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
                        .child("No matching commands"),
                )
            }
            for (i, &which) in self.results.iter().enumerate() {
                let (cmd, label, _) = COMMANDS[which];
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
                        .when(cmd == Cmd::Delete, |d| d.text_color(p.danger))
                        .child(label)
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
                        "Convert to Markdown?"
                    } else if discard {
                        "Discard this draft?"
                    } else if find {
                        "Find in document"
                    } else if delete {
                        "Move note to trash?"
                    } else {
                        "Name your note"
                    }),
            );
            if convert {
                let message = match self.current() {
                    Some(n) if n.suggested.is_some() => {
                        "Switch this draft to Markdown and apply the formatting.".to_string()
                    }
                    Some(n) if n.external => format!(
                        "Create {}.md with your edits and formatting. The original file stays unchanged.",
                        n.stem()
                    ),
                    Some(n) => format!(
                        "Rename this note to {}.md and apply the formatting.",
                        n.stem()
                    ),
                    None => "Create a Markdown note and apply the formatting.".to_string(),
                };
                card = card.child(div().text_color(p.muted).child(message))
            } else if discard {
                card = card.child(
                    div()
                        .text_color(p.muted)
                        .child("Your unsaved changes will be lost."),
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
                            .child("You can recover the file from the .trash folder."),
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
                            .tooltip(hint(p, "Cancel", "Esc"))
                            .px(px(10.))
                            .py(px(7.))
                            .cursor_pointer()
                            .child("Cancel")
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.cancel(cx);
                                cx.notify()
                            })),
                    )
                    .child(
                        div()
                            .id("accept")
                            .tooltip(hint(p, "Confirm", "Enter"))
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
                                "Delete"
                            } else if convert {
                                "Convert"
                            } else if discard {
                                "Discard"
                            } else if find {
                                "Find next"
                            } else {
                                "Save"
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
        let name = self.current().map_or_else(
            || {
                let mut name = self.proposed_name();
                if name.ends_with(".txt") {
                    name.truncate(name.len() - 4);
                }
                name
            },
            |note| note.display_title().to_owned(),
        );
        let title = format!("{}{} — RustyNotes", if self.dirty { "*" } else { "" }, name);
        if title != self.caption {
            w.set_window_title(&title);
            self.caption = title
        }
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
            .on_mouse_move(cx.listener(Self::drag))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| s.dragging = false),
            );
        root = root.child(self.header(name, p, cx));
        let mut main = div().flex().flex_1().min_h_0();
        if self.session.sidebar || self.mode == Mode::Search {
            main = main.child(self.sidebar(p, w, cx))
        }
        let write = self.editor(true, p, w, cx);
        let editor = div()
            .id("editor")
            .bg(p.content)
            .rounded(px(10.))
            .flex_1()
            .min_w_0()
            .h_full()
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
            );
        let label = if self.busy == Busy::Loading {
            "Loading…"
        } else if self.busy == Busy::Saving {
            "Saving…"
        } else if self.dirty {
            "Unsaved"
        } else if self.current().is_some_and(|n| n.scratch) {
            "New file"
        } else if self.active.is_none() {
            "New note"
        } else {
            "Saved"
        };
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
                        .when(label == "Saved", |d| {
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
                        .child("Commands")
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
        root = root.child(main.child(editor)).child(footer);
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
