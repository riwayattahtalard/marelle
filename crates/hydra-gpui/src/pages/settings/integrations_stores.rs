//! Dev-OS fork: the card of the stores without an account to link: Xbox,
//! Ubisoft Connect, the EA app, Battle.net, Amazon Games and itch.io
//! (services/pc_stores.rs).

use gpui::{App, SharedString};
use hydra_core::library_stores::Store;

use super::{Card, ProgressView, Tone, action, t};
use crate::components::button::ButtonTheme;
use crate::marelle::{french, say};
use crate::services::pc_stores::{self, Report};

/// How many of the games without a page are named.
const NAMED: usize = 6;

pub(super) fn animating() -> bool {
    pc_stores::shown().busy.is_some()
}

pub(super) fn on_action(action: &str, cx: &mut App) {
    match action {
        "connect" => pc_stores::turn(true),
        "sync" => pc_stores::read_now(),
        "disconnect" => pc_stores::turn(false),
        _ => {}
    }
    cx.refresh_windows();
}

/// "Xbox : 3 jeux · Battle.net : 1 jeu", then the games without a page.
fn report_lines(report: &Report) -> Vec<SharedString> {
    if report.counts.is_empty() {
        return vec![
            say(
                "None of these stores has a game installed on this computer.",
                "Aucun de ces magasins n’a de jeu installé sur cet ordinateur.",
            )
            .into(),
        ];
    }
    let games = |count: usize| match (french(), count) {
        (true, 1) => "1 jeu".to_string(),
        (true, n) => format!("{n} jeux"),
        (false, 1) => "1 game".to_string(),
        (false, n) => format!("{n} games"),
    };
    let counts: Vec<String> = report
        .counts
        .iter()
        .filter_map(|(store, count)| {
            let name = Store::from_key(store)?.name();
            let colon = if french() { " :" } else { ":" };
            Some(format!("{name}{colon} {}", games(*count)))
        })
        .collect();
    let mut lines: Vec<SharedString> = vec![counts.join(" · ").into()];
    if !report.bare.is_empty() {
        let mut names = report.bare[..report.bare.len().min(NAMED)].join(", ");
        if report.bare.len() > NAMED {
            names.push('…');
        }
        let start = say(
            "Added without a page, the catalogue doesn’t have them:",
            "Ajoutés sans page, absents du catalogue :",
        );
        lines.push(format!("{start} {names}").into());
    }
    lines
}

pub(super) fn card() -> Card {
    let stores = pc_stores::shown();
    let mut actions = Vec::new();
    if stores.busy.is_none() {
        if stores.on {
            actions.push(action(
                "sync",
                t("integration_sync"),
                ButtonTheme::Outline,
                "sync",
                true,
            ));
            actions.push(action(
                "disconnect",
                say("Turn off", "Désactiver").into(),
                ButtonTheme::Danger,
                "",
                true,
            ));
        } else {
            actions.push(action(
                "connect",
                say("Turn on", "Activer").into(),
                ButtonTheme::Primary,
                "",
                true,
            ));
        }
    }
    let mut messages: Vec<SharedString> = Vec::new();
    if stores.on && stores.busy.is_none() && stores.synced_at.is_some() {
        messages.extend(report_lines(&stores.report));
        if stores.offline {
            messages.push(
                say(
                    "The catalogue can’t be reached: the other games will come later.",
                    "Le catalogue est injoignable : les autres jeux viendront plus tard.",
                )
                .into(),
            );
        }
    }
    Card {
        id: "pc-stores",
        title: "Xbox, Ubisoft, EA, Battle.net, Amazon, itch.io".into(),
        status: if stores.on {
            say("On", "Activé").into()
        } else {
            say("Off", "Désactivé").into()
        },
        tone: if stores.on { Tone::Success } else { Tone::Neutral },
        loading: false,
        actions,
        description: (!stores.on).then(|| {
            say(
                "The games these stores installed on this computer, Game Pass included, in the library and ready to play. No account to link: only what is installed is read.",
                "Les jeux que ces magasins ont installés sur cet ordinateur, Game Pass compris, dans la bibliothèque et prêts à jouer. Aucun compte à lier : seul ce qui est installé est lu.",
            )
            .into()
        }),
        profile: None,
        messages,
        hint: None,
        note: None,
        plain: None,
        progress: stores.busy.map(|(at, total)| ProgressView {
            label: say("Looking for the installed games", "Recherche des jeux installés").into(),
            count: (total > 0).then(|| format!("{at} / {total}").into()),
            percent: (total > 0).then(|| at as f32 * 100. / total as f32),
        }),
    }
}
