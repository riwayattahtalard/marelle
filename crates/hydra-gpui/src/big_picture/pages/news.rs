//! Dev-OS fork: the news of a game in Big Picture (`/news/<shop>/<id>`), from
//! its menu: A shows the rest of one, X opens it in the browser.

use std::cell::Cell;

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use hydra_bp_nav::layout::NEWS_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::marelle;
use crate::news_face as face;
use crate::services::news::{self, Item};
use crate::theme::hex;

const SCROLL_ID: &str = "news-page-scroll";

thread_local! {
    static UPDATES_ONLY: Cell<bool> = const { Cell::new(false) };
}

pub struct NewsPage {
    scroll: ScrollHandle,
    first: Option<String>,
}

fn focus_id(item: &Item) -> String {
    format!("news-{}", item.id)
}

impl NewsPage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            first: None,
        }
    }

    /// Where the page opens.
    pub fn first(&self) -> Option<&str> {
        self.first.as_deref()
    }

    /// The page was left: the next one shows everything.
    pub fn left(&mut self) {
        UPDATES_ONLY.set(false);
    }

    pub fn render(&mut self, shop: &str, object_id: &str) -> AnyElement {
        let title = crate::app::find_library_game(shop, object_id)
            .map_or_else(|| news::label().to_string(), |g| g.game.title().to_string());
        let state = news::of(shop, object_id);
        let updates_only = UPDATES_ONLY.get();
        let (items, both) = face::shown(&state, updates_only);
        self.first = items.first().map(focus_id);
        Group::vertical(NEWS_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let below = items.first().map_or(FocusOverrideTarget::Block, |item| {
                        FocusOverrideTarget::item(focus_id(item))
                    });
                    let choices = both.then(|| {
                        Group::horizontal("news-kinds").scope(|| {
                            div()
                                .flex()
                                .gap(px(10.))
                                .children(
                                    [(false, face::all_words()), (true, face::updates_words())]
                                        .map(|(updates, words)| {
                                            catalogue_tile::choice(
                                                &format!("news-kind-{updates}"),
                                                Face::Words(words.into()),
                                                updates == updates_only,
                                                FocusOverrides::new()
                                                    .with(FocusDirection::Down, below.clone()),
                                                false,
                                                Handler::new(move |_, cx| {
                                                    UPDATES_ONLY.set(updates);
                                                    cx.refresh_windows();
                                                }),
                                            )
                                        }),
                                )
                                .into_any_element()
                        })
                    });
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(marelle::title(title.clone(), 36.).truncate())
                        .child(
                            div()
                                .text_size(px(BIG_PICTURE.small + 1.))
                                .text_color(hex(marelle::MUTE))
                                .child(face::explain()),
                        )
                        .children(choices)
                        .map(|d| {
                            if items.is_empty() {
                                d.child(bilan_face::message(face::nothing(&state), BIG_PICTURE))
                            } else {
                                d.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(12.))
                                        .children(items.iter().map(draw)),
                                )
                            }
                        })
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("news-page")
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

fn draw(item: &Item) -> AnyElement {
    let id = focus_id(item);
    let (news_id, link) = (item.id.clone(), item.link.clone());
    let turn = Handler::new(move |_, cx| {
        news::turn(&news_id);
        cx.refresh_windows();
    });
    let mut actions = ItemActions::default();
    actions.press.x = Some(Handler::new(move |_, cx| cx.open_url(&link)));
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(item.title.clone())
        .actions(actions)
        .primary(turn.clone())
        .on_click(turn)
        .wrap(
            face::card(item, BIG_PICTURE, None)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(16.))),
        )
        .into_any_element()
}
