//! Dev-OS fork: the search of everything (`/find`, Ctrl+K): Up and Down
//! choose, Enter opens (services/find.rs).

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Entity, Focusable, InteractiveElement, IntoElement, ParentElement,
    Render, ScrollWheelEvent, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_elements::editable_text::{EditableTextState, TextChanged, actions::Enter};

use crate::bilan_face::WINDOW;
use crate::components::scroll_area::ScrollArea;
use crate::components::text_field::{FieldTheme, text_field, text_state};
use crate::find_face as face;
use crate::marelle;
use crate::services::find::{self, Found};

gpui::actions!(find_page, [OpenFind, FindUp, FindDown]);

pub fn key_bindings() -> Vec<gpui::KeyBinding> {
    let field = Some("FindPage > EditableText");
    vec![
        gpui::KeyBinding::new("ctrl-k", OpenFind, None),
        gpui::KeyBinding::new("up", FindUp, field),
        gpui::KeyBinding::new("down", FindDown, field),
    ]
}

/// Ctrl+K, in the window in front.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &OpenFind, cx| {
        if !crate::big_picture::open_page("/find", cx) {
            crate::shell::navigate("/find", cx);
        }
    });
}

pub struct FindPage {
    scroll: ScrollArea,
    field: Entity<EditableTextState>,
    chosen: usize,
    _typed: gpui::Subscription,
}

impl FindPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let field = text_state(cx);
        let typed = cx.subscribe(&field, |page: &mut Self, _, _: &TextChanged, cx| {
            page.chosen = 0;
            page.scroll.reset();
            cx.notify();
        });
        FindPage {
            scroll: ScrollArea::new(),
            field,
            chosen: 0,
            _typed: typed,
        }
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll.reset();
        self.chosen = 0;
        self.field.update(cx, |text, cx| text.emplace("", cx));
        let focus = self.field.read(cx).focus_handle(cx);
        focus.focus(window, cx);
        cx.notify();
    }

    fn results(&self, cx: &App) -> Vec<Found> {
        find::find(self.field.read(cx).as_str(), false)
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.results(cx).len().saturating_sub(1);
        self.chosen = self.chosen.saturating_add_signed(by).min(last);
        cx.notify();
    }
}

impl Render for FindPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = self
            .results(cx)
            .iter()
            .enumerate()
            .map(|(i, found)| {
                let path = found.path.clone();
                face::row(found, i == self.chosen, WINDOW)
                    .id(SharedString::from(format!("find-{}", found.id)))
                    .cursor_pointer()
                    .hover(|s| s.bg(crate::theme::hex(marelle::RAISED)))
                    .on_click(move |_, _, cx| crate::shell::navigate(&path, cx))
                    .into_any_element()
            })
            .collect();
        let field = div()
            .key_context("FindPage")
            .on_action(cx.listener(|page, _: &FindUp, _, cx| page.step(-1, cx)))
            .on_action(cx.listener(|page, _: &FindDown, _, cx| page.step(1, cx)))
            .on_action(cx.listener(|page, _: &Enter, _, cx| {
                if let Some(found) = page.results(cx).get(page.chosen) {
                    crate::shell::navigate(&found.path, cx);
                }
            }))
            .child(text_field(
                "find-field",
                &self.field,
                find::placeholder(),
                FieldTheme::Primary,
            ));
        let column = div()
            .w_full()
            .px(px(28.))
            .pt(px(14.))
            .pb(px(28.))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(860.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(marelle::title(find::name(), 36.))
                    .child(field)
                    .child(div().flex().flex_col().gap(px(6.)).children(rows)),
            );
        let body = self.scroll.render(Instant::now(), window, column);
        div()
            .id("find-page")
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
