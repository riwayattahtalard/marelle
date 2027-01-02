//! Dev-OS fork: several games changed at once (`/organize`), from the
//! library (services/many_games.rs).

use std::time::Instant;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, ScrollWheelEvent,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use hydra_core::library::Presentation;

use super::home::marelle_view::tile_width;
use super::voice::buttons;
use super::wishlist::Pictures;
use crate::bilan_face::{self, WINDOW};
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::organize_face as face;
use crate::services::many_games;
use crate::theme::hex;

const GAP: f32 = 16.;
const TILE: f32 = 130.;
/// Drawn at once; the rest comes with "show more".
const PAGE: usize = 120;

pub struct OrganizePage {
    scroll: ScrollArea,
    images: Pictures,
    shown: usize,
}

impl OrganizePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        OrganizePage {
            scroll: ScrollArea::new(),
            images: Pictures::default(),
            shown: PAGE,
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        cx.notify();
    }

    /// Another page is shown.
    pub fn left(&mut self, cx: &mut Context<Self>) {
        self.images.let_go(cx);
        self.shown = PAGE;
        many_games::left();
    }

    fn tile(&mut self, group: &Presentation, picked: bool, cx: &mut Context<Self>) -> AnyElement {
        let width = tile_width(TILE, GAP);
        let size = (width, (width * face::TALL).round());
        let picture = marelle::portrait_url(&group.game).and_then(|url| {
            self.images
                .rounded(&url, size, 11., |page: &mut Self| &mut page.images, cx)
        });
        let key = many_games::key(group);
        face::tile(group, picture, picked, width, WINDOW)
            .id(SharedString::from(format!("organize-{key}")))
            .cursor_pointer()
            .map(crate::components::focus::keyboard_button)
            .hover(|s| s.opacity(0.92))
            .on_click(move |_, _, cx| many_games::toggle(&key, cx))
            .into_any_element()
    }
}

impl Render for OrganizePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let games = many_games::listed();
        let picked = many_games::picked();
        let tiles: Vec<AnyElement> = games
            .iter()
            .take(self.shown)
            .map(|group| self.tile(group, picked.contains(&many_games::key(group)), cx))
            .collect();
        let mut filters = face::filters();
        filters.push(face::pick_all());
        let list = if tiles.is_empty() {
            bilan_face::message(face::nothing(), WINDOW)
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap(px(GAP))
                .children(tiles)
                .into_any_element()
        };
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(face::title(), 36.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(hex(marelle::MUTE))
                            .child(face::explain()),
                    ),
            )
            .child(buttons(filters))
            .child(list)
            .when(games.len() > self.shown, |d| {
                d.child(
                    div().flex().justify_center().child(
                        button("organize-more", ButtonTheme::Outline)
                            .label(say("Show more", "Afficher la suite"))
                            .on_click(cx.listener(|page: &mut Self, _, _, cx| {
                                page.shown += PAGE;
                                cx.notify();
                            })),
                    ),
                )
            });
        let body = self.scroll.render(Instant::now(), window, column);
        // what can be changed stays in sight under the covers
        let bar = (!picked.is_empty()).then(|| {
            div()
                .flex_none()
                .px(px(28.))
                .py(px(16.))
                .bg(hex(marelle::SINK))
                .child(face::actions(WINDOW, &mut |_, acts| buttons(acts), cx))
        });
        div()
            .id("organize-page")
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("organize-list")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .on_scroll_wheel(cx.listener(
                        |page: &mut Self, event: &ScrollWheelEvent, _, cx| {
                            if page.scroll.wheel(event) {
                                cx.notify();
                            }
                        },
                    ))
                    .child(body),
            )
            .children(bar)
    }
}
