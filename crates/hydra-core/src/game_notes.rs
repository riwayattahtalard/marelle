//! Dev-OS fork: what the player writes about a game: where they stopped, a
//! code, an idea. Kept beside the games (`gameNotes`) and on the own server;
//! the latest text wins between computers and the phone, and one written
//! offline goes up later. A note that was emptied stays as an empty text, so
//! an older one doesn't come back.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};

use hydra_db::Db;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{HydraApi, Options};
use crate::library::parse_iso_millis;
use crate::library_actions::{game_key, now_iso};

const SUBLEVEL: &str = "gameNotes";
/// What the server takes.
pub const MAX_LENGTH: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Note {
    text: String,
    updated_at: String,
    /// Not on the server yet.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pending: bool,
}

impl Note {
    fn at(&self) -> i64 {
        parse_iso_millis(&self.updated_at).unwrap_or(0)
    }
}

/// The notes by game key, read once: the pages ask at every frame.
static NOTES: LazyLock<Mutex<Option<HashMap<String, Note>>>> = LazyLock::new(Mutex::default);

fn notes() -> MutexGuard<'static, Option<HashMap<String, Note>>> {
    NOTES.lock().unwrap_or_else(|e| e.into_inner())
}

fn read(db: &Db) -> HashMap<String, Note> {
    db.entries(SUBLEVEL)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// A game's note, empty without one.
pub fn of(db: &Db, shop: &str, object_id: &str) -> String {
    of_key(db, &game_key(shop, object_id))
}

pub fn of_key(db: &Db, key: &str) -> String {
    notes()
        .get_or_insert_with(|| read(db))
        .get(key)
        .map(|note| note.text.clone())
        .unwrap_or_default()
}

fn keep(db: &Db, key: &str, note: Note) -> hydra_db::Result<()> {
    db.put_in(SUBLEVEL, key, &note)?;
    if let Some(notes) = notes().as_mut() {
        notes.insert(key.to_string(), note);
    }
    Ok(())
}

/// Writes a game's note. [`sync`] sends it.
pub fn write(db: &Db, shop: &str, object_id: &str, text: &str) -> hydra_db::Result<()> {
    let text: String = text.trim().chars().take(MAX_LENGTH).collect();
    if text == of(db, shop, object_id) {
        return Ok(());
    }
    let note = Note {
        text,
        updated_at: now_iso(),
        // custom games stay on this computer
        pending: shop != "custom",
    };
    keep(db, &game_key(shop, object_id), note)
}

/// Signing out: the notes belong to the account that leaves.
pub fn forget(db: &Db) {
    for key in read(db).into_keys() {
        let _ = db.delete_in(SUBLEVEL, &key);
    }
    *notes() = None;
}

/// Sends the notes the server doesn't have, then takes its newer ones.
/// Whether something changed here.
pub fn sync(db: &Db, api: &HydraApi) -> bool {
    if !api.is_logged_in()
        // Hydra's own server has no notes
        || crate::own_server::saved().is_none() && !crate::own_server::overridden()
        || crate::test_mode::skip("game notes (PUT /profile/notes/…)")
    {
        return false;
    }
    let options = || Options {
        needs_auth: true,
        timeout: Some(crate::game_requests::TIMEOUT),
    };
    for (key, note) in read(db).into_iter().filter(|(_, note)| note.pending) {
        let Some((shop, object_id)) = key.split_once(':') else {
            continue;
        };
        let body = json!({ "text": note.text, "updatedAt": note.updated_at });
        match api.put(
            &format!("/profile/notes/{shop}/{object_id}"),
            &body,
            options(),
        ) {
            Ok(_) => {
                // written again meanwhile: that one still has to go
                if read(db).get(&key) == Some(&note) {
                    let sent = Note {
                        pending: false,
                        ..note
                    };
                    let _ = keep(db, &key, sent);
                }
            }
            Err(error) => {
                log::info!("[notes] {key} waits: {error}");
                return false;
            }
        }
    }
    match api.get("/profile/notes", &[], options()) {
        Ok(Value::Array(remote)) => merge(db, &remote),
        Ok(_) => false,
        Err(error) => {
            log::info!("[notes] not read: {error}");
            false
        }
    }
}

/// Keeps the server's notes that are later than those here.
fn merge(db: &Db, remote: &[Value]) -> bool {
    let here = read(db);
    let mut changed = false;
    for item in remote {
        let word = |key: &str| item.get(key).and_then(Value::as_str);
        let (Some(shop), Some(object_id), Some(text), Some(updated_at)) = (
            word("shop"),
            word("objectId"),
            word("text"),
            word("updatedAt"),
        ) else {
            continue;
        };
        let key = game_key(shop, object_id);
        let theirs = Note {
            text: text.to_string(),
            updated_at: updated_at.to_string(),
            pending: false,
        };
        let ours = here.get(&key);
        if ours.is_none_or(|ours| ours.at() < theirs.at()) {
            changed |= ours.is_none_or(|ours| ours.text != theirs.text);
            let _ = keep(db, &key, theirs);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_note_wins() {
        let folder = std::env::temp_dir().join(format!("hydra-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let db = Db::open(&folder).unwrap();
        assert_eq!(of(&db, "steam", "1"), "");
        write(&db, "steam", "1", "  room 14\n").unwrap();
        assert_eq!(of(&db, "steam", "1"), "room 14");
        assert!(read(&db)["steam:1"].pending);
        write(&db, "custom", "2", "here only").unwrap();
        assert!(!read(&db)["custom:2"].pending);

        let note = |id: &str, text: &str, at: &str| json!({ "shop": "steam", "objectId": id, "text": text, "updatedAt": at });
        // an older one from the phone, and one for another game
        assert!(merge(
            &db,
            &[
                note("1", "old", "2020-01-01T00:00:00.000Z"),
                note("3", "phone", "2026-01-01T00:00:00.000Z"),
            ]
        ));
        assert_eq!(of(&db, "steam", "1"), "room 14");
        assert_eq!(of(&db, "steam", "3"), "phone");
        // emptied elsewhere, later
        assert!(merge(&db, &[note("1", "", "2999-01-01T00:00:00.000Z")]));
        assert_eq!(of(&db, "steam", "1"), "");
        assert!(!read(&db)["steam:1"].pending);
        // nothing new
        assert!(!merge(
            &db,
            &[note("3", "phone", "2026-01-01T00:00:00.000Z")]
        ));
        // read again from the disk
        assert_eq!(read(&db)["steam:3"].text, "phone");
        forget(&db);
        assert_eq!(of(&db, "steam", "3"), "");
        assert!(read(&db).is_empty());
        drop(db);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
