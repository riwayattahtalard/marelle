//! Dev-OS fork: whether the server answers. A Raspberry Pi that is switched
//! off doesn't refuse a connection, it says nothing: each request waited its
//! whole timeout, and the ones that need a session waited in turn behind the
//! token refresh, for minutes before a game started. Once a connection
//! fails, requests fail at once, and a thread of its own looks for the
//! server until it answers.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use reqwest::blocking::Client;

use crate::api::ApiError;

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
/// Between two looks: soon at first (the network may just be starting).
const DELAYS: [u64; 4] = [2, 3, 5, 10];

pub struct Reach {
    base: String,
    client: Client,
    /// This PC's own server starts and stops with the app
    /// (`local_server`), and refuses a connection at once.
    followed: bool,
    down: AtomicBool,
    looking: AtomicBool,
    /// A reason to look now (the network came back).
    nudged: Mutex<bool>,
    nudge: Condvar,
}

type Listener = Box<dyn Fn(bool) + Send + Sync>;

fn listeners() -> &'static Mutex<Vec<Listener>> {
    static LISTENERS: OnceLock<Mutex<Vec<Listener>>> = OnceLock::new();
    LISTENERS.get_or_init(Mutex::default)
}

/// `listener` hears `false` when a server stops answering, `true` when it is
/// back, on a thread of its own.
pub fn on_change(listener: impl Fn(bool) + Send + Sync + 'static) {
    listeners()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Box::new(listener));
}

fn known() -> &'static Mutex<HashMap<String, Arc<Reach>>> {
    static KNOWN: OnceLock<Mutex<HashMap<String, Arc<Reach>>>> = OnceLock::new();
    KNOWN.get_or_init(Mutex::default)
}

/// The one shared by everything that talks to `base`.
pub fn of(base: &str, client: &Client) -> Arc<Reach> {
    let mut known = known().lock().unwrap_or_else(|e| e.into_inner());
    known
        .entry(base.to_string())
        .or_insert_with(|| {
            let own = crate::own_server::saved();
            Arc::new(Reach::new(
                base,
                client,
                !own.is_some_and(|server| server.local && server.address == base),
            ))
        })
        .clone()
}

/// Whether a server the app talks to is away.
pub fn any_down() -> bool {
    known()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .values()
        .any(|reach| reach.is_down())
}

/// The network changed, or the PC woke up: the servers that didn't answer
/// are looked for now.
pub fn nudge() {
    for reach in known().lock().unwrap_or_else(|e| e.into_inner()).values() {
        *reach.nudged.lock().unwrap_or_else(|e| e.into_inner()) = true;
        reach.nudge.notify_all();
    }
}

impl Reach {
    fn new(base: &str, client: &Client, followed: bool) -> Self {
        Reach {
            base: base.to_string(),
            client: client.clone(),
            followed,
            down: AtomicBool::new(false),
            looking: AtomicBool::new(false),
            nudged: Mutex::new(false),
            nudge: Condvar::new(),
        }
    }

    pub fn is_down(&self) -> bool {
        self.down.load(Ordering::SeqCst)
    }

    /// Before a request: an error at once while the server doesn't answer.
    pub fn check(&self) -> Result<(), ApiError> {
        if self.is_down() {
            return Err(ApiError::Network("the server doesn't answer".into()));
        }
        Ok(())
    }

    /// A request got an answer, whatever it says.
    pub fn answered(&self) {
        self.set_down(false);
    }

    /// A request failed. No connection: the server is away. Anything else
    /// (a slow answer) proves nothing: it is asked.
    pub fn failed(self: &Arc<Self>, error: &reqwest::Error) {
        if !self.followed || error.is_decode() || error.is_builder() {
            return;
        }
        if error.is_connect() {
            self.set_down(true);
        }
        self.look();
    }

    fn set_down(&self, down: bool) {
        if self.down.swap(down, Ordering::SeqCst) == down {
            return;
        }
        if down {
            log::warn!("[server] {} doesn't answer: working without it", self.base);
        } else {
            log::info!("[server] {} answers again", self.base);
        }
        std::thread::spawn(move || {
            for listener in listeners().lock().unwrap_or_else(|e| e.into_inner()).iter() {
                listener(!down);
            }
        });
    }

    fn look(self: &Arc<Self>) {
        if self.looking.swap(true, Ordering::SeqCst) {
            return;
        }
        let reach = self.clone();
        let spawned = std::thread::Builder::new()
            .name("server-reach".into())
            .spawn(move || {
                let mut round = 0;
                loop {
                    if reach.is_down() {
                        reach.pause(DELAYS[round.min(DELAYS.len() - 1)]);
                        round += 1;
                    }
                    let there = reach.probe();
                    reach.set_down(!there);
                    if there {
                        break;
                    }
                }
                reach.looking.store(false, Ordering::SeqCst);
            });
        if spawned.is_err() {
            self.looking.store(false, Ordering::SeqCst);
            self.set_down(false);
        }
    }

    fn pause(&self, seconds: u64) {
        let nudged = self.nudged.lock().unwrap_or_else(|e| e.into_inner());
        let (mut nudged, _) = self
            .nudge
            .wait_timeout_while(nudged, Duration::from_secs(seconds), |nudged| !*nudged)
            .unwrap_or_else(|e| e.into_inner());
        *nudged = false;
    }

    fn probe(&self) -> bool {
        self.client
            .get(format!("{}/", self.base))
            .timeout(PROBE_TIMEOUT)
            .send()
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Instant;

    use super::*;

    fn client() -> Client {
        let _ = rustls::crypto::ring::default_provider().install_default();
        Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_millis(500))
            .build()
            .unwrap()
    }

    fn until(what: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    #[test]
    fn a_server_that_left_is_not_waited_for_and_is_found_again() {
        // a port nobody listens on, until the server is back
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let client = client();
        let reach = Arc::new(Reach::new(
            &format!("http://127.0.0.1:{port}"),
            &client,
            true,
        ));
        assert!(reach.check().is_ok());
        let error = client
            .get(format!("http://127.0.0.1:{port}/"))
            .send()
            .unwrap_err();
        reach.failed(&error);
        assert!(matches!(reach.check(), Err(ApiError::Network(_))));

        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.read(&mut [0; 1024]);
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            }
        });
        assert!(until(|| !reach.is_down()), "found again");
        assert!(reach.check().is_ok());
    }

    #[test]
    fn a_silent_address_counts_as_no_connection() {
        // TEST-NET-1: nothing ever answers there
        let error = client().get("http://192.0.2.1:3000/").send().unwrap_err();
        assert!(error.is_connect(), "{error:?}");
    }

    #[test]
    fn the_server_of_this_pc_is_never_taken_for_away() {
        let client = client();
        let reach = Arc::new(Reach::new("http://127.0.0.1:1", &client, false));
        let error = client.get("http://127.0.0.1:1/").send().unwrap_err();
        reach.failed(&error);
        assert!(reach.check().is_ok());
    }
}
