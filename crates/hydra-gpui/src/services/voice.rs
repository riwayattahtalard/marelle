//! Dev-OS fork: talking with friends while playing. The line to the room is
//! `hydra_core::voice`, the sound `hydra_voice`; this keeps the call, what the
//! player chose, and says over the game who comes and goes. Needs the player's
//! own server, reached by the friends too.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::api::Options;
use hydra_core::chat::{self, ProfileFriends, UserFriend};
use hydra_core::test_mode;
use hydra_core::voice::{self as line, End, Line, News, Person, Room};
use hydra_voice::{Call, Device, Settings};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{games, prefs, remote_control, server_away};
use crate::components::toast::Kind;
use crate::marelle::{french, say};
use crate::{app, ui_thread};

const PREF: &str = "voice";
/// How often who is talking is looked at.
const LOOK: Duration = Duration::from_millis(120);
/// An invitation nobody answered.
const RINGS: Duration = Duration::from_secs(60);
/// The same for the rooms, when they change often.
const ROOMS_EVERY: Duration = Duration::from_secs(1);

/// The keys to talk with, by their Windows code.
pub const KEYS: [(i32, &str, &str); 9] = [
    (0, "None", "Aucune"),
    (0x05, "Mouse 4", "Souris 4"),
    (0x06, "Mouse 5", "Souris 5"),
    (0x56, "V", "V"),
    (0x42, "B", "B"),
    (0xA4, "Left Alt", "Alt gauche"),
    (0xA3, "Right Ctrl", "Ctrl droite"),
    (0x77, "F8", "F8"),
    (0x78, "F9", "F9"),
];

/// What the player chose, in the preferences.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choice {
    /// Heard only while the key is held.
    pub hold: bool,
    /// Held to talk, or pressed to close and open the microphone.
    pub key: i32,
    pub clean: bool,
    pub speakers: bool,
    /// In percent.
    pub volume: u32,
    pub input: Option<String>,
    pub output: Option<String>,
    /// Of each friend, by id, in percent.
    pub volumes: BTreeMap<String, u32>,
}

impl Default for Choice {
    fn default() -> Self {
        Choice {
            hold: false,
            key: 0,
            clean: true,
            speakers: false,
            volume: 100,
            input: None,
            output: None,
            volumes: BTreeMap::new(),
        }
    }
}

impl Choice {
    fn settings(&self) -> Settings {
        Settings {
            // without a key to hold, nobody would ever be heard
            key: self.hold && self.key != 0,
            clean: self.clean,
            speakers: self.speakers,
            volume: self.volume as f32 / 100.,
            input: self.input.clone(),
            output: self.output.clone(),
        }
    }

    fn volumes(&self, people: &[Person], me: u8) -> BTreeMap<u8, f32> {
        people
            .iter()
            .filter(|one| one.place != me)
            .map(|one| (one.place, self.volume_of(&one.id) as f32 / 100.))
            .collect()
    }

    pub fn volume_of(&self, id: &str) -> u32 {
        self.volumes.get(id).copied().unwrap_or(100)
    }
}

type Sound = Arc<OnceLock<Call>>;

struct Now {
    /// Tells a call from the one before it.
    number: u64,
    line: Option<Line>,
    sound: Sound,
    /// Cleared when it ends, for the key's thread.
    on: Arc<AtomicBool>,
    room: Option<String>,
    me: u8,
    people: Vec<Person>,
    away: bool,
    muted: bool,
    /// Friends to call as soon as the room is there.
    to_call: Vec<String>,
    called: BTreeSet<String>,
    talking: BTreeSet<u8>,
}

struct Invitation {
    room: String,
    at: Instant,
}

#[derive(Default)]
struct State {
    now: Option<Now>,
    calls: u64,
    rooms: Rc<Vec<Room>>,
    /// The server has no voices: too old, or Hydra's.
    missing: bool,
    friends: Rc<Vec<UserFriend>>,
    devices: [Rc<Vec<Device>>; 2],
    invitation: Option<Invitation>,
    choice: Option<Choice>,
    asked: Option<Instant>,
    asking_again: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}
/// The key watched, for its thread.
static KEY: AtomicI32 = AtomicI32::new(0);

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| f(&mut s.borrow_mut()))
}

fn sampled() -> bool {
    std::env::var_os("HYDRA_DEV_VOICE").is_some()
}

/// Friends can only be met on a server they reach too.
pub fn possible() -> bool {
    sampled() || (remote_control::possible() && !state(|s| s.missing))
}

pub fn choice() -> Choice {
    state(|s| {
        s.choice
            .get_or_insert_with(|| {
                prefs::get()
                    .get(PREF)
                    .and_then(|kept| serde_json::from_value(kept.clone()).ok())
                    .unwrap_or_default()
            })
            .clone()
    })
}

pub fn choose(change: impl FnOnce(&mut Choice), cx: &mut App) {
    let mut now = choice();
    change(&mut now);
    KEY.store(now.key, Ordering::Relaxed);
    state(|s| {
        s.choice = Some(now.clone());
        if let Some(call) = &s.now
            && let Some(sound) = call.sound.get()
        {
            sound.set(now.settings());
            sound.people(now.volumes(&call.people, call.me));
        }
    });
    prefs::update(Map::from_iter([(PREF.into(), json!(now))]), cx);
    cx.refresh_windows();
}

/// Somebody of the call, as the page shows them.
#[derive(Clone, Debug)]
pub struct Face {
    pub id: String,
    pub name: String,
    pub picture: Option<String>,
    pub me: bool,
    pub muted: bool,
    pub talking: bool,
    pub volume: u32,
}

/// The call going on.
#[derive(Clone, Debug)]
pub struct Shown {
    pub people: Vec<Face>,
    pub muted: bool,
    /// The line is being opened, or looked for again.
    pub away: bool,
    pub called: BTreeSet<String>,
    /// Why the microphone isn't heard, in Windows' words.
    pub trouble: Option<String>,
}

pub fn call() -> Option<Shown> {
    if sampled() {
        return Some(sample());
    }
    let choice = choice();
    state(|s| {
        let now = s.now.as_ref()?;
        Some(Shown {
            people: now
                .people
                .iter()
                .map(|one| Face {
                    id: one.id.clone(),
                    name: one.display_name.clone(),
                    picture: one.profile_image_url.clone(),
                    me: one.place == now.me,
                    muted: one.muted,
                    talking: !one.muted && now.talking.contains(&one.place),
                    volume: choice.volume_of(&one.id),
                })
                .collect(),
            muted: now.muted,
            away: now.away || now.room.is_none(),
            called: now.called.clone(),
            trouble: now.sound.get().and_then(Call::microphone_trouble),
        })
    })
}

pub fn in_call() -> bool {
    sampled() || state(|s| s.now.is_some())
}

/// The microphone is open, in a call.
pub fn heard() -> bool {
    state(|s| s.now.as_ref().is_some_and(|now| !now.muted))
}

/// The rooms of friends this player isn't in.
pub fn rooms() -> Vec<Room> {
    if sampled() {
        return Vec::new();
    }
    state(|s| {
        let here = s.now.as_ref().and_then(|now| now.room.clone());
        s.rooms
            .iter()
            .filter(|room| !room.people.is_empty() && Some(&room.id) != here.as_ref())
            .cloned()
            .collect()
    })
}

/// Those who could be called, the ones online first.
pub fn friends() -> Rc<Vec<UserFriend>> {
    if sampled() {
        return Rc::new(sample_friends());
    }
    state(|s| s.friends.clone())
}

pub fn devices(microphones: bool) -> Rc<Vec<Device>> {
    state(|s| s.devices[usize::from(!microphones)].clone())
}

/// The page is opened: what it shows is asked for.
pub fn look(cx: &mut App) {
    ui_thread::spawn(
        "voice-devices",
        || [hydra_voice::devices(true), hydra_voice::devices(false)],
        |devices, cx| {
            state(|s| s.devices = devices.map(Rc::new));
            cx.refresh_windows();
        },
    );
    if !possible() {
        return;
    }
    ask_rooms(cx);
    look_friends();
}

pub fn look_friends() {
    if !remote_control::possible() {
        return;
    }
    let api = app::api();
    ui_thread::spawn(
        "voice-friends",
        move || {
            let take = [("take", "100".to_string()), ("skip", "0".to_string())];
            api.get(chat::PROFILE_FRIENDS_PATH, &take, Options::default())
                .ok()
                .and_then(|body| chat::parse::<ProfileFriends>(&body))
        },
        |answer, cx| {
            if let Some(answer) = answer {
                let mut friends = answer.friends;
                friends.retain(|one| !one.is_official);
                friends.sort_by_key(|one| (!one.online(), one.display_name.to_lowercase()));
                state(|s| s.friends = Rc::new(friends));
                cx.refresh_windows();
            }
        },
    );
}

/// Asks who talks, once a second at most.
fn ask_rooms(cx: &mut App) {
    if !remote_control::possible() {
        return;
    }
    let wait = state(|s| {
        let wait = s.asked.and_then(|at| ROOMS_EVERY.checked_sub(at.elapsed()));
        if wait.is_none() {
            s.asked = Some(Instant::now());
        } else if s.asking_again {
            return Some(None);
        } else {
            s.asking_again = true;
        }
        wait.map(Some)
    });
    if let Some(wait) = wait {
        if let Some(wait) = wait {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                cx.update(|cx| {
                    state(|s| s.asking_again = false);
                    ask_rooms(cx);
                });
            })
            .detach();
        }
        return;
    }
    let api = app::api();
    ui_thread::spawn(
        "voice-rooms",
        move || line::rooms(&api),
        |answer, cx| {
            match answer {
                Ok(rooms) => state(|s| {
                    s.missing = rooms.is_none();
                    s.rooms = Rc::new(rooms.unwrap_or_default());
                }),
                Err(error) => log::info!("[voice] the rooms aren't known: {error}"),
            }
            cx.refresh_windows();
        },
    );
}

/// The live connection is up, or the server answers again.
pub fn on_connected(cx: &mut App) {
    state(|s| s.missing = false);
    ask_rooms(cx);
}

/// Signed out, or another server.
pub fn on_sign_out() {
    let call = state(|s| {
        s.rooms = Rc::default();
        s.friends = Rc::default();
        s.invitation = None;
        s.now.take()
    });
    if let Some(call) = call {
        call.end();
    }
}

/// What the server says; whether it was for here.
pub fn on_event(event: &str, payload: &Value, cx: &mut App) -> bool {
    match event {
        "voiceChanged" => ask_rooms(cx),
        "voiceInvite" => {
            let text = |value: &Value, key: &str| {
                value
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string()
            };
            let from = payload.get("from").unwrap_or(&Value::Null);
            let invitation = Invitation {
                room: text(payload, "room"),
                at: Instant::now(),
            };
            let name = text(from, "displayName");
            state(|s| s.invitation = Some(invitation));
            let title = if french() {
                format!("{name} vous appelle")
            } else {
                format!("{name} is calling you")
            };
            let how = say(
                "Open « Voice » in Marelle to answer.",
                "Ouvrez « Vocal » dans Marelle pour répondre.",
            );
            if games::any_running() {
                crate::screenshots::feedback::show_note(title, how.into(), cx);
            } else {
                super::notify::show_clickable_async(
                    title,
                    how.into(),
                    from.get("profileImageUrl")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    || {
                        ui_thread::invoke(|cx| {
                            super::deeplink::show_main_window(cx);
                            if !crate::big_picture::open_page("/voice", cx) {
                                crate::shell::navigate("/voice", cx);
                            }
                        });
                    },
                );
            }
            cx.refresh_windows();
        }
        _ => return false,
    }
    true
}

/// Enters a room, or opens one.
pub fn enter(room: Option<String>, cx: &mut App) {
    open(room, Vec::new(), cx);
}

/// Calls a friend, in this room or a new one.
pub fn invite(friend: &str, cx: &mut App) {
    let room = state(|s| {
        let now = s.now.as_mut()?;
        now.called.insert(friend.into());
        if now.room.is_none() {
            now.to_call.push(friend.into());
        }
        Some(now.room.clone())
    });
    match room {
        Some(Some(room)) => send_invitation(room, friend.into()),
        Some(None) => {}
        None => open(None, vec![friend.into()], cx),
    }
    cx.refresh_windows();
}

fn send_invitation(room: String, friend: String) {
    let api = app::api();
    ui_thread::spawn(
        "voice-invite",
        move || line::invite(&api, &room, &friend).map_err(|error| (friend, error)),
        |result, cx| {
            if let Err((friend, error)) = result {
                log::info!("[voice] not invited: {error}");
                state(|s| {
                    if let Some(now) = &mut s.now {
                        now.called.remove(&friend);
                    }
                });
                cx.refresh_windows();
            }
        },
    );
}

fn open(room: Option<String>, to_call: Vec<String>, cx: &mut App) {
    if !possible() || sampled() || test_mode::block("a voice call") {
        return;
    }
    if let Some(before) = state(|s| s.now.take()) {
        before.end();
    }
    let choice = choice();
    let number = state(|s| {
        s.calls += 1;
        s.invitation = None;
        s.calls
    });
    let sound: Sound = Arc::default();
    let heard = sound.clone();
    let opened = Line::open(
        app::api(),
        room,
        false,
        move |news| ui_thread::invoke(move |cx| on_news(number, news, cx)),
        move |packet| {
            if let Some(sound) = heard.get() {
                sound.receive(packet);
            }
        },
    );
    let line = match opened {
        Ok(line) => line,
        Err(error) => {
            log::error!("[voice] {error}");
            return;
        }
    };
    let speak = line.speak();
    let _ = sound.set(Call::start(choice.settings(), false, move |packet| {
        speak.voice(packet)
    }));
    let on = Arc::new(AtomicBool::new(true));
    KEY.store(choice.key, Ordering::Relaxed);
    watch_key(sound.clone(), on.clone());
    state(|s| {
        s.now = Some(Now {
            number,
            line: Some(line),
            sound,
            on,
            room: None,
            me: 0,
            people: Vec::new(),
            away: false,
            muted: false,
            called: to_call.iter().cloned().collect(),
            to_call,
            talking: BTreeSet::new(),
        });
    });
    follow(number, cx);
    cx.refresh_windows();
}

impl Now {
    fn end(mut self) {
        self.on.store(false, Ordering::Release);
        // the microphone closes now, whatever still holds the line
        if let Some(sound) = self.sound.get() {
            sound.stop();
        }
        self.line.take();
    }
}

pub fn hang_up(cx: &mut App) {
    if let Some(now) = state(|s| s.now.take()) {
        now.end();
    }
    ask_rooms(cx);
    cx.refresh_windows();
}

pub fn toggle_mute(cx: &mut App) {
    let muted = state(|s| {
        let now = s.now.as_mut()?;
        now.muted = !now.muted;
        if let Some(line) = &now.line {
            line.mute(now.muted);
        }
        if let Some(sound) = now.sound.get() {
            sound.mute(now.muted);
        }
        Some(now.muted)
    });
    if let Some(muted) = muted
        && games::any_running()
    {
        crate::screenshots::feedback::show_note(
            if muted {
                say("Microphone off", "Micro coupé")
            } else {
                say("Microphone on", "Micro ouvert")
            }
            .into(),
            String::new(),
            cx,
        );
    }
    cx.refresh_windows();
}

/// A back button of the Ally: the microphone, or the answer to a call.
pub fn press(cx: &mut App) {
    if in_call() {
        toggle_mute(cx);
        return;
    }
    let room = state(|s| {
        let one = s.invitation.take()?;
        (one.at.elapsed() < RINGS).then_some(one.room)
    });
    match room {
        Some(room) => enter(Some(room), cx),
        None => log::info!("[voice] nobody to talk with"),
    }
}

/// Who came and who left, by their ids.
fn changes(before: &[Person], after: &[Person], me: u8) -> (Vec<String>, Vec<String>) {
    let names = |from: &[Person], not_in: &[Person]| {
        from.iter()
            .filter(|one| one.place != me && !not_in.iter().any(|other| other.id == one.id))
            .map(|one| one.display_name.clone())
            .collect()
    };
    (names(after, before), names(before, after))
}

fn on_news(number: u64, news: News, cx: &mut App) {
    if state(|s| s.now.as_ref().is_none_or(|now| now.number != number)) {
        return;
    }
    match news {
        News::Room { id, you, people } => {
            let choice = choice();
            let (came, left, to_call) = state(|s| {
                let Some(now) = &mut s.now else {
                    return Default::default();
                };
                let first = now.room.is_none();
                let (mut came, left) = changes(&now.people, &people, you);
                if first {
                    // they were there before
                    came.clear();
                }
                if let Some(sound) = now.sound.get() {
                    sound.people(choice.volumes(&people, you));
                }
                for one in &people {
                    now.called.remove(&one.id);
                }
                now.room = Some(id.clone());
                now.me = you;
                now.people = people;
                now.away = false;
                (came, left, std::mem::take(&mut now.to_call))
            });
            for friend in to_call {
                send_invitation(id.clone(), friend);
            }
            if games::any_running() {
                let line = |names: &[String], en: &str, fr: &str| {
                    (!names.is_empty())
                        .then(|| format!("{} {}", names.join(", "), if french() { fr } else { en }))
                };
                let said = line(&came, "joined", "vous rejoint")
                    .or_else(|| line(&left, "left", "est parti"));
                if let Some(said) = said {
                    crate::screenshots::feedback::show_note(say("Voice", "Vocal").into(), said, cx);
                }
            }
        }
        News::Away => state(|s| {
            if let Some(now) = &mut s.now {
                now.away = true;
            }
        }),
        News::Ended(end) => {
            if let Some(now) = state(|s| s.now.take()) {
                now.end();
            }
            if end == End::Old {
                state(|s| s.missing = true);
            }
            server_away::tell(
                Kind::Warning,
                say("The call is over", "L’appel est terminé"),
                match end {
                    End::NotFound => say(
                        "Nobody is in this room any more.",
                        "Il n’y a plus personne dans ce salon.",
                    ),
                    End::Full => say("This room is full.", "Ce salon est complet."),
                    End::Elsewhere => say(
                        "You are talking from another PC now.",
                        "Vous parlez maintenant depuis un autre PC.",
                    ),
                    End::Old => say(
                        "Your server must be updated first.",
                        "Votre serveur doit d’abord être mis à jour.",
                    ),
                    End::Lost => say("The server was lost.", "Le serveur ne répond plus."),
                }
                .into(),
                cx,
            );
            ask_rooms(cx);
        }
    }
    cx.refresh_windows();
}

/// Shows who talks, while somebody can see it.
fn follow(number: u64, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            let goes_on = cx.update(|cx| {
                let changed = state(|s| {
                    let now = s.now.as_mut().filter(|now| now.number == number)?;
                    let sound = now.sound.get()?;
                    let mut talking: BTreeSet<u8> = sound.others_talking().into_iter().collect();
                    if sound.talking() {
                        talking.insert(now.me);
                    }
                    let changed = talking != now.talking;
                    now.talking = talking;
                    Some(changed)
                });
                if changed == Some(true) && cx.active_window().is_some() {
                    cx.refresh_windows();
                }
                changed.is_some()
            });
            if !goes_on {
                break;
            }
        }
    })
    .detach();
}

/// The key to talk, or to close and open the microphone, also over a game.
#[cfg(windows)]
fn watch_key(sound: Sound, on: Arc<AtomicBool>) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let watch = move || {
        let mut before = true;
        while on.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(15));
            let key = KEY.load(Ordering::Relaxed);
            // SAFETY: a plain call with a key's code
            let held = key != 0 && unsafe { GetAsyncKeyState(key) } < 0;
            if held == before {
                continue;
            }
            before = held;
            if let Some(sound) = sound.get() {
                sound.key(held);
            }
            if held {
                ui_thread::invoke(|cx| {
                    if !choice().hold {
                        toggle_mute(cx);
                    }
                });
            }
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("voice-key".into())
        .spawn(watch)
    {
        log::warn!("[voice] {error}");
    }
}

#[cfg(not(windows))]
fn watch_key(_: Sound, _: Arc<AtomicBool>) {}

/// A ready-made message to a friend, where there is no chat (Big Picture).
pub fn write(friend: &str, text: &'static str) {
    let (api, path) = (app::api(), chat::chat_path(friend, "messages"));
    let body = json!({ "body": text, "clientNonce": uuid::Uuid::new_v4().to_string() });
    ui_thread::spawn(
        "voice-message",
        move || api.post(&path, &body, Options::default()),
        move |sent, cx| {
            let (kind, title) = match sent {
                Ok(_) => (Kind::Success, say("Sent", "Envoyé")),
                Err(error) => {
                    log::info!("[voice] a message wasn't sent: {error}");
                    (Kind::Warning, say("Not sent", "Pas envoyé"))
                }
            };
            server_away::tell(kind, title, text.into(), cx);
        },
    );
}

/// `HYDRA_DEV_VOICE=1`: a made-up call, for captures.
fn sample() -> Shown {
    let face = |name: &str, me, muted, talking| Face {
        id: name.into(),
        name: name.into(),
        picture: None,
        me,
        muted,
        talking,
        volume: 100,
    };
    Shown {
        people: vec![
            face("Alex", true, false, true),
            face("Inès", false, false, true),
            face("Karim", false, true, false),
        ],
        muted: false,
        away: false,
        called: BTreeSet::from(["Léo".into()]),
        trouble: None,
    }
}

fn sample_friends() -> Vec<UserFriend> {
    let friend = |name: &str, online: bool, game: Option<&str>| UserFriend {
        id: name.into(),
        display_name: name.into(),
        is_online: Some(online),
        current_game: game.map(|title| chat::FriendGame {
            title: title.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    vec![
        friend("Léo", true, Some("ELDEN RING")),
        friend("Sarah", true, None),
        friend("Tom", false, None),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(place: u8, id: &str) -> Person {
        Person {
            place,
            id: id.into(),
            display_name: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn who_came_and_who_left() {
        let before = [person(0, "me"), person(1, "ana")];
        let after = [person(0, "me"), person(1, "ben")];
        let (came, left) = changes(&before, &after, 0);
        assert_eq!((came, left), (vec!["ben".into()], vec!["ana".into()]));
    }

    #[test]
    fn a_choice_reads_what_it_wrote_and_what_is_older() {
        let mut choice = Choice::default();
        choice.volumes.insert("ana".into(), 50);
        let read: Choice = serde_json::from_value(json!(choice)).unwrap();
        assert_eq!(read, choice);
        let old: Choice = serde_json::from_value(json!({ "hold": true })).unwrap();
        // no key to hold yet
        assert!(old.hold && old.clean && !old.settings().key);
        let people = [person(0, "me"), person(2, "ana"), person(3, "ben")];
        let volumes = choice.volumes(&people, 0);
        assert_eq!(volumes, BTreeMap::from([(2, 0.5), (3, 1.)]));
    }
}
