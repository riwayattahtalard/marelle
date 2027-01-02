//! Dev-OS fork: the games the player waits for, with what Steam asks for
//! them, and the ones the shops give away right now (`/profile/wishlist` and
//! `/free-games` of the own server, 0.6.0 and later). Both modes draw them
//! with wishes_face.rs.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::api::{ApiError, Options};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::components::toast::Kind;
use crate::marelle::{french, say};

/// The server asks the shops a few times a day.
const WISHES_FRESH: Duration = Duration::from_secs(5 * 60);
const FREE_FRESH: Duration = Duration::from_secs(60 * 60);
/// After an answer that didn't come.
const AGAIN: Duration = Duration::from_secs(60);
/// The discounts an alert can wait for, in percent.
const STEPS: [i64; 3] = [25, 50, 75];

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wish {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub cover_image_url: Option<String>,
    /// Nothing while the game isn't sold (not out yet, withdrawn).
    pub price_text: Option<String>,
    /// The price without a discount, in cents.
    pub initial: Option<i64>,
    pub initial_text: Option<String>,
    #[serde(default)]
    pub discount: i64,
    pub lowest_text: Option<String>,
    /// The price to wait for, in cents; none: any discount.
    pub target: Option<i64>,
    pub target_text: Option<String>,
    /// The shop was asked about it.
    #[serde(default)]
    pub checked: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeGame {
    pub store: String,
    pub id: String,
    pub title: String,
    pub url: String,
    pub image_url: Option<String>,
    /// Until when, in RFC 3339, if the shop says.
    pub until: Option<String>,
}

#[derive(Deserialize)]
struct FreeGames {
    games: Vec<FreeGame>,
}

pub enum Load<T> {
    Loading,
    Ready(Rc<Vec<T>>),
    /// Why there is none, in words.
    Missing(&'static str),
}

impl<T> Clone for Load<T> {
    fn clone(&self) -> Self {
        match self {
            Load::Loading => Load::Loading,
            Load::Ready(list) => Load::Ready(list.clone()),
            Load::Missing(why) => Load::Missing(why),
        }
    }
}

pub(super) struct Kept<T> {
    load: Load<T>,
    /// When to ask again; none while asking.
    due: Option<Instant>,
}

pub(super) type Slot<T> = RefCell<Option<Kept<T>>>;

thread_local! {
    static WISHES: Slot<Wish> = const { RefCell::new(None) };
    static FREE: Slot<FreeGame> = const { RefCell::new(None) };
    /// The session the lists belong to.
    static SESSION: RefCell<u64> = const { RefCell::new(0) };
}

impl Wish {
    pub fn path(&self) -> String {
        format!(
            "/game/{}/{}?title={}",
            self.shop,
            self.object_id,
            crate::nav::encode(&self.title)
        )
    }

    /// What it costs now.
    pub fn price_words(&self) -> String {
        match &self.price_text {
            Some(price) => price.clone(),
            None if self.checked => say("Not sold yet", "Pas encore en vente").into(),
            None => say("Price to come", "Prix à venir").into(),
        }
    }

    /// When the player is told.
    pub fn alert_words(&self) -> String {
        match (&self.target, &self.target_text) {
            (Some(_), Some(text)) => format!("{} {text}", say("At", "Dès")),
            _ => say("Any discount", "Toute promotion").into(),
        }
    }

    /// The same, in a sentence.
    pub fn alert_sentence(&self) -> String {
        match (&self.target, &self.target_text) {
            (Some(_), Some(text)) => format!("{} {text}", say("Tell me at", "Me prévenir dès")),
            _ => say("Tell me at each discount", "Me prévenir à chaque promotion").into(),
        }
    }

    /// The alert after this one: any discount, then lower and lower prices.
    fn next_target(&self) -> Option<i64> {
        let initial = self.initial?;
        STEPS
            .iter()
            .map(|percent| initial * (100 - percent) / 100)
            .find(|price| self.target.is_none_or(|now| *price < now))
    }
}

impl FreeGame {
    pub fn store_name(&self) -> &'static str {
        match self.store.as_str() {
            "epic" => "Epic",
            "gog" => "GOG",
            _ => "Steam",
        }
    }

    /// "Epic · until 8 January"
    pub fn line(&self) -> String {
        let until = self
            .until
            .as_deref()
            .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
            .map(|at| {
                use chrono::Datelike;
                let at = at.with_timezone(&chrono::Local);
                let month = super::bilan::month_name(at.month());
                let day = match at.day() {
                    1 if french() => "1er".to_string(),
                    day => day.to_string(),
                };
                format!(" · {} {day} {month}", say("until", "jusqu’au"))
            });
        format!("{}{}", self.store_name(), until.unwrap_or_default())
    }

    /// The shop's page, in the browser: the player takes the game there.
    pub fn open(&self, cx: &mut App) {
        if self.url.starts_with("https://") && !hydra_core::test_mode::block("open a shop's page") {
            cx.open_url(&self.url);
        }
    }
}

/// Only the player's own server knows them: Hydra's is never asked.
fn own_server() -> bool {
    hydra_core::own_server::saved().is_some() || hydra_core::own_server::overridden()
}

pub(super) fn sampled() -> bool {
    std::env::var_os("HYDRA_DEV_WISHES").is_some()
}

fn needs_server() -> &'static str {
    say(
        "This needs your own server, up to date: Settings > General > My server.",
        "Il faut votre propre serveur, à jour : Réglages > Général > Mon serveur.",
    )
}

/// The wishlist; asks the server the first time.
pub fn wishes() -> Load<Wish> {
    if sampled() {
        return Load::Ready(Rc::new(sample_wishes()));
    }
    get(&WISHES, "/profile/wishlist", WISHES_FRESH, |body| {
        serde_json::from_value(body)
    })
}

/// The games given away.
pub fn free_games() -> Load<FreeGame> {
    if sampled() {
        return Load::Ready(Rc::new(sample_free()));
    }
    get(&FREE, "/free-games", FREE_FRESH, |body| {
        serde_json::from_value::<FreeGames>(body).map(|answer| answer.games)
    })
}

/// The ones that are known, for a home that waits for nothing.
pub fn free_now() -> Rc<Vec<FreeGame>> {
    match free_games() {
        Load::Ready(games) => games,
        _ => Rc::default(),
    }
}

/// Whether a game can be waited for: only Steam tells its prices.
pub fn offered(shop: &str, object_id: &str) -> bool {
    shop == "steam"
        && object_id.bytes().all(|b| b.is_ascii_digit())
        && matches!(wishes(), Load::Ready(_))
}

pub fn of(shop: &str, object_id: &str) -> Option<Wish> {
    let Load::Ready(list) = wishes() else {
        return None;
    };
    list.iter()
        .find(|w| w.shop == shop && w.object_id == object_id)
        .cloned()
}

pub(super) fn get<T: DeserializeOwned + Send + 'static>(
    slot: &'static std::thread::LocalKey<Slot<T>>,
    path: &'static str,
    fresh: Duration,
    read: fn(Value) -> serde_json::Result<Vec<T>>,
) -> Load<T> {
    if !own_server() {
        return Load::Missing(needs_server());
    }
    let api = crate::app::api();
    if !api.is_logged_in() {
        return Load::Missing(say(
            "Sign in to keep a wishlist.",
            "Connectez-vous pour garder une liste d’envies.",
        ));
    }
    let session = api.auth_generation();
    if SESSION.with(|s| s.replace(session)) != session {
        forget();
    }
    let known = slot.with(|s| {
        s.borrow_mut().as_mut().map(|kept| {
            let late = kept.due.is_some_and(|due| due <= Instant::now());
            if late {
                kept.due = None;
            }
            (kept.load.clone(), late)
        })
    });
    if let Some((load, false)) = known {
        return load;
    }
    if known.is_none() {
        slot.with(|s| {
            *s.borrow_mut() = Some(Kept {
                load: Load::Loading,
                due: None,
            })
        });
    }
    // the server writes the prices
    let language = if french() { "fr" } else { "en" };
    crate::ui_thread::spawn(
        "wishes",
        move || match api.get(path, &[("lng", language.to_string())], Options::default()) {
            Ok(body) => read(body).map_err(|error| {
                log::error!("[wishes] {path}: {error}");
                false
            }),
            Err(error) => {
                log::info!("[wishes] {path}: {error}");
                Err(matches!(error, ApiError::Status { status: 404, .. }))
            }
        },
        move |answer: Result<Vec<T>, bool>, cx| {
            if crate::app::api().auth_generation() != session {
                return;
            }
            slot.with(|s| {
                let mut kept = s.borrow_mut();
                let (load, wait) = match answer {
                    Ok(list) => (Load::Ready(Rc::new(list)), fresh),
                    // what was known stays while the server is away
                    Err(false) => match kept.take() {
                        Some(Kept {
                            load: known @ Load::Ready(_),
                            ..
                        }) => (known, AGAIN),
                        _ => (
                            Load::Missing(say(
                                "The server didn’t answer. Try again in a minute.",
                                "Le serveur n’a pas répondu. Réessayez dans une minute.",
                            )),
                            AGAIN,
                        ),
                    },
                    Err(true) => (Load::Missing(needs_server()), fresh),
                };
                *kept = Some(Kept {
                    load,
                    due: Some(Instant::now() + wait),
                });
            });
            cx.refresh_windows();
        },
    );
    known.map_or(Load::Loading, |(load, _)| load)
}

/// Another account, or the server answers again.
pub fn forget() {
    WISHES.with(|s| *s.borrow_mut() = None);
    FREE.with(|s| *s.borrow_mut() = None);
    super::release_calendar::forget();
}

/// Changes the list on screen at once.
fn change(edit: impl FnOnce(&mut Vec<Wish>), cx: &mut App) {
    WISHES.with(|s| {
        if let Some(Kept {
            load: Load::Ready(list),
            ..
        }) = s.borrow_mut().as_mut()
        {
            edit(Rc::make_mut(list));
        }
    });
    cx.refresh_windows();
}

/// Sends a change, then reads the list again: the price comes with it.
fn send(shop: &str, object_id: &str, body: Option<Value>) {
    if sampled() {
        return;
    }
    let api = crate::app::api();
    let path = format!("/profile/wishlist/{shop}/{}", crate::nav::encode(object_id));
    crate::ui_thread::spawn(
        "wish",
        move || {
            match body {
                Some(body) => api.put(&path, &body, Options::default()),
                None => api.delete(&path, Options::default()),
            }
            .map_err(|error| log::error!("[wishes] {path}: {error}"))
            .is_ok()
        },
        |sent, cx| {
            if !sent {
                super::server_away::tell(
                    Kind::Warning,
                    say(
                        "The server didn’t answer: your wishlist hasn’t changed.",
                        "Le serveur n’a pas répondu : vos envies n’ont pas changé.",
                    ),
                    String::new(),
                    cx,
                );
            }
            WISHES.with(|s| {
                if let Some(kept) = s.borrow_mut().as_mut() {
                    kept.due = Some(Instant::now());
                }
            });
            cx.refresh_windows();
        },
    );
}

pub fn add(shop: &str, object_id: &str, title: &str, cx: &mut App) {
    let wish = Wish {
        shop: shop.into(),
        object_id: object_id.into(),
        title: title.into(),
        cover_image_url: crate::marelle::steam_cover(shop, object_id),
        ..Default::default()
    };
    change(
        |list| {
            if !list.iter().any(|w| w.object_id == wish.object_id) {
                list.insert(0, wish);
            }
        },
        cx,
    );
    send(shop, object_id, Some(json!({ "title": title })));
    super::server_away::tell(
        Kind::Success,
        say(
            "Followed: you will be told of its next discount, or when it comes out",
            "Jeu suivi : vous saurez quand son prix baisse, ou quand il sort",
        ),
        String::new(),
        cx,
    );
}

pub fn remove(shop: &str, object_id: &str, cx: &mut App) {
    change(
        |list| list.retain(|w| w.shop != shop || w.object_id != object_id),
        cx,
    );
    send(shop, object_id, None);
}

pub fn toggle(shop: &str, object_id: &str, title: &str, cx: &mut App) {
    if of(shop, object_id).is_some() {
        remove(shop, object_id, cx);
    } else {
        add(shop, object_id, title, cx);
    }
}

/// The button of a game's page.
pub fn button_label(shop: &str, object_id: &str) -> &'static str {
    if of(shop, object_id).is_some() {
        say("Price followed", "Prix suivi")
    } else {
        say("Follow the price", "Suivre le prix")
    }
}

/// The next price to wait for.
pub fn next_alert(wish: &Wish, cx: &mut App) {
    if wish.initial.is_none() {
        super::server_away::tell(
            Kind::Warning,
            say(
                "This game has no price yet",
                "Ce jeu n’a pas encore de prix",
            ),
            String::new(),
            cx,
        );
        return;
    }
    let target = wish.next_target();
    let id = wish.object_id.clone();
    change(
        |list| {
            if let Some(wish) = list.iter_mut().find(|w| w.object_id == id) {
                wish.target = target;
                wish.target_text = target.map(|cents| like(wish.initial_text.as_deref(), cents));
            }
        },
        cx,
    );
    send(
        &wish.shop,
        &wish.object_id,
        Some(json!({ "title": wish.title, "target": target })),
    );
}

/// `cents` written as the shop's price is ("59,99 €", "$59.99"), until the
/// server's own words come.
fn like(price: Option<&str>, cents: i64) -> String {
    let price = price.unwrap_or("0.00");
    let digit = |c: char| c.is_ascii_digit();
    let (Some(start), Some(end)) = (price.find(digit), price.rfind(digit)) else {
        return format!("{}.{:02}", cents / 100, cents % 100);
    };
    let mark = if price[start..=end].contains(',') {
        ','
    } else {
        '.'
    };
    format!(
        "{}{}{mark}{:02}{}",
        &price[..start],
        cents / 100,
        cents % 100,
        &price[end + 1..]
    )
}

/// A price reached (`WISH_PRICE` of the notifications).
pub fn notification(title: String, price: String, discount: &str) -> (String, String) {
    let off = discount.parse::<i64>().is_ok_and(|d| d > 0);
    (
        if french() {
            format!("{title} est en promotion")
        } else {
            format!("{title} is on sale")
        },
        if off {
            format!("{price} (-{discount} %)")
        } else {
            price
        },
    )
}

/// `HYDRA_DEV_WISHES=1`: made-up lists, for captures.
fn sample_wishes() -> Vec<Wish> {
    let wish = |id: &str, title: &str, now: &str, was: i64, off: i64, target: Option<i64>| Wish {
        shop: "steam".into(),
        object_id: id.into(),
        title: title.into(),
        cover_image_url: crate::marelle::steam_cover("steam", id),
        price_text: (!now.is_empty()).then(|| now.into()),
        initial: (was > 0).then_some(was),
        initial_text: (was > 0).then(|| like(Some("0,00 €"), was)),
        discount: off,
        lowest_text: (!now.is_empty()).then(|| now.into()),
        target,
        target_text: target.map(|cents| like(Some("0,00 €"), cents)),
        checked: true,
    };
    vec![
        wish("1245620", "ELDEN RING", "35,99 €", 5999, 40, None),
        wish("1086940", "Baldur's Gate 3", "59,99 €", 5999, 0, Some(2999)),
        wish("1030300", "Hollow Knight: Silksong", "", 0, 0, None),
    ]
}

fn sample_free() -> Vec<FreeGame> {
    let game = |store: &str, id: &str, title: &str, until: Option<&str>| FreeGame {
        store: store.into(),
        id: id.into(),
        title: title.into(),
        url: "https://store.steampowered.com/".into(),
        image_url: Some(format!(
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{id}/header.jpg"
        )),
        until: until.map(str::to_string),
    };
    vec![
        game("epic", "504230", "Celeste", Some("2027-01-08T16:00:00Z")),
        game("steam", "620", "Portal 2", None),
        game("gog", "1145360", "Hades", None),
    ]
}

#[cfg(test)]
mod tests {
    use super::{Wish, like};

    #[test]
    fn the_alert_goes_lower_then_back_to_any_discount() {
        let mut wish = Wish {
            initial: Some(6000),
            ..Default::default()
        };
        let mut seen = Vec::new();
        for _ in 0..4 {
            wish.target = wish.next_target();
            seen.push(wish.target);
        }
        assert_eq!(seen, [Some(4500), Some(3000), Some(1500), None]);
        // a price typed on the phone, between two steps
        wish.target = Some(4000);
        assert_eq!(wish.next_target(), Some(3000));
        wish.initial = None;
        assert_eq!(wish.next_target(), None);
    }

    #[test]
    fn a_price_is_written_as_the_shop_does() {
        assert_eq!(like(Some("59,99 €"), 2905), "29,05 €");
        assert_eq!(like(Some("$59.99"), 1500), "$15.00");
        assert_eq!(like(None, 1500), "15.00");
    }
}
