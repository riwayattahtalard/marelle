//! Dev-OS fork: on the home page, the game left on another PC
//! (`services/remote_control.rs`): one press goes on with it here.

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};

use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::services::remote_control;
use crate::theme::hex;

pub fn render() -> Option<AnyElement> {
    let left = remote_control::go_on()?;
    let later = left.clone();
    let stays = left.save_stays();
    Some(
        div()
            .w_full()
            .px(px(20.))
            .py(px(14.))
            .rounded(px(14.))
            .bg(hex(marelle::PANEL))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(14.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::INK))
                            .child(left.title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(hex(marelle::MUTE))
                            .child(left.line()),
                    )
                    .when(stays, |d| {
                        d.child(
                            div()
                                .text_size(px(14.))
                                .text_color(hex(marelle::MUTE))
                                .child(say(
                                    "Its save doesn't follow: automatic cloud save isn't on for this game.",
                                    "Sa sauvegarde ne suit pas : la sauvegarde automatique n'est pas active pour ce jeu.",
                                )),
                        )
                    }),
            )
            .child(
                button("home-go-on-later", ButtonTheme::Outline)
                    .small(true)
                    .label(say("Not now", "Pas maintenant"))
                    .on_click(move |_, _, cx| later.dismiss(cx)),
            )
            .child(
                button("home-go-on", ButtonTheme::Primary)
                    .small(true)
                    .label(left.label())
                    .on_click(move |_, _, cx| left.clone().take(cx)),
            )
            .into_any_element(),
    )
}
