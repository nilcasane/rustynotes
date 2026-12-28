use super::*;
use gpui::WindowBackgroundAppearance as Background;
use rf_glass::GlassState;

pub(super) struct GlassWindow {
    hwnd: isize,
    pub(super) ready: bool,
    _monitor: Task<()>,
}

impl Drop for GlassWindow {
    fn drop(&mut self) {
        rf_glass::detach(self.hwnd);
    }
}

impl Notes {
    pub(super) fn dark(&self, w: &Window) -> bool {
        match self.theme {
            Theme::Light => false,
            Theme::Black | Theme::Dark => true,
            _ => matches!(
                w.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        }
    }

    pub(super) fn follow_look(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let Ok((watch, updates)) = windows::watch_look(path) else {
            return;
        };
        self.look_watch = Some(cx.spawn_in(w, async move |this, cx| {
            let _watch = watch;
            while let Ok(look) = updates.recv().await {
                if this
                    .update_in(cx, |app, w, cx| {
                        if app.look == look {
                            return;
                        }
                        if app.settings.theme == Theme::Auto {
                            app.theme = look.theme.unwrap_or(Theme::System);
                        }
                        let lang_changed = app.look.language != look.language;
                        app.look = look;
                        if lang_changed {
                            app.refresh_language(cx);
                        }
                        app.layout = None;
                        app.reveal = true;
                        app.apply_material(w, cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    pub(super) fn apply_material(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let background = self.look.background(self.theme, self.settings.mica);
        if self.look.backdrop != "glass" || background == Background::Opaque {
            self.glass = None;
            w.set_background_appearance(background);
            return;
        }
        let hwnd = self.native.hwnd as isize;
        let dark = self.dark(w);
        rf_glass::set_look(self.look.glass.params());
        if self.glass.is_some() {
            rf_glass::set_dark(hwnd, dark);
            return;
        }
        // Keep Acrylic until the first frame is presented, including on unsupported GPUs.
        w.set_background_appearance(Background::Blurred);
        if !self.native.visible() {
            return;
        }
        if !rf_glass::attach(hwnd, dark) {
            rf_glass::detach(hwnd);
            return;
        }
        rf_glass::set_freezable(hwnd, true);
        let monitor = cx.spawn_in(w, async move |this, cx| {
            // The engine reports device loss asynchronously, without a callback.
            let started = std::time::Instant::now();
            let mut ready = false;
            loop {
                let delay = if ready || started.elapsed() > Duration::from_secs(1) {
                    1000
                } else {
                    40
                };
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let running = match rf_glass::state(hwnd) {
                    GlassState::Starting => continue,
                    GlassState::Running if ready => continue,
                    GlassState::Running => true,
                    GlassState::Failed(_) | GlassState::Off => false,
                };
                if this
                    .update_in(cx, |app, w, cx| {
                        if running {
                            if let Some(glass) = &mut app.glass {
                                glass.ready = true;
                                w.set_background_appearance(Background::Transparent);
                            }
                        } else {
                            app.glass = None;
                            w.set_background_appearance(Background::Blurred);
                        }
                        cx.notify();
                    })
                    .is_err()
                    || !running
                {
                    break;
                }
                ready = true;
            }
        });
        self.glass = Some(GlassWindow {
            hwnd,
            ready: false,
            _monitor: monitor,
        });
    }
}
