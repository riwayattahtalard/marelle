//! Dev-OS fork: what this PC tells the player's phone at once: its battery
//! nearly empty, and a game's save that couldn't be copied after it was
//! played. The phone chooses which ones it wants (`server/src/push.ts`), and
//! its words are the server's.

use std::cell::Cell;
use std::time::Duration;

use gpui::App;
use hydra_cloud_save::ctx::Event;
use hydra_cloud_save::model::{AutomaticSyncStatus, SyncTrigger};
use hydra_core::api::Options;
use hydra_core::test_mode;
use serde_json::{Value, json};

use super::{battery, remote_control};
use crate::ui_thread;

const LOOK: Duration = Duration::from_secs(60);
const LOW: u8 = 15;
/// Back above this, the next time is worth a word again.
const AGAIN: u8 = 25;

/// Whether to speak now, and what was told.
fn tells(charge: Option<(u8, bool)>, told: bool) -> (bool, bool) {
    match charge {
        Some((percent, plugged)) if plugged || percent > AGAIN => (false, false),
        Some((percent, _)) if percent <= LOW => (!told, true),
        _ => (false, told),
    }
}

pub fn init(cx: &mut App) {
    thread_local! {
        static TOLD: Cell<bool> = const { Cell::new(false) };
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            cx.update(|_| {
                let charge = battery::charge();
                let (speak, told) = tells(charge, TOLD.get());
                TOLD.set(told);
                if let Some((percent, _)) = charge.filter(|_| speak) {
                    send(json!({ "kind": "battery", "percent": percent }));
                }
            });
        }
    })
    .detach();
}

/// From any thread: what the cloud saves say of their automatic copies.
pub fn on_save(event: &Event) {
    let Event::AutomaticSync(sync) = event else {
        return;
    };
    if sync.status != AutomaticSyncStatus::Failed || sync.trigger != SyncTrigger::PostExit {
        return;
    }
    let body = json!({
        "kind": "save",
        "shop": sync.game_id.shop,
        "objectId": sync.game_id.object_id,
    });
    ui_thread::invoke(move |_| send(body));
}

/// Without the server there is nobody to tell: what couldn't be copied then
/// is compared on its return (`server_away.rs`).
fn send(body: Value) {
    if !remote_control::possible() || test_mode::skip("an alert to the phones") {
        return;
    }
    ui_thread::spawn(
        "phone-alert",
        move || crate::app::api().post("/profile/devices/mine/alerts", &body, Options::default()),
        |sent, _| {
            // a server older than 0.11.0 doesn't have this route
            if let Err(error) = sent {
                log::info!("[remote] the phones weren't told: {error}");
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::tells;

    #[test]
    fn a_low_battery_is_told_once() {
        assert_eq!(tells(None, false), (false, false));
        assert_eq!(tells(Some((15, false)), false), (true, true));
        assert_eq!(tells(Some((9, false)), true), (false, true));
        assert_eq!(tells(Some((20, false)), true), (false, true));
        assert_eq!(tells(Some((9, true)), true), (false, false));
        assert_eq!(tells(Some((80, false)), true), (false, false));
    }
}
