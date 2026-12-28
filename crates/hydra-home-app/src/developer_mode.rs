//! Windows' developer mode, on for the time of a registration.
//!
//! Only an administrator can turn it on, and Marelle usually isn't one: the
//! program starts a copy of itself as administrator, which turns it on, waits
//! for the registration to be done, and puts it back. Whatever happens to
//! Marelle meanwhile, that copy puts it back.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_EVENT, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE,
    SYNCHRONIZATION_SYNCHRONIZE, SetEvent, WaitForMultipleObjects,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use winreg::RegKey;
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE};

use crate::Error;
use crate::package::Wide;

const KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock";
const VALUE: &str = "AllowDevelopmentWithoutDevLicense";
/// How long a registration may take.
const LONGEST: u32 = 120_000;
/// How long the copy may take to start once it was allowed to.
const START: u32 = 30_000;

/// On as long as it is held.
struct On {
    key: RegKey,
    before: Option<u32>,
}

impl On {
    fn new() -> io::Result<Self> {
        let (key, _) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .create_subkey_with_flags(KEY, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY)?;
        let before = key.get_value(VALUE).ok();
        key.set_value(VALUE, &1u32)?;
        Ok(On { key, before })
    }
}

impl Drop for On {
    fn drop(&mut self) {
        let _ = match self.before {
            Some(before) => self.key.set_value(VALUE, &before),
            None => self.key.delete_value(VALUE),
        };
    }
}

fn is_on() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(KEY, KEY_READ | KEY_WOW64_64KEY)
        .and_then(|key| key.get_value::<u32, _>(VALUE))
        .is_ok_and(|value| value == 1)
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: ours, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn wait(handles: &[HANDLE], at_most: u32) -> WAIT_EVENT {
    // SAFETY: open handles, held by the callers.
    unsafe { WaitForMultipleObjects(handles, false, at_most) }
}

/// The two events between Marelle and the copy.
fn names(caller: &str) -> (Wide, Wide) {
    let name = |what: &str| Wide::new(format!(r"Local\marelle-home-{what}:{caller}"));
    (name("ready"), name("done"))
}

/// Does `work` with the developer mode on.
pub fn during<T>(program: &Path, work: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    if is_on() {
        return work();
    }
    // Marelle itself runs as administrator
    if let Ok(_on) = On::new() {
        return work();
    }
    let failed = |e: windows::core::Error| Error::Windows(e.to_string());
    let caller = std::process::id().to_string();
    let (ready, done) = names(&caller);
    // SAFETY: names that live through the calls; the handles are ours.
    let (ready, done) = unsafe {
        (
            Handle(CreateEventW(None, true, false, ready.get()).map_err(failed)?),
            Handle(CreateEventW(None, true, false, done.get()).map_err(failed)?),
        )
    };
    let (verb, file) = (Wide::new("runas"), Wide::new(program));
    let parameters = Wide::new(format!("--developer-mode {caller}"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.get(),
        lpFile: file.get(),
        lpParameters: parameters.get(),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the texts live through the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| {
        if error.code() == ERROR_CANCELLED.to_hresult() {
            Error::Refused
        } else {
            failed(error)
        }
    })?;
    let copy = Handle(info.hProcess);
    let started = wait(&[ready.0, copy.0], START) == WAIT_OBJECT_0;
    let out = if started {
        work()
    } else {
        Err(Error::Windows("no developer mode".into()))
    };
    // SAFETY: our own event.
    let _ = unsafe { SetEvent(done.0) };
    // it puts the mode back before anything else is said
    wait(&[copy.0], START);
    out
}

/// The copy, as administrator: the mode is on until the caller is done, gone,
/// or too long.
pub fn hold(caller: &str) {
    let Ok(pid) = caller.parse::<u32>() else {
        return;
    };
    let (ready, done) = names(caller);
    // SAFETY: names that live through the calls; the handles are ours.
    let opened = unsafe {
        let ready = OpenEventW(EVENT_MODIFY_STATE, false, ready.get());
        let done = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, done.get());
        let caller = OpenProcess(PROCESS_SYNCHRONIZE, false, pid);
        (ready.map(Handle), done.map(Handle), caller.map(Handle))
    };
    let (Ok(ready), Ok(done), Ok(caller)) = opened else {
        return;
    };
    let Ok(_on) = On::new() else {
        return;
    };
    // SAFETY: the caller's event, opened above.
    let _ = unsafe { SetEvent(ready.0) };
    wait(&[done.0, caller.0], LONGEST);
}
