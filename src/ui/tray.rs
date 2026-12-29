//! The tray owns the editor model. A GPUI window is a disposable view of it.
use super::*;
use crate::hibernate::{Query, QueryKind};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

impl Notes {
    fn ready_to_hibernate(&self) -> bool {
        self.native.hwnd.is_null()
            && self.busy == Busy::Ready
            && self.pending.is_empty()
            && self.error.is_none()
            && !self.save_failed
            && (!self.dirty || self.manual())
            && (matches!(self.mode, Mode::Write | Mode::Search | Mode::Find)
                || (self.mode == Mode::Palette && self.menu == Menu::All))
            && windows::can_hibernate()
    }

    fn schedule_hibernation(&mut self, cx: &mut Context<Self>) {
        // A short trip to the tray should not cause a process transition.
        // A new command cancels this task and closes any uncommitted pipe.
        self.hibernate_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            let Ok(Some((saved, state))) = this.update(cx, |s, _| {
                if !s.ready_to_hibernate() {
                    return None;
                }
                if s.find_query.len() > 256 * 1024
                    || (s.mode != Mode::Write && s.field.text.len() > 256 * 1024)
                {
                    return None;
                }
                let history = s.body.history()?;
                let query = if s.mode == Mode::Write {
                    None
                } else {
                    // Keep the search field and its selection off disk. Never
                    // transfer an unfinished IME composition or a prompt.
                    Some(Query {
                        kind: match s.mode {
                            Mode::Search => QueryKind::Search,
                            Mode::Find => QueryKind::Find,
                            Mode::Palette => QueryKind::Commands,
                            _ => return None,
                        },
                        history: s.field.history()?,
                        text: s.field.text.to_owned(),
                        anchor: s.field.anchor,
                        head: s.field.head,
                    })
                };
                let snapshot = s.snapshot(false);
                let state = crate::hibernate::Resume {
                    settings: s.settings.clone(),
                    session: s.session.clone(),
                    path: s.current().map(|note| note.path.clone()),
                    blank_files: s
                        .notes
                        .iter()
                        .filter(|n| n.scratch && n.draft.is_none())
                        .map(|n| n.path.clone())
                        .collect(),
                    history,
                    query,
                    last_find: s.find_query.clone(),
                    suggested: s.current().and_then(|note| note.suggested.clone()),
                    view: s.view_mode,
                    last_editor: s.last_editor,
                    language: s.launch_lang.clone(),
                    theme: s.theme,
                    look: s.look_path.clone(),
                };
                let (done, saved) = async_channel::bounded(1);
                s.send(Job::Hibernate(s.session.clone(), snapshot, done));
                Some((saved, state))
            }) else {
                return;
            };
            if saved.recv().await != Ok(true) {
                return;
            }
            let standby = cx
                .background_executor()
                .spawn(async move { crate::hibernate::Standby::prepare(state) })
                .await;
            if let Ok(standby) = standby {
                let _ = this.update(cx, |s, cx| {
                    if s.ready_to_hibernate() && cx.windows().is_empty() && s.native.retire(standby)
                    {
                        s.busy = Busy::Stopping;
                        cx.quit();
                    }
                });
            }
        }));
    }

    pub(super) fn restore_tray(&mut self, state: crate::hibernate::Resume) {
        // Empty scratch documents deliberately have no disk checkpoint.
        for path in state.blank_files {
            if self.index_for_path(&path).is_none() {
                let mut note = Note::scratch(&self.notes, "txt");
                note.title = path.to_string_lossy().into_owned();
                note.path = path.clone();
                note.suggest_from("");
                self.notes.push(note);
                if state.path.as_ref() == Some(&path) {
                    self.active = Some(self.notes.len() - 1);
                    self.load_buffer();
                }
            }
        }
        if self.current().map(|n| &n.path) == state.path.as_ref()
            && self.body.restore_history(state.history)
        {
            self.last_editor = state.last_editor;
            self.set_view(state.view);
            if let Some(i) = self.active {
                self.notes[i].suggested = state.suggested;
            }
            self.find_query = state.last_find;
            // An explicit new launch request takes priority over a saved query.
            if self.mode == Mode::Write
                && self.pending.is_empty()
                && let Some(query) = state.query
            {
                self.mode = match query.kind {
                    QueryKind::Search => Mode::Search,
                    QueryKind::Find => Mode::Find,
                    QueryKind::Commands => Mode::Palette,
                };
                self.field = Buffer::new(&query.text);
                self.field.go(query.anchor, false);
                self.field.go(query.head, true);
                self.field.restore_history(query.history);
            }
        }
    }

    pub fn start(
        init: Init,
        launch: Launch,
        events: async_channel::Receiver<Launch>,
        cx: &mut App,
    ) {
        let model = cx.new(|cx| Self::new(init, cx));
        if !Self::open_editor(&model, launch, true, cx) {
            cx.quit();
            return;
        }

        // Preferences keeps a handle to its editor. If closed while the
        // editor is hidden, the last window is now safe to release.
        let weak = model.downgrade();
        cx.on_window_closed(move |cx, _| {
            if let Some(model) = weak.upgrade() {
                if cx.windows().is_empty() {
                    if model.read(cx).busy != Busy::Stopping {
                        Self::release_graphics(&model, cx);
                    }
                } else {
                    model.update(cx, |s, cx| s.schedule_suspend(cx));
                }
            }
        })
        .detach();

        // One ordered consumer handles all tray, hotkey and IPC requests.
        // Keep the entity (including undo, selection and drafts) alive even
        // when there is no HWND for the editor.
        cx.spawn(async move |cx| {
            while let Ok(launch) = events.recv().await {
                if launch.request != Request::Resident || launch.owner.is_some() {
                    model.update(cx, |s, _| s.hibernate_timer = None);
                }
                if matches!(
                    launch.request,
                    Request::Restart(_) | Request::Quit | Request::Uninstall
                ) {
                    model.update(cx, |s, cx| s.shutdown(launch.request, cx));
                    continue;
                }
                if cx.read_app(|cx| model.read(cx).busy == Busy::Stopping) {
                    continue;
                }
                if let Some(window) = cx.read_app(Self::editor_window) {
                    let _ = window.update(cx, |s, w, cx| s.launch(launch, false, w, cx));
                    continue;
                }
                if launch.request == Request::Resident {
                    if let Some(pid) = launch.owner {
                        windows::watch_owner(pid);
                    }
                    continue;
                }
                let attach = cx.read_app(|cx| {
                    cx.graphical_environment().is_none().then(|| {
                        cx.request_windowing(WindowingRequest::Windowed(
                            GraphicalEnvironment::detect(),
                        ))
                    })
                });
                if let Some(attach) = attach
                    && let Err(e) = attach.await
                {
                    Self::window_error(&e.to_string());
                    continue;
                }
                cx.update(|cx| Self::open_editor(&model, launch, false, cx));
            }
        })
        .detach();
    }

    fn editor_window(cx: &App) -> Option<WindowHandle<Self>> {
        cx.windows().into_iter().find_map(|w| w.downcast::<Self>())
    }

    fn window_error(error: &str) {
        windows::message(&i18n::fmt(Key::CliOpenFailed, &[("error", error)]));
    }

    fn options(&self, cx: &App) -> WindowOptions {
        let bounds = self
            .session
            .bounds
            .and_then(|[x, y, width, height]| {
                if ![x, y, width, height].iter().all(|n| n.is_finite()) {
                    return None;
                }
                let screen = cx
                    .displays()
                    .into_iter()
                    .map(|d| d.bounds())
                    .find(|b| b.contains(&point(px(x + 60.), px(y + 20.))))?;
                let size = size(
                    px(width.max(380.)).min(screen.size.width),
                    px(height.max(280.)).min(screen.size.height),
                );
                let origin = point(
                    px(x).min(screen.right() - size.width).max(screen.left()),
                    px(y).min(screen.bottom() - size.height).max(screen.top()),
                );
                Some(Bounds::new(origin, size))
            })
            .unwrap_or_else(|| Bounds::centered(None, size(px(650.), px(455.)), cx));
        WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("RustyNotes".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(380.), px(280.))),
            show: true,
            focus: true,
            window_background: self.look.background(self.theme, self.settings.mica),
            ..Default::default()
        }
    }

    fn open_editor(model: &Entity<Self>, mut launch: Launch, initial: bool, cx: &mut App) -> bool {
        let options = model.read(cx).options(cx);
        let result = cx.open_window_sync(options, move |w, cx| {
            model.update(cx, |s, cx| {
                s.bind_window(w, cx);
                if launch.look_path.is_none() {
                    launch.look_path = s.look_path.clone();
                }
                // Toggle wakes a suspended editor. It must not immediately hide
                // the new window that GPUI just made visible.
                if matches!(launch.request, Request::Toggle | Request::Hotkey) {
                    launch.request = Request::Show;
                }
                s.launch(launch, initial, w, cx);
                // A launcher may have used STARTF_USESHOWWINDOW with SW_HIDE.
                if !s.native.shown() {
                    s.native.show(true);
                }
            });
            model.clone()
        });
        if let Err(e) = result {
            Self::window_error(&e.to_string());
            return false;
        }
        // Return temporary allocations from device and font initialization.
        // Run once off the UI thread after the first frames, never per edit.
        let delay = cx.background_executor().timer(Duration::from_millis(900));
        cx.background_executor()
            .spawn(async move {
                delay.await;
                windows::release_unused_memory();
            })
            .detach();
        true
    }

    fn track_inactivity(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // Cancel on a quick Alt+Tab. Keep the renderer alive and do not
        // disturb the working set of an active editor or Preferences.
        self.inactive_timer = None;
        if w.is_window_active() {
            return;
        }
        self.inactive_timer = Some(cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update_in(cx, |s, w, cx| {
                if !w.is_window_active()
                    && s.native.shown()
                    && cx.windows().len() == 1
                    && s.busy == Busy::Ready
                    && !s.choosing_file
                    && !s.dragging
                    && s.body.marked.is_none()
                    && s.field.marked.is_none()
                {
                    windows::release_idle_memory();
                }
            });
        }));
    }

    fn bind_window(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(&*w)
            .expect("Windows window")
            .as_raw()
        else {
            unreachable!()
        };
        self.native.hwnd = handle.hwnd.get() as _;
        self.native.apply_window_icons(self.native.hwnd);
        self.native.pin(self.session.pinned);
        self.caption.clear();
        w.focus(&self.focus, cx);
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            let _ = weak.update(cx, |s, cx| s.run(Cmd::window_close(&s.settings), cx));
            // Keep the window alive until the storage worker confirms a clean exit.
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
        self.track_inactivity(w, cx);
        cx.observe_window_activation(w, |s, w, cx| {
            s.track_inactivity(w, cx);
            if !w.is_window_active() {
                s.end_drag(cx);
            }
            if w.is_window_active() && s.session.pinned {
                cx.defer(|cx| view::pin_preferences(cx, true));
            }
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
    }

    pub(super) fn schedule_suspend(&mut self, cx: &mut Context<Self>) {
        if self.native.shown() || self.native.hwnd.is_null() || self.suspend_timer.is_some() {
            return;
        }
        // Keep rapid hide/show cycles warm. No recurring timer runs in the tray.
        self.suspend_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            cx.update(|cx| {
                if this.upgrade().is_none() {
                    return;
                }
                let Some(editor) = Self::editor_window(cx) else {
                    return;
                };
                // Preferences holds a handle to the editor until it closes.
                let can_release = cx.windows().len() == 1;
                let _ = editor.update(cx, |s, w, _| {
                    s.suspend_timer = None;
                    if !can_release
                        || s.native.shown()
                        || s.choosing_file
                        || s.busy != Busy::Ready
                        || !s.pending.is_empty()
                    {
                        return;
                    }
                    s.look_watch = None;
                    s.glass = None;
                    if let Some(preview) = &mut s.preview {
                        preview.release_layouts();
                    }
                    for (index, note) in s.notes.iter_mut().enumerate() {
                        if Some(index) != s.active && !note.deferred {
                            note.unload();
                        }
                    }
                    s.native.hwnd = std::ptr::null_mut();
                    w.remove_window();
                });
            });
        }));
    }

    fn release_graphics(model: &Entity<Self>, cx: &mut App) {
        if !model.read(cx).native.hwnd.is_null() || cx.graphical_environment().is_none() {
            return;
        }
        model.update(cx, |s, cx| s.schedule_hibernation(cx));
        // Windows applies the request synchronously. A failed
        // detach simply leaves the graphics device ready to use.
        let detach = cx.request_windowing(WindowingRequest::Headless);
        cx.spawn(async move |cx| {
            if detach.await.is_ok() {
                // GPUI stops its frame worker asynchronously.
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                if cx.read_app(|cx| cx.windows().is_empty()) {
                    windows::release_unused_memory();
                }
            }
        })
        .detach();
    }
}
