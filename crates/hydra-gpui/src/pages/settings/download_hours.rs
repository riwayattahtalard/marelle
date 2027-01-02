//! Dev-OS fork: when downloads may run, in the download settings
//! (services/download_hours.rs).

use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use serde_json::json;

use super::SettingsPage;
use super::ally_back_buttons::value_button;
use crate::marelle::{self, say};
use crate::services::download_hours::{self as when, Choice};
use crate::theme::hex;

impl SettingsPage {
    pub(super) fn download_hours(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let choice = Choice::get();
        let tick = |key: &'static str, on: bool, title: String, cx: &mut Context<Self>| {
            super::look::checkbox(key, on, title, false).on_click(cx.listener(
                move |_, _, _, cx| {
                    when::set(key, json!(!on), cx);
                    cx.notify();
                },
            ))
        };
        let hour = |key: &'static str, hour: u32, cx: &mut Context<Self>| {
            let step = |later: bool, cx: &mut Context<Self>| {
                value_button(format!("{key}-{later}"), if later { "+" } else { "−" }).on_click(
                    cx.listener(move |_, _, _, cx| {
                        when::turn(key, hour, later, cx);
                        cx.notify();
                    }),
                )
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(step(false, cx))
                .child(
                    div()
                        .w(px(46.))
                        .flex()
                        .justify_center()
                        .text_color(hex(marelle::INK))
                        .child(when::hour(hour)),
                )
                .child(step(true, cx))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(tick(when::WAIT, choice.wait, when::wait_title().into(), cx))
            .child(tick(
                when::HOURS,
                choice.hours,
                when::hours_title(&choice),
                cx,
            ))
            .when(choice.hours, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .text_color(hex(marelle::MUTE))
                        .child(say("From", "De"))
                        .child(hour(when::FROM, choice.from, cx))
                        .child(say("to", "à"))
                        .child(hour(when::TO, choice.to, cx)),
                )
            })
            .into_any_element()
    }
}
