//! Dev-OS fork: the installer closes the app before it replaces its files
//! (packaging/windows/hydra-neo.iss). Asked by Windows, the app only hides
//! to the tray, and an installer without admin rights can't touch one that
//! runs as administrator. So each run keeps an event named after its
//! executable, which any program of the session may set: the app then quits
//! as from the tray.

use std::sync::atomic::{AtomicBool, Ordering};

static ASKED: AtomicBool = AtomicBool::new(false);

/// This quit makes room for the installer: a waiting update must not write
/// the same files.
pub fn asked() -> bool {
    ASKED.load(Ordering::SeqCst)
}

/// The event's name. The installer builds the same one (`QuitEventName`).
#[cfg(any(windows, test))]
fn event_name(exe: &str) -> String {
    let path = exe.strip_prefix(r"\\?\").unwrap_or(exe);
    format!(
        r"Local\marelle-quit:{}",
        path.replace('\\', "/").to_ascii_lowercase()
    )
}

/// Call once this is the only instance.
#[cfg(windows)]
pub fn listen() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(event) = Event::create(&event_name(&exe.to_string_lossy())) else {
        log::warn!("[installer] no quit event; the installer will end this run itself");
        return;
    };
    std::thread::Builder::new()
        .name("installer-signal".into())
        .spawn(move || {
            while event.wait() {
                ASKED.store(true, Ordering::SeqCst);
                log::info!("[installer] asked to quit");
                while !crate::ui_thread::ready() {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                crate::ui_thread::invoke(super::main_window::quit_for_installer);
            }
        })
        .ok();
}

#[cfg(not(windows))]
pub fn listen() {}

#[cfg(windows)]
struct Event(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: an event handle may be used from any thread.
#[cfg(windows)]
unsafe impl Send for Event {}

#[cfg(windows)]
impl Event {
    /// Full control for the system and the administrators; the signed-in
    /// user may wait for it and set it. The medium label lets the installer
    /// reach a run that is elevated.
    const ACCESS: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x100002;;;IU)S:(ML;;NW;;;ME)";

    fn create(name: &str) -> Option<Self> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
        use windows_sys::Win32::System::Threading::CreateEventW;

        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text: *const u16,
                revision: u32,
                descriptor: *mut *mut std::ffi::c_void,
                size: *mut u32,
            ) -> i32;
        }
        const SDDL_REVISION_1: u32 = 1;

        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (access, name) = (wide(Self::ACCESS), wide(name));
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: both strings end with a zero and outlive the calls; the
        // descriptor is freed once the event holds its own copy.
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                access.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                std::ptr::null_mut(),
            ) == 0
            {
                return None;
            }
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            // resets itself once this run has seen it
            let event = CreateEventW(&attributes, 0, 0, name.as_ptr());
            LocalFree(descriptor);
            (!event.is_null()).then_some(Self(event))
        }
    }

    fn wait(&self) -> bool {
        use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
        use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
        // SAFETY: the handle lives as long as `self`.
        unsafe { WaitForSingleObject(self.0, INFINITE) == WAIT_OBJECT_0 }
    }
}

#[cfg(windows)]
impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: ours, closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_event_is_named_after_the_executable() {
        let name = r"Local\marelle-quit:c:/users/a/programs/hydra neo/hydra neo.exe";
        assert_eq!(
            event_name(r"C:\Users\A\Programs\Hydra Neo\Hydra Neo.exe"),
            name
        );
        assert_eq!(
            event_name(r"\\?\C:\Users\A\Programs\Hydra Neo\Hydra Neo.exe"),
            name
        );
    }

    #[cfg(windows)]
    #[test]
    fn another_program_can_set_it() {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};

        let name = event_name(&format!(r"C:\test\{}.exe", std::process::id()));
        let event = Event::create(&name).unwrap();
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let other = OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr());
            assert!(!other.is_null());
            assert_ne!(SetEvent(other), 0);
            CloseHandle(other);
        }
        assert!(event.wait());
    }
}
