//! Dev-OS fork: the server left or came back (`hydra_core::server_reach`).
//! The player is told once, and the saves of the games played without it are
//! compared on its return (`hydra_cloud_save::waiting`). What the app asks
//! once, at its start, is asked again then: the server of a Raspberry Pi is
//! often up a few seconds after the app.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::App;
use hydra_cloud_save::ctx::Ctx;
use hydra_cloud_save::model::GameId;
use hydra_cloud_save::waiting::{self, Compared};
use serde_json::Value;

use crate::components::toast;
use crate::marelle::say;
use crate::{nav, shell, ui_thread};

const TOAST_MS: u64 = 7000;
/// A server that only missed one answer isn't worth a word.
const AWAY_WAIT: Duration = Duration::from_secs(8);
/// After the start: the session and the library go first.
const START_WAIT: Duration = Duration::from_secs(15);

/// Told once, until the server is back.
static TOLD: AtomicBool = AtomicBool::new(false);

pub fn init() {
    hydra_core::server_reach::on_change(|there| {
        if there {
            TOLD.store(false, Ordering::SeqCst);
            compare_waiting();
            ui_thread::invoke(catch_up);
        } else {
            std::thread::spawn(|| {
                std::thread::sleep(AWAY_WAIT);
                let away = hydra_core::server_reach::any_down();
                if away && !TOLD.swap(true, Ordering::SeqCst) {
                    ui_thread::invoke(say_away);
                }
            });
        }
    });
    // those of an earlier run
    std::thread::spawn(|| {
        std::thread::sleep(START_WAIT);
        compare_waiting();
    });
}

/// The server answers again: the account, the library (with the games and the
/// statuses that waited here), Steam, and the pages that failed without it.
fn catch_up(cx: &mut App) {
    crate::services::features::load(cx);
    crate::services::wishes::forget();
    if crate::app::api().is_logged_in() {
        crate::app::reload_user(cx);
        crate::services::library_sync::catch_up(cx);
        crate::services::steam_sync::start_on_startup();
        crate::services::gamification::refresh(cx);
    }
    shell::server_back(cx);
    crate::big_picture::server_back(cx);
}

fn say_away(cx: &mut App) {
    tell(
        toast::Kind::Warning,
        say(
            "Your server doesn't answer",
            "Votre serveur ne répond pas",
        ),
        say(
            "You can play: your saves stay on this PC and are compared when it comes back.",
            "Vous pouvez jouer : les sauvegardes restent sur ce PC et seront comparées à son retour.",
        )
        .to_string(),
        cx,
    );
}

/// In the window in front: Big Picture's, or the main one.
pub(super) fn tell(kind: toast::Kind, title: &'static str, message: String, cx: &mut App) {
    if crate::big_picture::is_open() {
        use crate::big_picture::components::toast as big;
        let options = hydra_bp_data::toast::ToastOptions {
            message: (!message.is_empty()).then_some(message),
            duration: Some(TOAST_MS),
            ..Default::default()
        };
        match kind {
            toast::Kind::Success => big::show_success(title, options, cx),
            _ => big::show_warning(title, options, cx),
        }
        return;
    }
    let message = (!message.is_empty()).then(|| message.into());
    toast::show(kind, title, message, TOAST_MS, cx);
}

/// Compares what waits, on a thread of its own; one round at a time.
pub fn compare_waiting() {
    static ROUND: Mutex<()> = Mutex::new(());
    std::thread::spawn(|| {
        let _round = ROUND.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ctx) = hydra_cloud_save::ctx::try_ctx() else {
            return;
        };
        if crate::cloud_save::page::automatic_sync_blocked() {
            return;
        }
        let mut settled = 0;
        for game in waiting::list(&ctx) {
            if ctx.api.is_away() {
                break;
            }
            match waiting::compare(&ctx, &game) {
                Compared::Settled => settled += 1,
                Compared::Conflict => ask(&ctx, &game),
                Compared::Later => {}
            }
        }
        if settled > 0 {
            ui_thread::invoke(move |cx| {
                tell(
                    toast::Kind::Success,
                    say("Your saves are up to date", "Vos sauvegardes sont à jour"),
                    if settled == 1 {
                        say(
                            "The game you played without your server was compared with it.",
                            "Le jeu lancé sans votre serveur a été comparé avec lui.",
                        )
                        .to_string()
                    } else {
                        say(
                            "{n} games you played without your server were compared with it.",
                            "{n} jeux lancés sans votre serveur ont été comparés avec lui.",
                        )
                        .replace("{n}", &settled.to_string())
                    },
                    cx,
                );
            });
        }
    });
}

/// Both sides have a newer save: the game's page asks which one to keep. A
/// launch asks too, before the game starts.
fn ask(ctx: &Ctx, game: &GameId) {
    static ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let new = ASKED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_default()
        .insert(game.level_key());
    if !new {
        return;
    }
    let name = ctx
        .cloud_save_game(game)
        .and_then(|g| g.get("title").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| game.object_id.clone());
    let path = conflict_path(game, &name);
    ui_thread::invoke(move |cx| {
        let title = say("Which save do you keep?", "Quelle sauvegarde garder ?");
        let body = say(
            "{game}: this PC and your server both have a newer save. Open the game to choose.",
            "{game} : ce PC et votre serveur ont chacun une sauvegarde plus récente. Ouvrez le jeu pour choisir.",
        )
        .replace("{game}", &name);
        super::notify::create_local("CLOUD_SAVE_CONFLICT", title, &body, None, Some(&path));
        tell(toast::Kind::Warning, title, body.clone(), cx);
        super::notify::show_clickable_async(title.to_string(), body, None, move || {
            let path = path.clone();
            ui_thread::invoke(move |cx| {
                super::deeplink::show_main_window(cx);
                shell::navigate(path, cx);
            });
        });
    });
}

fn conflict_path(game: &GameId, title: &str) -> String {
    format!(
        "/game/{}/{}?title={}&openCloudSaveConflict=1",
        game.shop,
        game.object_id,
        nav::encode(title)
    )
}
