//! Dev-OS fork: the video clips at the bottom of the Screenshots tab
//! (`screenshots/clips.rs` records): on or off, then the length, the quality
//! and, on a ROG Ally, the button that saves one.

use gpui::{AnyElement, Window};
use hydra_bp_nav::FocusOverrides;
use serde_json::{Map, Value};

use super::section::update_preference;
use crate::big_picture::components::checkbox::Checkbox;
use crate::big_picture::components::dropdown_select::{DropdownOption, DropdownSelect};
use crate::marelle::say;
use crate::pages::settings::action_label;
use crate::screenshots::ally::{self, Action, AllyConfig, Press};
use crate::screenshots::clips::{self, Config, LENGTHS};

const ON: &str = "screenshot-settings-clips";
const LENGTH: &str = "screenshot-settings-clips-length";
const QUALITY: &str = "screenshot-settings-clips-quality";
const SOUND: &str = "screenshot-settings-clips-sound";
const BUTTON: &str = "screenshot-settings-clips-button";

/// The rows, from top to bottom.
pub fn rows(prefs: &Map<String, Value>) -> Vec<Vec<String>> {
    if !clips::available() {
        return Vec::new();
    }
    let mut rows = vec![ON];
    if Config::from_prefs(prefs).enabled {
        rows.extend([LENGTH, QUALITY, SOUND]);
        rows.extend(ally::present().then_some(BUTTON));
    }
    rows.into_iter().map(|id| vec![id.to_string()]).collect()
}

pub fn render(
    prefs: &Map<String, Value>,
    width: f32,
    overrides: impl Fn(&str) -> FocusOverrides,
    window: &mut Window,
) -> Vec<AnyElement> {
    if !clips::available() {
        return Vec::new();
    }
    let config = Config::from_prefs(prefs);
    let mut rows = vec![
        Checkbox::new(ON, config.enabled)
            .label(say(
                "Keep the last seconds of the game",
                "Garder les dernières secondes du jeu",
            ))
            .secondary_text(if ally::present() {
                say(
                    "They stay in memory. Alt+G, or the button chosen here, makes a video of them.",
                    "Elles restent en mémoire. Alt+G, ou le bouton choisi ici, en fait une vidéo.",
                )
            } else {
                say(
                    "They stay in memory. Alt+G makes a video of them.",
                    "Elles restent en mémoire. Alt+G en fait une vidéo.",
                )
            })
            .block(true)
            .navigation_overrides(overrides(ON))
            .on_change(|on, _, cx| update_preference(clips::ENABLED, Value::Bool(on), cx))
            .render(),
    ];
    if !config.enabled {
        return rows;
    }
    let narrow = width.min(360.);
    let lengths = LENGTHS
        .iter()
        .map(|seconds| {
            DropdownOption::new(
                seconds.to_string(),
                format!("{seconds} {}", say("seconds", "secondes")),
            )
        })
        .collect();
    rows.push(
        DropdownSelect::new(
            LENGTH,
            config.seconds.to_string(),
            lengths,
            |value, _, cx| {
                let seconds: u32 = value.parse().unwrap_or(30);
                update_preference(clips::SECONDS, Value::from(seconds), cx);
            },
        )
        .label(say("Length of a clip", "Durée d’un extrait"))
        .width(narrow)
        .navigation_overrides(overrides(LENGTH))
        .render(window),
    );
    let qualities = vec![
        DropdownOption::new("high", say("High (1080p, 60 fps)", "Haute (1080p, 60 i/s)")),
        DropdownOption::new(
            "light",
            say("Light (720p, 30 fps)", "Légère (720p, 30 i/s)"),
        ),
    ];
    rows.push(
        DropdownSelect::new(
            QUALITY,
            if config.high { "high" } else { "light" },
            qualities,
            |value, _, cx| update_preference(clips::QUALITY, Value::from(value), cx),
        )
        .label(say("Quality of a clip", "Qualité d’un extrait"))
        .width(narrow)
        .navigation_overrides(overrides(QUALITY))
        .render(window),
    );
    rows.push(
        Checkbox::new(SOUND, config.sound)
            .label(say(
                "With the computer's sound (voice calls too)",
                "Avec le son de l’ordinateur (appels vocaux compris)",
            ))
            .block(true)
            .navigation_overrides(overrides(SOUND))
            .on_change(|on, _, cx| update_preference(clips::SOUND, Value::Bool(on), cx))
            .render(),
    );
    if ally::present() {
        rows.push(button(prefs, width, overrides(BUTTON), window));
    }
    rows
}

/// Which press of M1 or M2 saves a clip; it says what that press does today.
fn button(
    prefs: &Map<String, Value>,
    width: f32,
    overrides: FocusOverrides,
    window: &mut Window,
) -> AnyElement {
    let ally = AllyConfig::from_prefs(prefs);
    let chosen = ally.press_of(Action::SaveClip);
    let mut options = vec![DropdownOption::new("", say("None", "Aucun"))];
    for press in ally.presses() {
        let action = ally.action(press);
        let name = if matches!(action, Action::SaveClip | Action::None) {
            press.name()
        } else {
            let instead = say("instead of", "au lieu de");
            format!("{}, {instead} : {}", press.name(), action_label(action))
        };
        options.push(DropdownOption::new(press.id(), name));
    }
    DropdownSelect::new(
        BUTTON,
        chosen.map(Press::id).unwrap_or_default(),
        options,
        |value, _, cx| {
            let mut next = AllyConfig::from_prefs(&crate::services::prefs::get());
            if let Some(press) = next.press_of(Action::SaveClip) {
                next.set(press, Action::None);
            }
            let press = next.presses().into_iter().find(|p| p.id() == value);
            if let Some(press) = press {
                next.enabled = true;
                next.set(press, Action::SaveClip);
            }
            update_preference("allyBackButtons", next.to_json(), cx);
        },
    )
    .label(say(
        "ROG Ally button that saves a clip",
        "Bouton de la ROG Ally qui enregistre un extrait",
    ))
    .width(460f32.min(width))
    .navigation_overrides(overrides)
    .render(window)
}
