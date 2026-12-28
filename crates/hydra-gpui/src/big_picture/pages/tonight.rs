//! Dev-OS fork: "What to play tonight?" in Big Picture (`/tonight`), from the
//! home's "To finish": A plays, X opens the game's page.

use gpui::{
    AnyElement, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    prelude::*, px,
};
use hydra_bp_nav::layout::TONIGHT_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use super::library::art;
use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::marelle::{self, say};
use crate::services::tonight::{self, Offer};
use crate::theme::hex;
use crate::tonight_face as face;

const SCROLL_ID: &str = "tonight-page-scroll";
const OTHERS_ID: &str = "tonight-others";

pub struct TonightPage {
    scroll: ScrollHandle,
    first: Option<String>,
}

fn time_id(minutes: u32) -> String {
    format!("tonight-time-{minutes}")
}

fn focus_id(offer: &Offer) -> String {
    format!("tonight-{}", offer.key())
}

impl TonightPage {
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
        let (offers, more) = tonight::offers(&crate::app::library());
        self.first = offers.first().map(focus_id);
        let now = tonight::minutes();
        let scale = window.scale_factor();
        Group::vertical(TONIGHT_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let below = offers.first().map_or(FocusOverrideTarget::Block, |offer| {
                        FocusOverrideTarget::item(focus_id(offer))
                    });
                    let choices = tonight::TIMES
                        .map(|minutes| {
                            catalogue_tile::choice(
                                &time_id(minutes),
                                Face::Words(tonight::time_words(minutes).into()),
                                minutes == now,
                                FocusOverrides::new().with(FocusDirection::Down, below.clone()),
                                false,
                                Handler::new(move |_, cx| {
                                    tonight::set_minutes(minutes);
                                    cx.refresh_windows();
                                }),
                            )
                        })
                        .into_iter()
                        .collect();
                    let heading = Group::horizontal("tonight-times").scope(|| {
                        catalogue_tile::heading(tonight::name(), choices).into_any_element()
                    });
                    let cards: Vec<AnyElement> = offers
                        .iter()
                        .enumerate()
                        .map(|(i, offer)| {
                            // up from the first reaches the time that is on
                            let above = (i == 0).then(|| time_id(now));
                            draw(offer, above, scale)
                        })
                        .collect();
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(heading)
                        .child(
                            div()
                                .text_size(px(BIG_PICTURE.small + 1.))
                                .text_color(hex(marelle::MUTE))
                                .child(tonight::explain()),
                        )
                        .map(|d| {
                            if cards.is_empty() {
                                d.child(bilan_face::message(tonight::nothing(), BIG_PICTURE))
                            } else {
                                d.child(div().flex().flex_col().gap(px(12.)).children(cards))
                            }
                        })
                        .when(more, |d| {
                            d.child(
                                div().flex().child(catalogue_tile::choice(
                                    OTHERS_ID,
                                    Face::Words(say("Other ideas", "D’autres idées").into()),
                                    false,
                                    FocusOverrides::new()
                                        .with(FocusDirection::Down, FocusOverrideTarget::Block),
                                    false,
                                    Handler::new(|_, cx| {
                                        tonight::others();
                                        cx.refresh_windows();
                                    }),
                                )),
                            )
                        })
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("tonight-page")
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

fn draw(offer: &Offer, above: Option<String>, scale: f32) -> AnyElement {
    let id = focus_id(offer);
    let game = offer.group.game.clone();
    let (w, h) = face::cover_size(BIG_PICTURE);
    let picture = marelle::portrait_url(&game).and_then(|url| match cover_art(&url, w, h, scale) {
        art::Art::Ready { image, .. } => Some(
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        ),
        _ => None,
    });
    let title = game.title().to_string();
    let play = Handler::new(move |_, cx| {
        crate::big_picture::layout::sidebar::launch_library_game(&game, cx);
    });
    let path = offer.path();
    let mut actions = ItemActions::default();
    actions.press.x = Some(Handler::new(move |_, cx| {
        crate::big_picture::navigate(&path, cx);
    }));
    let mut overrides = FocusOverrides::new();
    if let Some(above) = above {
        overrides.set(FocusDirection::Up, Some(FocusOverrideTarget::item(above)));
    }
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(title)
        .actions(actions)
        .navigation_overrides(overrides)
        .primary(play.clone())
        .on_click(play)
        .wrap(
            face::card(offer, picture, BIG_PICTURE, div().into_any_element())
                .id(SharedString::from(id))
                .children(focused.then(|| ring(16.))),
        )
        .into_any_element()
}
