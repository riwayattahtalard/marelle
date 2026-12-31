//! Dev-OS fork: this PC asked by the player's phone, through their own
//! server (`hydra_core::remote_control`): start or close a game, follow and
//! steer the downloads, update or install a port. Off until the player turns
//! it on here, phone by phone (`pages/settings/phones.rs`).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::library::LibraryGame;
use hydra_core::remote_control::{self as remote, Action, Choice, Device, End, Game, Order};
use hydra_core::{own_server, test_mode};
use hydra_downloads::layout;
use hydra_emulators::recompilation as recomp;
use serde_json::{Value, json};

use super::{downloads, games, port_updates};
use crate::{app, ui_thread};

/// The phone asks again every ten seconds while its page is open.
const WATCHED: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_secs(1);
/// The server forgets a state it wasn't told again.
const AGAIN: Duration = Duration::from_secs(20);
/// A game can take a while to show up: redistributables, its store.
const STARTS: Duration = Duration::from_secs(50);
const CLOSES: Duration = Duration::from_secs(15);

#[derive(Default)]
struct State {
    choice: Option<Choice>,
    /// The games last told to the server
    games: Option<Vec<String>>,
    /// The lengths of stories last told
    stories: BTreeMap<String, f64>,
    watched: Option<Instant>,
    devices: Vec<Device>,
    /// The ports a phone asked for, and how far they are
    installs: BTreeMap<String, (String, Option<f64>)>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// A thread is telling what this PC does.
static TELLING: AtomicBool = AtomicBool::new(false);
/// Named once per run: the version may have changed.
static NAMED: AtomicBool = AtomicBool::new(false);

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(state.get_or_insert_with(State::default))
}

pub fn choice() -> Choice {
    state(|s| {
        s.choice
            .get_or_insert_with(|| {
                remote::folder()
                    .map(|folder| Choice::load(&folder))
                    .unwrap_or_default()
            })
            .clone()
    })
}

/// Only the player's own server carries orders, and a phone can't reach the
/// one this PC runs for itself.
pub fn possible() -> bool {
    own_server::saved().is_some_and(|server| !server.local) && app::api().is_logged_in()
}

pub fn pc_name() -> String {
    let name = hydra_cloud_save::util::hostname().unwrap_or_default();
    let name = name.trim();
    if name.is_empty() {
        "PC".into()
    } else {
        name.chars().take(60).collect()
    }
}

/// Keeps what the player chose, then says it to the server.
pub fn choose(change: impl FnOnce(&mut Choice), cx: &mut App) {
    let mut now = choice();
    change(&mut now);
    let saved = remote::folder()
        .ok_or_else(|| std::io::Error::other("no user data folder"))
        .and_then(|folder| now.save(&folder));
    if let Err(error) = saved {
        log::error!("[remote] the choice couldn't be kept: {error}");
        return;
    }
    state(|s| s.choice = Some(now));
    describe(cx);
    cx.refresh_windows();
}

/// The live connection is up: this PC says its name, and what may be asked.
pub fn on_connected(_: &mut App) {
    if !possible() || test_mode::skip("naming this PC on the server") {
        return;
    }
    let was = app::api().is_device();
    let first = !NAMED.swap(true, Ordering::SeqCst);
    let name = pc_name();
    ui_thread::spawn(
        "remote-register",
        move || {
            if was && !first {
                return true;
            }
            let named = app::api().register_device(&name, hydra_core::config::app_version());
            if let Err(error) = &named {
                // a server older than 0.5.0 doesn't know what a device is
                log::info!("[remote] not named on the server: {error}");
                NAMED.store(false, Ordering::SeqCst);
            }
            named.is_ok()
        },
        move |named, cx| {
            if !named {
                return;
            }
            // this connection was opened before the server knew who it is
            if !was && app::api().is_device() {
                super::realtime::reopen();
            }
            state(|s| s.games = None);
            describe(cx);
            refresh_devices();
        },
    );
}

/// Signed out: another account has its own phones.
pub fn on_sign_out() {
    NAMED.store(false, Ordering::SeqCst);
    state(|s| {
        s.games = None;
        s.devices.clear();
        s.watched = None;
    });
}

fn playable() -> Vec<String> {
    let mut keys: Vec<String> = app::library()
        .iter()
        .flat_map(|group| group.members.iter())
        .filter(|game| game.is_playable())
        .map(|game| format!("{}:{}", game.shop(), game.object_id()))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// The library was read again: the phone learns what came and went.
pub fn library_loaded(cx: &mut App) {
    if NAMED.load(Ordering::SeqCst) && choice().on {
        let games = playable();
        if state(|s| s.games.as_ref() != Some(&games)) {
            describe(cx);
        }
    }
}

/// The lengths of the stories came in.
pub fn stories_known(cx: &mut App) {
    if NAMED.load(Ordering::SeqCst)
        && choice().on
        && state(|s| s.stories != super::to_finish::known())
    {
        describe(cx);
    }
}

fn describe(_: &mut App) {
    if !possible() || !app::api().is_device() || test_mode::skip("this PC's games for the phone") {
        return;
    }
    let choice = choice();
    let games = playable();
    let stories = super::to_finish::known();
    ui_thread::spawn(
        "remote-describe",
        move || {
            // one at a time, or an older one could come last
            static TURN: Mutex<()> = Mutex::new(());
            let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
            match remote::describe(&app::api(), &choice, Some(&games), &stories) {
                Ok(()) => state(|s| {
                    s.games = Some(games);
                    s.stories = stories;
                }),
                Err(error) => log::info!("[remote] the server wasn't told: {error}"),
            }
        },
        |(), _| {},
    );
}

// ---- the settings' list

pub fn phones() -> Vec<Device> {
    state(|s| s.devices.iter().filter(|d| d.phone).cloned().collect())
}

pub fn refresh_devices() {
    if !possible() {
        return;
    }
    ui_thread::spawn(
        "remote-devices",
        || remote::devices(&app::api()),
        |found, cx| match found {
            Ok(found) => {
                state(|s| s.devices = found);
                cx.refresh_windows();
            }
            Err(error) => log::info!("[remote] devices: {error}"),
        },
    );
}

pub fn remove(id: String, cx: &mut App) {
    choose(|choice| choice.allow(&id, false), cx);
    ui_thread::spawn(
        "remote-remove",
        move || remote::remove(&app::api(), &id),
        |removed, _| {
            if let Err(error) = removed {
                log::error!("[remote] the phone wasn't removed: {error}");
            }
            refresh_devices();
        },
    );
}

/// The code to scan; `None` when the server doesn't give one.
pub fn pairing(done: impl FnOnce(Option<String>, &mut App) + Send + 'static) {
    ui_thread::spawn(
        "remote-pair",
        || {
            let address = &own_server::saved()?.address;
            remote::pairing(&app::api(), address)
                .inspect_err(|error| log::error!("[remote] no code: {error}"))
                .ok()
        },
        done,
    );
}

// ---- what the server says

/// A live event about devices; false when it is about something else.
pub fn on_event(event: &str, payload: &Value, cx: &mut App) -> bool {
    let id = || {
        payload
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    match event {
        "devicesChanged" => refresh_devices(),
        "devicePaired" => {
            // the player showed the code on this PC, for this phone
            let id = id();
            choose(
                |choice| {
                    choice.on = true;
                    choice.allow(&id, true);
                },
                cx,
            );
            crate::pages::settings::phones::paired(cx);
            refresh_devices();
        }
        "deviceWatch" => watch(),
        "deviceCommand" => {
            let id = id();
            ui_thread::spawn(
                "remote-order",
                move || remote::take(&app::api(), &id),
                |taken, cx| match taken {
                    Ok(Some(order)) => follow(order, cx),
                    Ok(None) => {}
                    Err(error) => log::info!("[remote] an order wasn't taken: {error}"),
                },
            );
        }
        // this PC was taken away from the phone: its next request says so
        "deviceRemoved" => {}
        _ => return false,
    }
    true
}

fn answer(id: String, end: End) {
    log::info!("[remote] order answered: {end:?}");
    std::thread::spawn(move || {
        if let Err(error) = remote::settle(&app::api(), &id, &end) {
            log::info!("[remote] the answer was lost: {error}");
        }
    });
}

/// Waits on a worker for `there`, then answers.
fn when(id: String, wait: Duration, late: &'static str, there: impl Fn() -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if there() {
                return answer(id, End::Done(None));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        answer(id, End::Failed(late));
    });
}

/// The game of this PC's library, and the name it is shown under.
fn known(game: &Game) -> Option<(LibraryGame, String)> {
    app::library().iter().find_map(|group| {
        let member = group
            .members
            .iter()
            .find(|m| m.shop() == game.shop && m.object_id() == game.object_id)?;
        Some((member.clone(), group.game.title().trim().to_string()))
    })
}

fn follow(order: Order, cx: &mut App) {
    let Order { id, from, action } = order;
    log::info!("[remote] {action:?}");
    let refuse = |why| answer(id.clone(), End::Refused(why));
    if !choice().allows(&from) {
        return refuse("not-allowed");
    }
    if test_mode::block("an order of the phone") {
        return refuse("test");
    }
    match action {
        Action::Launch(game) => {
            let key = game.key();
            if !known(&game).is_some_and(|(found, _)| found.is_playable()) {
                return refuse("not-installed");
            }
            if games::is_running_now(&key) {
                return refuse("running");
            }
            if games::running_or_starting() {
                return refuse("busy");
            }
            games::play(&game.shop, &game.object_id, cx);
            when(id, STARTS, "not-seen", move || games::is_running_now(&key));
        }
        Action::Close(game) => {
            let key = game.key();
            if !games::is_running_now(&key) {
                return refuse("not-running");
            }
            games::close(&game.shop, &game.object_id);
            when(id, CLOSES, "still-running", move || {
                !games::is_running_now(&key)
            });
        }
        Action::Stream(game) => {
            let Some((_, name)) = known(&game).filter(|(found, _)| found.is_playable()) else {
                return refuse("not-installed");
            };
            ui_thread::spawn(
                "remote-stream",
                super::streaming::status,
                move |status, _| {
                    let end = if status.running && status.username.is_some() {
                        End::Done(Some(name))
                    } else {
                        End::Refused("no-sunshine")
                    };
                    answer(id, end);
                },
            );
        }
        Action::Pause(game) | Action::Resume(game) | Action::First(game) | Action::Cancel(game)
            if layout::get(&app::db(), &game.key()).is_none() =>
        {
            let _ = game;
            refuse("no-download")
        }
        Action::Pause(game) => {
            if downloads::requires_pause_confirmation(&game.shop, &game.object_id) {
                return refuse("on-pc");
            }
            downloads::pause(&game.shop, &game.object_id, false);
            answer(id, End::Done(None));
        }
        Action::Resume(game) => {
            if downloads::turned_off(&game.shop, &game.object_id).is_some() {
                return refuse("on-pc");
            }
            downloads::resume_then(
                &game.shop,
                &game.object_id,
                "interruptActive",
                move |resumed, _| {
                    answer(
                        id,
                        if resumed {
                            End::Done(None)
                        } else {
                            End::Failed("on-pc")
                        },
                    )
                },
            );
        }
        Action::First(game) => {
            let Some(manager) = downloads::manager() else {
                return refuse("not-ready");
            };
            std::thread::spawn(move || {
                let key = game.key();
                let place = || {
                    let all = layout::all(&app::db());
                    layout::queued_in_order(&all, &layout::record(&app::db()))
                        .iter()
                        .position(|d| layout::id(d) == key)
                };
                while let Some(before) = place().filter(|place| *place > 0) {
                    manager.move_in_queue(&game.shop, &game.object_id, true);
                    if place().is_none_or(|after| after >= before) {
                        break;
                    }
                }
                let first = place() == Some(0);
                answer(
                    id,
                    if first {
                        End::Done(None)
                    } else {
                        End::Failed("not-queued")
                    },
                );
            });
        }
        Action::Cancel(game) => {
            downloads::cancel_and_remove(&game.shop, &game.object_id);
            answer(id, End::Done(None));
        }
        Action::Install(game) => install(id, game),
        Action::Update(slug) => {
            let can = port_updates::entity(cx).is_some_and(|updates| {
                let items = &updates.read(cx).items;
                items.iter().any(|i| i.slug == slug && i.can_start())
            });
            if !can {
                return refuse("on-pc");
            }
            port_updates::start(&slug, cx);
            answer(id, End::Done(None));
        }
        Action::UpdateAll => {
            if port_updates::entity(cx).is_none_or(|updates| updates.read(cx).ready() == 0) {
                return refuse("nothing");
            }
            port_updates::start_all(cx);
            answer(id, End::Done(None));
        }
    }
}

/// A port of the catalog, in the folder Marelle puts them in. The player's
/// own copy of the game, when one is needed, is still shown on the PC.
fn install(id: String, game: Game) {
    ui_thread::spawn(
        "remote-install",
        move || {
            let slug = game.object_id.strip_prefix(hydra_recomp::OBJECT_ID_PREFIX);
            let r = slug.and_then(|slug| recomp::Ref::parse(&game.object_id, slug));
            let Some(r) = r.filter(|_| game.shop == "launchbox") else {
                return answer(id, End::Refused("not-a-port"));
            };
            let catalog = crate::pages::recomp_shelf::local().map(|(catalog, _)| catalog);
            let Some(item) = catalog.as_ref().and_then(|catalog| catalog.find(&r.slug)) else {
                return answer(id, End::Refused("not-in-catalog"));
            };
            let os = hydra_recomp::release::current_os();
            if !item.systems.is_empty() && !item.systems.contains(&os) {
                return answer(id, End::Refused("not-for-pc"));
            }
            let handles = crate::pages::recompilation::handles();
            let now = crate::pages::recompilation::with_ctx(&handles, |ctx| {
                recomp::install_state(ctx.db, &r, ctx.downloads)
            });
            if now.installed || now.is_installing {
                return answer(id, End::Refused("installed"));
            }
            state(|s| s.installs.insert(r.slug.clone(), (item.name.clone(), None)));
            answer(id, End::Done(None));
            let result = crate::pages::recompilation::with_ctx(&handles, |ctx| {
                recomp::install(ctx, &r, None)
            });
            state(|s| s.installs.remove(&r.slug));
            if result.ok {
                crate::pages::recomp_adopt::refresh_library_entries();
            } else {
                log::error!("[remote] {} wasn't installed: {:?}", r.slug, result.reason);
            }
        },
        |(), cx| crate::shell::reload_library(cx),
    );
}

pub fn on_port_event(event: &recomp::Event) {
    if let recomp::Event::Install {
        slug,
        loaded: Some(loaded),
        total: Some(total @ 1..),
        ..
    } = event
    {
        state(|s| {
            if let Some((_, done)) = s.installs.get_mut(slug) {
                *done = Some(*loaded as f64 / *total as f64);
            }
        });
    }
}

// ---- what this PC is doing

fn watch() {
    state(|s| s.watched = Some(Instant::now()));
    if TELLING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut last: Option<(Value, Instant)> = None;
        while state(|s| s.watched.is_some_and(|at| at.elapsed() < WATCHED)) && choice().on {
            let (send, receive) = std::sync::mpsc::channel();
            ui_thread::invoke(move |cx| {
                let _ = send.send(now(cx));
            });
            let Ok(now) = receive.recv_timeout(Duration::from_secs(10)) else {
                break;
            };
            let known = last
                .as_ref()
                .is_some_and(|(told, at)| *told == now && at.elapsed() < AGAIN);
            if !known && remote::tell(&app::api(), &now).is_ok() {
                last = Some((now, Instant::now()));
            }
            std::thread::sleep(TICK);
        }
        TELLING.store(false, Ordering::SeqCst);
    });
}

fn round(number: f64) -> f64 {
    (number * 1000.).round() / 1000.
}

/// Read on the UI thread, once a second at most, while a phone looks.
fn now(cx: &mut App) -> Value {
    let library = app::library();
    let title = |key: &str| {
        library
            .iter()
            .find(|group| {
                group
                    .members
                    .iter()
                    .any(|m| format!("{}:{}", m.shop(), m.object_id()) == key)
            })
            .map(|group| group.game.title().to_string())
    };
    let running: Vec<Value> = games::running_sessions()
        .into_iter()
        .map(|(key, ms)| json!({ "key": key, "title": title(&key), "minutes": ms / 60_000 }))
        .collect();

    let live = downloads::state(cx).map(|d| {
        let d = d.read(cx);
        (d.last_packet.clone(), d.extraction.clone())
    });
    let (packet, extraction) = live.unwrap_or_default();
    let db = app::db();
    let all = layout::all(&db);
    let record = layout::record(&db);
    let order: Vec<String> = layout::queued_in_order(&all, &record)
        .iter()
        .map(layout::id)
        .collect();
    let mut rows: Vec<(usize, Value)> = all
        .iter()
        .filter_map(|download| {
            let key = layout::id(download);
            let packet = packet.as_ref().filter(|p| p.game_id == key);
            let extracting = extraction.as_ref().filter(|(id, _)| *id == key);
            let (place, state) = if extracting.is_some() {
                (0, "extracting")
            } else if packet.is_some() || layout::is_active_like(download) {
                (0, "active")
            } else if let Some(at) = order.iter().position(|id| *id == key) {
                (at + 1, "queued")
            } else if layout::is_errored(download) {
                (usize::MAX, "error")
            } else if layout::is_paused(download) {
                (usize::MAX - 1, "paused")
            } else {
                return None;
            };
            let stored = download.get("progress").and_then(Value::as_f64);
            let progress = extracting
                .map(|(_, done)| *done)
                .or(packet.map(|p| p.progress))
                .or(stored)
                .unwrap_or(0.);
            let seconds = packet
                .map(|p| p.time_remaining / 1000.)
                .filter(|left| left.is_finite() && *left > 0.);
            Some((
                place,
                json!({
                    "key": key,
                    "title": title(&key),
                    "state": state,
                    "progress": round(progress.clamp(0., 1.)),
                    "speed": packet.map(|p| p.download_speed.max(0.).round()),
                    "seconds": seconds.map(f64::round),
                }),
            ))
        })
        .collect();
    rows.sort_by_key(|(place, _)| *place);

    let updates: Vec<Value> = port_updates::entity(cx)
        .map(|updates| {
            let items = &updates.read(cx).items;
            items
                .iter()
                .map(|item| {
                    let progress = match &item.state {
                        port_updates::State::Working(done)
                        | port_updates::State::Building(done) => done.map(|d| round(d as f64)),
                        _ => None,
                    };
                    json!({
                        "id": item.slug,
                        "name": item.name,
                        "line": item.line(),
                        "ready": item.can_start(),
                        "working": matches!(
                            item.state,
                            port_updates::State::Waiting
                                | port_updates::State::Working(_)
                                | port_updates::State::Building(_)
                        ),
                        "progress": progress,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let installs: Vec<Value> = state(|s| {
        s.installs
            .iter()
            .map(|(slug, (name, done))| json!({ "id": slug, "name": name, "progress": done.map(round) }))
            .collect()
    });
    json!({
        "running": running,
        "downloads": rows.into_iter().map(|(_, row)| row).take(100).collect::<Vec<_>>(),
        "updates": updates,
        "installs": installs,
    })
}
