//! Dev-OS fork: the battery of a machine that has one: its charge, and what
//! each game draws from it, measured while it is played unplugged
//! (`batteryUse` in the game's record, this PC only).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hydra_core::library::LibraryGame;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::marelle::say;

pub const FIELD: &str = "batteryUse";
/// Less than this says nothing of what a game draws.
const LEAST: Duration = Duration::from_secs(10 * 60);
const LEAST_PERCENT: u8 = 3;
/// Older sessions fade past this many hours.
const MOST_HOURS: f32 = 6.;

/// How long a reading stands.
const FRESH: Duration = Duration::from_secs(20);

/// When it was read, and what it said.
type Reading = (Instant, Option<(u8, bool)>);

/// The charge in percent and whether it is plugged in; None without a
/// battery.
pub fn charge() -> Option<(u8, bool)> {
    thread_local! {
        static LAST: Cell<Option<Reading>> = const { Cell::new(None) };
    }
    LAST.with(|last| match last.get() {
        Some((at, charge)) if at.elapsed() < FRESH => charge,
        _ => {
            let charge = read();
            last.set(Some((Instant::now(), charge)));
            charge
        }
    })
}

#[cfg(windows)]
pub fn read() -> Option<(u8, bool)> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    /// BatteryFlag: no system battery.
    const NO_BATTERY: u8 = 128;
    // SAFETY: a plain struct the call fills
    let status = unsafe {
        let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
        (GetSystemPowerStatus(&mut status) != 0).then_some(status)?
    };
    // 255: unknown
    if status.BatteryFlag == 255
        || status.BatteryFlag & NO_BATTERY != 0
        || status.BatteryLifePercent > 100
    {
        return None;
    }
    Some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

#[cfg(target_os = "linux")]
pub fn read() -> Option<(u8, bool)> {
    std::fs::read_dir("/sys/class/power_supply")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("BAT"))
        })
        .find_map(|path| {
            let text = |name: &str| std::fs::read_to_string(path.join(name)).ok();
            Some((
                text("capacity")?.trim().parse().ok()?,
                text("status").is_some_and(|s| s.trim() != "Discharging"),
            ))
        })
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn read() -> Option<(u8, bool)> {
    None
}

/// What was drawn from the battery, over how long.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Use {
    percent: f32,
    hours: f32,
}

impl Use {
    fn with(self, percent: f32, hours: f32) -> Self {
        let keep = if self.hours > MOST_HOURS {
            MOST_HOURS / self.hours
        } else {
            1.
        };
        Use {
            percent: self.percent * keep + percent,
            hours: self.hours * keep + hours,
        }
    }

    fn per_hour(self) -> Option<f32> {
        (self.hours > 0. && self.percent > 0.).then(|| self.percent / self.hours)
    }
}

/// By power limit in watts, 0 without one: the limit changes everything.
type Uses = BTreeMap<String, Use>;

fn uses(game: Option<&Value>) -> Uses {
    game.and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// A stretch played on the battery, from one reading to the next.
pub struct Stretch {
    key: String,
    watts: u32,
    from: u8,
    since: Instant,
}

impl Stretch {
    pub fn new(key: &str, watts: Option<u32>, percent: u8) -> Self {
        Stretch {
            key: key.into(),
            watts: watts.unwrap_or(0),
            from: percent,
            since: Instant::now(),
        }
    }

    pub fn is_of(&self, key: &str, watts: Option<u32>) -> bool {
        self.key == key && self.watts == watts.unwrap_or(0)
    }

    /// Keeps what it says, when it lasted enough.
    pub fn end(self, percent: u8) {
        let (time, drawn) = (self.since.elapsed(), self.from.saturating_sub(percent));
        if time < LEAST || drawn < LEAST_PERCENT {
            return;
        }
        let hours = time.as_secs_f32() / 3600.;
        let saved =
            hydra_core::library_actions::update_game_record(&crate::app::db(), &self.key, |game| {
                let mut uses = uses(game.get(FIELD));
                let watts = uses.entry(self.watts.to_string()).or_default();
                *watts = watts.with(drawn.into(), hours);
                game.insert(FIELD.into(), json!(uses));
            });
        match saved {
            Ok(_) => log::info!("[battery] {}: {drawn} % in {hours:.2} h", self.key),
            Err(error) => log::warn!("[battery] {} could not be saved: {error}", self.key),
        }
    }
}

/// How long the game can be played on `percent` of the battery with this
/// power limit, once that was measured.
fn minutes_left(uses: &Uses, watts: Option<u32>, percent: u8) -> Option<u32> {
    let per_hour = uses.get(&watts.unwrap_or(0).to_string())?.per_hour()?;
    let minutes = f32::from(percent) / per_hour * 60.;
    // to five minutes: it is an estimate
    Some(((minutes / 5.).round() * 5.).max(5.) as u32)
}

pub fn words(minutes: u32) -> String {
    let fr = crate::app::i18n().language().starts_with("fr");
    match (minutes / 60, minutes % 60, fr) {
        (0, m, _) => format!("{m} min"),
        (h, m, true) => format!("{h} h {m:02}"),
        (h, 0, false) => format!("{h} h"),
        (h, m, false) => format!("{h} h {m} min"),
    }
}

/// « 2 h 10 » with what is left in the battery, or on a full one.
pub fn time_left(game: &LibraryGame, watts: Option<u32>, full: bool) -> Option<String> {
    let percent = if full { 100 } else { charge()?.0 };
    minutes_left(&uses(game.get(FIELD)), watts, percent).map(words)
}

/// Hours the game can still be played, while the PC runs on its battery.
pub fn hours_now(game: &LibraryGame) -> Option<f64> {
    let (percent, _) = charge().filter(|(_, plugged)| !plugged)?;
    let watts = super::device_profile::Profile::of(game).on(false).watts;
    minutes_left(&uses(game.get(FIELD)), watts, percent).map(|minutes| f64::from(minutes) / 60.)
}

/// How long each game measured lasts on a full battery, the longest first.
pub fn lasting() -> Vec<(String, String)> {
    let mut games: Vec<(String, u32)> = crate::app::library()
        .iter()
        .filter_map(|row| {
            let watts = super::device_profile::Profile::of(&row.game)
                .on(false)
                .watts;
            let minutes = minutes_left(&uses(row.game.get(FIELD)), watts, 100)?;
            Some((row.game.title().to_string(), minutes))
        })
        .collect();
    games.sort_by_key(|(_, minutes)| std::cmp::Reverse(*minutes));
    let words = |(title, minutes)| (title, format!("≈ {}", words(minutes)));
    games.into_iter().map(words).collect()
}

/// The row of a game's page: with what is left in the battery, or on a full
/// one while the PC is plugged in.
pub fn row(game: &LibraryGame) -> Option<(&'static str, String)> {
    let (_, plugged) = charge()?;
    let watts = super::device_profile::Profile::of(game).on(false).watts;
    let label = if plugged {
        say("On a full battery", "Batterie pleine")
    } else {
        say("Battery", "Autonomie")
    };
    Some((label, format!("≈ {}", time_left(game, watts, plugged)?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    #[test]
    fn what_a_game_draws_gives_the_time_left() {
        let use_ = Use::default().with(10., 0.5);
        assert_eq!(use_.per_hour(), Some(20.));
        let uses = Uses::from([("13".to_string(), use_)]);
        assert_eq!(minutes_left(&uses, Some(13), 50), Some(150));
        // another limit was never measured
        assert_eq!(minutes_left(&uses, None, 50), None);
        assert_eq!(minutes_left(&uses, Some(13), 1), Some(5));
    }

    #[test]
    fn old_sessions_fade() {
        let mut use_ = Use::default().with(200., 10.);
        for _ in 0..6 {
            use_ = use_.with(10., 1.);
        }
        let per_hour = use_.per_hour().unwrap();
        assert!(per_hour < 16., "{per_hour}");
    }

    #[test]
    fn a_record_reads_what_it_wrote() {
        let uses = Uses::from([(
            "0".to_string(),
            Use {
                percent: 5.,
                hours: 0.5,
            },
        )]);
        let game: Map<String, Value> = Map::from_iter([(FIELD.to_string(), json!(uses))]);
        assert_eq!(super::uses(game.get(FIELD)), uses);
        assert!(super::uses(Some(&json!("x"))).is_empty());
    }
}
