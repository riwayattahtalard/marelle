//! Dev-OS fork: how the captures look in both modes (services/captures.rs):
//! a tile per capture or clip, and one capture in the whole page.

use std::cell::RefCell;
use std::sync::Arc;

use gpui::{
    AnyElement, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, RenderImage,
    Styled, StyledImage, div, img, prelude::*, px,
};

use crate::bilan_face::Sizes;
use crate::marelle::{self, french, say};
use crate::services::captures::{Capture, Kind};
use crate::theme::hex;

/// A tile's picture: its height over its width.
pub const WIDE: f32 = 9. / 16.;

pub fn title() -> &'static str {
    say("Captures and clips", "Captures et extraits")
}

pub fn gather_label(on: bool) -> &'static str {
    if on {
        say("Gathered on my server", "Réunies sur mon serveur")
    } else {
        say("Gather on my server", "Réunir sur mon serveur")
    }
}

pub fn explain(possible: bool, on: bool) -> &'static str {
    match (possible, on) {
        (false, _) => say("Those of this PC.", "Celles de ce PC."),
        (true, false) => say(
            "Those of this PC, and what your other PCs sent. Gather yours too: the next ones go to your server, for your other PCs and your phone.",
            "Celles de ce PC, et celles que vos autres PC ont envoyées. Réunissez aussi les vôtres : les prochaines iront sur votre serveur, pour vos autres PC et votre téléphone.",
        ),
        (true, true) => say(
            "The new ones go to your server, when no game runs. It keeps the newest; the originals stay on each PC.",
            "Les nouvelles vont sur votre serveur, quand aucun jeu ne tourne. Il garde les plus récentes ; les originaux restent sur chaque PC.",
        ),
    }
}

pub fn nothing() -> &'static str {
    say(
        "No capture yet. Take one while you play: it shows here.",
        "Aucune capture pour l’instant. Prenez-en une en jeu : elle apparaîtra ici.",
    )
}

/// "31/12/2026"
pub fn day(at: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format(if french() { "%d/%m/%Y" } else { "%Y-%m-%d" })
                .to_string()
        })
        .unwrap_or_default()
}

/// "31/12/2026 · ROG"
pub fn line(capture: &Capture) -> String {
    [day(capture.at), capture.source.clone()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn tile(capture: &Capture, picture: Option<AnyElement>, width: f32, s: Sizes) -> gpui::Div {
    div()
        .relative()
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .relative()
                .w_full()
                .h(px((width * WIDE).round()))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(hex(marelle::RAISED))
                .flex()
                .items_center()
                .justify_center()
                .map(|d| match picture {
                    Some(picture) => d.child(picture),
                    None => d.child(marelle::mark(s.text * 2., hex(marelle::MUTE))),
                })
                .when(capture.kind == Kind::Video, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(10.))
                            .left(px(10.))
                            .px(px(9.))
                            .py(px(3.))
                            .rounded(px(8.))
                            .bg(hex(marelle::CITRON))
                            .text_size(px(s.small))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(marelle::GROUND))
                            .child(say("Clip", "Extrait")),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.text))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(capture.title.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(s.small + 1.))
                        .text_color(hex(marelle::MUTE))
                        .child(line(capture)),
                ),
        )
}

/// A clip can be cut where its file is.
pub fn can_cut(capture: &Capture) -> bool {
    capture.kind == Kind::Video && capture.path.is_some()
}

pub fn cut_word() -> &'static str {
    say("Cut", "Couper")
}

/// An address, and its picture once it is loaded.
type Whole = (String, Option<Arc<RenderImage>>);

thread_local! {
    /// The capture looked at: only one is kept whole.
    static WHOLE: RefCell<Option<Whole>> = const { RefCell::new(None) };
}

/// The capture as large as `w` x `h` allows.
pub fn whole(capture: &Capture, (w, h): (f32, f32)) -> AnyElement {
    let url = match (&capture.path, &capture.remote) {
        (Some(path), _) => format!("local:{}", path.display()),
        (None, Some(remote)) => remote.url.clone(),
        (None, None) => String::new(),
    };
    let image = WHOLE.with(|whole| {
        let mut whole = whole.borrow_mut();
        if let Some((kept, image)) = &*whole
            && *kept == url
        {
            return image.clone();
        }
        *whole = Some((url.clone(), None));
        let device = (w * crate::app::scale()).ceil() as u32;
        crate::images::load_max_width(url.clone(), device, move |image, cx| {
            WHOLE.with(|whole| {
                if let Some((kept, slot)) = &mut *whole.borrow_mut()
                    && *kept == url
                {
                    *slot = Some(image);
                }
            });
            cx.refresh_windows();
        });
        None
    });
    div()
        .w(px(w))
        .h(px(h))
        .rounded(px(14.))
        .overflow_hidden()
        .bg(hex(marelle::SINK))
        .flex()
        .items_center()
        .justify_center()
        .map(|d| match image {
            Some(image) => d.child(
                img(ImageSource::Render(image))
                    .w(px(w))
                    .h(px(h))
                    .object_fit(ObjectFit::Contain),
            ),
            None => d.child(marelle::mark(40., hex(marelle::MUTE))),
        })
        .into_any_element()
}

/// The one after (or before) `id` that is a picture: a clip has its player.
pub fn beside(all: &[Capture], id: &str, forward: bool) -> Option<String> {
    let at = all.iter().position(|one| one.id == id)?;
    let picture = |one: &&Capture| one.kind == Kind::Image;
    if forward {
        all[at + 1..].iter().find(picture)
    } else {
        all[..at].iter().rev().find(picture)
    }
    .map(|one| one.id.clone())
}
