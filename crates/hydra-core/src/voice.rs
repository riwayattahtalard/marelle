//! Dev-OS fork: the line to a voice room of the player's own server
//! (`server/src/voice.ts`): this player's voice goes out, the others' come in
//! with who is there. The sound itself is `hydra-voice`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::Message;

use crate::api::{ApiError, HydraApi, Options};
use crate::realtime::{Stream, is_timeout, open_stream};

/// How often what came is read: a voice comes every 20 ms.
const TURN: Duration = Duration::from_millis(5);
/// The server asks every 15 s whether we are there.
const SILENCE: Duration = Duration::from_secs(40);
/// A line that was lost is looked for again for this long.
const LOOK: Duration = Duration::from_secs(40);
const AGAIN: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Person {
    pub place: u8,
    pub muted: bool,
    pub id: String,
    pub display_name: String,
    pub profile_image_url: Option<String>,
}

/// A room as the list shows it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Room {
    pub id: String,
    pub inside: bool,
    pub invited: bool,
    pub full: bool,
    pub people: Vec<Person>,
}

/// Why a call ended by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The room is gone, or isn't for this player.
    NotFound,
    Full,
    /// This player speaks from another PC now.
    Elsewhere,
    /// A server without voices.
    Old,
    Lost,
}

pub enum News {
    Room {
        id: String,
        you: u8,
        people: Vec<Person>,
    },
    /// The line is lost, and looked for again.
    Away,
    Ended(End),
}

enum Order {
    Voice(Vec<u8>),
    Mute(bool),
}

/// Held for as long as the call lasts.
pub struct Line {
    orders: Sender<Order>,
    stop: Arc<AtomicBool>,
}

/// What sends this player's voice, from the sound's own thread.
#[derive(Clone)]
pub struct Speak(Sender<Order>);

impl Speak {
    pub fn voice(&self, packet: Vec<u8>) {
        let _ = self.0.send(Order::Voice(packet));
    }
}

impl Line {
    /// `room`: none for a new one. `heard` gets the packets of the others.
    pub fn open(
        api: Arc<HydraApi>,
        room: Option<String>,
        muted: bool,
        news: impl Fn(News) + Send + 'static,
        heard: impl Fn(&[u8]) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (orders, taken) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("voice-line".into())
            .spawn(move || {
                let mut call = Call {
                    api,
                    room,
                    muted,
                    orders: taken,
                    stop: stopped,
                    news: Box::new(news),
                    heard: Box::new(heard),
                };
                if let Some(end) = call.run() {
                    (call.news)(News::Ended(end));
                }
            })?;
        Ok(Line { orders, stop })
    }

    pub fn speak(&self) -> Speak {
        Speak(self.orders.clone())
    }

    pub fn mute(&self, muted: bool) {
        let _ = self.orders.send(Order::Mute(muted));
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct Call {
    api: Arc<HydraApi>,
    room: Option<String>,
    muted: bool,
    orders: mpsc::Receiver<Order>,
    stop: Arc<AtomicBool>,
    news: Box<dyn Fn(News) + Send>,
    heard: Box<dyn Fn(&[u8]) + Send>,
}

type Socket = tungstenite::WebSocket<Stream>;

enum Turn {
    /// The player hung up.
    Over,
    Ended(End),
    Lost,
}

impl Call {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn run(&mut self) -> Option<End> {
        let mut lost: Option<Instant> = None;
        loop {
            match self.connect() {
                Ok(socket) => match self.talk(socket, &mut lost) {
                    Turn::Over => return None,
                    Turn::Ended(End::NotFound) if lost.is_some() && self.room.is_some() => {
                        // nobody was left in it meanwhile: one of our own again
                        self.room = None;
                        continue;
                    }
                    Turn::Ended(end) => return Some(end),
                    Turn::Lost => {}
                },
                Err(Some(end)) => return Some(end),
                Err(None) => {}
            }
            if self.stopped() {
                return None;
            }
            let since = *lost.get_or_insert_with(|| {
                (self.news)(News::Away);
                Instant::now()
            });
            if since.elapsed() > LOOK {
                return Some(End::Lost);
            }
            std::thread::sleep(AGAIN);
            // what was said meanwhile is not to be heard now
            while let Ok(order) = self.orders.try_recv() {
                if let Order::Mute(muted) = order {
                    self.muted = muted;
                }
            }
        }
    }

    fn connect(&self) -> Result<Socket, Option<End>> {
        let token = self
            .api
            .post("/auth/realtime", &Value::Null, Options::default())
            .map_err(|error| {
                log::info!("[voice] no token: {error}");
                matches!(error, ApiError::NotLoggedIn).then_some(End::Lost)
            })?;
        let word = |key: &str| token.get(key).and_then(Value::as_str).unwrap_or_default();
        let url = address(word("url"), self.room.as_deref()).ok_or(Some(End::Old))?;
        let failed = |error: &dyn std::fmt::Display| {
            log::info!("[voice] no line: {error}");
            None
        };
        let stream = open_stream(&url).map_err(|e| failed(&e))?;
        let mut request = url.as_str().into_client_request().map_err(|e| failed(&e))?;
        if let Ok(value) = format!("Bearer {}", word("token")).parse() {
            request.headers_mut().insert("Authorization", value);
        }
        match tungstenite::client::client(request, stream) {
            Ok((socket, _)) => {
                // what comes is read between two voices that go
                socket
                    .get_ref()
                    .tcp()
                    .set_nonblocking(true)
                    .map_err(|e| failed(&e))?;
                Ok(socket)
            }
            Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(answer))) => {
                log::info!("[voice] refused: {}", answer.status());
                // a server older than 0.11.0 has no such address
                Err((answer.status().as_u16() != 503).then_some(End::Old))
            }
            Err(error) => Err(failed(&error)),
        }
    }

    fn talk(&mut self, mut socket: Socket, lost: &mut Option<Instant>) -> Turn {
        let mut last = Instant::now();
        if self.muted && !sent(socket.send(mute(true))) {
            return Turn::Lost;
        }
        loop {
            if self.stopped() {
                let _ = socket.close(None);
                let _ = socket.flush();
                return Turn::Over;
            }
            let mut order = match self.orders.recv_timeout(TURN) {
                Ok(order) => Some(order),
                Err(RecvTimeoutError::Timeout) => None,
                // both ends of the call are gone
                Err(RecvTimeoutError::Disconnected) => return Turn::Over,
            };
            while let Some(now) = order {
                let message = match now {
                    Order::Voice(packet) => Message::Binary(packet.into()),
                    Order::Mute(muted) => {
                        self.muted = muted;
                        mute(muted)
                    }
                };
                if !sent(socket.send(message)) {
                    return Turn::Lost;
                }
                order = self.orders.try_recv().ok();
            }
            // what a slow link kept back
            if !sent(socket.flush()) {
                return Turn::Lost;
            }
            loop {
                match socket.read() {
                    Ok(Message::Binary(packet)) => (self.heard)(&packet),
                    Ok(Message::Text(text)) => match told(&text) {
                        Some(Ok((id, you, people))) => {
                            self.room = Some(id.clone());
                            *lost = None;
                            (self.news)(News::Room { id, you, people });
                        }
                        Some(Err(end)) => return Turn::Ended(end),
                        None => {}
                    },
                    Ok(Message::Close(_)) => return Turn::Lost,
                    Ok(_) => {}
                    Err(error) if is_timeout(&error) => break,
                    Err(error) => {
                        log::info!("[voice] the line is lost: {error}");
                        return Turn::Lost;
                    }
                }
                last = Instant::now();
            }
            if last.elapsed() > SILENCE {
                return Turn::Lost;
            }
        }
    }
}

fn mute(muted: bool) -> Message {
    Message::Text(json!({ "type": "mute", "muted": muted }).to_string().into())
}

/// A full link isn't a lost one: the rest goes at the next turn.
fn sent(result: tungstenite::Result<()>) -> bool {
    match result {
        Ok(()) => true,
        Err(error) if is_timeout(&error) => true,
        Err(tungstenite::Error::WriteBufferFull(_)) => true,
        Err(error) => {
            log::info!("[voice] the line is lost: {error}");
            false
        }
    }
}

/// The voices' address, from the live events' one.
fn address(realtime: &str, room: Option<&str>) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(realtime).ok()?;
    let path = url.path().strip_suffix("/realtime")?.to_string();
    url.set_path(&format!("{path}/voice"));
    url.query_pairs_mut()
        .clear()
        .append_pair("room", room.unwrap_or("new"));
    Some(url)
}

type Told = Result<(String, u8, Vec<Person>), End>;

fn told(text: &str) -> Option<Told> {
    #[derive(Deserialize)]
    #[serde(tag = "type", rename_all = "lowercase")]
    enum Said {
        Room {
            id: String,
            you: u8,
            people: Vec<Person>,
        },
        Refused {
            code: String,
        },
    }
    Some(match serde_json::from_str(text).ok()? {
        Said::Room { id, you, people } => Ok((id, you, people)),
        Said::Refused { code } => Err(match code.as_str() {
            "voice/full" => End::Full,
            "voice/elsewhere" => End::Elsewhere,
            _ => End::NotFound,
        }),
    })
}

/// The rooms this player could enter. None: a server without voices.
pub fn rooms(api: &HydraApi) -> Result<Option<Vec<Room>>, ApiError> {
    #[derive(Deserialize)]
    struct Answer {
        rooms: Vec<Room>,
    }
    match api.get("/profile/voice", &[], Options::default()) {
        Ok(body) => Ok(Some(
            serde_json::from_value::<Answer>(body)
                .map(|answer| answer.rooms)
                .unwrap_or_default(),
        )),
        Err(ApiError::Status { status: 404, .. }) => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn invite(api: &HydraApi, room: &str, friend: &str) -> Result<(), ApiError> {
    api.post(
        &format!("/profile/voice/{room}/invite"),
        &json!({ "friendId": friend }),
        Options::default(),
    )
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_keeps_the_servers_own_path() {
        let of = |url: &str, room| address(url, room).map(String::from);
        assert_eq!(
            of("ws://192.168.1.20:3000/realtime", None).as_deref(),
            Some("ws://192.168.1.20:3000/voice?room=new")
        );
        assert_eq!(
            of("wss://pi.example/marelle/realtime", Some("ab c")).as_deref(),
            Some("wss://pi.example/marelle/voice?room=ab+c")
        );
        // Hydra's own server
        assert_eq!(of("wss://ws.example/", None), None);
    }

    #[test]
    fn what_the_room_says_is_read() {
        let room = r#"{"type":"room","id":"r","you":1,"people":[{"place":1,"muted":true,"id":"u","displayName":"Ana","profileImageUrl":null}]}"#;
        let (id, you, people) = told(room).unwrap().unwrap();
        assert_eq!((id.as_str(), you, people.len()), ("r", 1, 1));
        assert!(people[0].muted && people[0].display_name == "Ana");
        let refused = told(r#"{"type":"refused","code":"voice/full"}"#).unwrap();
        assert_eq!(refused, Err(End::Full));
        assert!(told("{}").is_none());
    }
}
