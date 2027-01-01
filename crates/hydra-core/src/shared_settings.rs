//! Dev-OS fork: the settings that are the same on all of a player's PCs, kept
//! on the own server. What was last agreed on is remembered here
//! (`sharedSettings`): a setting that differs from it was changed on this PC
//! and goes up; the latest choice wins. Folders, keys, startup, the screen and
//! the power of a PC never leave it: only what [`SHARED`] names does.

use std::collections::{BTreeMap, HashMap};

use hydra_db::Db;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{HydraApi, Options};
use crate::library::parse_iso_millis;
use crate::library_actions::now_iso;

const SUBLEVEL: &str = "sharedSettings";
/// A PC that joins has made no choice yet: what the server has wins.
const JOINING: &str = "1970-01-02T00:00:00.000Z";
/// Under what the server takes.
const LONGEST: usize = 90_000;

/// Those of the preferences.
pub const SHARED: [&str; 27] = [
    "language",
    "breakReminderMinutes",
    "achievementNotificationsEnabled",
    "achievementCustomNotificationsEnabled",
    "achievementCustomNotificationPosition",
    "downloadNotificationsEnabled",
    "repackUpdatesNotificationsEnabled",
    "friendRequestNotificationsEnabled",
    "friendStartGameNotificationsEnabled",
    "chatMessageNotificationsEnabled",
    "leaderboardDropNotificationsEnabled",
    "leaderboardSlamEnabled",
    "extractFilesByDefault",
    "deleteArchiveFilesAfterExtractionByDefault",
    "enableNewDownloadOptionsBadges",
    "hideSteamLibraryBadges",
    "hideEpicLibraryBadges",
    "hideLibraryGameBadges",
    "hideLibraryClassicsBadges",
    "hideClassicsBookmark",
    "classicsUseHeroLayout",
    "disableNsfwAlert",
    "autoplayGameTrailers",
    "autoplayAnimatedArtwork",
    "bigPictureSoundsEnabled",
    "launchToLibraryPage",
    "bigPictureLaunchToLibraryPage",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub value: Value,
    pub updated_at: String,
}

impl Setting {
    fn at(&self) -> i64 {
        parse_iso_millis(&self.updated_at).unwrap_or(0)
    }
}

pub type Settings = BTreeMap<String, Setting>;

fn kept(db: &Db) -> HashMap<String, Setting> {
    db.entries(SUBLEVEL)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// Both sides agree on it from now on.
pub fn keep(db: &Db, name: &str, setting: &Setting) {
    if let Err(error) = db.put_in(SUBLEVEL, name, setting) {
        log::warn!("[shared-settings] {name} not kept: {error}");
    }
}

/// Another account, or the player stopped sharing: joining starts again.
pub fn forget(db: &Db) {
    for name in kept(db).into_keys() {
        let _ = db.delete_in(SUBLEVEL, &name);
    }
}

/// What was chosen here since the last agreement.
fn chosen(kept: &HashMap<String, Setting>, here: &Map<String, Value>, now: &str) -> Settings {
    here.iter()
        .filter(|(_, value)| value.to_string().len() <= LONGEST)
        .filter_map(|(name, value)| {
            let updated_at = match kept.get(name) {
                Some(known) if known.value == *value => return None,
                Some(_) => now,
                None if value.is_null() => return None,
                None => JOINING,
            };
            let setting = Setting {
                value: value.clone(),
                updated_at: updated_at.into(),
            };
            Some((name.clone(), setting))
        })
        .collect()
}

/// Of the server's answer, what this PC has to take or remember. Names it
/// doesn't know (a newer version's) are left alone.
fn news(kept: &HashMap<String, Setting>, sent: &Settings, answer: Settings) -> Settings {
    answer
        .into_iter()
        .filter(|(name, theirs)| {
            sent.contains_key(name)
                || kept
                    .get(name)
                    .is_none_or(|known| known.at() < theirs.at() || known.value != theirs.value)
        })
        .collect()
}

/// Sends what changed here (`here`: every shared setting and its value, null
/// when it was never chosen) and returns what stands now, to be applied then
/// given to [`keep`].
pub fn sync(db: &Db, api: &HydraApi, here: &Map<String, Value>) -> Option<Settings> {
    if !api.is_logged_in()
        // Hydra's own server has none
        || crate::own_server::saved().is_none() && !crate::own_server::overridden()
        || crate::test_mode::skip("shared settings (PUT /profile/app-settings)")
    {
        return None;
    }
    let options = || Options {
        needs_auth: true,
        timeout: Some(crate::game_requests::TIMEOUT),
    };
    let known = kept(db);
    let mut sent = chosen(&known, here, &now_iso());
    let path = "/profile/app-settings";
    let answer = if sent.is_empty() {
        api.get(path, &[], options())
    } else {
        api.put(path, &json!({ "settings": sent }), options())
    };
    let answer: Settings = match answer.map(serde_json::from_value) {
        Ok(Ok(answer)) => answer,
        Ok(Err(error)) => {
            log::warn!("[shared-settings] unreadable: {error}");
            return None;
        }
        Err(error) => {
            // a server older than 0.9.0 has no such route
            log::info!("[shared-settings] later: {error}");
            return None;
        }
    };
    sent.retain(|name, _| answer.contains_key(name));
    let mut news = news(&known, &sent, answer);
    news.retain(|name, _| here.contains_key(name));
    Some(news)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setting(value: Value, updated_at: &str) -> Setting {
        Setting {
            value,
            updated_at: updated_at.into(),
        }
    }

    #[test]
    fn a_change_here_goes_up_and_a_pc_that_joins_asks_first() {
        let kept = HashMap::from([
            ("a".to_string(), setting(json!(1), "2026-01-01T00:00:00Z")),
            ("b".to_string(), setting(json!(1), "2026-01-01T00:00:00Z")),
        ]);
        let here = json!({"a": 1, "b": 2, "c": true, "d": null});
        let now = "2026-02-01T00:00:00Z";
        let up = chosen(&kept, here.as_object().unwrap(), now);
        assert_eq!(up.keys().collect::<Vec<_>>(), ["b", "c"]);
        assert_eq!(up["b"].updated_at, now);
        assert_eq!(up["c"].updated_at, JOINING);
        // back to nothing is a choice too
        let here = json!({"a": null});
        let up = chosen(&kept, here.as_object().unwrap(), now);
        assert_eq!(up["a"].value, Value::Null);
    }

    #[test]
    fn only_what_is_new_is_taken() {
        let old = setting(json!(1), "2026-01-01T00:00:00Z");
        let kept = HashMap::from([
            ("same".to_string(), old.clone()),
            ("later".to_string(), old.clone()),
        ]);
        let later = setting(json!(5), "2026-03-01T00:00:00Z");
        let answer = Settings::from([
            ("same".into(), old),
            ("later".into(), later.clone()),
            ("new".into(), later),
        ]);
        let taken = news(&kept, &Settings::new(), answer);
        assert_eq!(taken.keys().collect::<Vec<_>>(), ["later", "new"]);
    }

    #[test]
    fn nothing_of_this_pc_alone_is_shared() {
        for name in SHARED {
            let low = name.to_lowercase();
            for word in ["path", "token", "key", "startup", "speed", "director"] {
                assert!(!low.contains(word), "{name}");
            }
        }
    }
}
