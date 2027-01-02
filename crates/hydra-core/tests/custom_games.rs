//! Dev-OS fork: a game added by hand goes from one PC of a player to the
//! other, and the game of a store stays where it is.
//! Needs Node 22.18 or newer and `npm install` in `server/`:
//!
//! `cargo test -p hydra-core --test custom_games -- --ignored`

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use hydra_core::api::HydraApi;
use hydra_core::custom_games_sync::{self as sync, Report};
use hydra_core::library_actions::{remove_from_library, update_game_record};
use hydra_core::{artwork, scan, store_games};
use hydra_db::{Db, keys};
use reqwest::blocking::Client;
use serde_json::{Map, Value, json};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Pc {
    db: Arc<Db>,
    api: HydraApi,
    http: Client,
}

impl Pc {
    fn sync(&self) -> Report {
        let report = sync::sync(&self.db, &self.api, &self.http, true).expect("no answer");
        assert_eq!(report.failed, 0, "{report:?}");
        report
    }

    fn game(&self, id: &str) -> Option<Map<String, Value>> {
        self.db
            .get_in::<Map<String, Value>>(keys::GAMES, &keys::game("custom", id))
            .filter(|game| game.get("isDeleted") != Some(&json!(true)))
    }

    fn play(&self, id: &str, seconds: i64, at: &str) {
        update_game_record(&self.db, &keys::game("custom", id), |game| {
            let before = game["playTimeInMilliseconds"].as_f64().unwrap_or(0.0);
            game.insert(
                "playTimeInMilliseconds".into(),
                json!(before + seconds as f64 * 1000.0),
            );
            game.insert("lastTimePlayed".into(), json!(at));
        })
        .unwrap();
    }

    fn seconds(&self, id: &str) -> i64 {
        (self.game(id).unwrap()["playTimeInMilliseconds"]
            .as_f64()
            .unwrap()
            / 1000.0) as i64
    }
}

#[test]
#[ignore = "needs Node and server/node_modules"]
fn a_game_added_by_hand_follows_the_player() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("custom-games-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let port = std::net::TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let address = format!("http://127.0.0.1:{port}");
    // SAFETY: the only test of this program, before any thread
    unsafe {
        std::env::set_var("HYDRA_USER_DATA", &dir);
        std::env::set_var("MAIN_VITE_API_URL", &address);
    }
    let server = concat!(env!("CARGO_MANIFEST_DIR"), "/../../server");
    let _server = Server(
        Command::new("node")
            .current_dir(server)
            .args(["--disable-warning=ExperimentalWarning", "src/main.ts"])
            .env("DATA_DIR", dir.join("server"))
            .env("HOST", "127.0.0.1")
            .env("PORT", port.to_string())
            .env("INVITE_CODE", "letmein")
            .env("CATALOGUE_SYNC", "0")
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let http = Client::new();
    (0..100)
        .find(|_| {
            std::thread::sleep(Duration::from_millis(100));
            http.get(&address).send().is_ok()
        })
        .expect("the server didn't start");
    http.post(format!("{address}/account/sign-up"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body("username=marelle&password=correct+horse&invite=letmein")
        .send()
        .unwrap();
    let pc = |name: &str| {
        let session: Value = http
            .post(format!("{address}/auth/sign-in"))
            .json(&json!({ "login": "marelle", "password": "correct horse" }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let db = Arc::new(Db::open(dir.join(name)).unwrap());
        let api = HydraApi::new(db.clone(), http.clone());
        api.sign_in(
            session["accessToken"].as_str().unwrap(),
            session["refreshToken"].as_str().unwrap(),
            session["expiresIn"].as_f64().unwrap(),
        );
        Pc {
            db,
            api,
            http: http.clone(),
        }
    };
    let (rog, tower) = (pc("rog"), pc("tower"));

    // added and played on one PC, a cover of its own with it
    let (mine, _) = scan::add_custom_game(&rog.db, "Mon jeu", Some("C:\\Jeux\\mien.exe")).unwrap();
    let store = (store_games::PC_STORE, "xbox");
    let forza = store_games::add(&rog.db, "Forza", "C:\\Xbox\\forza.exe", store).unwrap();
    let cover = dir.join("cover.png");
    std::fs::write(&cover, b"\x89PNG\r\n\x1a\n not much of a picture").unwrap();
    let cover = format!("local:{}", cover.display());
    update_game_record(&rog.db, &keys::game("custom", &mine), |game| {
        game.insert("iconUrl".into(), json!(cover));
    })
    .unwrap();
    rog.play(&mine, 600, "2026-12-20T10:00:00.000Z");
    let sent = rog.sync();
    assert_eq!((sent.created, sent.deleted), (1, 0), "{sent:?}");
    assert!(!sync::is_synced(&rog.game(&forza).unwrap()));

    // the other PC gets it, without the program and without the store's game
    assert!(tower.sync().changed_library());
    let there = tower.game(&mine).unwrap();
    assert_eq!(there["title"], "Mon jeu");
    assert_eq!(there["executablePath"], Value::Null);
    assert_eq!(tower.seconds(&mine), 600);
    assert!(tower.game(&forza).is_none());
    let picks = artwork::selection(&tower.db, "custom", &mine);
    let icon = artwork::custom_game_url(&there, picks.as_ref(), "icon").expect("no icon");
    assert!(icon.starts_with(&address), "{icon}");
    assert!(http.get(icon).send().unwrap().status().is_success());

    // both play without seeing the other: nothing is lost, nothing counts twice
    rog.play(&mine, 60, "2026-12-21T10:00:00.000Z");
    tower.play(&mine, 30, "2026-12-22T10:00:00.000Z");
    for pc in [&rog, &tower, &rog, &tower] {
        pc.sync();
    }
    assert_eq!((rog.seconds(&mine), tower.seconds(&mine)), (690, 690));
    assert_eq!(rog.sync(), Report::default());

    // the store is turned off on one PC: nothing to tell the other
    remove_from_library(&rog.db, &rog.api, "custom", &forza).unwrap();
    // removed for good on one PC: it leaves the other, and stays away
    remove_from_library(&tower.db, &tower.api, "custom", &mine).unwrap();
    tower.sync();
    assert_eq!(rog.sync().deleted, 1);
    assert!(rog.game(&mine).is_none());
    assert_eq!(tower.sync(), Report::default());
    assert!(tower.game(&mine).is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
