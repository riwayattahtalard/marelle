//! Dev-OS fork: several games changed at once, in both modes
//! (services/many_games.rs).

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px, svg,
};
use hydra_core::library::Presentation;
use hydra_core::play_status::PlayStatus;

use crate::assets::icon;
use crate::bilan_face::Sizes;
use crate::clip_face::Line;
use crate::marelle::{self, french, say};
use crate::services::many_games::{self, Change, Shown};
use crate::services::play_status;
use crate::theme::hex;
use crate::voice_face::Act;

/// A cover: its height over its width.
pub const TALL: f32 = 1.5;

pub fn title() -> &'static str {
    say("Sort my games", "Trier mes jeux")
}

pub fn explain() -> &'static str {
    say(
        "Tick games, then choose what changes for all of them.",
        "Cochez des jeux, puis choisissez ce qui change pour tous.",
    )
}

pub fn nothing() -> &'static str {
    say("No game here.", "Aucun jeu ici.")
}

pub fn count_words(count: usize) -> String {
    match (french(), count) {
        (true, 0) => "Aucun jeu coché".into(),
        (true, 1) => "1 jeu coché".into(),
        (true, n) => format!("{n} jeux cochés"),
        (false, 0) => "No game ticked".into(),
        (false, 1) => "1 game ticked".into(),
        (false, n) => format!("{n} games ticked"),
    }
}

/// Which games are listed, and all of them ticked at once.
pub fn filters() -> Vec<Act> {
    let now = many_games::shown();
    Shown::ALL
        .into_iter()
        .map(|one| {
            Act::new(
                format!("organize-show-{one:?}"),
                one.words(),
                one == now,
                move |cx| many_games::set_shown(one, cx),
            )
        })
        .collect()
}

pub fn pick_all() -> Act {
    Act::new(
        "organize-all",
        say("Tick them all", "Tout cocher"),
        false,
        many_games::pick_all,
    )
}

/// What can be changed. `id` of the first one: `organize-status-todo`.
pub fn actions(s: Sizes, line: Line, cx: &App) -> AnyElement {
    let picked = many_games::picked();
    let head = |words: String| {
        div()
            .text_size(px(s.text))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hex(marelle::INK))
            .child(words)
    };
    let body = div().w_full().flex().flex_col().gap(px(10.));
    if let Some((done, all)) = many_games::progress() {
        let words = match french() {
            true => format!("Modification de {done} jeux sur {all}…"),
            false => format!("Changing {done} of {all} games…"),
        };
        return body.child(head(words)).into_any_element();
    }
    if picked.is_empty() {
        return body.child(head(count_words(0))).into_any_element();
    }
    let common = many_games::common();
    let act = |id: String, words: String, on: bool, change: Change| {
        Act::new(id, words, on, move |cx| {
            many_games::apply(change.clone(), cx)
        })
    };
    let status = PlayStatus::ALL
        .into_iter()
        .map(|status| {
            let on = common.status == Some(status);
            act(
                format!("organize-status-{}", status.as_str()),
                play_status::label(status).to_string(),
                on,
                Change::Status((!on).then_some(status)),
            )
        })
        .chain([act(
            "organize-status-none".into(),
            say("No status", "Sans statut").into(),
            false,
            Change::Status(None),
        )])
        .collect();
    let shelves: Vec<Act> = crate::services::collections::entity(cx)
        .map(|c| c.read(cx).items.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|(id, name)| {
            let on = common.is_in(&id);
            act(
                format!("organize-shelf-{id}"),
                name.to_string(),
                on,
                Change::Shelf(id.to_string(), !on),
            )
        })
        .collect();
    let others = vec![
        act(
            "organize-favorite".into(),
            say("Favorites", "Favoris").into(),
            common.favorite,
            Change::Favorite(!common.favorite),
        ),
        act(
            "organize-hide".into(),
            say("Hidden from others", "Masqués aux autres").into(),
            common.hidden,
            Change::Hide(!common.hidden),
        ),
    ];
    let mut row = |name: &'static str, id: &str, acts: Vec<Act>| {
        div()
            .flex()
            .items_center()
            .gap(px(s.gap))
            .child(
                div()
                    .w(px(s.text * 6.5))
                    .flex_none()
                    .text_size(px(s.small + 1.))
                    .text_color(hex(marelle::MUTE))
                    .child(name),
            )
            .child(div().flex_1().min_w_0().child(line(id, acts)))
    };
    body.child(head(count_words(picked.len())))
        .child(row(say("Status", "Statut"), "organize-status", status))
        .when(!shelves.is_empty(), |d| {
            d.child(row(
                say("Collections", "Collections"),
                "organize-shelves",
                shelves,
            ))
        })
        .child(row(say("Also", "Et aussi"), "organize-others", others))
        .into_any_element()
}

/// A cover with its tick, and the game's title.
pub fn tile(
    group: &Presentation,
    picture: Option<AnyElement>,
    picked: bool,
    width: f32,
    s: Sizes,
) -> gpui::Div {
    let h = (width * TALL).round();
    div()
        .relative()
        .w(px(width))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(7.))
        .child(
            div()
                .relative()
                .w_full()
                .h(px(h))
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
                .when(picked, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(12.))
                            .border_2()
                            .border_color(hex(marelle::CITRON)),
                    )
                })
                .child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .right(px(8.))
                        .size(px(s.text + 11.))
                        .rounded(px(8.))
                        .bg(hex(if picked {
                            marelle::CITRON
                        } else {
                            marelle::GROUND
                        }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(picked, |d| {
                            d.child(
                                svg()
                                    .path(icon("check"))
                                    .size(px(s.text))
                                    .text_color(hex(marelle::GROUND)),
                            )
                        }),
                ),
        )
        .child(
            div()
                .truncate()
                .text_size(px(s.small + 1.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(marelle::INK))
                .child(group.game.title().to_string()),
        )
}
