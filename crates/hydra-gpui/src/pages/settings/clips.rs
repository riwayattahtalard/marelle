//! Dev-OS fork: the video clips' settings, in the screenshots panel
//! (`screenshots/clips.rs` records). Each value cycles through its choices,
//! as in the M1/M2 section below it.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use serde_json::{Map, Value};

use super::SettingsPage;
use super::ally_back_buttons::{label, value_button};
use super::look::checkbox;
use crate::components::{ButtonTheme, button};
use crate::marelle::say;
use crate::screenshots::clips::{self, Config, LENGTHS};
use crate::services::prefs;
use crate::theme::{self, hex};

fn set(key: &str, value: Value, cx: &mut Context<SettingsPage>) {
    prefs::update(Map::from_iter([(key.to_string(), value)]), cx);
    cx.notify();
}

fn hint(text: &'static str) -> gpui::Div {
    div()
        .text_size(px(theme::HINT_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(text)
}

impl SettingsPage {
    pub(super) fn clips_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let config = Config::from_prefs(&prefs::get());
        let row =
            |title: &'static str| div().flex().items_center().gap(px(12.)).child(label(title));
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(hint(say(
                "The last seconds of the game stay in memory. Nothing is written on the disk until you ask for a clip.",
                "Les dernières secondes du jeu restent en mémoire. Rien n’est écrit sur le disque tant que vous ne demandez pas un extrait.",
            )))
            .child(
                checkbox(
                    "clips-enabled",
                    config.enabled,
                    say(
                        "Keep the last seconds of the game",
                        "Garder les dernières secondes du jeu",
                    ),
                    false,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    set(clips::ENABLED, Value::Bool(!config.enabled), cx);
                })),
            );
        if config.enabled {
            let at = LENGTHS
                .iter()
                .position(|seconds| *seconds == config.seconds)
                .unwrap_or(0);
            let next = LENGTHS[(at + 1) % LENGTHS.len()];
            section = section
                .child(
                    row(say("Length", "Durée")).child(
                        value_button(
                            "clips-seconds".into(),
                            format!("{} {}", config.seconds, say("seconds", "secondes")),
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            set(clips::SECONDS, Value::from(next), cx);
                        })),
                    ),
                )
                .child(
                    row(say("Quality", "Qualité")).child(
                        value_button(
                            "clips-quality".into(),
                            if config.high {
                                say(
                                    "High (1080p, 60 frames per second)",
                                    "Haute (1080p, 60 images par seconde)",
                                )
                            } else {
                                say(
                                    "Light (720p, 30 frames per second)",
                                    "Légère (720p, 30 images par seconde)",
                                )
                            },
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            let other = if config.high { "light" } else { "high" };
                            set(clips::QUALITY, Value::from(other), cx);
                        })),
                    ),
                )
                .child(
                    checkbox(
                        "clips-sound",
                        config.sound,
                        say(
                            "With the computer's sound (voice calls too)",
                            "Avec le son de l’ordinateur (appels vocaux compris)",
                        ),
                        false,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        set(clips::SOUND, Value::Bool(!config.sound), cx);
                    })),
                )
                .child(hint(say(
                    "To save a clip: Alt+G, or M1 or M2 with the \"Save a clip\" action. On battery, the light quality uses less.",
                    "Pour enregistrer un extrait : Alt+G, ou M1 ou M2 avec l’action « Enregistrer un extrait ». Sur batterie, la qualité légère consomme moins.",
                )));
        }
        section
            .child(
                button("clips-open-folder", ButtonTheme::Outline)
                    .small(true)
                    .label(say(
                        "Open the clips folder",
                        "Ouvrir le dossier des extraits",
                    ))
                    .on_click(|_, _, _| clips::open_folder()),
            )
            .into_any_element()
    }
}
