//! Dev-OS fork: several games changed at once in Big Picture (`/organize`),
//! from the library: A ticks a game, Y goes to what can be changed.

use gpui::{
    AnyElement, App, ImageSource, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px,
};
use hydra_bp_nav::layout::ORGANIZE_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use hydra_core::library::Presentation;

use super::library::art;
use super::voice::buttons;
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::vertical_game_card::cover_art;
use crate::big_picture::nav::{
    self, Handler, ItemActions,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::marelle::{self, say};
use crate::organize_face as face;
use crate::services::many_games;
use crate::theme::hex;
use crate::voice_face::Act;

const SCROLL_ID: &str = "organize-page-scroll";
const GAP: f32 = 18.;
const TILE: f32 = 165.;
/// Lines drawn at once; the rest comes with "show more".
const LINES: usize = 12;
const FIRST_ACTION: &str = "organize-status-todo";

pub struct OrganizePage {
    scroll: ScrollHandle,
    lines: std::rc::Rc<std::cell::Cell<usize>>,
}

impl OrganizePage {
    pub fn new() -> Self {
        Self {
            scroll: ScrollHandle::new(),
            lines: std::rc::Rc::new(std::cell::Cell::new(LINES)),
        }
    }

    /// The page was left.
    pub fn left(&mut self) {
        self.lines.set(LINES);
        many_games::left();
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let games = many_games::listed();
        let picked = many_games::picked();
        let scale = window.scale_factor();
        let room = f32::from(window.viewport_size().width) - 2. * theme::spacing(16.);
        let (columns, width) = marelle::tiles(room, TILE, GAP);
        let most = self.lines.get();
        Group::vertical(ORGANIZE_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let mut filters = face::filters();
                    filters.push(face::pick_all());
                    let filters = buttons("organize-filters", filters);
                    let actions = face::actions(BIG_PICTURE, &mut |id, acts| buttons(id, acts), cx);
                    let lines: Vec<AnyElement> = games
                        .chunks(columns.max(1))
                        .take(most)
                        .enumerate()
                        .map(|(i, line)| {
                            Group::horizontal(format!("organize-line-{i}"))
                                .scope(|| {
                                    let last = line.len() - 1;
                                    let tiles: Vec<AnyElement> = line
                                        .iter()
                                        .enumerate()
                                        .map(|(n, group)| {
                                            let on = picked.contains(&many_games::key(group));
                                            draw(group, on, n == last, width, scale)
                                        })
                                        .collect();
                                    div().flex().gap(px(GAP)).children(tiles).into_any_element()
                                })
                                .into_any_element()
                        })
                        .collect();
                    let empty = lines
                        .is_empty()
                        .then(|| bilan_face::message(face::nothing(), BIG_PICTURE));
                    let more = (games.len() > most * columns.max(1)).then(|| {
                        let lines = self.lines.clone();
                        let act = Act::new(
                            "organize-more",
                            say("Show more", "Afficher la suite"),
                            false,
                            move |cx| {
                                lines.set(lines.get() + LINES);
                                cx.refresh_windows();
                            },
                        );
                        buttons("organize-rest", vec![act])
                    });
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(20.))
                        .child(marelle::title(face::title(), 36.))
                        .child(
                            div()
                                .text_size(px(BIG_PICTURE.small + 1.))
                                .text_color(hex(marelle::MUTE))
                                .child(face::explain()),
                        )
                        .child(
                            div()
                                .p(px(22.))
                                .rounded(px(18.))
                                .bg(hex(marelle::SINK))
                                .child(actions),
                        )
                        .child(filters)
                        .children(empty)
                        .children(lines)
                        .children(more)
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("organize-page")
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

fn draw(group: &Presentation, picked: bool, last: bool, width: f32, scale: f32) -> AnyElement {
    let key = many_games::key(group);
    let id = format!("organize-{key}");
    let (w, h) = (width, (width * face::TALL).round());
    let picture =
        marelle::portrait_url(&group.game).and_then(|url| match cover_art(&url, w, h, scale) {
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
    let toggle = Handler::new(move |_, cx| many_games::toggle(&key, cx));
    let mut actions = ItemActions::default();
    actions.press.y = Some(Handler::new(|window, _| {
        if !many_games::picked().is_empty() {
            nav::set_focus(FIRST_ACTION, window);
        }
    }));
    let mut overrides = FocusOverrides::new();
    if last {
        overrides.set(FocusDirection::Right, Some(FocusOverrideTarget::Block));
    }
    let focused = nav::is_focus_visible(&id);
    FocusItem::new(id.clone())
        .label(group.game.title().to_string())
        .navigation_overrides(overrides)
        .actions(actions)
        .primary(toggle.clone())
        .on_click(toggle)
        .wrap(
            face::tile(group, picture, picked, width, BIG_PICTURE)
                .id(SharedString::from(id))
                .children(focused.then(|| ring(12.))),
        )
        .into_any_element()
}
