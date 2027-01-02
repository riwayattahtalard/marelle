//! Dev-OS fork: how a wish and a game given away look in both modes
//! (services/wishes.rs).

use gpui::{AnyElement, FontWeight, ParentElement, Styled, div, prelude::*, px};

use crate::bilan_face::Sizes;
use crate::marelle::{self, say};
use crate::services::release_calendar::Soon;
use crate::services::wishes::{FreeGame, Wish};
use crate::theme::hex;

/// The shape of the shops' wide pictures.
pub const WIDE: f32 = 215. / 460.;
/// A cover.
pub const TALL: f32 = 4. / 3.;

pub fn free_title() -> &'static str {
    say("Free right now", "Gratuits en ce moment")
}

pub fn wishes_title() -> &'static str {
    say("Your wishlist", "Vos envies")
}

pub fn no_wish() -> &'static str {
    say(
        "No game followed yet: open the page of a Steam game, then « Follow the price ».",
        "Aucun jeu suivi : ouvrez la page d’un jeu Steam, puis « Suivre le prix ».",
    )
}

/// A game given away, `width` wide.
pub fn free(game: &FreeGame, picture: Option<AnyElement>, width: f32, s: Sizes) -> gpui::Div {
    div()
        .relative()
        .w(px(width))
        .flex_none()
        .rounded(px(14.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .h(px((width * WIDE).round()))
                .rounded_t(px(14.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(s.text * 2., hex(marelle::MUTE))),
                }),
        )
        .child(
            div()
                .w_full()
                .px(px(14.))
                .py(px(11.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.text))
                        .line_height(px(s.text + 6.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(game.title.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.small))
                        .line_height(px(s.small + 6.))
                        .text_color(hex(marelle::MUTE))
                        .child(game.line()),
                ),
        )
}

pub fn cover_size(s: Sizes) -> (f32, f32) {
    (s.text * 4.2, s.text * 5.6)
}

/// A followed game: the cover, the name, the price, then `end`.
pub fn wish(wish: &Wish, picture: Option<AnyElement>, s: Sizes, end: AnyElement) -> gpui::Div {
    let (w, h) = cover_size(s);
    let line = |text: String| {
        div()
            .truncate()
            .text_size(px(s.small + 1.))
            .line_height(px(s.small + 8.))
            .text_color(hex(marelle::MUTE))
            .child(text)
    };
    let mut told = wish.alert_sentence();
    if let Some(lowest) = &wish.lowest_text {
        told = format!(
            "{told} · {} {lowest}",
            say("lowest seen", "plus bas constaté")
        );
    }
    div()
        .relative()
        .w_full()
        .p(px(s.gap - 2.))
        .rounded(px(16.))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .gap(px(s.gap + 6.))
        .child(
            div()
                .w(px(w))
                .h(px(h))
                .flex_none()
                .rounded(px(11.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(s.text * 2., hex(marelle::MUTE))),
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(marelle::title(wish.title.clone(), s.title).truncate())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .when(wish.discount > 0, |d| {
                            d.child(marelle::tag(
                                format!("-{} %", wish.discount),
                                hex(marelle::CITRON),
                                hex(marelle::ON_ACCENT),
                                s.small,
                            ))
                        })
                        .child(
                            div()
                                .text_size(px(s.text + 1.))
                                .line_height(px(s.text + 8.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(marelle::INK))
                                .child(wish.price_words()),
                        )
                        .when(wish.discount > 0, |d| {
                            d.children(wish.initial_text.clone().map(|was| {
                                line(format!("{} {was}", say("instead of", "au lieu de")))
                            }))
                        }),
                )
                .child(line(told)),
        )
        .child(end)
}

pub fn soon_title() -> &'static str {
    say("Coming soon", "Ce qui sort bientôt")
}

pub fn announced_title() -> &'static str {
    say("Announced ports", "Ports annoncés")
}

/// A game to come or an announced port: its cover, its name and its date,
/// then `end`.
pub fn soon(
    one: &Soon,
    picture: Option<AnyElement>,
    width: f32,
    s: Sizes,
    end: Option<AnyElement>,
) -> gpui::Div {
    div()
        .relative()
        .w(px(width))
        .flex_none()
        .rounded(px(14.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .h(px((width * TALL).round()))
                .rounded_t(px(14.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(s.text * 2., hex(marelle::MUTE))),
                }),
        )
        .child(
            div()
                .w_full()
                .px(px(12.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.text))
                        .line_height(px(s.text + 6.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(one.title.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.small))
                        .line_height(px(s.small + 6.))
                        .text_color(hex(marelle::MUTE))
                        .child(one.line()),
                )
                .children(end),
        )
}
