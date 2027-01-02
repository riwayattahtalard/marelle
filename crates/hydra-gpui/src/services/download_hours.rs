//! Dev-OS fork: when downloads may run: only within the hours the player
//! chose, and not while a game runs. Both are off until they are ticked. A
//! download held back is an ordinary paused one: « Reprendre » starts it all
//! the same, and it then goes on until the end.

use std::cell::RefCell;
use std::time::Duration;

use chrono::Timelike;
use gpui::App;
use hydra_downloads::layout;
use serde_json::{Map, Value, json};

use super::{downloads, games, prefs};
use crate::marelle::{french, say};

/// Hold downloads while a game runs.
pub const WAIT: &str = "downloadsWaitWhilePlaying";
/// Only within `FROM` and `TO`, hours of the day.
pub const HOURS: &str = "downloadsInHours";
pub const FROM: &str = "downloadsFromHour";
pub const TO: &str = "downloadsToHour";
/// What was held back, for the next time the app opens.
const HELD: &str = "downloadsHeld";
const LOOK: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub wait: bool,
    pub hours: bool,
    pub from: u32,
    pub to: u32,
}

/// Why a download has to wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Playing,
    Hour,
}

impl Choice {
    fn read(prefs: &Map<String, Value>) -> Self {
        let hour = |key: &str, default: u32| {
            prefs
                .get(key)
                .and_then(Value::as_u64)
                .filter(|h| *h < 24)
                .map_or(default, |h| h as u32)
        };
        Choice {
            wait: prefs::flag(prefs, WAIT),
            hours: prefs::flag(prefs, HOURS),
            from: hour(FROM, 23),
            to: hour(TO, 7),
        }
    }

    pub fn get() -> Self {
        Self::read(&prefs::get())
    }

    /// The same hour twice: the whole day.
    fn within(&self, hour: u32) -> bool {
        match self.from.cmp(&self.to) {
            std::cmp::Ordering::Equal => true,
            std::cmp::Ordering::Less => (self.from..self.to).contains(&hour),
            std::cmp::Ordering::Greater => hour >= self.from || hour < self.to,
        }
    }

    fn why_not(&self, hour: u32, playing: bool) -> Option<Why> {
        if self.wait && playing {
            return Some(Why::Playing);
        }
        (self.hours && !self.within(hour)).then_some(Why::Hour)
    }
}

/// What was held back and what the player let through since.
#[derive(Clone, Debug, Default, PartialEq)]
struct State {
    held: Vec<String>,
    passed: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
struct Steps {
    pause: Option<String>,
    resume: Vec<String>,
}

impl State {
    /// `active`: the download that runs now.
    fn step(&mut self, allowed: bool, active: Option<&str>) -> Steps {
        if allowed {
            self.passed.clear();
            return Steps {
                resume: std::mem::take(&mut self.held),
                pause: None,
            };
        }
        let Some(active) = active else {
            return Steps::default();
        };
        if let Some(at) = self.held.iter().position(|key| key == active) {
            // resumed by hand since
            let key = self.held.remove(at);
            self.passed.push(key);
        }
        if self.passed.iter().any(|key| key == active) {
            return Steps::default();
        }
        self.held.push(active.to_string());
        Steps {
            pause: Some(active.to_string()),
            resume: Vec::new(),
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn hour(hour: u32) -> String {
    if french() {
        format!("{hour} h")
    } else {
        format!("{hour:02}:00")
    }
}

pub fn wait_title() -> &'static str {
    say(
        "Pause downloads while a game runs",
        "Mettre les téléchargements en pause pendant que je joue",
    )
}

pub fn hours_title(choice: &Choice) -> String {
    let (from, to) = (hour(choice.from), hour(choice.to));
    if french() {
        format!("Télécharger seulement de {from} à {to}")
    } else {
        format!("Download only from {from} to {to}")
    }
}

pub fn set(key: &str, value: Value, cx: &mut App) {
    prefs::update(Map::from_iter([(key.to_string(), value)]), cx);
    look(cx);
}

/// An hour later or earlier.
pub fn turn(key: &str, hour: u32, later: bool, cx: &mut App) {
    set(key, json!((hour + if later { 1 } else { 23 }) % 24), cx);
}

pub fn init(cx: &mut App) {
    let held = prefs::get()
        .get(HELD)
        .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
        .unwrap_or_default();
    STATE.with(|s| s.borrow_mut().held = held);
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            cx.update(look);
        }
    })
    .detach();
}

fn split(key: &str) -> Option<(&str, &str)> {
    key.split_once(':')
}

fn is_paused(key: &str) -> bool {
    layout::get(&crate::app::db(), key).is_some_and(|d| layout::status(&d) == "paused")
}

fn look(cx: &mut App) {
    let Some(manager) = downloads::manager() else {
        return;
    };
    let choice = Choice::get();
    let why = choice.why_not(chrono::Local::now().hour(), games::any_running());
    let active = downloads::state(cx).and_then(|d| {
        let d = d.read(cx);
        d.last_packet.as_ref().map(|p| p.game_id.clone())
    });
    // a packet says nothing of one that was just paused
    let active = active.filter(|key| manager.has_active_download() && !is_paused(key));
    let (before, steps, after) = STATE.with(|s| {
        let mut state = s.borrow_mut();
        let before = state.held.clone();
        let steps = state.step(why.is_none(), active.as_deref());
        (before, steps, state.held.clone())
    });
    if before != after {
        prefs::update(Map::from_iter([(HELD.to_string(), json!(after))]), cx);
    }
    if let Some((shop, object_id)) = steps.pause.as_deref().and_then(split) {
        if downloads::requires_pause_confirmation(shop, object_id) {
            // it would start from nothing again: it is let through
            STATE.with(|s| {
                let mut state = s.borrow_mut();
                let key = format!("{shop}:{object_id}");
                state.held.retain(|held| *held != key);
                state.passed.push(key);
            });
            return;
        }
        downloads::pause(shop, object_id, false);
        log::info!("[downloads] {shop}:{object_id} waits: {why:?}");
        let line = match why {
            Some(Why::Hour) => {
                say("It goes on at", "Il reprendra à").to_string() + " " + &hour(choice.from) + "."
            }
            _ => say(
                "It goes on when the game closes.",
                "Il reprendra quand le jeu sera fermé.",
            )
            .to_string(),
        };
        super::server_away::tell(
            crate::components::toast::Kind::Warning,
            say("Download on hold", "Téléchargement en attente"),
            line,
            cx,
        );
    }
    for (at, key) in steps.resume.iter().filter(|key| is_paused(key)).enumerate() {
        let Some((shop, object_id)) = split(key) else {
            continue;
        };
        log::info!("[downloads] {key} goes on");
        // the first one runs, the others wait behind it in their order
        downloads::resume(
            shop,
            object_id,
            if at == 0 { "queueIfActive" } else { "queue" },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIGHT: Choice = Choice {
        wait: false,
        hours: true,
        from: 23,
        to: 7,
    };

    #[test]
    fn the_hours_go_past_midnight() {
        let open: Vec<u32> = (0..24)
            .filter(|h| NIGHT.why_not(*h, true).is_none())
            .collect();
        assert_eq!(open, [0, 1, 2, 3, 4, 5, 6, 23]);
        let day = Choice {
            from: 9,
            to: 12,
            ..NIGHT
        };
        assert!(day.within(9) && day.within(11) && !day.within(12) && !day.within(0));
        assert!(
            Choice {
                from: 5,
                to: 5,
                ..NIGHT
            }
            .within(20)
        );
        let wait = Choice {
            wait: true,
            hours: false,
            ..NIGHT
        };
        assert_eq!(wait.why_not(12, true), Some(Why::Playing));
        assert_eq!(wait.why_not(12, false), None);
    }

    #[test]
    fn what_was_held_goes_on_and_a_hand_wins() {
        let mut state = State::default();
        let pause = |key: &str| Steps {
            pause: Some(key.into()),
            resume: Vec::new(),
        };
        assert_eq!(state.step(false, Some("steam:1")), pause("steam:1"));
        // the next of the queue started in its place
        assert_eq!(state.step(false, Some("steam:2")), pause("steam:2"));
        assert_eq!(state.step(false, None), Steps::default());
        // the player resumed the first: it runs to its end
        assert_eq!(state.step(false, Some("steam:1")), Steps::default());
        assert_eq!(state.step(false, Some("steam:1")), Steps::default());
        assert_eq!(state.step(true, Some("steam:1")).resume, ["steam:2"]);
        assert_eq!(state.step(true, None), Steps::default());
        // another day, it is held again
        assert_eq!(state.step(false, Some("steam:1")), pause("steam:1"));
    }
}
