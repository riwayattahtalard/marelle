//! Games of another store (Xbox, Ubisoft, GOG…) that the catalogue has no page
//! for. They are kept as custom games, each PC with its own id, and every PC
//! reads its stores by itself: the account's custom games leave them out, or
//! another PC would show them twice and lose them when this one forgets its
//! store. Dev-OS fork.

use hydra_db::{Db, keys};
use serde_json::{Map, Value, json};

use crate::library_actions::with_write_lock;
use crate::scan::{CustomGameError, put_custom_game};

/// The record field of a GOG game, and of one of the other stores.
pub const GOG: &str = "gogId";
pub const PC_STORE: &str = "pcStore";

/// Whether a store put this game here.
pub fn is_one(game: &Map<String, Value>) -> bool {
    [GOG, PC_STORE].iter().any(|field| {
        game.get(*field)
            .and_then(Value::as_str)
            .is_some_and(|value| !value.is_empty())
    })
}

/// Adds an installed game as a custom one that is the store's from its first
/// write on. `field` is [`GOG`] or [`PC_STORE`]. Returns the objectId.
pub fn add(
    db: &Db,
    title: &str,
    program: &str,
    (field, value): (&str, &str),
) -> Result<String, CustomGameError> {
    with_write_lock(|| {
        let text =
            |game: &Map<String, Value>, field: &str| game.get(field)?.as_str().map(String::from);
        let known = db
            .entries::<Map<String, Value>>(keys::GAMES)
            .unwrap_or_default();
        if known.iter().any(|(_, game)| {
            text(game, "executablePath").as_deref() == Some(program)
                && game.get("isDeleted").and_then(Value::as_bool) != Some(true)
        }) {
            return Err(CustomGameError::Duplicate);
        }
        let object_id = uuid::Uuid::new_v4().to_string();
        put_custom_game(db, &object_id, title, Some(program), None)?;
        let key = keys::game("custom", &object_id);
        let mut game: Map<String, Value> = db.get_in(keys::GAMES, &key).unwrap_or_default();
        game.insert(field.into(), json!(value));
        db.put_in(keys::GAMES, &key, &game)
            .map_err(|error| CustomGameError::Db(error.to_string()))?;
        Ok(object_id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_game_is_told_from_one_added_by_hand() {
        let game = |value: Value| value.as_object().unwrap().clone();
        assert!(is_one(&game(json!({ "pcStore": "xbox" }))));
        assert!(is_one(&game(json!({ "gogId": "10" }))));
        assert!(!is_one(&game(json!({ "gogId": null, "pcStore": "" }))));
        assert!(!is_one(&game(json!({ "title": "Mine" }))));
    }

    #[test]
    fn a_store_game_is_marked_at_once_and_added_once() {
        let folder = std::env::temp_dir().join(format!("store-games-{}", uuid::Uuid::new_v4()));
        let db = Db::open(&folder).unwrap();
        let add = || add(&db, "Forza", "C:\\Forza\\forza.exe", (PC_STORE, "xbox"));
        let id = add().unwrap();
        let game: Map<String, Value> = db.get_in(keys::GAMES, &keys::game("custom", &id)).unwrap();
        assert!(is_one(&game));
        assert_eq!(game["executablePath"], "C:\\Forza\\forza.exe");
        assert_eq!(add().unwrap_err(), CustomGameError::Duplicate);
        drop(db);
        let _ = std::fs::remove_dir_all(folder);
    }
}
