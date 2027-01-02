//! Dev-OS fork: a running game put to sleep and woken up. Windows stops its
//! processes where they are: they take no processor time and nothing of the
//! game is lost, as long as the PC stays on. The time spent asleep isn't
//! played time ([`during`]).
//!
//! What is asleep is also written to a file, so that a game is never left
//! that way if Marelle stops badly ([`recover`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::processes::ProcessInfo;

/// A process, told from a later one that got the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Asleep {
    pid: u32,
    born: u64,
}

#[derive(Default)]
struct State {
    asleep: HashMap<String, Vec<Asleep>>,
    /// When each game slept; the last one without an end still does.
    naps: HashMap<String, Vec<(Instant, Option<Instant>)>>,
    file: Option<PathBuf>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    f(state.get_or_insert_default())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// None of its processes is there
    Gone,
    /// It runs as administrator, out of our reach
    Administrator,
    Failed,
}

/// The processes of a game: the one Marelle started, those of its programs,
/// and what they started from the game's folder.
pub fn processes_of(list: &[ProcessInfo], started: Option<u32>, programs: &[String]) -> Vec<u32> {
    let mut pids: Vec<u32> = list
        .iter()
        .filter(|process| {
            Some(process.pid) == started
                || process.exe.as_deref().is_some_and(|exe| {
                    programs
                        .iter()
                        .any(|program| crate::same_path(exe, program))
                })
        })
        .map(|process| process.pid)
        .collect();
    pids.extend(crate::game_children::of(list, &pids));
    pids
}

pub fn is_asleep(key: &str) -> bool {
    state(|s| s.asleep.contains_key(key))
}

/// The games that sleep.
pub fn asleep() -> Vec<String> {
    state(|s| s.asleep.keys().cloned().collect())
}

/// All of them or none: half a game asleep would hang the other half.
pub fn sleep(key: &str, pids: &[u32]) -> Result<(), Refusal> {
    state(|s| {
        if s.asleep.contains_key(key) {
            return Ok(());
        }
        let all: Vec<Asleep> = pids
            .iter()
            .filter_map(|pid| {
                Some(Asleep {
                    pid: *pid,
                    born: native::born(*pid)?,
                })
            })
            .collect();
        if all.is_empty() {
            return Err(Refusal::Gone);
        }
        // written first: a file that says too much wakes what is awake, which
        // does nothing
        s.asleep.insert(key.to_string(), all.clone());
        s.write();
        for (done, one) in all.iter().enumerate() {
            if let Err(why) = native::stop(one.pid) {
                // one that has just left is no reason to give up
                if native::born(one.pid) != Some(one.born) {
                    continue;
                }
                for other in &all[..done] {
                    native::go(other.pid);
                }
                s.asleep.remove(key);
                s.write();
                return Err(why);
            }
        }
        s.naps
            .entry(key.to_string())
            .or_default()
            .push((Instant::now(), None));
        log::info!("[freeze] {key} sleeps ({} processes)", all.len());
        Ok(())
    })
}

/// False when it wasn't asleep.
pub fn wake(key: &str) -> bool {
    state(|s| {
        let Some(all) = s.asleep.remove(key) else {
            return false;
        };
        // children first: the game finds them answering
        for one in all.iter().rev() {
            if native::born(one.pid) == Some(one.born) {
                native::go(one.pid);
            }
        }
        s.end_nap(key);
        s.write();
        log::info!("[freeze] {key} is awake");
        true
    })
}

pub fn wake_all() {
    for key in asleep() {
        wake(&key);
    }
}

/// The game was closed while it slept.
pub fn forget(key: &str) {
    state(|s| {
        if s.asleep.remove(key).is_some() {
            s.end_nap(key);
            s.write();
        }
    });
}

/// The time it slept between these two moments.
pub fn during(key: &str, from: Instant, to: Instant) -> Duration {
    state(|s| {
        s.naps
            .get(key)
            .into_iter()
            .flatten()
            .map(|(start, end)| {
                let start = (*start).max(from);
                let end = end.unwrap_or(to).min(to);
                end.saturating_duration_since(start)
            })
            .sum()
    })
}

/// Wakes what an earlier run left asleep, then keeps `file` up to date.
pub fn recover(file: PathBuf) {
    let left: Vec<Asleep> = read(&file);
    for one in &left {
        if native::born(one.pid) == Some(one.born) {
            log::warn!("[freeze] waking {}, left asleep by an earlier run", one.pid);
            native::go(one.pid);
        }
    }
    state(|s| {
        s.file = Some(file);
        s.write();
    });
}

fn read(file: &Path) -> Vec<Asleep> {
    std::fs::read(file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

impl State {
    fn end_nap(&mut self, key: &str) {
        if let Some((_, end @ None)) = self.naps.get_mut(key).and_then(|naps| naps.last_mut()) {
            *end = Some(Instant::now());
        }
    }

    fn write(&self) {
        let Some(file) = &self.file else { return };
        let all: Vec<&Asleep> = self.asleep.values().flatten().collect();
        let written = if all.is_empty() {
            match std::fs::remove_file(file) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            }
        } else {
            serde_json::to_vec(&all)
                .map_err(std::io::Error::other)
                .and_then(|bytes| std::fs::write(file, bytes))
        };
        if let Err(error) = written {
            log::warn!("[freeze] what sleeps wasn't written down: {error}");
        }
    }
}

#[cfg(windows)]
mod native {
    use super::Refusal;
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, FILETIME, GetLastError, HANDLE,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME,
    };

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    /// Runs `f` with a handle that is closed afterwards.
    fn with<T>(pid: u32, rights: u32, f: impl FnOnce(HANDLE) -> T) -> Result<T, u32> {
        // SAFETY: the handle is checked, and closed once.
        unsafe {
            let handle = OpenProcess(rights, 0, pid);
            if handle.is_null() {
                return Err(GetLastError());
            }
            let result = f(handle);
            CloseHandle(handle);
            Ok(result)
        }
    }

    /// When it started; `None` when it isn't there.
    pub fn born(pid: u32) -> Option<u64> {
        with(pid, PROCESS_QUERY_LIMITED_INFORMATION, |handle| {
            let zero = FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut born, mut left, mut kernel, mut user) = (zero, zero, zero, zero);
            // SAFETY: the four times live through the call.
            let known =
                unsafe { GetProcessTimes(handle, &mut born, &mut left, &mut kernel, &mut user) };
            // one that has ended stays known while something holds it
            let over = left.dwLowDateTime != 0 || left.dwHighDateTime != 0;
            (known != 0 && !over)
                .then(|| (u64::from(born.dwHighDateTime) << 32) | u64::from(born.dwLowDateTime))
        })
        .ok()
        .flatten()
    }

    pub fn stop(pid: u32) -> Result<(), Refusal> {
        // SAFETY: a handle with the right this call asks for.
        match with(pid, PROCESS_SUSPEND_RESUME, |handle| unsafe {
            NtSuspendProcess(handle)
        }) {
            Ok(0..) => Ok(()),
            Ok(_) => Err(Refusal::Failed),
            Err(ERROR_ACCESS_DENIED) => Err(Refusal::Administrator),
            Err(_) => Err(Refusal::Failed),
        }
    }

    pub fn go(pid: u32) {
        // SAFETY: as in `stop`.
        let done = with(pid, PROCESS_SUSPEND_RESUME, |handle| unsafe {
            NtResumeProcess(handle)
        });
        if !matches!(done, Ok(0..)) {
            log::error!("[freeze] {pid} wasn't woken: {done:?}");
        }
    }
}

#[cfg(unix)]
mod native {
    use super::Refusal;

    /// The field `starttime` of /proc/<pid>/stat.
    pub fn born(pid: u32) -> Option<u64> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // the name, in brackets, may hold spaces
        let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
        fields.get(19)?.parse().ok()
    }

    fn signal(pid: u32, signal: i32) -> Result<(), Refusal> {
        // SAFETY: kill(2) with a plain pid and signal.
        if unsafe { libc::kill(pid as libc::pid_t, signal) } == 0 {
            return Ok(());
        }
        Err(
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
                Refusal::Administrator
            } else {
                Refusal::Failed
            },
        )
    }

    pub fn stop(pid: u32) -> Result<(), Refusal> {
        signal(pid, libc::SIGSTOP)
    }

    pub fn go(pid: u32) {
        if let Err(why) = signal(pid, libc::SIGCONT) {
            log::error!("[freeze] {pid} wasn't woken: {why:?}");
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};

    /// A program that writes a line every 100 ms.
    fn counter(out: &Path) -> Child {
        let script = format!(
            "while ($true) {{ [IO.File]::AppendAllText('{}', 'x'); Start-Sleep -Milliseconds 100 }}",
            out.display()
        );
        Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn size(file: &Path) -> u64 {
        std::fs::metadata(file).map_or(0, |m| m.len())
    }

    fn grows(file: &Path) -> bool {
        let before = size(file);
        let until = Instant::now() + Duration::from_secs(15);
        while Instant::now() < until {
            if size(file) > before {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    #[test]
    fn a_game_sleeps_wakes_and_its_sleep_is_not_played_time() {
        let folder = std::env::temp_dir().join(format!("marelle-freeze-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (out, file) = (folder.join("out.txt"), folder.join("asleep.json"));
        recover(file.clone());
        let mut game = counter(&out);
        assert!(grows(&out), "the program runs");

        let from = Instant::now();
        sleep("steam:1", &[game.id()]).unwrap();
        assert!(is_asleep("steam:1"));
        assert_eq!(read(&file).len(), 1);
        std::thread::sleep(Duration::from_millis(300));
        let still = size(&out);
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(size(&out), still, "it stands still");
        // asked twice: woken once is enough
        sleep("steam:1", &[game.id()]).unwrap();

        assert!(wake("steam:1"));
        assert!(!wake("steam:1"));
        assert!(!file.exists());
        assert!(grows(&out), "it goes on");
        let slept = during("steam:1", from, Instant::now());
        assert!(slept >= Duration::from_secs(1), "{slept:?}");
        assert!(slept <= from.elapsed());
        assert_eq!(
            during("steam:1", Instant::now(), Instant::now()),
            Duration::ZERO
        );
        assert_eq!(during("steam:2", from, Instant::now()), Duration::ZERO);

        // left asleep by a run that stopped badly
        sleep("steam:1", &[game.id()]).unwrap();
        recover(file.clone());
        assert!(grows(&out), "the next run wakes it");

        game.kill().unwrap();
        game.wait().unwrap();
        forget("steam:1");
        assert!(!is_asleep("steam:1"));
        assert_eq!(sleep("steam:1", &[game.id()]), Err(Refusal::Gone));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_game_is_all_its_processes() {
        let process = |pid, parent_pid, exe: &str| ProcessInfo {
            pid,
            parent_pid: Some(parent_pid),
            exe: Some(exe.into()),
            ..ProcessInfo::default()
        };
        let list = [
            process(1, 0, r"C:\Hydra\Hydra Neo.exe"),
            process(10, 1, r"C:\Games\A\A.exe"),
            process(11, 10, r"C:\Games\A\Bin\A-Shipping.exe"),
            process(12, 11, r"C:\Program Files\Browser\b.exe"),
            process(20, 1, r"C:\Emulators\e.exe"),
        ];
        assert_eq!(
            processes_of(&list, None, &[r"c:\games\a\a.exe".into()]),
            [10, 11]
        );
        assert_eq!(processes_of(&list, Some(20), &[]), [20]);
        assert!(processes_of(&list, None, &[]).is_empty());
    }
}
