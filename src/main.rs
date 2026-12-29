#![windows_subsystem = "windows"]
mod config;
mod document;
mod edit;
mod hibernate;
mod i18n;
mod look;
mod markdown;
mod restart;
mod search;
mod store;
mod ui;
mod windows;

use config::{Request, Theme};
use gpui::QuitMode;

fn main() {
    if let Err(e) = start() {
        if !std::env::args().skip(1).any(|arg| arg == "--uninstall") {
            windows::message(&e);
        }
        std::process::exit(1)
    }
}

fn start() -> Result<(), String> {
    windows::configure_library_search().map_err(|e| e.to_string())?;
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
    let mut resume = None;
    let instance = windows::acquire(&home, &args, &launch.request, &mut resume);
    drop(args);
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
    // Continue with the validated in-memory configuration, even if a separate
    // editor has temporarily locked or partially written settings.toml.
    let (settings, session) = if let Some(state) = &mut resume {
        launch.lang = state.language.take();
        launch.theme = Some(state.theme);
        launch.look_path = state.look.take();
        (
            std::mem::take(&mut state.settings),
            std::mem::take(&mut state.session),
        )
    } else {
        let (settings, session) = config::load(&home)?;
        if !isolated && settings.startup {
            windows::enable_startup(&home).map_err(|e| e.to_string())?;
            std::fs::write(&marker, []).map_err(|e| e.to_string())?
        } else {
            clear_startup().map_err(|e| e.to_string())?;
        }
        (settings, session)
    };
    launch.look_path = launch
        .look_path
        .or_else(look::host_path)
        .or_else(look::default_path);
    windows::use_default_picker_session();
    let (tx, events) = async_channel::unbounded();
    let (native, error) = windows::Native::install(instance, tx, settings.global_key())?;
    if launch.request == Request::Resident && error.is_none() {
        i18n::apply(&settings.language, None, launch.lang.as_deref());
        loop {
            if let Some(pid) = launch.owner.take() {
                windows::watch_owner(pid);
            }
            let next = windows::wait_in_tray(&events)?;
            launch.theme = next.theme.or(launch.theme);
            launch.lang = next.lang.or(launch.lang);
            launch.look_path = next.look_path.or(launch.look_path);
            launch.owner = next.owner;
            launch.request = next.request;
            match launch.request {
                Request::Resident => continue,
                Request::Quit | Request::Restart(_) => return Ok(()),
                Request::Uninstall => return clear_startup().map_err(|e| e.to_string()),
                _ => break,
            }
        }
    }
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
    let theme = if settings.theme == Theme::Auto {
        look.theme.or(launch.theme).unwrap_or(Theme::System)
    } else {
        settings.theme
    };
    let init = ui::Init {
        resume,
        native,
        home,
        settings,
        session,
        look,
        theme,
        error,
    };
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            // Text and monochrome icons can use the same single-channel atlas
            // in each D3D window. Color glyphs still use the color atlas.
            cx.set_text_rendering_mode(gpui::TextRenderingMode::Grayscale);
            ui::Notes::start(init, launch, events, cx)
        });
    Ok(())
}
