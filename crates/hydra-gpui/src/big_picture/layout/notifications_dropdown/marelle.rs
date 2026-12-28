//! Dev-OS fork: Marelle's notifications: a panel of the whole height at the
//! right of the window, one card per notification.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use super::view::Panel;
use crate::big_picture::components::modal::title_shadow;
use crate::big_picture::components::tv_dialog::Sizes;
use crate::big_picture::components::{css, exact, filter_panel, icon};
use crate::big_picture::nav::{self, Handler};
use crate::big_picture::theme;
use crate::marelle;
use crate::theme::hex;

const WIDTH: f32 = 460.;
/// The room left beside the panel in a narrow window.
const MARGIN: f32 = 48.;
const PICTURE: f32 = 36.;
pub const PICTURE_RADIUS: f32 = 6.;
/// An icon in a picture's place, as a share of it.
pub const ICON_SHARE: f32 = 2. / 3.;
const RADIUS: f32 = 14.;
const SIDE: f32 = 24.;
const TEXT: u32 = 0xcecece;
const TEXT_SECONDARY: u32 = 0x838383;
const UNREAD: u32 = 0xe11d48;
/// The group of a row, for its date under the pointer.
const ROW_GROUP: &str = "notification-row";

pub fn panel(window: &Window) -> Panel {
    let viewport = f32::from(window.viewport_size().width);
    Panel {
        sizes: Sizes::of(window),
        width: WIDTH.min(viewport - MARGIN),
        picture: PICTURE,
    }
}

/// The panel in the window: its left, top and height.
pub fn place(width: f32, window: &Window) -> (f32, f32, f32) {
    let viewport = window.viewport_size();
    let left = f32::from(viewport.width) - width;
    (left, 0., f32::from(viewport.height))
}

/// A row's card, the ring around the focused one.
pub fn row_box(id: &str, click: bool) -> gpui::Stateful<gpui::Div> {
    let focused = nav::is_focus_visible(id);
    div()
        .id(SharedString::from(id.to_string()))
        .group(ROW_GROUP)
        .relative()
        .w_full()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(16.))
        .px(px(16.))
        .py(px(12.))
        .rounded(px(RADIUS))
        .text_color(hex(TEXT))
        .bg(hex(if focused {
            marelle::RAISED
        } else {
            marelle::PANEL
        }))
        .transitions(|t| t.bg(css(200, crate::theme::ease)))
        .when(focused, |d| d.child(filter_panel::ring(RADIUS)))
        .when(nav::pointer_events() && click, |d| {
            d.cursor_pointer().hover(|s| s.bg(hex(marelle::RAISED)))
        })
}

/// What stands in a picture's place: an icon in a dome.
pub fn picture_box() -> gpui::Div {
    let el = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(PICTURE))
        .bg(hex(marelle::RAISED));
    marelle::dome(el, PICTURE, 8.)
}

/// What says a card is unread, on its picture's corner.
pub fn unread_dot() -> gpui::Div {
    div()
        .absolute()
        .top(px(-4.))
        .right(px(-4.))
        .size(px(12.))
        .rounded_full()
        .bg(hex(UNREAD))
}

/// The two lines of a card, cut at their end.
pub fn lines(title: String, description: String) -> gpui::Div {
    let line = |text: String, color: u32| div().truncate().text_color(hex(color)).child(text);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .font_weight(FontWeight::BOLD)
        .child(line(title, TEXT))
        .when(!description.is_empty(), |d| {
            d.child(line(description, TEXT_SECONDARY))
        })
}

/// When it came: only on the card under the focus or the pointer.
pub fn date(text: String, focused: bool) -> gpui::Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(px(14.))
        .line_height(theme::normal_line_height(14.))
        .text_color(hex(TEXT_SECONDARY))
        .opacity(if focused { 1. } else { 0. })
        .group_hover(ROW_GROUP, |s| s.opacity(1.))
        .child(text)
}

/// The title, the unread count and the cross; the actions under them.
pub fn header(
    unread: u32,
    buttons: impl IntoIterator<Item = AnyElement>,
    close: Handler,
) -> AnyElement {
    let title = div()
        .flex()
        .items_center()
        .min_w_0()
        .gap(px(12.))
        .text_color(hex(TEXT))
        .text_size(px(28.))
        .line_height(px(34.))
        .font_family(marelle::title_font())
        .font_weight(FontWeight::BOLD)
        .text_shadow(title_shadow())
        .child(exact("Notifications"))
        .when(unread > 0, |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .bg(hex(marelle::CITRON))
                    .text_color(hex(marelle::ON_ACCENT))
                    .text_size(px(12.))
                    .line_height(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(unread.to_string()),
            )
        });
    let cross = div()
        .id("sidebar-notifications-dropdown-close")
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.))
        .opacity(0.5)
        .transitions(|t| t.opacity(css(200, crate::theme::ease)))
        .child(icon("x", 28., hex(TEXT_SECONDARY)))
        .when(nav::pointer_events(), |d| {
            d.cursor_pointer()
                .hover(|s| s.opacity(1.))
                .on_click(move |_, window, cx| (close.0)(window, cx))
        });
    div()
        .flex()
        .flex_none()
        .flex_col()
        .gap(px(16.))
        .px(px(SIDE))
        .pt(px(SIDE))
        .pb(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(title)
                .child(cross),
        )
        .child(div().flex().flex_wrap().gap(px(8.)).children(buttons))
        .into_any_element()
}

/// The cards under each other.
pub fn list() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .px(px(SIDE))
        .pt(px(8.))
        .pb(px(SIDE))
        .gap(px(10.))
}

/// No notification: a line, and the button that closes the panel.
pub fn empty(close: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(24.))
        .px(px(16.))
        .py(px(48.))
        .child(
            div()
                .text_color(hex(TEXT_SECONDARY))
                .text_size(px(18.))
                .line_height(theme::normal_line_height(18.))
                .text_center()
                .child(exact("No notifications")),
        )
        .child(close)
        .into_any_element()
}
