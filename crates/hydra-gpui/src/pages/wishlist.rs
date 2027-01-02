//! Dev-OS fork: the games given away and the followed ones (`/wishlist`),
//! from the home, the profile menu and the search (services/wishes.rs).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Render, RenderImage, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};

use super::home::marelle_view::tile_width;
use crate::bilan_face::{self, WINDOW};
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::services::release_calendar::{self, Soon};
use crate::services::wishes::{self, Load, Wish};
use crate::wishes_face as face;

const GAP: f32 = 16.;
/// The narrowest card of a game given away.
const FREE_WIDTH: f32 = 230.;
/// The narrowest cover of a game to come.
const SOON_WIDTH: f32 = 150.;

pub struct WishlistPage {
    scroll: ScrollArea,
    images: Pictures,
}

/// The pictures of a view, by address and width.
#[derive(Default)]
pub struct Pictures(HashMap<(String, u32), Option<Arc<RenderImage>>>);

impl Pictures {
    /// Gives their memory back; they are read again when they are next drawn.
    pub fn let_go(&mut self, cx: &mut gpui::App) {
        let gone: Vec<_> = self.0.drain().filter_map(|(_, image)| image).collect();
        // the window being drawn now takes them off at its next turn
        cx.defer(move |cx| {
            for image in gone {
                cx.drop_image(image, None);
            }
        });
    }

    /// The picture filling `w` x `h`, once it is there. `of` finds this again
    /// in the view.
    pub fn get<V: 'static>(
        &mut self,
        url: &str,
        size: (f32, f32),
        of: fn(&mut V) -> &mut Pictures,
        cx: &mut Context<V>,
    ) -> Option<AnyElement> {
        let below = if size.0 > size.1 { 0. } else { 11. };
        self.rounded(url, size, below, of, cx)
    }

    /// The same, with the corners `below` it.
    pub fn rounded<V: 'static>(
        &mut self,
        url: &str,
        (w, h): (f32, f32),
        below: f32,
        of: fn(&mut V) -> &mut Pictures,
        cx: &mut Context<V>,
    ) -> Option<AnyElement> {
        let device = (w * 1.2 * crate::app::scale()).ceil() as u32;
        let key = (url.to_string(), device);
        if !self.0.contains_key(&key) {
            self.0.insert(key.clone(), None);
            let (this, kept) = (cx.entity().downgrade(), key.clone());
            // cut to the shape shown: a wide picture in an upright place would
            // otherwise come far too small
            let (wide, tall) = (device as f32, device as f32 * h / w);
            let cut = move |image: image::DynamicImage| {
                let (iw, ih) = (image.width() as f32, image.height() as f32);
                let k = (iw / wide).min(ih / tall).min(1.);
                let side = |side: f32| ((side * k).round() as u32).max(1);
                hydra_anim::resize::resize_to_fill(
                    &image,
                    side(wide),
                    side(tall),
                    image::imageops::FilterType::CatmullRom,
                )
                .into_rgba8()
            };
            crate::images::load_processed(url.to_string(), cut, move |image, cx| {
                let _ = this.update(cx, |view, cx| {
                    of(view).0.insert(kept, Some(image));
                    cx.notify();
                });
            });
        }
        let image = self.0.get(&key)?.clone()?;
        Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Cover)
                .rounded_t(px(11.))
                .rounded_b(px(below))
                .into_any_element(),
        )
    }
}

impl WishlistPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        WishlistPage {
            scroll: ScrollArea::new(),
            images: Pictures::default(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        cx.notify();
    }

    fn wish(&mut self, wish: &Wish, cx: &mut Context<Self>) -> AnyElement {
        let size = face::cover_size(WINDOW);
        let picture = wish.cover_image_url.as_deref().and_then(|url| {
            self.images
                .get(url, size, |page: &mut Self| &mut page.images, cx)
        });
        let id = |what: &str| SharedString::from(format!("wish-{what}-{}", wish.object_id));
        let (path, next, gone) = (wish.path(), wish.clone(), wish.clone());
        let end = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                button(id("alert"), ButtonTheme::Outline)
                    .label(wish.alert_words())
                    .on_click(move |_, _, cx| wishes::next_alert(&next, cx)),
            )
            .child(
                button(id("page"), ButtonTheme::Outline)
                    .label(say("Game page", "Page du jeu"))
                    .on_click(move |_, _, cx| crate::shell::navigate(&path, cx)),
            )
            .child(
                button(id("remove"), ButtonTheme::Outline)
                    .label(say("Remove", "Retirer"))
                    .on_click(move |_, _, cx| wishes::remove(&gone.shop, &gone.object_id, cx)),
            )
            .into_any_element();
        face::wish(wish, picture, WINDOW, end).into_any_element()
    }

    fn soon(&mut self, one: &Soon, cx: &mut Context<Self>) -> AnyElement {
        let width = tile_width(SOON_WIDTH, GAP);
        let size = (width, (width * face::TALL).round());
        let picture = one.cover_image_url.as_deref().and_then(|url| {
            self.images
                .rounded(url, size, 0., |page: &mut Self| &mut page.images, cx)
        });
        let follow = one.follow_words().map(|words| {
            let game = one.clone();
            div()
                .pt(px(8.))
                .child(
                    button(
                        SharedString::from(format!("soon-follow-{}", one.object_id)),
                        ButtonTheme::Outline,
                    )
                    .label(words)
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        game.follow(cx)
                    }),
                )
                .into_any_element()
        });
        let path = one.path();
        face::soon(one, picture, width, WINDOW, follow)
            .id(SharedString::from(format!("soon-{}", one.object_id)))
            .cursor_pointer()
            .map(crate::components::focus::keyboard_button)
            .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
            .into_any_element()
    }
}

/// The games given away, as cards; both the page and the home draw them.
pub fn free_cards<V: 'static>(
    images: &mut Pictures,
    of: fn(&mut V) -> &mut Pictures,
    most: usize,
    cx: &mut Context<V>,
) -> Vec<AnyElement> {
    let width = tile_width(FREE_WIDTH, GAP);
    wishes::free_now()
        .iter()
        .take(most)
        .map(|game| {
            let size = (width, (width * face::WIDE).round());
            let picture = game
                .image_url
                .as_deref()
                .and_then(|url| images.get(url, size, of, cx));
            let open = game.clone();
            face::free(game, picture, width, WINDOW)
                .id(SharedString::from(format!(
                    "free-{}-{}",
                    game.store, game.id
                )))
                .cursor_pointer()
                .hover(|s| s.opacity(0.92))
                .map(crate::components::focus::keyboard_button)
                .on_click(move |_, _, cx| open.open(cx))
                .into_any_element()
        })
        .collect()
}

pub fn free_row(cards: Vec<AnyElement>) -> gpui::Div {
    div().flex().flex_wrap().gap(px(GAP)).children(cards)
}

impl Render for WishlistPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let free = free_cards(
            &mut self.images,
            |page: &mut Self| &mut page.images,
            usize::MAX,
            cx,
        );
        let list = match wishes::wishes() {
            Load::Loading => bilan_face::message(say("One moment…", "Un instant…"), WINDOW),
            Load::Missing(why) => bilan_face::message(why, WINDOW),
            Load::Ready(list) if list.is_empty() => bilan_face::message(face::no_wish(), WINDOW),
            Load::Ready(list) => {
                let rows: Vec<AnyElement> = list.iter().map(|w| self.wish(w, cx)).collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .children(rows)
                    .into_any_element()
            }
        };
        let (soon, games) = release_calendar::soon();
        let mut tiles: Vec<AnyElement> = soon.iter().map(|one| self.soon(one, cx)).collect();
        let ports = tiles.split_off(games);
        let section = |title: &'static str, size: f32, body: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(marelle::title(title, size))
                .child(body)
        };
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(26.))
            .child(section(face::wishes_title(), 36., list))
            .when(!free.is_empty(), |d| {
                d.child(section(
                    face::free_title(),
                    24.,
                    free_row(free).into_any_element(),
                ))
            })
            .when(!tiles.is_empty(), |d| {
                d.child(section(
                    face::soon_title(),
                    24.,
                    free_row(tiles).into_any_element(),
                ))
            })
            .when(!ports.is_empty(), |d| {
                d.child(section(
                    face::announced_title(),
                    24.,
                    free_row(ports).into_any_element(),
                ))
            });
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("wishlist-page")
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
