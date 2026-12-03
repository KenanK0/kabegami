//! The tray icon and its menu: Kabegami's only control until the palette (step 4) and the
//! interface (step 5) arrive.

use std::sync::mpsc::Sender;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Wry};

use crate::engine::Command;
use crate::i18n::t;

/// What the engine updates in the tray. Tauri's handles can be used from any thread.
#[derive(Clone)]
pub struct TrayHandles {
    icon: TrayIcon<Wry>,
    favourite: CheckMenuItem<Wry>,
    pause: CheckMenuItem<Wry>,
}

impl TrayHandles {
    pub fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(text));
    }

    pub fn set_favourite(&self, on: bool) {
        let _ = self.favourite.set_checked(on);
    }

    pub fn set_paused(&self, on: bool) {
        let _ = self.pause.set_checked(on);
    }
}

pub fn build(
    app: &AppHandle,
    commands: Sender<Command>,
    shortcut: &str,
) -> tauri::Result<TrayHandles> {
    let item = |id: &str| MenuItem::with_id(app, id, t(id), true, None::<&str>);
    let next = item("next")?;
    let previous = item("previous")?;
    let favourite =
        CheckMenuItem::with_id(app, "favourite", t("favourite"), true, false, None::<&str>)?;
    let ban = item("ban")?;
    let info = item("info")?;
    let pause = CheckMenuItem::with_id(app, "pause", t("pause"), true, false, None::<&str>)?;
    let download = item("download")?;
    let open = item("open")?;
    // The shortcut is shown next to it, the way Windows writes it.
    let palette = MenuItem::with_id(
        app,
        "palette",
        format!("{}\t{}", t("palette"), shortcut.replace("Super", "Win")),
        true,
        None::<&str>,
    )?;
    let quit = item("quit")?;
    let separator = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &next,
            &previous,
            &separator()?,
            &favourite,
            &ban,
            &info,
            &separator()?,
            &pause,
            &download,
            &separator()?,
            &palette,
            &open,
            &quit,
        ],
    )?;

    let icon = TrayIconBuilder::with_id("main")
        .icon(
            app.default_window_icon()
                .cloned()
                .expect("the app has an icon"),
        )
        .tooltip("Kabegami")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(move |app, event| {
            let command = match event.id().as_ref() {
                "next" => Command::Navigate(1),
                "previous" => Command::Navigate(-1),
                "favourite" => Command::ToggleFavourite { screen: None },
                "ban" => Command::Ban {
                    screen: None,
                    why: None,
                    undoable: false,
                },
                "palette" => return crate::palette::toggle(app),
                "info" => Command::Info,
                "pause" => Command::TogglePause,
                "download" => Command::DownloadNow,
                "open" => return crate::show_main_window(app),
                "quit" => return app.exit(0),
                _ => return,
            };
            let _ = commands.send(command);
        })
        .build(app)?;

    Ok(TrayHandles {
        icon,
        favourite,
        pause,
    })
}
