use super::*;
use TableAction::*;

// Keep each heading in its first result so keyboard scroll indices stay aligned.
fn item(cmd: Cmd) -> (&'static str, &'static str, &'static str, &'static str) {
    match cmd {
        Cmd::Heading(n) => (
            i18n::t(Key::PopupSectionBasic),
            "",
            i18n::t(
                [
                    Key::PopupText,
                    Key::PopupHeading1,
                    Key::PopupHeading2,
                    Key::PopupHeading3,
                    Key::PopupHeading4,
                    Key::PopupHeading5,
                    Key::PopupHeading6,
                ][n],
            ),
            ["", "#", "##", "###", "####", "#####", "######"][n],
        ),
        Cmd::Bullet => (
            i18n::t(Key::PopupSectionLists),
            "bullet",
            i18n::t(Key::PopupBulletedList),
            "-",
        ),
        Cmd::Check => (
            i18n::t(Key::PopupSectionLists),
            "checklist",
            i18n::t(Key::PopupTodoList),
            "[ ]",
        ),
        Cmd::Table => (
            i18n::t(Key::PopupSectionLists),
            "table",
            i18n::t(Key::PopupTableItem),
            "",
        ),
        Cmd::Code => (
            i18n::t(Key::PopupSectionLists),
            "code",
            i18n::t(Key::PopupCodeBlock),
            "```",
        ),
        Cmd::Link => (
            i18n::t(Key::PopupSectionInline),
            "link",
            i18n::t(Key::PopupLink),
            "",
        ),
        Cmd::Bold => (
            i18n::t(Key::PopupSectionInline),
            "bold",
            i18n::t(Key::PopupBold),
            "**",
        ),
        Cmd::Italic => (
            i18n::t(Key::PopupSectionInline),
            "italic",
            i18n::t(Key::PopupItalic),
            "*",
        ),
        Cmd::Grid(InsertRow) => (
            i18n::t(Key::PopupSectionTable),
            "add-row",
            i18n::t(Key::PopupInsertRow),
            "",
        ),
        Cmd::Grid(InsertColumn) => (
            i18n::t(Key::PopupSectionTable),
            "add-col",
            i18n::t(Key::PopupInsertColumn),
            "",
        ),
        Cmd::Grid(HideHeader | ShowHeader) => (
            i18n::t(Key::PopupSectionTable),
            "header-row",
            i18n::t(Key::PopupHeaderRow),
            "",
        ),
        Cmd::Grid(Promote) => (
            i18n::t(Key::PopupSectionTable),
            "promote",
            i18n::t(Key::PopupPromoteHeader),
            "",
        ),
        Cmd::Grid(Left) => (
            i18n::t(Key::PopupSectionAlignment),
            "align-left",
            i18n::t(Key::PopupAlignLeft),
            "",
        ),
        Cmd::Grid(Center) => (
            i18n::t(Key::PopupSectionAlignment),
            "align-center",
            i18n::t(Key::PopupAlignCenter),
            "",
        ),
        Cmd::Grid(Right) => (
            i18n::t(Key::PopupSectionAlignment),
            "align-right",
            i18n::t(Key::PopupAlignRight),
            "",
        ),
        Cmd::Grid(DeleteRow) => (
            i18n::t(Key::PopupSectionRemove),
            "trash",
            i18n::t(Key::PopupDeleteRow),
            "",
        ),
        Cmd::Grid(DeleteColumn) => (
            i18n::t(Key::PopupSectionRemove),
            "trash",
            i18n::t(Key::PopupDeleteColumn),
            "",
        ),
        Cmd::Grid(DeleteTable) => (
            i18n::t(Key::PopupSectionRemove),
            "trash",
            i18n::t(Key::PopupDeleteTable),
            "",
        ),
        _ => unreachable!("Only contextual commands appear here"),
    }
}

impl Notes {
    pub(super) fn context_popup(
        &mut self,
        p: Palette,
        w: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let viewport = w.viewport_size();
        let (at, line_height) = self.menu_anchor;
        let inset = px(8.);
        let width = px(if self.menu == Menu::Headings {
            232.
        } else {
            268.
        })
        .min(viewport.width - inset * 2.);
        let left =
            at.x.clamp(inset, (viewport.width - width - inset).max(inset));
        let below = at.y + line_height + px(5.);
        let above = at.y - px(5.);
        let room = viewport.height - inset - below;
        let up = room < px(260.) && above - inset > room;
        let height = (if up { above - inset } else { room }).clamp(px(116.), px(332.));
        let mut list = div()
            .id("context-results")
            .overflow_y_scroll()
            .min_h_0()
            .track_scroll(&self.list)
            .max_h(height - px(52.));
        let mut previous = "";
        for (i, &which) in self.results.iter().enumerate() {
            let cmd = COMMANDS[which].0;
            let (section, glyph, label, syntax) = item(cmd);
            let danger = matches!(cmd, Cmd::Grid(DeleteColumn | DeleteRow | DeleteTable));
            let mut entry = div().w_full();
            if section != previous {
                entry = entry.child(
                    div()
                        .px(px(8.))
                        .py(px(5.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.muted)
                        .when(i > 0, |d| d.mt(px(4.)).border_t_1().border_color(p.hover))
                        .child(if self.menu == Menu::Headings {
                            i18n::t(Key::PopupSectionTextStyle)
                        } else {
                            section
                        }),
                );
                previous = section;
            }
            let glyph_box = div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(20.))
                .text_color(if danger { p.danger } else { p.muted });
            let leading = match cmd {
                Cmd::Heading(0) => glyph_box.text_size(px(15.)).child("T"),
                Cmd::Heading(n) => glyph_box
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("H{n}")),
                _ => glyph_box.child(icon(glyph).size(px(16.)).text_color(if danger {
                    p.danger
                } else {
                    p.muted
                })),
            };
            let mut row = div()
                .id(("context", which))
                .h(px(30.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(7.))
                .cursor_pointer()
                .when(i == self.cursor, |d| d.bg(p.hover))
                .hover(move |d| d.bg(p.text.opacity(0.10)))
                .child(leading)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(danger, |d| d.text_color(p.danger))
                        .child(label),
                )
                .on_click(cx.listener(move |s, _, _, cx| s.run(cmd, cx)));
            if matches!(cmd, Cmd::Grid(HideHeader | ShowHeader)) {
                let on = cmd == Cmd::Grid(HideHeader);
                row = row.child(
                    div()
                        .w(px(29.))
                        .h(px(17.))
                        .rounded_full()
                        .px(px(2.))
                        .flex()
                        .items_center()
                        .bg(if on { p.accent } else { p.muted.opacity(0.4) })
                        .when(on, |d| d.justify_end())
                        .child(div().size(px(13.)).rounded_full().bg(white())),
                );
            } else {
                let key = if syntax.is_empty() || self.menu == Menu::Headings {
                    cmd.key(&self.settings)
                } else {
                    syntax
                };
                row = row.child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.muted)
                        .child(key.to_owned()),
                );
            }
            list = list.child(entry.child(row));
        }
        if self.results.is_empty() {
            list = list.child(
                div()
                    .p(px(9.))
                    .text_color(p.muted)
                    .child(i18n::t(Key::DialogNoMatchingActions)),
            );
        }
        let search = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(32.))
            .px(px(7.))
            .mb(px(3.))
            .rounded(px(6.))
            .bg(p.hover)
            .child(
                icon(if self.menu == Menu::Blocks {
                    "slash"
                } else {
                    "search"
                })
                .text_color(p.muted),
            )
            .child(div().flex_1().min_w_0().child(self.editor(false, p, w, cx)));
        let panel = div()
            .absolute()
            .left(left)
            .w(width)
            .max_h(height)
            .when(up, |d| d.bottom((viewport.height - above).max(inset)))
            .when(!up, |d| d.top(below.max(inset)))
            .flex()
            .flex_col()
            .rounded(px(11.))
            .shadow_lg()
            .p(px(5.))
            .border_1()
            .border_color(p.text.opacity(0.11))
            .bg(Hsla { a: 1., ..p.panel })
            .text_size(px(13.))
            .text_color(p.text)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(search)
            .child(list);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .child(panel)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    s.cancel(cx);
                    cx.notify()
                }),
            )
            .into_any_element()
    }
}
