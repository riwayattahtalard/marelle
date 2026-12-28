//! Dev-OS fork: Marelle as the home app of Windows' Xbox mode, in General
//! settings on the PCs that have that mode.

use gpui::{
    InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::look::checkbox;
use super::{SettingsPage, group};
use crate::marelle::say;
use crate::services::home_app;
use crate::theme::{self, hex};

impl SettingsPage {
    pub(super) fn home_app_section(&self) -> super::Group {
        let enabled = home_app::enabled();
        let toggle = div()
            .id("home-app-row")
            .flex()
            .items_start()
            .gap(px(8.))
            .map(super::group_checkbox)
            .cursor_pointer()
            .on_click(move |_, _, _| home_app::set(!enabled))
            .child(checkbox("home-app-enabled", enabled, "", false))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .min_h(px(21.))
                            .text_color(hex(theme::BODY))
                            .map(super::look::label)
                            .child(home_app::title()),
                    )
                    .child(
                        div()
                            .min_h(px(19.))
                            .text_size(px(theme::SMALL_SIZE))
                            .text_color(theme::with_alpha(hex(theme::BODY), 0.6))
                            .map(super::look::hint)
                            .child(home_app::hint()),
                    ),
            )
            .into_any_element();
        group(say("Xbox mode", "Mode Xbox").into()).child(toggle)
    }
}
