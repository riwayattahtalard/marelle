//! Dev-OS fork: how a result of the search looks in both modes
//! (services/find.rs).

use gpui::{FontWeight, ParentElement, Styled, div, px, svg};

use crate::bilan_face::Sizes;
use crate::marelle;
use crate::services::find::Found;
use crate::theme::hex;

pub fn row(found: &Found, on: bool, s: Sizes) -> gpui::Div {
    div()
        .relative()
        .w_full()
        .px(px(s.gap))
        .py(px(s.gap - 4.))
        .rounded(px(12.))
        .bg(hex(if on { marelle::RAISED } else { marelle::PANEL }))
        .flex()
        .items_center()
        .gap(px(s.gap))
        .child(
            svg()
                .path(crate::assets::icon(found.icon))
                .size(px(s.text + 3.))
                .flex_none()
                .text_color(hex(marelle::CITRON)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(s.text))
                .line_height(px(s.text + 7.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(marelle::INK))
                .child(found.title.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(s.small))
                .text_color(hex(marelle::MUTE))
                .child(found.line.clone()),
        )
}
