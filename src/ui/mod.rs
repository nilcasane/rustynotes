mod appearance;
mod files;
mod input;
mod view;

use crate::{
    config::{Launch, Request, Session, Settings, Theme},
    edit::Buffer,
    restart::Restart,
    search,
    store::{self, Job, Note, Reply},
    windows::{self, Native},
};
use gpui::{prelude::*, *};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, mpsc::Sender},
    time::Duration,
};

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Confirm,
    Find,
    Write,
    Search,
    Palette,
    Rename,
    Delete,
}
#[derive(Clone, Copy, PartialEq)]
enum Cmd {
    OpenFile,
    NewText,
    Save,
    SaveAs,
    Close,
    Find,
    New,
    Search,
    Rename,
    Duplicate,
    Sidebar,
    Pin,
    Check,
    Heading,
    Bullet,
    Bold,
    Italic,
    Code,
    Settings,
    Folder,
    Reload,
    Delete,
    Hide,
    Quit,
    Palette,
}
const COMMANDS: &[(Cmd, &str, &str)] = &[
    (Cmd::New, "New note", "Ctrl+N"),
    (Cmd::NewText, "New text file", "Ctrl+Shift+N"),
    (Cmd::OpenFile, "Open file…", "Ctrl+O"),
    (Cmd::Save, "Save", "Ctrl+S"),
    (Cmd::SaveAs, "Save as…", "Ctrl+Shift+S"),
    (Cmd::Find, "Find in document", "Ctrl+F"),
    (Cmd::Close, "Close file", "Ctrl+W"),
    (Cmd::Search, "Find a note", "Ctrl+P"),
    (Cmd::Rename, "Rename note", "F2"),
    (Cmd::Duplicate, "Duplicate to library", "Ctrl+D"),
    (Cmd::Sidebar, "Toggle sidebar", "Ctrl+\\"),
    (Cmd::Pin, "Toggle always on top", "Ctrl+Shift+P"),
    (Cmd::Check, "Toggle checklist", "Ctrl+Enter"),
    (Cmd::Heading, "Toggle heading", "Ctrl+1"),
    (Cmd::Bullet, "Toggle bullet list", "Ctrl+Shift+L"),
    (Cmd::Bold, "Bold", "Ctrl+B"),
    (Cmd::Italic, "Italic", "Ctrl+I"),
    (Cmd::Code, "Code block", "Ctrl+Shift+C"),
    (Cmd::Settings, "Edit settings", "Ctrl+,"),
    (Cmd::Folder, "Open notes folder", ""),
    (Cmd::Reload, "Reload notes from disk", "Ctrl+R"),
    (Cmd::Delete, "Delete note", "Ctrl+Shift+D"),
    (Cmd::Hide, "Hide window", "Esc"),
    (Cmd::Quit, "Quit RustyNotes", "Ctrl+Q"),
];

enum Action {
    File(PathBuf),
    Select(PathBuf, SelectionSource),
    NewText,
    Close,
    SaveAs,
    Reload,
    Open(String, PathBuf),
    Create(String),
    Duplicate,
    Rename(String),
    Trash,
    Restart { uninstall: bool },
    Quit,
}
#[derive(Clone, Copy, PartialEq)]
enum SelectionSource {
    Sidebar,
    Editor,
}
#[derive(PartialEq)]
enum Busy {
    Dialog,
    Ready,
    Loading,
    Saving,
    Changing,
    Stopping,
}

pub struct Notes {
    look: crate::look::Look,
    look_watch: Option<Task<()>>,
    glass: Option<appearance::GlassWindow>,
    native: Native,
    caption: String,
    open_error: Option<String>,
    home: PathBuf,
    settings: Settings,
    session: Session,
    theme: Theme,
    tx: Sender<Job>,
    busy: Busy,
    pending: VecDeque<Action>,
    error: Option<String>,
    notes: Vec<Note>,
    active: Option<usize>,
    sidebar_focused: bool,
    untitled: bool,
    find_query: String,
    body: Buffer,
    field: Buffer,
    mode: Mode,
    focus: FocusHandle,
    results: Vec<usize>,
    cursor: usize,
    layout: Option<TextLayout>,
    dragging: bool,
    scroll: ScrollHandle,
    list: ScrollHandle,
    note_list: UniformListScrollHandle,
    reveal: bool,
    save_timer: Option<Task<()>>,
    state_timer: Option<Task<()>>,
    dirty: bool,
    save_failed: bool,
    revision: u64,
    saving_revision: u64,
}

pub struct Init {
    pub look: crate::look::Look,
    pub native: Native,
    pub home: PathBuf,
    pub settings: Settings,
    pub session: Session,
    pub theme: Theme,
    pub error: Option<String>,
    pub launch: Launch,
    pub events: async_channel::Receiver<Launch>,
}
impl Notes {
    pub fn new(init: Init, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let Init {
            native,
            home,
            settings,
            session,
            theme,
            error,
            launch,
            events,
            look,
        } = init;
        let (tx, replies) = store::worker(home.clone(), settings.notes_dir.clone());
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        native.pin(session.pinned);
        let mut app = Self {
            caption: String::new(),
            open_error: None,
            native,
            home,
            settings,
            session,
            theme,
            look,
            look_watch: None,
            glass: None,
            tx,
            busy: Busy::Loading,
            pending: VecDeque::new(),
            error,
            notes: vec![],
            active: None,
            sidebar_focused: false,
            untitled: false,
            find_query: String::new(),
            body: Buffer::default(),
            field: Buffer::default(),
            mode: Mode::Write,
            focus,
            results: vec![],
            cursor: 0,
            layout: None,
            dragging: false,
            scroll: ScrollHandle::new(),
            list: ScrollHandle::new(),
            note_list: UniformListScrollHandle::default(),
            reveal: true,
            save_timer: None,
            state_timer: None,
            dirty: false,
            save_failed: false,
            revision: 0,
            saving_revision: 0,
        };
        cx.spawn_in(w, async move |this, cx| {
            while let Ok(reply) = replies.recv().await {
                if this
                    .update_in(cx, |app, _, cx| app.reply(reply, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(w, async move |this, cx| {
            while let Ok(l) = events.recv().await {
                if this
                    .update_in(cx, |app, w, cx| app.launch(l, false, w, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            let _ = weak.update(cx, |s, cx| s.run(Cmd::Close, cx));
            false
        });
        cx.observe_window_bounds(w, |s, w, cx| {
            if !w.is_maximized() && s.native.visible() {
                let b = w.bounds();
                s.session.bounds = Some([
                    b.origin.x.into(),
                    b.origin.y.into(),
                    b.size.width.into(),
                    b.size.height.into(),
                ]);
                s.state_timer = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(350))
                        .await;
                    let _ = this.update(cx, |s, _| s.persist());
                }));
            }
        })
        .detach();
        cx.observe_window_activation(w, |s, w, cx| {
            if w.is_window_active() && s.look.backdrop == "glass" && s.glass.is_none() {
                s.apply_material(w, cx);
            }
            if !w.is_window_active() && !s.manual() {
                s.flush(cx)
            }
            cx.notify()
        })
        .detach();
        cx.observe_window_appearance(w, |s, w, cx| {
            s.apply_material(w, cx);
            cx.notify()
        })
        .detach();
        app.send(Job::Load);
        app.launch(launch, true, w, cx);
        app
    }
    fn launch(&mut self, l: Launch, initial: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy == Busy::Stopping {
            return;
        }
        if let Some(pid) = l.owner {
            windows::watch_owner(pid)
        }
        if let Some(path) = l.look_path {
            self.follow_look(path, w, cx);
        }
        if self.settings.theme == Theme::Auto
            && self.look.theme.is_none()
            && let Some(theme) = l.theme
        {
            self.theme = theme;
            self.apply_material(w, cx);
        }
        if l.request == Request::Toggle && !initial && self.native.visible() {
            self.hide(cx);
            return;
        }
        if (initial && matches!(l.request, Request::Files(_) | Request::Open(..)))
            || (!initial
                && !matches!(
                    l.request,
                    Request::Resident | Request::Quit | Request::Uninstall | Request::Restart(_)
                ))
        {
            self.native.show(true);
        }
        if (initial && l.request != Request::Resident)
            || (!initial
                && self.native.visible()
                && self.glass.is_none()
                && self.look.backdrop == "glass")
        {
            self.apply_material(w, cx);
        }
        match l.request {
            Request::Create(t) => self.queue(Action::Create(t), cx),
            Request::Open(t, cwd) => self.queue(Action::Open(t, cwd), cx),
            Request::Files(paths) => self.open_paths(&paths, cx),
            Request::Search(q) if self.mode != Mode::Confirm => self.mode(Mode::Search, &q),
            Request::Search(_) => {}
            Request::Preferences => self.run(Cmd::Settings, cx),
            Request::Restart(pid) if pid != std::process::id() => return,
            Request::Restart(_) | Request::Uninstall => {
                // A pending navigation or Save As dialog must not block recovery.
                // Let any in-flight storage operation finish first.
                self.pending.clear();
                self.mode(Mode::Write, "");
                if self.busy == Busy::Dialog {
                    self.busy = Busy::Ready;
                }
                self.queue(
                    Action::Restart {
                        uninstall: l.request == Request::Uninstall,
                    },
                    cx,
                )
            }
            Request::Quit => self.queue(Action::Quit, cx),
            _ => {}
        }
        cx.notify();
    }
    fn send(&mut self, j: Job) {
        if self.tx.send(j).is_err() {
            self.error =
                Some("Storage worker stopped. Copy your unsaved text before closing.".into());
            self.busy = Busy::Ready;
        }
    }
    fn persist(&mut self) {
        self.send(Job::State(self.session.clone()))
    }
    fn current(&self) -> Option<&Note> {
        self.active.and_then(|i| self.notes.get(i))
    }
    fn locked(&self) -> bool {
        matches!(
            self.busy,
            Busy::Changing | Busy::Loading | Busy::Stopping | Busy::Dialog
        )
    }
    fn hide(&mut self, cx: &mut Context<Self>) {
        if !self.manual() {
            self.flush(cx)
        }
        self.persist();
        self.glass = None;
        self.native.show(false)
    }
    fn queue(&mut self, a: Action, cx: &mut Context<Self>) {
        self.pending.push_back(a);
        self.pump(cx)
    }
    fn flush(&mut self, cx: &mut Context<Self>) {
        self.save_timer = None;
        if self.dirty && self.busy == Busy::Ready {
            self.busy = Busy::Saving;
            self.saving_revision = self.revision;
            let body = Arc::from(self.body.text.as_str());
            if let Some(n) = self.current() {
                self.send(Job::Save(n.clone(), body))
            } else {
                self.send(Job::Create(
                    store::filename("", &self.settings.default_extension),
                    body,
                ))
            }
            cx.notify()
        }
    }
    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Write {
            self.dirty = self.busy == Busy::Saving
                || self.body.text != self.current().map_or("", |n| &n.body);
            self.revision += 1;
            if !self.dirty || self.manual() || self.save_timer.is_some() {
                return;
            }
            self.save_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(240))
                    .await;
                let _ = this.update(cx, |s, cx| s.flush(cx));
            }));
        } else {
            self.cursor = 0;
            self.filter();
            self.scroll_results()
        }
    }
    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.busy == Busy::Ready && !self.pending.is_empty() {
            if self.mode == Mode::Confirm {
                return;
            }
            if let Some(Action::Select(path, source)) = self.pending.front()
                && self
                    .current()
                    .is_some_and(|n| store::same_path(&n.path, path))
            {
                let focus_list = *source == SelectionSource::Sidebar && self.session.sidebar;
                self.pending.pop_front();
                self.mode(Mode::Write, "");
                self.sidebar_focused = focus_list;
                continue;
            }
            if matches!(self.pending.front(), Some(Action::SaveAs)) {
                self.pending.pop_front();
                self.save_as(cx);
                return;
            }
            if let Some(&Action::Restart { uninstall }) = self.pending.front()
                && (!self.dirty || self.manual() || self.save_failed)
            {
                self.pending.pop_front();
                if uninstall && !self.dirty {
                    self.persist();
                    self.busy = Busy::Stopping;
                    self.send(Job::Stop);
                } else {
                    self.prepare_restart(uninstall);
                }
                return;
            }
            if self.dirty
                && !((self.save_failed || self.manual())
                    && matches!(self.pending.front(), Some(Action::Duplicate)))
            {
                if self.manual() {
                    self.mode(Mode::Confirm, "");
                    self.native.show(true);
                    cx.notify()
                } else {
                    self.flush(cx)
                }
                return;
            }
            let job = match self.pending.pop_front().unwrap() {
                Action::SaveAs | Action::Restart { .. } => unreachable!(),
                Action::NewText => {
                    self.select(None);
                    self.untitled = true;
                    continue;
                }
                Action::Close => {
                    if self.manual() {
                        if let Some(i) = self.active {
                            self.notes.remove(i);
                        }
                        self.select((!self.notes.is_empty()).then_some(0));
                    } else {
                        self.hide(cx)
                    }
                    continue;
                }
                Action::Reload => {
                    if let Some(n) = self.current().filter(|n| n.external) {
                        Job::Open(n.path.clone())
                    } else {
                        self.busy = Busy::Loading;
                        self.send(Job::Load);
                        return;
                    }
                }
                Action::File(path) => Job::Open(path),
                Action::Select(path, source) => {
                    if let Some(i) = self.index_for_path(&path) {
                        self.select(Some(i));
                        self.sidebar_focused =
                            source == SelectionSource::Sidebar && self.session.sidebar;
                    }
                    continue;
                }
                Action::Open(t, cwd) => {
                    let name = t.to_lowercase();
                    let found = self
                        .notes
                        .iter()
                        .position(|n| !n.external && n.title.to_lowercase() == name)
                        .or_else(|| {
                            self.notes
                                .iter()
                                .position(|n| !n.external && n.stem().to_lowercase() == name)
                        });
                    if let Some(i) = found {
                        self.select(Some(i));
                        continue;
                    }
                    Job::Open(cwd.join(t))
                }
                Action::Create(t) => Job::Create(
                    store::filename(&t, &self.settings.default_extension),
                    Arc::from(""),
                ),
                Action::Duplicate => {
                    let title = self.current().map_or("Untitled", Note::stem);
                    let ext = self
                        .current()
                        .filter(|n| crate::document::library_file(&n.path))
                        .and_then(|n| n.path.extension())
                        .and_then(|e| e.to_str())
                        .unwrap_or(if self.markdown() { "md" } else { "txt" });
                    Job::Create(
                        format!("{} copy.{ext}", title.chars().take(105).collect::<String>()),
                        Arc::from(self.body.text.as_str()),
                    )
                }
                Action::Rename(t) => {
                    let Some(n) = self.current() else { continue };
                    let name = store::filename(
                        &t,
                        n.path
                            .extension()
                            .and_then(|ext| ext.to_str())
                            .unwrap_or("txt"),
                    );
                    if n.title == name {
                        continue;
                    }
                    Job::Rename(n.clone(), name)
                }
                Action::Trash => {
                    let Some(n) = self.current() else { continue };
                    Job::Trash(n.clone())
                }
                Action::Quit => {
                    self.persist();
                    self.busy = Busy::Stopping;
                    self.send(Job::Stop);
                    return;
                }
            };
            self.busy = Busy::Changing;
            self.send(job);
        }
        cx.notify()
    }
    fn reply(&mut self, r: Reply, cx: &mut Context<Self>) {
        let saving = self.busy == Busy::Saving;
        if !matches!(r, Reply::StateError(_)) {
            self.busy = Busy::Ready
        }
        match r {
            Reply::Loaded(notes, warning, snapshot) => {
                self.untitled = false;
                self.dirty = false;
                self.save_failed = false;
                let mut notes = notes;
                notes.extend(self.notes.drain(..).filter(|n| n.external));
                self.notes = notes;
                self.error = self.error.take().or(warning);
                self.active = self
                    .notes
                    .iter()
                    .position(|n| !n.external && Some(&n.title) == self.session.last_note.as_ref())
                    .or_else(|| {
                        self.notes.iter().position(|n| {
                            !n.external && Some(n.stem()) == self.session.last_note.as_deref()
                        })
                    })
                    .or((!self.notes.is_empty()).then_some(0));
                self.body = Buffer::new(self.current().map_or("", |n| &n.body));
                if let Some(state) = snapshot {
                    self.restore(*state);
                }
                self.scroll.set_offset(Point::default());
                self.reveal = true;
                self.filter();
            }
            Reply::Saved(n) | Reply::Created(n) if saving => {
                if let Some(i) = self.active {
                    self.notes[i] = n
                } else {
                    self.session.last_note = Some(n.title.clone());
                    self.notes.insert(0, n);
                    self.active = Some(0);
                    self.persist()
                }
                self.dirty = self.revision != self.saving_revision
                    && self.body.text != self.current().map_or("", |n| &n.body);
                self.save_failed = false;
                self.filter();
                if self.dirty && !self.manual() && self.save_timer.is_none() {
                    self.flush(cx)
                }
            }
            Reply::Opened(n) | Reply::SavedAs(n) => {
                if let Some(i) = self.index_for_path(&n.path) {
                    self.notes[i] = n;
                    self.select(Some(i))
                } else {
                    self.notes.insert(0, n);
                    self.select(Some(0))
                }
                if !matches!(self.pending.front(), Some(Action::File(_))) {
                    self.error = self.open_error.take();
                }
            }
            Reply::OpenFailed(e) => {
                if matches!(self.pending.front(), Some(Action::File(_))) {
                    self.open_error = Some(e);
                } else {
                    self.open_error = None;
                    self.error = Some(e);
                }
                self.native.show(true);
            }
            Reply::Created(n) => {
                self.notes.insert(0, n);
                self.select(Some(0))
            }
            Reply::Renamed(old, n) => {
                if let Some(i) = self.index_for_path(&old) {
                    self.notes[i] = n;
                    self.select(Some(i))
                }
            }
            Reply::Trashed(t) => {
                let index = self.active.unwrap_or_default();
                let focus_list = self.sidebar_focused;
                self.notes.retain(|n| n.path != t);
                self.select(self.notes.len().checked_sub(1).map(|last| index.min(last)));
                self.sidebar_focused = focus_list && self.active.is_some();
            }
            Reply::Stopped => {
                cx.quit();
                return;
            }
            Reply::StateError(e) => self.error = Some(format!("Window state: {e}")),
            Reply::Failed(e) => {
                if let Some(&Action::Restart { uninstall }) = self.pending.front() {
                    self.pending.clear();
                    self.prepare_restart(uninstall);
                    return;
                }
                self.pending.clear();
                self.error = Some(e);
                self.native.show(true);
                if saving {
                    self.save_timer = None;
                    self.save_failed = true;
                }
            }
            Reply::Saved(_) => unreachable!(),
        }
        self.pump(cx);
        cx.notify()
    }
    fn select(&mut self, index: Option<usize>) {
        self.untitled = false;
        self.active = index;
        self.dirty = false;
        self.save_failed = false;
        self.save_timer = None;
        self.body = Buffer::new(self.current().map_or("", |n| &n.body));
        if let Some(n) = self.current().filter(|n| !n.external) {
            self.session.last_note = Some(n.title.clone());
        }
        self.scroll.set_offset(Point::default());
        self.mode(Mode::Write, "");
        self.persist()
    }
    fn mode(&mut self, m: Mode, value: &str) {
        self.sidebar_focused = false;
        self.mode = m;
        self.field = Buffer::new(value);
        self.field.select(0..value.len());
        self.layout = None;
        self.dragging = false;
        self.cursor = 0;
        self.reveal = true;
        self.filter();
        self.scroll_results()
    }
    fn scroll_results(&self) {
        if self.mode == Mode::Palette {
            self.list.scroll_to_item(self.cursor)
        } else {
            let i = if self.mode == Mode::Search {
                self.cursor
            } else {
                self.active.unwrap_or_default()
            };
            self.note_list.scroll_to_item(i, ScrollStrategy::Nearest)
        }
    }
    fn filter(&mut self) {
        self.results = match self.mode {
            Mode::Palette => {
                let q = self.field.text.to_lowercase();
                let mut hits: Vec<_> = COMMANDS
                    .iter()
                    .enumerate()
                    .filter(|(_, (cmd, _, _))| self.can_run(*cmd))
                    .filter_map(|(i, (_, label, _))| {
                        search::score(&label.to_lowercase(), &q).map(|s| (std::cmp::Reverse(s), i))
                    })
                    .collect();
                hits.sort_unstable();
                hits.into_iter().map(|(_, i)| i).collect()
            }
            Mode::Search => search::matches(&self.notes, &self.field.text),
            _ => Vec::new(),
        };
        self.cursor = self.cursor.min(self.results.len().saturating_sub(1))
    }
    fn run(&mut self, c: Cmd, cx: &mut Context<Self>) {
        if self.mode == Mode::Confirm || matches!(self.busy, Busy::Dialog | Busy::Stopping) {
            return;
        }
        if !self.can_run(c) {
            return;
        }
        self.sidebar_focused = false;
        if self.mode != Mode::Write {
            self.mode(Mode::Write, "")
        }
        match c {
            Cmd::NewText => self.queue(Action::NewText, cx),
            Cmd::Close => self.queue(Action::Close, cx),
            Cmd::OpenFile => self.choose_file(cx),
            Cmd::Save => self.save_now(cx),
            Cmd::SaveAs => self.queue(Action::SaveAs, cx),
            Cmd::Find => {
                let selected = &self.body.text[self.body.selection()];
                let query = if selected.is_empty() || selected.contains('\n') {
                    self.find_query.clone()
                } else {
                    selected.to_owned()
                };
                self.mode(Mode::Find, &query)
            }
            Cmd::New => self.queue(Action::Create(String::new()), cx),
            Cmd::Reload => self.queue(Action::Reload, cx),
            Cmd::Search => self.mode(Mode::Search, ""),
            Cmd::Palette => self.mode(Mode::Palette, ""),
            Cmd::Rename => {
                if let Some(n) = self.current() {
                    let t = n.title.clone();
                    self.mode(Mode::Rename, &t)
                } else if self.dirty {
                    self.flush(cx);
                    self.mode(Mode::Rename, "Untitled")
                } else {
                    self.mode(Mode::Rename, "Untitled")
                }
            }
            Cmd::Duplicate => self.queue(Action::Duplicate, cx),
            Cmd::Delete => {
                if self.current().is_some() || self.dirty {
                    self.mode(Mode::Delete, "")
                }
            }
            Cmd::Quit => self.queue(Action::Quit, cx),
            Cmd::Hide => self.hide(cx),
            Cmd::Sidebar => {
                self.session.sidebar = !self.session.sidebar;
                self.persist()
            }
            Cmd::Pin => {
                if self.native.pin(!self.session.pinned) {
                    self.session.pinned = !self.session.pinned;
                    self.persist()
                } else {
                    self.error = Some("Could not change window level".into())
                }
            }
            Cmd::Settings => self.queue(Action::File(self.home.join("settings.toml")), cx),
            Cmd::Folder => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg(&self.settings.notes_dir)
                    .spawn()
                {
                    self.error = Some(e.to_string())
                }
            }
            Cmd::Check | Cmd::Heading | Cmd::Bullet | Cmd::Bold | Cmd::Italic | Cmd::Code => {
                if !self.locked() {
                    match c {
                        Cmd::Check => self.body.checklist(),
                        Cmd::Heading => self.body.prefix("# "),
                        Cmd::Bullet => self.body.prefix("- "),
                        Cmd::Bold => self.body.wrap("**"),
                        Cmd::Italic => self.body.wrap("*"),
                        _ => self.body.wrap("```"),
                    }
                    self.changed(cx);
                    self.reveal = true
                }
            }
        }
        cx.notify()
    }
    fn accept(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Confirm => {
                self.mode(Mode::Write, "");
                self.save_now(cx)
            }
            Mode::Find => self.find(false),
            Mode::Rename => {
                let title = self.field.text.trim().to_owned();
                if let Err(e) = store::validate(&title) {
                    self.error = Some(e.to_string());
                    return;
                }
                self.mode(Mode::Write, "");
                let action = if self.current().is_some() || self.dirty {
                    Action::Rename(title)
                } else {
                    Action::Create(title)
                };
                self.queue(action, cx)
            }
            Mode::Delete => {
                self.mode(Mode::Write, "");
                self.queue(Action::Trash, cx)
            }
            Mode::Search | Mode::Palette => {
                if let Some(&i) = self.results.get(self.cursor) {
                    if self.mode == Mode::Palette {
                        self.run(COMMANDS[i].0, cx)
                    } else {
                        self.queue(
                            Action::Select(self.notes[i].path.clone(), SelectionSource::Editor),
                            cx,
                        )
                    }
                }
            }
            _ => {}
        }
    }
}
