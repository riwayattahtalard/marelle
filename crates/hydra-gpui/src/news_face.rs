//! Dev-OS fork: how the news of a game look in both modes (services/news.rs).

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::bilan_face::Sizes;
use crate::marelle::{self, say};
use crate::services::news::{self, Item, State};
use crate::theme::hex;

/// Lines of an item that isn't open.
const SHORT: usize = 4;

pub fn explain() -> &'static str {
    say(
        "Announcements and patch notes, the newest first.",
        "Annonces et notes de version, les plus récentes d’abord.",
    )
}

pub fn nothing(state: &State) -> &'static str {
    match state {
        State::Looking => say("Looking for the news…", "On cherche les actualités…"),
        State::Failed => say(
            "The news could not be read. Try again in a moment.",
            "Les actualités n’ont pas pu être lues. Réessayez dans un instant.",
        ),
        State::Ready(_) => say(
            "Nothing was announced for this game yet.",
            "Rien n’a encore été annoncé pour ce jeu.",
        ),
    }
}

/// The items of the choice made, and whether both kinds are there to choose.
pub fn shown(state: &State, updates_only: bool) -> (Vec<Item>, bool) {
    let State::Ready(items) = state else {
        return (Vec::new(), false);
    };
    let updates = items.iter().filter(|item| item.update).count();
    let both = updates > 0 && updates < items.len();
    let items = items
        .iter()
        .filter(|item| !both || !updates_only || item.update)
        .cloned()
        .collect();
    (items, both)
}

pub fn all_words() -> &'static str {
    say("All", "Tout")
}

pub fn updates_words() -> &'static str {
    say("Patch notes", "Notes de version")
}

/// The words of the button that shows the rest.
pub fn more_words(open: bool) -> &'static str {
    if open {
        say("Show less", "Réduire")
    } else {
        say("Read on", "Lire la suite")
    }
}

/// Whether an item has more to read than what is shown at first.
pub fn is_long(item: &Item) -> bool {
    item.text.chars().count() > 320 || item.text.lines().count() > SHORT
}

/// The start of an item as one paragraph, which is cut where it has to be;
/// no more is laid out than what can be seen.
fn start(text: &str) -> String {
    let words = text.split_whitespace().take(160);
    words.collect::<Vec<_>>().join(" ")
}

pub fn card(item: &Item, s: Sizes, end: Option<AnyElement>) -> gpui::Div {
    let open = news::is_open(item);
    let when = marelle::when_played(item.at_ms);
    div()
        .relative()
        .w_full()
        .p(px(s.gap + 6.))
        .rounded(px(16.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(s.small + 1.))
                .line_height(px(s.small + 8.))
                .text_color(hex(marelle::MUTE))
                .when(item.update, |d| {
                    d.child(marelle::tag(
                        say("Update", "Mise à jour"),
                        hex(marelle::RAISED),
                        hex(marelle::INK),
                        s.small,
                    ))
                })
                .child(when),
        )
        .child(
            div()
                .text_size(px(s.text + 3.))
                .line_height(px(s.text + 11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(marelle::INK))
                .child(item.title.clone()),
        )
        .when(!item.text.is_empty(), |d| {
            d.child(
                div()
                    .text_size(px(s.text))
                    .line_height(px(s.text + 8.))
                    .text_color(hex(marelle::MUTE))
                    .when(!open, |d| d.line_clamp(SHORT).text_ellipsis())
                    .child(if open {
                        item.text.clone()
                    } else {
                        start(&item.text)
                    }),
            )
        })
        .children(end)
}
