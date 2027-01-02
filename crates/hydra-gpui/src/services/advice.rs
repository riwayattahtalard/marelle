//! Dev-OS fork: the settings players advise each other for a game: what the
//! page « Performance » holds (device_profile.rs), and how the game itself is
//! set. They go to the player's own server only when they press « Partager »,
//! for the other players of that server (server/src/routes/advice.ts).

use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Duration;

use gpui::App;
use hydra_core::api::Options;
use hydra_core::library::Presentation;
use serde_json::{Value, json};

use super::device_profile::{self, Profile, Values};
use crate::app;
use crate::components::toast::Kind as Tone;
use crate::marelle::say;

pub const QUALITIES: [&str; 4] = ["low", "medium", "high", "ultra"];
pub const SCALINGS: [&str; 4] = ["off", "quality", "balanced", "performance"];

/// How the game itself is set. It goes in the server's `words`, in a form
/// each app reads in its own language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InGame {
    pub quality: Option<&'static str>,
    pub scaling: Option<&'static str>,
}

impl InGame {
    fn read(words: &str) -> Self {
        let of = |name: &str, all: &[&'static str]| {
            let value = words
                .split(';')
                .find_map(|one| one.trim().strip_prefix(name)?.strip_prefix('='))?;
            all.iter().find(|one| **one == value).copied()
        };
        InGame {
            quality: of("quality", &QUALITIES),
            scaling: of("scaling", &SCALINGS),
        }
    }

    fn written(self) -> String {
        [("quality", self.quality), ("scaling", self.scaling)]
            .into_iter()
            .filter_map(|(name, value)| Some(format!("{name}={}", value?)))
            .collect::<Vec<_>>()
            .join(";")
    }
}

#[derive(Clone, Debug)]
pub struct Advice {
    pub name: String,
    pub mine: bool,
    pub machine: String,
    pub profile: Profile,
    pub game: InGame,
}

#[derive(Clone, Default)]
pub struct State {
    key: String,
    /// None while it is asked, or on a server that doesn't know them.
    pub all: Option<Vec<Advice>>,
    /// What the player would share, with the page's own choices.
    pub game: InGame,
    pub busy: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn options() -> Options {
    Options {
        needs_auth: true,
        timeout: Some(Duration::from_secs(20)),
    }
}

/// What the machine is called: a ROG Ally says so, a PC one puts together
/// only has the name of its board.
pub fn machine() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        product()
            .filter(|_| super::battery::read().is_some())
            .map_or_else(|| "PC".to_string(), |name| short(&name))
    })
}

/// "ROG Xbox Ally X RC73XA_RC73XA" -> "ROG Xbox Ally X RC73XA"
fn short(product: &str) -> String {
    let name = product.split('_').next().unwrap_or_default().trim();
    let name: String = name.chars().take(60).collect();
    if name.is_empty() { "PC".into() } else { name }
}

#[cfg(windows)]
fn product() -> Option<String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"HARDWARE\DESCRIPTION\System\BIOS")
        .ok()?
        .get_value("SystemProductName")
        .ok()
}

#[cfg(not(windows))]
fn product() -> Option<String> {
    std::fs::read_to_string("/sys/class/dmi/id/product_name").ok()
}

fn read(answer: &Value) -> Vec<Advice> {
    let values =
        |given: &Value| -> Values { serde_json::from_value(given.clone()).unwrap_or_default() };
    let items = answer["advice"].as_array().into_iter().flatten();
    items
        .map(|one| {
            let word = |key: &str| one[key].as_str().unwrap_or_default().to_string();
            Advice {
                name: word("name"),
                mine: one["mine"] == true,
                machine: word("machine"),
                profile: Profile {
                    plugged: values(&one["plugged"]),
                    battery: values(&one["battery"]),
                },
                game: InGame::read(one["words"].as_str().unwrap_or_default()),
            }
        })
        .collect()
}

fn path(group: &Presentation) -> String {
    format!(
        "/games/{}/{}/advice",
        group.game.shop(),
        group.game.object_id()
    )
}

fn key_of(group: &Presentation) -> String {
    hydra_db::keys::game(group.game.shop(), group.game.object_id())
}

/// Only with a server of the player's, for a game others can have.
fn possible(group: &Presentation) -> bool {
    super::captures::possible() && group.game.shop() != "custom" && app::api().is_logged_in()
}

fn sample() -> Option<Vec<Advice>> {
    std::env::var_os("HYDRA_DEV_ADVICE")?;
    let one = |name: &str, mine, machine: &str, plugged, battery, words: &str| Advice {
        name: name.into(),
        mine,
        machine: machine.into(),
        profile: Profile { plugged, battery },
        game: InGame::read(words),
    };
    let values = |watts, hertz, fps| Values { watts, hertz, fps };
    Some(vec![
        one(
            "Nina",
            false,
            "ROG Xbox Ally X RC73XA",
            values(Some(25), Some(120), Some(60)),
            values(Some(13), Some(60), Some(40)),
            "quality=medium;scaling=balanced",
        ),
        one(
            "Sam",
            false,
            "PC",
            values(None, Some(144), Some(144)),
            Values::default(),
            "quality=ultra;scaling=off",
        ),
    ])
}

/// What the page shows of `group`'s; asked once for each game looked at.
pub fn of(group: &Presentation) -> Option<State> {
    let key = key_of(group);
    let known = STATE.with_borrow(|state| (state.key == key).then(|| state.clone()));
    if let Some(state) = known {
        return state.all.is_some().then_some(state);
    }
    let fake = sample();
    STATE.with_borrow_mut(|state| {
        *state = State {
            key,
            all: fake.clone(),
            ..State::default()
        }
    });
    if fake.is_some() {
        return Some(STATE.with_borrow(Clone::clone));
    }
    if possible(group) {
        ask(group);
    }
    None
}

/// The page is left: the next visit asks again.
pub fn left() {
    STATE.with_borrow_mut(|state| state.key.clear());
}

fn ask(group: &Presentation) {
    let (path, key) = (path(group), key_of(group));
    crate::ui_thread::spawn(
        "advice",
        move || app::api().get(&path, &[], options()),
        move |answer, cx| {
            let all = match answer {
                Ok(answer) => read(&answer),
                Err(error) => return log::info!("[advice] {error}"),
            };
            STATE.with_borrow_mut(|state| {
                if state.key != key {
                    return;
                }
                if let Some(mine) = all.iter().find(|one| one.mine) {
                    state.game = mine.game;
                }
                state.all = Some(all);
                state.busy = false;
            });
            cx.refresh_windows();
        },
    );
}

pub fn set_game(game: InGame, cx: &mut App) {
    STATE.with_borrow_mut(|state| state.game = game);
    cx.refresh_windows();
}

/// What this machine can do of `given`.
fn fitting(given: Values, rates: &[u32]) -> Values {
    Values {
        watts: given.watts.filter(|_| super::ally_power::available()),
        hertz: given.hertz.filter(|rate| rates.contains(rate)),
        fps: given.fps,
    }
}

/// Uses what another player advises. The game's own settings stay the
/// player's to change, in the game.
pub fn take(group: &Presentation, advice: &Advice, cx: &mut App) {
    let rates = super::screen_rate::rates();
    let mut battery = fitting(advice.profile.battery, &rates);
    if super::battery::read().is_none() {
        battery = Values::default();
    }
    let profile = Profile {
        plugged: fitting(advice.profile.plugged, &rates),
        battery,
    };
    device_profile::keep(group, profile, cx);
    super::server_away::tell(
        Tone::Success,
        say("These settings are yours now", "Réglages repris"),
        say(
            "They apply when the game starts.",
            "Ils s’appliquent au lancement du jeu.",
        )
        .to_string(),
        cx,
    );
}

/// There is something to share: the page's choices, or the game's.
pub fn can_share(group: &Presentation, state: &State) -> bool {
    !state.busy
        && (Profile::of(&group.game) != Profile::default() || state.game != InGame::default())
}

pub fn share(group: &Presentation, cx: &mut App) {
    let profile = Profile::of(&group.game);
    let game = STATE.with_borrow(|state| state.game);
    let body = json!({
        "machine": machine(),
        "plugged": profile.plugged,
        "battery": profile.battery,
        "words": game.written(),
    });
    let path = path(group);
    send(
        group,
        move || app::api().put(&path, &body, options()).is_ok(),
        say(
            "Shared with the players of your server",
            "Partagé avec les joueurs de votre serveur",
        ),
        cx,
    );
}

pub fn take_back(group: &Presentation, cx: &mut App) {
    let path = path(group);
    send(
        group,
        move || app::api().delete(&path, options()).is_ok(),
        say("No longer shared", "Ce n’est plus partagé"),
        cx,
    );
}

fn send(
    group: &Presentation,
    work: impl FnOnce() -> bool + Send + 'static,
    words: &'static str,
    cx: &mut App,
) {
    if sample().is_some() || hydra_core::test_mode::skip("advice (PUT /games/…/advice)") {
        return;
    }
    STATE.with_borrow_mut(|state| state.busy = true);
    cx.refresh_windows();
    let group = group.clone();
    crate::ui_thread::spawn_local(cx, work, move |done, cx| {
        STATE.with_borrow_mut(|state| state.busy = false);
        let tell = super::server_away::tell;
        if done {
            tell(Tone::Success, words, String::new(), cx);
            ask(&group);
        } else {
            tell(
                Tone::Warning,
                say("The server didn’t answer", "Le serveur n’a pas répondu"),
                String::new(),
                cx,
            );
        }
        cx.refresh_windows();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_settings_are_read_in_any_language() {
        let game = InGame {
            quality: Some("medium"),
            scaling: Some("balanced"),
        };
        assert_eq!(InGame::read(&game.written()), game);
        assert_eq!(InGame::read("scaling=off").scaling, Some("off"));
        assert_eq!(InGame::read("quality=great; hello"), InGame::default());
        assert_eq!(InGame::default().written(), "");
    }

    #[test]
    fn an_answer_is_read_and_a_machine_named() {
        let all = read(&json!({ "advice": [
            { "name": "Nina", "mine": false, "machine": "ROG Ally", "plugged": { "watts": 25 },
              "battery": {}, "words": "quality=low" },
            { "name": "Me", "mine": true },
        ]}));
        assert_eq!(all[0].profile.plugged.watts, Some(25));
        assert_eq!(all[0].game.quality, Some("low"));
        assert!(all[1].mine && all[1].profile == Profile::default());
        assert_eq!(
            short("ROG Xbox Ally X RC73XA_RC73XA"),
            "ROG Xbox Ally X RC73XA"
        );
        assert_eq!(short(" "), "PC");
    }
}
