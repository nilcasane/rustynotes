#![windows_subsystem = "windows"]
mod config;
mod document;
mod edit;
mod i18n;
mod look;
mod markdown;
mod restart;
mod search;
mod store;
mod ui;
mod windows;

use config::{Request, Theme};
use gpui::{prelude::*, *};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn main() {
    if let Err(e) = start() {
        if !std::env::args().skip(1).any(|arg| arg == "--uninstall") {
            windows::message(&e);
        }
        std::process::exit(1)
    }
}

fn cli_lang_hint(args: &[String]) -> Option<String> {
    let mut found = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if let Some(value) = arg.strip_prefix("--lang=") {
            found = Some(value.to_owned());
        } else if arg == "--lang"
            && let Some(value) = iter.next().filter(|s| !s.starts_with("--"))
        {
            found = Some(value.clone());
        }
    }
    found
}

fn start() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let look_path = look::host_path().or_else(look::default_path);
    let early_look = look_path.as_deref().and_then(look::Look::read);
    let cli_hint = cli_lang_hint(&args);
    i18n::set_lang(i18n::resolve(
        i18n::Language::Auto,
        early_look.as_ref().and_then(|l| l.language.as_deref()),
        cli_hint.as_deref(),
    ));
    if args.iter().any(|a| a == "--help" || a == "-h") {
        windows::message(i18n::strings().help_body);
        return Ok(());
    }
    let mut launch = config::parse(args.clone())?;
    let home = config::home()?;
    let isolated = std::env::var_os("RUSTYNOTES_HOME").is_some();
    let marker = home.join(".startup");
    let instance = windows::acquire(&home, &args, &launch.request);
    let clear_startup = || -> std::io::Result<()> {
        if !isolated && marker.is_file() && windows::remove_startup(&home)? {
            std::fs::remove_file(&marker)?;
        }
        Ok(())
    };
    if launch.request == Request::Uninstall {
        clear_startup().map_err(|e| e.to_string())?;
        return instance.map(|_| ());
    }
    let Some(instance) = instance? else {
        return Ok(());
    };
    if matches!(launch.request, Request::Restart(_)) {
        return Err(i18n::strings().err_profile_not_running.into());
    }
    if launch.request == Request::Quit {
        return Ok(());
    }
    let (settings, session) = config::load(&home)?;
    if !isolated && settings.startup {
        windows::enable_startup(&home).map_err(|e| e.to_string())?;
        std::fs::write(&marker, []).map_err(|e| e.to_string())?
    } else {
        clear_startup().map_err(|e| e.to_string())?;
    }
    launch.look_path = look_path;
    let look = early_look.unwrap_or_else(config::legacy_look);
    i18n::set_lang(i18n::resolve(
        settings.language,
        look.language.as_deref(),
        launch.lang.as_deref(),
    ));
    windows::use_default_picker_session();
    let theme = if settings.theme == Theme::Auto {
        look.theme.or(launch.theme).unwrap_or(Theme::System)
    } else {
        settings.theme
    };
    let resident = launch.request == Request::Resident;
    gpui_platform::application().run(move |cx| {
        let bounds = session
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
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("RustyNotes".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(380.), px(280.))),
            show: !resident,
            focus: !resident,
            window_background: look.background(theme, settings.mica),
            ..Default::default()
        };
        let result = cx.open_window_sync(options, move |w, cx| {
            let RawWindowHandle::Win32(handle) = HasWindowHandle::window_handle(&*w)
                .expect("Windows window")
                .as_raw()
            else {
                unreachable!()
            };
            let (tx, events) = async_channel::unbounded();
            let (native, error) = windows::Native::install(
                handle.hwnd.get() as _,
                instance,
                tx,
                settings.global_key(),
            )
            .unwrap_or_else(|e| {
                windows::message(&e);
                std::process::exit(1)
            });
            if resident && error.is_some() {
                native.show(true)
            }
            let init = ui::Init {
                native,
                home,
                settings,
                session,
                look,
                theme,
                error,
                launch,
                events,
            };
            cx.new(|cx| ui::Notes::new(init, w, cx))
        });
        if let Err(e) = result {
            windows::message(&i18n::fmt_open_failed(e));
            cx.quit()
        }
    });
    Ok(())
}
