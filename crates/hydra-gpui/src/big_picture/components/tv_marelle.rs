//! Dev-OS fork: Marelle's look of the sofa dialogs (`tv_dialog`), so they
//! stay the dialogs its other parts have: the sizes of its texts, square
//! corners, and the citron ring for the focus instead of a white fill.

use gpui::{FontWeight, Rgba, Window};

use super::modal::ModalStyle;
use super::tv_dialog::Sizes;
use crate::big_picture::theme;
use crate::marelle;
use crate::theme::hex;

/// The same in every window: the page around has one size too.
pub const SIZES: Sizes = Sizes {
    title: 16.,
    body: 14.,
    small: 14.,
    button: 44.,
    pad: 24.,
    gap: 16.,
    icon: 20.,
    width: 704.,
    toast: 512.,
    toast_title: 14.,
};
/// A game's picture in a dialog or a toast.
pub const PICTURE: f32 = 56.;
const QUESTION_WIDTH: f32 = 640.;
/// A button's and a row's corners.
pub const RADIUS: f32 = 14.;
pub const BUTTON_WEIGHT: FontWeight = FontWeight::SEMIBOLD;
/// A button's sides.
pub const BUTTON_PAD: f32 = 20.;

/// What a button of a dialog is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Plain,
    /// What the dialog is about: citron.
    Main,
    /// It deletes, or turns something off: coral.
    Danger,
}

/// A button's background and its text.
pub fn button_colors(role: Role, row: bool, focused: bool) -> (Rgba, Rgba) {
    match role {
        Role::Main => (theme::ring(), theme::background()),
        Role::Danger => (theme::error_background(), theme::error()),
        Role::Plain if row && focused => (hex(marelle::RAISED), theme::text()),
        Role::Plain => (theme::secondary(), theme::text()),
    }
}

/// The outline of the focused button.
pub fn button_ring(role: Role) -> Rgba {
    match role {
        Role::Danger => theme::error(),
        _ => theme::ring(),
    }
}

/// The frame every dialog of Marelle has.
pub fn dialog_style(narrow: bool, sizes: &Sizes, window: &Window) -> ModalStyle {
    let width = if narrow { QUESTION_WIDTH } else { sizes.width };
    ModalStyle {
        width: width.min(f32::from(window.viewport_size().width) - 32.),
        follow_focus: true,
        ..ModalStyle::default()
    }
}
