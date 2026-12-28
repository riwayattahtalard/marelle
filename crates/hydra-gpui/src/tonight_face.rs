//! Dev-OS fork: how an offer of "What to play tonight?" looks in both modes
//! (services/tonight.rs).

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::bilan_face::Sizes;
use crate::marelle::{self, say};
use crate::services::tonight::Offer;
use crate::theme::hex;

pub fn cover_size(s: Sizes) -> (f32, f32) {
    (s.text * 5.6, s.text * 7.5)
}

/// The cover, the name, why it is offered, the time played, then `end`.
pub fn card(offer: &Offer, picture: Option<AnyElement>, s: Sizes, end: AnyElement) -> gpui::Div {
    let (w, h) = cover_size(s);
    let game = &offer.group.game;
    let kind = marelle::kind_of(game);
    let played = game.displayed_play_time();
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
                    None => d.child(marelle::mark(s.text * 2., kind.color())),
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(5.))
                .child(marelle::title(game.title().to_string(), s.title).truncate())
                .child(
                    div()
                        .text_size(px(s.text))
                        .line_height(px(s.text + 7.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(marelle::INK))
                        .child(offer.why.clone()),
                )
                .when(played >= 60_000., |d| {
                    d.child(
                        div()
                            .text_size(px(s.small + 1.))
                            .line_height(px(s.small + 8.))
                            .text_color(hex(marelle::MUTE))
                            .child(format!(
                                "{} {}",
                                marelle::hours(played),
                                say("played", "jouées")
                            )),
                    )
                }),
        )
        .child(end)
}
