//! Dev-OS fork: the health page in Big Picture (`/health`): A does what a row
//! offers.

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use hydra_bp_nav::layout::HEALTH_PAGE_REGION_ID;

use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::BIG_PICTURE;
use crate::health_face as face;
use crate::marelle;
use crate::services::health::{self, Check};
use crate::theme::hex;

const SCROLL_ID: &str = "health-page-scroll";

pub struct HealthPage {
    scroll: ScrollHandle,
    looked: bool,
}

impl HealthPage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            looked: false,
        }
    }

    /// The page was left: the next visit looks again.
    pub fn left(&mut self) {
        self.looked = false;
    }

    pub fn render(&mut self, cx: &mut App) -> AnyElement {
        if !self.looked {
            self.looked = true;
            health::look(cx);
        }
        let checks = health::checks();
        Group::vertical(HEALTH_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(marelle::title(face::title(), 40.))
                        .child(
                            div()
                                .text_size(px(BIG_PICTURE.text))
                                .text_color(hex(marelle::MUTE))
                                .child(health::summary(&checks)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(10.))
                                .children(checks.iter().map(draw)),
                        )
                        .children(face::lasting(BIG_PICTURE))
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("health-page")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(px(theme::spacing(16.)))
                            .pt(px(16.))
                            .pb(px(44.))
                            .child(content),
                    )
                    .into_any_element()
            })
            .into_any_element()
    }
}

/// Every row takes the focus, so the page scrolls with the pad.
fn draw(check: &Check) -> AnyElement {
    let id = format!("health-{}", check.id);
    let act = check.act;
    let handler = Handler::new(move |_, cx| {
        if let Some((_, act)) = act {
            health::run(act, cx);
        }
    });
    let end = act.map(|(words, _)| {
        div()
            .flex_none()
            .text_size(px(BIG_PICTURE.small + 1.))
            .text_color(hex(marelle::CITRON))
            .child(words)
            .into_any_element()
    });
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(check.title.to_string())
        .primary(handler.clone())
        .on_click(handler)
        .wrap(
            face::row(check, BIG_PICTURE, end)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(14.))),
        )
        .into_any_element()
}
