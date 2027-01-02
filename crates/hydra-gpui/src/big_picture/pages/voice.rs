//! Dev-OS fork: talking with friends in Big Picture (`/voice`).

use std::sync::Arc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderImage, ScrollHandle,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_bp_nav::FocusOverrides;
use hydra_bp_nav::layout::VOICE_PAGE_REGION_ID;
use hydra_core::chat::UserFriend;

use super::library::art;
use crate::big_picture::components::catalogue_tile::{self, Face};
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{self, Handler, elements::Group};
use crate::big_picture::theme;
use crate::bilan_face::BIG_PICTURE;
use crate::marelle;
use crate::services::voice;
use crate::theme::hex;
use crate::voice_face::{self as face, Act};

const SCROLL_ID: &str = "voice-page-scroll";

pub struct VoicePage {
    scroll: ScrollHandle,
    looked: bool,
}

struct Host {
    scale: f32,
}

/// A line of buttons, often on a panel; `name` is its group's.
pub fn buttons(name: &str, acts: Vec<Act>) -> AnyElement {
    buttons_to(name, acts, |_| FocusOverrides::new())
}

/// [`buttons`], with where the pad goes from some of them.
pub fn buttons_to(
    name: &str,
    acts: Vec<Act>,
    to: impl Fn(&str) -> FocusOverrides + 'static,
) -> AnyElement {
    Group::horizontal(name.to_string())
        .scope(move || {
            let buttons: Vec<AnyElement> = acts
                .into_iter()
                .map(|act| {
                    catalogue_tile::choice_on(
                        hex(marelle::RAISED),
                        &act.id,
                        Face::Words(act.words),
                        act.on,
                        to(&act.id),
                        false,
                        Handler::new(move |_, cx| (act.run)(cx)),
                    )
                })
                .collect();
            div()
                .flex()
                .flex_wrap()
                .gap(px(10.))
                .children(buttons)
                .into_any_element()
        })
        .into_any_element()
}

impl face::Host for Host {
    fn picture(&mut self, url: &str, size: f32) -> Option<Arc<RenderImage>> {
        match cover_art(url, size, size, self.scale) {
            art::Art::Ready { image, .. } => Some(image),
            _ => None,
        }
    }

    fn acts(&mut self, name: &str, acts: Vec<Act>) -> AnyElement {
        buttons(&format!("voice-acts-{name}"), acts)
    }

    fn message(&self, friend: &UserFriend) -> Vec<Act> {
        face::ready_messages(friend)
    }
}

impl VoicePage {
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

    pub fn render(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        if !self.looked {
            self.looked = true;
            voice::look(cx);
        }
        let mut host = Host {
            scale: window.scale_factor(),
        };
        Group::vertical(VOICE_PAGE_REGION_ID)
            .scope(|| {
                let content =
                    nav::elements::in_scroll(SCROLL_ID, || face::page(&mut host, BIG_PICTURE));
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("voice-page")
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
