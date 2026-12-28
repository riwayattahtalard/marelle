//! Dev-OS fork: "What to play tonight?" (`/tonight`), from the home's "To
//! finish" (services/tonight.rs).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Render, RenderImage, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled,
    StyledImage, Window, div, img, prelude::*, px,
};

use super::home::marelle_view::chip;
use crate::bilan_face::{self, WINDOW};
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::services::tonight::{self, Offer};
use crate::theme::hex;
use crate::tonight_face as face;

pub struct TonightPage {
    scroll: ScrollArea,
    images: HashMap<String, Option<Arc<RenderImage>>>,
}

impl TonightPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        TonightPage {
            scroll: ScrollArea::new(),
            images: HashMap::new(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        tonight::opened();
        cx.notify();
    }

    fn image(&mut self, url: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (w, h) = face::cover_size(WINDOW);
        if !self.images.contains_key(url) {
            self.images.insert(url.to_string(), None);
            let (this, key) = (cx.entity().downgrade(), url.to_string());
            // wide art is cropped to the cover: loaded larger than the box
            let device = (w * 3. * crate::app::scale()).ceil() as u32;
            crate::images::load_max_width(url.to_string(), device, move |image, cx| {
                let _ = this.update(cx, |page, cx| {
                    page.images.insert(key, Some(image));
                    cx.notify();
                });
            });
        }
        let image = self.images.get(url)?.clone()?;
        Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
        )
    }

    fn card(&mut self, offer: &Offer, first: bool, cx: &mut Context<Self>) -> AnyElement {
        let picture = marelle::portrait_url(&offer.group.game).and_then(|url| self.image(&url, cx));
        let id = |what: &str| SharedString::from(format!("tonight-{what}-{}", offer.key()));
        let (shop, object_id) = (
            offer.group.game.shop().to_string(),
            offer.group.game.object_id().to_string(),
        );
        let path = offer.path();
        let end = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                button(id("page"), ButtonTheme::Outline)
                    .label(say("Game page", "Page du jeu"))
                    .on_click(move |_, _, cx| crate::shell::navigate(&path, cx)),
            )
            .child(
                button(
                    id("play"),
                    if first {
                        ButtonTheme::Primary
                    } else {
                        ButtonTheme::Outline
                    },
                )
                .label(say("Play", "Jouer"))
                .on_click(move |_, _, cx| crate::services::games::play(&shop, &object_id, cx)),
            )
            .into_any_element();
        face::card(offer, picture, WINDOW, end).into_any_element()
    }
}

impl Render for TonightPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (offers, more) = tonight::offers(&crate::app::library());
        let now = tonight::minutes();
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
                    .child(marelle::title(tonight::name(), 36.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(20.))
                            .text_color(hex(marelle::MUTE))
                            .child(tonight::explain()),
                    ),
            )
            .children(tonight::TIMES.map(|minutes| {
                chip(
                    ("tonight-time", minutes as usize),
                    tonight::time_words(minutes).into(),
                    minutes == now,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    tonight::set_minutes(minutes);
                    cx.notify();
                }))
            }));
        let cards: Vec<AnyElement> = offers
            .iter()
            .enumerate()
            .map(|(i, offer)| self.card(offer, i == 0, cx))
            .collect();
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
                if cards.is_empty() {
                    d.child(bilan_face::message(tonight::nothing(), WINDOW))
                } else {
                    d.child(div().flex().flex_col().gap(px(10.)).children(cards))
                }
            })
            .when(more, |d| {
                d.child(
                    div().flex().justify_center().child(
                        button("tonight-others", ButtonTheme::Outline)
                            .label(say("Other ideas", "D’autres idées"))
                            .on_click(cx.listener(|_, _, _, cx| {
                                tonight::others();
                                cx.notify();
                            })),
                    ),
                )
            });
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("tonight-page")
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
