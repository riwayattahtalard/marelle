//! Dev-OS fork: what a game changes on the machine while it runs
//! (`/performance/<shop>/<id>`), from the game's menu. The choices are
//! services/device_profile.rs.

use std::time::Instant;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, ScrollWheelEvent,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use hydra_core::library::LibraryGame;

use super::home::marelle_view::chip;
use crate::bilan_face::{self, WINDOW};
use crate::components::scroll_area::ScrollArea;
use crate::marelle::{self, say};
use crate::services::battery;
use crate::services::device_profile::{self, Dial, Profile};
use crate::theme::hex;

pub struct PerformancePage {
    shop: String,
    object_id: String,
    /// The side looked at: the one that holds until another is chosen.
    battery: Option<bool>,
    scroll: ScrollArea,
}

/// How long the game lasts on this side, when it was measured.
pub fn lasts(game: &LibraryGame) -> Option<String> {
    let watts = Profile::of(game).on(false).watts;
    let full = battery::time_left(game, watts, true)?;
    Some(match say("", "fr") {
        "fr" => format!("Environ {full} avec une batterie pleine, d’après les dernières parties."),
        _ => format!("About {full} on a full battery, from the last sessions."),
    })
}

/// A dial's title over its note.
pub fn dial_words(dial: &Dial, s: bilan_face::Sizes) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(marelle::title(dial.title, s.title))
        .child(
            div()
                .text_size(px(s.small + 1.))
                .line_height(px(s.small + 8.))
                .text_color(hex(marelle::MUTE))
                .child(dial.note),
        )
}

pub fn explain(on_battery: bool) -> &'static str {
    if on_battery {
        return say(
            "Applied as soon as the game runs on the battery, undone when it closes.",
            "Appliqué dès que le jeu tourne sur la batterie, annulé à sa fermeture.",
        );
    }
    say(
        "Applied when the game starts, undone when it closes.",
        "Appliqué au lancement du jeu, annulé à sa fermeture.",
    )
}

impl PerformancePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        PerformancePage {
            shop: String::new(),
            object_id: String::new(),
            battery: None,
            scroll: ScrollArea::new(),
        }
    }

    pub fn open(&mut self, shop: &str, object_id: &str, cx: &mut Context<Self>) {
        self.shop = shop.into();
        self.object_id = object_id.into();
        self.battery = None;
        crate::services::advice::left();
        self.scroll.reset();
        cx.notify();
    }
}

impl Render for PerformancePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let group = crate::app::find_library_game(&self.shop, &self.object_id);
        let title = group
            .as_ref()
            .map(|g| g.game.title().to_string())
            .unwrap_or_default();
        let sides = device_profile::sides();
        let on_battery = sides
            .as_ref()
            .is_some_and(|(_, now)| self.battery.unwrap_or(*now));
        let note = group
            .as_ref()
            .filter(|_| on_battery)
            .and_then(|group| lasts(&group.game));
        let sides = sides.filter(|_| group.is_some()).map(|(names, _)| {
            div()
                .flex()
                .gap(px(8.))
                .children(names.map(|(battery, words)| {
                    let id = if battery { "battery" } else { "plugged" };
                    chip(
                        SharedString::from(format!("performance-{id}")),
                        words.into(),
                        battery == on_battery,
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        page.battery = Some(battery);
                        cx.notify();
                    }))
                }))
        });
        let body = match &group {
            None => bilan_face::message(
                say(
                    "This game isn’t in the library.",
                    "Ce jeu n’est pas dans la bibliothèque.",
                ),
                WINDOW,
            ),
            Some(group) => {
                let panels = device_profile::dials(&group.game, on_battery)
                    .into_iter()
                    .map(|dial| {
                        let chips = dial.choices.iter().map(|(value, words)| {
                            let (group, id, value) = (group.clone(), dial.id, *value);
                            chip(
                                SharedString::from(format!("performance-{id}-{value:?}")),
                                words.clone().into(),
                                dial.now == value,
                            )
                            .when(dial.now != value, |d| d.bg(hex(marelle::RAISED)))
                            .on_click(move |_, _, cx| {
                                device_profile::turn(&group, on_battery, id, value, cx)
                            })
                        });
                        div()
                            .p(px(22.))
                            .rounded(px(18.))
                            .bg(hex(marelle::PANEL))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(dial_words(&dial, WINDOW))
                            .child(div().flex().flex_wrap().gap(px(8.)).children(chips))
                    });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .children(panels)
                    .children(crate::advice_face::section(
                        group,
                        WINDOW,
                        &mut |_, acts| super::voice::buttons(acts),
                    ))
                    .into_any_element()
            }
        };
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(title, 36.).truncate())
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .text_color(hex(marelle::MUTE))
                            .child(explain(on_battery))
                            .children(note.map(|note| div().child(note))),
                    ),
            )
            .children(sides)
            .child(body);
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("performance-page")
            .size_full()
            .on_scroll_wheel(
                cx.listener(|page: &mut Self, event: &ScrollWheelEvent, _, cx| {
                    if page.scroll.wheel(event) {
                        cx.notify();
                    }
                }),
            )
            .child(body)
    }
}
