//! Dev-OS fork: a game played while the server is switched off, against a
//! throwaway Marelle server that this test starts and stops. Needs Node:
//! `cargo test -p hydra-cloud-save --test server_away -- --ignored --nocapture`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use hydra_cloud_save::ctx::{Ctx, Event};
use hydra_cloud_save::launch::{before_launch, PreLaunch};
use hydra_cloud_save::model::{ConflictResolution, GameId, SyncAction, SyncTrigger};
use hydra_cloud_save::waiting::{self, Compared};
use hydra_cloud_save::{actions, automatic, sync};
use hydra_core::api::{HydraApi, Options};
use hydra_core::own_server;
use hydra_db::{keys, Db};
use serde_json::{json, Value};

const SERVER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../server");
/// TEST-NET-1: nothing ever answers there, like a Pi that is switched off.
const SILENT: &str = "http://192.0.2.1:3000";

struct Pi {
    data: PathBuf,
    port: u16,
    running: Option<Child>,
}

impl Pi {
    fn start(&mut self) {
        let child = Command::new("node")
            .current_dir(SERVER)
            .args(["--disable-warning=ExperimentalWarning", "src/main.ts"])
            .env("DATA_DIR", &self.data)
            .env("HOST", "127.0.0.1")
            .env("PORT", self.port.to_string())
            .env("INVITE_CODE", "test")
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        self.running = Some(child);
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.running.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Pi {
    fn drop(&mut self) {
        self.stop();
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn sign_up(client: &reqwest::blocking::Client, server: &str) -> Value {
    let page = client
        .post(format!("{server}/account/sign-up"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("username=away&password=correct+horse&invite=test")
        .send()
        .unwrap()
        .text()
        .unwrap();
    let start = page.find("payload=").expect("signed up") + "payload=".len();
    let payload = page[start..].split(['"', '&', '<']).next().unwrap();
    let payload = payload
        .replace("%3D", "=")
        .replace("%2B", "+")
        .replace("%2F", "/");
    let payload = base64::engine::general_purpose::STANDARD
        .decode(payload)
        .unwrap();
    serde_json::from_slice(&payload).unwrap()
}

/// One PC of the player: its database, and what its app heard.
struct Pc {
    ctx: Ctx,
    told: Arc<AtomicUsize>,
    playing: Arc<AtomicBool>,
}

fn pc(client: &reqwest::blocking::Client, dir: &Path) -> Pc {
    let db = Arc::new(Db::open(dir.join("db")).unwrap());
    let told = Arc::new(AtomicUsize::new(0));
    let playing = Arc::new(AtomicBool::new(false));
    let (tell, runs) = (told.clone(), playing.clone());
    Pc {
        ctx: Ctx {
            api: Arc::new(HydraApi::new(db.clone(), client.clone())),
            db,
            user_data: dir.to_path_buf(),
            temp_dir: dir.join("temp"),
            is_game_running: Box::new(move |_| runs.load(Ordering::SeqCst)),
            emit: Box::new(move |event| {
                if matches!(event, Event::SavesWaiting) {
                    tell.fetch_add(1, Ordering::SeqCst);
                }
            }),
        },
        told,
        playing,
    }
}

/// The list of save folders of every game, without any: this game isn't in it,
/// and a slow line takes longer than the app waits for its 24 MB.
fn no_save_rules(user_data: &Path) {
    let index = json!({
        "version": 1,
        "fetchedAt": chrono::Utc::now().timestamp_millis(),
        "sourceUrl": "https://cdn.losbroxas.org/manifest.yaml",
        "games": {},
    });
    std::fs::write(
        user_data.join("cloud-save-manifest-index.json"),
        index.to_string(),
    )
    .unwrap();
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            // (the database's lock file can't be read while it is open)
            let _ = std::fs::copy(entry.path(), target);
        }
    }
}

struct Session {
    game: GameId,
    exe: String,
    save: PathBuf,
}

impl Session {
    /// A whole session: the check before, the save it writes, the check after.
    fn play(&self, pc: &Pc, text: &str) {
        let before = before_launch(&pc.ctx, &self.game, &self.exe);
        assert!(matches!(before, PreLaunch::Proceed), "the game starts");
        pc.playing.store(true, Ordering::SeqCst);
        std::fs::write(&self.save, text).unwrap();
        pc.playing.store(false, Ordering::SeqCst);
        automatic::run_post_exit(&pc.ctx, &self.game);
    }

    fn saved(&self) -> String {
        std::fs::read_to_string(&self.save).unwrap()
    }
}

#[test]
#[ignore = "starts a server with Node"]
fn a_game_played_without_the_server_is_compared_on_its_return() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("server-away-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("game/saves")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let address = format!("http://127.0.0.1:{port}");
    // Nothing else runs in this process yet
    std::env::set_var("MAIN_VITE_API_URL", &address);
    let client = reqwest::blocking::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap();
    let mut pi = Pi {
        data: dir.join("pi"),
        port,
        running: None,
    };
    pi.start();
    until("the server starts", || {
        own_server::check(&client, &address).is_ok()
    });

    let first = pc(&client, &dir.join("first"));
    no_save_rules(&dir.join("first"));
    let session = sign_up(&client, &address);
    first.ctx.api.sign_in(
        session["accessToken"].as_str().unwrap(),
        session["refreshToken"].as_str().unwrap(),
        session["expiresIn"].as_f64().unwrap(),
    );
    let me = first
        .ctx
        .api
        .get("/profile/me", &[], Options::default())
        .unwrap();
    first.ctx.db.put(keys::USER, &me).unwrap();
    let play = Session {
        game: GameId::new("steam", "999000111"),
        exe: dir.join("game/game.exe").to_string_lossy().into_owned(),
        save: dir.join("game/saves/slot.sav"),
    };
    std::fs::write(&play.exe, b"").unwrap();
    std::fs::write(&play.save, "one").unwrap();
    let game = &play.game;
    first
        .ctx
        .put_game(
            game,
            &json!({
                "objectId": game.object_id, "shop": "steam", "title": "Away", "remoteId": null,
                "isDeleted": false, "executablePath": play.exe, "automaticCloudSync": true,
            }),
        )
        .unwrap();
    assert!(first.ctx.can_access(), "{me}");
    automatic::set_enabled(&first.ctx, game, true).unwrap();
    let folder = dir.join("game/saves");
    actions::add_custom_path(&first.ctx, game, &folder.to_string_lossy()).unwrap();
    let sync = |pc: &Pc| sync::sync_game(&pc.ctx, game, SyncTrigger::Manual, None, None, None);
    sync(&first).unwrap();

    // Another PC of the same player, in step so far
    drop(first);
    copy_dir(&dir.join("first"), &dir.join("second"));
    let first = pc(&client, &dir.join("first"));
    let second = pc(&client, &dir.join("second"));

    // Switched off: the game starts without waiting, twice, and is noted
    pi.stop();
    let start = Instant::now();
    play.play(&first, "two");
    let once = start.elapsed();
    play.play(&first, "three");
    println!("off: {once:?}, then {:?}", start.elapsed() - once);
    assert!(start.elapsed() < Duration::from_secs(12));
    assert!(first.ctx.api.is_away());
    assert_eq!(waiting::list(&first.ctx), [game.clone()]);
    assert!(first.told.load(Ordering::SeqCst) > 0, "the app is told");
    assert_eq!(waiting::compare(&first.ctx, game), Compared::Later);

    // Back: only this PC changed, its save goes up
    pi.start();
    until("found again", || !first.ctx.api.is_away());
    first.playing.store(true, Ordering::SeqCst);
    assert_eq!(waiting::compare(&first.ctx, game), Compared::Later);
    first.playing.store(false, Ordering::SeqCst);
    assert_eq!(waiting::compare(&first.ctx, game), Compared::Settled);
    assert!(waiting::list(&first.ctx).is_empty());
    assert_eq!(play.saved(), "three");
    std::fs::write(&play.save, "one").unwrap();
    assert_eq!(sync(&second).unwrap().action, SyncAction::Restore);
    assert_eq!(play.saved(), "three", "the server had the offline save");

    // Off again, and the other PC plays once it is back: both changed
    let mut both_changed = |mine: &str, theirs: &str| {
        pi.stop();
        play.play(&first, mine);
        pi.start();
        until("found again", || !first.ctx.api.is_away());
        std::fs::write(&play.save, theirs).unwrap();
        assert_eq!(sync(&second).unwrap().action, SyncAction::Upload);
        std::fs::write(&play.save, mine).unwrap();
        assert_eq!(waiting::compare(&first.ctx, game), Compared::Conflict);
        assert_eq!(play.saved(), mine, "nothing is overwritten");
        assert_eq!(waiting::list(&first.ctx), [game.clone()], "still to settle");
        assert!(matches!(
            before_launch(&first.ctx, game, &play.exe),
            PreLaunch::Blocked(Some("openCloudSaveConflict"))
        ));
    };
    let keep = |which| {
        sync::resolve_conflict(&first.ctx, game, which, None).unwrap();
        assert_eq!(waiting::compare(&first.ctx, game), Compared::Settled);
        assert!(waiting::list(&first.ctx).is_empty());
    };

    // The player keeps the server's save, then another time this PC's
    both_changed("mine", "theirs");
    keep(ConflictResolution::KeepRemote);
    assert_eq!(play.saved(), "theirs");
    sync(&second).unwrap();
    both_changed("mine again", "theirs again");
    keep(ConflictResolution::KeepLocal);
    assert_eq!(play.saved(), "mine again");
    std::fs::write(&play.save, "theirs again").unwrap();
    assert_eq!(sync(&second).unwrap().action, SyncAction::Restore);
    assert_eq!(play.saved(), "mine again", "the server has it too");

    copy_dir(&dir.join("first"), &dir.join("third"));
    silent(&client, &dir, &play);
    pi.stop();
    drop((first, second));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the player met: an address that says nothing, an old session to
/// renew, and other requests in line before the game's.
fn silent(client: &reqwest::blocking::Client, dir: &Path, play: &Session) {
    std::env::set_var("MAIN_VITE_API_URL", SILENT);
    let pc = pc(client, &dir.join("third"));
    pc.ctx.api.sign_in("old", "old", 0.0);
    let api = pc.ctx.api.clone();
    let start = Instant::now();
    let others: Vec<_> = (0..12)
        .map(|_| {
            let api = api.clone();
            std::thread::spawn(move || api.get("/profile/me", &[], Options::default()).is_err())
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));
    let before = before_launch(&pc.ctx, &play.game, &play.exe);
    let waited = start.elapsed();
    println!("silent: the game starts after {waited:?}");
    assert!(matches!(before, PreLaunch::Proceed));
    assert!(waited < Duration::from_secs(8));
    assert!(others.into_iter().all(|other| other.join().unwrap()));
}
