//! When something goes badly wrong: it is written down, and the user is told. Without this, a
//! release build (which has no console) would just vanish.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::i18n::t;

const FILE: &str = "crash.log";

/// From now on, panics are written to `crash.log` (and to the day's log).
pub fn install(logs: &Path) {
    let file = logs.join(FILE);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let text = format!(
            "{} Kabegami {} [{}] {info}\n{}\n",
            chrono::Local::now().to_rfc3339(),
            env!("CARGO_PKG_VERSION"),
            thread.name().unwrap_or("?"),
            std::backtrace::Backtrace::force_capture(),
        );
        append(&file, &text);
        tracing::error!("Panic: {info}");
        previous(info);
    }));
}

fn append(file: &PathBuf, text: &str) {
    let opened = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file);
    if let Ok(mut f) = opened {
        let _ = f.write_all(text.as_bytes());
    }
}

/// Tells the user why Kabegami has to stop, and where the details are, then stops it.
pub fn fatal(logs: &Path, problem: &str) -> ! {
    tracing::error!("Stopping: {problem}");
    append(
        &logs.join(FILE),
        &format!("{} {problem}\n", chrono::Local::now().to_rfc3339()),
    );
    message(&format!(
        "{problem}\n\n{} {}",
        t("see_logs"),
        logs.display()
    ));
    std::process::exit(1);
}

#[cfg(windows)]
fn message(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};
    // SAFETY: a plain message box, with strings that outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            w!("Kabegami"),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Works from any thread, and even when the app itself cannot show anything.
#[cfg(target_os = "macos")]
fn message(text: &str) {
    let shown = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", "on run argv"])
        .args([
            "-e",
            r#"display alert "Kabegami" message (item 1 of argv) as critical"#,
        ])
        .args(["-e", "end run", text])
        .status();
    if shown.is_err() {
        eprintln!("{text}");
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn message(text: &str) {
    eprintln!("{text}");
}
