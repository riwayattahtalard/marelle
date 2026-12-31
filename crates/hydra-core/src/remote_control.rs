//! Dev-OS fork: the phones that may ask this PC to do something, and the
//! orders they send through the player's own server (`server/src/devices.ts`).
//!
//! This PC decides: nothing is followed unless the player turned it on here,
//! for that phone, and only what [`Action`] names exists. The server gives an
//! order once, within a minute.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::{ApiError, HydraApi, Options};

const FILE: &str = "remote-control.json";

/// What the player chose on this PC.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub on: bool,
    /// The ids of the phones that may
    pub phones: Vec<String>,
}

impl Choice {
    pub fn allows(&self, phone: &str) -> bool {
        self.on && self.phones.iter().any(|id| id == phone)
    }

    pub fn allow(&mut self, phone: &str, yes: bool) {
        self.phones.retain(|id| id != phone);
        if yes {
            self.phones.push(phone.to_string());
        }
    }

    /// Off when the file is missing or can't be read.
    pub fn load(folder: &Path) -> Self {
        std::fs::read(folder.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> std::io::Result<()> {
        std::fs::write(folder.join(FILE), serde_json::to_vec_pretty(self)?)
    }
}

/// The folder of [`Choice`].
pub fn folder() -> Option<PathBuf> {
    hydra_db::paths::native_user_data()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub shop: String,
    pub object_id: String,
}

impl Game {
    pub fn key(&self) -> String {
        format!("{}:{}", self.shop, self.object_id)
    }
}

/// All a phone can ask for. No path, no address, no command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Launch(Game),
    Close(Game),
    /// The game's exact name in Sunshine's list
    Stream(Game),
    Pause(Game),
    Resume(Game),
    First(Game),
    Cancel(Game),
    /// A port of the catalog
    Install(Game),
    /// Of "Updates ready": its slug
    Update(String),
    UpdateAll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub id: String,
    pub from: String,
    pub action: Action,
}

fn order(answer: &Value) -> Option<Order> {
    let text = |key: &str| {
        answer
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty() && !text.contains(['/', '\\']))
            .map(str::to_string)
    };
    let game = || {
        Some(Game {
            shop: text("shop")?,
            object_id: text("objectId")?,
        })
    };
    let action = match text("action")?.as_str() {
        "launch" => Action::Launch(game()?),
        "close" => Action::Close(game()?),
        "stream" => Action::Stream(game()?),
        "download-pause" => Action::Pause(game()?),
        "download-resume" => Action::Resume(game()?),
        "download-first" => Action::First(game()?),
        "download-cancel" => Action::Cancel(game()?),
        "install" => Action::Install(game()?),
        "update" => Action::Update(game()?.object_id),
        "update-all" => Action::UpdateAll,
        _ => return None,
    };
    Some(Order {
        id: text("id")?,
        from: text("from")?,
        action,
    })
}

/// How an order ended. The word says why, for the phone to put in its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Done(Option<String>),
    Refused(&'static str),
    Failed(&'static str),
}

/// Takes the order the server told about: `None` when it is too late, taken
/// already, or not one this app knows (which is then answered).
pub fn take(api: &HydraApi, id: &str) -> Result<Option<Order>, ApiError> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Ok(None);
    }
    let answer = api.post(
        &format!("/profile/commands/{id}/take"),
        &json!({}),
        Options::default(),
    )?;
    let order = order(&answer);
    if order.is_none() {
        settle(api, id, &End::Refused("unknown"))?;
    }
    Ok(order)
}

pub fn settle(api: &HydraApi, id: &str, end: &End) -> Result<(), ApiError> {
    let (state, reason) = match end {
        End::Done(more) => ("done", more.as_deref()),
        End::Refused(why) => ("refused", Some(*why)),
        End::Failed(why) => ("failed", Some(*why)),
    };
    api.put(
        &format!("/profile/commands/{id}"),
        &json!({ "state": state, "reason": reason }),
        Options::default(),
    )
    .map(drop)
}

/// Tells the server what the player chose, the games that can be started and
/// the hours their stories last (a server older than 0.7.0 leaves those aside).
pub fn describe(
    api: &HydraApi,
    choice: &Choice,
    games: Option<&[String]>,
    stories: &BTreeMap<String, f64>,
) -> Result<(), ApiError> {
    let mut body = json!({ "remote": choice.on, "allowed": choice.phones });
    if let Some(games) = games {
        // the names of the games are nobody's business while it is off
        body["games"] = if choice.on { json!(games) } else { json!([]) };
        if choice.on && !stories.is_empty() {
            body["stories"] = json!(stories);
        }
    }
    api.put("/profile/devices/mine", &body, Options::default())
        .map(drop)
}

pub fn tell(api: &HydraApi, state: &Value) -> Result<(), ApiError> {
    api.put("/profile/devices/mine/state", state, Options::default())
        .map(drop)
}

/// A device of the account, as the settings show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub phone: bool,
    /// The server's page in a browser, never "open" as the app is.
    pub web: bool,
    pub online: bool,
    pub mine: bool,
}

pub fn devices(api: &HydraApi) -> Result<Vec<Device>, ApiError> {
    let answer = api.get("/profile/devices", &[], Options::default())?;
    let flag = |device: &Value, key: &str| device.get(key).and_then(Value::as_bool) == Some(true);
    let text = |device: &Value, key: &str| {
        device
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Ok(answer
        .as_array()
        .into_iter()
        .flatten()
        .map(|device| Device {
            id: text(device, "id"),
            name: text(device, "name"),
            phone: text(device, "kind") == "phone",
            web: text(device, "version") == "web",
            online: flag(device, "online"),
            mine: flag(device, "mine"),
        })
        .collect())
}

pub fn remove(api: &HydraApi, id: &str) -> Result<(), ApiError> {
    api.delete(&format!("/profile/devices/{id}"), Options::default())
        .map(drop)
}

/// What the QR code says: the server, and a code good once for two minutes.
pub fn pairing(api: &HydraApi, address: &str) -> Result<String, ApiError> {
    let answer = api.post("/auth/pair", &json!({}), Options::default())?;
    let code = answer
        .get("code")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Ok(format!("marelle-pair:{code}@{address}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_named_actions_become_orders() {
        let said = |action: &str, object_id: Value| {
            order(&json!({ "id": "a", "from": "p", "action": action, "shop": "steam", "objectId": object_id }))
                .map(|o| o.action)
        };
        let portal = Game {
            shop: "steam".into(),
            object_id: "400".into(),
        };
        assert_eq!(said("launch", json!("400")), Some(Action::Launch(portal)));
        assert_eq!(
            said("update", json!("dusk")),
            Some(Action::Update("dusk".into()))
        );
        assert_eq!(said("update-all", Value::Null), Some(Action::UpdateAll));
        for (action, id) in [
            ("run", json!("400")),
            ("launch", Value::Null),
            ("launch", json!("")),
            ("launch", json!("..\\calc.exe")),
            ("install", json!("https://example.org")),
        ] {
            assert_eq!(said(action, id), None, "{action}");
        }
    }

    #[test]
    fn off_and_nobody_until_the_player_says_so() {
        let folder = std::env::temp_dir().join(format!("remote-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut choice = Choice::load(&folder);
        assert!(!choice.on && choice.phones.is_empty());
        choice.allow("p1", true);
        choice.allow("p1", true);
        assert!(!choice.allows("p1"));
        choice.on = true;
        assert!(choice.allows("p1") && !choice.allows("p2"));
        choice.save(&folder).unwrap();
        assert_eq!(Choice::load(&folder), choice);
        choice.allow("p1", false);
        assert!(!choice.allows("p1"));
        std::fs::write(folder.join(FILE), "{").unwrap();
        assert_eq!(Choice::load(&folder), Choice::default());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
