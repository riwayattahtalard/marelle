//! Dev-OS fork: a game goes from one of the player's PCs to another over the
//! home network, without downloading it again (`hydra_downloads::home_copy`
//! carries the files). The PC that has it opens a door for one game, when the
//! other one asks through the player's own server, and only if the player let
//! their other PCs copy from here (`pages/settings/phones.rs`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use gpui::App;
use hydra_bp_data::toast::ToastType;
use hydra_core::library::{LibraryGame, is_recompilation};
use hydra_core::remote_control::{self as remote, Device, End, Game, Reply};
use hydra_core::{library_actions, test_mode};
use hydra_db::keys;
use hydra_downloads::home_copy::{self, Copied, Door};
use hydra_downloads::transfer::{self, Failure, Progress};
use hydra_emulators::recompilation as recomp;
use serde_json::json;

use super::games;
use crate::big_picture::prompts;
use crate::marelle::{french, say};
use crate::{app, ui_thread};

/// Where the copies that were stopped wait, by game.
const KEPT: &str = "pc-copies";

struct Copy {
    cancel: Arc<AtomicBool>,
    progress: Option<Progress>,
}

/// The games that are coming here.
static COMING: Mutex<BTreeMap<String, Copy>> = Mutex::new(BTreeMap::new());
/// The doors open here: this PC doesn't fall asleep behind them.
static LENT: AtomicUsize = AtomicUsize::new(0);

fn coming<T>(f: impl FnOnce(&mut BTreeMap<String, Copy>) -> T) -> T {
    f(&mut COMING.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A copy comes or goes.
pub fn busy() -> bool {
    LENT.load(Ordering::Relaxed) > 0 || coming(|c| !c.is_empty())
}

pub fn running() -> Vec<String> {
    coming(|c| c.keys().cloned().collect())
}

// ---- the PC that has the game

/// Another launcher put the game there, and only it can put it elsewhere.
fn by_store(game: &LibraryGame, executable: &str) -> bool {
    let path = executable.to_lowercase().replace('\\', "/");
    game.shop() == "epic"
        || super::disk_cleanup::by_epic(game)
        || path.contains("/steamapps/")
        || path.contains("/windowsapps/")
        || ["gogId", "pcStore"]
            .iter()
            .any(|key| game.str(key).is_some_and(|id| !id.is_empty()))
}

fn is_port(game: &LibraryGame) -> bool {
    game.shop() == "launchbox" && game.object_id().starts_with(hydra_recomp::OBJECT_ID_PREFIX)
}

/// Whether the other PCs are told they can copy it. Reads no disk.
pub fn can_lend(game: &LibraryGame) -> bool {
    if is_port(game) {
        return game.is_playable();
    }
    !is_recompilation(game)
        && game.shop() != "launchbox"
        && game
            .executable_path()
            .is_some_and(|exe| !exe.is_empty() && !by_store(game, exe))
}

/// The game's folder and its program, on a worker.
fn place(game: &LibraryGame) -> Option<(PathBuf, PathBuf)> {
    if is_port(game) {
        let slug = game
            .object_id()
            .strip_prefix(hydra_recomp::OBJECT_ID_PREFIX)?;
        let r = recomp::Ref::parse(game.object_id(), slug)?;
        let handles = crate::pages::recompilation::handles();
        let state = crate::pages::recompilation::with_ctx(&handles, |ctx| {
            recomp::install_state(ctx.db, &r, ctx.downloads)
        });
        if state.is_installing || state.is_uninstalling {
            return None;
        }
        return Some((state.install_path?.into(), state.executable_path?.into()));
    }
    let executable = PathBuf::from(game.executable_path()?);
    let own = crate::game::option_actions::safe_local_game_folder(game.executable_path()?);
    // the folder of a download holds the game when its program is in it
    let folder = game
        .download()
        .and_then(hydra_downloads::removal::folder_path)
        .filter(|folder| folder.is_dir() && executable.starts_with(folder))
        .or(own)?;
    executable.is_file().then_some((folder, executable))
}

/// Another PC wants the game: says where it can come for it. On a worker.
pub fn lend(game: &LibraryGame, title: String) -> End {
    let key = format!("{}:{}", game.shop(), game.object_id());
    if !can_lend(game) {
        return End::Refused("not-copyable");
    }
    if games::is_running_now(&key) {
        return End::Refused("running");
    }
    let Some((folder, program)) = place(game) else {
        return End::Refused("not-copyable");
    };
    let here = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .map(|interface| interface.ip())
        .collect();
    LENT.fetch_add(1, Ordering::Relaxed);
    let opened = home_copy::lend(
        &folder,
        &program,
        here,
        move || games::is_running_now(&key),
        move |came| {
            if came {
                super::notify::show_silent(
                    say("Copy to your other PC", "Copie vers votre autre PC").into(),
                    title.clone(),
                );
            } else {
                LENT.fetch_sub(1, Ordering::Relaxed);
            }
        },
    );
    match opened {
        Ok(door) => End::Done(Some(door.text())),
        Err(error) => {
            LENT.fetch_sub(1, Ordering::Relaxed);
            log::error!("[pc-copy] {}: {error}", folder.display());
            End::Failed("not-readable")
        }
    }
}

// ---- the PC that wants it

fn kept() -> BTreeMap<String, PathBuf> {
    app::storage_get(KEPT)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn keep(key: &str, staging: Option<&Path>) {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = kept();
    match staging {
        Some(staging) => all.insert(key.into(), staging.into()),
        None => all.remove(key),
    };
    app::storage_set(KEPT, &serde_json::to_string(&all).unwrap_or_default());
}

/// A copy of this game was begun, and stopped.
pub fn begun(key: &str) -> bool {
    kept().contains_key(key)
}

/// "Copie 43 % · 12m 5s"
pub fn progress_label(key: &str) -> Option<String> {
    coming(|c| {
        let copy = c.get(key)?;
        let word = say("Copying", "Copie");
        Some(match copy.progress {
            None => format!("{word}…"),
            Some(now) => {
                let mut text = format!("{word} {} %", (now.progress * 100.).floor());
                if now.eta > 0 && now.speed > 0. {
                    text.push_str(&format!(" · {}", left(now.eta)));
                }
                text
            }
        })
    })
}

fn left(seconds: u64) -> String {
    match seconds {
        0..60 => "< 1 min".into(),
        60..3600 => format!("{} min", seconds.div_ceil(60)),
        _ => format!("{} h {:02}", seconds / 3600, seconds % 3600 / 60),
    }
}

/// What came stays for the next time.
pub fn stop(key: &str) {
    coming(|c| {
        if let Some(copy) = c.get(key) {
            copy.cancel.store(true, Ordering::Relaxed);
        }
    });
}

/// Deletes what a stopped copy left here.
pub fn forget(key: String) {
    if coming(|c| c.contains_key(&key)) {
        return;
    }
    let Some(staging) = kept().remove(&key) else {
        return;
    };
    ui_thread::spawn(
        "pc-copy-forget",
        move || match home_copy::forget(&staging) {
            Ok(()) => keep(&key, None),
            Err(error) => log::error!("[pc-copy] {}: {error}", staging.display()),
        },
        |(), cx| cx.refresh_windows(),
    );
}

/// Where the game goes: beside what is already there of it, else in the
/// downloads folder, else on the drive with the most room.
fn parent_for(key: &str, bytes: u64, downloads: PathBuf) -> PathBuf {
    if let Some(parent) = kept().get(key).and_then(|staging| staging.parent())
        && parent.is_dir()
    {
        return parent.to_path_buf();
    }
    let fits = |free: u64| free as f64 > bytes as f64 * 1.02;
    let room = hydra_downloads::manager::disk_usage(&downloads).map(|usage| usage.free);
    if room.is_none_or(fits) {
        return downloads;
    }
    transfer::available_drives()
        .into_iter()
        .filter(|drive| fits(drive.free))
        .max_by_key(|drive| drive.free)
        .map_or(downloads, |drive| {
            Path::new(&drive.root).join("Hydra Games")
        })
}

/// `HYDRA_DEV_PC_COPY=<program of a game>`, in a test run: this PC lends that
/// game to itself.
fn sample() -> Option<PathBuf> {
    std::env::var_os("HYDRA_DEV_PC_COPY")
        .filter(|_| test_mode::account_writes_blocked())
        .map(PathBuf::from)
}

/// Asks that PC for the game, then copies it here.
pub fn start(pc: Device, game: Game, title: String, cx: &mut App) {
    if sample().is_none() && test_mode::block("a copy from another PC") {
        return;
    }
    let key = game.key();
    let cancel = Arc::new(AtomicBool::new(false));
    let new = coming(|c| {
        let new = !c.contains_key(&key);
        if new {
            let copy = Copy {
                cancel: cancel.clone(),
                progress: None,
            };
            c.insert(key.clone(), copy);
        }
        new
    });
    if !new {
        return;
    }
    cx.refresh_windows();
    let downloads = crate::emulation_saves::downloads_path();
    let bytes = pc.installed.get(&key).copied().unwrap_or(0);
    let name = pc.name.clone();
    let (worker_key, wanted) = (key.clone(), game.clone());
    ui_thread::spawn(
        "pc-copy",
        move || {
            let copied = bring(&pc, &wanted, &worker_key, bytes, downloads, &cancel)?;
            keep(&worker_key, None);
            settle(&wanted, &copied)
                .then_some(copied)
                .ok_or(Trouble::Unplaced)
        },
        move |ended, cx| {
            coming(|c| c.remove(&key));
            match ended {
                Ok(copied) => arrived(game, title, name, copied, cx),
                Err(trouble) => {
                    if let Some(words) = trouble.words(&name) {
                        log::error!("[pc-copy] {key}: {trouble:?}");
                        let title = say("The copy stopped", "La copie s'est arrêtée");
                        tell(ToastType::Error, title.into(), words, &key, cx);
                    }
                    cx.refresh_windows();
                }
            }
        },
    );
}

fn tell(kind: ToastType, title: String, text: String, key: &str, cx: &mut App) {
    let message = prompts::Message {
        subject: prompts::Subject::Transfer,
        kind,
        title: title.into(),
        text: Some(text.into()),
        game: Some(key.into()),
    };
    prompts::tell(message, cx);
}

#[derive(Debug)]
enum Trouble {
    /// The other PC said no, and why
    No(String),
    /// The server didn't carry the question
    Server,
    Copy(Failure),
    /// The files are here, the game couldn't be written down
    Unplaced,
}

impl Trouble {
    /// `None` when the player stopped it.
    fn words(&self, pc: &str) -> Option<String> {
        let words = match self {
            Trouble::Copy(Failure::Cancelled) => return None,
            Trouble::No(why) => match why.as_str() {
                "not-allowed" => say(
                    "{pc} doesn't let your other PCs copy its games: turn it on there, in the settings, \"Phone and other PCs\".",
                    "{pc} ne laisse pas vos autres PC copier ses jeux : activez-le là-bas, dans les paramètres, « Téléphone et autres PC ».",
                ),
                "running" => say(
                    "The game is running on {pc}. Close it there first.",
                    "Le jeu est ouvert sur {pc}. Fermez-le d'abord là-bas.",
                ),
                "not-copyable" => say(
                    "This game can't be copied: its folder on {pc} isn't its own, or a store manages it.",
                    "Ce jeu ne peut pas être copié : son dossier sur {pc} n'est pas à lui seul, ou une boutique le gère.",
                ),
                "late" => say("{pc} didn't answer.", "{pc} n'a pas répondu."),
                _ => say(
                    "{pc} couldn't lend the game.",
                    "{pc} n'a pas pu prêter le jeu.",
                ),
            },
            Trouble::Server => say(
                "Your server couldn't ask {pc}. Is that PC on, with Marelle open?",
                "Votre serveur n'a pas pu demander à {pc}. Ce PC est-il allumé, avec Marelle ouvert ?",
            ),
            Trouble::Copy(Failure::NotEnoughSpace { needed, available }) => {
                let size = |bytes: &u64| crate::downloads_face::size(*bytes as f64);
                return Some(
                    say(
                        "It needs {needed}, and {free} are free.",
                        "Il faut {needed}, et {free} sont libres.",
                    )
                    .replace("{needed}", &size(needed))
                    .replace("{free}", &size(available)),
                );
            }
            Trouble::Copy(Failure::DestinationExists) => say(
                "A folder with the game's name is already here. If it is the game, choose its program in the options.",
                "Un dossier au nom du jeu est déjà ici. Si c'est bien le jeu, choisissez son programme dans les options.",
            ),
            Trouble::Copy(Failure::Other(why)) => match why.as_str() {
                home_copy::LOST => say(
                    "{pc} can't be reached. Both PCs must be on the same home network, and {pc}'s firewall must let Marelle through. What was copied is kept.",
                    "{pc} est injoignable. Les deux PC doivent être sur le même réseau de la maison, et le pare-feu de {pc} doit laisser passer Marelle. Ce qui est déjà copié est gardé.",
                ),
                home_copy::IN_USE => say(
                    "The game was started on {pc}. What was copied is kept: go on once it is closed.",
                    "Le jeu a été lancé sur {pc}. Ce qui est déjà copié est gardé : reprenez quand il sera fermé.",
                ),
                home_copy::FILES_CHANGED => say(
                    "The game's files changed on {pc} meanwhile. Copy again: only the rest will come.",
                    "Les fichiers du jeu ont changé sur {pc} entre-temps. Relancez la copie : seul le reste viendra.",
                ),
                _ => say(
                    "The files couldn't be written here. What was copied is kept.",
                    "Les fichiers n'ont pas pu être écrits ici. Ce qui est déjà copié est gardé.",
                ),
            },
            Trouble::Copy(_) => say("The copy failed.", "La copie a échoué."),
            Trouble::Unplaced => say(
                "The files are here, but the game's program wasn't found among them. Choose it in the game's options.",
                "Les fichiers sont là, mais le programme du jeu n'y a pas été trouvé. Choisissez-le dans les options du jeu.",
            ),
        };
        Some(words.replace("{pc}", pc))
    }
}

/// Asks another PC, on a worker. `Err` is the word that says why not.
fn ask(pc: &str, action: &str, game: &Game) -> Result<Option<String>, Trouble> {
    match remote::ask(&app::api(), pc, action, game) {
        Ok(Reply::Done(more)) => Ok(more),
        Ok(Reply::No(why)) => Err(Trouble::No(why)),
        Err(error) if error.code() == Some("device/not-allowed") => {
            Err(Trouble::No("not-allowed".into()))
        }
        Err(error) => {
            log::warn!("[pc-copy] {action}: {error}");
            Err(Trouble::Server)
        }
    }
}

fn bring(
    pc: &Device,
    game: &Game,
    key: &str,
    bytes: u64,
    downloads: PathBuf,
    cancel: &AtomicBool,
) -> Result<Copied, Trouble> {
    let said = match sample() {
        Some(program) => program
            .parent()
            .and_then(|folder| home_copy::lend_here(folder, &program).ok())
            .map(|door| door.text()),
        None => ask(&pc.id, "share", game)?,
    };
    let door = said
        .and_then(|text| Door::parse(&text))
        .ok_or_else(|| Trouble::No(String::new()))?;
    let parent = parent_for(key, bytes, downloads);
    let report = |now: Progress| {
        coming(|c| {
            if let Some(copy) = c.get_mut(key) {
                copy.progress = Some(now);
            }
        });
        ui_thread::invoke(|cx| cx.refresh_windows());
    };
    home_copy::fetch(
        &door,
        &parent,
        cancel,
        |staging| keep(key, Some(staging)),
        &report,
    )
    .map_err(Trouble::Copy)
}

/// Writes the game down as installed here, on a worker.
fn settle(game: &Game, copied: &Copied) -> bool {
    if !copied.program.is_file() {
        return false;
    }
    let Some(slug) = game
        .object_id
        .strip_prefix(hydra_recomp::OBJECT_ID_PREFIX)
        .filter(|_| game.shop == "launchbox")
    else {
        let key = keys::game(&game.shop, &game.object_id);
        let size = copied.size;
        return library_actions::update_game_record(&app::db(), &key, |record| {
            record.insert("installedSizeInBytes".into(), json!(size));
        })
        .is_ok();
    };
    let Some(r) = recomp::Ref::parse(&game.object_id, slug) else {
        return false;
    };
    let handles = crate::pages::recompilation::handles();
    let placed = crate::pages::recompilation::with_ctx(&handles, |ctx| {
        recomp::adopt_copy(ctx, &r, &copied.folder, &copied.program)
    });
    if !placed {
        return false;
    }
    crate::pages::recomp_adopt::refresh_library_entries();
    true
}

fn arrived(game: Game, title: String, pc: String, copied: Copied, cx: &mut App) {
    let port = game.shop == "launchbox";
    let (shop, object_id) = (game.shop.clone(), game.object_id.clone());
    let program = copied.program.to_string_lossy().into_owned();
    let done = move |cx: &mut App| {
        crate::shell::reload_library(cx);
        let words = if french() {
            format!("Copié depuis {pc}, dans {}", copied.folder.display())
        } else {
            format!("Copied from {pc}, in {}", copied.folder.display())
        };
        let ready = say("{game} is ready", "{game} est prêt").replace("{game}", &title);
        tell(ToastType::Success, ready, words, &game.key(), cx);
    };
    if port {
        return done(cx);
    }
    // as when the player picks the program in the options
    super::installer::update_executable_path(&shop, &object_id, Some(program), cx, done);
}

// ---- a port, installed on the other PC from here

pub fn install_there(pc: Device, game: Game, title: String, _: &mut App) {
    if test_mode::block("an install on another PC") {
        return;
    }
    let key = game.key();
    ui_thread::spawn(
        "pc-install",
        {
            let id = pc.id.clone();
            move || ask(&id, "install", &game)
        },
        move |answer, cx| {
            let (kind, words) = match &answer {
                Ok(_) => (
                    ToastType::Success,
                    say("{pc} is installing it.", "{pc} l'installe.").to_string(),
                ),
                Err(Trouble::No(why)) => (
                    ToastType::Error,
                    match why.as_str() {
                        "not-allowed" => say(
                            "{pc} doesn't let your other PCs install games there: turn it on there, in the settings, \"Phone and other PCs\".",
                            "{pc} ne laisse pas vos autres PC y installer des jeux : activez-le là-bas, dans les paramètres, « Téléphone et autres PC ».",
                        ),
                        "installed" => say(
                            "It is already there, or being installed.",
                            "Il y est déjà, ou s'installe en ce moment.",
                        ),
                        "not-for-pc" => {
                            say("It isn't made for that PC.", "Il n'est pas prévu pour ce PC.")
                        }
                        _ => say("{pc} couldn't install it.", "{pc} n'a pas pu l'installer."),
                    }
                    .to_string(),
                ),
                Err(trouble) => (ToastType::Error, trouble.words(&pc.name).unwrap_or_default()),
            };
            tell(kind, title, words.replace("{pc}", &pc.name), &key, cx);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn only_games_that_stand_alone_are_lent() {
        let game = |value: Value| LibraryGame(value.as_object().unwrap().clone().into());
        let with = |more: Value| {
            let mut all = json!({ "shop": "steam", "objectId": "400", "executablePath": r"D:\Jeux\Portal\portal.exe" });
            for (key, value) in more.as_object().unwrap() {
                all[key] = value.clone();
            }
            can_lend(&game(all))
        };
        assert!(with(json!({})));
        for no in [
            json!({ "executablePath": null }),
            json!({ "executablePath": r"D:\SteamLibrary\steamapps\common\Portal\portal.exe" }),
            json!({ "gogId": "12" }),
            json!({ "pcStore": "xbox" }),
            json!({ "shop": "epic" }),
            json!({ "shop": "launchbox" }),
        ] {
            assert!(!with(no.clone()), "{no}");
        }
    }

    #[test]
    fn the_time_left_is_short() {
        for (seconds, text) in [
            (5, "< 1 min"),
            (61, "2 min"),
            (3600, "1 h 00"),
            (5400, "1 h 30"),
        ] {
            assert_eq!(left(seconds), text);
        }
    }
}
