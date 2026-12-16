//! Starting with the system, for the current user only.
//!
//! - Windows: an entry in the user's own part of the registry, even when the app runs as
//!   administrator, so it concerns nobody else and the uninstaller can remove it.
//! - macOS: a launch agent in the user's library.

use std::path::Path;

use crate::DesktopError;

/// The user asked for it: starts `exe` with `arg` when they sign in, even if they had blocked it
/// in the Task Manager before.
pub fn enable(app: &str, exe: &Path, arg: &str) -> Result<(), DesktopError> {
    refresh(app, exe, arg)?;
    os::unblock(app)
}

/// Points the entry at `exe`, wherever it was moved or installed, and leaves the Task Manager's
/// choice alone.
pub fn refresh(app: &str, exe: &Path, arg: &str) -> Result<(), DesktopError> {
    os::write(app, exe, arg)
}

pub fn disable(app: &str) -> Result<(), DesktopError> {
    os::remove(app)?;
    os::unblock(app)
}

/// Quoted: the path may have spaces, as in `C:\Users\Jane Doe`.
#[cfg(any(windows, test))]
fn command(exe: &Path, arg: &str) -> String {
    format!("\"{}\" {arg}", exe.display())
}

/// The launch agent's file, for macOS.
#[cfg(any(target_os = "macos", test))]
fn launch_agent(exe: &Path, arg: &str) -> String {
    let text = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
  <key>ProcessType</key>
  <string>Interactive</string>
</dict>
</plist>
"#,
        text(&exe.to_string_lossy()),
        text(arg)
    )
}

/// The launch agent's name, and its file's.
#[cfg(any(target_os = "macos", test))]
const LABEL: &str = "io.github.kenank0.kabegami";

/// An app opened from its disk image, or that macOS runs from a hidden copy because it was not
/// moved to Applications: it will not be there at the next sign-in.
#[cfg(any(target_os = "macos", test))]
fn not_installed(exe: &Path) -> bool {
    let exe = exe.to_string_lossy();
    exe.starts_with("/Volumes/") || exe.contains("/AppTranslocation/")
}

#[cfg(target_os = "macos")]
mod os {
    use std::path::{Path, PathBuf};

    use crate::DesktopError;

    fn file() -> Result<PathBuf, DesktopError> {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| DesktopError::Os("no home folder".to_string()))?;
        Ok(PathBuf::from(home)
            .join("Library/LaunchAgents")
            .join(format!("{}.plist", super::LABEL)))
    }

    fn failed(path: &Path, err: std::io::Error) -> DesktopError {
        DesktopError::Os(format!("{}: {err}", path.display()))
    }

    pub fn write(_app: &str, exe: &Path, arg: &str) -> Result<(), DesktopError> {
        if super::not_installed(exe) {
            return Err(DesktopError::Os(
                "Kabegami is not in the Applications folder".to_string(),
            ));
        }
        let path = file()?;
        let agent = super::launch_agent(exe, arg);
        // Left alone when it is right: macOS tells the user about every change.
        if std::fs::read_to_string(&path).is_ok_and(|now| now == agent) {
            return Ok(());
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|err| failed(folder, err))?;
        }
        std::fs::write(&path, agent).map_err(|err| failed(&path, err))
    }

    pub fn remove(_app: &str) -> Result<(), DesktopError> {
        let path = file()?;
        match std::fs::remove_file(&path) {
            Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(failed(&path, err)),
            _ => Ok(()),
        }
    }

    /// The user's choice in System Settings is not in the app's hands.
    pub fn unblock(_app: &str) -> Result<(), DesktopError> {
        Ok(())
    }
}

#[cfg(windows)]
mod os {
    use std::path::Path;

    use windows_registry::CURRENT_USER;

    use crate::DesktopError;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where the Task Manager remembers what the user blocked.
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    /// `ERROR_FILE_NOT_FOUND`, as an `HRESULT`.
    const NOT_FOUND: i32 = 0x8007_0002_u32 as i32;

    fn os(err: windows::core::Error) -> DesktopError {
        DesktopError::Os(err.message())
    }

    pub fn write(app: &str, exe: &Path, arg: &str) -> Result<(), DesktopError> {
        CURRENT_USER
            .create(RUN)
            .and_then(|key| key.set_string(app, super::command(exe, arg)))
            .map_err(os)
    }

    pub fn remove(app: &str) -> Result<(), DesktopError> {
        remove_value(RUN, app)
    }

    pub fn unblock(app: &str) -> Result<(), DesktopError> {
        remove_value(APPROVED, app)
    }

    fn remove_value(path: &str, app: &str) -> Result<(), DesktopError> {
        let removed = CURRENT_USER
            .options()
            .read()
            .write()
            .open(path)
            .and_then(|key| key.remove_value(app));
        match removed {
            Err(err) if err.code().0 != NOT_FOUND => Err(os(err)),
            _ => Ok(()),
        }
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod os {
    use std::path::Path;

    use crate::DesktopError;

    pub fn write(_app: &str, _exe: &Path, _arg: &str) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }

    pub fn remove(_app: &str) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }

    pub fn unblock(_app: &str) -> Result<(), DesktopError> {
        Err(DesktopError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_spaces_stays_one_path() {
        let exe = Path::new(r"C:\Users\Jane Doe\kabegami.exe");
        assert_eq!(
            command(exe, "--hidden"),
            r#""C:\Users\Jane Doe\kabegami.exe" --hidden"#
        );
    }

    #[test]
    fn the_launch_agent_starts_the_app_hidden() {
        let agent = launch_agent(
            Path::new("/Applications/Tom & Co/Kabegami.app/Contents/MacOS/kabegami"),
            "--hidden",
        );
        assert!(agent.contains(
            "<string>/Applications/Tom &amp; Co/Kabegami.app/Contents/MacOS/kabegami</string>"
        ));
        assert!(agent.contains("<string>--hidden</string>"));
        assert!(agent.contains(&format!("<string>{LABEL}</string>")));
    }

    #[test]
    fn an_app_that_was_not_installed_does_not_start_with_the_mac() {
        for exe in [
            "/Volumes/Kabegami/Kabegami.app/Contents/MacOS/kabegami",
            "/private/var/folders/x/T/AppTranslocation/1-2/d/Kabegami.app/Contents/MacOS/kabegami",
        ] {
            assert!(not_installed(Path::new(exe)), "{exe}");
        }
        let exe = "/Applications/Kabegami.app/Contents/MacOS/kabegami";
        assert!(!not_installed(Path::new(exe)));
    }

    /// With an entry of its own, so the installed app's is not touched.
    #[cfg(windows)]
    #[test]
    fn the_entry_comes_and_goes_for_this_user_only() {
        use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
        const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
        let app = format!("Kabegami test {}", std::process::id());
        let read =
            |root: &windows_registry::Key| root.open(RUN).and_then(|key| key.get_string(&app)).ok();
        let exe = Path::new(r"C:\nowhere\kabegami.exe");

        enable(&app, exe, "--hidden").unwrap();
        let written = read(CURRENT_USER);
        let for_everyone = read(LOCAL_MACHINE);
        disable(&app).unwrap();

        assert_eq!(
            written.as_deref(),
            Some(r#""C:\nowhere\kabegami.exe" --hidden"#)
        );
        assert_eq!(for_everyone, None);
        assert_eq!(read(CURRENT_USER), None);
        disable(&app).expect("removing it twice is fine");
    }
}
