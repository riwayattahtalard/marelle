//! Dev-OS fork: the battery of the controller: beside the PC's in Big
//! Picture, and a word over the game before it dies.

use std::cell::Cell;
use std::time::Duration;

use gpui::{App, IntoElement, ParentElement, Styled, div, px};
use hydra_gamepad::battery::{self, PadCharge};

use crate::big_picture::components::icon;
use crate::marelle::{self, french, say};
use crate::theme::hex;

const LOOK: Duration = Duration::from_secs(30);
/// Under this it is told, once until it was charged again.
const LOW: u8 = 15;
const AGAIN: u8 = 30;

/// `HYDRA_DEV_PAD_BATTERY=<percent>`: a made-up one, for captures.
fn charge() -> Option<PadCharge> {
    if hydra_core::test_mode::account_writes_blocked()
        && let Some(percent) = std::env::var("HYDRA_DEV_PAD_BATTERY")
            .ok()
            .and_then(|p| p.parse().ok())
    {
        return Some(PadCharge {
            percent,
            charging: false,
        });
    }
    battery::lowest()
}

/// Its icon and its charge, `k` being the size of Big Picture.
pub fn face(k: f32) -> Option<impl IntoElement> {
    let pad = charge()?;
    let low = !pad.charging && pad.percent <= LOW;
    let colour = hex(if low {
        marelle::CORAL
    } else if pad.charging {
        marelle::CITRON
    } else {
        marelle::INK
    });
    Some(
        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .text_color(colour)
            .child(icon("game-controller", 18. * k, colour))
            .child(format!("{} %", pad.percent)),
    )
}

/// Whether to speak now, and what was told.
fn tells(pad: Option<PadCharge>, told: bool) -> (bool, bool) {
    match pad {
        Some(pad) if pad.charging || pad.percent >= AGAIN => (false, false),
        Some(pad) if pad.percent <= LOW => (!told, true),
        _ => (false, told),
    }
}

pub fn init(cx: &mut App) {
    thread_local! {
        static TOLD: Cell<bool> = const { Cell::new(false) };
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            cx.update(|cx| {
                if !super::games::any_running() {
                    return;
                }
                let pad = charge();
                let (speak, told) = tells(pad, TOLD.get());
                TOLD.set(told);
                if let Some(pad) = pad.filter(|_| speak) {
                    crate::screenshots::feedback::show_note(
                        say("Controller almost empty", "Manette presque vide").into(),
                        if french() {
                            format!("Plus que {} %", pad.percent)
                        } else {
                            format!("{}% left", pad.percent)
                        },
                        cx,
                    );
                }
            });
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_once_until_it_is_charged() {
        let pad = |percent, charging| Some(PadCharge { percent, charging });
        assert_eq!(tells(pad(40, false), false), (false, false));
        assert_eq!(tells(pad(15, false), false), (true, true));
        assert_eq!(tells(pad(14, false), true), (false, true));
        // it went away and came back, no better
        assert_eq!(tells(None, true), (false, true));
        assert_eq!(tells(pad(16, true), true), (false, false));
    }
}
