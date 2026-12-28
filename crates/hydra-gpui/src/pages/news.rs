//! Dev-OS fork: the news of a game (`/news/<shop>/<id>`), from its menu
//! (services/news.rs).

use std::time::Instant;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, ScrollWheelEvent,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use super::home::marelle_view::chip;
use crate::bilan_face::{self, WINDOW};
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::news_face as face;
use crate::services::news::{self, Item};
use crate::theme::hex;

pub struct NewsPage {
    shop: String,
    object_id: String,
    updates_only: bool,
    scroll: ScrollArea,
}

fn card(item: &Item) -> AnyElement {
    let (id, link) = (item.id.clone(), item.link.clone());
    let end = div()
        .flex()
        .gap(px(8.))
        .pt(px(4.))
        .when(face::is_long(item), |d| {
            d.child(
                button(
                    SharedString::from(format!("news-more-{id}")),
                    ButtonTheme::Outline,
                )
                .small(true)
                .label(face::more_words(news::is_open(item)))
                .on_click(move |_, _, cx| {
                    news::turn(&id);
                    cx.refresh_windows();
                }),
            )
        })
        .child(
            button(
                SharedString::from(format!("news-link-{}", item.id)),
                ButtonTheme::Outline,
            )
            .small(true)
            .label(say("Open in the browser", "Ouvrir dans le navigateur"))
            .on_click(move |_, _, cx| cx.open_url(&link)),
        );
    face::card(item, WINDOW, Some(end.into_any_element())).into_any_element()
}

impl NewsPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        NewsPage {
            shop: String::new(),
            object_id: String::new(),
            updates_only: false,
            scroll: ScrollArea::new(),
        }
    }

    pub fn open(&mut self, shop: &str, object_id: &str, cx: &mut Context<Self>) {
        self.shop = shop.into();
        self.object_id = object_id.into();
        self.updates_only = false;
        self.scroll.reset();
        cx.notify();
    }
}

impl Render for NewsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = crate::app::find_library_game(&self.shop, &self.object_id)
            .map_or_else(|| news::label().to_string(), |g| g.game.title().to_string());
        let state = news::of(&self.shop, &self.object_id);
        let (items, both) = face::shown(&state, self.updates_only);
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(300.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(marelle::title(title, 36.).truncate())
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .text_color(hex(marelle::MUTE))
                            .child(face::explain()),
                    ),
            )
            .when(both, |d| {
                d.children(
                    [(false, face::all_words()), (true, face::updates_words())].map(
                        |(updates, words)| {
                            chip(
                                ("news-kind", usize::from(updates)),
                                words.into(),
                                self.updates_only == updates,
                            )
                            .on_click(cx.listener(
                                move |page: &mut Self, _, _, cx| {
                                    page.updates_only = updates;
                                    cx.notify();
                                },
                            ))
                        },
                    ),
                )
            });
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(header)
            .map(|d| {
                if items.is_empty() {
                    d.child(bilan_face::message(face::nothing(&state), WINDOW))
                } else {
                    d.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .children(items.iter().map(card)),
                    )
                }
            });
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("news-page")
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
