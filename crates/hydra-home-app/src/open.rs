//! What Windows opens: Marelle's colour over the screen while Marelle starts
//! in Big Picture, then nothing.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    COLORREF, CloseHandle, HWND, LPARAM, LRESULT, MAX_PATH, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR, w};

use crate::home::HomeApp;

/// Marelle may ask for the administrator's prompt first.
const LONGEST: Duration = Duration::from_secs(60);
/// The Xbox app, when nothing else is known.
const XBOX: &str = "Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App";

pub fn open() {
    // started by hand, without having been chosen: nothing to open
    let Some(home) = HomeApp::here().filter(HomeApp::is_written) else {
        return;
    };
    let Some(marelle) = home.marelle() else {
        // Marelle was deleted by hand: the home app before it comes back
        let before = home.before().unwrap_or_else(|| XBOX.into());
        let _ = home.give_back();
        let _ = Command::new("explorer.exe")
            .arg(format!(r"shell:AppsFolder\{before}"))
            .spawn();
        return;
    };
    let cover = cover();
    let started = Command::new(&marelle)
        .arg("--big-picture")
        .current_dir(marelle.parent().unwrap_or(Path::new(".")))
        .spawn();
    // SAFETY: lets Marelle, started from here, come to the front.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let began = Instant::now();
    while started.is_ok() && began.elapsed() < LONGEST {
        messages();
        if let Some(window) = window_of(&marelle) {
            // SAFETY: a window that is gone is an error, not a fault.
            let _ = unsafe { SetForegroundWindow(window) };
            // Marelle draws its first picture under the cover
            std::thread::sleep(Duration::from_millis(300));
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Some(cover) = cover {
        // SAFETY: made by this thread.
        let _ = unsafe { DestroyWindow(cover) };
    }
}

extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Windows' own answer.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// #1b1120 over the whole screen.
fn cover() -> Option<HWND> {
    // SAFETY: a window of this program's own, on this thread.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(None).ok()?.into(),
            hbrBackground: CreateSolidBrush(COLORREF(0x0020_111b)),
            lpszClassName: w!("MarelleHome"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("MarelleHome"),
            w!("Marelle"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            None,
            None,
            Some(class.hInstance),
            None,
        )
        .ok()
    }
}

fn messages() {
    // SAFETY: this thread's own queue.
    unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

struct Search<'a> {
    program: &'a Path,
    /// Big Picture covers the screen; a notification or the tray doesn't.
    smallest: (i32, i32),
    found: Option<HWND>,
}

fn window_of(program: &Path) -> Option<HWND> {
    // SAFETY: the search lives through the call, which is over when it returns.
    unsafe {
        let mut search = Search {
            program,
            smallest: (
                GetSystemMetrics(SM_CXSCREEN) * 2 / 3,
                GetSystemMetrics(SM_CYSCREEN) * 2 / 3,
            ),
            found: None,
        };
        let _ = EnumWindows(Some(each), LPARAM(&raw mut search as isize));
        search.found
    }
}

extern "system" fn each(window: HWND, search: LPARAM) -> BOOL {
    // SAFETY: `window_of`'s own search, on its thread.
    unsafe {
        let search = &mut *(search.0 as *mut Search);
        let mut rect = RECT::default();
        if IsWindowVisible(window).as_bool()
            && GetWindowRect(window, &mut rect).is_ok()
            && rect.right - rect.left >= search.smallest.0
            && rect.bottom - rect.top >= search.smallest.1
            && program_of(window).is_some_and(|program| {
                program.eq_ignore_ascii_case(&search.program.to_string_lossy())
            })
        {
            search.found = Some(window);
            return false.into();
        }
        true.into()
    }
}

fn program_of(window: HWND) -> Option<String> {
    // SAFETY: the handle is closed before the name is read.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut wide = [0u16; MAX_PATH as usize * 2];
        let mut length = wide.len() as u32;
        let asked = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(wide.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        asked.ok()?;
        Some(String::from_utf16_lossy(&wide[..length as usize]))
    }
}
