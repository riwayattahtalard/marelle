//! Dev-OS fork: "What to play tonight?" (`/tonight`), from "To finish" on
//! both homes: three installed games that suit the time there is
//! (`hydra_core::tonight`), and three others on demand.

use std::cell::Cell;

use hydra_core::library::Presentation;
use hydra_core::play_status::{self, PlayStatus};
use hydra_core::tonight::{Candidate, Reason, judge};

use super::{battery, to_finish};
use crate::marelle::{self, say};

const HOUR: f64 = 3_600_000.;
const DAY: f64 = 24. * HOUR;
/// Games offered at a time.
pub const SHOWN: usize = 3;
/// The time there is, in minutes; the last one is a whole evening.
pub const TIMES: [u32; 4] = [30, 60, 120, 240];

thread_local! {
    static MINUTES: Cell<u32> = const { Cell::new(60) };
    /// "Other ideas" asked for.
    static TURN: Cell<usize> = const { Cell::new(0) };
}

pub struct Offer {
    pub group: Presentation,
    pub why: String,
}

impl Offer {
    pub fn key(&self) -> String {
        self.group.game.id().to_string()
    }

    pub fn path(&self) -> String {
        format!(
            "/game/{}/{}?title={}",
            self.group.catalogue_shop,
            self.group.catalogue_object_id,
            crate::nav::encode(self.group.game.title())
        )
    }
}

pub fn name() -> &'static str {
    say("What to play tonight?", "Que jouer ce soir ?")
}

pub fn explain() -> &'static str {
    say(
        "Among the games installed on this PC, for the time you have.",
        "Parmi les jeux installés sur ce PC, selon le temps disponible.",
    )
}

pub fn time_words(minutes: u32) -> &'static str {
    match minutes {
        30 => "30 min",
        60 => say("1 hour", "1 h"),
        120 => say("2 hours", "2 h"),
        _ => say("The whole evening", "Toute la soirée"),
    }
}

pub fn minutes() -> u32 {
    MINUTES.get()
}

pub fn set_minutes(minutes: u32) {
    MINUTES.set(minutes);
    TURN.set(0);
}

pub fn others() {
    TURN.set(TURN.get() + 1);
}

/// The page opens: the best ones again.
pub fn opened() {
    TURN.set(0);
}

fn why(reason: Reason, game: &Candidate, last: i64) -> String {
    let about = |hours: f64| {
        let halves = (hours * 2.).round() / 2.;
        marelle::hours(halves.max(0.5) * HOUR)
    };
    let story = |words: &str| match game.left {
        Some(left) if marelle::french() => format!("{words} : environ {}", about(left)),
        Some(left) => format!("{words}: about {}", about(left)),
        None => words.to_string(),
    };
    let when = marelle::decapital(&marelle::when_played(last));
    match reason {
        Reason::Finish => match game.left {
            Some(left) if marelle::french() => {
                format!("De quoi le finir : encore environ {}", about(left))
            }
            Some(left) => format!("Time to finish it: about {} left", about(left)),
            None => String::new(),
        },
        Reason::Nearly => match game.left {
            Some(left) if marelle::french() => {
                format!("Bientôt fini : encore environ {}", about(left))
            }
            Some(left) => format!("Nearly over: about {} left", about(left)),
            None => String::new(),
        },
        Reason::OneSitting => story(say("Done in one sitting", "Se finit d’une traite")),
        Reason::Begin => story(say("To begin", "À commencer")),
        Reason::Going if last > 0 && marelle::french() => format!("En cours, joué {when}"),
        Reason::Going if last > 0 => format!("Under way, played {when}"),
        Reason::Going => say("Under way", "En cours").into(),
        Reason::Back if last > 0 && marelle::french() => format!("À reprendre, joué {when}"),
        Reason::Back if last > 0 => format!("To pick up again, played {when}"),
        Reason::Back => say("To pick up again", "À reprendre").into(),
        Reason::Again => say(
            "Story over, for the fun of it",
            "Histoire finie, pour le plaisir",
        )
        .into(),
    }
}

/// The offers for the time chosen, and whether there are others.
pub fn offers(groups: &[Presentation]) -> (Vec<Offer>, bool) {
    let hours = f64::from(minutes()) / 60.;
    let now = chrono::Utc::now().timestamp_millis();
    let mut found: Vec<(f64, Offer)> = groups
        .iter()
        .filter(|group| group.game.is_installed() || group.game.shop() == "launchbox")
        .filter_map(|group| {
            let game = &group.game;
            let last = marelle::last_played_ms(game).filter(|at| *at > 0);
            let status: Option<PlayStatus> = play_status::of(game);
            let candidate = Candidate {
                status,
                played: game.displayed_play_time() / HOUR,
                left: to_finish::hours_left(group),
                idle_days: last.map(|at| (now - at).max(0) as f64 / DAY),
                favorite: game.0.get("favorite").and_then(|v| v.as_bool()) == Some(true),
                battery: battery::hours_now(game),
            };
            // a classic nobody asked for would be offered by the hundred
            if game.shop() == "launchbox" && status.is_none() && last.is_none() {
                return None;
            }
            let (score, reason) = judge(&candidate, hours)?;
            let mut why = why(reason, &candidate, last.unwrap_or(0));
            if let Some(left) = candidate.battery.filter(|left| *left < hours) {
                let time = battery::words((left * 60.) as u32);
                why.push_str(&if marelle::french() {
                    format!(" · la batterie tiendrait {time}")
                } else {
                    format!(" · the battery would last {time}")
                });
            }
            let offer = Offer {
                group: group.clone(),
                why,
            };
            Some((score, offer))
        })
        .collect();
    found.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then_with(|| a.1.group.game.title().cmp(b.1.group.game.title()))
    });
    let more = found.len() > SHOWN;
    let from = if more {
        (TURN.get() % found.len().div_ceil(SHOWN)) * SHOWN
    } else {
        0
    };
    let offers = found
        .into_iter()
        .skip(from)
        .take(SHOWN)
        .map(|(_, offer)| offer)
        .collect();
    (offers, more)
}

pub fn nothing() -> &'static str {
    say(
        "No installed game to offer yet.",
        "Aucun jeu installé à proposer pour l’instant.",
    )
}
