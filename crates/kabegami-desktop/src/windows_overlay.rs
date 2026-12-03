//! Plays the transition on the desktop itself, in windows placed between the wallpaper and the
//! icons, the way live-wallpaper apps (Lively, Wallpaper Engine) draw there:
//! - Windows 10, and 11 up to 23H2: Progman, asked with the undocumented message 0x052C, puts a
//!   `WorkerW` window behind the icons; ours become its children.
//! - Windows 11 24H2 and later ("raised desktop", Progman has `WS_EX_NOREDIRECTIONBITMAP`): ours
//!   become layered children of Progman, placed just below the icons (`SHELLDLL_DefView`).
//!
//! The windows first show exactly the wallpaper already there, so nothing moves while the real
//! one is changed underneath. Then they play the frames and go away.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ,
    MapWindowPoints, PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EnumWindows, FindWindowExW,
    FindWindowW, GWL_EXSTYLE, GWLP_USERDATA, GetWindowLongPtrW, HTTRANSPARENT, LWA_ALPHA,
    MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SMTO_NORMAL, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SendMessageTimeoutW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, WM_ERASEBKGND, WM_MOUSEACTIVATE,
    WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::DesktopError;
use crate::transition::Develop;

fn os(err: windows::core::Error) -> DesktopError {
    DesktopError::Os(err.message())
}

fn missing(what: &str) -> DesktopError {
    DesktopError::Os(format!("the desktop has no {what}"))
}

/// Where our windows go.
struct Layer {
    parent: HWND,
    /// On the raised desktop: the icons' window, which ours go right below.
    below: Option<HWND>,
}

fn desktop_layer() -> Result<Layer, DesktopError> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null()).map_err(|_| missing("Progman"))?;
        // Puts a WorkerW behind the icons; does nothing if it is already there.
        SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0xD),
            LPARAM(0x1),
            SMTO_NORMAL,
            1000,
            None,
        );

        let raised =
            GetWindowLongPtrW(progman, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP.0 != 0;
        if raised {
            let icons = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                .map_err(|_| missing("icon layer"))?;
            return Ok(Layer {
                parent: progman,
                below: Some(icons),
            });
        }

        // The top-level window holding the icons; the WorkerW right after it is the wallpaper's.
        let mut worker = HWND::default();
        let _ = EnumWindows(Some(find_worker), LPARAM(&raw mut worker as isize));
        if worker.is_invalid() {
            return Err(missing("WorkerW"));
        }
        Ok(Layer {
            parent: worker,
            below: None,
        })
    }
}

unsafe extern "system" fn find_worker(top: HWND, found: LPARAM) -> BOOL {
    unsafe {
        if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok()
            && let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null())
        {
            *(found.0 as *mut HWND) = worker;
        }
    }
    true.into()
}

/// One screen's window and the bitmap it shows.
struct Surface {
    hwnd: HWND,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *mut u8,
    develop: Develop,
}

impl Surface {
    /// Writes the frame at `progress` into the bitmap.
    fn render(&mut self, progress: f32) {
        let len = self.develop.width() as usize * self.develop.height() as usize * 4;
        unsafe {
            // GDI may still be reading the previous frame.
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(self.pixels, len);
            self.develop.frame(progress, pixels);
        }
    }

    fn draw(&mut self, progress: f32) {
        self.render(progress);
        unsafe {
            let dc = GetDC(Some(self.hwnd));
            let _ = BitBlt(
                dc,
                0,
                0,
                self.develop.width() as i32,
                self.develop.height() as i32,
                Some(self.memory),
                0,
                0,
                SRCCOPY,
            );
            ReleaseDC(Some(self.hwnd), dc);
        }
    }
}

pub(crate) struct Overlay {
    surfaces: Vec<Surface>,
}

impl Overlay {
    /// One window per screen (`(screen rectangle, transition)`), showing the first frame.
    pub(crate) fn show(scenes: Vec<(RECT, Develop)>) -> Result<Self, DesktopError> {
        let layer = desktop_layer()?;
        let class = w!("KabegamiTransition");
        let instance = unsafe { GetModuleHandleW(None) }.map_err(os)?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(surface_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        // Fails harmlessly when it is already registered.
        unsafe { RegisterClassW(&wc) };

        // Built up one window at a time, so a failure halfway cleans up what was made.
        let mut overlay = Overlay {
            surfaces: Vec::new(),
        };
        for (rect, develop) in scenes {
            let (width, height) = (develop.width() as i32, develop.height() as i32);
            let mut corner = [POINT {
                x: rect.left,
                y: rect.top,
            }];
            unsafe { MapWindowPoints(None, Some(layer.parent), &mut corner) };

            let mut ex_style = WS_EX_NOACTIVATE;
            if layer.below.is_some() {
                ex_style |= WS_EX_LAYERED;
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    class,
                    PCWSTR::null(),
                    WS_CHILD | WS_CLIPSIBLINGS,
                    corner[0].x,
                    corner[0].y,
                    width,
                    height,
                    Some(layer.parent),
                    None,
                    Some(instance.into()),
                    None,
                )
            }
            .map_err(os)?;

            let (memory, bitmap, pixels) = match dib(width, height) {
                Ok(dib) => dib,
                Err(err) => {
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    return Err(err);
                }
            };
            let previous = unsafe { SelectObject(memory, bitmap.into()) };
            overlay.surfaces.push(Surface {
                hwnd,
                memory,
                bitmap,
                previous,
                pixels,
                develop,
            });
            overlay
                .surfaces
                .last_mut()
                .expect("just pushed")
                .render(0.0);
            unsafe {
                // WM_PAINT copies from this memory bitmap.
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, memory.0 as isize);
                if let Some(icons) = layer.below {
                    SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA).map_err(os)?;
                    SetWindowPos(
                        hwnd,
                        Some(icons),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    )
                    .map_err(os)?;
                }
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        overlay.pump();
        Ok(overlay)
    }

    /// Plays the transition, one frame per screen refresh.
    pub(crate) fn play(&mut self, duration: Duration) {
        let start = Instant::now();
        loop {
            let progress = (start.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.0);
            for surface in &mut self.surfaces {
                surface.draw(progress);
            }
            self.pump();
            if progress >= 1.0 {
                break;
            }
            // Waits for the next composition: frames line up with the screen.
            if unsafe { DwmFlush() }.is_err() {
                std::thread::sleep(Duration::from_millis(16));
            }
        }
    }

    /// Keeps the last frame up a moment, so the desktop has repainted the real wallpaper
    /// underneath before the windows go.
    pub(crate) fn hold(&self, duration: Duration) {
        let end = Instant::now() + duration;
        while Instant::now() < end {
            self.pump();
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    /// Our windows are children of Explorer's, so the two threads share their input: keep
    /// answering while they exist.
    fn pump(&self) {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        for surface in self.surfaces.drain(..) {
            unsafe {
                let _ = DestroyWindow(surface.hwnd);
                SelectObject(surface.memory, surface.previous);
                let _ = DeleteObject(surface.bitmap.into());
                let _ = DeleteDC(surface.memory);
            }
        }
    }
}

/// A memory DC holding a top-down 32-bit bitmap whose pixels we write directly.
fn dib(width: i32, height: i32) -> Result<(HDC, HBITMAP, *mut u8), DesktopError> {
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        ReleaseDC(None, screen);
        if memory.is_invalid() {
            return Err(DesktopError::Os("CreateCompatibleDC failed".into()));
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        match CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bitmap) if !bits.is_null() => Ok((memory, bitmap, bits.cast())),
            Ok(bitmap) => {
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(memory);
                Err(DesktopError::Os("CreateDIBSection gave no pixels".into()))
            }
            Err(err) => {
                let _ = DeleteDC(memory);
                Err(os(err))
            }
        }
    }
}

extern "system" fn surface_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let memory = HDC(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut c_void);
                if !memory.is_invalid() {
                    let r = paint.rcPaint;
                    let _ = BitBlt(
                        dc,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        Some(memory),
                        r.left,
                        r.top,
                        SRCCOPY,
                    );
                }
                let _ = EndPaint(hwnd, &paint);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            // Clicks go through to the desktop, and never activate us.
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
