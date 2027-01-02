//! Dev-OS fork: the captures and clips of all the PCs (`/captures`), and one
//! of them (`/captures/<id>`).

use std::time::Instant;

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, ScrollWheelEvent,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use super::home::marelle_view::{chip, tile_width};
use super::wishlist::Pictures;
use crate::bilan_face::{self, WINDOW};
use crate::captures_face as face;
use crate::clip_face;
use crate::components::scroll_area::ScrollArea;
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::services::captures::{self, Capture, Kind};
use crate::services::clip_cut;
use crate::theme::hex;

const GAP: f32 = 16.;
const TILE: f32 = 250.;
/// Drawn at once; the rest comes with "show more".
const PAGE: usize = 48;

pub struct CapturesPage {
    scroll: ScrollArea,
    images: Pictures,
    shown: usize,
    /// The one in the whole page.
    open: Option<String>,
}

impl CapturesPage {
    pub fn new(_: &mut Context<Self>) -> Self {
        CapturesPage {
            scroll: ScrollArea::new(),
            images: Pictures::default(),
            shown: PAGE,
            open: None,
        }
    }

    pub fn open(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        // back from one of them: the list is where it was
        if self.open.is_none() || id.is_some() {
            self.scroll.reset();
        }
        self.open = id.map(str::to_string);
        if id.is_none() {
            clip_cut::close();
        }
        captures::look(cx);
        cx.notify();
    }

    /// Another page is shown: hundreds of pictures would stay in memory.
    pub fn left(&mut self, cx: &mut Context<Self>) {
        self.images.let_go(cx);
        clip_cut::close();
        self.shown = PAGE;
    }

    fn grid(&mut self, all: &[Capture], cx: &mut Context<Self>) -> AnyElement {
        let width = tile_width(TILE, GAP);
        let tiles: Vec<AnyElement> = all
            .iter()
            .take(self.shown)
            .map(|one| {
                let picture = one.picture.as_deref().and_then(|url| {
                    let size = (width, (width * face::WIDE).round());
                    self.images
                        .rounded(url, size, 11., |page: &mut Self| &mut page.images, cx)
                });
                let capture = one.clone();
                face::tile(one, picture, width, WINDOW)
                    .id(SharedString::from(format!("capture-{}", one.id)))
                    .cursor_pointer()
                    .map(crate::components::focus::keyboard_button)
                    .hover(|s| s.opacity(0.92))
                    .on_click(move |_, _, cx| match capture.kind {
                        Kind::Video => captures::play(&capture, cx),
                        Kind::Image => {
                            crate::shell::navigate(format!("/captures/{}", capture.id), cx)
                        }
                    })
                    .when(face::can_cut(one), |d| d.child(cut_button(one)))
                    .into_any_element()
            })
            .collect();
        div()
            .flex()
            .flex_wrap()
            .gap(px(GAP))
            .children(tiles)
            .into_any_element()
    }

    /// The part of a clip to keep.
    fn clip(capture: &Capture, room: f32, tall: f32) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(marelle::title(capture.title.clone(), 30.))
            .child(
                div()
                    .text_size(px(15.))
                    .text_color(hex(marelle::MUTE))
                    .child(face::line(capture)),
            )
            .child(clip_face::page(
                capture,
                (room, tall - 560.),
                WINDOW,
                &mut |_, acts| super::voice::buttons(acts),
            ))
            .into_any_element()
    }

    fn one(
        &self,
        capture: &Capture,
        all: &[Capture],
        tall: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let room = crate::shell::container_width() - 9. - 56.;
        if capture.kind == Kind::Video {
            return Self::clip(capture, room, tall);
        }
        // the buttons under it stay in sight
        let width = room.min((tall - 270.).max(240.) / face::WIDE);
        let mut buttons = Vec::new();
        for (id, words, forward) in [
            ("capture-before", say("Newer", "Plus récente"), false),
            ("capture-after", say("Older", "Plus ancienne"), true),
        ] {
            let Some(next) = face::beside(all, &capture.id, forward) else {
                continue;
            };
            buttons.push(
                button(id, ButtonTheme::Outline)
                    .label(words)
                    .on_click(cx.listener(move |page: &mut Self, _, _, cx| {
                        page.open = Some(next.clone());
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        if capture.remote.is_some() {
            let gone = capture.clone();
            buttons.push(
                button("capture-remove", ButtonTheme::Outline)
                    .label(say("Remove from the server", "Retirer du serveur"))
                    .on_click(move |_, _, cx| captures::remove_from_server(&gone, cx))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(marelle::title(capture.title.clone(), 30.))
            .child(
                div()
                    .text_size(px(15.))
                    .text_color(hex(marelle::MUTE))
                    .child(face::line(capture)),
            )
            .child(face::whole(capture, (width, (width * face::WIDE).round())))
            .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
            .into_any_element()
    }
}

/// On a clip's tile: the tile itself plays it.
fn cut_button(capture: &Capture) -> AnyElement {
    let to = format!("/captures/{}", capture.id);
    div()
        .absolute()
        .top(px(8.))
        .right(px(8.))
        .child(
            button(
                SharedString::from(format!("cut-{}", capture.id)),
                ButtonTheme::Dark,
            )
            .label(face::cut_word())
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                crate::shell::navigate(to.clone(), cx)
            }),
        )
        .into_any_element()
}

impl Render for CapturesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let all = captures::shown();
        let open = self
            .open
            .as_ref()
            .and_then(|id| all.iter().find(|one| one.id == *id).cloned());
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .gap(px(18.));
        let column = if let Some(capture) = open {
            column.child(self.one(&capture, &all, f32::from(window.viewport_size().height), cx))
        } else {
            let on = captures::gathers();
            let header = div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(marelle::title(face::title(), 36.)),
                )
                .when(captures::possible(), |d| {
                    d.child(
                        chip("captures-gather", face::gather_label(on).into(), on)
                            .on_click(move |_, _, cx| captures::set_gathers(!on, cx)),
                    )
                });
            let list = if all.is_empty() {
                let words = if captures::looking() {
                    say("One moment…", "Un instant…")
                } else {
                    face::nothing()
                };
                bilan_face::message(words, WINDOW)
            } else {
                self.grid(&all, cx)
            };
            column
                .child(header)
                .child(
                    div()
                        .text_size(px(15.))
                        .line_height(px(21.))
                        .text_color(hex(marelle::MUTE))
                        .child(face::explain(captures::possible(), on)),
                )
                .child(list)
                .when(all.len() > self.shown, |d| {
                    d.child(
                        div().flex().justify_center().child(
                            button("captures-more", ButtonTheme::Outline)
                                .label(say("Show more", "Afficher la suite"))
                                .on_click(cx.listener(|page: &mut Self, _, _, cx| {
                                    page.shown += PAGE;
                                    cx.notify();
                                })),
                        ),
                    )
                })
        };
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("captures-page")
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
