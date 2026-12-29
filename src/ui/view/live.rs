use super::*;
use markdown::live::{Document, Link, Projection};

struct Piece {
    map: Projection,
    layout: TextLayout,
    cell: bool,
    address: bool,
}

#[derive(Default)]
pub(in crate::ui) struct LiveLayout {
    pieces: Vec<Piece>,
    active: Option<usize>,
    document: Option<std::rc::Rc<Document>>,
}
impl LiveLayout {
    pub(in crate::ui) fn clear(&mut self) {
        self.pieces.clear();
        self.active = None;
        self.document = None;
    }
    pub(in crate::ui) fn position(&self, i: usize) -> Option<(Point<Pixels>, Pixels)> {
        let item = self.pieces.get(self.active?)?;
        Some((
            item.layout.position_for_index(item.map.display(i))?,
            item.layout.line_height(),
        ))
    }
    pub(in crate::ui) fn index(&self, p: Point<Pixels>) -> Option<usize> {
        let item = self.pieces.iter().min_by_key(|item| {
            let b = item.layout.bounds();
            let x = (p.x - p.x.clamp(b.left(), b.right())).abs();
            let y = (p.y - p.y.clamp(b.top(), b.bottom())).abs();
            x + y * 3.
        })?;
        let i = item.layout.index_for_position(p).unwrap_or_else(|i| i);
        Some(item.map.original(i))
    }
    pub(in crate::ui) fn field(&self) -> Option<Range<usize>> {
        let piece = self.pieces.get(self.active?)?;
        (piece.cell || piece.address).then(|| piece.map.source.clone())
    }
    pub(in crate::ui) fn horizontal(&self, head: usize, next: usize, right: bool) -> usize {
        if let Some(link) = self.link(head) {
            if head == link.label.end && right {
                return link.url.end + 1;
            }
            if head == link.label.start && !right {
                return head - 1;
            }
            if head == link.url.start && !right {
                return link.label.end;
            }
        }
        if let Some(doc) = &self.document {
            for link in &doc.links {
                if head == link.url.end + 1 && !right {
                    return link.label.end;
                }
            }
        }
        if let Some(field) = self.field()
            && !(field.start..=field.end).contains(&next)
        {
            if let Some(other) = self.next_field(!right) {
                return if right { other.start } else { other.end };
            }
            if let Some(i) = self.active {
                let adjacent = if right {
                    self.pieces.get(i + 1)
                } else {
                    i.checked_sub(1).and_then(|i| self.pieces.get(i))
                };
                if let Some(piece) = adjacent {
                    return if right {
                        piece.map.source.start
                    } else {
                        piece.map.source.end
                    };
                }
            }
            return head;
        }
        next
    }
    pub(in crate::ui) fn link(&self, i: usize) -> Option<&Link> {
        self.document.as_ref()?.links.iter().find(|l| {
            (l.label.start..=l.label.end).contains(&i) || (l.url.start..=l.url.end).contains(&i)
        })
    }
    pub(in crate::ui) fn next_field(&self, back: bool) -> Option<Range<usize>> {
        let i = self.active?;
        let piece = &self.pieces[i];
        if piece.address {
            return self.link(piece.map.source.start).map(|l| l.label.clone());
        }
        if !piece.cell {
            return None;
        }
        let sibling = if back {
            self.pieces[..i].iter().rev().find(|p| !p.address)?
        } else {
            self.pieces[i + 1..].iter().find(|p| !p.address)?
        };
        sibling.cell.then(|| sibling.map.source.clone())
    }
}

struct Builder<'a, 'cx> {
    app: &'a mut Notes,
    palette: Palette,
    focused: bool,
    scale: f32,
    active_url: Option<Range<usize>>,
    cx: &'a Context<'cx, Notes>,
}
impl Builder<'_, '_> {
    fn piece(&mut self, range: Range<usize>, cell: bool, code: bool, address: bool) -> Div {
        let p = self.palette;
        let b = &self.app.body;
        let head = b.head;
        let mut map = Projection::plain(range.clone());
        let links = &self.app.live.document.as_ref().unwrap().links;
        let start = links.partition_point(|l| l.label.start < range.start);
        let end = links.partition_point(|l| l.label.start < range.end);
        let (mut value, styles) = if code || address {
            (b.text[range.clone()].to_owned(), vec![])
        } else {
            map.render(&b.text, &links[start..end], head)
        };
        let placeholder = b.text.is_empty() && !address;
        if placeholder {
            value = i18n::t(Key::PlaceholderStartWriting).to_owned();
        }
        if value.is_empty() {
            value.push(' ');
        }
        let selected = b.selection();
        let selection = if self.app.mode == Mode::Write {
            map.display(selected.start)..map.display(selected.end)
        } else {
            0..0
        };
        let text = styled(value.into(), &styles, selection, p);
        let layout = text.layout().clone();
        let i = self.app.live.pieces.len();
        if (range.start..=range.end).contains(&head)
            && (address
                || self
                    .active_url
                    .as_ref()
                    .is_none_or(|url| !(url.start..=url.end).contains(&head)))
        {
            self.app.live.active = Some(i);
        }
        self.app.live.pieces.push(Piece {
            map,
            layout,
            cell,
            address,
        });
        div()
            .w_full()
            .min_w_0()
            .cursor_text()
            .text_color(if placeholder { p.muted } else { p.text })
            .child(text)
    }
    fn fragment(&mut self, r: Range<usize>, cell: bool, code: bool) -> Div {
        let mut content = div()
            .w_full()
            .min_w_0()
            .child(self.piece(r.clone(), cell, code, false));
        if let Some(url) = self
            .active_url
            .clone()
            .filter(|url| url.start >= r.start && url.end <= r.end)
        {
            let p = self.palette;
            content = content.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .mt(px(4.))
                    .mb(px(5.))
                    .rounded(px(7.))
                    .bg(p.hover)
                    .px(px(8.))
                    .py(px(4.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .child(icon("link").text_color(p.accent))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(self.piece(url, false, false, true)),
                    ),
            );
        }
        content
    }
    fn render(&mut self, doc: std::rc::Rc<Document>) -> Div {
        let p = self.palette;
        let scale = self.scale;
        self.app.live.document = Some(doc.clone());
        let mut body = div()
            .relative()
            .w_full()
            .flex_shrink_0()
            .text_size(px(16. * scale))
            .line_height(px(26. * scale));
        let mut tables = doc.tables.iter().peekable();
        let mut start = 0;
        while start <= self.app.body.text.len() {
            let text = &self.app.body.text;
            let end = text[start..].find('\n').map_or(text.len(), |n| start + n);
            if let Some(table) = tables.next_if(|t| t.range.start <= end) {
                let cols = table.rows.first().map_or(1, Vec::len);
                let mut grid = div()
                    .w_full()
                    .min_w(px(cols as f32 * 78. * scale))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.text.opacity(0.13))
                    .overflow_hidden()
                    .text_size(px(14. * scale))
                    .line_height(px(22. * scale));
                for (n, row) in table
                    .rows
                    .iter()
                    .enumerate()
                    .skip(usize::from(!table.header))
                {
                    let mut strip = div()
                        .flex()
                        .when(n == 0, |d| {
                            d.bg(p.selected).font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(n > 0, |d| d.border_t_1().border_color(p.text.opacity(0.11)));
                    for (j, range) in row.iter().enumerate() {
                        let focused =
                            self.focused && (range.start..=range.end).contains(&self.app.body.head);
                        strip = strip.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px(px(8.))
                                .py(px(6.))
                                .when(j > 0, |d| d.border_l_1().border_color(p.text.opacity(0.11)))
                                .when(focused, |d| d.bg(p.accent.opacity(0.12)))
                                .child(
                                    self.fragment(range.clone(), true, false)
                                        .when(
                                            table.align[j] == pulldown_cmark::Alignment::Center,
                                            |d| d.text_center(),
                                        )
                                        .when(
                                            table.align[j] == pulldown_cmark::Alignment::Right,
                                            |d| d.text_right(),
                                        ),
                                ),
                        );
                    }
                    grid = grid.child(strip);
                }
                let active = self.app.mode == Mode::Write
                    && table.contains(&self.app.body.text, self.app.body.head);
                let mut frame = div().relative().my(px(6.)).child(
                    div()
                        .id(("live-table", start))
                        .overflow_x_scroll()
                        .child(grid),
                );
                if active && self.app.settings.editor_options().table_controls {
                    let handle = div()
                        .id(("table-tools", start))
                        .absolute()
                        .left(px(-18.))
                        .top(px(4.))
                        .w(px(17.))
                        .h(px(26.))
                        .rounded(px(5.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(move |d| d.bg(p.hover))
                        .child(icon("grip").text_color(p.muted))
                        .tooltip(hint(p, i18n::t(Key::HintTableOptions), ""))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(self.cx.listener(|s, _, w, cx| {
                            s.menu_anchor = (w.mouse_position(), px(5.));
                            s.run(Cmd::TableMenu, cx)
                        }));
                    frame = frame.child(handle);
                    for (column, id, label) in [
                        (true, "add-col", i18n::t(Key::HintAddColumn)),
                        (false, "add-row", i18n::t(Key::HintAddRow)),
                    ] {
                        let add = div()
                            .id((id, start))
                            .absolute()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(column, |d| d.right(px(-17.)).top_0().bottom_0().w(px(15.)))
                            .when(!column, |d| {
                                d.left_0().right_0().bottom(px(-17.)).h(px(15.))
                            })
                            .rounded(px(4.))
                            .bg(p.text.opacity(0.035))
                            .cursor_pointer()
                            .hover(move |d| d.bg(p.hover))
                            .tooltip(hint(p, label, ""))
                            .child(icon("plus").size(px(13.)).text_color(p.muted))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(self.cx.listener(move |s, _, _, cx| {
                                if s.extend_table(column) {
                                    s.changed(cx);
                                    s.reveal = true;
                                    cx.notify();
                                }
                            }));
                        frame = frame.child(add);
                    }
                }
                body = body.child(frame.mb(px(
                    if self.app.settings.editor_options().table_controls {
                        22.
                    } else {
                        6.
                    },
                )));
                start = table.range.end;
                if !self.app.body.text[..start].ends_with('\n') {
                    start += self.app.body.text[start..]
                        .find('\n')
                        .unwrap_or(self.app.body.text.len() - start)
                        + 1;
                }
                continue;
            }
            let code = doc
                .code
                .get(doc.code.partition_point(|r| r.end <= start))
                .is_some_and(|r| r.contains(&start));
            let line = &text[start..end];
            let hashes = line.bytes().take_while(|c| *c == b'#').count();
            let mut wrap = div().w_full();
            if code {
                wrap = wrap
                    .font_family("Cascadia Mono")
                    .text_size(px(14. * scale))
                    .bg(p.hover)
                    .px(px(9.));
            } else if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
                let size = [26., 22., 20., 18., 17., 16.][hashes - 1] * scale;
                wrap = wrap
                    .text_size(px(size))
                    .line_height(px(size * 1.4))
                    .font_weight(FontWeight::BOLD)
                    .py(px(4.));
            } else if line.starts_with("> ") {
                wrap = wrap.pl(px(10.)).border_l_2().border_color(p.accent);
            }
            body = body.child(wrap.child(self.fragment(start..end, false, code)));
            start = end + 1;
        }
        body
    }
}
impl Notes {
    pub(in crate::ui) fn extend_table(&mut self, column: bool) -> bool {
        if self.locked() || self.mode != Mode::Write {
            return false;
        }
        let Some(table) = self.live_document.get().and_then(|d| {
            d.tables
                .iter()
                .find(|t| t.contains(&self.body.text, self.body.head))
        }) else {
            return false;
        };
        table.extend(&mut self.body, column);
        true
    }
    pub(in crate::ui) fn edit_view(&mut self) {
        if self.view_mode == MarkdownView::Preview {
            self.set_view(self.last_editor);
        }
    }
    pub(in crate::ui) fn set_view(&mut self, mode: MarkdownView) {
        self.source = None;
        self.pages = None;
        self.preview = None;
        self.view_mode = mode;
        if mode != MarkdownView::Preview {
            self.last_editor = mode;
        }
        self.live.clear();
        self.live_document.take();
        self.layout = None;
        self.dragging = false;
        self.reveal = true;
    }
    pub(super) fn live_editor(
        &mut self,
        p: Palette,
        w: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let doc = self.document();
        let head = self.body.head;
        let active_url = doc
            .links
            .iter()
            .find(|l| (l.label.start..=l.url.end).contains(&head))
            .map(|l| l.url.clone());
        let focused = self.mode == Mode::Write && !self.sidebar_focused && w.is_window_active();
        let scale = self.look.scale;
        let mut body = Builder {
            app: self,
            palette: p,
            focused,
            scale,
            active_url,
            cx,
        }
        .render(doc);
        if self.mode == Mode::Write {
            self.layout = None;
            if self.live.active.is_none() {
                self.live.active = self
                    .live
                    .pieces
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, piece)| {
                        let r = &piece.map.source;
                        head.abs_diff(head.clamp(r.start, r.end))
                    })
                    .map(|(i, _)| i);
            }
            let entity = cx.entity();
            let focus = self.focus.clone();
            let scroll = self.scroll.clone();
            let reveal = std::mem::take(&mut self.reveal);
            let caret = focused && self.body.selection().is_empty();
            if let Some(item) = self.live.active.map(|i| &self.live.pieces[i]) {
                let layout = item.layout.clone();
                let pos = item.map.display(head);
                body = body.child(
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
                                if caret {
                                    w.paint_quad(fill(
                                        Bounds::new(
                                            point(at.x, at.y + px(2.)),
                                            size(px(1.6), h - px(4.)),
                                        ),
                                        p.accent,
                                    ));
                                }
                                if reveal {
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
                                        w.on_next_frame(move |_, cx| cx.notify(entity.entity_id()));
                                    }
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                );
            }
        }
        div()
            .id("live-editor")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(18.))
            .py(px(12.))
            .cursor_text()
            .child(body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e, w, cx| {
                    if s.mode == Mode::Search {
                        s.cancel(cx);
                        cx.notify()
                    } else if s.mode == Mode::Write {
                        s.mouse(e, w, cx)
                    }
                }),
            )
    }
}
