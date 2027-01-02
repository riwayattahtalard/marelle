//! Dev-OS fork: the games that Xbox (Game Pass included), Ubisoft Connect,
//! the EA app, Battle.net, Amazon Games and itch.io installed on this
//! computer, in the library.
//!
//! Off until the player turns it on. No account is asked: the stores' own
//! files and registry keys say what is here ([`hydra_core::pc_stores`]). Like
//! a GOG game, each goes in as the game of the same name in the catalogue;
//! `pcStore` and `pcStoreId` on its record say where it comes from, and
//! `pcStoreLaunch` how that store starts it (`hydra_launch::store_protocol`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use hydra_core::executables::{self, Scope};
use hydra_core::library::LibraryGame;
use hydra_core::library_actions::{add_to_library, update_game_record};
use hydra_core::library_stores::Store;
use hydra_core::pc_store_tables as tables;
use hydra_core::pc_stores::{self as stores, Found};
use hydra_core::store_games;
use hydra_db::keys;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::gog::{in_catalogue, names, plain, text};
use crate::marelle::say;
use crate::{app, ui_thread};

type Obj = Map<String, Value>;

const KEY: &str = "pc-stores";
/// How often what is installed is looked at again.
const EVERY: Duration = Duration::from_secs(10 * 60);

// ---- what is kept, what is shown ------------------------------------------

/// What the last reading gave.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// How many games of each store are in the library, by its key.
    pub counts: Vec<(String, usize)>,
    /// Those the catalogue doesn't know: added without a page.
    pub bare: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Shown {
    pub on: bool,
    pub synced_at: Option<i64>,
    pub report: Report,
    /// The catalogue couldn't be reached for some of them.
    #[serde(default)]
    pub offline: bool,
    /// Which game of how many is being placed.
    #[serde(skip)]
    pub busy: Option<(usize, usize)>,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// One reading at a time.
static READING: AtomicBool = AtomicBool::new(false);

fn shown_with<T>(f: impl FnOnce(&mut Shown) -> T) -> T {
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    f(shown.get_or_insert_with(|| {
        let mut kept: Shown = app::storage_get(KEY)
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        kept.on |= sample().is_some();
        kept
    }))
}

pub fn shown() -> Shown {
    shown_with(|s| s.clone())
}

fn show(f: impl FnOnce(&mut Shown) + Send + 'static) {
    shown_with(f);
    ui_thread::invoke(|cx| cx.refresh_windows());
}

fn keep() {
    let kept = serde_json::to_string(&shown()).unwrap_or_default();
    app::storage_set(KEY, &kept);
}

pub fn turn(on: bool) {
    show(move |s| s.on = on);
    keep();
    if on {
        read_now();
    }
}

pub fn read_now() {
    std::thread::spawn(read);
}

/// Reads what is installed and places it. On a worker.
fn read() {
    if READING.swap(true, Ordering::AcqRel) {
        return;
    }
    show(|s| s.busy = Some((0, 0)));
    let found = installed();
    let (report, offline) = place_all(&found);
    log::info!("[pc-stores] {} installed, {report:?}", found.len());
    show(move |s| {
        s.busy = None;
        s.offline = offline;
        s.report = report;
        s.synced_at = Some(chrono::Utc::now().timestamp_millis());
    });
    keep();
    READING.store(false, Ordering::Release);
    ui_thread::invoke(crate::shell::reload_library);
}

/// Once the app is up, then as long as it runs: the games installed or
/// removed with their store come and go by themselves.
pub fn follow_library() {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("pc-stores".into())
        .spawn(|| {
            let mut known: Option<Vec<Found>> = None;
            std::thread::sleep(Duration::from_secs(if sample().is_some() { 1 } else { 25 }));
            loop {
                if shown().on {
                    let found = installed();
                    if known.as_ref() != Some(&found) || shown().offline {
                        read();
                        known = Some(found);
                    }
                }
                std::thread::sleep(EVERY);
            }
        });
}

// ---- the library ----------------------------------------------------------

/// The library's records: by store and number, and by name.
struct Records {
    by_id: HashMap<(String, String), (String, bool)>,
    by_name: HashMap<String, String>,
}

impl Records {
    fn read() -> Self {
        let mut records = Records {
            by_id: HashMap::new(),
            by_name: HashMap::new(),
        };
        let games = app::db().entries::<Obj>(keys::GAMES).unwrap_or_default();
        for (key, game) in games {
            let deleted = game.get("isDeleted") == Some(&Value::Bool(true));
            if let (Some(store), Some(id)) = (text(&game, "pcStore"), text(&game, "pcStoreId")) {
                records
                    .by_id
                    .insert((store.into(), id.into()), (key.clone(), deleted));
            }
            // a console's version is another game
            if !deleted
                && text(&game, "shop") != Some("launchbox")
                && let Some(title) = text(&game, "title")
            {
                records.by_name.entry(plain(title)).or_insert(key);
            }
        }
        records
    }
}

/// The report, and whether the catalogue couldn't be asked for a game.
fn place_all(found: &[Found]) -> (Report, bool) {
    let (db, api) = (app::db(), app::api());
    let mut records = Records::read();
    let (mut report, mut offline) = (Report::default(), false);
    let mut placed: HashSet<String> = HashSet::new();
    for (at, game) in found.iter().enumerate() {
        let total = found.len();
        show(move |s| s.busy = Some((at, total)));
        let id = (game.store.key().to_string(), game.id.clone());
        let key = match records.by_id.get(&id) {
            // the player took it out of the library: it stays out
            Some((_, true)) => continue,
            Some((key, false)) => Some(key.clone()),
            None => names(&game.title)
                .iter()
                .find_map(|name| records.by_name.get(&plain(name)).cloned()),
        };
        let key = key.or_else(|| match in_catalogue(&game.title) {
            Ok(Some((object_id, title))) => {
                let key = keys::game("steam", &object_id);
                // deleted before the stores were read: it stays out as well
                if db.get_in::<Obj>(keys::GAMES, &key).is_some() {
                    return None;
                }
                let _ = super::game_assets::get_game_assets(&db, &api, "steam", &object_id, false);
                add_to_library(&db, &api, "steam", &object_id, &title, None).ok()?;
                Some(key)
            }
            Ok(None) => {
                let exe = game.programs.first()?.to_string_lossy();
                let store = (store_games::PC_STORE, game.store.key());
                let object_id = store_games::add(&db, &game.title, &exe, store).ok()?;
                report.bare.push(game.title.clone());
                Some(keys::game("custom", &object_id))
            }
            Err(()) => {
                offline = true;
                None
            }
        });
        // a game two stores have is the first one's
        let Some(key) = key.filter(|key| placed.insert(key.clone())) else {
            continue;
        };
        let game = Found {
            programs: programs(&key, game),
            ..game.clone()
        };
        let _ = update_game_record(&db, &key, |record| mark(record, &game));
        records.by_name.entry(plain(&game.title)).or_insert(key);
        match report.counts.iter_mut().find(|(store, _)| *store == id.0) {
            Some((_, count)) => *count += 1,
            None => report.counts.push((id.0, 1)),
        }
    }
    // gone since the last time
    let here: HashSet<(&str, &str)> = found
        .iter()
        .map(|game| (game.store.key(), game.id.as_str()))
        .collect();
    for ((store, id), (key, deleted)) in &records.by_id {
        if !deleted && !here.contains(&(store.as_str(), id.as_str())) {
            let _ = update_game_record(&db, key, forget_program);
        }
    }
    (report, offline)
}

/// The game's programs, the one the catalogue names first when the store
/// doesn't say which it is.
fn programs(key: &str, game: &Found) -> Vec<PathBuf> {
    let mut programs = game.programs.clone();
    if matches!(game.store, Store::Ubisoft | Store::BattleNet)
        && let Some(id) = key.strip_prefix("steam:")
        && let Some(known) = executables::fetch_game(&app::api(), "steam", id)
        && let Some(named) =
            executables::find_in_folder(&game.folder, &known, Scope::Installation, None)
    {
        programs.retain(|p| *p != named);
        programs.insert(0, named);
    }
    programs
}

fn path_of(game: &Obj, key: &str) -> Option<PathBuf> {
    text(game, key).map(PathBuf::from)
}

/// Writes on a game what its store knows of it. A program the player chose
/// is left alone.
fn mark(game: &mut Obj, found: &Found) {
    game.insert("pcStore".into(), json!(found.store.key()));
    game.insert("pcStoreId".into(), json!(found.id));
    match &found.page {
        Some(page) => game.insert("pcStorePage".into(), json!(page)),
        None => game.remove("pcStorePage"),
    };
    let program = path_of(game, "executablePath");
    let ours = program.is_some() && program == path_of(game, "pcStoreExecutable");
    if !ours && program.is_some_and(|p| p.exists()) {
        // a game the stores' reading added without a page: its program is ours
        let same = path_of(game, "executablePath").as_ref() == found.programs.first();
        if !same {
            return;
        }
    }
    let Some((first, others)) = found.programs.split_first() else {
        return;
    };
    forget_tracking(game);
    let exe = json!(first.to_string_lossy());
    if game.get("executablePath") != Some(&exe) {
        game.insert("executablePath".into(), exe.clone());
        let now = hydra_core::library_actions::now_iso();
        game.insert("executablePathUpdatedAt".into(), json!(now));
    }
    game.insert("pcStoreExecutable".into(), exe);
    match &found.launch {
        Some(launch) => game.insert("pcStoreLaunch".into(), json!(launch)),
        None => game.remove("pcStoreLaunch"),
    };
    // the other programs it may run as: the game's options show two of them
    let none = game
        .get("trackingExecutablePaths")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty);
    if none && !others.is_empty() {
        let others: Vec<_> = others.iter().take(2).map(|p| p.to_string_lossy()).collect();
        game.insert("pcStoreTracking".into(), json!(others));
        game.insert("trackingExecutablePaths".into(), json!(others));
    }
}

fn forget_tracking(game: &mut Obj) {
    if let Some(ours) = game.remove("pcStoreTracking")
        && game.get("trackingExecutablePaths") == Some(&ours)
    {
        game.insert("trackingExecutablePaths".into(), json!([]));
    }
}

/// The store removed the game: its program goes, the game and its hours stay.
fn forget_program(game: &mut Obj) {
    let program = path_of(game, "executablePath");
    if program.as_deref().is_none_or(Path::exists) || program != path_of(game, "pcStoreExecutable")
    {
        return;
    }
    game.insert("executablePath".into(), Value::Null);
    game.remove("pcStoreExecutable");
    game.remove("pcStoreLaunch");
    forget_tracking(game);
}

// ---- this computer --------------------------------------------------------

/// `HYDRA_DEV_STORES=<folder>`: a folder that stands for this computer's
/// drive, in test mode (`examples/seed_library.rs` of hydra-db makes one).
fn sample() -> Option<PathBuf> {
    hydra_core::test_mode::account_writes_blocked()
        .then(|| std::env::var_os("HYDRA_DEV_STORES"))?
        .map(PathBuf::from)
}

fn subfolders(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

/// Every game these stores have here, in an order that doesn't change.
fn installed() -> Vec<Found> {
    let sample = sample();
    let drives: Vec<PathBuf> = match &sample {
        Some(folder) => vec![folder.clone()],
        None => hydra_core::file_explorer::drives()
            .into_iter()
            .map(PathBuf::from)
            .collect(),
    };
    let mut found: Vec<Found> = drives
        .iter()
        .flat_map(|drive| stores::gaming_roots(drive))
        .flat_map(|folder| stores::xbox(&folder))
        .collect();

    let ubisoft = match &sample {
        Some(folder) => sample_ubisoft(folder),
        None => registry::ubisoft(),
    };
    found.extend(
        ubisoft
            .into_iter()
            .filter(|(_, _, folder)| !stores::from_elsewhere(folder))
            .filter_map(|(id, title, folder)| stores::ubisoft(&id, title.as_deref(), &folder)),
    );

    let mut ea = match &sample {
        Some(folder) => subfolders(&folder.join("EA Games")),
        None => registry::ea(),
    };
    ea.sort();
    ea.dedup_by_key(|folder| folder.to_string_lossy().to_lowercase());
    found.extend(
        ea.iter()
            .filter(|folder| !stores::from_elsewhere(folder))
            .filter_map(|folder| stores::ea(folder)),
    );

    let database = match &sample {
        Some(folder) => folder.join("product.db"),
        None => PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default())
            .join("Battle.net")
            .join("Agent")
            .join("product.db"),
    };
    found.extend(
        std::fs::read(database)
            .map(|bytes| stores::battle_net(&bytes))
            .unwrap_or_default(),
    );
    found.extend(tables(sample.as_deref()));
    found.sort_by(|a, b| {
        let place = |s: Store| Store::ALL.iter().position(|o| *o == s);
        (place(a.store), &a.title, &a.id).cmp(&(place(b.store), &b.title, &b.id))
    });
    let mut seen = HashSet::new();
    found.retain(|game| seen.insert((game.store.key(), game.id.clone())));
    found
}

/// The games of the stores that keep a database of their own.
fn tables(sample: Option<&Path>) -> Vec<Found> {
    let under = |folder: &str, inside: &[&str], file: &str| match sample {
        Some(sample) => Some(sample.join(file)),
        None if cfg!(windows) => {
            let mut path = PathBuf::from(std::env::var_os(folder)?);
            path.extend(inside);
            Some(path.join(file))
        }
        None => None,
    };
    let itch = under("APPDATA", &["itch", "db"], "butler.db");
    let amazon = under(
        "LOCALAPPDATA",
        &["Amazon Games", "Data", "Games", "Sql"],
        "GameInstallInfo.sqlite",
    );
    let mut found = itch.map(|file| tables::itch(&file)).unwrap_or_default();
    found.extend(amazon.map(|file| tables::amazon(&file)).unwrap_or_default());
    found.retain(|game| !stores::from_elsewhere(&game.folder));
    found
}

/// `ubisoft.json` of the sample: `[[number, title, folder]]`.
fn sample_ubisoft(folder: &Path) -> Vec<(String, Option<String>, PathBuf)> {
    let games: Vec<(String, String, String)> = std::fs::read(folder.join("ubisoft.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    games
        .into_iter()
        .map(|(id, title, at)| (id, Some(title), folder.join(at)))
        .collect()
}

#[cfg(windows)]
mod registry {
    use std::path::PathBuf;

    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

    const UNINSTALL: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";

    fn open(path: &str, view: u32) -> Option<RegKey> {
        RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(path, KEY_READ | view)
            .ok()
    }

    fn text(key: &RegKey, name: &str) -> Option<String> {
        key.get_value::<String, _>(name)
            .ok()
            .filter(|t| !t.trim().is_empty())
    }

    /// (number, title, folder) of Ubisoft Connect's games.
    pub fn ubisoft() -> Vec<(String, Option<String>, PathBuf)> {
        let Some(installs) = open("SOFTWARE\\Ubisoft\\Launcher\\Installs", KEY_WOW64_32KEY) else {
            return Vec::new();
        };
        installs
            .enum_keys()
            .flatten()
            .filter_map(|id| {
                let folder = text(&installs.open_subkey(&id).ok()?, "InstallDir")?;
                let title = [KEY_WOW64_32KEY, KEY_WOW64_64KEY].iter().find_map(|view| {
                    let entry = open(&format!("{UNINSTALL}\\Uplay Install {id}"), *view)?;
                    text(&entry, "DisplayName")
                });
                Some((id, title, PathBuf::from(folder)))
            })
            .collect()
    }

    /// The folders EA's games may be in.
    pub fn ea() -> Vec<PathBuf> {
        let mut folders = Vec::new();
        for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
            if let Some(games) = open("SOFTWARE\\EA Games", view) {
                folders.extend(
                    games
                        .enum_keys()
                        .flatten()
                        .filter_map(|name| text(&games.open_subkey(name).ok()?, "Install Dir")),
                );
            }
            if let Some(entries) = open(UNINSTALL, view) {
                folders.extend(entries.enum_keys().flatten().filter_map(|name| {
                    let entry = entries.open_subkey(name).ok()?;
                    text(&entry, "Publisher")
                        .filter(|p| p.starts_with("Electronic Arts"))
                        .and_then(|_| text(&entry, "InstallLocation"))
                }));
            }
        }
        // the usual places, for the studios that write their own keys
        for (root, name) in [
            ("ProgramFiles", "EA Games"),
            ("ProgramFiles(x86)", "Origin Games"),
        ] {
            if let Some(root) = std::env::var_os(root) {
                let games = super::subfolders(&PathBuf::from(root).join(name));
                folders.extend(games.iter().map(|p| p.to_string_lossy().into_owned()));
            }
        }
        folders
            .into_iter()
            .map(|folder| PathBuf::from(folder.trim_end_matches(['\\', '/'])))
            .collect()
    }
}

#[cfg(not(windows))]
mod registry {
    use std::path::PathBuf;

    pub fn ubisoft() -> Vec<(String, Option<String>, PathBuf)> {
        Vec::new()
    }

    pub fn ea() -> Vec<PathBuf> {
        Vec::new()
    }
}

// ---- a game's page --------------------------------------------------------

/// The store a game came from, by its name.
pub fn name_of(game: &LibraryGame) -> Option<&'static str> {
    if super::gog::id_of(game).is_some() {
        return Some(Store::Gog.name());
    }
    Store::from_key(game.str("pcStore")?).map(Store::name)
}

/// The icon of a library in the filters, and its size.
pub fn icon(source: &str) -> Option<(&'static str, f32)> {
    Some(match Store::from_key(source)? {
        Store::Steam => ("bi-steam", 14.),
        Store::Epic => ("epic-integration-logo", 14.),
        Store::Gog => ("gog-integration-logo", 16.),
        Store::Xbox => ("xbox", 14.),
        Store::Ubisoft => ("ubisoft", 14.),
        Store::Ea => ("ea", 15.),
        Store::BattleNet => ("battle-net", 15.),
        Store::Amazon => ("amazon-games", 15.),
        Store::Itch => ("itch", 15.),
    })
}

/// The store and the game's page there, for one that isn't here any more.
pub fn page_of(game: &LibraryGame) -> Option<(Store, String)> {
    let page = game.str("pcStorePage")?;
    let ours = [
        "msxbox://game/",
        "uplay://install/",
        "battlenet://",
        "itch://games/",
    ];
    let store = Store::from_key(game.str("pcStore")?)?;
    ours.iter()
        .any(|start| page.starts_with(start))
        .then(|| (store, page.to_string()))
}

pub fn install_label(store: Store) -> String {
    format!(
        "{} {}",
        say("Install from", "Installer depuis"),
        store.name()
    )
}

pub fn install(page: String) {
    std::thread::spawn(move || super::checkout::open_external(&page));
}

/// Has the store remove its game: emptying the folder would leave the store
/// with a broken one. `None` for a game that isn't a store's. On a worker.
pub fn uninstall(shop: &str, object_id: &str) -> Option<Result<(), String>> {
    let game: Obj = app::db().get_in(keys::GAMES, &keys::game(shop, object_id))?;
    let program = path_of(&game, "executablePath")?;
    if path_of(&game, "pcStoreExecutable")? != program {
        return None;
    }
    let url = match (
        Store::from_key(text(&game, "pcStore")?)?,
        text(&game, "pcStoreId")?,
    ) {
        (Store::Ubisoft, id) if id.bytes().all(|b| b.is_ascii_digit()) => {
            format!("uplay://uninstall/{id}")
        }
        // the itch app's page of the game, which Windows' list doesn't have
        (Store::Itch, id) if id.bytes().all(|b| b.is_ascii_digit()) => {
            format!("itch://games/{id}")
        }
        // Windows' own list, which has the others' games
        _ => "ms-settings:appsfeatures".to_string(),
    };
    let started = super::checkout::open_external_checked(&url);
    if started.is_ok() {
        // the player answers over there: the library follows when it is done
        std::thread::spawn(move || {
            for _ in 0..600 {
                std::thread::sleep(Duration::from_secs(1));
                if !program.exists() {
                    std::thread::sleep(Duration::from_secs(2));
                    read();
                    return;
                }
            }
        });
    }
    Some(started)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(programs: &[&Path]) -> Found {
        Found {
            store: Store::Xbox,
            id: "A_b".into(),
            title: "A".into(),
            folder: PathBuf::new(),
            programs: programs.iter().map(|p| p.to_path_buf()).collect(),
            launch: Some("shell:AppsFolder\\A_b!Game".into()),
            page: Some("msxbox://game/?productId=1".into()),
        }
    }

    #[test]
    fn a_stores_program_comes_and_goes_with_it() {
        let here = std::env::current_exe().unwrap();
        let gone = here.with_file_name("not-there.exe");
        let mut game = Obj::new();
        mark(&mut game, &found(&[&here, &gone]));
        assert_eq!(path_of(&game, "executablePath").as_ref(), Some(&here));
        assert_eq!(
            text(&game, "pcStoreLaunch"),
            Some("shell:AppsFolder\\A_b!Game")
        );
        assert_eq!(game["trackingExecutablePaths"].as_array().unwrap().len(), 1);

        // still there: nothing is forgotten
        forget_program(&mut game);
        assert!(path_of(&game, "executablePath").is_some());

        mark(&mut game, &found(&[&gone]));
        assert_eq!(path_of(&game, "executablePath").as_ref(), Some(&gone));
        assert_eq!(game["trackingExecutablePaths"], json!([]));
        forget_program(&mut game);
        assert_eq!(game["executablePath"], Value::Null);
        assert!(!game.contains_key("pcStoreLaunch"));
        assert_eq!(text(&game, "pcStore"), Some("xbox"));
    }

    #[test]
    fn a_program_the_player_chose_is_left_alone() {
        let here = std::env::current_exe().unwrap();
        let other = here.with_file_name("other.exe");
        let chosen = json!({
            "executablePath": here.to_string_lossy(),
            "trackingExecutablePaths": ["C:\\mine.exe"],
        });
        let mut game = chosen.as_object().unwrap().clone();
        mark(&mut game, &found(&[&other]));
        assert_eq!(path_of(&game, "executablePath").as_ref(), Some(&here));
        assert!(!game.contains_key("pcStoreExecutable"));
        assert_eq!(text(&game, "pcStore"), Some("xbox"));
        // gone: the store's takes its place, the player's list stays
        game.insert("executablePath".into(), json!("C:\\nowhere\\x.exe"));
        mark(&mut game, &found(&[&other, &here]));
        assert_eq!(path_of(&game, "executablePath").as_ref(), Some(&other));
        assert_eq!(game["trackingExecutablePaths"], json!(["C:\\mine.exe"]));
    }
}
