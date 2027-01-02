//! Dev-OS fork: the settings players advise for a game, at the end of the
//! page « Performance » of both modes (services/advice.rs).

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px};
use hydra_core::library::Presentation;

use crate::bilan_face::Sizes;
use crate::clip_face::Line;
use crate::marelle::{self, say};
use crate::services::advice::{self, Advice, InGame, QUALITIES, SCALINGS};
use crate::services::device_profile::Values;
use crate::theme::hex;
use crate::voice_face::Act;

fn quality(name: &str) -> &'static str {
    match name {
        "low" => say("Low", "Basse"),
        "medium" => say("Medium", "Moyenne"),
        "high" => say("High", "Élevée"),
        _ => say("Ultra", "Ultra"),
    }
}

fn scaling(name: &str) -> &'static str {
    match name {
        "off" => say("Off", "Sans"),
        "quality" => say("Quality", "Qualité"),
        "balanced" => say("Balanced", "Équilibrée"),
        _ => say("Performance", "Performances"),
    }
}

/// "25 W · 120 Hz · 60 i/s"
fn values(v: Values) -> Option<String> {
    let parts: Vec<String> = [
        v.watts.map(|n| format!("{n} W")),
        v.hertz.map(|n| format!("{n} Hz")),
        v.fps.map(|n| format!("{n} {}", say("fps", "i/s"))),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn lines(one: &Advice) -> Vec<(&'static str, String)> {
    [
        (say("Plugged in", "Branché"), values(one.profile.plugged)),
        (
            say("On battery", "Sur batterie"),
            values(one.profile.battery),
        ),
        (
            say("Quality in the game", "Qualité dans le jeu"),
            one.game.quality.map(|q| quality(q).to_string()),
        ),
        (
            say(
                "Upscaling (FSR, DLSS, XeSS)",
                "Mise à l’échelle (FSR, DLSS, XeSS)",
            ),
            one.game.scaling.map(|s| scaling(s).to_string()),
        ),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name, value?)))
    .collect()
}

fn panel(s: Sizes) -> gpui::Div {
    div()
        .p(px(s.gap + 8.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .flex()
        .flex_col()
        .gap(px(12.))
}

fn quiet(words: &'static str, s: Sizes) -> gpui::Div {
    div()
        .text_size(px(s.small + 1.))
        .line_height(px(s.small + 8.))
        .text_color(hex(marelle::MUTE))
        .child(words)
}

fn one(group: &Presentation, n: usize, advice: &Advice, s: Sizes, line: Line) -> AnyElement {
    let who = if advice.mine {
        say("You", "Vous").to_string()
    } else {
        advice.name.clone()
    };
    let rows = lines(advice).into_iter().map(|(name, value)| {
        div()
            .flex()
            .gap(px(10.))
            .text_size(px(s.text))
            .child(div().text_color(hex(marelle::MUTE)).child(name))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(marelle::INK))
                    .child(value),
            )
    });
    let buttons = (!advice.mine
        && values(advice.profile.plugged)
            .or(values(advice.profile.battery))
            .is_some())
    .then(|| {
        let (group, advice) = (group.clone(), advice.clone());
        let act = Act::new(
            format!("advice-take-{n}"),
            say("Use these", "Reprendre"),
            false,
            move |cx| advice::take(&group, &advice, cx),
        );
        line(&format!("advice-{n}"), vec![act])
    });
    panel(s)
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(10.))
                .child(marelle::title(who, s.title))
                .child(
                    div()
                        .text_size(px(s.small + 1.))
                        .text_color(hex(marelle::MUTE))
                        .child(advice.machine.clone()),
                ),
        )
        .child(div().flex().flex_col().gap(px(4.)).children(rows))
        .children(buttons)
        .into_any_element()
}

/// A choice among `all`; the one that is on goes back to none.
fn choices(
    name: &'static str,
    all: &[&'static str],
    now: Option<&'static str>,
    words: fn(&str) -> &'static str,
    with: impl Fn(Option<&'static str>) -> InGame + Copy + 'static,
) -> Vec<Act> {
    all.iter()
        .map(|one| {
            let on = now == Some(*one);
            let next = with((!on).then_some(*one));
            Act::new(format!("advice-{name}-{one}"), words(one), on, move |cx| {
                advice::set_game(next, cx)
            })
        })
        .collect()
}

/// Nothing without a server that knows them.
pub fn section(group: &Presentation, s: Sizes, line: Line) -> Option<AnyElement> {
    let state = advice::of(group)?;
    let all = state.all.as_deref().unwrap_or_default();
    let others = all.iter().enumerate().filter(|(_, one)| !one.mine);
    let mut panels: Vec<AnyElement> = others
        .map(|(n, advice)| one(group, n, advice, s, line))
        .collect();
    if panels.is_empty() {
        panels.push(
            quiet(
                say(
                    "No one has shared theirs for this game yet.",
                    "Personne n’a encore partagé les siens pour ce jeu.",
                ),
                s,
            )
            .into_any_element(),
        );
    }
    let game = state.game;
    let shared = all.iter().any(|one| one.mine);
    let mut last = Vec::new();
    if advice::can_share(group, &state) {
        let group = group.clone();
        let words = if shared {
            say("Share them again", "Mettre à jour")
        } else {
            say("Share", "Partager")
        };
        last.push(Act::new("advice-share", words, true, move |cx| {
            advice::share(&group, cx)
        }));
    }
    if shared && !state.busy {
        let group = group.clone();
        last.push(Act::new(
            "advice-back",
            say("Stop sharing", "Ne plus partager"),
            false,
            move |cx| advice::take_back(&group, cx),
        ));
    }
    let small = |words| {
        div()
            .text_size(px(s.text))
            .text_color(hex(marelle::INK))
            .child(words)
    };
    let mine = panel(s)
        .child(marelle::title(say("Share mine", "Partager les miens"), s.title))
        .child(quiet(
            say(
                "What is chosen above, and how the game itself is set, for the players of your server.",
                "Ce qui est choisi plus haut, et la façon dont le jeu lui-même est réglé, pour les joueurs de votre serveur.",
            ),
            s,
        ))
        .child(small(say("Quality in the game", "Qualité dans le jeu")))
        .child(line(
            "advice-quality",
            choices("quality", &QUALITIES, game.quality, quality, move |quality| {
                InGame { quality, ..game }
            }),
        ))
        .child(small(say(
            "Upscaling (FSR, DLSS, XeSS)",
            "Mise à l’échelle (FSR, DLSS, XeSS)",
        )))
        .child(line(
            "advice-scaling",
            choices("scaling", &SCALINGS, game.scaling, scaling, move |scaling| {
                InGame { scaling, ..game }
            }),
        ))
        .when(!last.is_empty(), |d| d.child(line("advice-last", last)));
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(s.gap))
            .child(marelle::title(
                say("Settings of other players", "Réglages des autres joueurs"),
                s.title + 4.,
            ))
            .children(panels)
            .child(mine)
            .into_any_element(),
    )
}
