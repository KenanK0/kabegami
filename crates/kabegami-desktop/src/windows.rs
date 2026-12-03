//! Windows 10 and 11, through the shell's `IDesktopWallpaper` COM interface, which knows each
//! screen by a stable device path and can give each one its own wallpaper.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RegSetKeyValueW};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{
    DSS_SLIDESHOW, DWPOS_FILL, DWPOS_SPAN, DesktopWallpaper, IDesktopWallpaper,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PBT_APMRESUMEAUTOMATIC, PostThreadMessageW, RegisterClassW, SPI_SETDESKWALLPAPER,
    SPIF_SENDWININICHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW, TranslateMessage,
    WINDOW_EX_STYLE, WM_DISPLAYCHANGE, WM_POWERBROADCAST, WM_QUIT, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_OVERLAPPED, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::transition::Develop;
use crate::windows_overlay::Overlay;
use crate::{Conditions, Desktop, DesktopError, Monitor, SystemEvent, Watcher};

/// How long the last frame stays up after the change, while the desktop repaints underneath.
const HOLD: Duration = Duration::from_millis(250);

pub struct WindowsDesktop;

fn os(err: windows::core::Error) -> DesktopError {
    DesktopError::Os(err.message())
}

/// COM for the current thread, for as long as the guard lives. If the thread already runs COM
/// in another mode (Tauri's main thread does), that one is used as it is.
struct Com {
    owned: bool,
}

impl Com {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self { owned: hr.is_ok() }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            unsafe { CoUninitialize() };
        }
    }
}

fn shell_wallpaper() -> Result<IDesktopWallpaper, DesktopError> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }.map_err(os)
}

/// Copies a string the shell allocated, then frees it.
fn take(text: PWSTR) -> String {
    let value = unsafe { text.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    value
}

fn absolute(image: &Path) -> Result<PathBuf, DesktopError> {
    std::path::absolute(image).map_err(|e| DesktopError::Os(format!("{}: {e}", image.display())))
}

impl Desktop for WindowsDesktop {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        let _com = Com::init();
        let shell = shell_wallpaper()?;
        let count = unsafe { shell.GetMonitorDevicePathCount() }.map_err(os)?;
        let mut monitors = Vec::new();
        for index in 0..count {
            let id = take(unsafe { shell.GetMonitorDevicePathAt(index) }.map_err(os)?);
            // Screens Windows remembers but that are unplugged have no rectangle.
            let Ok(rect) = (unsafe { shell.GetMonitorRECT(&HSTRING::from(id.as_str())) }) else {
                continue;
            };
            monitors.push(Monitor {
                id,
                width: (rect.right - rect.left).max(0) as u32,
                height: (rect.bottom - rect.top).max(0) as u32,
                x: rect.left,
                y: rect.top,
            });
        }
        Ok(monitors)
    }

    fn set_wallpapers(&self, pictures: &[(String, PathBuf)]) -> Result<(), DesktopError> {
        let _com = Com::init();
        let shell = shell_wallpaper()?;
        unsafe { shell.SetPosition(DWPOS_FILL) }.map_err(os)?;
        for (monitor, image) in pictures {
            let image = absolute(image)?;
            unsafe {
                shell.SetWallpaper(
                    &HSTRING::from(monitor.as_str()),
                    &HSTRING::from(image.as_path()),
                )
            }
            .map_err(os)?;
        }
        Ok(())
    }

    fn set_wallpapers_with_transition(
        &self,
        pictures: &[(String, PathBuf)],
        duration: Duration,
    ) -> Result<(), DesktopError> {
        let overlay = match transition_scenes(pictures) {
            Ok(scenes) if !scenes.is_empty() => Overlay::show(scenes)
                .inspect_err(|err| tracing::debug!("No transition: {err}"))
                .ok(),
            Ok(_) => None,
            Err(err) => {
                tracing::debug!("No transition: {err}");
                None
            }
        };
        // The real change happens under the overlay, which still shows the old wallpapers.
        let changed = self.set_wallpapers(pictures);
        if let Some(mut overlay) = overlay
            && changed.is_ok()
        {
            overlay.play(duration);
            overlay.hold(HOLD);
        }
        changed
    }

    fn set_span(&self, image: &Path) -> Result<(), DesktopError> {
        let _com = Com::init();
        let shell = shell_wallpaper()?;
        let image = absolute(image)?;
        unsafe { shell.SetPosition(DWPOS_SPAN) }.map_err(os)?;
        // No monitor id: the same picture for all of them.
        unsafe { shell.SetWallpaper(PCWSTR::null(), &HSTRING::from(image.as_path())) }.map_err(os)
    }

    fn slideshow_on(&self) -> Result<bool, DesktopError> {
        let _com = Com::init();
        let shell = shell_wallpaper()?;
        let status = unsafe { shell.GetStatus() }.map_err(os)?;
        Ok(status.0 & DSS_SLIDESHOW.0 != 0)
    }

    /// `IDesktopWallpaper` cannot stop the slideshow: setting a wallpaper through it leaves the
    /// slideshow running, and it soon puts its own pictures back. The classic
    /// `SystemParametersInfo` call stops it, like choosing "Picture" in Settings does. Settings
    /// also writes `BackgroundType = 0` (picture), so the slideshow does not restart at the next
    /// sign-in; that is done here too.
    fn stop_slideshow(&self, image: &Path) -> Result<(), DesktopError> {
        let image = HSTRING::from(absolute(image)?.as_path());
        unsafe {
            SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                Some(image.as_ptr() as *mut _),
                SPIF_UPDATEINIFILE | SPIF_SENDWININICHANGE,
            )
        }
        .map_err(os)?;
        let picture: u32 = 0;
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers"),
                w!("BackgroundType"),
                REG_DWORD.0,
                Some(std::ptr::from_ref(&picture).cast()),
                size_of::<u32>() as u32,
            )
        };
        status.ok().map_err(os)
    }

    fn conditions(&self) -> Conditions {
        let mut power = SYSTEM_POWER_STATUS::default();
        let battery_saver =
            unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
        Conditions {
            battery_saver,
            metered: metered().unwrap_or(false),
        }
    }

    fn watch(&self, on_event: Box<dyn Fn(SystemEvent) + Send>) -> Result<Watcher, DesktopError> {
        let (ready, started) = mpsc::channel::<Result<u32, DesktopError>>();
        std::thread::Builder::new()
            .name("kabegami-system-events".into())
            .spawn(move || run_event_window(on_event, ready))
            .map_err(|e| DesktopError::Os(e.to_string()))?;
        let thread = started
            .recv()
            .map_err(|e| DesktopError::Os(e.to_string()))??;
        Ok(Watcher::new(move || {
            let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }))
    }
}

/// For each screen that changes, its rectangle and its transition from the wallpaper it shows
/// now. Screens whose current wallpaper cannot be read change without one.
fn transition_scenes(
    pictures: &[(String, PathBuf)],
) -> Result<Vec<(windows::Win32::Foundation::RECT, Develop)>, DesktopError> {
    let _com = Com::init();
    let shell = shell_wallpaper()?;
    // The frames are drawn the way "fill" shows a picture; any other layout would jump.
    if unsafe { shell.GetPosition() }.map_err(os)? != DWPOS_FILL {
        return Err(DesktopError::Os(
            "the wallpaper is not shown in fill mode".into(),
        ));
    }
    let mut jobs = Vec::new();
    for (monitor, image) in pictures {
        let id = HSTRING::from(monitor.as_str());
        let Ok(rect) = (unsafe { shell.GetMonitorRECT(&id) }) else {
            continue;
        };
        let current = match unsafe { shell.GetWallpaper(&id) } {
            Ok(path) => PathBuf::from(take(path)),
            Err(_) => continue,
        };
        let (width, height) = (
            (rect.right - rect.left) as u32,
            (rect.bottom - rect.top) as u32,
        );
        if !current.as_os_str().is_empty() && width > 0 && height > 0 {
            jobs.push((monitor, rect, current, image, width, height));
        }
    }
    // Decoding and scaling take most of a second per screen: one thread each.
    let scenes = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|(monitor, rect, current, image, width, height)| {
                let handle = scope.spawn(move || Develop::open(&current, image, width, height));
                (monitor, rect, handle)
            })
            .collect();
        handles
            .into_iter()
            .filter_map(|(monitor, rect, handle)| match handle.join() {
                Ok(Ok(develop)) => Some((rect, develop)),
                Ok(Err(err)) => {
                    tracing::debug!("No transition on {monitor}: {err}");
                    None
                }
                Err(_) => None,
            })
            .collect()
    });
    Ok(scenes)
}

/// A connection is metered when Windows says data costs money (a fixed or per-use plan, roaming,
/// or over the plan's limit). Offline counts as not metered.
fn metered() -> windows::core::Result<bool> {
    let profile = NetworkInformation::GetInternetConnectionProfile()?;
    let cost = profile.GetConnectionCost()?;
    let kind = cost.NetworkCostType()?;
    Ok(kind == NetworkCostType::Fixed
        || kind == NetworkCostType::Variable
        || cost.Roaming()?
        || cost.OverDataLimit()?)
}

type OnEvent = Box<dyn Fn(SystemEvent) + Send>;

thread_local! {
    static ON_EVENT: RefCell<Option<OnEvent>> = const { RefCell::new(None) };
}

/// A hidden top-level window (message-only windows do not receive broadcasts such as
/// `WM_DISPLAYCHANGE`), pumping messages until `WM_QUIT`.
fn run_event_window(on_event: OnEvent, ready: mpsc::Sender<Result<u32, DesktopError>>) {
    ON_EVENT.with(|slot| *slot.borrow_mut() = Some(on_event));
    let hwnd = match create_event_window() {
        Ok(hwnd) => hwnd,
        Err(err) => {
            let _ = ready.send(Err(err));
            return;
        }
    };
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    unsafe {
        let _ = WTSUnRegisterSessionNotification(hwnd);
        let _ = DestroyWindow(hwnd);
    }
}

fn create_event_window() -> Result<HWND, DesktopError> {
    let class = w!("KabegamiSystemEvents");
    unsafe {
        let instance = GetModuleHandleW(None).map_err(os)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(event_window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly when a previous watcher already registered the class.
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Kabegami"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(os)?;
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION).map_err(os)?;
        Ok(hwnd)
    }
}

extern "system" fn event_window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let event = match msg {
        WM_WTSSESSION_CHANGE if wparam.0 as u32 == WTS_SESSION_LOCK => Some(SystemEvent::Locked),
        WM_WTSSESSION_CHANGE if wparam.0 as u32 == WTS_SESSION_UNLOCK => {
            Some(SystemEvent::Unlocked)
        }
        WM_DISPLAYCHANGE => Some(SystemEvent::DisplaysChanged),
        WM_POWERBROADCAST if wparam.0 as u32 == PBT_APMRESUMEAUTOMATIC => {
            Some(SystemEvent::Resumed)
        }
        _ => None,
    };
    if let Some(event) = event {
        ON_EVENT.with(|slot| {
            if let Some(on_event) = slot.borrow().as_ref() {
                on_event(event);
            }
        });
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
