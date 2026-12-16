//! Kabegami's desktop app: wires the engine (`kabegami-core`) and the platform layer
//! (`kabegami-desktop`) to the tray, the windows and the scheduler.
//!
//! It lives in the tray. The main window is created only when asked for, and destroyed when
//! closed, so the app stays light at rest. Launched with `--hidden` (at sign-in), it shows no
//! window at all.

mod crash;
mod engine;
mod first_run;
mod i18n;
mod palette;
mod paths;
mod protocol;
mod shell;
mod shortcut;
mod tray;
mod update;
mod window;

use std::sync::mpsc;

use engine::{Command, Engine};
use kabegami_desktop::Watcher;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::paths::Paths;
use crate::shell::AppShell;

/// Launched at sign-in: no window.
fn hidden() -> bool {
    std::env::args().skip(1).any(|arg| arg == shell::HIDDEN)
}

/// The main window's label.
pub const MAIN: &str = "main";

/// Shows the main window, creating it if it was closed.
pub fn show_main_window(app: &AppHandle) {
    in_the_dock(app, true);
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let page = format!("index.html?lang={}", i18n::lang());
    let built = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App(page.into()))
        .title("Kabegami")
        .inner_size(1200.0, 800.0)
        .min_inner_size(720.0, 480.0)
        .build();
    if let Err(err) = built {
        tracing::error!("Cannot open the main window: {err}");
    }
}

/// On a Mac, Kabegami is in the Dock and has a menu only while its window is open.
#[cfg(target_os = "macos")]
fn in_the_dock(app: &AppHandle, shown: bool) {
    let policy = match shown {
        true => tauri::ActivationPolicy::Regular,
        false => tauri::ActivationPolicy::Accessory,
    };
    if let Err(err) = app.set_activation_policy(policy) {
        tracing::warn!("Cannot change the Dock: {err}");
    }
    if shown {
        // The palette hides the whole app when it closes.
        let _ = app.show();
        kabegami_desktop::macos::redraw_menu();
    }
}

#[cfg(not(target_os = "macos"))]
fn in_the_dock(_app: &AppHandle, _shown: bool) {}

/// Logs go to the `logs` folder of the app's data (one file a day, the last 7 kept), and to the console in
/// debug builds.
fn init_logging(paths: &Paths) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    use tracing_subscriber::prelude::*;
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,kabegami_lib=debug,kabegami_desktop=debug".into());
    let appender = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("kabegami")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&paths.logs)
        .ok()?;
    let (file, guard) = tracing_appender::non_blocking(appender);
    let console =
        cfg!(debug_assertions).then(|| tracing_subscriber::fmt::layer().with_target(false));
    tracing_subscriber::registry()
        .with(filter)
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(file),
        )
        .with(console)
        .init();
    Some(guard)
}

/// Keeps what must live as long as the app.
struct Running {
    _log_guard: Option<tracing_appender::non_blocking::WorkerGuard>,
    _watcher: Option<Watcher>,
}

fn setup(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let hidden = hidden();
    let paths = app.state::<Paths>().inner().clone();
    let log_guard = init_logging(&paths);
    crash::install(&paths.logs);
    tracing::info!(
        "Kabegami {} starting{}",
        env!("CARGO_PKG_VERSION"),
        if hidden { " (hidden)" } else { "" }
    );

    let startup = first_run::load_or_create(&paths)?;
    i18n::set(startup.settings.language.as_deref());
    for problem in startup.settings.validate() {
        tracing::warn!("Setting to fix: {problem}");
    }

    // Start with the system, as the settings say (not before the first run asked). Every launch
    // points the entry at this exe, wherever it was moved or installed (a debug build registers
    // the debug exe).
    if !startup.settings.setup_pending {
        shell::refresh_autostart(startup.settings.start_with_system);
    }

    let (tx, rx) = mpsc::channel::<Command>();
    let shortcut = startup.settings.shortcuts.palette.clone();
    let tray = tray::build(app, tx.clone(), &shortcut)?;
    let hub = palette::Hub::new(app.clone());
    app.manage(hub.clone());
    app.manage(palette::EngineInbox(tx.clone()));
    app.manage(palette::LibraryPaths {
        db: paths.db.clone(),
        thumbs: paths.thumbs.clone(),
        images_dir: std::sync::Mutex::new(first_run::images_dir(&startup.settings, &paths)),
    });
    app.manage(window::PreviewRun::default());
    app.manage(update::Found::default());
    let shell = AppShell {
        app: app.clone(),
        tray,
        hub,
    };
    let engine = Engine::new(
        Box::new(shell),
        kabegami_desktop::platform(),
        paths.clone(),
        startup.settings,
        tx.clone(),
    )?;
    std::thread::Builder::new()
        .name("kabegami-engine".into())
        .spawn({
            let logs = paths.logs.clone();
            move || {
                let run = std::panic::AssertUnwindSafe(|| engine.run(rx));
                if std::panic::catch_unwind(run).is_err() {
                    // Without its engine, Kabegami would stay in the tray doing nothing.
                    crash::fatal(&logs, i18n::t("crashed"));
                }
            }
        })?;

    let events = tx.clone();
    let watcher = kabegami_desktop::platform()
        .watch(Box::new(move |event| {
            let _ = events.send(Command::System(event));
        }))
        .map_err(|err| tracing::warn!("System events are not available: {err}"))
        .ok();

    app.manage(Running {
        _log_guard: log_guard,
        _watcher: watcher,
    });

    // The palette is made now, hidden, so the shortcut shows it at once.
    palette::create(app)?;
    if let Err(err) = app.global_shortcut().register(shortcut.as_str()) {
        tracing::warn!("Cannot use the shortcut {shortcut}: {err}");
        let body = format!(
            "{} ({})",
            i18n::t("shortcut_taken"),
            shortcut::shown(&shortcut)
        );
        shell::notify(app, &body);
    }
    if startup.recovered {
        shell::notify(app, i18n::t("settings_recovered"));
    }

    update::watch(app);
    if hidden {
        in_the_dock(app, false);
    } else {
        show_main_window(app);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // First: a second launch only brings the running one forward.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main_window(app)
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        palette::toggle(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            palette::palette_view,
            palette::palette_act,
            palette::palette_info,
            palette::palette_ready,
            palette::palette_hide,
            palette::palette_fit,
            window::app_info,
            window::collection_summary,
            window::collection_pictures,
            window::collection_history,
            window::collection_bans,
            window::collection_act,
            window::tag_search,
            window::work_preview,
            window::work_preview_stop,
            window::settings_get,
            window::settings_update,
            window::pick_folder,
            window::setup_packs,
            window::setup_finish,
            update::update_status,
            update::update_check,
            update::update_install,
        ])
        .setup(|app| {
            i18n::set(None);
            let paths = Paths::new(app.handle())?;
            app.manage(paths.clone());
            if let Err(err) = std::fs::create_dir_all(&paths.logs)
                .map_err(Into::into)
                .and_then(|()| setup(app.handle()))
            {
                crash::fatal(&paths.logs, &format!("{}\n{err}", i18n::t("cannot_start")));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting Kabegami");

    app.run(|app, event| match event {
        // Closing the last window keeps Kabegami running in the tray; only Quit exits.
        RunEvent::ExitRequested {
            api, code: None, ..
        } => api.prevent_exit(),
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Destroyed,
            ..
        } if label == MAIN => in_the_dock(app, false),
        // Opened again from the Applications folder or the Dock.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => show_main_window(app),
        _ => {}
    });
}
