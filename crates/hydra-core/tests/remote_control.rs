//! Dev-OS fork: a phone's orders, from the server to the app's own code.
//! Needs Node 22.18 or newer and `npm install` in `server/`:
//!
//! `cargo test -p hydra-core --test remote_control -- --ignored`

use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use hydra_core::api::HydraApi;
use hydra_core::realtime::Realtime;
use hydra_core::remote_control::{self as remote, Action, Choice, End, Game, Last, Reply, Told};
use hydra_db::Db;
use reqwest::blocking::Client;
use serde_json::{Value, json};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Phone<'a> {
    http: &'a Client,
    address: String,
    token: String,
}

impl Phone<'_> {
    fn ask(&self, method: reqwest::Method, path: &str, body: Value) -> (u16, Value) {
        let answer = self
            .http
            .request(method, format!("{}{path}", self.address))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .unwrap();
        (answer.status().as_u16(), answer.json().unwrap_or_default())
    }
}

#[test]
#[ignore = "needs Node and server/node_modules"]
fn a_phone_asks_and_this_pc_answers() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("remote-control-live-{}", std::process::id()));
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
    let session: Value = http
        .post(format!("{address}/auth/sign-in"))
        .json(&json!({ "login": "marelle", "password": "correct horse" }))
        .send()
        .unwrap()
        .json()
        .unwrap();

    let db = Arc::new(Db::open(dir.join("db")).unwrap());
    let api = Arc::new(HydraApi::new(db, http.clone()));
    api.sign_in(
        session["accessToken"].as_str().unwrap(),
        session["refreshToken"].as_str().unwrap(),
        session["expiresIn"].as_f64().unwrap(),
    );
    assert!(!api.is_device());
    api.register_device("Salon", "5.0.21").unwrap();
    assert!(api.is_device());
    // still one after the token is asked for again
    api.fresh_access_token().unwrap();
    assert!(api.is_device());

    let (events, heard) = mpsc::channel();
    let (up, connected) = mpsc::channel();
    let live = Realtime::new(
        api.clone(),
        move |envelope| drop(events.send(envelope)),
        move |_| {
            let _ = up.send(());
        },
    );
    live.connect();
    let soon = Duration::from_secs(10);
    connected.recv_timeout(soon).unwrap();
    let wait = |name: &str| loop {
        let envelope = heard.recv_timeout(soon).expect(name);
        if envelope.event == name {
            break envelope.payload;
        }
    };

    // the code this PC shows signs the phone in
    let shown = remote::pairing(&api, &address).unwrap();
    let (code, there) = shown
        .strip_prefix("marelle-pair:")
        .unwrap()
        .split_once('@')
        .unwrap();
    assert_eq!(there, address);
    let paired: Value = http
        .post(format!("{address}/auth/pair/claim"))
        .json(&json!({ "code": code, "name": "Pixel", "version": "0.1.0" }))
        .send()
        .unwrap()
        .json()
        .unwrap();
    let id = wait("devicePaired")["id"].as_str().unwrap().to_string();
    assert_eq!(paired["id"], id.as_str());
    let phone = Phone {
        http: &http,
        address: address.clone(),
        token: paired["accessToken"].as_str().unwrap().into(),
    };

    let mut choice = Choice::default();
    let told = Told {
        games: [("steam:400".to_string(), 5_000_000_000)].into(),
        stories: [("steam:400".to_string(), 3.5)].into(),
        macs: vec!["02:00:00:00:00:01".into()],
        lent: vec!["steam:400".into()],
        last: Some(Last {
            game: "steam:400".into(),
            at: 1_767_000_000_000,
            playing: false,
        }),
    };
    remote::describe(&api, &choice, &told).unwrap();
    let list = remote::devices(&api).unwrap();
    let here = list.iter().find(|d| d.mine).unwrap();
    assert!(here.online && !here.phone && list.iter().any(|d| d.phone && d.id == id));
    assert_eq!(here.installed, told.games);
    assert_eq!(here.last, told.last);
    assert!(!here.pcs && here.lent.is_empty());
    let orders = format!("/profile/devices/{}/commands", here.id);
    let order =
        json!({ "id": "0123456789abcdef", "action": "launch", "shop": "steam", "objectId": "400" });
    let post = reqwest::Method::POST;
    assert_eq!(phone.ask(post.clone(), &orders, order.clone()).0, 403);

    choice.on = true;
    choice.allow(&id, true);
    remote::describe(&api, &choice, &told).unwrap();
    let all = told;
    // turning it off takes a yes of its own
    let off = json!({ "id": "fedcba9876543210", "action": "power-off" });
    assert_eq!(phone.ask(post.clone(), &orders, off).0, 403);
    assert_eq!(phone.ask(post, &orders, order).0, 200);
    let told = wait("deviceCommand")["id"].as_str().unwrap().to_string();
    let taken = remote::take(&api, &told).unwrap().unwrap();
    assert!(choice.allows(&taken.from));
    let portal = Game {
        shop: "steam".into(),
        object_id: "400".into(),
    };
    assert_eq!(taken.action, Action::Launch(portal));
    assert!(remote::take(&api, &told).is_err());
    remote::settle(&api, &told, &End::Refused("not-installed")).unwrap();
    let get = reqwest::Method::GET;
    let answer = phone
        .ask(get.clone(), &format!("/profile/commands/{told}"), json!({}))
        .1;
    assert_eq!(answer["reason"], "not-installed");

    // a game to download: what this PC has of it, then the one chosen
    let post = reqwest::Method::POST;
    let ask = json!({ "id": "00112233445566aa", "action": "versions", "shop": "steam", "objectId": "620" });
    assert_eq!(phone.ask(post.clone(), &orders, ask).0, 200);
    let told = wait("deviceCommand")["id"].as_str().unwrap().to_string();
    let taken = remote::take(&api, &told).unwrap().unwrap();
    assert!(matches!(&taken.action, Action::Versions(game) if game.object_id == "620"));
    let version = remote::Version {
        id: remote::version_id(&json!({ "id": "s:1:Portal 2", "uris": ["magnet:?x"] })),
        title: "Portal 2".into(),
        source: "Mine".into(),
        size: "8 GB".into(),
        date: "2026-01-01".into(),
        way: "Torrent".into(),
        fits: true,
    };
    remote::settle(&api, &told, &End::Versions(vec![version.clone()])).unwrap();
    let answer = phone
        .ask(get.clone(), &format!("/profile/commands/{told}"), json!({}))
        .1;
    assert_eq!(answer["versions"], json!([version]));
    let one = json!({ "id": "00112233445566bb", "action": "download", "shop": "steam", "objectId": "620", "version": version.id });
    assert_eq!(phone.ask(post, &orders, one).0, 200);
    let told = wait("deviceCommand")["id"].as_str().unwrap().to_string();
    let taken = remote::take(&api, &told).unwrap().unwrap();
    assert!(matches!(taken.action, Action::Download(_, id) if id == version.id));

    remote::tell(&api, &json!({ "downloads": [] })).unwrap();
    let state = format!("/profile/devices/{}/state", here.id);
    assert_eq!(
        phone.ask(get.clone(), &state, json!({})).1["state"]["downloads"],
        json!([])
    );
    wait("deviceWatch");

    // another PC of the account asks for the game
    let session: Value = http
        .post(format!("{address}/auth/sign-in"))
        .json(&json!({ "login": "marelle", "password": "correct horse" }))
        .send()
        .unwrap()
        .json()
        .unwrap();
    let other = Arc::new(HydraApi::new(
        Arc::new(Db::open(dir.join("other")).unwrap()),
        http.clone(),
    ));
    other.sign_in(
        session["accessToken"].as_str().unwrap(),
        session["refreshToken"].as_str().unwrap(),
        session["expiresIn"].as_f64().unwrap(),
    );
    other.register_device("ROG", "5.0.23").unwrap();
    let portal = Game {
        shop: "steam".into(),
        object_id: "400".into(),
    };
    assert!(remote::ask(&other, &here.id, "share", &portal).is_err());
    choice.pcs = true;
    remote::describe(&api, &choice, &all).unwrap();
    let seen = remote::devices(&other).unwrap();
    let seen = seen.iter().find(|d| d.id == here.id).unwrap();
    assert!(seen.pcs && seen.lent == all.lent);
    let (to, asked) = (here.id.clone(), portal.clone());
    let answer = std::thread::spawn(move || remote::ask(&other, &to, "share", &asked));
    let told = wait("deviceCommand")["id"].as_str().unwrap().to_string();
    let taken = remote::take(&api, &told).unwrap().unwrap();
    assert!(taken.pc && choice.accepts(&taken));
    assert_eq!(taken.action, Action::Share(portal));
    remote::settle(&api, &told, &End::Done(Some("47660 x".into()))).unwrap();
    let answer = answer.join().unwrap().unwrap();
    assert_eq!(answer, Reply::Done(Some("47660 x".into())));

    remote::remove(&api, &id).unwrap();
    assert_eq!(phone.ask(get, "/profile/me", json!({})).0, 401);
    live.close();
    let _ = std::fs::remove_dir_all(&dir);
}
