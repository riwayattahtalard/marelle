//! Dev-OS fork: two players in a voice room of the own server, through the
//! app's own line. Needs Node 22.18 or newer and `npm install` in `server/`:
//!
//! `cargo test -p hydra-core --test voice -- --ignored`

use std::process::{Child, Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use hydra_core::api::{HydraApi, Options};
use hydra_core::voice::{End, Line, News, Person, invite, rooms};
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

const SOON: Duration = Duration::from_secs(10);

struct Talk {
    line: Line,
    news: mpsc::Receiver<News>,
    heard: mpsc::Receiver<(Instant, Vec<u8>)>,
}

fn talk(api: &Arc<HydraApi>, room: Option<String>) -> Talk {
    let (told, news) = mpsc::channel();
    let (came, heard) = mpsc::channel();
    let line = Line::open(
        api.clone(),
        room,
        false,
        move |one| drop(told.send(one)),
        move |packet| drop(came.send((Instant::now(), packet.to_vec()))),
    )
    .unwrap();
    Talk { line, news, heard }
}

impl Talk {
    fn people(&self, count: usize) -> (String, Vec<Person>) {
        loop {
            match self.news.recv_timeout(SOON).expect("no news") {
                News::Room { id, people, .. } if people.len() == count => return (id, people),
                News::Ended(end) => panic!("{end:?}"),
                _ => {}
            }
        }
    }
}

#[test]
#[ignore = "needs Node and server/node_modules"]
fn two_players_talk() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("voice-live-{}", std::process::id()));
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
    let account = |name: &str| {
        http.post(format!("{address}/account/sign-up"))
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(format!(
                "username={name}&password=correct+horse&invite=letmein"
            ))
            .send()
            .unwrap();
        let session: Value = http
            .post(format!("{address}/auth/sign-in"))
            .json(&json!({ "login": name, "password": "correct horse" }))
            .send()
            .unwrap()
            .json()
            .unwrap();
        let db = Arc::new(Db::open(dir.join(name)).unwrap());
        let api = Arc::new(HydraApi::new(db, http.clone()));
        api.sign_in(
            session["accessToken"].as_str().unwrap(),
            session["refreshToken"].as_str().unwrap(),
            session["expiresIn"].as_f64().unwrap(),
        );
        let me = api.get("/profile/me", &[], Options::default()).unwrap();
        (api, me["id"].as_str().unwrap().to_string())
    };
    let ((ana, ana_id), (ben, ben_id)) = (account("ana"), account("ben"));
    ana.post(
        "/profile/friend-requests",
        &json!({ "friendCode": ben_id }),
        Options::default(),
    )
    .unwrap();
    ben.patch(
        &format!("/profile/friend-requests/{ana_id}"),
        &json!({ "requestState": "ACCEPTED" }),
        Options::default(),
    )
    .unwrap();

    let a = talk(&ana, None);
    let (room, _) = a.people(1);
    invite(&ana, &room, &ben_id).unwrap();
    let list = rooms(&ben).unwrap().unwrap();
    assert!(list.len() == 1 && list[0].invited && list[0].people[0].id == ana_id);
    let b = talk(&ben, Some(room));
    b.people(2);
    a.people(2);

    // a second of voice, as it is spoken
    let speak = a.line.speak();
    let start = Instant::now();
    let mut sent = Vec::new();
    for number in 0..50u16 {
        let at = start + Duration::from_millis(20) * u32::from(number);
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
        sent.push(Instant::now());
        speak.voice([&number.to_be_bytes()[..], &[7; 90]].concat());
    }
    let mut late = Duration::ZERO;
    for (number, sent) in sent.iter().enumerate() {
        let (came, packet) = b.heard.recv_timeout(SOON).unwrap();
        assert_eq!(packet[..3], [0, 0, number as u8]);
        late = late.max(came - *sent);
    }
    println!("the latest voice took {late:?}");
    assert!(late < Duration::from_millis(150), "{late:?}");

    a.line.mute(true);
    let (_, people) = b.people(2);
    assert!(people.iter().any(|one| one.id == ana_id && one.muted));

    // another PC of the same player takes the place
    let again = talk(&ben, Some(list[0].id.clone()));
    again.people(2);
    let end = loop {
        if let News::Ended(end) = b.news.recv_timeout(SOON).unwrap() {
            break end;
        }
    };
    assert_eq!(end, End::Elsewhere);
    drop(again);
    a.people(1);
    drop(a);
    let gone = Instant::now();
    while !rooms(&ben).unwrap().unwrap().is_empty() {
        assert!(gone.elapsed() < SOON);
        std::thread::sleep(Duration::from_millis(50));
    }
}
