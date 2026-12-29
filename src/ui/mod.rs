mod appearance;
mod files;
mod input;
mod shortcuts;
mod tray;
mod view;

use crate::markdown::live::{Document, TableAction};
use crate::{
    config::{Launch, MarkdownView, Request, Session, Settings, Theme},
    edit::Buffer,
    i18n::{self, Key},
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

#[derive(Clone, Copy, PartialEq, Default)]
enum Menu {
    #[default]
    All,
    Blocks,
    Headings,
    Table,
}
#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Convert(Cmd),
    Discard,
    Find,
    Write,
    Search,
    Palette,
    Rename,
    Delete,
}
impl Mode {
    fn prompt(self) -> bool {
        matches!(self, Self::Convert(_) | Self::Discard)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cmd {
    OpenFile,
    NewText,
    Save,
    SaveAs,
    Discard,
    Close,
    Find,
    New,
    Search,
    Rename,
    Duplicate,
    Sidebar,
    Pin,
    Check,
    Heading(usize),
    Headings,
    TableMenu,
    Grid(TableAction),
    Bullet,
    Bold,
    Italic,
    Code,
    Link,
    Table,
    Preview,
    Settings,
    Folder,
    Reload,
    Delete,
    Hide,
    Quit,
    Palette,
}
impl Cmd {
    fn window_close(settings: &Settings) -> Self {
        if settings.minimize_to_tray_on_close {
            Self::Hide
        } else {
            Self::Quit
        }
    }

    fn format(self, body: &mut Buffer) {
        match self {
            Cmd::Check => body.checklist(),
            Cmd::Heading(level) => body.heading(level),
            Cmd::Bullet => body.prefix("- "),
            Cmd::Bold => body.wrap("**"),
            Cmd::Italic => body.wrap("*"),
            Cmd::Code => body.wrap("```"),
            Cmd::Link => body.link(),
            Cmd::Table => body.table(),
            _ => unreachable!("not a formatting command"),
        }
    }
}
// Keep the English shortcut identifiers stable across language changes.
const COMMANDS: &[(Cmd, &str, Key, &str)] = &[
    (Cmd::New, "New note", Key::CmdNew, "Ctrl+N"),
    (
        Cmd::NewText,
        "New text file",
        Key::CmdNewText,
        "Ctrl+Shift+N",
    ),
    (Cmd::OpenFile, "Open file…", Key::CmdOpenFile, "Ctrl+O"),
    (Cmd::Save, "Save", Key::CmdSave, "Ctrl+S"),
    (Cmd::SaveAs, "Save as…", Key::CmdSaveAs, "Ctrl+Shift+S"),
    (Cmd::Discard, "Discard draft…", Key::CmdDiscard, ""),
    (Cmd::Find, "Find in document", Key::CmdFind, "Ctrl+F"),
    (Cmd::Close, "Close file", Key::CmdClose, "Ctrl+W"),
    (Cmd::Search, "Find a note", Key::CmdSearch, "Ctrl+P"),
    (Cmd::Rename, "Rename note", Key::CmdRename, "F2"),
    (
        Cmd::Duplicate,
        "Duplicate to library",
        Key::CmdDuplicate,
        "Ctrl+D",
    ),
    (Cmd::Sidebar, "Toggle sidebar", Key::CmdSidebar, "Ctrl+\\"),
    (
        Cmd::Pin,
        "Toggle always on top",
        Key::CmdPin,
        "Ctrl+Shift+P",
    ),
    (Cmd::Check, "Toggle checklist", Key::CmdCheck, "Ctrl+Enter"),
    (Cmd::Heading(1), "Heading 1", Key::CmdHeading1, "Ctrl+1"),
    (Cmd::Heading(2), "Heading 2", Key::CmdHeading2, "Ctrl+2"),
    (Cmd::Heading(3), "Heading 3", Key::CmdHeading3, "Ctrl+3"),
    (Cmd::Heading(4), "Heading 4", Key::CmdHeading4, "Ctrl+4"),
    (Cmd::Heading(5), "Heading 5", Key::CmdHeading5, "Ctrl+5"),
    (Cmd::Heading(6), "Heading 6", Key::CmdHeading6, "Ctrl+6"),
    (Cmd::Heading(0), "Paragraph", Key::CmdHeading0, "Ctrl+0"),
    (
        Cmd::Bullet,
        "Toggle bullet list",
        Key::CmdBullet,
        "Ctrl+Shift+L",
    ),
    (Cmd::Bold, "Bold", Key::CmdBold, "Ctrl+B"),
    (Cmd::Italic, "Italic", Key::CmdItalic, "Ctrl+I"),
    (Cmd::Code, "Code block", Key::CmdCode, "Ctrl+Shift+C"),
    (Cmd::Link, "Insert link", Key::CmdLink, "Ctrl+L"),
    (Cmd::Table, "Insert table", Key::CmdTable, "Ctrl+Shift+T"),
    (
        Cmd::Grid(TableAction::InsertRow),
        "Insert row below",
        Key::CmdGridInsertRow,
        "",
    ),
    (
        Cmd::Grid(TableAction::InsertColumn),
        "Insert column to the right",
        Key::CmdGridInsertColumn,
        "",
    ),
    (
        Cmd::Grid(TableAction::HideHeader),
        "Remove header formatting",
        Key::CmdGridHideHeader,
        "",
    ),
    (
        Cmd::Grid(TableAction::ShowHeader),
        "Use first row as header",
        Key::CmdGridShowHeader,
        "",
    ),
    (
        Cmd::Grid(TableAction::Promote),
        "Use selected row as header",
        Key::CmdGridPromote,
        "",
    ),
    (
        Cmd::Grid(TableAction::Left),
        "Align column left",
        Key::CmdGridLeft,
        "",
    ),
    (
        Cmd::Grid(TableAction::Center),
        "Center column",
        Key::CmdGridCenter,
        "",
    ),
    (
        Cmd::Grid(TableAction::Right),
        "Align column right",
        Key::CmdGridRight,
        "",
    ),
    (
        Cmd::Grid(TableAction::DeleteRow),
        "Delete row",
        Key::CmdGridDeleteRow,
        "",
    ),
    (
        Cmd::Grid(TableAction::DeleteColumn),
        "Delete column",
        Key::CmdGridDeleteColumn,
        "",
    ),
    (
        Cmd::Grid(TableAction::DeleteTable),
        "Delete table",
        Key::CmdGridDeleteTable,
        "",
    ),
    (
        Cmd::Preview,
        "Toggle Markdown preview",
        Key::CmdPreview,
        "Ctrl+Shift+M",
    ),
    (Cmd::Settings, "Preferences", Key::CmdSettings, "Ctrl+,"),
    (Cmd::Folder, "Open notes folder", Key::CmdFolder, ""),
    (
        Cmd::Reload,
        "Reload notes from disk",
        Key::CmdReload,
        "Ctrl+R",
    ),
    (Cmd::Delete, "Delete note", Key::CmdDelete, "Ctrl+Shift+D"),
    (Cmd::Hide, "Hide window", Key::CmdHide, "Esc"),
    (Cmd::Quit, "Quit RustyNotes", Key::CmdQuit, "Ctrl+Q"),
];

enum Action {
    ChangeFolder(PathBuf, store::FolderResult),
    File(PathBuf),
    Select(PathBuf, SelectionSource),
    NewText,
    Close,
    SaveTitle,
    SaveAs,
    Reload,
    Open(String, PathBuf),
    Create(String),
    Duplicate,
    Rename(String),
    Trash,
    Convert(Cmd),
    Restart { uninstall: bool },
}
#[derive(Clone, Copy, PartialEq)]
enum SelectionSource {
    Sidebar,
    Editor,
}
#[derive(PartialEq)]
enum Busy {
    Opening(bool),
    Dialog,
    Ready,
    Loading,
    Saving,
    CreatingUnnamed,
    Naming,
    Changing,
    Converting(Cmd, usize, usize),
    Stopping,
}

pub struct Notes {
    look: crate::look::Look,
    launch_lang: Option<String>,
    look_watch: Option<Task<()>>,
    look_path: Option<PathBuf>,
    suspend_timer: Option<Task<()>>,
    inactive_timer: Option<Task<()>>,
    hibernate_timer: Option<Task<()>>,
    choosing_file: bool,
    resume: Option<crate::hibernate::Resume>,
    glass: Option<appearance::GlassWindow>,
    native: Native,
    caption: String,
    open_error: Option<String>,
    home: PathBuf,
    settings: Settings,
    library_dir: PathBuf,
    session: Session,
    theme: Theme,
    tx: Sender<Job>,
    busy: Busy,
    pending: VecDeque<Action>,
    error: Option<String>,
    notes: Vec<Note>,
    active: Option<usize>,
    sidebar_focused: bool,
    find_query: String,
    body: Buffer,
    field: Buffer,
    mode: Mode,
    menu: Menu,
    menu_anchor: (Point<Pixels>, Pixels),
    focus: FocusHandle,
    results: Vec<usize>,
    pending_search: Option<search::Query>,
    searching: Option<Arc<()>>,
    cursor: usize,
    layout: Option<TextLayout>,
    dragging: bool,
    preview: Option<view::ReadingView>,
    view_mode: MarkdownView,
    last_editor: MarkdownView,
    live: view::LiveLayout,
    live_document: std::cell::OnceCell<std::rc::Rc<Document>>,
    source: Option<view::SourceText>,
    pages: Option<view::Pages>,
    sidebar_drag_offset: Option<Pixels>,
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
    pub resume: Option<crate::hibernate::Resume>,
    pub look: crate::look::Look,
    pub native: Native,
    pub home: PathBuf,
    pub settings: Settings,
    pub session: Session,
    pub theme: Theme,
    pub error: Option<String>,
}
impl Notes {
    fn new(init: Init, cx: &mut Context<Self>) -> Self {
        let Init {
            resume,
            native,
            home,
            settings,
            session,
            theme,
            error,
            look,
        } = init;
        let (tx, replies) = store::worker(home.clone(), settings.notes_dir.clone());
        let focus = cx.focus_handle();
        let mut app = Self {
            library_dir: settings.notes_dir.clone(),
            caption: String::new(),
            open_error: None,
            native,
            home,
            settings,
            session,
            theme,
            launch_lang: None,
            look,
            look_watch: None,
            look_path: None,
            suspend_timer: None,
            inactive_timer: None,
            hibernate_timer: None,
            choosing_file: false,
            resume,
            glass: None,
            tx,
            busy: Busy::Loading,
            pending: VecDeque::new(),
            error,
            notes: vec![],
            active: None,
            sidebar_focused: false,
            find_query: String::new(),
            body: Buffer::default(),
            field: Buffer::default(),
            mode: Mode::Write,
            menu: Menu::All,
            menu_anchor: (point(px(18.), px(56.)), px(28.)),
            focus,
            results: vec![],
            pending_search: None,
            searching: None,
            cursor: 0,
            layout: None,
            dragging: false,
            preview: None,
            view_mode: MarkdownView::Live,
            last_editor: MarkdownView::Live,
            live: Default::default(),
            live_document: Default::default(),
            source: None,
            pages: None,
            sidebar_drag_offset: None,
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
        cx.spawn(async move |this, cx| {
            while let Ok(reply) = replies.recv().await {
                if this.update(cx, |app, cx| app.reply(reply, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        app.send(Job::Load(app.session.last_note.clone()));
        app
    }
    fn shutdown(&mut self, request: Request, cx: &mut Context<Self>) {
        if self.busy == Busy::Stopping
            || matches!(request, Request::Restart(id) if id != std::process::id())
        {
            return;
        }
        self.pending.clear();
        self.mode(Mode::Write, "");
        if self.busy == Busy::Dialog {
            self.busy = Busy::Ready;
        }
        self.queue(
            Action::Restart {
                uninstall: request == Request::Uninstall,
            },
            cx,
        );
    }
    fn refresh_language(&mut self, cx: &mut Context<Self>) {
        i18n::apply(
            &self.settings.language,
            self.look.language.as_deref(),
            self.launch_lang.as_deref(),
        );
        if self.mode == Mode::Palette {
            self.filter();
        }
        cx.defer(view::refresh_preferences);
        cx.notify();
    }
    fn launch(&mut self, mut l: Launch, initial: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy == Busy::Stopping {
            return;
        }
        if l.request == Request::Hotkey {
            if view::capture_global(cx) {
                return;
            }
            l.request = Request::Toggle;
        }
        if let Some(pid) = l.owner {
            windows::watch_owner(pid)
        }
        if l.lang.is_some() {
            self.launch_lang = l.lang.take();
            if !initial {
                self.refresh_language(cx);
            }
        }
        if let Some(path) = l.look_path {
            self.look_path = Some(path.clone());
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
            self.suspend_timer = None;
            self.native.show(true);
            if self.mode == Mode::Search {
                self.filter();
            }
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
            Request::Search(q) if !self.mode.prompt() => self.mode(Mode::Search, &q),
            Request::Search(_) => {}
            Request::Preferences => self.run(Cmd::Settings, cx),
            Request::Restart(_) | Request::Uninstall | Request::Quit => {
                self.shutdown(l.request, cx)
            }
            _ => {}
        }
        cx.notify();
    }
    fn send(&mut self, j: Job) {
        if self.tx.send(j).is_err() {
            self.error = Some(i18n::t(Key::ErrWorkerStopped).to_owned());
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
        !matches!(self.busy, Busy::Ready | Busy::Saving)
    }
    fn hide(&mut self, cx: &mut Context<Self>) {
        self.inactive_timer = None;
        self.source = None;
        self.pages = None;
        self.live = Default::default();
        self.live_document.take();
        self.layout = None;
        self.searching = None;
        self.pending_search = None;
        if self.manual() && self.busy != Busy::Stopping {
            self.checkpoint();
        } else if !self.manual() {
            self.flush(cx)
        }
        self.persist();
        self.glass = None;
        self.native.show(false);
        self.schedule_suspend(cx);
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
            let body = self.body.text.snapshot();
            if let Some(n) = self.current() {
                self.send(Job::Save(n.clone(), body))
            } else {
                self.send(Job::Create(
                    store::filename("", &self.settings.default_extension),
                    body,
                ))
            }
            // Automatic writes keep the same footer and pending indicator.
            if self.manual() {
                cx.notify()
            }
        }
    }
    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.mode == Mode::Write {
            self.source = None;
            if let Some(pages) = &mut self.pages {
                pages.reindex(&self.body.text);
            }
            self.live_document.take();
            self.live.clear();
            if self.active.is_none() && !self.settings.autosave && !self.body.text.is_empty() {
                self.notes.insert(
                    0,
                    Note::scratch(&self.notes, &self.settings.default_extension),
                );
                self.active = Some(0);
            }
            if let Some(i) = self.active
                && self.notes[i].suggested.is_some()
            {
                self.notes[i].suggest_from(&self.body.text);
            }
            self.dirty = self.busy == Busy::Saving
                || self.body.text != self.current().map_or("", |n| &n.body);
            self.revision += 1;
            if (!self.dirty && !self.manual()) || self.save_timer.is_some() {
                return;
            }
            self.save_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(240))
                    .await;
                let _ = this.update(cx, |s, cx| {
                    if s.manual() {
                        s.checkpoint()
                    } else {
                        s.flush(cx)
                    }
                });
            }));
        } else {
            self.cursor = 0;
            self.filter();
            self.scroll_results()
        }
    }
    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.busy == Busy::Ready && !self.pending.is_empty() {
            if self.mode.prompt() {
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
            // Autosave the text independently. Commit the filename only on
            // explicit save or when leaving the note, after the last write.
            if !self.dirty
                && !self.external()
                && (self.settings.autosave
                    || matches!(self.pending.front(), Some(Action::SaveTitle)))
                && !matches!(
                    self.pending.front(),
                    Some(Action::Rename(_) | Action::Trash | Action::Convert(_))
                )
                && let Some(i) = self.active
                && let Some(name) = self.notes[i].suggested.as_ref()
            {
                if name != &self.notes[i].title {
                    self.busy = Busy::Naming;
                    self.send(Job::FinalizeName(self.notes[i].clone(), name.clone()));
                    return;
                }
                self.notes[i].suggested = None;
            }
            if let Some(&Action::Restart { uninstall }) = self.pending.front()
                && (!self.dirty || self.manual() || self.save_failed)
            {
                self.pending.pop_front();
                self.prepare_restart(uninstall);
                return;
            }
            if self.manual()
                && (self.dirty || self.save_timer.is_some())
                && !matches!(self.pending.front(), Some(Action::SaveTitle))
            {
                self.checkpoint();
            } else if self.dirty
                && !(self.save_failed && matches!(self.pending.front(), Some(Action::Duplicate)))
            {
                self.flush(cx);
                return;
            }
            if let Some(i) = self.active {
                self.notes[i].selection = (self.body.anchor, self.body.head);
            }
            let action = self.pending.pop_front().unwrap();
            let unnamed = matches!(&action, Action::Create(t) if t.is_empty());
            let job = match action {
                Action::ChangeFolder(path, done) => {
                    Job::ChangeFolder(Box::new(self.settings.clone()), path, done)
                }
                Action::SaveAs | Action::Restart { .. } => unreachable!(),
                Action::SaveTitle => continue,
                Action::NewText => {
                    let scratch = Note::scratch(&self.notes, "txt");
                    self.notes.insert(0, scratch);
                    self.select(Some(0));
                    continue;
                }
                Action::Close => {
                    if self.external() && !self.dirty {
                        if let Some(i) = self.active {
                            self.notes.remove(i);
                        }
                        self.select((!self.notes.is_empty()).then_some(0));
                        self.checkpoint();
                    } else {
                        self.hide(cx)
                    }
                    continue;
                }
                Action::Reload => {
                    if (self.manual() && (self.dirty || self.current().is_some_and(|n| n.scratch)))
                        || (!self.external()
                            && self.notes.iter().any(|n| !n.external && n.draft.is_some()))
                    {
                        self.error = Some(i18n::t(Key::ErrDraftKeptReload).to_owned());
                        continue;
                    }
                    if let Some(n) = self.current().filter(|n| n.external) {
                        Job::Open(n.path.clone())
                    } else {
                        self.busy = Busy::Loading;
                        self.send(Job::Load(self.session.last_note.clone()));
                        return;
                    }
                }
                Action::File(path) => {
                    // For a multi-file drop, only the last document will be
                    // displayed. Register the others without decoding them.
                    if matches!(self.pending.front(), Some(Action::File(_))) {
                        if self.index_for_path(&path).is_some() {
                            continue;
                        }
                        self.busy = Busy::Opening(false);
                        self.send(Job::Reference(path));
                        return;
                    }
                    if let Some(i) = self.index_for_path(&path)
                        && self.notes[i].draft.is_some()
                    {
                        self.select(Some(i));
                        continue;
                    }
                    Job::Open(path)
                }
                Action::Select(path, source) => {
                    if let Some(i) = self.index_for_path(&path) {
                        if self.notes[i].deferred {
                            self.busy = Busy::Opening(source == SelectionSource::Sidebar);
                            self.send(Job::Open(path));
                            return;
                        }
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
                        if self.notes[i].deferred {
                            self.busy = Busy::Opening(false);
                            self.send(Job::Open(self.notes[i].path.clone()));
                            return;
                        }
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
                        self.body.text.snapshot(),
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
                        self.notes[self.active.unwrap()].suggested = None;
                        continue;
                    }
                    Job::Rename(n.clone(), name)
                }
                Action::Trash => {
                    if self.dirty && self.manual() {
                        self.error = Some(i18n::t(Key::ErrDeleteSaveOrDiscard).to_owned());
                        continue;
                    }
                    let Some(n) = self.current() else { continue };
                    Job::Trash(n.clone())
                }
                Action::Convert(cmd) => {
                    self.convert(cmd, cx);
                    return;
                }
            };
            self.busy = if unnamed {
                Busy::CreatingUnnamed
            } else {
                Busy::Changing
            };
            self.send(job);
        }
        cx.notify()
    }
    fn reply(&mut self, r: Reply, cx: &mut Context<Self>) {
        // Preview reads run independently of foreground operations. Their replies
        // must never unlock an editor waiting for a save, shutdown or file open.
        if let Reply::Previews(rows) = r {
            for (i, path, preview) in rows {
                let index = if self.notes.get(i).is_some_and(|n| n.path == path) {
                    Some(i)
                } else {
                    self.index_for_path(&path)
                };
                if let Some(i) = index
                    && self.notes[i].deferred
                {
                    self.notes[i].preview = preview;
                }
            }
            if self.native.visible() {
                cx.notify();
            }
            return;
        }
        let focus_list = self.busy == Busy::Opening(true);
        let saving = self.busy == Busy::Saving;
        let unnamed = self.busy == Busy::CreatingUnnamed;
        let naming = self.busy == Busy::Naming;
        let converting = match self.busy {
            Busy::Converting(cmd, anchor, head) => {
                self.body.go(anchor, false);
                self.body.go(head, true);
                Some(cmd)
            }
            _ => None,
        };
        if !matches!(r, Reply::StateError(_)) {
            self.busy = Busy::Ready
        }
        match r {
            Reply::ChangedFolder(path, mut notes, warning, done) => {
                // Keep open documents and drafts attached to their original paths.
                let keep = self
                    .current()
                    .filter(|n| n.external || n.draft.is_some())
                    .map(|n| n.path.clone());
                for mut n in self
                    .notes
                    .drain(..)
                    .filter(|n| n.external || n.draft.is_some())
                {
                    n.external = true;
                    n.suggested = n.suggested.take().filter(|_| n.scratch);
                    if let Some(draft) = n.draft.as_mut() {
                        draft.library = false;
                    }
                    if let Some(i) = notes
                        .iter()
                        .position(|other| store::same_path(&n.path, &other.path))
                    {
                        if n.draft.is_some() {
                            notes[i] = n;
                        }
                    } else {
                        notes.push(n);
                    }
                }
                self.library_dir = path.clone();
                self.settings.notes_dir = path;
                self.notes = notes;
                let index = keep
                    .and_then(|path| self.index_for_path(&path))
                    .or((!self.notes.is_empty()).then_some(0));
                self.session.last_note = None;
                self.select(index);
                self.error = warning;
                self.checkpoint();
                let _ = done.try_send(Ok(()));
            }
            Reply::Loaded(notes, warning, snapshot) => {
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
                self.active = self.active.filter(|&i| !self.notes[i].deferred);
                if let Some(state) = snapshot {
                    self.restore(*state);
                } else {
                    self.load_buffer();
                }
                self.scroll.set_offset(Point::default());
                if let Some(resume) = self.resume.take() {
                    self.restore_tray(resume);
                }
                self.reveal = true;
                self.filter();
            }
            Reply::Saved(mut n) | Reply::Created(mut n) if saving => {
                let had_draft = self.current().is_some_and(|n| n.draft.is_some());
                // A background autosave normally changes no visible UI. Skip
                // rebuilding the whole document for a storage acknowledgement.
                let unchanged = !self.manual()
                    && !self.save_failed
                    && !had_draft
                    && self.mode == Mode::Write
                    && self.pending.is_empty()
                    && self.native.visible()
                    && self.current().is_some_and(|old| {
                        old.path == n.path
                            && old.format == n.format
                            && (!self.session.sidebar || old.preview == n.preview)
                    });
                if let Some(i) = self.active {
                    // The user may have changed the first line during the write.
                    n.suggested = self.notes[i].suggested.take();
                    self.notes[i] = n
                } else {
                    n.suggest_from(&self.body.text);
                    self.session.last_note = Some(n.title.clone());
                    self.notes.insert(0, n);
                    self.active = Some(0);
                    self.persist()
                }
                self.dirty = self.revision != self.saving_revision
                    && self.body.text != self.current().map_or("", |n| &n.body);
                if !self.dirty
                    && let Some(n) = self.current()
                {
                    self.body.text = crate::edit::Text::Shared(n.body.clone());
                }
                self.save_failed = false;
                if self.manual() || had_draft {
                    self.checkpoint();
                }
                if unchanged && !self.dirty {
                    return;
                }
                self.filter();
                if self.dirty && !self.manual() && self.save_timer.is_none() {
                    self.flush(cx)
                }
            }
            Reply::Opened(n) if n.deferred => {
                if self.index_for_path(&n.path).is_none() {
                    self.notes.insert(0, n);
                    self.active = self.active.map(|index| index + 1);
                    self.filter();
                }
                // Display a multi-file drop together once its active file opens.
                if matches!(self.pending.front(), Some(Action::File(_))) {
                    self.pump(cx);
                    return;
                }
            }
            Reply::Opened(mut n) => {
                if let Some(i) = self.index_for_path(&n.path) {
                    if self.notes[i].draft.is_none() {
                        n.selection = self.notes[i].selection;
                        self.notes[i] = n;
                    }
                    self.select(Some(i))
                } else {
                    self.notes.insert(0, n);
                    self.select(Some(0))
                }
                self.sidebar_focused = focus_list && self.session.sidebar;
                if !matches!(self.pending.front(), Some(Action::File(_))) {
                    self.error = self.open_error.take();
                }
            }
            Reply::SavedAs(n) => {
                if let Some(i) = self.active {
                    if self.notes[i].scratch {
                        self.notes.remove(i);
                    } else {
                        self.notes[i].draft = None;
                        self.notes[i].suggested = None;
                    }
                }
                let formatted = converting.map(|cmd| {
                    let mut body = std::mem::take(&mut self.body);
                    cmd.format(&mut body);
                    body
                });
                if let Some(i) = self.index_for_path(&n.path) {
                    self.notes[i] = n;
                    self.select(Some(i))
                } else {
                    self.notes.insert(0, n);
                    self.select(Some(0))
                }
                if let Some(body) = formatted {
                    self.body = body;
                }
                self.error = None;
                self.checkpoint();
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
            Reply::Created(mut n) => {
                if unnamed || converting.is_some() {
                    n.suggest_from(&n.body.clone());
                }
                self.notes.insert(0, n);
                self.select(Some(0));
                if let Some(cmd) = converting {
                    self.run(cmd, cx);
                }
            }
            Reply::Renamed(old, mut n) => {
                if let Some(i) = self.index_for_path(&old) {
                    if converting.is_some() && n.suggested.is_some() {
                        n.suggest_from(&self.body.text);
                    } else {
                        n.suggested = None;
                    }
                    self.notes[i] = n;
                    if naming || converting.is_some() {
                        self.session.last_note = Some(self.notes[i].title.clone());
                        self.persist();
                        self.filter();
                        if let Some(cmd) = converting {
                            self.run(cmd, cx);
                        }
                    } else {
                        self.select(Some(i))
                    }
                    if self.manual() {
                        self.checkpoint();
                    }
                }
            }
            Reply::Trashed(t) => {
                let index = self.active.unwrap_or_default();
                let focus_list = self.sidebar_focused;
                self.notes.retain(|n| n.path != t);
                self.select(self.notes.len().checked_sub(1).map(|last| index.min(last)));
                self.sidebar_focused = focus_list && self.active.is_some();
                self.checkpoint();
            }
            Reply::Stopped => {
                cx.quit();
                return;
            }
            Reply::StateError(e) => self.error = Some(e),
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
            Reply::Saved(_) | Reply::Previews(_) => unreachable!(),
        }
        self.pump(cx);
        // A slow write can outlast the initial tray grace period.
        if self.busy == Busy::Ready && !self.native.shown() {
            self.schedule_suspend(cx);
        }
        cx.notify()
    }
    fn select(&mut self, index: Option<usize>) {
        // After closing, deleting or changing folders the previous index is invalid.
        // Do not expose a preview as an editable buffer while its file is opening.
        self.active = index.filter(|&i| !self.notes[i].deferred);
        if let Some(i) = index
            && self.active.is_none()
        {
            self.busy = Busy::Opening(false);
            self.send(Job::Open(self.notes[i].path.clone()));
        }
        self.save_failed = false;
        self.save_timer = None;
        self.load_buffer();
        if let Some(n) = self.current().filter(|n| !n.external) {
            self.session.last_note = Some(n.title.clone());
        }
        self.scroll.set_offset(Point::default());
        self.mode(Mode::Write, "");
        self.persist()
    }
    fn document(&self) -> std::rc::Rc<Document> {
        self.live_document
            .get_or_init(|| std::rc::Rc::new(Document::parse(&self.body.text)))
            .clone()
    }
    fn open_menu(&mut self, menu: Menu) {
        self.menu = menu;
        self.mode(Mode::Palette, "");
    }
    fn mode(&mut self, m: Mode, value: &str) {
        if m != Mode::Palette {
            self.menu = Menu::All;
        }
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
        self.searching = None;
        self.pending_search = None;
        self.results = match self.mode {
            Mode::Palette => {
                let q = self.field.text.to_lowercase();
                let mut hits: Vec<_> = COMMANDS
                    .iter()
                    .enumerate()
                    .filter(|(_, (cmd, _, _, _))| match self.menu {
                        Menu::All => true,
                        Menu::Headings => matches!(cmd, Cmd::Heading(_)),
                        Menu::Table => matches!(cmd, Cmd::Grid(_)),
                        Menu::Blocks => matches!(
                            cmd,
                            Cmd::Heading(_)
                                | Cmd::Bullet
                                | Cmd::Check
                                | Cmd::Bold
                                | Cmd::Italic
                                | Cmd::Code
                                | Cmd::Link
                                | Cmd::Table
                        ),
                    })
                    .filter(|(_, (cmd, _, _, _))| self.can_run(*cmd))
                    .filter_map(|(i, (_, canonical, label, _))| {
                        search::score(&i18n::t(*label).to_lowercase(), &q)
                            .or_else(|| search::score(&canonical.to_lowercase(), &q))
                            .map(|s| (std::cmp::Reverse(s), i))
                    })
                    .collect();
                hits.sort_unstable();
                if self.menu == Menu::Blocks && q.is_empty() {
                    hits.sort_by_key(|&(_, i)| match COMMANDS[i].0 {
                        Cmd::Heading(n) => n,
                        Cmd::Bullet => 7,
                        Cmd::Check => 8,
                        Cmd::Table => 9,
                        Cmd::Code => 10,
                        _ => 11,
                    });
                }
                hits.into_iter().map(|(_, i)| i).collect()
            }
            Mode::Search if self.field.text.trim().is_empty() => (0..self.notes.len()).collect(),
            Mode::Search => {
                let editing = self
                    .active
                    .filter(|_| self.dirty)
                    .map(|i| (i, &*self.body.text));
                let query = search::Query::new(&self.notes, &self.field.text, editing);
                let hits = query.titles();
                self.pending_search = Some(query);
                hits
            }
            _ => Vec::new(),
        };
        self.cursor = self.cursor.min(self.results.len().saturating_sub(1))
    }
    fn start_search(&mut self, cx: &mut Context<Self>) {
        let Some(query) = self.pending_search.take() else {
            return;
        };
        let token = Arc::downgrade(self.searching.insert(Arc::new(())));
        let store = store::Store(self.library_dir.clone());
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(75))
                .await;
            if token.strong_count() == 0 {
                return;
            }
            let worker = token.clone();
            let hits = cx
                .background_executor()
                .spawn(async move { query.run(&store, || worker.strong_count() == 0) })
                .await;
            if token.strong_count() == 0 {
                return;
            }
            let _ = this.update(cx, |s, cx| {
                s.searching = None;
                let selected = s.results.get(s.cursor).copied();
                s.results = hits;
                s.cursor = selected
                    .and_then(|i| s.results.iter().position(|&n| n == i))
                    .unwrap_or(0);
                s.scroll_results();
                cx.notify();
            });
        })
        .detach();
    }
    fn run(&mut self, c: Cmd, cx: &mut Context<Self>) {
        if (self.mode.prompt() && c != Cmd::Quit)
            || matches!(self.busy, Busy::Dialog | Busy::Stopping)
        {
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
                self.edit_view();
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
            Cmd::Search => {
                if self.manual() && self.save_timer.is_some() {
                    self.checkpoint();
                }
                self.mode(Mode::Search, "")
            }
            Cmd::Palette => self.open_menu(Menu::All),
            Cmd::Headings => self.open_menu(Menu::Headings),
            Cmd::TableMenu => self.open_menu(Menu::Table),
            Cmd::Grid(action) => {
                if !self.locked() {
                    let doc = self.document();
                    if let Some(table) = doc
                        .tables
                        .iter()
                        .find(|t| t.contains(&self.body.text, self.body.head))
                    {
                        table.apply(&mut self.body, action);
                        self.changed(cx);
                        self.reveal = true;
                    }
                }
            }
            Cmd::Rename => {
                let name = self.proposed_name();
                if self.current().is_none() && self.dirty {
                    self.flush(cx);
                }
                self.mode(Mode::Rename, &name)
            }
            Cmd::Duplicate => self.queue(Action::Duplicate, cx),
            Cmd::Delete => {
                if self.current().is_some() || self.dirty {
                    self.mode(Mode::Delete, "")
                }
            }
            Cmd::Quit => self.shutdown(Request::Quit, cx),
            Cmd::Discard => self.mode(Mode::Discard, ""),
            Cmd::Hide => self.hide(cx),
            Cmd::Sidebar => {
                self.session.sidebar = !self.session.sidebar;
                self.persist()
            }
            Cmd::Pin => {
                if self.native.pin(!self.session.pinned) {
                    self.session.pinned = !self.session.pinned;
                    let pinned = self.session.pinned;
                    cx.defer(move |cx| view::pin_preferences(cx, pinned));
                    self.persist()
                } else {
                    self.error = Some(i18n::t(Key::ErrWindowLevel).to_owned())
                }
            }
            Cmd::Settings => cx.defer(view::open_preferences),
            Cmd::Folder => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg(&self.library_dir)
                    .spawn()
                {
                    self.error = Some(e.to_string())
                }
            }
            Cmd::Preview => {
                if self.view_mode == MarkdownView::Preview {
                    self.edit_view();
                } else {
                    self.set_view(MarkdownView::Preview);
                }
            }
            Cmd::Check
            | Cmd::Heading(_)
            | Cmd::Bullet
            | Cmd::Bold
            | Cmd::Italic
            | Cmd::Code
            | Cmd::Link
            | Cmd::Table => {
                if !self.locked() {
                    self.edit_view();
                    if !self.markdown() {
                        self.mode(Mode::Convert(c), "");
                    } else if c == Cmd::Link
                        && let Some(link) = self.live.link(self.body.head)
                    {
                        self.body.select(link.url.clone());
                        self.reveal = true;
                    } else {
                        c.format(&mut self.body);
                        self.changed(cx);
                        self.reveal = true;
                    }
                }
            }
        }
        cx.notify()
    }
    fn accept(&mut self, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Convert(cmd) => {
                self.mode(Mode::Write, "");
                self.pending.push_front(Action::Convert(cmd));
                self.pump(cx)
            }
            Mode::Discard => {
                self.mode(Mode::Write, "");
                if let Some(i) = self.active
                    && self.manual()
                {
                    self.notes[i].draft = None;
                    if self.notes[i].scratch {
                        self.notes.remove(i);
                        self.select((!self.notes.is_empty()).then_some(0));
                    } else {
                        self.select(Some(i));
                    }
                    self.checkpoint();
                }
                self.pump(cx);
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
