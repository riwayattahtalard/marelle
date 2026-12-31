//! Dev-OS fork: the search of everything in Big Picture (`/find`), from the
//! View button (services/find.rs).

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hydra_bp_nav::input_mode::InputMode;
use hydra_bp_nav::layout::FIND_PAGE_REGION_ID;
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};

use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::input::{Input, InputState};
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::BIG_PICTURE;
use crate::find_face as face;
use crate::marelle;
use crate::services::find;

const SCROLL_ID: &str = "find-page-scroll";
pub const FIELD_ID: &str = "find-field";

/// A row by its place, not by what it shows: the navigation keeps the order
/// in which it first saw the ids, and typing changes the order of the answers.
fn row_id(place: usize) -> String {
    format!("find-row-{place}")
}

pub struct FindPage {
    input: InputState,
    scroll: ScrollHandle,
    asked: String,
    typing: bool,
}

impl FindPage {
    pub fn new(cx: &mut App) -> Self {
        Self {
            input: InputState::new_in(cx),
            scroll: ScrollHandle::new(),
            asked: String::new(),
            typing: false,
        }
    }

    /// The next visit starts afresh.
    pub fn left(&mut self, cx: &mut App) {
        self.typing = false;
        if !self.input.value(cx).is_empty() {
            self.input.set_value("", cx);
        }
    }

    pub fn render(&mut self, window: &mut Window, cx: &mut App) -> AnyElement {
        let query = self.input.value(cx);
        if query != self.asked {
            self.asked = query.clone();
            self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        }
        let results = find::find(&query, true);
        // B closed the keyboard, which leaves nothing chosen: on the first
        // answer at once
        let typing = self.input.focus.is_focused(window);
        if std::mem::replace(&mut self.typing, typing)
            && !typing
            && nav::input_mode() == InputMode::Gamepad
            && !results.is_empty()
        {
            window.defer(cx, move |window, _| {
                nav::request_focus_when_available(&row_id(0), window);
            });
        }
        let input = &self.input;
        Group::vertical(FIND_PAGE_REGION_ID)
            .scope(|| {
                let content = nav::elements::in_scroll(SCROLL_ID, || {
                    let mut down = FocusOverrides::new();
                    if !results.is_empty() {
                        down.set(
                            FocusDirection::Down,
                            Some(FocusOverrideTarget::item(row_id(0))),
                        );
                    }
                    let field = Input {
                        state: input,
                        focus_id: FIELD_ID,
                        placeholder: find::placeholder().into(),
                        icon_left: Some("magnifying-glass"),
                        navigation_overrides: Some(down),
                        collapsed: false,
                    }
                    .render(window);
                    let rows: Vec<AnyElement> = results
                        .iter()
                        .enumerate()
                        .map(|(i, found)| {
                            let id = row_id(i);
                            let path = found.path.clone();
                            let open = Handler::new(move |_, cx| {
                                crate::big_picture::open_page(&path, cx);
                            });
                            let mut overrides = FocusOverrides::new();
                            if i == 0 {
                                overrides.set(
                                    FocusDirection::Up,
                                    Some(FocusOverrideTarget::item(FIELD_ID)),
                                );
                            }
                            let focused = nav::is_focus_visible(&id);
                            FocusItem::new(id.clone())
                                .label(found.title.to_string())
                                .navigation_overrides(overrides)
                                .primary(open.clone())
                                .on_click(open)
                                .wrap(
                                    face::row(found, focused, BIG_PICTURE)
                                        .id(SharedString::from(id))
                                        .children(focused.then(|| ring(12.))),
                                )
                                .into_any_element()
                        })
                        .collect();
                    div()
                        .w_full()
                        .max_w(px(1000.))
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(marelle::title(find::name(), 36.))
                        .child(field)
                        .child(div().flex().flex_col().gap(px(8.)).children(rows))
                });
                div()
                    .relative()
                    .size_full()
                    .child(nav::elements::scroll_probe(SCROLL_ID, &self.scroll))
                    .child(
                        div()
                            .id("find-page")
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
