//! Dev-OS fork: the versions a game's cloud save had before, kept by the
//! player's own server (0.11.0 and later), and putting one back. It becomes
//! the newest version there, then the usual sync brings it to this PC. Only
//! offered while both sides agree: nothing unsaved can be lost by it.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use hydra_cloud_save::model::{CloudSaveState, GameId};
use hydra_core::api::{ApiError, Options};
use serde::Deserialize;
use serde_json::json;

use super::{page, ui};
use crate::big_picture::components::button as bp;
use crate::big_picture::nav::{Handler, elements::Group};
use crate::components::{ButtonTheme, button};
use crate::marelle::{self, say};
use crate::theme::hex;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Version {
    version: u64,
    updated_at: String,
    file_count: u64,
    total_size_bytes: u64,
    current: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Versions {
    snapshot_id: Option<String>,
    #[serde(default)]
    versions: Vec<Version>,
}

/// What the list was read for: another version in the cloud asks again.
#[derive(Clone, PartialEq)]
struct For {
    game: GameId,
    version: u64,
}

#[derive(Default)]
struct Kept {
    of: Option<For>,
    found: Rc<Versions>,
    /// The rows are shown.
    open: bool,
    putting: bool,
    failed: bool,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

fn kept<R>(f: impl FnOnce(&mut Kept) -> R) -> R {
    KEPT.with(|k| f(&mut k.borrow_mut()))
}

/// The older versions of the game on screen, once its save is up to date.
fn older() -> Option<(Rc<Versions>, bool, bool, bool)> {
    if hydra_core::own_server::saved().is_none() && !hydra_core::own_server::overridden() {
        return None;
    }
    let state = page::state();
    let overview = state.overview.as_ref()?;
    let snapshot = overview.active_remote_snapshot.as_ref()?;
    let of = For {
        game: state.game.clone()?,
        version: snapshot.version,
    };
    if kept(|k| k.of.as_ref() != Some(&of)) {
        kept(|k| {
            let open = k.open && k.of.as_ref().is_some_and(|was| was.game == of.game);
            *k = Kept {
                of: Some(of.clone()),
                open,
                ..Kept::default()
            };
        });
        ask(of);
    }
    let ready = overview.state == CloudSaveState::Synced
        && !state.syncing
        && !state.refreshing
        && !state.is_game_running;
    kept(|k| {
        (k.found.versions.len() > 1)
            .then(|| (k.found.clone(), k.open, ready && !k.putting, k.failed))
    })
}

fn ask(of: For) {
    let api = crate::app::api();
    let query = hydra_cloud_save::recompilation::api_game_query(&of.game.shop, &of.game.object_id);
    crate::ui_thread::spawn(
        "save-versions",
        move || {
            api.get("/profile/cloud-saves/versions", &query, Options::default())
                .map(|body| serde_json::from_value::<Versions>(body).unwrap_or_default())
        },
        move |found: Result<Versions, ApiError>, cx| {
            match found {
                Ok(found) => kept(|k| {
                    if k.of.as_ref() == Some(&of) {
                        k.found = Rc::new(found);
                    }
                }),
                // a server before 0.11.0 has no such page: nothing is offered
                Err(error) => log::info!("[Cloud Save] no older versions: {error}"),
            }
            cx.refresh_windows();
        },
    );
}

fn put_back(version: u64, cx: &mut App) {
    if hydra_core::test_mode::block("put an older cloud save back") {
        return;
    }
    let Some((of, id)) = kept(|k| {
        let id = k.found.snapshot_id.clone()?;
        (!k.putting).then_some((k.of.clone()?, id))
    }) else {
        return;
    };
    kept(|k| (k.putting, k.failed) = (true, false));
    cx.refresh_windows();
    let api = crate::app::api();
    crate::ui_thread::spawn(
        "save-put-back",
        move || {
            api.post(
                "/profile/cloud-saves/versions",
                &json!({ "snapshotId": id, "version": version }),
                Options::default(),
            )
            .map_err(|error| log::error!("[Cloud Save] an older version stays away: {error}"))
            .is_ok()
        },
        move |done, cx| {
            kept(|k| (k.putting, k.failed) = (false, !done));
            if done && page::is_current(&of.game) {
                // the sync takes what the cloud now has
                page::run_operation(None);
            }
            cx.refresh_windows();
        },
    );
}

fn toggle(cx: &mut App) {
    kept(|k| k.open = !k.open);
    cx.refresh_windows();
}

fn heading(open: bool) -> &'static str {
    if open {
        say("Hide the earlier versions", "Masquer les versions d’avant")
    } else {
        say(
            "Go back to an earlier version",
            "Revenir à une version d’avant",
        )
    }
}

fn line(version: &Version) -> String {
    let files = version.file_count;
    format!(
        "{} · {files} {}",
        ui::date_time(&version.updated_at),
        match files {
            1 => say("file", "fichier"),
            _ => say("files", "fichiers"),
        }
    )
}

fn note(ready: bool, failed: bool) -> &'static str {
    if failed {
        say(
            "This version couldn’t be put back. Try again in a minute.",
            "Cette version n’a pas pu être remise. Réessayez dans une minute.",
        )
    } else if ready {
        say(
            "The version you have now stays in the list.",
            "La version que vous avez maintenant reste dans la liste.",
        )
    } else {
        say(
            "Available once the save is synchronized and the game closed.",
            "Possible quand la sauvegarde est synchronisée et le jeu fermé.",
        )
    }
}

fn small(text: impl Into<gpui::SharedString>, size: f32) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(px(size + 6.))
        .text_color(hex(marelle::MUTE))
        .child(text.into())
}

fn row(version: &Version, size: f32, end: AnyElement) -> gpui::Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(size))
                        .line_height(px(size + 6.))
                        .text_color(hex(marelle::INK))
                        .child(line(version)),
                )
                .child(small(ui::bytes(version.total_size_bytes), size - 2.)),
        )
        .child(end)
}

/// Under the snapshot of the main window's panel.
pub(super) fn window_rows() -> Option<AnyElement> {
    let (found, open, ready, failed) = older()?;
    let rows = found.versions.iter().filter(|v| !v.current).map(|version| {
        let number = version.version;
        row(
            version,
            14.,
            button(format!("save-version-{number}"), ButtonTheme::Outline)
                .label(say("Put back", "Remettre"))
                .disabled(!ready)
                .on_click(move |_, _, cx| put_back(number, cx))
                .into_any_element(),
        )
    });
    Some(
        div()
            .pt(px(12.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div().flex().child(
                    button("save-versions", ButtonTheme::Outline)
                        .label(heading(open))
                        .on_click(|_, _, cx| toggle(cx)),
                ),
            )
            .when(open, |d| {
                d.children(rows).child(small(note(ready, failed), 13.))
            })
            .into_any_element(),
    )
}

/// The same in Big Picture's cloud save panel.
pub(crate) fn bp_rows(window: &mut Window) -> Option<AnyElement> {
    let (found, open, ready, failed) = older()?;
    Some(
        Group::vertical("big-picture-cloud-save-versions")
            .generated()
            .scope(|| {
                let head = bp::Button::new("big-picture-save-versions", heading(open))
                    .variant(bp::Variant::Secondary)
                    .full_width()
                    .on_click(Handler::new(|_, cx| toggle(cx)))
                    .render(window);
                let rows: Vec<AnyElement> = found
                    .versions
                    .iter()
                    .filter(|v| open && !v.current)
                    .map(|version| {
                        let number = version.version;
                        let put = bp::Button::new(
                            format!("big-picture-save-version-{number}"),
                            say("Put back", "Remettre"),
                        )
                        .variant(bp::Variant::Secondary)
                        .disabled(!ready)
                        .on_click(Handler::new(move |_, cx| put_back(number, cx)))
                        .render(window);
                        row(version, 16., put).into_any_element()
                    })
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(head)
                    .children(rows)
                    .when(open, |d| d.child(small(note(ready, failed), 15.)))
                    .into_any_element()
            })
            .into_any_element(),
    )
}
