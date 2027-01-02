//! Dev-OS fork: the games given away and the followed ones in Big Picture
//! (`/wishlist`). A opens (the shop, the game's page), X changes the price to
//! wait for, Y stops following. Under them, what comes out soon
//! (services/release_calendar.rs): X follows a game.

use gpui::{
    AnyElement, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use hydra_bp_nav::layout::WISHLIST_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::library::art;
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::marelle::{self, say};
use crate::services::release_calendar::{self, Soon};
use crate::services::wishes::{self, FreeGame, Load, Wish};
use crate::wishes_face as face;

const SCROLL_ID: &str = "wishlist-page-scroll";
const GAP: f32 = 18.;
const FREE_WIDTH: f32 = 300.;
const SOON_WIDTH: f32 = 190.;

pub struct WishlistPage {
    scroll: ScrollHandle,
    first: Option<String>,
}

fn wish_id(wish: &Wish) -> String {
    format!("wish-{}", wish.object_id)
}

fn free_id(game: &FreeGame) -> String {
    format!("free-{}-{}", game.store, game.id)
}

fn picture(url: Option<&str>, (w, h): (f32, f32), scale: f32, bottom: f32) -> Option<AnyElement> {
    match cover_art(url?, w, h, scale) {
        art::Art::Ready { image, .. } => Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Fill)
                .rounded_t(px(11.))
                .rounded_b(px(bottom))
                .into_any_element(),
        ),
        _ => None,
    }
}

impl WishlistPage {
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

    pub fn render(&mut self, window: &mut Window) -> AnyElement {
        let load = wishes::wishes();
        // the games given away wait for the followed ones, drawn above them:
        // alone on the page they would take the focus and scroll it down
        let free = match &load {
            Load::Loading => Default::default(),
            _ => wishes::free_now(),
        };
        let list = match &load {
            Load::Ready(list) => list.clone(),
            _ => Default::default(),
        };
        let (soon, games) = match &load {
            Load::Loading => Default::default(),
            _ => release_calendar::soon(),
        };
        self.first = list
            .first()
            .map(wish_id)
            .or_else(|| free.first().map(free_id))
            .or_else(|| soon.first().map(soon_id));
        let scale = window.scale_factor();
        let room = f32::from(window.viewport_size().width) - 2. * theme::spacing(16.);
        let (columns, width) = marelle::tiles(room, FREE_WIDTH, GAP);
        let (covers, cover) = marelle::tiles(room, SOON_WIDTH, GAP);
        Group::vertical(WISHLIST_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let rows: Vec<AnyElement> =
                        list.iter().map(|wish| draw_wish(wish, scale)).collect();
                    let wishes = match &load {
                        Load::Loading => {
                            bilan_face::message(say("One moment…", "Un instant…"), BIG_PICTURE)
                        }
                        Load::Missing(why) => bilan_face::message(why, BIG_PICTURE),
                        Load::Ready(list) if list.is_empty() => {
                            bilan_face::message(face::no_wish(), BIG_PICTURE)
                        }
                        Load::Ready(_) => div()
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .children(rows)
                            .into_any_element(),
                    };
                    let lines: Vec<AnyElement> = free
                        .chunks(columns.max(1))
                        .enumerate()
                        .map(|(i, line)| {
                            Group::horizontal(format!("wishlist-free-{i}"))
                                .scope(|| {
                                    let last = line.len() - 1;
                                    let cards: Vec<AnyElement> = line
                                        .iter()
                                        .enumerate()
                                        .map(|(n, game)| draw_free(game, n == last, width, scale))
                                        .collect();
                                    div().flex().gap(px(GAP)).children(cards).into_any_element()
                                })
                                .into_any_element()
                        })
                        .collect();
                    let (to_come, ports) = soon.split_at(games);
                    let to_come = soon_lines("soon", to_come, covers, cover, scale);
                    let ports = soon_lines("ports", ports, covers, cover, scale);
                    let title = |lines: &[AnyElement], words: &'static str| {
                        (!lines.is_empty()).then(|| marelle::title(words, 28.).pt(px(10.)))
                    };
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(marelle::title(face::wishes_title(), 36.))
                        .child(wishes)
                        .children(title(&lines, face::free_title()))
                        .children(lines)
                        .children(title(&to_come, face::soon_title()))
                        .children(to_come)
                        .children(title(&ports, face::announced_title()))
                        .children(ports)
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("wishlist-page")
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

fn soon_id(one: &Soon) -> String {
    format!("soon-{}", one.object_id)
}

fn soon_lines(
    name: &str,
    list: &[Soon],
    columns: usize,
    width: f32,
    scale: f32,
) -> Vec<AnyElement> {
    list.chunks(columns.max(1))
        .enumerate()
        .map(|(i, line)| {
            Group::horizontal(format!("wishlist-{name}-{i}"))
                .scope(|| {
                    let last = line.len() - 1;
                    let cards: Vec<AnyElement> = line
                        .iter()
                        .enumerate()
                        .map(|(n, one)| draw_soon(one, n == last, width, scale))
                        .collect();
                    div().flex().gap(px(GAP)).children(cards).into_any_element()
                })
                .into_any_element()
        })
        .collect()
}

fn draw_soon(one: &Soon, last: bool, width: f32, scale: f32) -> AnyElement {
    let id = soon_id(one);
    let art = picture(
        one.cover_image_url.as_deref(),
        (width, (width * face::TALL).round()),
        scale,
        0.,
    );
    let path = one.path();
    let open = Handler::new(move |_, cx| {
        crate::big_picture::navigate(&path, cx);
    });
    let mut actions = ItemActions::default();
    if !one.is_port() {
        let game = one.clone();
        actions.press.x = Some(Handler::new(move |_, cx| game.follow(cx)));
    }
    let mut overrides = FocusOverrides::new();
    if last {
        overrides.set(FocusDirection::Right, Some(FocusOverrideTarget::Block));
    }
    let focused = nav::is_focus_visible(&id);
    let follow = one.follow_words().map(|words| {
        div()
            .text_size(px(BIG_PICTURE.small))
            .text_color(crate::theme::hex(if one.followed() {
                marelle::CITRON
            } else {
                marelle::MUTE
            }))
            .child(words)
            .into_any_element()
    });
    FocusItem::new(id.clone())
        .label(one.title.clone())
        .actions(actions)
        .navigation_overrides(overrides)
        .primary(open.clone())
        .on_click(open)
        .wrap(
            face::soon(one, art, width, BIG_PICTURE, follow)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(14.))),
        )
        .into_any_element()
}

fn draw_wish(wish: &Wish, scale: f32) -> AnyElement {
    let id = wish_id(wish);
    let cover = picture(
        wish.cover_image_url.as_deref(),
        face::cover_size(BIG_PICTURE),
        scale,
        11.,
    );
    let (path, next, gone) = (wish.path(), wish.clone(), wish.clone());
    let open = Handler::new(move |_, cx| {
        crate::big_picture::navigate(&path, cx);
    });
    let mut actions = ItemActions::default();
    actions.press.x = Some(Handler::new(move |_, cx| wishes::next_alert(&next, cx)));
    actions.press.y = Some(Handler::new(move |_, cx| {
        wishes::remove(&gone.shop, &gone.object_id, cx)
    }));
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(wish.title.clone())
        .actions(actions)
        .primary(open.clone())
        .on_click(open)
        .wrap(
            face::wish(wish, cover, BIG_PICTURE, div().into_any_element())
                .id(SharedString::from(id))
                .children(focused.then(|| ring(16.))),
        )
        .into_any_element()
}

fn draw_free(game: &FreeGame, last: bool, width: f32, scale: f32) -> AnyElement {
    let id = free_id(game);
    let art = picture(
        game.image_url.as_deref(),
        (width, (width * face::WIDE).round()),
        scale,
        0.,
    );
    let shop = game.clone();
    let open = Handler::new(move |_, cx| shop.open(cx));
    let mut overrides = FocusOverrides::new();
    if last {
        overrides.set(FocusDirection::Right, Some(FocusOverrideTarget::Block));
    }
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(game.title.clone())
        .navigation_overrides(overrides)
        .primary(open.clone())
        .on_click(open)
        .wrap(
            face::free(game, art, width, BIG_PICTURE)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(14.))),
        )
        .into_any_element()
}
