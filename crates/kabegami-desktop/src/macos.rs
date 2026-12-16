//! macOS 12 and later.
//!
//! AppKit's wallpaper calls only touch the Space (virtual desktop) on show, and nothing reaches
//! the others: [`SystemEvent::SpaceChanged`] tells the app to set its wallpapers again when the
//! user moves to another one. The system's own shuffle cannot be seen, but setting a picture
//! stops it.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use image::ImageReader;
use image::codecs::jpeg::JpegEncoder;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{MainThreadMarker, Message};
use objc2_app_kit::{
    NSApplication, NSApplicationDidChangeScreenParametersNotification, NSImageScaling, NSScreen,
    NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceDesktopImageAllowClippingKey, NSWorkspaceDesktopImageScalingKey,
    NSWorkspaceDidWakeNotification,
};
use objc2_core_foundation::{CFRetained, CFUUID};
use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayBounds, CGDisplayCopyDisplayMode, CGDisplayMode, CGError,
    CGGetActiveDisplayList,
};
use objc2_foundation::{
    NSDictionary, NSDistributedNotificationCenter, NSNotification, NSNotificationCenter,
    NSNotificationName, NSNumber, NSOperationQueue, NSProcessInfo, NSString, NSURL, ns_string,
};

use crate::panorama::{self, Place};
use crate::{Conditions, Desktop, DesktopError, Monitor, SystemEvent, Watcher};

pub struct MacDesktop;

/// More screens than any Mac drives.
const MAX_SCREENS: usize = 32;

fn os(what: impl ToString) -> DesktopError {
    DesktopError::Os(what.to_string())
}

// -- the menu bar ---------------------------------------------------------------------------------

/// Draws the app's menu again. When an app that was not in the Dock is opened again, macOS puts it
/// there and to the front, but keeps drawing the menu of the app before it. Giving the menu again
/// is enough, once macOS is done; going through another app and back works too, the Dock does not.
pub fn redraw_menu() {
    later(Duration::from_millis(150), || {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(main);
        if let Some(menu) = app.mainMenu() {
            app.setMainMenu(None);
            app.setMainMenu(Some(&menu));
        }
    });
}

/// Runs `work` on the main thread after a while.
fn later(wait: Duration, work: impl FnOnce() + Send + 'static) {
    if let Ok(when) = DispatchTime::try_from(wait) {
        let _ = DispatchQueue::main().after(when, work);
    }
}

// -- the screens ----------------------------------------------------------------------------------

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: CGDirectDisplayID) -> Option<NonNull<CFUUID>>;
}

struct Display {
    /// The same after a reboot or on another port.
    uuid: String,
    place: Place,
}

impl Display {
    fn monitor(&self) -> Monitor {
        // Where Tauri puts it too: its points, times its own scale.
        let scale = f64::from(self.place.pixels.0) / self.place.width.max(1.0);
        Monitor {
            id: self.uuid.clone(),
            width: self.place.pixels.0,
            height: self.place.pixels.1,
            x: (self.place.x * scale).round() as i32,
            y: (self.place.y * scale).round() as i32,
        }
    }
}

fn uuid_of(display: CGDirectDisplayID) -> Option<String> {
    // SAFETY: a "Create" function: what it returns is ours to release.
    let uuid = unsafe {
        let raw = CGDisplayCreateUUIDFromDisplayID(display)?;
        CFRetained::from_raw(raw)
    };
    CFUUID::new_string(None, Some(&uuid)).map(|text| text.to_string())
}

/// The screens in use, the main one first. Callable from any thread, unlike `NSScreen`.
fn displays() -> Result<Vec<Display>, DesktopError> {
    let mut ids: [CGDirectDisplayID; MAX_SCREENS] = [0; MAX_SCREENS];
    let mut count = 0;
    // SAFETY: the array holds as many ids as announced.
    let err =
        unsafe { CGGetActiveDisplayList(MAX_SCREENS as u32, ids.as_mut_ptr(), &raw mut count) };
    if err != CGError::Success {
        return Err(os(format!("cannot list the screens ({err:?})")));
    }
    Ok(ids[..count as usize]
        .iter()
        .filter_map(|&id| {
            let bounds = CGDisplayBounds(id);
            let mode = CGDisplayCopyDisplayMode(id);
            let pixels = match mode.as_deref() {
                Some(mode) => (
                    CGDisplayMode::pixel_width(Some(mode)) as u32,
                    CGDisplayMode::pixel_height(Some(mode)) as u32,
                ),
                None => (bounds.size.width as u32, bounds.size.height as u32),
            };
            Some(Display {
                uuid: uuid_of(id)?,
                place: Place {
                    x: bounds.origin.x,
                    y: bounds.origin.y,
                    width: bounds.size.width,
                    height: bounds.size.height,
                    pixels,
                },
            })
        })
        .collect())
}

// -- the wallpaper --------------------------------------------------------------------------------

/// Runs `work` on the main thread, where AppKit lives, and waits for it.
fn on_main<T: Send>(work: impl FnOnce(MainThreadMarker) -> T + Send) -> T {
    if let Some(main) = MainThreadMarker::new() {
        // Waiting for the main queue from the main thread would never end.
        return work(main);
    }
    let mut result = None;
    DispatchQueue::main().exec_sync(|| {
        let main = MainThreadMarker::new().expect("the main queue runs on the main thread");
        result = Some(work(main));
    });
    result.expect("the main queue ran the work")
}

fn uuid_of_screen(screen: &NSScreen) -> Option<String> {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))?;
    uuid_of(number.downcast_ref::<NSNumber>()?.unsignedIntValue())
}

fn absolute(image: &Path) -> Result<PathBuf, DesktopError> {
    std::path::absolute(image).map_err(|e| os(format!("{}: {e}", image.display())))
}

/// `(screen's uuid, picture)`: each picture fills its screen.
fn set_pictures(
    pictures: &[(String, PathBuf)],
    main: MainThreadMarker,
) -> Result<(), DesktopError> {
    let workspace = NSWorkspace::sharedWorkspace();
    // What System Settings calls "Fill Screen".
    let scaling = NSNumber::new_usize(NSImageScaling::ScaleProportionallyUpOrDown.0);
    let clipping = NSNumber::new_bool(true);
    // SAFETY: constants of AppKit.
    let keys = unsafe {
        [
            NSWorkspaceDesktopImageScalingKey,
            NSWorkspaceDesktopImageAllowClippingKey,
        ]
    };
    let values: [&AnyObject; 2] = [scaling.as_ref(), clipping.as_ref()];
    let options = NSDictionary::from_slices(&keys, &values);

    for screen in NSScreen::screens(main) {
        let Some(uuid) = uuid_of_screen(&screen) else {
            continue;
        };
        let Some((_, image)) = pictures.iter().find(|(id, _)| *id == uuid) else {
            tracing::debug!("No picture for the screen {uuid}");
            continue;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(&image.to_string_lossy()));
        // SAFETY: the options hold the types that AppKit documents for these keys.
        unsafe { workspace.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) }
            .map_err(|err| os(err.localizedDescription()))?;
    }
    Ok(())
}

/// The wallpaper files macOS says each screen shows, on the Space on show.
pub fn current() -> Vec<(String, PathBuf)> {
    on_main(|main| {
        let workspace = NSWorkspace::sharedWorkspace();
        NSScreen::screens(main)
            .iter()
            .filter_map(|screen| {
                let url = workspace.desktopImageURLForScreen(&screen)?;
                Some((uuid_of_screen(&screen)?, url.path()?.to_string().into()))
            })
            .collect()
    })
}

/// Where the pieces of a panorama go. They must outlive a reboot: the wallpaper is read again.
fn pieces_folder() -> Result<PathBuf, DesktopError> {
    let home = std::env::var_os("HOME").ok_or_else(|| os("no home folder"))?;
    let folder = PathBuf::from(home).join("Library/Caches/io.github.kenank0.kabegami/panorama");
    std::fs::create_dir_all(&folder).map_err(|e| os(format!("{}: {e}", folder.display())))?;
    Ok(folder)
}

fn write_pieces(image: &Path, folder: &Path) -> Result<Vec<(String, PathBuf)>, DesktopError> {
    let picture = ImageReader::open(image)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| os(format!("{}: {e}", image.display())))?
        .decode()
        .map_err(|e| os(format!("{}: {e}", image.display())))?;
    let displays = displays()?;
    let places: Vec<Place> = displays.iter().map(|d| d.place).collect();
    // A new name every time: macOS does not read again a file it already shows.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    displays
        .iter()
        .zip(panorama::cut(&picture, &places))
        .map(|(display, piece)| {
            let path = folder.join(format!("{stamp}-{}.jpg", display.uuid));
            let file =
                std::fs::File::create(&path).map_err(|e| os(format!("{}: {e}", path.display())))?;
            JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 93)
                .encode_image(&piece)
                .map_err(|e| os(format!("{}: {e}", path.display())))?;
            Ok((display.uuid.clone(), path))
        })
        .collect()
}

/// Deletes the pieces of earlier panoramas.
fn clean_pieces(folder: &Path, keep: &[(String, PathBuf)]) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if !keep.iter().any(|(_, kept)| *kept == path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Desktop for MacDesktop {
    fn monitors(&self) -> Result<Vec<Monitor>, DesktopError> {
        Ok(displays()?.iter().map(Display::monitor).collect())
    }

    fn set_wallpapers(&self, pictures: &[(String, PathBuf)]) -> Result<(), DesktopError> {
        let pictures = pictures
            .iter()
            .map(|(id, image)| Ok((id.clone(), absolute(image)?)))
            .collect::<Result<Vec<_>, DesktopError>>()?;
        on_main(|main| set_pictures(&pictures, main))
    }

    fn set_span(&self, image: &Path) -> Result<(), DesktopError> {
        let folder = pieces_folder()?;
        let pieces = write_pieces(image, &folder)?;
        on_main(|main| set_pictures(&pieces, main))?;
        clean_pieces(&folder, &pieces);
        Ok(())
    }

    /// There is no public way to know. Setting a picture replaces the shuffle anyway.
    fn slideshow_on(&self) -> Result<bool, DesktopError> {
        Ok(false)
    }

    fn conditions(&self) -> Conditions {
        Conditions {
            battery_saver: NSProcessInfo::processInfo().isLowPowerModeEnabled(),
            metered: network::costly(),
        }
    }

    fn watch(&self, on_event: Box<dyn Fn(SystemEvent) + Send>) -> Result<Watcher, DesktopError> {
        let on_event = Arc::new(Mutex::new(on_event));
        let observers = Observers(watch_notifications(&on_event));
        Ok(Watcher::new(move || observers.remove()))
    }
}

// -- system events --------------------------------------------------------------------------------

type OnEvent = Arc<Mutex<Box<dyn Fn(SystemEvent) + Send>>>;
type Token = Retained<ProtocolObject<dyn NSObjectProtocol>>;

struct Observers(Vec<(Retained<NSNotificationCenter>, Token)>);

// SAFETY: notification centers can be used from any thread, and the tokens are only handed back
// to them.
unsafe impl Send for Observers {}
unsafe impl Sync for Observers {}

impl Observers {
    fn remove(&self) {
        for (center, token) in &self.0 {
            // SAFETY: the token comes from this very center.
            unsafe { center.removeObserver(token.as_ref()) };
        }
    }
}

fn watch_notifications(on_event: &OnEvent) -> Vec<(Retained<NSNotificationCenter>, Token)> {
    let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
    let app = NSNotificationCenter::defaultCenter();
    let system: Retained<NSNotificationCenter> =
        Retained::into_super(NSDistributedNotificationCenter::defaultCenter());
    let observe =
        |center: &Retained<NSNotificationCenter>, name: &NSNotificationName, event: SystemEvent| {
            let on_event = on_event.clone();
            let block = RcBlock::new(move |_: NonNull<NSNotification>| {
                if let Ok(on_event) = on_event.lock() {
                    on_event(event);
                }
            });
            // SAFETY: the block only uses what it owns, and runs on the main queue.
            let token = unsafe {
                center.addObserverForName_object_queue_usingBlock(
                    Some(name),
                    None,
                    Some(&NSOperationQueue::mainQueue()),
                    &block,
                )
            };
            (center.retain(), token)
        };
    // SAFETY: constants of AppKit.
    let (woke, space, screens) = unsafe {
        (
            NSWorkspaceDidWakeNotification,
            NSWorkspaceActiveSpaceDidChangeNotification,
            NSApplicationDidChangeScreenParametersNotification,
        )
    };
    vec![
        observe(&workspace, woke, SystemEvent::Resumed),
        observe(&workspace, space, SystemEvent::SpaceChanged),
        observe(&app, screens, SystemEvent::DisplaysChanged),
        // Not documented by Apple, but there is no other way, and many apps rely on them. Without
        // them, only the change on unlock is lost.
        observe(
            &system,
            ns_string!("com.apple.screenIsLocked"),
            SystemEvent::Locked,
        ),
        observe(
            &system,
            ns_string!("com.apple.screenIsUnlocked"),
            SystemEvent::Unlocked,
        ),
    ]
}

// -- the network ----------------------------------------------------------------------------------

mod network {
    use super::*;

    #[link(name = "Network", kind = "framework")]
    unsafe extern "C" {
        fn nw_path_monitor_create() -> *mut c_void;
        fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: &DispatchQueue);
        fn nw_path_monitor_set_update_handler(
            monitor: *mut c_void,
            handler: &block2::DynBlock<dyn Fn(*mut c_void)>,
        );
        fn nw_path_monitor_start(monitor: *mut c_void);
        fn nw_path_is_expensive(path: *mut c_void) -> bool;
        fn nw_path_is_constrained(path: *mut c_void) -> bool;
    }

    /// The first answer comes a moment after the monitor starts.
    const FIRST_ANSWER: Duration = Duration::from_secs(1);

    type State = (Mutex<Option<bool>>, Condvar);
    static STATE: OnceLock<Arc<State>> = OnceLock::new();

    /// A phone's hotspot or a mobile plan ("expensive"), or Low Data Mode ("constrained").
    /// Unknown counts as neither.
    pub fn costly() -> bool {
        let (known, changed) = &**STATE.get_or_init(start);
        let Ok(known) = known.lock() else {
            return false;
        };
        changed
            .wait_timeout_while(known, FIRST_ANSWER, |known| known.is_none())
            .ok()
            .and_then(|(known, _)| *known)
            .unwrap_or(false)
    }

    /// Follows the connection for as long as the app runs.
    fn start() -> Arc<State> {
        let state = Arc::new(State::default());
        let told = state.clone();
        let handler = RcBlock::new(move |path: *mut c_void| {
            // SAFETY: the system hands a valid path for the time of the call.
            let costly = unsafe { nw_path_is_expensive(path) || nw_path_is_constrained(path) };
            if let Ok(mut known) = told.0.lock() {
                *known = Some(costly);
            }
            told.1.notify_all();
        });
        let queue = DispatchQueue::new("io.github.kenank0.kabegami.network", None);
        // SAFETY: as Network's header asks: the queue and the handler are set before the start.
        // The monitor copies the handler, keeps the queue, and is never released.
        unsafe {
            let monitor = nw_path_monitor_create();
            if !monitor.is_null() {
                nw_path_monitor_set_queue(monitor, &queue);
                nw_path_monitor_set_update_handler(monitor, &handler);
                nw_path_monitor_start(monitor);
            }
        }
        state
    }
}
