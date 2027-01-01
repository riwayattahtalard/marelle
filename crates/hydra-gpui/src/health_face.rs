//! Dev-OS fork: how the health page looks in both modes
//! (services/health.rs): a row per thing looked at, the worst first, then how
//! long each game lasts on the battery.

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::bilan_face::Sizes;
use crate::marelle::{self, say};
use crate::services::battery;
use crate::services::health::{Check, State};
use crate::theme::hex;

/// The games shown under "on the battery".
const MOST: usize = 12;

pub fn title() -> &'static str {
    say("Health check", "Bilan de santé")
}

pub fn row(check: &Check, s: Sizes, end: Option<AnyElement>) -> gpui::Div {
    let color = match check.state {
        State::Bad => marelle::CORAL,
        State::Watch => marelle::PEACH,
        State::Good => marelle::CITRON,
    };
    div()
        .relative()
        .w_full()
        .px(px(s.gap + 4.))
        .py(px(s.gap))
        .rounded(px(14.))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .gap(px(s.gap + 2.))
        .child(
            // the dome of what is well, the square of what asks for a look
            div()
                .flex_none()
                .size(px(s.text))
                .bg(hex(color))
                .rounded(px(4.))
                .when(check.state == State::Good, |d| d.rounded_t(px(s.text / 2.))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(s.text + 1.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(check.title),
                )
                .child(
                    div()
                        .text_size(px(s.small + 1.))
                        .line_height(px(s.small + 8.))
                        .text_color(hex(marelle::MUTE))
                        .child(check.line.clone()),
                ),
        )
        .children(end)
}

/// Nothing on a PC without a battery, or before a game was played on it.
pub fn lasting(s: Sizes) -> Option<AnyElement> {
    let games = battery::lasting();
    if games.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(s.gap))
            .child(marelle::title(
                say("On a full battery", "Avec une batterie pleine"),
                s.title,
            ))
            .child(
                div()
                    .pb(px(4.))
                    .text_size(px(s.small + 1.))
                    .text_color(hex(marelle::MUTE))
                    .child(say(
                        "Measured while you played unplugged.",
                        "Mesuré pendant vos parties sur batterie.",
                    )),
            )
            .children(games.into_iter().take(MOST).map(|(title, time)| {
                div()
                    .w_full()
                    .px(px(s.gap + 4.))
                    .py(px(s.gap - 4.))
                    .rounded(px(12.))
                    .bg(hex(marelle::PANEL))
                    .flex()
                    .justify_between()
                    .gap(px(s.gap))
                    .text_size(px(s.text))
                    .text_color(hex(marelle::INK))
                    .child(div().min_w_0().truncate().child(title))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(time),
                    )
            }))
            .into_any_element(),
    )
}
