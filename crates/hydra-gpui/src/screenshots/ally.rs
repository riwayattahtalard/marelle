//! Dev-OS fork: the ROG Ally M1/M2 back buttons, ported from the 4.x fork.
//!
//! Each button has the key Armoury Crate sends for it ("original": the ASUS
//! report, else a remapped key) and an action for a short and a long press.
//! The preference is `allyBackButtons`:
//! `{ enabled, m1: { key, shortPress, longPress }, m2: { … } }`.

use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Screenshot,
    QuitGame,
    OpenHydra,
    OpenBigPicture,
    /// Alt+H without a keyboard: opens the overlay of the game in front, or
    /// closes it.
    ToggleOverlay,
    /// Writes the last seconds of the game (`clips.rs`).
    SaveClip,
    /// Puts the game on hold, or goes on with it (`game_pause.rs`).
    HoldGame,
    /// Closes and opens the microphone of a call, or answers one (`voice.rs`).
    Microphone,
}

impl Action {
    pub const ALL: [Action; 9] = [
        Action::None,
        Action::Screenshot,
        Action::QuitGame,
        Action::OpenHydra,
        Action::OpenBigPicture,
        Action::ToggleOverlay,
        Action::SaveClip,
        Action::HoldGame,
        Action::Microphone,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Action::None => "none",
            Action::Screenshot => "screenshot",
            Action::QuitGame => "quitGame",
            Action::OpenHydra => "openHydra",
            Action::OpenBigPicture => "openBigPicture",
            Action::ToggleOverlay => "toggleOverlay",
            Action::SaveClip => "saveClip",
            Action::HoldGame => "holdGame",
            Action::Microphone => "microphone",
        }
    }

    fn parse(value: Option<&Value>, fallback: Action) -> Action {
        let id = value.and_then(Value::as_str).unwrap_or("");
        Self::ALL
            .into_iter()
            .find(|a| a.id() == id)
            .unwrap_or(fallback)
    }
}

/// The keys Armoury Crate can send, with their Windows scan code. Armoury
/// Crate sends the US-layout key position (on AZERTY ";" types "m").
pub const KEYS: [(&str, Option<u16>); 7] = [
    ("original", None),
    ("semicolon", Some(0x27)),
    ("slash", Some(0x35)),
    ("f11", Some(0x57)),
    ("f12", Some(0x58)),
    ("scrollLock", Some(0x46)),
    ("insert", Some(0xE052)),
];

#[derive(Clone, Debug, PartialEq)]
pub struct ButtonConfig {
    pub key: String,
    pub short_press: Action,
    pub long_press: Action,
}

impl ButtonConfig {
    pub fn scan_code(&self) -> Option<u16> {
        KEYS.iter()
            .find(|(id, _)| *id == self.key)
            .and_then(|(_, code)| *code)
    }

    fn from(value: Option<&Value>) -> Self {
        let key = value
            .and_then(|v| v.get("key"))
            .and_then(Value::as_str)
            .filter(|k| KEYS.iter().any(|(id, _)| id == k))
            .unwrap_or("original")
            .to_string();
        ButtonConfig {
            key,
            short_press: Action::parse(value.and_then(|v| v.get("shortPress")), Action::Screenshot),
            long_press: Action::parse(
                value.and_then(|v| v.get("longPress")),
                Action::ToggleOverlay,
            ),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "key": self.key,
            "shortPress": self.short_press.id(),
            "longPress": self.long_press.id(),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AllyConfig {
    pub enabled: bool,
    pub m1: ButtonConfig,
    pub m2: ButtonConfig,
}

impl AllyConfig {
    pub fn from_prefs(prefs: &Map<String, Value>) -> Self {
        let value = prefs.get("allyBackButtons");
        AllyConfig {
            // on by default: nothing is read where the buttons don't exist
            enabled: value
                .and_then(|v| v.get("enabled"))
                .and_then(Value::as_bool)
                .unwrap_or(true),
            m1: ButtonConfig::from(value.and_then(|v| v.get("m1"))),
            m2: ButtonConfig::from(value.and_then(|v| v.get("m2"))),
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "enabled": self.enabled, "m1": self.m1.to_json(), "m2": self.m2.to_json() })
    }

    /// M1 and M2 send the same ASUS report: unless one is remapped to a
    /// key, every press counts as M1.
    pub fn can_tell_apart(&self) -> bool {
        self.m1.key != "original" || self.m2.key != "original"
    }

    /// The presses this Ally can tell from each other.
    pub fn presses(&self) -> Vec<Press> {
        let apart = self.can_tell_apart();
        let press = |second, long| Press {
            second,
            long,
            apart,
        };
        let mut presses = vec![press(false, false), press(false, true)];
        if apart {
            presses.extend([press(true, false), press(true, true)]);
        }
        presses
    }

    pub fn action(&self, press: Press) -> Action {
        let button = if press.second { &self.m2 } else { &self.m1 };
        if press.long {
            button.long_press
        } else {
            button.short_press
        }
    }

    pub fn set(&mut self, press: Press, action: Action) {
        let button = if press.second {
            &mut self.m2
        } else {
            &mut self.m1
        };
        if press.long {
            button.long_press = action;
        } else {
            button.short_press = action;
        }
    }

    /// The first press that runs this action.
    pub fn press_of(&self, action: Action) -> Option<Press> {
        let mut presses = self.presses().into_iter();
        presses.find(|press| self.enabled && self.action(*press) == action)
    }
}

/// A press of M1 or M2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    /// M2, else M1.
    second: bool,
    long: bool,
    /// M1 and M2 are told from each other.
    apart: bool,
}

impl Press {
    pub fn id(self) -> &'static str {
        match (self.second, self.long) {
            (false, false) => "m1",
            (false, true) => "m1-long",
            (true, false) => "m2",
            (true, true) => "m2-long",
        }
    }

    /// As shown: "M2 (long press)".
    pub fn name(self) -> String {
        let name = match (self.apart, self.second) {
            (false, _) => "M1/M2",
            (true, false) => "M1",
            (true, true) => "M2",
        };
        if self.long {
            let long = crate::marelle::say("long press", "appui long");
            format!("{name} ({long})")
        } else {
            name.to_string()
        }
    }
}

/// This PC has the back buttons.
pub fn present() -> bool {
    super::input::ally_present()
}

/// What opens the overlay on a ROG Ally, to show instead of Alt+H. `None`
/// elsewhere, and when no button does it.
pub fn overlay_shortcut() -> Option<String> {
    if !super::input::ally_present() {
        return None;
    }
    let config = AllyConfig::from_prefs(&crate::services::prefs::get());
    config.press_of(Action::ToggleOverlay).map(Press::name)
}

/// How to open the overlay, for the game's options.
pub fn overlay_hint(description: gpui::SharedString) -> gpui::SharedString {
    if !super::input::ally_present() {
        return description;
    }
    let french = crate::app::i18n().language().starts_with("fr");
    let hint = match (overlay_shortcut(), french) {
        (Some(press), true) => format!("Sur la ROG Ally : {press}."),
        (Some(press), false) => format!("On the ROG Ally: {press}."),
        (None, true) => {
            "Sur la ROG Ally, donnez l'action « Ouvrir l'overlay » à M1 ou M2 dans Réglages > Captures d'écran.".into()
        }
        (None, false) => {
            "On the ROG Ally, give M1 or M2 the \"Open the overlay\" action in Settings > Screenshots.".into()
        }
    };
    format!("{description} {hint}").into()
}

/// The action an event source (`back-button-m2-long`) runs, if it is one.
pub fn action_for(source: &str, config: &AllyConfig) -> Option<Action> {
    let rest = source.strip_prefix("back-button-")?;
    let (button, press) = rest.split_once('-')?;
    let button = match button {
        "m1" => &config.m1,
        "m2" => &config.m2,
        _ => return None,
    };
    Some(match press {
        "long" => button.long_press,
        _ => button.short_press,
    })
}

/// Runs a back-button action (the screenshot goes through the usual trigger).
pub fn run(action: Action, cx: &mut gpui::App) {
    match action {
        Action::None => {}
        Action::Screenshot => {
            // no game running: the focused Hydra window, as in 4.x
            let game = super::service().is_some_and(|s| s.has_tracked_games_running());
            if game || !super::hydra_window::capture() {
                super::input::trigger(super::capture::TriggerSource::Keyboard);
            }
        }
        Action::QuitGame => {
            // the game started last
            let latest = crate::services::games::running_sessions()
                .into_iter()
                .min_by_key(|(_, millis)| *millis);
            match latest.as_ref().and_then(|(key, _)| key.split_once(':')) {
                Some((shop, object_id)) => {
                    log::info!("[ally] M1/M2: closing {shop}:{object_id}");
                    crate::services::games::close(shop, object_id);
                }
                None => log::info!("[ally] M1/M2: no running game to close"),
            }
        }
        Action::OpenHydra => crate::services::deeplink::show_main_window(cx),
        Action::OpenBigPicture => crate::big_picture::open(cx),
        Action::ToggleOverlay => crate::game_overlay::toggle(),
        Action::SaveClip => super::clips::save(),
        Action::HoldGame => crate::services::game_pause::toggle_latest(),
        Action::Microphone => crate::services::voice::press(cx),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_and_routing() {
        let empty = AllyConfig::from_prefs(&Map::new());
        assert!(empty.enabled && !empty.can_tell_apart());
        assert_eq!(empty.m1.short_press, Action::Screenshot);
        assert_eq!(empty.m1.scan_code(), None);
        let press = |config: &AllyConfig, action| {
            let press = config.press_of(action)?;
            Some((press.id(), press.apart))
        };
        let overlay = Action::ToggleOverlay;
        assert_eq!(press(&empty, overlay), Some(("m1-long", false)));
        assert_eq!(empty.presses().len(), 2);

        let prefs: Map<String, Value> = serde_json::from_value(json!({
            "allyBackButtons": {
                "m2": { "key": "insert", "shortPress": "openBigPicture", "longPress": "quitGame" },
                "m1": { "key": "bogus", "shortPress": "nope" }
            }
        }))
        .unwrap();
        let config = AllyConfig::from_prefs(&prefs);
        assert_eq!(config.m2.scan_code(), Some(0xE052));
        assert_eq!(config.m1.key, "original");
        assert_eq!(config.m1.short_press, Action::Screenshot);
        assert!(config.can_tell_apart());
        assert_eq!(
            action_for("back-button-m2-long", &config),
            Some(Action::QuitGame)
        );
        assert_eq!(
            action_for("back-button-m2-short", &config),
            Some(Action::OpenBigPicture)
        );
        assert_eq!(action_for("keyboard", &config), None);
        let mut other = config.clone();
        other.m1.long_press = Action::None;
        assert_eq!(press(&other, overlay), None);
        other.m2.short_press = Action::ToggleOverlay;
        assert_eq!(press(&other, overlay), Some(("m2", true)));
        for each in other.presses() {
            other.set(each, Action::SaveClip);
            assert_eq!(other.action(each), Action::SaveClip);
        }
        assert_eq!(press(&other, Action::SaveClip), Some(("m1", true)));
        other.enabled = false;
        assert_eq!(press(&other, Action::SaveClip), None);
        assert_eq!(
            AllyConfig::from_prefs(
                &serde_json::from_value(json!({"allyBackButtons": config.to_json()})).unwrap()
            ),
            config
        );
    }
}
