#![windows_subsystem = "windows"]
mod config;
mod document;
mod edit;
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
    if args.iter().any(|a| a == "--help" || a == "-h") {
        windows::message(concat!(
            "RustyNotes ",
            env!("CARGO_PKG_VERSION"),
            "\n\nrustynotes.exe [file ...]\n--create [filename]\n--open <title or path>\n--search <text>\n--settings\n--toggle\n--resident\n--quit"
        ));
        return Ok(());
    }
    let launch = config::parse(args.clone())?;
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
        return Err("The requested RustyNotes profile is not running.".into());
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
    let look = config::rusty_look();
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
            window_background: match (settings.mica, look.backdrop.as_str()) {
                (false, _) | (_, "solid") => WindowBackgroundAppearance::Opaque,
                (_, "micaalt") => WindowBackgroundAppearance::MicaAltBackdrop,
                (_, "acrylic") => WindowBackgroundAppearance::Blurred,
                _ => WindowBackgroundAppearance::MicaBackdrop,
            },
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
            let (native, error) =
                windows::Native::install(handle.hwnd.get() as _, instance, tx, &settings.hotkey)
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
            windows::message(&format!("Could not open RustyNotes: {e}"));
            cx.quit()
        }
    });
    Ok(())
}
