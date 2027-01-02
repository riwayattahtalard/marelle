//! Dev-OS fork: the phones that may ask this PC to do something, and the
//! orders they send through the player's own server (`server/src/devices.ts`).
//!
//! This PC decides: nothing is followed unless the player turned it on here,
//! for that phone, and only what [`Action`] names exists. The server gives an
//! order once, within a minute.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
    /// They may also put this PC to sleep, turn it off and wake it
    pub power: bool,
    /// The player's other PCs aren't told what is installed here
    pub hide_games: bool,
    /// They may copy the games that are here, and install ports
    pub pcs: bool,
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

    /// Whether this order may be followed, whoever the server says sent it.
    pub fn accepts(&self, order: &Order) -> bool {
        let between = matches!(order.action, Action::Share(_) | Action::Install(_));
        if order.pc {
            self.pcs && between
        } else {
            self.allows(&order.from) && !matches!(order.action, Action::Share(_))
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

/// All a phone can ask for, and another PC ([`Choice::accepts`]). No path, no address, no command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Launch(Game),
    Close(Game),
    /// Put on hold where it is, and resumed
    Hold(Game),
    Unhold(Game),
    /// A screenshot, or the last seconds, of the game in front
    Screenshot,
    Clip,
    /// The game's exact name in Sunshine's list
    Stream(Game),
    Pause(Game),
    Resume(Game),
    First(Game),
    Cancel(Game),
    /// What this PC's own sources have of a game
    Versions(Game),
    /// One of those versions, by the id this PC gave it
    Download(Game, String),
    /// A port of the catalog
    Install(Game),
    /// Of "Updates ready": its slug
    Update(String),
    UpdateAll,
    /// Lend the game to the PC that asks, which copies it over the network
    Share(Game),
    Suspend,
    PowerOff,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub id: String,
    pub from: String,
    /// Sent by another PC, not by a phone
    pub pc: bool,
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
        "hold" => Action::Hold(game()?),
        "unhold" => Action::Unhold(game()?),
        "screenshot" => Action::Screenshot,
        "clip" => Action::Clip,
        "stream" => Action::Stream(game()?),
        "download-pause" => Action::Pause(game()?),
        "download-resume" => Action::Resume(game()?),
        "download-first" => Action::First(game()?),
        "download-cancel" => Action::Cancel(game()?),
        "versions" => Action::Versions(game()?),
        "download" => Action::Download(
            game()?,
            text("version").filter(|id| id.bytes().all(|b| b.is_ascii_hexdigit()))?,
        ),
        "install" => Action::Install(game()?),
        "update" => Action::Update(game()?.object_id),
        "update-all" => Action::UpdateAll,
        "share" => Action::Share(game()?),
        "suspend" => Action::Suspend,
        "power-off" => Action::PowerOff,
        _ => return None,
    };
    Some(Order {
        id: text("id")?,
        from: text("from")?,
        pc: answer.get("pc").and_then(Value::as_bool) == Some(true),
        action,
    })
}

/// A version of a game this PC can download, as the phone shows it: never its
/// link.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Version {
    pub id: String,
    pub title: String,
    pub source: String,
    pub size: String,
    pub date: String,
    /// The name of what downloads it
    pub way: String,
    /// There is room for it here
    pub fits: bool,
}

/// The same for as long as the source lists this version.
pub fn version_id(option: &Value) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(option.get("id").map(Value::to_string).unwrap_or_default());
    hash.update(option.get("uris").map(Value::to_string).unwrap_or_default());
    hash.finalize()[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// How an order ended. The word says why, for the phone to put in its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Done(Option<String>),
    Versions(Vec<Version>),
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
        End::Versions(_) => ("done", None),
        End::Refused(why) => ("refused", Some(*why)),
        End::Failed(why) => ("failed", Some(*why)),
    };
    let mut body = json!({ "state": state, "reason": reason });
    if let End::Versions(versions) = end {
        body["versions"] = json!(versions);
    }
    api.put(
        &format!("/profile/commands/{id}"),
        &body,
        Options::default(),
    )
    .map(drop)
}

/// What this PC says of itself. An older server leaves aside what it doesn't
/// know: the stories before 0.7.0, the sizes and the cards before 0.8.0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// The games that can be started and their bytes, 0 when unknown
    pub games: BTreeMap<String, u64>,
    /// The hours their stories last
    pub stories: BTreeMap<String, f64>,
    /// The network cards that can wake it: `aa:bb:cc:dd:ee:ff`
    pub macs: Vec<String>,
    /// The games another PC may copy, all of them among `games`
    pub lent: Vec<String>,
    pub last: Option<Last>,
}

/// The last game played on a PC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    /// `shop:id`
    pub game: String,
    /// When it was started or closed, in milliseconds
    pub at: i64,
    pub playing: bool,
}

pub fn describe(api: &HydraApi, choice: &Choice, told: &Told) -> Result<(), ApiError> {
    let power = choice.on && choice.power;
    let mut body = json!({
        "remote": choice.on,
        "allowed": choice.phones,
        // the phones learn the games only while they may do something with them
        "games": if choice.on { told.games.keys().collect() } else { Vec::new() },
        "installed": if choice.hide_games { json!({}) } else { json!(told.games) },
        "power": power,
        "pcs": choice.pcs,
        "lent": if choice.pcs { told.lent.as_slice() } else { &[] },
        "last": if choice.hide_games { None } else { told.last.as_ref() },
        "macs": if power { told.macs.as_slice() } else { &[] },
    });
    if choice.on && !told.stories.is_empty() {
        body["stories"] = json!(told.stories);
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
    /// The games of a PC, by `shop:id`, and their bytes (0: unknown)
    pub installed: BTreeMap<String, u64>,
    /// It takes the orders of the other PCs
    pub pcs: bool,
    /// The games it lets them copy
    pub lent: Vec<String>,
    pub last: Option<Last>,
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
            installed: device
                .get("installed")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(key, bytes)| (key.clone(), bytes.as_u64().unwrap_or(0)))
                .collect(),
            pcs: flag(device, "pcs"),
            lent: device
                .get("lent")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|key| key.as_str().map(str::to_string))
                .collect(),
            last: device
                .get("last")
                .and_then(|last| Last::deserialize(last).ok()),
        })
        .collect())
}

/// What another PC answered, when it did what it was asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Done(Option<String>),
    /// Refused or failed: the word says why
    No(String),
}

/// This PC asks another one of the account, and waits for its answer. On a
/// worker.
pub fn ask(api: &HydraApi, pc: &str, action: &str, game: &Game) -> Result<Reply, ApiError> {
    const WAIT: Duration = Duration::from_secs(90);
    let id = uuid::Uuid::new_v4().to_string();
    let order =
        json!({ "id": id, "action": action, "shop": game.shop, "objectId": game.object_id });
    let mut said = api.post(
        &format!("/profile/devices/{pc}/commands"),
        &order,
        Options::default(),
    )?;
    let until = Instant::now() + WAIT;
    loop {
        let reason = || {
            said.get("reason")
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        match said
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "done" => return Ok(Reply::Done(reason())),
            "waiting" | "taken" if Instant::now() < until => {}
            "waiting" | "taken" | "expired" => return Ok(Reply::No("late".into())),
            _ => return Ok(Reply::No(reason().unwrap_or_default())),
        }
        std::thread::sleep(Duration::from_millis(700));
        said = api.get(&format!("/profile/commands/{id}"), &[], Options::default())?;
    }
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
        assert_eq!(said("power-off", Value::Null), Some(Action::PowerOff));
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
    fn a_download_names_a_version_and_nothing_else() {
        let said = |version: Value| {
            order(&json!({ "id": "a", "from": "p", "action": "download", "shop": "steam", "objectId": "400", "version": version }))
                .map(|o| o.action)
        };
        assert!(matches!(said(json!("0a1b")), Some(Action::Download(_, id)) if id == "0a1b"));
        for wrong in [
            Value::Null,
            json!(""),
            json!("magnet:?xt"),
            json!("https://a.b/c"),
        ] {
            assert_eq!(said(wrong.clone()), None, "{wrong}");
        }
    }

    #[test]
    fn a_pc_asks_for_a_game_or_a_port_only() {
        let from = |pc: bool, action: &str| {
            order(&json!({ "id": "a", "from": "p", "pc": pc, "action": action, "shop": "steam", "objectId": "400" }))
                .unwrap()
        };
        let mut choice = Choice {
            on: true,
            phones: vec!["p".into()],
            power: true,
            ..Choice::default()
        };
        assert!(choice.accepts(&from(false, "launch")));
        assert!(!choice.accepts(&from(false, "share")));
        assert!(!choice.accepts(&from(true, "share")));
        choice.pcs = true;
        assert!(choice.accepts(&from(true, "share")) && choice.accepts(&from(true, "install")));
        for action in ["launch", "close", "versions", "power-off", "update-all"] {
            assert!(!choice.accepts(&from(true, action)), "{action}");
        }
        assert!(!choice.accepts(&from(false, "share")));
    }

    #[test]
    fn off_and_nobody_until_the_player_says_so() {
        let folder = std::env::temp_dir().join(format!("remote-control-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let mut choice = Choice::load(&folder);
        assert!(!choice.on && !choice.power && choice.phones.is_empty());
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
