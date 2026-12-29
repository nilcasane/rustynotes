use super::*;
use crate::document::Format;
use crate::restart::Draft;
use std::path::Path;

impl Notes {
    pub(super) fn snapshot(&mut self, uninstall: bool) -> Box<Restart> {
        self.save_timer = None;
        if let Some(i) = self.active
            && self.manual()
        {
            let n = &mut self.notes[i];
            n.draft = self.dirty.then(|| {
                let text = self.body.text.snapshot();
                self.body.text = crate::edit::Text::Shared(text.clone());
                Box::new(Draft {
                    library: !n.external,
                    suggest_title: n.suggested.is_some(),
                    path: n.path.clone(),
                    original: (!n.scratch).then(|| n.body.clone()),
                    text,
                    anchor: self.body.anchor,
                    head: self.body.head,
                })
            });
        }
        let failed_library = self.dirty && !self.manual();
        Box::new(Restart {
            files: self
                .notes
                .iter()
                .filter(|n| n.external && !n.scratch && (!uninstall || n.draft.is_some()))
                .map(|n| n.path.clone())
                .collect(),
            active: self.current().map(|n| n.path.clone()),
            drafts: self
                .notes
                .iter()
                .filter_map(|n| n.draft.as_deref().cloned())
                .collect(),
            untitled: failed_library,
            draft: failed_library.then(|| self.body.text.to_owned()),
            anchor: self.body.anchor,
            head: self.body.head,
            ..Default::default()
        })
    }

    pub(super) fn checkpoint(&mut self) {
        let snapshot = self.snapshot(false);
        self.send(Job::Checkpoint(snapshot));
    }

    pub(super) fn prepare_restart(&mut self, uninstall: bool) {
        self.state_timer = None;
        self.busy = Busy::Stopping;
        let snapshot = self.snapshot(uninstall);
        self.send(Job::Restart(self.session.clone(), snapshot));
    }

    pub(super) fn restore(&mut self, state: Restart) {
        if state.untitled {
            self.notes.push(Note::scratch(&self.notes, "txt"));
            self.active = Some(self.notes.len() - 1);
        } else if let Some(path) = state.active.as_ref()
            && let Some(i) = self
                .index_for_path(path)
                .filter(|&i| !self.notes[i].deferred)
        {
            self.active = Some(i);
        }
        self.load_buffer();
        if let Some(text) = state.draft {
            self.dirty = true;
            self.body = Buffer::new(&text);
            if let Some(i) = self.active
                && self.notes[i].scratch
            {
                self.notes[i].suggest_from(&self.body.text);
            }
        }
        if self
            .current()
            .is_some_and(|n| Some(&n.path) == state.active.as_ref())
            || state.untitled
        {
            self.body.go(state.anchor, false);
            self.body.go(state.head, true);
        }
        if self.dirty {
            self.checkpoint();
        }
    }

    pub(super) fn load_buffer(&mut self) {
        debug_assert!(!self.current().is_some_and(|n| n.deferred));
        store::trim_library(&mut self.notes, self.active);
        self.last_editor = MarkdownView::Live;
        self.set_view(self.settings.editor_view());
        let draft = self.current().and_then(|n| n.draft.as_deref());
        let mut body = self.current().map_or_else(Buffer::default, |n| {
            Buffer::shared(draft.map_or_else(|| n.body.clone(), |d| d.text.clone()))
        });
        if let Some(d) = draft {
            body.go(d.anchor, false);
            body.go(d.head, true);
        } else if let Some(note) = self.current() {
            // The file may have changed length or encoding while inactive.
            // go() clamps both ends to current UTF-8 character boundaries.
            body.go(note.selection.0, false);
            body.go(note.selection.1, true);
        }
        self.dirty = draft.is_some();
        self.body = body;
    }

    pub(super) fn convert(&mut self, cmd: Cmd, cx: &mut Context<Self>) {
        if let Some(n) = self.current()
            && !n.scratch
            && self.index_for_path(&n.path.with_extension("md")).is_some()
        {
            self.error = Some(i18n::t(Key::ErrAlreadyOpenMd).to_owned());
            cx.notify();
            return;
        }
        let job = match self.current() {
            None => Job::Create("Untitled.md".into(), self.body.text.snapshot()),
            Some(n) if !n.plain_text() => return,
            Some(n) if n.scratch => {
                let i = self.active.unwrap();
                let name = n.path.with_extension("md");
                let mut note = Note::scratch(&self.notes, "md");
                if self.index_for_path(&name).is_none() {
                    note.title = name.to_string_lossy().into_owned();
                    note.path = name;
                }
                self.notes[i] = note;
                self.run(cmd, cx);
                self.checkpoint();
                self.pump(cx);
                return;
            }
            Some(n) if n.external => {
                let mut formatted = Buffer::new(&self.body.text);
                formatted.go(self.body.anchor, false);
                formatted.go(self.body.head, true);
                cmd.format(&mut formatted);
                Job::MarkdownCopy(n.clone(), formatted.text.snapshot())
            }
            Some(n) => Job::Rename(n.clone(), format!("{}.md", n.stem())),
        };
        self.busy = Busy::Converting(cmd, self.body.anchor, self.body.head);
        self.send(job);
    }

    pub(super) fn find(&mut self, previous: bool) {
        self.edit_view();
        if self.mode == Mode::Find {
            self.find_query = self.field.text.to_owned();
            self.mode(Mode::Write, "")
        }
        if self.find_query.is_empty() {
            self.mode(Mode::Find, "");
            return;
        }
        if let Some(range) = search::find(
            &self.body.text,
            &self.find_query,
            self.body.selection(),
            previous,
        ) {
            self.body.select(range);
            self.error = None;
            self.reveal = true
        } else {
            self.error = Some(i18n::t(Key::ErrTextNotFound).to_owned())
        }
    }
    pub(super) fn manual(&self) -> bool {
        self.external() || !self.settings.autosave
    }
    pub(super) fn external(&self) -> bool {
        self.current().is_some_and(|n| n.external)
    }
    pub(super) fn markdown(&self) -> bool {
        self.current()
            .map_or(self.settings.default_extension == "md", Note::markdown)
    }
    pub(super) fn open_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        if paths.len() > 1 {
            self.session.sidebar = true
        }
        self.pending.extend(paths.iter().cloned().map(Action::File));
        self.pump(cx)
    }
    pub(super) fn choose_file(&mut self, cx: &mut Context<Self>) {
        if self.choosing_file {
            return;
        }
        self.choosing_file = true;
        let response = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(i18n::t(Key::HintOpen).into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = response.await;
            let _ = this.update(cx, |s, cx| {
                s.choosing_file = false;
                match selection {
                    Ok(Ok(Some(paths))) => s.open_paths(&paths, cx),
                    Ok(Ok(None)) => {}
                    Ok(Err(e)) => s.error = Some(e.to_string()),
                    Err(_) => s.error = Some(i18n::t(Key::ErrFilePickerClosed).to_owned()),
                }
                if !s.native.shown() {
                    s.schedule_suspend(cx);
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub(super) fn proposed_name(&self) -> String {
        self.current().map_or_else(
            || {
                let ext = &self.settings.default_extension;
                store::first_line_name(&self.body.text, ext)
                    .unwrap_or_else(|| store::filename("", ext))
            },
            |note| note.proposed_name().to_owned(),
        )
    }
    pub(super) fn save_as(&mut self, cx: &mut Context<Self>) {
        if self.busy != Busy::Ready {
            return;
        }
        if self.manual() {
            self.checkpoint();
        }
        self.busy = Busy::Dialog;
        self.save_timer = None;
        let dir = self
            .current()
            .filter(|n| !n.scratch)
            .and_then(|n| n.path.parent())
            .unwrap_or(&self.library_dir);
        let name = self.proposed_name();
        let response = cx.prompt_for_new_path(dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let selection = response.await;
            let _ = this.update(cx, |s, cx| {
                if s.busy != Busy::Dialog {
                    return;
                }
                s.busy = Busy::Ready;
                match selection {
                    Ok(Ok(Some(path))) => s.save_to(path, cx),
                    result => {
                        s.pending.clear();
                        if !matches!(result, Ok(Ok(None))) {
                            s.error = Some(i18n::t(Key::ErrChooseSaveLocation).to_owned())
                        }
                        if !s.manual() {
                            s.flush(cx)
                        }
                    }
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn save_to(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if let Some(i) = self.index_for_path(&path) {
            if self.active == Some(i) {
                self.notes[i].suggested = None;
                self.flush(cx);
                self.pump(cx);
                return;
            }
            self.pending.clear();
            self.error = Some(i18n::t(Key::ErrAlreadyOpenDiffName).to_owned());
            return;
        }
        let format = self.current().map_or_else(Format::plain, |n| n.format);
        self.busy = Busy::Changing;
        self.send(Job::SaveAs(path, self.body.text.snapshot(), format))
    }
    pub(super) fn index_for_path(&self, path: &Path) -> Option<usize> {
        self.notes
            .iter()
            .position(|n| store::same_path(&n.path, path))
    }
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        self.mode(Mode::Write, "");
        self.pump(cx)
    }
    pub(super) fn save_now(&mut self, cx: &mut Context<Self>) {
        if self.current().is_some_and(|n| n.scratch) || (self.current().is_none() && !self.dirty) {
            self.save_as(cx)
        } else if self.external() {
            self.flush(cx)
        } else {
            self.queue(Action::SaveTitle, cx)
        }
    }
    pub(super) fn can_run(&self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Rename | Cmd::Delete => !self.external(),
            Cmd::Preview => self.markdown(),
            Cmd::TableMenu | Cmd::Grid(_) => {
                self.markdown()
                    && self.view_mode != MarkdownView::Preview
                    && self.document().tables.iter().any(|t| {
                        t.contains(&self.body.text, self.body.head)
                            && match cmd {
                                Cmd::Grid(action) => t.allows(action, self.body.head),
                                _ => true,
                            }
                    })
            }
            Cmd::Headings | Cmd::Heading(_) | Cmd::Code | Cmd::Check | Cmd::Bullet | Cmd::Table => {
                (self.markdown() || self.current().is_none_or(Note::plain_text))
                    && (!self.body.text.contains('|')
                        || !self
                            .document()
                            .intersects_table(&self.body.text, self.body.selection()))
            }
            Cmd::Link | Cmd::Bold | Cmd::Italic => {
                self.markdown() || self.current().is_none_or(Note::plain_text)
            }
            Cmd::Discard => self.manual() && self.dirty && self.busy == Busy::Ready,
            _ => true,
        }
    }
}
