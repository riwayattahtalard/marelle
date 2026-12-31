//! Dev-OS fork: "take a break": a message over the game each time it has run
//! for the time the player chose (off until then), as a clip's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use gpui::App;
use serde_json::{Map, Value};

use crate::marelle::{self, french, say};

pub const PREF: &str = "breakReminderMinutes";
/// The choices, in minutes; 0: never.
pub const CHOICES: [u64; 5] = [0, 30, 60, 90, 120];
const LOOK: Duration = Duration::from_secs(20);

/// What was told, per running game: the interval, and how many went by.
type Told = HashMap<String, (u64, u64)>;

thread_local! {
    static TOLD: RefCell<Told> = RefCell::default();
}

pub fn title() -> &'static str {
    say(
        "Remind me to take a break",
        "Me rappeler de faire une pause",
    )
}

pub fn label(minutes: u64) -> &'static str {
    match minutes {
        30 => say("Every 30 min", "Toutes les 30 min"),
        60 => say("Every hour", "Toutes les heures"),
        90 => say("Every hour and a half", "Toutes les 1 h 30"),
        120 => say("Every 2 hours", "Toutes les 2 heures"),
        _ => say("Never", "Jamais"),
    }
}

pub fn minutes() -> u64 {
    crate::services::prefs::get()
        .get(PREF)
        .and_then(Value::as_u64)
        .filter(|m| CHOICES.contains(m))
        .unwrap_or(0)
}

pub fn set(minutes: u64, cx: &mut App) {
    crate::services::prefs::update(Map::from_iter([(PREF.into(), minutes.into())]), cx);
}

pub fn next(minutes: u64) -> u64 {
    let at = CHOICES.iter().position(|m| *m == minutes).unwrap_or(0);
    CHOICES[(at + 1) % CHOICES.len()]
}

/// The games to speak of now. One seen for the first time, or with another
/// interval, waits for its next one.
fn due(told: &mut Told, running: &[(String, u64)], minutes: u64) -> Vec<(String, u64)> {
    told.retain(|key, _| running.iter().any(|(id, _)| id == key));
    if minutes == 0 {
        told.clear();
        return Vec::new();
    }
    running
        .iter()
        .filter(|(id, played)| {
            let count = played / (minutes * 60_000);
            let before = told.insert(id.clone(), (minutes, count));
            before.is_some_and(|(every, last)| every == minutes && count > last)
        })
        .cloned()
        .collect()
}

pub fn init(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            cx.update(look);
        }
    })
    .detach();
}

fn look(cx: &mut App) {
    let minutes = minutes();
    let running = crate::services::games::running_sessions();
    let games = TOLD.with(|t| due(&mut t.borrow_mut(), &running, minutes));
    if let Some((id, played)) = games.first() {
        tell(id, *played, cx);
    }
}

fn tell(id: &str, played: u64, cx: &mut App) {
    let time = marelle::hours(played as f64);
    let name = id
        .split_once(':')
        .and_then(|(shop, object)| crate::app::find_library_game(shop, object))
        .map(|group| group.game.title().to_string());
    let line = match (name, french()) {
        (Some(name), true) => format!("{name} : {time} de jeu"),
        (Some(name), false) => format!("{name}: {time} played"),
        (None, true) => format!("{time} de jeu"),
        (None, false) => format!("{time} played"),
    };
    crate::screenshots::feedback::show_note(
        say("Time for a break?", "Une petite pause ?").into(),
        line,
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::{Told, due, next};

    const MINUTE: u64 = 60_000;

    #[test]
    fn it_speaks_once_an_interval() {
        let mut told = Told::default();
        let mut at = |minutes: u64, every: u64| {
            due(&mut told, &[("steam:1".into(), minutes * MINUTE)], every).len()
        };
        assert_eq!(at(1, 60), 0);
        assert_eq!(at(59, 60), 0);
        assert_eq!(at(60, 60), 1);
        assert_eq!(at(61, 60), 0);
        assert_eq!(at(121, 60), 1);
        // another interval: not at once
        assert_eq!(at(122, 30), 0);
        assert_eq!(at(150, 30), 1);
        assert_eq!(at(200, 0), 0);
        assert_eq!(at(201, 30), 0);
    }

    #[test]
    fn a_game_found_already_running_waits_for_its_next_interval() {
        let mut told = Told::default();
        assert!(due(&mut told, &[("steam:1".into(), 200 * MINUTE)], 60).is_empty());
        assert!(due(&mut told, &[], 60).is_empty());
        assert!(told.is_empty());
    }

    #[test]
    fn the_choices_go_round() {
        assert_eq!(next(0), 30);
        assert_eq!(next(120), 0);
        assert_eq!(next(7), 30);
    }
}
