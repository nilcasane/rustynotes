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

fn start() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let language = args
        .windows(2)
        .find(|pair| pair[0] == "--lang")
        .map(|pair| pair[1].as_str());
    i18n::apply("auto", None, language);
    if args.iter().any(|a| a == "--help" || a == "-h") {
        windows::message(&i18n::fmt(
            i18n::Key::CliHelp,
            &[("version", env!("CARGO_PKG_VERSION"))],
        ));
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
        return Err(i18n::t(i18n::Key::CliNotRunning).to_owned());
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
    launch.look_path = look::host_path().or_else(look::default_path);
    let look = launch
        .look_path
        .as_deref()
        .and_then(look::Look::read)
        .unwrap_or_else(config::legacy_look);
    i18n::apply(
        &settings.language,
        look.language.as_deref(),
        launch.lang.as_deref(),
    );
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
            windows::message(&i18n::fmt(
                i18n::Key::CliOpenFailed,
                &[("error", &e.to_string())],
            ));
            cx.quit()
        }
    });
    Ok(())
}
