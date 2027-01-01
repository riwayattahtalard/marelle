//! Dev-OS fork: two PCs of a player keep the same settings.
//! Needs Node 22.18 or newer and `npm install` in `server/`:
//!
//! `cargo test -p hydra-core --test shared_settings -- --ignored`

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use hydra_core::api::HydraApi;
use hydra_core::shared_settings as shared;
use hydra_db::Db;
use reqwest::blocking::Client;
use serde_json::{Map, Value, json};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A PC: its database, its session, and what is chosen on it.
struct Pc {
    db: Arc<Db>,
    api: HydraApi,
    here: Map<String, Value>,
}

impl Pc {
    fn choose(&mut self, name: &str, value: Value) {
        // two choices in the same millisecond have no order
        std::thread::sleep(Duration::from_millis(20));
        self.here.insert(name.into(), value);
    }

    /// What the app does: takes what stands, then keeps it.
    fn sync(&mut self) {
        for (name, setting) in shared::sync(&self.db, &self.api, &self.here).expect("no answer") {
            self.here.insert(name.clone(), setting.value.clone());
            shared::keep(&self.db, &name, &setting);
        }
    }
}

#[test]
#[ignore = "needs Node and server/node_modules"]
fn two_pcs_keep_the_same_settings() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let dir = std::env::temp_dir().join(format!("shared-settings-live-{}", std::process::id()));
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
            here: Map::from_iter([
                ("autoplayGameTrailers".into(), Value::Null),
                ("breakReminderMinutes".into(), Value::Null),
            ]),
        }
    };

    let mut rog = pc("rog");
    rog.choose("breakReminderMinutes", json!(60));
    rog.sync();

    // the other PC had its own idea: what the server has wins when it joins
    let mut tower = pc("tower");
    tower.choose("breakReminderMinutes", json!(30));
    tower.sync();
    assert_eq!(tower.here["breakReminderMinutes"], json!(60));

    // from then on, the last choice wins, on either side
    tower.choose("breakReminderMinutes", json!(90));
    tower.sync();
    rog.choose("autoplayGameTrailers", json!(false));
    rog.sync();
    assert_eq!(rog.here["breakReminderMinutes"], json!(90));
    tower.sync();
    assert_eq!(tower.here, rog.here);
    assert_eq!(tower.here["autoplayGameTrailers"], json!(false));

    let _ = std::fs::remove_dir_all(&dir);
}
