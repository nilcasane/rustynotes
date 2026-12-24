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
        let b = self.edit();
        b.go(i, e.modifiers.shift);
        let line = b.line();
        let text = &b.text[line.clone()];
        let start = line.start + text.len() - text.trim_start().len();
        let checkbox = ["- [ ] ", "- [x] ", "- [X] "]
            .iter()
            .any(|m| text.trim_start().starts_with(m));
        if checkbox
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
            let i = self.index(e.position);
            self.edit().go(i, true);
            self.notify_input(false, w, cx)
        }
    }
    fn shortcut(&self, key: &str, m: Modifiers) -> Option<Cmd> {
        if m.alt || m.platform {
            return None;
        }
        Some(match (m.control, m.shift, key) {
            (true, false, "k") => Cmd::Palette,
            (true, false, "n") => Cmd::New,
            (true, true, "n") => Cmd::NewText,
            (true, false, "o") => Cmd::OpenFile,
            (true, false, "s") => Cmd::Save,
            (true, true, "s") => Cmd::SaveAs,
            (true, false, "r") => Cmd::Reload,
            (true, false, "p") => Cmd::Search,
            (true, false, "f") => Cmd::Find,
            (true, true, "p") => Cmd::Pin,
            (false, false, "f2") => Cmd::Rename,
            (true, false, "d") => Cmd::Duplicate,
            (true, true, "d") => Cmd::Delete,
            (true, false, "\\") => Cmd::Sidebar,
            (true, false, "q") => Cmd::Quit,
            (true, false, "w") => Cmd::Close,
            (true, false, ",") => Cmd::Settings,
            (true, false, "enter") if self.mode == Mode::Write => Cmd::Check,
            (true, false, "1") if self.mode == Mode::Write => Cmd::Heading,
            (true, true, "l") if self.mode == Mode::Write => Cmd::Bullet,
            (true, false, "b") if self.mode == Mode::Write => Cmd::Bold,
            (true, false, "i") if self.mode == Mode::Write => Cmd::Italic,
            (true, true, "c") if self.mode == Mode::Write => Cmd::Code,
            _ => return None,
        })
    }
    pub(super) fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.keystroke.key.as_str();
        let m = e.keystroke.modifiers;
        if e.prefer_character_input && m.alt {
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
        if self.mode.prompt() {
            match key {
                "escape" => self.cancel(cx),
                "enter" if !e.is_held => self.accept(cx),
                "q" if m.control => {
                    self.mode(Mode::Write, "");
                    self.run(Cmd::Quit, cx);
                }
                _ => {}
            }
        } else if key == "f3" && matches!(self.mode, Mode::Find | Mode::Write) {
            self.find(m.shift)
        } else if key == "escape" {
            if self.error.take().is_none() {
                if self.mode == Mode::Write {
                    self.hide(cx)
                } else {
                    self.mode(Mode::Write, "")
                }
            }
        } else if let Some(cmd) = self.shortcut(key, m) {
            if !e.is_held {
                self.run(cmd, cx)
            }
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
                    } else {
                        b.step(right, m.control)
                    };
                    self.edit().go(i, m.shift)
                }
                (_, "home" | "end") => {
                    let r = if m.control { 0..b.text.len() } else { b.line() };
                    self.edit()
                        .go(if key == "home" { r.start } else { r.end }, m.shift)
                }
                (_, "up" | "down" | "pageup" | "pagedown") => {
                    if let Some(l) = &self.layout
                        && let Some(p) = l.position_for_index(b.head)
                    {
                        let step = if key.starts_with("page") {
                            self.scroll.bounds().size.height
                        } else {
                            l.line_height()
                        };
                        let y = p.y
                            + l.line_height() * 0.5
                            + if key.ends_with("up") { -step } else { step };
                        let i = self.index(point(p.x, y));
                        self.edit().go(i, m.shift)
                    }
                }
                (_, "backspace" | "delete") => {
                    if r.is_empty() {
                        let i = b.step(key == "delete", m.control);
                        self.edit().go(i, true)
                    }
                    if !self.buffer().selection().is_empty() {
                        self.edit().insert("");
                        changed = true
                    }
                }
                (false, "enter") => {
                    if self.markdown() {
                        self.edit().enter()
                    } else {
                        self.edit().insert("\n")
                    }
                    changed = true
                }
                (false, "tab") if self.mode == Mode::Write => {
                    if self.markdown() {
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
            || self.mode == Mode::Write && self.locked()
        {
            return;
        }
        self.sidebar_focused = false;
        let mut text = s.replace("\r\n", "\n").replace('\r', "\n");
        if self.mode != Mode::Write {
            text = text.replace('\n', " ")
        }
        let b = self.edit();
        let r = range
            .map(|r| b.bytes(r))
            .or_else(|| b.marked.clone())
            .unwrap_or_else(|| b.selection());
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
        let layout = self.layout.as_ref()?;
        let r = self.buffer().bytes(r);
        let p = layout.position_for_index(r.start)?;
        let end = layout.position_for_index(r.end).unwrap_or(p);
        Some(Bounds::new(
            p,
            size(
                (end.x - p.x).max(px(1.)),
                end.y - p.y + layout.line_height(),
            ),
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
