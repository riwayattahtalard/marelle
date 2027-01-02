//! Dev-OS fork: a clip and the part of it to keep, in both modes
//! (services/clip_cut.rs).

use gpui::{
    AnyElement, App, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement, RenderImage,
    SharedString, Styled, StyledImage, div, img, prelude::*, px,
};
use std::sync::Arc;

use crate::bilan_face::Sizes;
use crate::captures_face::WIDE;
use crate::marelle::{self, say};
use crate::services::captures::{self, Capture};
use crate::services::clip_cut::{self, Cutting, Edge, STRIP};
use crate::theme::hex;
use crate::voice_face::Act;

const GAP: f32 = 14.;
const STRIP_GAP: f32 = 4.;

/// How a mode draws a line of buttons; its name is its own.
pub type Line<'a> = &'a mut dyn FnMut(&str, Vec<Act>) -> AnyElement;

fn act(
    id: impl Into<String>,
    words: impl Into<SharedString>,
    on: bool,
    run: impl Fn(&mut App) + 'static,
) -> Act {
    Act::new(format!("clip-{}", id.into()), words, on, run)
}

/// "1:04", "0:07,5"
pub fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.) * 10.).round() as u64;
    let (minutes, rest) = (tenths / 600, tenths % 600);
    let whole = format!("{minutes}:{:02}", rest / 10);
    match rest % 10 {
        0 => whole,
        n => format!("{whole}{}{n}", say(".", ",")),
    }
}

fn picture(image: Option<Arc<RenderImage>>, w: f32, h: f32, below: f32) -> gpui::Div {
    div()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(below))
        .overflow_hidden()
        .bg(hex(marelle::SINK))
        .children(image.map(|image| {
            img(ImageSource::Render(image))
                .w(px(w))
                .h(px(h))
                .rounded(px(below))
                .object_fit(ObjectFit::Contain)
        }))
}

/// The whole clip in ten pictures, what goes dimmed, and where things
/// happened.
fn strip(now: &Cutting, width: f32) -> AnyElement {
    let length = now.length().max(0.1);
    let one = (width - STRIP_GAP * (STRIP as f32 - 1.)) / STRIP as f32;
    let h = (one * WIDE).round();
    let at = |seconds: f64| (seconds / length) as f32 * width;
    let (from, to) = (at(now.part.start), at(now.part.end));
    let dim = |left: f32, w: f32| {
        div()
            .absolute()
            .top_0()
            .left(px(left))
            .w(px(w.max(0.)))
            .h(px(h))
            .bg(hex(marelle::GROUND))
            .opacity(0.78)
    };
    div()
        .relative()
        .w(px(width))
        .h(px(h + 14.))
        .child(
            div().flex().gap(px(STRIP_GAP)).children(
                now.strip
                    .iter()
                    .map(|one_of| picture(one_of.clone(), one, h, 6.)),
            ),
        )
        .child(dim(0., from))
        .child(dim(to, width - to))
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(from))
                .w(px((to - from).max(4.)))
                .h(px(h))
                .rounded(px(7.))
                .border_2()
                .border_color(hex(marelle::CITRON)),
        )
        .children(now.marks().iter().map(|mark| {
            div()
                .absolute()
                .top(px(h + 5.))
                .left(px((at(mark.at) - 4.).clamp(0., width - 9.)))
                .size(px(9.))
                .rounded(px(3.))
                .bg(hex(marelle::CITRON))
        }))
        .into_any_element()
}

fn edge(now: &Cutting, which: Edge, width: f32, s: Sizes, line: Line) -> AnyElement {
    let (name, words, at, still) = match which {
        Edge::Start => ("start", say("Start", "Début"), now.part.start, 0),
        Edge::End => ("end", say("End", "Fin"), now.part.end, 1),
    };
    let inner = width - 2. * s.gap;
    let acts = [-5., -1., 1., 5.]
        .into_iter()
        .map(|by: f64| {
            let sign = if by < 0. { "−" } else { "+" };
            act(
                format!("{name}-{by}"),
                format!("{sign}{} s", by.abs()),
                false,
                move |cx| clip_cut::shift(which, by, cx),
            )
        })
        .collect();
    div()
        .w(px(width))
        .p(px(s.gap))
        .rounded(px(14.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .child(
                    div()
                        .text_size(px(s.text))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(words),
                )
                .child(marelle::title(clock(at), s.title)),
        )
        .child(picture(
            now.stills[still].clone(),
            inner,
            (inner * WIDE).round(),
            9.,
        ))
        .child(line(name, acts))
        .into_any_element()
}

fn quiet(words: impl Into<SharedString>, s: Sizes) -> AnyElement {
    div()
        .text_size(px(s.small + 1.))
        .text_color(hex(marelle::MUTE))
        .child(words.into())
        .into_any_element()
}

/// The page of a clip, `width` wide; `tall` is what its two pictures may take.
pub fn page(capture: &Capture, (width, tall): (f32, f32), s: Sizes, line: Line) -> gpui::Div {
    let column = div().w_full().flex().flex_col().gap(px(s.gap));
    let seen = capture.clone();
    let play = act("play", say("Play", "Lire"), false, move |cx| {
        captures::play(&seen, cx)
    });
    if capture.path.is_none() {
        return column
            .child(quiet(
                say(
                    "This clip is on another PC: it can be cut there.",
                    "Cet extrait est sur un autre PC : c’est là-bas qu’il se coupe.",
                ),
                s,
            ))
            .child(line("clip-play", vec![play]));
    }
    clip_cut::open(capture);
    let Some(now) = clip_cut::open_now() else {
        return column;
    };
    match &now.reel {
        None => return column.child(quiet(say("One moment…", "Un instant…"), s)),
        Some(Err(())) => {
            return column
                .child(quiet(
                    say("This clip can’t be read.", "Cet extrait est illisible."),
                    s,
                ))
                .child(line("clip-play", vec![play]));
        }
        Some(Ok(_)) => {}
    }
    let panel = ((width - GAP) / 2.).min((tall / WIDE).max(260.) + 2. * s.gap);
    let marks: Vec<Act> = now
        .marks()
        .iter()
        .enumerate()
        .map(|(n, mark)| {
            let at = mark.at;
            let words = format!("{} · {}", clock(at), mark.words);
            act(format!("mark-{n}"), words, false, move |cx| {
                clip_cut::around(at, cx)
            })
        })
        .collect();
    let mut last = vec![play];
    if now.can_save() || now.saving {
        let words = if now.saving {
            say("Saving…", "Enregistrement…").to_string()
        } else {
            format!(
                "{} ({})",
                say("Save this part", "Enregistrer cette partie"),
                clock(now.part.length())
            )
        };
        last.insert(0, act("save", words, true, clip_cut::save));
    }
    if !now.is_whole() {
        last.push(act(
            "whole",
            say("Take it all", "Tout reprendre"),
            false,
            clip_cut::whole,
        ));
    }
    column
        .child(strip(&now, width))
        .when(!marks.is_empty(), |d| {
            d.child(quiet(
                say(
                    "Keep the moment of an achievement:",
                    "Garder le moment d’un succès :",
                ),
                s,
            ))
            .child(line("marks", marks))
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(GAP))
                .child(edge(&now, Edge::Start, panel, s, line))
                .child(edge(&now, Edge::End, panel, s, line))
                // beside them when there is room, or it is out of sight
                .child(
                    div()
                        .flex_1()
                        .min_w(px(250.))
                        .flex()
                        .flex_col()
                        .gap(px(s.gap))
                        .child(line("last", last))
                        .child(quiet(
                            say(
                                "It is saved as another file, without losing quality. It can start up to two seconds earlier.",
                                "Elle est enregistrée à part, sans perte de qualité. Elle peut commencer jusqu’à deux secondes plus tôt.",
                            ),
                            s,
                        )),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::clock;

    #[test]
    fn a_moment_reads_as_a_clock() {
        assert_eq!(clock(0.), "0:00");
        assert_eq!(clock(64.02), "1:04");
        assert!(clock(7.5).starts_with("0:07") && clock(7.5).ends_with('5'));
        assert_eq!(clock(59.98), "1:00");
    }
}
