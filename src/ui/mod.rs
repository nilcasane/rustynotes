mod input;
mod view;

use crate::{
    config::{Launch, Request, Session, Settings, Theme},
    edit::Buffer,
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
    Write,
    Search,
    Palette,
    Rename,
    Delete,
}
#[derive(Clone, Copy, PartialEq)]
enum Cmd {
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
    (Cmd::Search, "Find a note", "Ctrl+P"),
    (Cmd::Rename, "Rename note", "F2"),
    (Cmd::Duplicate, "Duplicate note", "Ctrl+D"),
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
    Reload,
    Open(String),
    Create(String),
    Duplicate,
    Rename(String),
    Trash,
    Quit,
}
#[derive(PartialEq)]
enum Busy {
    Ready,
    Loading,
    Saving,
    Changing,
    Stopping,
}

pub struct Notes {
    look: crate::config::Look,
    native: Native,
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
    pub look: crate::config::Look,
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
            native,
            home,
            settings,
            session,
            theme,
            look,
            tx,
            busy: Busy::Loading,
            pending: VecDeque::new(),
            error,
            notes: vec![],
            active: None,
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
                    .update_in(cx, |app, _, cx| app.launch(l, false, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            let _ = weak.update(cx, |s, cx| s.hide(cx));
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
            if !w.is_window_active() {
                s.flush(cx)
            }
            cx.notify()
        })
        .detach();
        cx.observe_window_appearance(w, |_, _, cx| cx.notify())
            .detach();
        app.send(Job::Load);
        app.launch(launch, true, cx);
        app
    }
    fn launch(&mut self, l: Launch, initial: bool, cx: &mut Context<Self>) {
        if let Some(pid) = l.owner {
            windows::watch_owner(pid)
        }
        if self.settings.theme == Theme::Auto
            && self.look.theme.is_none()
            && let Some(theme) = l.theme
        {
            self.theme = theme
        }
        if l.request == Request::Toggle && !initial && self.native.visible() {
            self.hide(cx);
            return;
        }
        if !initial
            && !matches!(
                l.request,
                Request::Resident | Request::Quit | Request::Uninstall
            )
        {
            self.native.show(true)
        }
        match l.request {
            Request::Create(t) => self.queue(Action::Create(t), cx),
            Request::Open(t) => self.queue(Action::Open(t), cx),
            Request::Search(q) => self.mode(Mode::Search, &q),
            Request::Preferences => self.run(Cmd::Settings, cx),
            Request::Quit | Request::Uninstall => self.queue(Action::Quit, cx),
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
        matches!(self.busy, Busy::Changing | Busy::Loading | Busy::Stopping)
    }
    fn hide(&mut self, cx: &mut Context<Self>) {
        self.flush(cx);
        self.persist();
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
                self.send(Job::Create(String::new(), body))
            }
            cx.notify()
        }
    }
    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Write {
            self.dirty = true;
            self.revision += 1;
            if self.save_timer.is_some() {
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
            if self.dirty
                && !(self.save_failed && matches!(self.pending.front(), Some(Action::Duplicate)))
            {
                self.flush(cx);
                return;
            }
            let job = match self.pending.pop_front().unwrap() {
                Action::Reload => {
                    self.busy = Busy::Loading;
                    self.send(Job::Load);
                    return;
                }
                Action::Open(t) => {
                    let name = t.to_lowercase();
                    let found = self
                        .notes
                        .iter()
                        .position(|n| n.title.to_lowercase() == name)
                        .or_else(|| {
                            self.notes
                                .iter()
                                .position(|n| format!("{}.md", n.title.to_lowercase()) == name)
                        });
                    if let Some(i) = found {
                        self.select(Some(i))
                    } else {
                        self.error = Some(format!("Note not found: {t}"))
                    }
                    continue;
                }
                Action::Create(t) => Job::Create(t, Arc::from("")),
                Action::Duplicate => {
                    let title = self.current().map_or("Untitled", |n| &n.title);
                    Job::Create(
                        format!("{} copy", title.chars().take(105).collect::<String>()),
                        Arc::from(self.body.text.as_str()),
                    )
                }
                Action::Rename(t) => {
                    let Some(n) = self.current() else { continue };
                    if n.title == t {
                        continue;
                    }
                    Job::Rename(n.clone(), t)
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
            Reply::Loaded(notes, warning) => {
                self.notes = notes;
                self.error = self.error.take().or(warning);
                self.active = self
                    .notes
                    .iter()
                    .position(|n| Some(&n.title) == self.session.last_note.as_ref())
                    .or((!self.notes.is_empty()).then_some(0));
                self.body = Buffer::new(self.current().map_or("", |n| &n.body));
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
                self.dirty = self.revision != self.saving_revision;
                self.save_failed = false;
                self.filter();
                if self.dirty && self.save_timer.is_none() {
                    self.flush(cx)
                }
            }
            Reply::Created(n) => {
                self.notes.insert(0, n);
                self.select(Some(0))
            }
            Reply::Renamed(old, n) => {
                if let Some(i) = self.notes.iter().position(|x| x.title == old) {
                    self.notes[i] = n;
                    self.select(Some(i))
                }
            }
            Reply::Trashed(t) => {
                self.notes.retain(|n| n.title != t);
                self.select((!self.notes.is_empty()).then_some(0));
            }
            Reply::Stopped => {
                cx.quit();
                return;
            }
            Reply::StateError(e) => self.error = Some(format!("Window state: {e}")),
            Reply::Failed(e) => {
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
        self.active = index;
        self.dirty = false;
        self.save_failed = false;
        self.save_timer = None;
        self.body = Buffer::new(self.current().map_or("", |n| &n.body));
        self.session.last_note = self.current().map(|n| n.title.clone());
        self.scroll.set_offset(Point::default());
        self.mode(Mode::Write, "");
        self.persist()
    }
    fn mode(&mut self, m: Mode, value: &str) {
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
        if self.mode != Mode::Write {
            self.mode(Mode::Write, "")
        }
        match c {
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
            Cmd::Settings | Cmd::Folder => {
                let path = if c == Cmd::Folder {
                    self.settings.notes_dir.clone()
                } else {
                    self.home.join("settings.toml")
                };
                let mut process = std::process::Command::new(if c == Cmd::Folder {
                    "explorer.exe"
                } else {
                    "notepad.exe"
                });
                if let Err(e) = process.arg(path).spawn() {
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
                        self.queue(Action::Open(self.notes[i].title.clone()), cx)
                    }
                }
            }
            _ => {}
        }
    }
}
