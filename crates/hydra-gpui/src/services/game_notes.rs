//! Dev-OS fork: a note per game, written from its menu in both modes (or on
//! the phone) and read on its page and in the overlay (`hydra_core::game_notes`).

use gpui::App;
use hydra_core::game_notes;
use hydra_core::library::LibraryGame;

use crate::components::prompt::{self, Prompt};
use crate::components::toast;
use crate::marelle::say;

pub fn label() -> &'static str {
    say("Note", "Note")
}

pub fn placeholder() -> &'static str {
    say(
        "Where you stopped, a code, an idea…",
        "Où j’en suis, un code, une idée…",
    )
}

pub fn of(game: &LibraryGame) -> String {
    game_notes::of(&crate::app::db(), game.shop(), game.object_id())
}

/// The start of a note, on one line.
pub fn short(note: &str) -> Option<String> {
    let line = note.lines().map(str::trim).find(|line| !line.is_empty())?;
    let more = note.trim().lines().count() > 1;
    let cut: String = line.chars().take(60).collect();
    Some(if more || cut.len() < line.len() {
        format!("{}…", cut.trim_end_matches(['.', ' ', '…']))
    } else {
        cut
    })
}

/// Keeps the note of a game's copies, then tells the server.
pub fn save(game: &LibraryGame, text: String, cx: &mut App) {
    let id = game.id();
    let members: Vec<(String, String)> = crate::app::library()
        .iter()
        .find(|group| group.game.id() == id || group.members.iter().any(|m| m.id() == id))
        .map(|group| {
            group
                .members
                .iter()
                .map(|m| (m.shop().to_string(), m.object_id().to_string()))
                .collect()
        })
        .unwrap_or_else(|| vec![(game.shop().to_string(), game.object_id().to_string())]);
    let (db, api) = (crate::app::db(), crate::app::api());
    let _ = cx;
    crate::ui_thread::spawn(
        "game-note",
        move || {
            let saved =
                members
                    .iter()
                    .all(|(shop, id)| match game_notes::write(&db, shop, id, &text) {
                        Ok(()) => true,
                        Err(error) => {
                            log::error!("The note of {shop}:{id} could not be saved: {error}");
                            false
                        }
                    });
            std::thread::spawn(move || game_notes::sync(&db, &api));
            saved
        },
        |saved, cx| {
            if !saved {
                toast::error(
                    say(
                        "The note could not be saved",
                        "La note n’a pas pu être enregistrée",
                    ),
                    cx,
                );
            }
            cx.refresh_windows();
        },
    );
}

/// The main window's dialog.
pub fn edit(game: &LibraryGame, cx: &mut App) {
    let game = game.clone();
    prompt::show_area(
        Prompt {
            title: game.title().to_string().into(),
            description: None,
            body: None,
            label: label().into(),
            placeholder: placeholder().into(),
            text: of(&game),
            confirm_label: say("Save", "Enregistrer").into(),
            confirm_icon: None,
            cancel_label: say("Cancel", "Annuler").into(),
            max_len: Some(game_notes::MAX_LENGTH),
            needs_text: false,
            submit_on_enter: false,
            on_submit: std::rc::Rc::new(move |text, _, cx| {
                save(&game, text, cx);
                prompt::close(cx);
            }),
        },
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::short;

    #[test]
    fn a_long_note_is_cut_for_its_row() {
        assert_eq!(short(" \n "), None);
        assert_eq!(short("room 14").as_deref(), Some("room 14"));
        assert_eq!(short("\nroom 14.\nkey").as_deref(), Some("room 14…"));
        let long = "é".repeat(80);
        assert_eq!(short(&long).unwrap().chars().count(), 61);
    }
}
