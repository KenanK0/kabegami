//! Starting with the system, for the current user only: the entry is in the user's own part of the
//! registry, even when the app runs as administrator, so it concerns nobody else and the
//! uninstaller can remove it.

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
    os::write(app, &command(exe, arg))
}

pub fn disable(app: &str) -> Result<(), DesktopError> {
    os::remove(app)?;
    os::unblock(app)
}

/// Quoted: the path may have spaces, as in `C:\Users\Jane Doe`.
fn command(exe: &Path, arg: &str) -> String {
    format!("\"{}\" {arg}", exe.display())
}

#[cfg(windows)]
mod os {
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

    pub fn write(app: &str, command: &str) -> Result<(), DesktopError> {
        CURRENT_USER
            .create(RUN)
            .and_then(|key| key.set_string(app, command))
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

#[cfg(not(windows))]
mod os {
    use crate::DesktopError;

    pub fn write(_app: &str, _command: &str) -> Result<(), DesktopError> {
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
