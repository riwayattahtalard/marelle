//! Dev-OS fork: one change for several games of the library at once
//! (`/organize`): the status, the collections, the favorites, and who sees
//! them. Each game goes through the same calls as when it is changed alone.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::App;
use hydra_core::library::{LibraryGame, Presentation};
use hydra_core::library_actions::{self, Visibility};
use hydra_core::play_status::{self, PlayStatus};
use hydra_db::keys;
use serde_json::{Map, Value};

use crate::app;
use crate::components::toast::Kind as Tone;
use crate::marelle::{french, say};

/// Which games the page lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    All,
    NoStatus,
    NoShelf,
    Installed,
    Hidden,
}

impl Shown {
    pub const ALL: [Shown; 5] = [
        Shown::All,
        Shown::NoStatus,
        Shown::NoShelf,
        Shown::Installed,
        Shown::Hidden,
    ];

    pub fn words(self) -> &'static str {
        match self {
            Shown::All => say("All", "Tous"),
            Shown::NoStatus => say("Without a status", "Sans statut"),
            Shown::NoShelf => say("In no collection", "Dans aucune collection"),
            Shown::Installed => say("Installed", "Installés"),
            Shown::Hidden => say("Hidden from others", "Masqués aux autres"),
        }
    }

    fn has(self, group: &Presentation) -> bool {
        match self {
            Shown::All => true,
            Shown::NoStatus => play_status::of(&group.game).is_none(),
            Shown::NoShelf => shelves(&group.game).is_empty(),
            Shown::Installed => group.game.is_installed(),
            Shown::Hidden => hidden(&group.game),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Status(Option<PlayStatus>),
    Favorite(bool),
    /// In or out of this collection.
    Shelf(String, bool),
    /// From the other players.
    Hide(bool),
}

thread_local! {
    static SHOWN: Cell<Shown> = const { Cell::new(Shown::All) };
    /// The games ticked, by their key.
    static PICKED: RefCell<Rc<BTreeSet<String>>> = RefCell::default();
    /// How many a change is made on; 0: none is.
    static CHANGING: Cell<usize> = const { Cell::new(0) };
}
static DONE: AtomicUsize = AtomicUsize::new(0);

pub fn key(group: &Presentation) -> String {
    keys::game(group.game.shop(), group.game.object_id())
}

fn shelves(game: &LibraryGame) -> Vec<String> {
    library_actions::collection_id_list(game.get("collectionIds"))
}

fn hidden(game: &LibraryGame) -> bool {
    game.flag("isHiddenFromOthers")
}

pub fn shown() -> Shown {
    SHOWN.with(Cell::get)
}

pub fn set_shown(shown: Shown, cx: &mut App) {
    SHOWN.with(|s| s.set(shown));
    cx.refresh_windows();
}

pub fn picked() -> Rc<BTreeSet<String>> {
    PICKED.with(|picked| picked.borrow().clone())
}

/// How far a change is: games done, and how many there are.
pub fn progress() -> Option<(usize, usize)> {
    let all = CHANGING.with(Cell::get);
    (all > 0).then(|| (DONE.load(Ordering::Relaxed).min(all), all))
}

fn set_picked(picked: BTreeSet<String>, cx: &mut App) {
    PICKED.with(|p| *p.borrow_mut() = Rc::new(picked));
    cx.refresh_windows();
}

pub fn toggle(key: &str, cx: &mut App) {
    let mut all = (*picked()).clone();
    if !all.remove(key) {
        all.insert(key.to_string());
    }
    set_picked(all, cx);
}

/// The games the page lists, by title. The ticked ones stay until the page
/// is left, or the next change would lose sight of them.
pub fn listed() -> Vec<Presentation> {
    let (shown, picked) = (shown(), picked());
    let mut all: Vec<Presentation> = app::library()
        .iter()
        .filter(|group| shown.has(group) || picked.contains(&key(group)))
        .map(|group| (*group).clone())
        .collect();
    all.sort_by_cached_key(|group| group.game.title().to_lowercase());
    all
}

/// Ticks every game listed, or none when they all are.
pub fn pick_all(cx: &mut App) {
    let all: BTreeSet<String> = listed().iter().map(key).collect();
    let picked = picked();
    if all.iter().all(|one| picked.contains(one)) {
        return set_picked(BTreeSet::new(), cx);
    }
    set_picked(all, cx);
}

pub fn left() {
    PICKED.with(|p| *p.borrow_mut() = Rc::default());
}

fn picked_groups() -> Vec<Presentation> {
    let picked = picked();
    app::library()
        .iter()
        .filter(|group| picked.contains(&key(group)))
        .map(|group| (*group).clone())
        .collect()
}

/// What the ticked games already are: a choice that holds for all is lit, and
/// pressing it undoes it.
pub struct Common {
    pub status: Option<PlayStatus>,
    pub favorite: bool,
    pub hidden: bool,
    shelves: Vec<String>,
}

impl Common {
    pub fn is_in(&self, shelf: &str) -> bool {
        self.shelves.iter().any(|one| one == shelf)
    }
}

pub fn common() -> Common {
    let games = picked_groups();
    common_of(games.iter().map(|group| &group.game))
}

fn common_of<'a>(mut games: impl Iterator<Item = &'a LibraryGame>) -> Common {
    let Some(first) = games.next() else {
        return Common {
            status: None,
            favorite: false,
            hidden: false,
            shelves: Vec::new(),
        };
    };
    let mut common = Common {
        status: play_status::of(first),
        favorite: first.flag("favorite"),
        hidden: hidden(first),
        shelves: shelves(first),
    };
    for game in games {
        common.status = common.status.filter(|s| play_status::of(game) == Some(*s));
        common.favorite &= game.flag("favorite");
        common.hidden &= hidden(game);
        let its = shelves(game);
        common.shelves.retain(|one| its.contains(one));
    }
    common
}

/// Makes `change` on every ticked game, one after the other.
pub fn apply(change: Change, cx: &mut App) {
    let groups = picked_groups();
    if groups.is_empty() || progress().is_some() {
        return;
    }
    let count = groups.len();
    DONE.store(0, Ordering::Relaxed);
    CHANGING.with(|c| c.set(count));
    cx.refresh_windows();
    crate::ui_thread::spawn(
        "many-games",
        move || {
            let mut failed = 0;
            for group in &groups {
                let members = group.members.iter().map(|m| (m.shop(), m.object_id()));
                let mut good = true;
                for (shop, object_id) in members {
                    if let Err(error) = one(&change, shop, object_id) {
                        log::error!("[many-games] {shop}:{object_id}: {error}");
                        good = false;
                    }
                }
                failed += usize::from(!good);
                DONE.fetch_add(1, Ordering::Relaxed);
                crate::ui_thread::invoke(|cx| cx.refresh_windows());
            }
            failed
        },
        move |failed, cx| {
            CHANGING.with(|c| c.set(0));
            crate::shell::reload_library(cx);
            if crate::big_picture::root().is_some() {
                crate::big_picture::library::reload(cx);
            }
            let done = count - failed;
            let words = match french() {
                true if done > 1 => format!("{done} jeux modifiés"),
                true => format!("{done} jeu modifié"),
                false if done > 1 => format!("{done} games changed"),
                false => format!("{done} game changed"),
            };
            let (tone, title, words) = match failed {
                0 => (Tone::Success, say("Done", "C’est fait"), words),
                n => {
                    let rest = match french() {
                        true => format!("{words}, {n} en échec."),
                        false => format!("{words}, {n} failed."),
                    };
                    let title = say("Some games didn’t change", "Certains jeux n’ont pas changé");
                    (Tone::Warning, title, rest)
                }
            };
            super::server_away::tell(tone, title, words, cx);
        },
    );
}

fn one(change: &Change, shop: &str, object_id: &str) -> Result<(), String> {
    let (db, api) = (app::db(), app::api());
    let said = |error: library_actions::ActionError| error.to_string();
    match change {
        Change::Status(status) => {
            play_status::choose(&db, shop, object_id, *status).map_err(|e| e.to_string())?;
            play_status::tell(&db, &api, shop, object_id);
            Ok(())
        }
        Change::Favorite(on) => {
            library_actions::set_favorite(&db, &api, shop, object_id, *on).map_err(said)
        }
        Change::Shelf(shelf, on) => {
            let game: Map<String, Value> = db
                .get_in(keys::GAMES, &keys::game(shop, object_id))
                .unwrap_or_default();
            let now = library_actions::collection_id_list(game.get("collectionIds"));
            let Some(next) = moved(now, shelf, *on) else {
                return Ok(());
            };
            library_actions::assign_collections(&db, &api, shop, object_id, &next).map_err(said)
        }
        // one added by hand is never shown to the others
        Change::Hide(_) if shop == "custom" => Ok(()),
        Change::Hide(on) => library_actions::set_visibility(
            &db,
            &api,
            shop,
            object_id,
            Visibility::HiddenFromOthers,
            *on,
        )
        .map(|_| ())
        .map_err(said),
    }
}

/// The collections after the change; none when there is nothing to change.
fn moved(mut now: Vec<String>, shelf: &str, on: bool) -> Option<Vec<String>> {
    let is_in = now.iter().any(|one| one == shelf);
    if is_in == on {
        return None;
    }
    if on {
        now.push(shelf.to_string());
    } else {
        now.retain(|one| one != shelf);
    }
    Some(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(value: Value) -> LibraryGame {
        LibraryGame(value.as_object().cloned().unwrap().into())
    }

    #[test]
    fn a_collection_keeps_the_others() {
        let now = || vec!["a".to_string(), "b".to_string()];
        assert_eq!(moved(now(), "c", true).unwrap(), ["a", "b", "c"]);
        assert_eq!(moved(now(), "a", false).unwrap(), ["b"]);
        assert_eq!(moved(now(), "a", true), None);
        assert_eq!(moved(now(), "c", false), None);
    }

    #[test]
    fn only_what_holds_for_all_is_lit() {
        let games = [
            game(
                json!({ "favorite": true, "isHiddenFromOthers": true, "collectionIds": ["a", "b"] }),
            ),
            game(json!({ "favorite": true, "collectionIds": ["b"] })),
        ];
        let common = common_of(games.iter());
        assert!(common.favorite && !common.hidden);
        assert!(common.is_in("b") && !common.is_in("a"));
        assert!(!common_of([].iter()).favorite);
    }
}
