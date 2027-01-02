//! Dev-OS fork: what comes out soon (the own server's `calendar.ts`): the
//! followed games, those Steam's players wait for most, and the ports the
//! catalog announces. Drawn in the wishlist's page of both modes.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::App;
use serde::Deserialize;

use super::wishes::{self, Load, Slot};
use crate::marelle::{french, say};

const FRESH: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Soon {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub cover_image_url: Option<String>,
    /// "12 mars 2027", "2e trimestre 2027"…, in the server's words.
    pub when: String,
    /// The game a port is made from.
    pub game: Option<String>,
    pub origin: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Answer {
    mine: Vec<Soon>,
    popular: Vec<Soon>,
    ports: Vec<Soon>,
}

thread_local! {
    static SOON: Slot<Soon> = const { RefCell::new(None) };
}

impl Soon {
    pub fn is_port(&self) -> bool {
        self.object_id.starts_with("ext_")
    }

    pub fn path(&self) -> String {
        match self.object_id.strip_prefix("ext_") {
            Some(slug) => format!("/recompilation/{}/{slug}", self.object_id),
            None => format!(
                "/game/{}/{}?title={}",
                self.shop,
                self.object_id,
                crate::nav::encode(&self.title)
            ),
        }
    }

    pub fn line(&self) -> String {
        if !self.is_port() {
            return self.when.clone();
        }
        let parts: Vec<&str> = [&self.game, &self.origin]
            .into_iter()
            .filter_map(Option::as_deref)
            .filter(|part| !part.is_empty() && *part != self.title)
            .collect();
        parts.join(" · ")
    }

    pub fn followed(&self) -> bool {
        wishes::of(&self.shop, &self.object_id).is_some()
    }

    /// Nothing for a port: the phone alone is told of those.
    pub fn follow_words(&self) -> Option<&'static str> {
        (!self.is_port()).then(|| {
            if self.followed() {
                say("Followed", "Suivi")
            } else {
                say("Follow", "Suivre")
            }
        })
    }

    pub fn follow(&self, cx: &mut App) {
        if !self.is_port() {
            wishes::toggle(&self.shop, &self.object_id, &self.title, cx);
        }
    }
}

/// The games to come, then the announced ports; empty until they are known,
/// and with a server older than 0.11.0.
pub fn soon() -> (Rc<Vec<Soon>>, usize) {
    let list = if wishes::sampled() {
        Rc::new(sample())
    } else {
        match wishes::get(&SOON, "/profile/calendar", FRESH, |body| {
            serde_json::from_value::<Answer>(body).map(joined)
        }) {
            Load::Ready(list) => list,
            _ => Rc::default(),
        }
    };
    let games = list.iter().take_while(|one| !one.is_port()).count();
    (list, games)
}

fn joined(answer: Answer) -> Vec<Soon> {
    let Answer {
        mine,
        popular,
        ports,
    } = answer;
    mine.into_iter().chain(popular).chain(ports).collect()
}

pub fn forget() {
    SOON.with(|s| *s.borrow_mut() = None);
}

/// A followed game is out (`WISH_OUT` of the notifications).
pub fn notification(title: String) -> (String, String) {
    (
        if french() {
            format!("{title} est sorti")
        } else {
            format!("{title} is out")
        },
        say(
            "You were waiting for it: its page is open to you.",
            "Vous l’attendiez : ouvrez sa page.",
        )
        .into(),
    )
}

/// `HYDRA_DEV_WISHES=1`: made-up ones, for captures.
fn sample() -> Vec<Soon> {
    let game = |id: &str, title: &str, when: &str| Soon {
        shop: "steam".into(),
        object_id: id.into(),
        title: title.into(),
        cover_image_url: crate::marelle::steam_cover("steam", id),
        when: when.into(),
        ..Default::default()
    };
    vec![
        game("1030300", "Hollow Knight: Silksong", "12 mars 2027"),
        game("1145350", "Hades II", "2e trimestre 2027"),
        game("1086940", "Baldur's Gate 3", "2027"),
        Soon {
            shop: "launchbox".into(),
            object_id: "ext_sample".into(),
            title: "Star Fox Adventures".into(),
            game: Some("Dinosaur Planet".into()),
            origin: Some("GameCube".into()),
            ..Default::default()
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::{Answer, joined};
    use serde_json::json;

    #[test]
    fn the_games_come_before_the_ports() {
        let answer: Answer = serde_json::from_value(json!({
            "mine": [{ "shop": "steam", "objectId": "1", "title": "A", "coverImageUrl": null, "at": null, "exact": false, "when": "2027", "followed": true }],
            "popular": [{ "shop": "steam", "objectId": "2", "title": "B", "coverImageUrl": "u", "at": "2027-02-01T00:00:00Z", "exact": true, "when": "1 février 2027", "followed": false }],
            "ports": [{ "shop": "launchbox", "objectId": "ext_c", "title": "C", "coverImageUrl": null, "game": "C", "origin": "N64" }],
        }))
        .unwrap();
        let list = joined(answer);
        let ids: Vec<_> = list.iter().map(|one| one.object_id.as_str()).collect();
        assert_eq!(ids, ["1", "2", "ext_c"]);
        assert_eq!(list[1].line(), "1 février 2027");
        assert_eq!(list[2].line(), "N64");
        assert_eq!(list[2].path(), "/recompilation/ext_c/c");
    }
}
