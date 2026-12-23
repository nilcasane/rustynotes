use super::*;
use crate::document::Format;
use std::path::Path;

impl Notes {
    pub(super) fn prepare_restart(&mut self, uninstall: bool) {
        self.state_timer = None;
        self.save_timer = None;
        self.busy = Busy::Stopping;
        let snapshot = Restart {
            files: self
                .notes
                .iter()
                .filter(|n| {
                    n.external
                        && (!uninstall
                            || self.current().is_some_and(|active| active.path == n.path))
                })
                .map(|n| n.path.clone())
                .collect(),
            active: self.current().map(|n| n.path.clone()),
            untitled: self.untitled,
            draft: self.dirty.then(|| self.body.text.clone()),
            original: self
                .current()
                .filter(|_| self.dirty)
                .map(|n| n.body.to_string()),
            anchor: self.body.anchor,
            head: self.body.head,
        };
        self.send(Job::Restart(self.session.clone(), Box::new(snapshot)));
    }

    pub(super) fn restore(&mut self, state: Restart) {
        if state.untitled {
            self.active = None;
            self.untitled = true;
        } else if let Some(path) = state.active.as_ref()
            && let Some(i) = self.index_for_path(path)
        {
            self.active = Some(i);
        }
        self.dirty = state.draft.is_some();
        let mut body = Buffer::new(
            state
                .draft
                .as_deref()
                .unwrap_or_else(|| self.current().map_or("", |n| &n.body)),
        );
        body.go(state.anchor, false);
        body.go(state.head, true);
        self.body = body;
        self.send(Job::Restored);
    }

    pub(super) fn find(&mut self, previous: bool) {
        if self.mode == Mode::Find {
            self.find_query = self.field.text.clone();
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
            self.error = Some("Text not found".into())
        }
    }
    pub(super) fn manual(&self) -> bool {
        self.untitled || self.current().is_some_and(|n| n.external)
    }
    pub(super) fn markdown(&self) -> bool {
        !self.untitled
            && self
                .current()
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
        let response = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Open".into()),
        });
        cx.spawn(async move |this, cx| {
            let selection = response.await;
            let _ = this.update(cx, |s, cx| {
                match selection {
                    Ok(Ok(Some(paths))) => s.open_paths(&paths, cx),
                    Ok(Ok(None)) => {}
                    Ok(Err(e)) => s.error = Some(e.to_string()),
                    Err(_) => s.error = Some("The file picker closed unexpectedly.".into()),
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub(super) fn save_as(&mut self, cx: &mut Context<Self>) {
        if self.busy != Busy::Ready {
            return;
        }
        self.busy = Busy::Dialog;
        self.save_timer = None;
        let dir = self
            .current()
            .and_then(|n| n.path.parent())
            .unwrap_or(&self.settings.notes_dir);
        let name = self.current().map_or("Untitled.txt", |n| &n.title);
        let response = cx.prompt_for_new_path(dir, Some(name));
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
                            s.error = Some("Could not choose a save location.".into())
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
                self.flush(cx);
                self.pump(cx);
                return;
            }
            self.pending.clear();
            self.error = Some("That file is already open. Choose a different name.".into());
            return;
        }
        let format = self.current().map_or_else(Format::plain, |n| n.format);
        self.busy = Busy::Changing;
        self.send(Job::SaveAs(
            path,
            Arc::from(self.body.text.as_str()),
            format,
        ))
    }
    pub(super) fn index_for_path(&self, path: &Path) -> Option<usize> {
        self.notes
            .iter()
            .position(|n| store::same_path(&n.path, path))
    }
    pub(super) fn cancel(&mut self) {
        if self.mode == Mode::Confirm {
            self.pending.clear()
        }
        self.mode(Mode::Write, "")
    }
    pub(super) fn discard(&mut self, cx: &mut Context<Self>) {
        if self.mode != Mode::Confirm {
            return;
        }
        self.dirty = false;
        self.body = Buffer::new(self.current().map_or("", |n| &n.body));
        self.mode(Mode::Write, "");
        self.pump(cx)
    }
    pub(super) fn save_now(&mut self, cx: &mut Context<Self>) {
        if self.untitled || (self.current().is_none() && !self.dirty) {
            self.save_as(cx)
        } else {
            self.flush(cx)
        }
    }
    pub(super) fn can_run(&self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Rename | Cmd::Delete => !self.manual(),
            Cmd::Bold | Cmd::Italic | Cmd::Code | Cmd::Bullet | Cmd::Check | Cmd::Heading => {
                self.markdown()
            }
            _ => true,
        }
    }
}
