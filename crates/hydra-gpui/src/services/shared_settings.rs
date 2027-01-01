//! Dev-OS fork: the same settings on all of a player's PCs
//! (`hydra_core::shared_settings`). Looked at when the library syncs, a few
//! seconds after a change here, and now and then while the app is open.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::App;
use hydra_core::shared_settings::{self as shared, SHARED, Setting, Settings};
use serde_json::{Map, Value};

use crate::app;

/// On this PC alone: the player keeps its settings to itself.
const APART: &str = "settings-apart";
/// The library's own choices: its categories left out, order and look.
const STORED: [&str; 3] = [
    "library-hidden-stores",
    "library-sort-by",
    "library-view-mode",
];
/// The order the player gave the games, kept by account here.
const ORDER: &str = "library-custom-order";
/// Several switches are often turned one after the other.
const SETTLE: Duration = Duration::from_secs(4);
const AGAIN: Duration = Duration::from_secs(15 * 60);

static SOON: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool {
    app::storage_get(APART).is_none()
}

pub fn set(on: bool) {
    if on {
        app::storage_remove(APART);
        soon();
    } else {
        app::storage_set(APART, "1");
        // coming back later is joining again
        shared::forget(&app::db());
    }
}

/// Now and then: the other PC may have changed something.
pub fn init() {
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(AGAIN);
            sync();
        }
    });
}

/// One of the shared settings may have changed.
pub fn soon() {
    if !on() || SOON.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(SETTLE);
        SOON.store(false, Ordering::SeqCst);
        sync();
    });
}

pub fn changed(patch: &Map<String, Value>) {
    if patch.keys().any(|name| SHARED.contains(&name.as_str())) {
        soon();
    }
}

/// Where a setting of the library is kept here.
fn stored_at(name: &str) -> Option<String> {
    if STORED.contains(&name) {
        return Some(name.to_string());
    }
    (name == ORDER)
        .then(app::user_details)
        .flatten()?
        .get("id")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(|id| format!("{ORDER}:{id}"))
}

fn here() -> Map<String, Value> {
    let prefs = super::prefs::get();
    let of_prefs = SHARED
        .iter()
        .map(|name| (name.to_string(), prefs.get(*name).cloned()));
    let stored = STORED.iter().chain([&ORDER]).filter_map(|name| {
        let at = stored_at(name)?;
        Some((name.to_string(), app::storage_get(&at).map(Value::from)))
    });
    of_prefs
        .chain(stored)
        .map(|(name, value)| (name, value.unwrap_or_default()))
        .collect()
}

/// Blocking: on a worker.
pub fn sync() {
    static ROUND: Mutex<()> = Mutex::new(());
    let _round = ROUND.lock().unwrap_or_else(|e| e.into_inner());
    if !on() {
        return;
    }
    let seen = here();
    let (db, api) = (app::db(), app::api());
    let Some(news) = shared::sync(&db, &api, &seen).filter(|news| !news.is_empty()) else {
        return;
    };
    let (done, wait) = std::sync::mpsc::channel();
    crate::ui_thread::invoke(move |cx| {
        apply(&seen, news, cx);
        let _ = done.send(());
    });
    // the next round compares with what this one applied
    let _ = wait.recv_timeout(Duration::from_secs(20));
}

fn apply(seen: &Map<String, Value>, news: Settings, cx: &mut App) {
    if !on() {
        return;
    }
    let now = here();
    let mut patch = Map::new();
    let mut gone = Vec::new();
    let mut agreed: Vec<(String, Setting)> = Vec::new();
    let mut library = false;
    for (name, setting) in news {
        // chosen again meanwhile: the next round sends it
        if now.get(&name) != seen.get(&name) {
            continue;
        }
        if now.get(&name) != Some(&setting.value) {
            if let Some(pref) = SHARED.iter().find(|pref| **pref == name) {
                match &setting.value {
                    Value::Null => gone.push(*pref),
                    value => {
                        patch.insert(name.clone(), value.clone());
                    }
                }
            } else if let Some(at) = stored_at(&name) {
                match setting.value.as_str() {
                    Some(value) => app::storage_set(&at, value),
                    None => app::storage_remove(&at),
                }
                library = true;
            }
        }
        agreed.push((name, setting));
    }
    if !patch.is_empty() {
        super::prefs::update(patch, cx);
    }
    if !gone.is_empty() {
        super::prefs::remove(&gone, cx);
    }
    let db = app::db();
    for (name, setting) in &agreed {
        shared::keep(&db, name, setting);
    }
    if library {
        super::library_stores::read_again();
        crate::library::custom_order::came();
        crate::shell::reload_library(cx);
    }
}
