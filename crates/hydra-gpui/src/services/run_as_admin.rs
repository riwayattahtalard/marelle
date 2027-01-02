//! Dev-OS fork: Marelle runs as the player, and asks for an administrator
//! only for what needs one (`hydra_launch::elevated`). One thing can't be
//! asked apart: a game that runs as administrator refuses the overlay, the
//! FPS counter and the shortcuts of an app that doesn't. The player is told
//! so, and can start Marelle again as administrator, for that time only.

use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Duration;

use gpui::App;
use hydra_launch::overlay::{self, InjectionStatus};

use crate::marelle::say;

/// The file of the former setting, which started every run as administrator.
const OLD_MARKER: &str = "run-as-admin";
const LOOK: Duration = Duration::from_secs(10);

thread_local! {
    /// The games already told about in this run.
    static TOLD: RefCell<HashSet<String>> = RefCell::default();
}

/// The former setting no longer does anything: its file goes.
pub fn forget_old_setting(user_data: &std::path::Path) {
    let _ = std::fs::remove_file(user_data.join(OLD_MARKER));
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    true
}

pub fn init(cx: &mut App) {
    if is_elevated() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            cx.update(look);
        }
    })
    .detach();
}

/// A game that refuses the overlay for want of rights: told once a run.
fn look(cx: &mut App) {
    let refused = overlay::sessions().into_iter().find(|session| {
        let denied = session
            .status()
            .members
            .iter()
            .any(|member| matches!(member.injection, InjectionStatus::Denied));
        denied && TOLD.with(|told| told.borrow_mut().insert(session.key().to_string()))
    });
    if refused.is_some() {
        crate::screenshots::feedback::show_note(
            say(
                "This game runs as administrator",
                "Ce jeu tourne en administrateur",
            )
            .into(),
            say(
                "For the overlay and the FPS counter, restart Marelle as administrator: Settings, General.",
                "Pour l’overlay et le compteur FPS, relancez Marelle en administrateur : Paramètres, Général.",
            )
            .into(),
            cx,
        );
    }
}

/// Starts Marelle again as administrator, this time only: Windows asks, the
/// new copy waits for this one to close. Refused, nothing changes.
pub fn restart(cx: &mut App) {
    // an update waiting is installed on the way out, over the new copy
    if super::app_update::has_update() {
        super::app_update::restart(cx);
        return;
    }
    let Ok(app) = std::env::current_exe() else {
        return;
    };
    let args = hydra_launch::elevated::command_line(&[
        hydra_update::apply::UPDATED_FROM.to_string(),
        std::process::id().to_string(),
    ]);
    crate::ui_thread::spawn(
        "restart as administrator",
        move || hydra_launch::elevated::run(&app, &args, true, false),
        |started, cx| match started {
            Ok(_) => {
                super::main_window::quit_or(cx, Box::new(|_| {}));
            }
            Err(error) => log::warn!("not restarted as administrator: {error}"),
        },
    );
}
