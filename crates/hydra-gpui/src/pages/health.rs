//! Dev-OS fork: the health page (`/health`), from the search and the library.

use std::time::Instant;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, ScrollWheelEvent,
    SharedString, Styled, Window, div, px,
};

use crate::bilan_face::WINDOW;
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::health_face as face;
use crate::marelle::{self, say};
use crate::services::health;
use crate::theme::hex;

pub struct HealthPage {
    scroll: ScrollArea,
}

impl HealthPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        HealthPage {
            scroll: ScrollArea::new(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        health::look(cx);
        cx.notify();
    }
}

impl Render for HealthPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let checks = health::checks();
        let rows = checks.iter().map(|check| {
            let end = check.act.map(|(words, act)| {
                button(
                    SharedString::from(format!("health-{}", check.id)),
                    ButtonTheme::Outline,
                )
                .label(words)
                .on_click(move |_, _, cx| health::run(act, cx))
                .into_any_element()
            });
            face::row(check, WINDOW, end)
        });
        let header = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(face::title(), 36.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(hex(marelle::MUTE))
                            .child(health::summary(&checks)),
                    ),
            )
            .child(
                button("health-again", ButtonTheme::Outline)
                    .label(if health::looking() {
                        say("Looking…", "On regarde…")
                    } else {
                        say("Look again", "Regarder à nouveau")
                    })
                    .on_click(|_, _, cx| health::look(cx)),
            );
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(header)
            .child(div().flex().flex_col().gap(px(8.)).children(rows))
            .children(face::lasting(WINDOW));
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("health-page")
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
