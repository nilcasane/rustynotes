use super::*;
use std::ops::Range;

impl Notes {
    pub(super) fn buffer(&self) -> &Buffer {
        if self.mode == Mode::Write {
            &self.body
        } else {
            &self.field
        }
    }
    fn edit(&mut self) -> &mut Buffer {
        if self.mode == Mode::Write {
            &mut self.body
        } else {
            &mut self.field
        }
    }
    fn index(&self, p: Point<Pixels>) -> usize {
        let text = &self.buffer().text;
        if self.mode == Mode::Write
            && let Some(pages) = &self.pages
        {
            return text.floor_char_boundary(pages.index(p).min(text.len()));
        }
        if self.mode == Mode::Write
            && let Some(i) = self.live.index(p)
        {
            return text.floor_char_boundary(i.min(text.len()));
        }
        let i = self
            .layout
            .as_ref()
            .map_or(0, |l| l.index_for_position(p).unwrap_or_else(|i| i));
        text.floor_char_boundary(i.min(text.len()))
    }
    fn notify_input(&mut self, changed: bool, w: &mut Window, cx: &mut Context<Self>) {
        if changed {
            self.changed(cx);
            w.notify_text_input_changed(&self.focus)
        } else {
            w.notify_text_selection_changed(&self.focus)
        }
        self.reveal = true;
        cx.notify()
    }
    pub(super) fn mouse(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.sidebar_focused = false;
        w.focus(&self.focus, cx);
        let i = self.index(e.position);
        if self.mode == Mode::Write
            && e.modifiers.control
            && let Some(link) = self.live.link(i)
            && let Some(url) = self.body.text.get(link.url.clone())
            && crate::markdown::web_url(url)
        {
            cx.open_url(url);
            cx.stop_propagation();
            return;
        }
        let b = self.edit();
        b.go(i, e.modifiers.shift);
        let line = b.line();
        let text = &b.text[line.clone()];
        let start = line.start + text.len() - text.trim_start().len();
        let checkbox = ["- [ ] ", "- [x] ", "- [X] "]
            .iter()
            .any(|m| text.trim_start().starts_with(m));
        if checkbox
            && self.settings.editor_options().clickable_tasks
            && self.markdown()
            && (start + 2..=start + 5).contains(&i)
            && e.click_count == 1
            && !e.modifiers.shift
            && self.mode == Mode::Write
            && !self.locked()
        {
            self.body.checklist();
            self.notify_input(true, w, cx);
            cx.stop_propagation();
            return;
        }
        let b = self.edit();
        if e.click_count >= 3 {
            b.select(b.line())
        } else if e.click_count == 2 {
            let begin = b.text[..i]
                .trim_end_matches(|c: char| c.is_alphanumeric())
                .len();
            let end = b.text.len()
                - b.text[i..]
                    .trim_start_matches(|c: char| c.is_alphanumeric())
                    .len();
            b.select(begin..end)
        }
        self.dragging = true;
        self.notify_input(false, w, cx)
    }
    pub(super) fn drag(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && e.pressed_button == Some(MouseButton::Left) {
            if self.mode == Mode::Write
                && let Some(view) = &mut self.preview
            {
                if view.extend(e.position) {
                    cx.notify();
                }
                return;
            }
            let i = self.index(e.position);
            if self.buffer().head == i {
                return;
            }
            self.edit().go(i, true);
            self.notify_input(false, w, cx)
        }
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if e.prefer_character_input && m.alt {
            return;
        }
        if self.mode == Mode::Write
            && m.control
            && !m.alt
            && !m.shift
            && !m.platform
            && let Some(view) = &mut self.preview
            && matches!(key, "a" | "c" | "insert")
        {
            if key == "a" {
                view.select_all();
                cx.notify();
            } else if !view.selected().is_empty() {
                cx.write_to_clipboard(ClipboardItem::new_string(view.selected().to_owned()));
            }
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.sidebar_focused && self.mode == Mode::Write {
            match key {
                "delete" => {
                    if !e.is_held
                        && m == Modifiers::default()
                        && !self.locked()
                        && self.current().is_some_and(|n| !n.external)
                    {
                        self.queue(Action::Trash, cx);
                    }
                }
                "up" | "down" if m == Modifiers::default() => {
                    if let Some(i) = self.active {
                        let next = if key == "up" {
                            i.saturating_sub(1)
                        } else {
                            i + 1
                        };
                        if let Some(note) = self.notes.get(next) {
                            self.queue(
                                Action::Select(note.path.clone(), SelectionSource::Sidebar),
                                cx,
                            );
                        }
                    }
                }
                "enter" | "escape" if m == Modifiers::default() => self.sidebar_focused = false,
                _ => {
                    self.sidebar_focused = false;
                    return self.editor_key(e, w, cx);
                }
            }
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        self.editor_key(e, w, cx)
    }

    fn editor_key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if self.mode == Mode::Write
            && let Some(link) = self.live.link(self.body.head)
            && m == Modifiers::default()
            && matches!(key, "escape" | "enter" | "tab")
        {
            if key == "tab" {
                let target = if self.body.head >= link.url.start {
                    link.label.clone()
                } else {
                    link.url.clone()
                };
                self.body.select(target);
            } else {
                self.body.go(link.url.end + 1, false);
            }
            self.notify_input(false, w, cx);
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.menu == Menu::Blocks
            && (key == "escape" || (key == "backspace" && self.field.text.is_empty()))
        {
            let literal = format!("/{}", &*self.field.text);
            self.mode(Mode::Write, "");
            if key == "escape" && !self.locked() {
                self.body.insert(&literal);
                self.notify_input(true, w, cx);
            }
        } else if self.mode.prompt() {
            match key {
                "escape" => self.cancel(cx),
                "enter" if !e.is_held => self.accept(cx),
                _ if self.shortcut(key, m) == Some(Cmd::Quit) => self.run(Cmd::Quit, cx),
                _ => {}
            }
        } else if key == "f3"
            && !m.control
            && !m.alt
            && !m.platform
            && matches!(self.mode, Mode::Find | Mode::Write)
        {
            self.find(m.shift)
        } else if key == "escape" {
            if self.error.take().is_none() {
                if self.mode == Mode::Write {
                    if self.preview.is_some() {
                        self.run(Cmd::Preview, cx);
                    } else if self.shortcut(key, m) == Some(Cmd::Hide) {
                        self.hide(cx)
                    }
                } else {
                    self.mode(Mode::Write, "")
                }
            }
        } else if let Some(cmd) = self.shortcut(key, m) {
            if !e.is_held {
                self.run(cmd, cx)
            }
        } else if self.mode == Mode::Write && self.preview.is_some() {
            return;
        } else if self.mode == Mode::Find && key == "enter" {
            self.find(m.shift)
        } else if self.mode != Mode::Write && key == "enter" {
            self.accept(cx)
        } else if matches!(self.mode, Mode::Search | Mode::Palette) && matches!(key, "up" | "down")
        {
            let n = self.results.len().max(1);
            self.cursor = (self.cursor + if key == "up" { n - 1 } else { 1 }) % n;
            self.scroll_results();
        } else if self.mode == Mode::Delete || self.locked() && self.mode == Mode::Write {
            return;
        } else {
            let b = self.buffer();
            let r = b.selection();
            let mut changed = false;
            match (m.control, key) {
                (true, "a") => {
                    let len = b.text.len();
                    self.edit().select(0..len)
                }
                (true, "c" | "x") => {
                    if !r.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(b.text[r].into()));
                        if key == "x" {
                            self.edit().insert("");
                            changed = true
                        }
                    }
                }
                (true, "v") => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        self.replace_text_in_range(None, &text, w, cx)
                    }
                }
                (true, "z" | "y") => {
                    self.edit().undo(key == "y" || m.shift);
                    changed = true
                }
                (_, "left" | "right") => {
                    let right = key == "right";
                    let i = if !m.shift && !r.is_empty() {
                        if right { r.end } else { r.start }
                    } else if self.mode == Mode::Write {
                        self.live
                            .horizontal(b.head, b.step(right, m.control), right)
                    } else {
                        b.step(right, m.control)
                    };
                    self.edit().go(i, m.shift)
                }
                (_, "home" | "end") => {
                    let r = if m.control {
                        0..b.text.len()
                    } else if self.mode == Mode::Write {
                        self.live.field().unwrap_or_else(|| b.line())
                    } else {
                        b.line()
                    };
                    self.edit()
                        .go(if key == "home" { r.start } else { r.end }, m.shift)
                }
                (_, "up" | "down" | "pageup" | "pagedown") => {
                    if let Some((p, h)) = self.position(b.head) {
                        let page = key.starts_with("page");
                        let step = if page {
                            self.pages
                                .as_ref()
                                .map_or_else(|| self.scroll.bounds().size.height, |v| v.height())
                        } else {
                            h
                        };
                        let y = p.y + h * 0.5 + if key.ends_with("up") { -step } else { step };
                        let target = point(p.x, y);
                        let i = if self.mode == Mode::Write
                            && let Some(pages) = &self.pages
                        {
                            pages.vertical(b, target, h)
                        } else {
                            self.index(target)
                        };
                        self.edit().go(i, m.shift)
                    }
                }
                (_, "backspace" | "delete") => {
                    if r.is_empty() {
                        let i = b.step(key == "delete", m.control);
                        if self.mode == Mode::Write
                            && self.live.horizontal(b.head, i, key == "delete") != i
                        {
                            return;
                        }
                        if self.mode == Mode::Write
                            && let Some(field) = self.live.field()
                            && !(field.start..=field.end).contains(&i)
                        {
                            return;
                        }
                        self.edit().go(i, true)
                    }
                    if !self.buffer().selection().is_empty() {
                        self.edit().insert("");
                        changed = true
                    }
                }
                (false, "tab" | "enter")
                    if self.mode == Mode::Write && self.live.field().is_some() =>
                {
                    if let Some(r) = self.live.next_field(m.shift) {
                        self.body.select(r);
                    } else if let Some(link) = self.live.link(b.head) {
                        self.body.go(link.url.end + 1, false);
                    } else if !m.shift {
                        changed = self.extend_table(false);
                    }
                }
                (false, "enter") => {
                    if self.markdown() && self.settings.editor_options().continue_lists {
                        self.edit().enter()
                    } else {
                        self.edit().insert("\n")
                    }
                    changed = true
                }
                (false, "tab") if self.mode == Mode::Write => {
                    if self.markdown() && self.settings.editor_options().indent_with_spaces {
                        self.edit().insert("    ")
                    } else {
                        self.edit().insert("\t")
                    }
                    changed = true
                }
                _ => return,
            }
            self.notify_input(changed, w, cx)
        }
        w.prevent_default();
        cx.stop_propagation();
        cx.notify()
    }
    fn position(&self, i: usize) -> Option<(Point<Pixels>, Pixels)> {
        if self.mode == Mode::Write
            && let Some(pages) = &self.pages
        {
            return pages.position(i);
        }
        if self.mode == Mode::Write
            && let Some(p) = self.live.position(i)
        {
            return Some(p);
        }
        let l = self.layout.as_ref()?;
        Some((l.position_for_index(i)?, l.line_height()))
    }
    fn replace_input(
        &mut self,
        range: Option<Range<usize>>,
        s: &str,
        mark: bool,
        selection: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode == Mode::Delete
            || self.mode.prompt()
            || self.mode == Mode::Write && (self.locked() || self.preview.is_some())
        {
            return;
        }
        self.sidebar_focused = false;
        if s == "/"
            && self.settings.editor_options().slash_commands
            && !mark
            && self.mode == Mode::Write
            && self.markdown()
            && self.body.selection().is_empty()
            && self.body.marked.is_none()
            && self.body.text[self.body.line()].trim().is_empty()
            && !self
                .document()
                .code
                .iter()
                .any(|r| r.contains(&self.body.head))
            && self.can_run(Cmd::Table)
        {
            self.menu_anchor = self
                .position(self.body.head)
                .unwrap_or((point(px(18.), px(90.)), px(24.)));
            self.open_menu(Menu::Blocks);
            cx.notify();
            return;
        }
        let mut text = s.replace("\r\n", "\n").replace('\r', "\n");
        if self.mode != Mode::Write {
            text = text.replace('\n', " ")
        }
        let b = self.buffer();
        let r = range
            .map(|r| b.bytes(r))
            .or_else(|| b.marked.clone())
            .unwrap_or_else(|| b.selection());
        if self.mode == Mode::Write
            && self.markdown()
            && text.contains('|')
            && text.contains('\n')
            && self.document().table_ranges.iter().any(|table| {
                table.start <= r.start
                    && r.end <= table.end
                    && (r.is_empty() || r.start != table.start || r.end != table.end)
                    && (r.start < table.end || !self.body.text[..table.end].ends_with('\n'))
            })
            && !Document::parse(&text).table_ranges.is_empty()
        {
            self.error = Some(i18n::t(Key::ErrPasteTableOutside).to_owned());
            cx.notify();
            return;
        }
        let b = self.edit();
        let start = r.start;
        b.replace(r, &text);
        if mark && !text.is_empty() {
            if let Some(sel) = selection {
                b.select(
                    start + crate::edit::utf8(&text, sel.start)
                        ..start + crate::edit::utf8(&text, sel.end),
                )
            }
            b.marked = Some(start..start + text.len())
        }
        self.notify_input(true, w, cx)
    }
}

impl EntityInputHandler for Notes {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let b = self.buffer();
        let r = b.bytes(r);
        *actual = Some(b.to_utf16(r.clone()));
        Some(b.text[r].into())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let b = self.buffer();
        Some(UTF16Selection {
            range: b.to_utf16(b.selection()),
            reversed: b.head < b.anchor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let r = self.buffer().bytes(r);
        self.edit().select(r);
        self.notify_input(false, w, cx)
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer().text.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let b = self.buffer();
        b.marked.clone().map(|r| b.to_utf16(r))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.edit().marked = None;
        w.notify_text_input_changed(&self.focus);
        cx.notify()
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_input(r, s, false, None, w, cx)
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        sel: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_input(r, s, true, sel, w, cx)
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.buffer().bytes(r);
        let (p, h) = self.position(r.start)?;
        let end = self.position(r.end).map_or(p, |v| v.0);
        Some(Bounds::new(
            p,
            size((end.x - p.x).max(px(1.)), end.y - p.y + h),
        ))
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let i = self.index(p);
        Some(self.buffer().text[..i].encode_utf16().count())
    }
}
