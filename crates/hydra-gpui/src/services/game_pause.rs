//! Dev-OS fork: the game put on hold where it is (`hydra_launch::freeze`),
//! from its page, M1/M2 or the phone, and resumed the same way. Its time
//! stops with it. A game with an anti-cheat is left alone: it is online, and
//! a program that stops moving looks like cheating.

use std::time::Duration;

use gpui::App;
use hydra_launch::freeze::{self, Refusal};
use serde_json::Value;

use super::games;
use crate::marelle::{french, say};
use crate::screenshots::{feedback, foreground};
use crate::{app, ui_thread};

/// What sleeps, kept in the data folder.
const FILE: &str = "asleep.json";
/// A full screen game needs a moment to leave the screen.
const LEAVES: Duration = Duration::from_millis(600);

/// Why a game isn't put on hold; the word is the phone's too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    NotRunning,
    Online,
    Administrator,
    Failed,
}

impl No {
    pub fn word(self) -> &'static str {
        match self {
            No::NotRunning => "not-running",
            No::Online => "online",
            No::Administrator => "administrator",
            No::Failed => "no-hold",
        }
    }

    fn line(self) -> &'static str {
        match self {
            No::NotRunning => say("No game is running.", "Aucun jeu ne tourne."),
            No::Online => say(
                "It has an anti-cheat: pausing it could get you kicked out.",
                "Il a un anti-triche : le mettre en pause pourrait vous faire exclure.",
            ),
            No::Administrator => say("It runs as administrator.", "Il tourne en administrateur."),
            No::Failed => say("Windows refused.", "Windows a refusé."),
        }
    }
}

pub fn init() {
    if let Some(folder) = hydra_db::paths::native_user_data() {
        freeze::recover(folder.join(FILE));
    }
}

/// The button is shown: Windows, where it was tried.
pub fn possible() -> bool {
    cfg!(windows)
}

pub fn is_held(key: &str) -> bool {
    freeze::is_asleep(key)
}

/// What a running game does, on its page.
pub fn now_words(game: &hydra_core::library::LibraryGame) -> &'static str {
    if is_held(&format!("{}:{}", game.shop(), game.object_id())) {
        say("Paused", "En pause")
    } else {
        say("Running", "En cours")
    }
}

pub fn label(held: bool) -> &'static str {
    if held {
        say("Resume", "Reprendre")
    } else {
        say("Pause", "Mettre en pause")
    }
}

pub fn icon(held: bool) -> &'static str {
    if held { "play" } else { "pause" }
}

/// Its processes, on a worker.
fn find(key: &str) -> Result<Vec<u32>, No> {
    if let Some(program) = app::db()
        .get_in::<Value>(hydra_db::keys::GAMES, key)
        .filter(|_| !hydra_launch::watcher::is_external_running(key))
        .as_ref()
        .and_then(Value::as_object)
        .and_then(|game| {
            let program = game.get("executablePath").and_then(Value::as_str)?;
            hydra_launch::overlay::detection_roots(program, Some(game), None, None)
        })
        .and_then(|(program, roots)| hydra_launch::anticheat::detect(&program, &roots))
    {
        log::info!("[hold] {key} has {program}");
        return Err(No::Online);
    }
    let service = crate::screenshots::service().ok_or(No::Failed)?;
    let target = foreground::candidates(&service)
        .into_iter()
        .map(|candidate| candidate.target)
        .find(|target| target.game_key == key)
        .ok_or(No::NotRunning)?;
    if target
        .process_id
        .is_some_and(hydra_launch::elevated::is_holder)
    {
        return Err(No::Administrator);
    }
    let list = hydra_launch::processes::list();
    let pids = freeze::processes_of(&list, target.process_id, &target.executable_paths);
    if pids.is_empty() {
        return Err(No::NotRunning);
    }
    Ok(pids)
}

/// Puts it on hold. Waits for its window to leave the screen: on a worker.
pub fn hold(key: &str) -> Result<(), No> {
    if freeze::is_asleep(key) {
        return Ok(());
    }
    // a test run only touches the games of a library of its own
    if std::env::var_os("HYDRA_DEV_WATCH").is_none()
        && hydra_core::test_mode::block("putting a game on hold")
    {
        return Err(No::Failed);
    }
    let pids = find(key)?;
    let hidden = windows::hide(&pids);
    if hidden {
        std::thread::sleep(LEAVES);
    }
    freeze::sleep(key, &pids).map_err(|why| {
        if hidden {
            windows::show(&pids);
        }
        match why {
            Refusal::Gone => No::NotRunning,
            Refusal::Administrator => No::Administrator,
            Refusal::Failed => No::Failed,
        }
    })
}

/// Goes on, and comes back in front. On a worker.
pub fn resume(key: &str) -> Result<(), No> {
    if !freeze::wake(key) {
        return Err(No::NotRunning);
    }
    if let Ok(pids) = find(key) {
        windows::show(&pids);
    }
    Ok(())
}

/// The button: holds the game, or goes on with it.
pub fn toggle(key: &str) {
    let key = key.to_string();
    ui_thread::spawn(
        "hold-game",
        move || {
            let held = is_held(&key);
            let done = if held { resume(&key) } else { hold(&key) };
            (key, held, done)
        },
        |(key, held, done), cx| {
            match done {
                // what is in front now: Marelle, to choose what comes next
                Ok(()) if !held => {
                    super::deeplink::show_main_window(cx);
                    tell(&key, cx);
                }
                Ok(()) => {}
                Err(why) => feedback::show_note(
                    say("The game goes on", "Le jeu continue").into(),
                    why.line().into(),
                    cx,
                ),
            }
            cx.refresh_windows();
        },
    );
}

fn tell(key: &str, cx: &mut App) {
    let name = key
        .split_once(':')
        .and_then(|(shop, object)| app::find_library_game(shop, object))
        .map(|group| group.game.title().to_string())
        .unwrap_or_default();
    let line = if french() {
        "Son temps de jeu est arrêté. Éteindre le PC le fermerait."
    } else {
        "Its time is stopped too. Turning the PC off would close it."
    };
    feedback::show_note(
        if french() {
            format!("{name} est en pause")
        } else {
            format!("{name} is paused")
        },
        line.into(),
        cx,
    );
}

/// M1/M2: the game that is held, else the one started last.
pub fn toggle_latest() {
    let held = freeze::asleep().into_iter().next();
    let latest = || {
        games::running_sessions()
            .into_iter()
            .min_by_key(|(_, millis)| *millis)
            .map(|(key, _)| key)
    };
    match held.or_else(latest) {
        Some(key) => toggle(&key),
        None => log::info!("[hold] no running game"),
    }
}

/// Before the game is asked to close, and before Marelle leaves.
pub fn let_go(key: &str) {
    freeze::wake(key);
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
    };

    struct Search<'a> {
        pids: &'a [u32],
        found: Vec<HWND>,
    }

    /// The main windows of these processes, the one in front first.
    fn of(pids: &[u32]) -> Vec<HWND> {
        unsafe extern "system" fn each(window: HWND, search: LPARAM) -> i32 {
            // SAFETY: `search` is the one below, alive through EnumWindows.
            let search = unsafe { &mut *(search as *mut Search) };
            let mut pid = 0;
            // SAFETY: plain questions about a window.
            let shown = unsafe {
                GetWindowThreadProcessId(window, &mut pid);
                IsWindowVisible(window) != 0 && GetWindow(window, GW_OWNER).is_null()
            };
            if shown && search.pids.contains(&pid) {
                search.found.push(window);
            }
            1
        }
        let mut search = Search {
            pids,
            found: Vec::new(),
        };
        // SAFETY: the callback only runs during this call.
        unsafe { EnumWindows(Some(each), &mut search as *mut Search as LPARAM) };
        search.found
    }

    /// False when it had no window to hide. Asked without waiting: a game
    /// that is busy doesn't hold us.
    pub fn hide(pids: &[u32]) -> bool {
        let all = of(pids);
        for window in &all {
            // SAFETY: a window that left meanwhile is an error, no more.
            unsafe { ShowWindowAsync(*window, SW_MINIMIZE) };
        }
        !all.is_empty()
    }

    pub fn show(pids: &[u32]) {
        let all = of(pids);
        for window in all.iter().rev() {
            // SAFETY: as above.
            unsafe {
                if IsIconic(*window) != 0 {
                    ShowWindowAsync(*window, SW_RESTORE);
                }
            }
        }
        if let Some(first) = all.first() {
            // SAFETY: as above.
            unsafe { SetForegroundWindow(*first) };
        }
    }
}

#[cfg(not(windows))]
mod windows {
    pub fn hide(_: &[u32]) -> bool {
        false
    }
    pub fn show(_: &[u32]) {}
}
