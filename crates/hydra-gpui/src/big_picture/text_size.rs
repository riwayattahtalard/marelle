//! Dev-OS fork: how large Big Picture is drawn, for a small screen or tired
//! eyes. The window is told it stands on a denser display, as when Windows'
//! own scaling changes: texts, covers, mouse and touch all follow.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui::{App, Window};

pub const PREF: &str = "bigPictureTextSize";
/// Values of the setting, with the scaling in percent.
pub const SIZES: [(&str, u32); 3] = [("normal", 100), ("large", 110), ("larger", 130)];
/// What the pages need to stay whole, in Big Picture's own pixels: a small
/// screen is never scaled past it (a ROG Ally stops at 120 %).
#[cfg(any(windows, test))]
const LEAST: (f32, f32) = (1060., 600.);

/// The scaling chosen, in percent.
static PERCENT: AtomicU32 = AtomicU32::new(100);
/// The scaling the window has, in thousandths.
#[cfg(windows)]
static SCALED: AtomicU32 = AtomicU32::new(1000);
/// Tries for one change: a window that doesn't take it is left alone.
const TRIES: u32 = 3;

pub fn percent_of(value: &str) -> u32 {
    SIZES
        .iter()
        .find(|(name, _)| *name == value)
        .map_or(100, |(_, percent)| *percent)
}

/// Reads the setting (at startup).
pub fn sync() {
    let prefs = crate::services::prefs::get();
    let value = prefs.get(PREF).and_then(serde_json::Value::as_str);
    set(value.unwrap_or_default());
}

pub fn set(value: &str) {
    PERCENT.store(percent_of(value), Ordering::Relaxed);
}

/// The factor for a window of that size unscaled.
#[cfg(any(windows, test))]
fn factor(percent: u32, (width, height): (f32, f32)) -> f32 {
    let room = (width / LEAST.0).min(height / LEAST.1);
    (percent as f32 / 100.).min(room).max(1.)
}

/// What `window` is scaled by, over its display's own scaling.
#[cfg(windows)]
pub fn factor_of(window: gpui::AnyWindowHandle) -> f32 {
    if super::is_window(window) {
        SCALED.load(Ordering::Relaxed) as f32 / 1000.
    } else {
        1.
    }
}

thread_local! {
    static TRIED: Cell<u32> = const { Cell::new(0) };
}

/// Called at each draw of Big Picture: brings its window to the size chosen,
/// also after it moved to another display.
#[cfg(windows)]
pub fn follow(window: &mut Window, cx: &mut App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

    let Ok(RawWindowHandle::Win32(handle)) =
        HasWindowHandle::window_handle(window).map(|handle| handle.as_raw())
    else {
        return;
    };
    let hwnd = handle.hwnd.get();
    // SAFETY: a window of this thread
    let dpi = unsafe { GetDpiForWindow(hwnd as _) }.max(96);
    let display = dpi as f32 / 96.;
    let grown = window.scale_factor() / display;
    let size = window.viewport_size();
    let size = (
        f32::from(size.width) * grown,
        f32::from(size.height) * grown,
    );
    let factor = factor(PERCENT.load(Ordering::Relaxed), size);
    SCALED.store((factor * 1000.) as u32, Ordering::Relaxed);
    let wanted = (dpi as f32 * factor).round() as u32;
    let now = (window.scale_factor() * 96.).round() as u32;
    if wanted == now {
        TRIED.set(0);
        return;
    }
    if TRIED.get() >= TRIES {
        return;
    }
    TRIED.set(TRIED.get() + 1);
    // from the message loop: the window can't be told while it draws
    window
        .spawn(cx, async move |_| scale(hwnd, wanted))
        .detach();
}

#[cfg(not(windows))]
pub fn follow(_: &mut Window, _: &mut App) {}

/// What Windows sends when the scaling of a display changes, with the window
/// staying where it is. No WM_SIZE comes of an unchanged size: it is sent too.
#[cfg(windows)]
fn scale(hwnd: isize, dpi: u32) {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowRect, IsIconic, IsWindow, SIZE_RESTORED, SendMessageW,
        WM_DPICHANGED, WM_SIZE,
    };
    let hwnd = hwnd as HWND;
    let empty = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let (mut outer, mut inner) = (empty, empty);
    // SAFETY: this window's own thread, outside of any draw; the rectangle
    // outlives the message, which is handled before the call returns.
    unsafe {
        if IsWindow(hwnd) == 0
            || IsIconic(hwnd) != 0
            || GetWindowRect(hwnd, &mut outer) == 0
            || GetClientRect(hwnd, &mut inner) == 0
        {
            return;
        }
        SendMessageW(
            hwnd,
            WM_DPICHANGED,
            (dpi | (dpi << 16)) as usize,
            &raw const outer as isize,
        );
        let size = (inner.right as u32 & 0xffff) | ((inner.bottom as u32) << 16);
        SendMessageW(hwnd, WM_SIZE, SIZE_RESTORED as usize, size as isize);
    }
}

#[cfg(test)]
mod tests {
    use super::{factor, percent_of};

    #[test]
    fn an_unknown_size_is_the_usual_one() {
        assert_eq!(percent_of("large"), 110);
        assert_eq!(percent_of(""), 100);
        assert_eq!(percent_of("huge"), 100);
    }

    #[test]
    fn a_small_screen_keeps_its_pages_whole() {
        assert_eq!(factor(130, (1920., 1080.)), 1.3);
        assert_eq!(factor(100, (1280., 720.)), 1.);
        // a handheld
        let handheld = factor(130, (1280., 720.));
        assert!((1.15..1.21).contains(&handheld), "{handheld}");
        // never smaller than usual
        assert_eq!(factor(130, (800., 600.)), 1.);
    }
}
