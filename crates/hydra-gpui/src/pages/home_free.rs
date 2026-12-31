//! Dev-OS fork: the home page's "Free right now" (services/wishes.rs): what
//! the shops give away, one row of wide cards. Nothing without such a game.

use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div, px};

use super::wishlist::{Pictures, free_cards, free_row};
use crate::components::{ButtonTheme, button};
use crate::marelle;
use crate::wishes_face as face;

/// The cards of a home.
const MOST: usize = 4;

pub struct HomeFree {
    images: Pictures,
}

impl HomeFree {
    pub fn new(_: &mut Context<Self>) -> Self {
        HomeFree {
            images: Pictures::default(),
        }
    }
}

impl Render for HomeFree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards = free_cards(
            &mut self.images,
            |view: &mut Self| &mut view.images,
            MOST,
            cx,
        );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(marelle::title(face::free_title(), 24.))
                    .child(
                        button("home-wishlist", ButtonTheme::Outline)
                            .small(true)
                            .label(face::wishes_title())
                            .on_click(|_, _, cx| crate::shell::navigate("/wishlist", cx)),
                    ),
            )
            .child(free_row(cards))
    }
}
