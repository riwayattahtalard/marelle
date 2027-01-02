//! Dev-OS fork: the achievements still to get, in the overlay's panel: how
//! many there are, and the ones most players have, which come first. Read on
//! a worker while the panel is open, and again now and then.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::{Div, FontWeight, ParentElement, Styled, div, px, rgb};
use hydra_core::achievements::Achievement;

use crate::marelle::{french, say};

/// Those shown.
const MOST: usize = 5;
const AGAIN: Duration = Duration::from_secs(45);
const LINE: f32 = 18.;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    unlocked: usize,
    total: usize,
    /// Name, and what to do.
    next: Vec<(String, String)>,
}

struct Known {
    key: String,
    asked: Instant,
    left: Left,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn known() -> std::sync::MutexGuard<'static, Option<Known>> {
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What is known of the game `shop:id` now; asked when it is old.
pub fn of(key: &str) -> Left {
    let mut known = known();
    let same = known.take_if(|known| known.key == key);
    let left = same.as_ref().map(|k| k.left.clone()).unwrap_or_default();
    let fresh = same
        .as_ref()
        .is_some_and(|known| known.asked.elapsed() < AGAIN);
    *known = Some(match same {
        Some(known) if fresh => known,
        _ => {
            ask(key.to_string());
            Known {
                key: key.to_string(),
                asked: Instant::now(),
                left: left.clone(),
            }
        }
    });
    left
}

fn ask(key: String) {
    std::thread::spawn(move || {
        let Some((shop, id)) = key.split_once(':') else {
            return;
        };
        let all = hydra_core::achievements::unlocked_achievements_with(
            &crate::app::api(),
            &crate::app::db(),
            hydra_core::achievement_store::memory(),
            shop,
            id,
            true,
        );
        match all {
            Ok(all) => {
                if let Some(known) = known().as_mut().filter(|known| known.key == key) {
                    known.left = left(&all);
                }
            }
            Err(error) => log::info!("[overlay] the achievements of {key}: {error}"),
        }
    });
}

fn left(all: &[Achievement]) -> Left {
    let mut locked: Vec<&Achievement> = all.iter().filter(|a| !a.unlocked).collect();
    // the ones most players have; those nothing is known of last
    locked.sort_by(|a, b| {
        let share = |one: &Achievement| one.global_unlock_percentage.unwrap_or(-1.);
        share(b).total_cmp(&share(a))
    });
    let secret = || say("Secret", "Secret").to_string();
    Left {
        unlocked: all.len() - locked.len(),
        total: all.len(),
        next: locked
            .into_iter()
            .take(MOST)
            .map(|one| {
                let told = one.description.trim();
                // a secret one stays one
                let words = if one.hidden || told.is_empty() {
                    if one.hidden { secret() } else { String::new() }
                } else {
                    told.to_string()
                };
                (one.display_name.clone(), words)
            })
            .collect(),
    }
}

impl Left {
    pub fn is_empty(&self) -> bool {
        self.total == 0
    }

    /// What it takes of the panel, with the gaps around it.
    pub fn height(&self) -> f32 {
        if self.is_empty() {
            return 0.;
        }
        26. + LINE * (1 + self.next.len()) as f32
    }

    pub fn render(&self) -> Div {
        let count = match (french(), self.next.is_empty()) {
            (true, true) => format!("Tous obtenus ({})", self.total),
            (false, true) => format!("All of them ({})", self.total),
            (true, _) => format!("{} sur {}, à obtenir :", self.unlocked, self.total),
            (false, _) => format!("{} of {}, still to get:", self.unlocked, self.total),
        };
        let line = || {
            div()
                .w_full()
                .truncate()
                .text_size(px(13.))
                .line_height(px(LINE))
        };
        div()
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .flex_none()
                    .w(px(132.))
                    .text_size(px(12.))
                    .line_height(px(LINE))
                    .text_color(rgb(0xa8a8a8))
                    .child(say("Achievements", "Succès")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .child(line().text_color(rgb(0xe4e4e4)).child(count))
                    .children(self.next.iter().map(|(name, words)| {
                        let text = match words.is_empty() {
                            true => name.clone(),
                            false => format!("{name} · {words}"),
                        };
                        line()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(crate::marelle::CITRON))
                            .child(text)
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str, unlocked: bool, share: Option<f64>, hidden: bool) -> Achievement {
        Achievement {
            display_name: name.into(),
            description: format!("do {name}"),
            unlocked,
            hidden,
            global_unlock_percentage: share,
            ..Achievement::default()
        }
    }

    #[test]
    fn the_ones_most_players_have_come_first_and_secrets_stay_secret() {
        let all = [
            one("rare", false, Some(2.), false),
            one("done", true, Some(90.), false),
            one("unknown", false, None, false),
            one("common", false, Some(60.), true),
        ];
        let left = left(&all);
        assert_eq!((left.unlocked, left.total), (1, 4));
        let names: Vec<&str> = left.next.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["common", "rare", "unknown"]);
        assert!(!left.next[0].1.contains("do common"));
        assert_eq!(left.next[1].1, "do rare");
        assert_eq!(left.height(), 26. + 4. * LINE);
        assert_eq!(Left::default().height(), 0.);
    }
}
