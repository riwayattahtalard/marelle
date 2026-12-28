//! Dev-OS fork: Marelle's power menu: its box, its rows, and the question of
//! a system action.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};

use super::PowerRow;
use crate::big_picture::components::modal::ModalStyle;
use crate::big_picture::components::tv_dialog::spinner;
use crate::big_picture::components::{css, exact, icon, outline_around_border};
use crate::big_picture::nav;
use crate::big_picture::theme;

pub const ROW_GAP: f32 = 4.;
const ICON: f32 = 22.;

pub fn style(window: &Window) -> ModalStyle {
    let viewport_w = f32::from(window.viewport_size().width);
    ModalStyle {
        width: 420f32.min(viewport_w - theme::spacing(8.)),
        background: theme::surface(),
        border: theme::secondary_border(),
        radius: 16.,
        header_padding: (24., 24., 16., 24.),
        title_size: 22.,
        title_opacity: 1.,
        description_size: 13.,
        description_line_height: Some(13. * 1.5),
        content_padding: (4., 16., 16., 16.),
        divider: false,
        backdrop_blur: Some(12.),
        ..ModalStyle::default()
    }
}

/// One option row.
pub fn row(option: &PowerRow, window: &mut Window) -> gpui::Stateful<gpui::Div> {
    let focus_visible = nav::is_focus_visible(option.id);
    let icon_color = if option.danger {
        theme::error()
    } else {
        theme::text()
    };
    let glyph: AnyElement = if option.busy {
        spinner(ICON, icon_color, window).into_any_element()
    } else {
        icon(option.icon, ICON, icon_color).into_any_element()
    };
    div()
        .id(SharedString::from(option.id))
        .relative()
        .flex()
        .items_center()
        .w_full()
        .min_h(px(60.))
        .py(px(8.))
        .px(px(12.))
        .gap(px(12.))
        .border_1()
        .border_color(theme::black(0.))
        .rounded(px(12.))
        .text_color(theme::text())
        .transitions(|t| t.bg(css(150, crate::theme::ease)))
        .when(nav::pointer_events(), |d| {
            d.cursor_pointer().hover(|s| s.bg(theme::secondary_hover()))
        })
        .child(
            // the icon's tile: the text colour at 6%
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(36.))
                .rounded(px(12.))
                .bg(theme::with_alpha(icon_color, 0.06))
                .child(glyph),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(16.))
                        .line_height(theme::normal_line_height(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(exact(option.label)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(12. * 1.4))
                        .text_color(theme::text_secondary())
                        .child(exact(option.subtitle)),
                ),
        )
        .child(
            div()
                .flex_none()
                .opacity(0.5)
                .child(icon("caret-right", 16., theme::text())),
        )
        .when(focus_visible, |d| {
            d.child(outline_around_border(1., 2., 12., 1., theme::ring()))
        })
}
