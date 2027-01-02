//! Dev-OS fork: administrator's rights for one action. Marelle itself runs
//! as the player; what Windows refuses for want of rights (a game that asks
//! to run as administrator, a folder in Program Files) is asked again behind
//! Windows' own prompt, for that action only.

use std::collections::HashSet;
use std::io;
use std::path::{Component, Path};
use std::process::Child;
use std::sync::{Mutex, PoisonError};

/// Windows' ERROR_ELEVATION_REQUIRED: the program asks for an administrator.
const ELEVATION_REQUIRED: i32 = 740;
/// The app's own argument: delete this folder, then exit.
const DELETE: &str = "--delete-as-admin";

/// The programs holding a game started as administrator, by pid.
static HOLDERS: Mutex<Option<HashSet<u32>>> = Mutex::new(None);

/// Windows refused to start the program without an administrator.
pub fn required(error: &io::Error) -> bool {
    cfg!(windows) && error.raw_os_error() == Some(ELEVATION_REQUIRED)
}

/// `pid` came from [`spawn`]: the game is its child, out of our reach.
pub fn is_holder(pid: u32) -> bool {
    HOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|pids| pids.contains(&pid))
}

/// One argument, as `CommandLineToArgvW` reads it back.
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in value.chars() {
        if c == '\\' {
            backslashes += 1;
            continue;
        }
        if c == '"' {
            backslashes = backslashes * 2 + 1;
        }
        out.extend(std::iter::repeat_n('\\', backslashes));
        backslashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

pub fn command_line(args: &[String]) -> String {
    args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ")
}

/// What holds the game: its texts come from the environment, so nothing of
/// a path or an argument is ever read as a command.
#[cfg(windows)]
const HOLD: &str = "$ErrorActionPreference = 'Stop'; try { $info = New-Object System.Diagnostics.ProcessStartInfo; $info.FileName = $env:MARELLE_RUN_PROGRAM; $info.Arguments = $env:MARELLE_RUN_ARGUMENTS; $info.WorkingDirectory = $env:MARELLE_RUN_FOLDER; $info.Verb = 'runas'; $info.UseShellExecute = $true; $game = [System.Diagnostics.Process]::Start($info); if ($game) { $game.WaitForExit() } } catch { exit 1 }";

/// Starts `program` behind Windows' prompt. The child is a hidden program
/// that lives as long as the game, so a session is timed as usual. The
/// environment made for the game can't follow it there.
#[cfg(windows)]
pub fn spawn(program: &Path, args: &[String], folder: &Path) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if hydra_core::test_mode::block("launch as administrator") {
        return Err(io::Error::other("test mode: no launch"));
    }
    log::info!("{} asks for an administrator", program.display());
    let child = hydra_core::process::command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", HOLD])
        .env("MARELLE_RUN_PROGRAM", program)
        .env("MARELLE_RUN_ARGUMENTS", command_line(args))
        .env("MARELLE_RUN_FOLDER", folder)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    HOLDERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .insert(child.id());
    Ok(child)
}

#[cfg(not(windows))]
pub fn spawn(_: &Path, _: &[String], _: &Path) -> io::Result<Child> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Runs `program` behind Windows' prompt. With `wait`, its exit code once it
/// is done. An error when it didn't start: the prompt was refused, for one.
#[cfg(windows)]
pub fn run(program: &Path, parameters: &str, shown: bool, wait: bool) -> io::Result<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, INFINITE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
    if hydra_core::test_mode::block("run as administrator") {
        return Err(io::Error::other("test mode: no launch"));
    }
    let wide = |text: &std::ffi::OsStr| -> Vec<u16> {
        text.encode_wide().chain(std::iter::once(0)).collect()
    };
    let verb = wide("runas".as_ref());
    let file = wide(program.as_os_str());
    let parameters = wide(parameters.as_ref());
    // SAFETY: the strings outlive the call, and the handle is closed once.
    unsafe {
        let com = CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.nShow = if shown { SW_SHOWNORMAL } else { SW_HIDE };
        let started = ShellExecuteExW(&mut info) != 0;
        let error = io::Error::last_os_error();
        if com >= 0 {
            CoUninitialize();
        }
        if !started {
            return Err(error);
        }
        let mut code = 0;
        if !info.hProcess.is_null() {
            if wait {
                WaitForSingleObject(info.hProcess, INFINITE);
                if GetExitCodeProcess(info.hProcess, &mut code) == 0 {
                    code = 1;
                }
            }
            CloseHandle(info.hProcess);
        }
        Ok(code)
    }
}

#[cfg(not(windows))]
pub fn run(_: &Path, _: &str, _: bool, _: bool) -> io::Result<u32> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Closes `pid` and what it started, behind Windows' prompt.
pub fn kill_tree(pid: u32) -> io::Result<()> {
    let taskkill =
        Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
            .join("System32")
            .join("taskkill.exe");
    match run(&taskkill, &format!("/PID {pid} /T /F"), false, true)? {
        // 128: it has exited since
        0 | 128 => Ok(()),
        code => Err(io::Error::other(format!("taskkill answered {code}"))),
    }
}

/// This player has no right to change `folder`. A file held by a running
/// program is refused the same way, and an administrator wouldn't help.
fn is_protected(folder: &Path) -> bool {
    let probe = folder.join(format!(".marelle-{}", std::process::id()));
    match std::fs::File::create_new(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            false
        }
        Err(error) => error.kind() == io::ErrorKind::PermissionDenied,
    }
}

/// `failed` is what deleting `folder` answered: when rights were missing,
/// it is deleted behind Windows' prompt, else the same answer comes back.
/// Waits for the player: never on the UI thread.
pub fn delete_folder_after(folder: &Path, failed: io::Error) -> io::Result<()> {
    if !cfg!(windows)
        || failed.kind() != io::ErrorKind::PermissionDenied
        || !is_deletable(folder)
        || !is_protected(folder)
    {
        return Err(failed);
    }
    let Some(path) = folder.to_str() else {
        return Err(failed);
    };
    log::info!("{path} can only be deleted by an administrator");
    let app = std::env::current_exe()?;
    match run(
        &app,
        &command_line(&[DELETE.into(), path.into()]),
        false,
        true,
    ) {
        Ok(0) if !folder.exists() => Ok(()),
        Ok(code) => {
            log::error!("deleting {path} as administrator answered {code}");
            Err(failed)
        }
        Err(error) => {
            log::warn!("{path} was not deleted as administrator: {error}");
            Err(failed)
        }
    }
}

/// The last guard of the copy that has every right: a real folder, never a
/// link, nor one that holds Windows, the programs, the players or the app.
fn is_deletable(folder: &Path) -> bool {
    if !folder.is_absolute()
        || folder.components().count() < 3
        || folder.components().any(|c| c == Component::ParentDir)
        || !std::fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir())
    {
        return false;
    }
    let Ok(real) = std::fs::canonicalize(folder) else {
        return false;
    };
    let windows = std::env::var_os("SystemRoot").and_then(|w| std::fs::canonicalize(w).ok());
    if windows.is_some_and(|windows| real.starts_with(windows)) {
        return false;
    }
    let kept = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "ProgramData",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ];
    !kept
        .iter()
        .filter_map(std::env::var_os)
        .map(std::path::PathBuf::from)
        .chain(std::env::current_exe().ok())
        .filter_map(|path| std::fs::canonicalize(path).ok())
        .any(|path| path.starts_with(&real))
}

/// The copy started by [`delete_folder_after`]: does it, and gives the exit
/// code. None for any other start. First thing in `main`.
pub fn run_if_asked() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != DELETE {
        return None;
    }
    let folder = std::path::PathBuf::from(args.next()?);
    if args.next().is_some() || !is_deletable(&folder) {
        return Some(2);
    }
    Some(i32::from(std::fs::remove_dir_all(&folder).is_err()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_come_back_as_they_were() {
        let args = ["a b", r"C:\dir\", r#"say "hi""#, ""].map(String::from);
        assert_eq!(command_line(&args), r#""a b" "C:\dir\\" "say \"hi\"" """#);
    }

    #[test]
    fn only_a_game_folder_is_deletable() {
        let dir = std::env::temp_dir().join(format!("marelle-elevated-{}", std::process::id()));
        let game = dir.join("Game");
        std::fs::create_dir_all(&game).unwrap();
        assert!(is_deletable(&game));
        assert!(!is_deletable(&game.join("..")));
        assert!(!is_deletable(&dir.join("missing")));
        assert!(!is_deletable(Path::new("Game")));
        // holds the program that runs
        let app = std::env::current_exe().unwrap();
        assert!(!is_deletable(app.parent().unwrap()));
        for kept in ["SystemRoot", "ProgramFiles", "USERPROFILE", "SystemDrive"] {
            if let Some(path) = std::env::var_os(kept) {
                assert!(!is_deletable(Path::new(&path)), "{kept}");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_of_the_player_never_asks() {
        let dir = std::env::temp_dir().join(format!("marelle-mine-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_protected(&dir));
        // refused for another reason (a file in use): the answer comes back
        let refused = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(delete_folder_after(&dir, refused).is_err());
        assert!(dir.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[cfg(windows)]
    fn only_windows_own_refusal_asks() {
        assert!(required(&io::Error::from_raw_os_error(740)));
        assert!(!required(&io::Error::from_raw_os_error(5)));
        assert!(!is_holder(0));
    }
}
