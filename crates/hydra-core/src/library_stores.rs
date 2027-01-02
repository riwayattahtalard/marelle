//! Dev-OS fork: the games that came with a linked account (Steam, Epic, GOG)
//! or that another store installed here (`pc_stores`).
//! Each account is a category of the library, whose id stands where a
//! collection's does (`store:steam`), and its games can be left out of the
//! rest of the library.

use serde_json::Value;

use crate::library::{LibraryGame, Presentation};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Store {
    Steam,
    Epic,
    Gog,
    Xbox,
    Ubisoft,
    Ea,
    BattleNet,
    Amazon,
    Itch,
}

impl Store {
    pub const ALL: [Store; 9] = [
        Store::Steam,
        Store::Epic,
        Store::Gog,
        Store::Xbox,
        Store::Ubisoft,
        Store::Ea,
        Store::BattleNet,
        Store::Amazon,
        Store::Itch,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Store::Steam => "steam",
            Store::Epic => "epic",
            Store::Gog => "gog",
            Store::Xbox => "xbox",
            Store::Ubisoft => "ubisoft",
            Store::Ea => "ea",
            Store::BattleNet => "battlenet",
            Store::Amazon => "amazon",
            Store::Itch => "itch",
        }
    }

    /// The category's id.
    pub fn id(self) -> &'static str {
        match self {
            Store::Steam => "store:steam",
            Store::Epic => "store:epic",
            Store::Gog => "store:gog",
            Store::Xbox => "store:xbox",
            Store::Ubisoft => "store:ubisoft",
            Store::Ea => "store:ea",
            Store::BattleNet => "store:battlenet",
            Store::Amazon => "store:amazon",
            Store::Itch => "store:itch",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Store::Steam => "Steam",
            Store::Epic => "Epic",
            Store::Gog => "GOG",
            Store::Xbox => "Xbox",
            Store::Ubisoft => "Ubisoft",
            Store::Ea => "EA",
            Store::BattleNet => "Battle.net",
            Store::Amazon => "Amazon Games",
            Store::Itch => "itch.io",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }

    fn gave(self, game: &LibraryGame) -> bool {
        match self {
            Store::Steam => game.get("hasActiveSteamImport") == Some(&Value::Bool(true)),
            Store::Epic => game.shop() == "epic" && game.flag("hasActiveEpicImport"),
            Store::Gog => game.str("gogId").is_some_and(|id| !id.is_empty()),
            _ => game.str("pcStore") == Some(self.key()),
        }
    }

    /// One of the game's copies came with this account.
    pub fn holds(self, row: &Presentation) -> bool {
        row.members
            .iter()
            .any(|game| !game.flag("isDeleted") && self.gave(game))
    }
}

/// The accounts that have games here, with how many.
pub fn filled<'a>(rows: impl Iterator<Item = &'a Presentation> + Clone) -> Vec<(Store, usize)> {
    Store::ALL
        .into_iter()
        .map(|store| (store, rows.clone().filter(|row| store.holds(row)).count()))
        .filter(|(_, count)| *count > 0)
        .collect()
}

/// Whether the library shows the row. A game that a shown account has too
/// stays, and `open`, the category being looked at, always shows its games.
pub fn shown(row: &Presentation, hidden: &[Store], open: Option<Store>) -> bool {
    if hidden.is_empty() {
        return true;
    }
    let mut stores = Store::ALL.into_iter().filter(|s| s.holds(row)).peekable();
    stores.peek().is_none() || stores.any(|s| !hidden.contains(&s) || open == Some(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(copies: &[Value]) -> Presentation {
        let members: Vec<LibraryGame> = copies
            .iter()
            .map(|v| LibraryGame(v.as_object().unwrap().clone().into()))
            .collect();
        Presentation {
            game: members[0].clone(),
            members,
            operational: 0,
            catalogue_shop: "steam".into(),
            catalogue_object_id: "1".into(),
        }
    }

    #[test]
    fn a_hidden_account_takes_only_its_own_games_away() {
        let steam = json!({ "shop": "steam", "hasActiveSteamImport": true });
        let epic = json!({ "shop": "epic", "hasActiveEpicImport": true });
        let gog = json!({ "shop": "steam", "gogId": "10" });
        let xbox = json!({ "shop": "steam", "pcStore": "xbox" });
        assert!(Store::Xbox.holds(&row(std::slice::from_ref(&xbox))));
        assert!(!Store::Ea.holds(&row(&[xbox])));
        let own = json!({ "shop": "steam", "hasActiveSteamImport": false });
        let rom = json!({ "shop": "launchbox" });
        let gone = json!({ "shop": "steam", "hasActiveSteamImport": true, "isDeleted": true });
        let rows = [
            row(std::slice::from_ref(&steam)),
            row(&[epic.clone(), steam.clone()]),
            row(&[gog]),
            row(std::slice::from_ref(&own)),
            row(&[rom]),
            row(&[own, gone]),
        ];
        let seen = |hidden: &[Store], open| -> Vec<usize> {
            (0..rows.len())
                .filter(|&i| shown(&rows[i], hidden, open))
                .collect()
        };
        assert_eq!(
            filled(rows.iter()),
            [(Store::Steam, 2), (Store::Epic, 1), (Store::Gog, 1)]
        );
        assert_eq!(seen(&[], None), [0, 1, 2, 3, 4, 5]);
        assert_eq!(seen(&[Store::Steam], None), [1, 2, 3, 4, 5]);
        assert_eq!(
            seen(&[Store::Steam], Some(Store::Steam)),
            [0, 1, 2, 3, 4, 5]
        );
        assert_eq!(seen(&Store::ALL, None), [3, 4, 5]);
    }

    #[test]
    fn ids_come_back() {
        for store in Store::ALL {
            assert_eq!(Store::parse(store.id()), Some(store));
            assert_eq!(Store::from_key(store.key()), Some(store));
            assert_eq!(crate::smart_shelves::Shelf::parse(store.id()), None);
        }
        assert_eq!(Store::parse("steam"), None);
    }
}
