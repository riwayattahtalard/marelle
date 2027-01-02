//! Dev-OS fork: the captures and clips of all the PCs in Big Picture
//! (`/captures`), and one of them (`/captures/<id>`): A opens a capture or
//! plays a clip, X chooses the part of it to keep, Y twice takes it off the
//! server.

use gpui::{
    AnyElement, App, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use hydra_bp_nav::layout::{CAPTURE_PAGE_REGION_ID, CAPTURES_PAGE_REGION_ID};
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
use crate::captures_face as face;
use crate::clip_face;
use crate::marelle::{self, say};
use crate::services::captures::{self, Capture, Kind};
use crate::services::clip_cut;
use crate::theme::hex;

const SCROLL_ID: &str = "captures-page-scroll";
const CLIP_SCROLL_ID: &str = "clip-page-scroll";
const GAP: f32 = 18.;
const TILE: f32 = 330.;
/// The newest; the window mode shows them all.
const MOST: usize = 120;

pub struct CapturesPage {
    scroll: ScrollHandle,
    clip_scroll: ScrollHandle,
    looked: bool,
    /// The one last seen whole: going back lands on it.
    last: Option<String>,
}

fn focus_id(capture: &Capture) -> String {
    format!("capture-{}", capture.id)
}

impl CapturesPage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            clip_scroll: ScrollHandle::new(),
            looked: false,
            last: None,
        }
    }

    /// The pages were left: the next visit looks again.
    pub fn left(&mut self) {
        self.looked = false;
        self.last = None;
        clip_cut::close();
    }

    pub fn restored_focus(&self) -> Option<&str> {
        self.last.as_deref()
    }

    pub fn render(&mut self, open: Option<&str>, window: &mut Window, cx: &mut App) -> AnyElement {
        if !self.looked {
            self.looked = true;
            captures::look(cx);
        }
        let all = captures::shown();
        if let Some(id) = open {
            self.last = Some(format!("capture-{id}"));
            return match all.iter().find(|one| one.id == id) {
                Some(one) if one.kind == Kind::Video => clip(one, &self.clip_scroll, window),
                _ => one(id, &all, window),
            };
        }
        clip_cut::close();
        let scale = window.scale_factor();
        let room = f32::from(window.viewport_size().width) - 2. * theme::spacing(16.);
        let (columns, width) = marelle::tiles(room, TILE, GAP);
        let shown = &all[..all.len().min(MOST)];
        Group::vertical(CAPTURES_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let on = captures::gathers();
                    let mut below = FocusOverrides::new();
                    if let Some(first) = shown.first() {
                        below.set(
                            FocusDirection::Down,
                            Some(FocusOverrideTarget::item(focus_id(first))),
                        );
                    }
                    let heading = Group::horizontal("captures-choices").scope(|| {
                        let choices = captures::possible()
                            .then(|| {
                                catalogue_tile::choice(
                                    "captures-gather",
                                    Face::Words(face::gather_label(on).into()),
                                    on,
                                    below,
                                    false,
                                    Handler::new(move |_, cx| captures::set_gathers(!on, cx)),
                                )
                            })
                            .into_iter()
                            .collect();
                        catalogue_tile::heading(face::title(), choices).into_any_element()
                    });
                    let lines: Vec<AnyElement> = shown
                        .chunks(columns.max(1))
                        .enumerate()
                        .map(|(i, line)| {
                            Group::horizontal(format!("captures-line-{i}"))
                                .scope(|| {
                                    let last = line.len() - 1;
                                    let tiles: Vec<AnyElement> = line
                                        .iter()
                                        .enumerate()
                                        .map(|(n, one)| draw(one, n == last, width, scale))
                                        .collect();
                                    div().flex().gap(px(GAP)).children(tiles).into_any_element()
                                })
                                .into_any_element()
                        })
                        .collect();
                    let empty = lines.is_empty().then(|| {
                        let words = if captures::looking() {
                            say("One moment…", "Un instant…")
                        } else {
                            face::nothing()
                        };
                        bilan_face::message(words, BIG_PICTURE)
                    });
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(20.))
                        .child(heading)
                        .child(
                            div()
                                .text_size(px(BIG_PICTURE.small + 1.))
                                .text_color(hex(marelle::MUTE))
                                .child(face::explain(captures::possible(), on)),
                        )
                        .children(empty)
                        .children(lines)
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("captures-page")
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

fn draw(capture: &Capture, last: bool, width: f32, scale: f32) -> AnyElement {
    let id = focus_id(capture);
    let (w, h) = (width, (width * face::WIDE).round());
    let picture = capture
        .picture
        .as_deref()
        .and_then(|url| match cover_art(url, w, h, scale) {
            art::Art::Ready { image, .. } => Some(
                img(ImageSource::Render(image))
                    .w(px(w))
                    .h(px(h))
                    .object_fit(ObjectFit::Fill)
                    .rounded(px(12.))
                    .into_any_element(),
            ),
            _ => None,
        });
    let (seen, gone) = (capture.clone(), capture.clone());
    let open = Handler::new(move |_, cx| match seen.kind {
        Kind::Video => captures::play(&seen, cx),
        Kind::Image => {
            crate::big_picture::navigate(&format!("/captures/{}", seen.id), cx);
        }
    });
    let mut actions = ItemActions::default();
    actions.press.y = Some(Handler::new(move |_, cx| captures::ask_remove(&gone, cx)));
    if face::can_cut(capture) {
        let to = format!("/captures/{}", capture.id);
        actions.press.x = Some(Handler::new(move |_, cx| {
            crate::big_picture::navigate(&to, cx);
        }));
    }
    let mut overrides = FocusOverrides::new();
    if last {
        overrides.set(FocusDirection::Right, Some(FocusOverrideTarget::Block));
    }
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(capture.title.clone())
        .navigation_overrides(overrides)
        .actions(actions)
        .primary(open.clone())
        .on_click(open)
        .wrap(
            face::tile(capture, picture, width, BIG_PICTURE)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(12.))),
        )
        .into_any_element()
}

/// The start, the end and what is done with the clip stand side by side,
/// though they are lines of their own.
fn beside(id: &str) -> FocusOverrides {
    let now = clip_cut::open_now();
    let marks = now.as_ref().is_some_and(|now| !now.marks().is_empty());
    let last = if now.is_some_and(|now| now.can_save() || now.saving) {
        "clip-save"
    } else {
        "clip-play"
    };
    let mut to = FocusOverrides::new();
    let mut go = |direction, item: &str| {
        to.set(direction, Some(FocusOverrideTarget::item(item)));
    };
    match id {
        "clip-start-5" => go(FocusDirection::Right, "clip-end--5"),
        "clip-end--5" => go(FocusDirection::Left, "clip-start-5"),
        "clip-end-5" => go(FocusDirection::Right, last),
        _ if id == last => go(FocusDirection::Left, "clip-end-5"),
        _ => {}
    }
    if id.starts_with("clip-start-") {
        to.set(FocusDirection::Down, Some(FocusOverrideTarget::Block));
    } else if !id.starts_with("clip-mark-") && marks {
        to.set(
            FocusDirection::Up,
            Some(FocusOverrideTarget::item("clip-mark-0")),
        );
    }
    to
}

/// The part of a clip to keep; B goes back to the others.
fn clip(capture: &Capture, scroll: &ScrollHandle, window: &mut Window) -> AnyElement {
    let size = window.viewport_size();
    let width = f32::from(size.width) - 2. * theme::spacing(16.);
    let tall = f32::from(size.height) - theme::BOTTOM_BAR_HEIGHT - 510.;
    Group::vertical(CAPTURE_PAGE_REGION_ID)
        .scope(|| {
            let content = nav::elements::in_scroll(CLIP_SCROLL_ID, || {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(catalogue_tile::heading(capture.title.clone(), Vec::new()))
                    .child(
                        div()
                            .text_size(px(BIG_PICTURE.small + 1.))
                            .text_color(hex(marelle::MUTE))
                            .child(face::line(capture)),
                    )
                    .child(clip_face::page(
                        capture,
                        (width, tall),
                        BIG_PICTURE,
                        &mut |name, acts| {
                            super::voice::buttons_to(&format!("clip-{name}"), acts, beside)
                        },
                    ))
            });
            div()
                .relative()
                .size_full()
                .child(nav::elements::scroll_probe(CLIP_SCROLL_ID, scroll))
                .child(
                    div()
                        .id("clip-page")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(scroll)
                        .px(px(theme::spacing(16.)))
                        .pt(px(16.))
                        .pb(px(44.))
                        .child(content),
                )
                .into_any_element()
        })
        .into_any_element()
}

/// One capture; B goes back to the others.
fn one(id: &str, all: &[Capture], window: &mut Window) -> AnyElement {
    let capture = all.iter().find(|one| one.id == id).cloned();
    let size = window.viewport_size();
    let width = f32::from(size.width) - 2. * theme::spacing(16.);
    let height = f32::from(size.height) - theme::BOTTOM_BAR_HEIGHT - 215.;
    Group::vertical(CAPTURE_PAGE_REGION_ID)
        .scope(|| {
            let page = div()
                .size_full()
                .px(px(theme::spacing(16.)))
                .pt(px(16.))
                .flex()
                .flex_col()
                .gap(px(16.));
            let Some(capture) = capture else {
                return page
                    .child(bilan_face::message(face::nothing(), BIG_PICTURE))
                    .into_any_element();
            };
            let heading = Group::horizontal("capture-choices").scope(|| {
                let mut choices = Vec::new();
                for (name, words, forward) in [
                    ("capture-before", say("Newer", "Plus récente"), false),
                    ("capture-after", say("Older", "Plus ancienne"), true),
                ] {
                    let next = face::beside(all, id, forward);
                    choices.push(catalogue_tile::choice(
                        name,
                        Face::Words(words.into()),
                        false,
                        FocusOverrides::new(),
                        false,
                        Handler::new(move |_, cx| {
                            if let Some(next) = &next {
                                crate::big_picture::replace_page(&format!("/captures/{next}"), cx);
                            }
                        }),
                    ));
                }
                catalogue_tile::heading(capture.title.clone(), choices).into_any_element()
            });
            page.child(heading)
                .child(
                    div()
                        .text_size(px(BIG_PICTURE.small + 1.))
                        .text_color(hex(marelle::MUTE))
                        .child(face::line(&capture)),
                )
                .child(face::whole(&capture, (width, height)))
                .into_any_element()
        })
        .into_any_element()
}
