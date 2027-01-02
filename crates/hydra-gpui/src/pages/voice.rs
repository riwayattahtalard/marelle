//! Dev-OS fork: talking with friends (`/voice`), from the rail.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    RenderImage, ScrollWheelEvent, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};
use hydra_core::chat::UserFriend;

use super::home::marelle_view::chip;
use crate::bilan_face::WINDOW;
use crate::components::scroll_area::ScrollArea;
use crate::marelle;
use crate::services::voice;
use crate::theme::hex;
use crate::voice_face::{self as face, Act};

type Images = HashMap<String, Option<Arc<RenderImage>>>;

pub struct VoicePage {
    scroll: ScrollArea,
    images: Images,
}

impl VoicePage {
    pub fn new(_: &mut Context<Self>) -> Self {
        VoicePage {
            scroll: ScrollArea::new(),
            images: HashMap::new(),
        }
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.scroll.reset();
        voice::look(cx);
        cx.notify();
    }
}

struct Host<'a> {
    images: &'a mut Images,
    page: Entity<VoicePage>,
}

/// A line of buttons.
pub fn buttons(acts: Vec<Act>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(acts.into_iter().map(|act| {
            chip(gpui::ElementId::Name(act.id.into()), act.words, act.on)
                // most of these lines are on a panel, a chip's own colour
                .when(!act.on, |d| d.bg(hex(marelle::RAISED)))
                .on_click(move |_, _, cx| (act.run)(cx))
        }))
        .into_any_element()
}

impl face::Host for Host<'_> {
    fn picture(&mut self, url: &str, size: f32) -> Option<Arc<RenderImage>> {
        if let Some(image) = self.images.get(url) {
            return image.clone();
        }
        self.images.insert(url.to_string(), None);
        let (page, key) = (self.page.downgrade(), url.to_string());
        let device = (size * 2. * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url.to_string(), device, move |image, cx| {
            let _ = page.update(cx, |page, cx| {
                page.images.insert(key, Some(image));
                cx.notify();
            });
        });
        None
    }

    fn acts(&mut self, _: &str, acts: Vec<Act>) -> AnyElement {
        buttons(acts)
    }

    fn message(&self, friend: &UserFriend) -> Vec<Act> {
        vec![face::open_chat(friend)]
    }
}

impl Render for VoicePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut host = Host {
            images: &mut self.images,
            page: cx.entity(),
        };
        let column = face::page(&mut host, WINDOW)
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.));
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("voice-page")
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
