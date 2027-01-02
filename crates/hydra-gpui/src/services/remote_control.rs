//! Dev-OS fork: this PC asked by the player's phone, through their own
//! server (`hydra_core::remote_control`): start or close a game, follow and
//! steer the downloads, update or install a port. Off until the player turns
//! it on here, phone by phone (`pages/settings/phones.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::library::LibraryGame;
use hydra_core::remote_control::{
    self as remote, Action, Choice, Device, End, Game, Last, Order, Told,
};
use hydra_core::{own_server, test_mode};
use hydra_downloads::layout;
use hydra_emulators::recompilation as recomp;
use serde_json::{Value, json};

use super::{downloads, features, games, port_updates, remote_downloads};
use crate::{app, ui_thread};

/// The phone asks again every ten seconds while its page is open.
const WATCHED: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_secs(1);
/// The server forgets a state it wasn't told again.
const AGAIN: Duration = Duration::from_secs(20);
/// A game can take a while to show up: redistributables, its store.
const STARTS: Duration = Duration::from_secs(50);
const CLOSES: Duration = Duration::from_secs(15);
const DISKS_AGAIN: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State {
    choice: Option<Choice>,
    /// What the server was last told
    told: Option<Told>,
    watched: Option<Instant>,
    devices: Vec<Device>,
    /// The ports a phone asked for, and how far they are
    installs: BTreeMap<String, (String, Option<f64>)>,
    /// The games whose download a phone asked for, until it is in the list
    starting: BTreeSet<String>,
    last: Option<Last>,
    /// The last game was looked for in what is kept
    looked: bool,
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
            state(|s| s.told = None);
            describe(cx);
            refresh_devices();
        },
    );
}

/// Signed out: another account has its own phones.
pub fn on_sign_out() {
    NAMED.store(false, Ordering::SeqCst);
    state(|s| {
        s.told = None;
        s.devices.clear();
        s.watched = None;
    });
}

fn playable() -> BTreeMap<String, u64> {
    app::library()
        .iter()
        .flat_map(|group| group.members.iter())
        .filter(|game| game.is_playable())
        .map(|game| {
            let bytes = game
                .get("installedSizeInBytes")
                .and_then(Value::as_f64)
                .filter(|bytes| bytes.is_finite() && *bytes > 0. && *bytes < 1e15)
                .unwrap_or(0.);
            (
                format!("{}:{}", game.shop(), game.object_id()),
                bytes as u64,
            )
        })
        .collect()
}

/// Those another PC may copy.
fn lent() -> Vec<String> {
    app::library()
        .iter()
        .flat_map(|group| group.members.iter())
        .filter(|game| super::pc_copy::can_lend(game))
        .map(|game| format!("{}:{}", game.shop(), game.object_id()))
        .collect()
}

/// The last game played here.
const LAST: &str = "remote-last";

fn last() -> Option<Last> {
    state(|s| {
        if !s.looked {
            s.looked = true;
            s.last = app::storage_get(LAST)
                .and_then(|text| serde_json::from_str::<Last>(&text).ok())
                // Marelle was closed before the game was
                .map(|last| Last {
                    playing: false,
                    ..last
                });
        }
        s.last.clone()
    })
}

/// The games that run changed: the other PCs can offer to go on.
pub fn on_running(running: &std::collections::HashSet<String>, cx: &mut App) {
    let before = last();
    let now = chrono::Utc::now().timestamp_millis();
    let next = match &before {
        Some(last) if last.playing && running.contains(&last.game) => return,
        Some(last) if last.playing => Last {
            game: last.game.clone(),
            at: now,
            playing: false,
        },
        _ => match running.iter().next() {
            Some(game) => Last {
                game: game.clone(),
                at: now,
                playing: true,
            },
            None => return,
        },
    };
    app::storage_set(LAST, &serde_json::to_string(&next).unwrap_or_default());
    state(|s| s.last = Some(next));
    if NAMED.load(Ordering::SeqCst) && !choice().hide_games {
        describe(cx);
    }
}

/// A game played on another PC after the last one here.
#[derive(Clone, Debug, PartialEq)]
pub struct GoOn {
    pub pc: String,
    pub title: String,
    pub game: LibraryGame,
    pub at: i64,
}

const DISMISSED: &str = "remote-go-on-dismissed";
/// Older than this, it is no longer something to go on with.
const RECENT_MS: i64 = 14 * 24 * 3_600_000;

fn latest(devices: &[Device], here: i64, now: i64) -> Option<(String, Last)> {
    devices
        .iter()
        .filter(|device| !device.phone && !device.mine)
        .filter_map(|device| {
            let last = device.last.clone()?;
            // still being played there
            let there = last.playing && device.online;
            (!there && last.at > here && now - last.at < RECENT_MS)
                .then(|| (device.name.clone(), last))
        })
        .max_by_key(|(_, last)| last.at)
}

pub fn go_on() -> Option<GoOn> {
    let now = chrono::Utc::now().timestamp_millis();
    let dismissed = app::storage_get(DISMISSED)
        .and_then(|at| at.parse().ok())
        .unwrap_or(0);
    let here = last().map_or(0, |last| last.at).max(dismissed);
    let (pc, last) = if std::env::var_os("HYDRA_DEV_PCS").is_some() {
        let library = app::library();
        let game = &library.first()?.game;
        let last = Last {
            game: format!("{}:{}", game.shop(), game.object_id()),
            at: now - 26 * 3_600_000,
            playing: false,
        };
        (last.at > dismissed).then(|| ("PC-SALON".to_string(), last))?
    } else {
        state(|s| latest(&s.devices, here, now))?
    };
    let (shop, object_id) = last.game.split_once(':')?;
    let (game, title) = known(&Game {
        shop: shop.into(),
        object_id: object_id.into(),
    })?;
    Some(GoOn {
        pc,
        title,
        game,
        at: last.at,
    })
}

impl GoOn {
    /// "Joué hier sur PC-SALON"
    pub fn line(&self) -> String {
        use crate::marelle::{french, say};
        use chrono::{Local, TimeZone};
        let day = |ms| {
            Local
                .timestamp_millis_opt(ms)
                .single()
                .map(|at| at.date_naive())
        };
        let days = day(chrono::Utc::now().timestamp_millis())
            .zip(day(self.at))
            .map_or(0, |(now, then)| (now - then).num_days());
        let when = match days {
            ..=0 => say("today", "aujourd'hui").to_string(),
            1 => say("yesterday", "hier").to_string(),
            days if french() => format!("il y a {days} jours"),
            days => format!("{days} days ago"),
        };
        if french() {
            format!("Joué {when} sur {}", self.pc)
        } else {
            format!("Played {when} on {}", self.pc)
        }
    }

    /// Its save doesn't come by itself.
    pub fn save_stays(&self) -> bool {
        use hydra_cloud_save::automatic::{Mode, read_mode};
        read_mode(&app::db(), self.game.object_id(), self.game.shop()) == Mode::Disabled
    }

    fn copy(&self) -> Option<super::elsewhere::Offer> {
        super::elsewhere::offers(&self.game).into_iter().find(|o| {
            matches!(
                o,
                super::elsewhere::Offer::Copy(..) | super::elsewhere::Offer::Copying(..)
            )
        })
    }

    pub fn label(&self) -> String {
        use crate::marelle::say;
        if self.game.is_playable() {
            return say("Go on here", "Reprendre ici").into();
        }
        self.copy().map_or_else(
            || say("See the game", "Voir le jeu").into(),
            |offer| offer.label(),
        )
    }

    /// For a narrow cell: how far its copy is, else [`Self::line`].
    pub fn short(&self) -> String {
        let key = format!("{}:{}", self.game.shop(), self.game.object_id());
        super::pc_copy::progress_label(&key).unwrap_or_else(|| self.line())
    }

    /// Starts it (its save is fetched on the way), or brings it here first.
    pub fn take(self, cx: &mut App) {
        if self.game.is_playable() {
            return games::play(self.game.shop(), self.game.object_id(), cx);
        }
        if let Some(offer) = self.copy() {
            return offer.take(cx);
        }
        let path = format!(
            "/game/{}/{}?title={}",
            self.game.shop(),
            self.game.object_id(),
            crate::nav::encode(&self.title)
        );
        if crate::big_picture::is_open() {
            crate::big_picture::navigate(&path, cx);
        } else {
            crate::shell::navigate(&path, cx);
        }
    }

    pub fn dismiss(&self, cx: &mut App) {
        app::storage_set(DISMISSED, &self.at.to_string());
        cx.refresh_windows();
    }
}

/// Something is told of the games: to the phones, or to the other PCs.
fn tells(choice: &Choice) -> bool {
    choice.on || !choice.hide_games
}

/// The library was read again: the phone learns what came and went.
pub fn library_loaded(cx: &mut App) {
    if NAMED.load(Ordering::SeqCst) && tells(&choice()) {
        let (games, lent) = (playable(), lent());
        if state(|s| {
            s.told
                .as_ref()
                .is_none_or(|told| told.games != games || told.lent != lent)
        }) {
            describe(cx);
        }
    }
}

/// The lengths of the stories came in.
pub fn stories_known(cx: &mut App) {
    if NAMED.load(Ordering::SeqCst)
        && choice().on
        && state(|s| {
            s.told
                .as_ref()
                .is_none_or(|told| told.stories != super::to_finish::known())
        })
    {
        describe(cx);
    }
}

fn describe(_: &mut App) {
    if !possible() || !app::api().is_device() || test_mode::skip("this PC's games for the phone") {
        return;
    }
    let choice = choice();
    let mut told = Told {
        games: playable(),
        stories: super::to_finish::known(),
        macs: Vec::new(),
        lent: lent(),
        last: last(),
    };
    ui_thread::spawn(
        "remote-describe",
        move || {
            // one at a time, or an older one could come last
            static TURN: Mutex<()> = Mutex::new(());
            let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
            if choice.on && choice.power {
                told.macs = super::network_cards::macs();
            }
            match remote::describe(&app::api(), &choice, &told) {
                Ok(()) => state(|s| s.told = Some(told)),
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

/// The other PCs that are on.
pub fn other_pcs() -> Vec<Device> {
    if std::env::var_os("HYDRA_DEV_PCS").is_some() {
        return vec![Device {
            id: "sample".into(),
            name: "PC-SALON".into(),
            phone: false,
            web: false,
            online: true,
            mine: false,
            installed: BTreeMap::new(),
            pcs: true,
            lent: app::library()
                .iter()
                .flat_map(|group| group.members.iter())
                .map(|game| format!("{}:{}", game.shop(), game.object_id()))
                .collect(),
            last: None,
        }];
    }
    state(|s| {
        s.devices
            .iter()
            .filter(|device| !device.phone && !device.mine && device.online)
            .cloned()
            .collect()
    })
}

/// The player's other PCs that have the game: their names, its bytes there
/// (0: unknown), and whether they are on.
pub fn elsewhere(game: &LibraryGame) -> Vec<(String, u64, bool)> {
    let key = format!("{}:{}", game.shop(), game.object_id());
    if std::env::var_os("HYDRA_DEV_PCS").is_some() {
        return vec![("PC-SALON".into(), 48_318_382_080, true)];
    }
    state(|s| {
        s.devices
            .iter()
            .filter(|device| !device.phone && !device.mine)
            .filter_map(|device| {
                let bytes = *device.installed.get(&key)?;
                Some((device.name.clone(), bytes, device.online))
            })
            .collect()
    })
}

/// The row of a game's page: "PC-SALON · 45 GB".
pub fn elsewhere_row(game: &LibraryGame) -> Option<(&'static str, String)> {
    let pcs: Vec<String> = elsewhere(game)
        .into_iter()
        .map(|(name, bytes, _)| match bytes {
            0 => name,
            bytes => format!("{name} · {}", crate::downloads_face::size(bytes as f64)),
        })
        .collect();
    let label = if game.is_playable() {
        crate::marelle::say("Also on", "Aussi sur")
    } else {
        crate::marelle::say("Installed on", "Installé sur")
    };
    (!pcs.is_empty()).then(|| (label, pcs.join(", ")))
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
    let accepted = choice().accepts(&order);
    let Order { id, action, .. } = order;
    log::info!("[remote] {action:?}");
    let refuse = |why| answer(id.clone(), End::Refused(why));
    if !accepted {
        return refuse("not-allowed");
    }
    if test_mode::block("an order of a phone or a PC") {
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
        Action::Hold(game) => {
            let key = game.key();
            if !games::is_running_now(&key) && !games::running_keys().contains(&key) {
                return refuse("not-running");
            }
            std::thread::spawn(move || {
                let end = match super::game_pause::hold(&key) {
                    Ok(()) => End::Done(None),
                    Err(why) => End::Refused(why.word()),
                };
                answer(id, end);
                ui_thread::invoke(|cx| cx.refresh_windows());
            });
        }
        Action::Unhold(game) => {
            std::thread::spawn(move || {
                let end = match super::game_pause::resume(&game.key()) {
                    Ok(()) => End::Done(None),
                    Err(why) => End::Refused(why.word()),
                };
                answer(id, end);
                ui_thread::invoke(|cx| cx.refresh_windows());
            });
        }
        Action::Screenshot | Action::Clip => {
            if !games::any_running() {
                return refuse("not-running");
            }
            if action == Action::Screenshot {
                crate::screenshots::input::trigger(
                    crate::screenshots::capture::TriggerSource::Keyboard,
                );
            } else {
                if !crate::screenshots::clips::ready() {
                    return refuse("no-clips");
                }
                crate::screenshots::clips::save();
            }
            answer(id, End::Done(None));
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
        Action::Versions(game) => {
            let means = means(cx);
            std::thread::spawn(move || {
                let found = remote_downloads::versions(&game, &means);
                answer(
                    id,
                    if found.is_empty() {
                        End::Refused("no-version")
                    } else {
                        End::Versions(found)
                    },
                );
            });
        }
        Action::Download(game, version) => download(id, game, version, cx),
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
        Action::Share(game) => {
            let Some((found, title)) = known(&game) else {
                return refuse("not-installed");
            };
            // on a thread of its own: a big folder takes a while to list
            std::thread::spawn(move || answer(id, super::pc_copy::lend(&found, title)));
        }
        Action::Suspend | Action::PowerOff => {
            if !choice().power {
                return refuse("no-power");
            }
            let off = action == Action::PowerOff;
            // what the game didn't save would be lost
            if off && games::running_or_starting() {
                return refuse("playing");
            }
            power(id, off);
        }
    }
}

fn means(cx: &App) -> remote_downloads::Means {
    let prefs = app::preferences();
    let token = |key: &str| {
        prefs
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|token| !token.is_empty())
    };
    remote_downloads::Means {
        context: hydra_core::repacks::OptionsContext {
            real_debrid_token: token("realDebridApiToken"),
            premiumize_token: token("premiumizeApiToken"),
            all_debrid_token: token("allDebridApiToken"),
            torbox_token: token("torBoxApiToken"),
            subscription: app::session(cx).read(cx).has_subscription,
        },
        enabled: features::enabled_downloaders(),
        multipart: features::enabled("MULTIPART_HOSTER_DOWNLOADS"),
    }
}

/// One of the versions this PC told the phone about, as the download dialog
/// would start it. A game that is here or on its way is left alone: starting
/// again would throw away what came.
fn download(id: String, game: Game, version: String, cx: &mut App) {
    let key = game.key();
    let there = known(&game);
    if there.as_ref().is_some_and(|(found, _)| found.is_playable()) {
        return answer(id, End::Refused("here"));
    }
    if layout::get(&app::db(), &key).is_some() {
        return answer(id, End::Refused("downloading"));
    }
    if downloads::manager().is_none() {
        return answer(id, End::Refused("not-ready"));
    }
    if !state(|s| s.starting.insert(key.clone())) {
        return answer(id, End::Refused("downloading"));
    }
    let over = move |id: String, end: End| {
        state(|s| s.starting.remove(&key));
        answer(id, end);
    };
    let (title, means) = (there.map(|(_, title)| title), means(cx));
    ui_thread::spawn(
        "remote-download",
        move || remote_downloads::prepare(&game, &version, title, &means),
        move |ready, cx| {
            let payload = match ready {
                Ok(payload) => payload,
                Err(why) => return over(id, End::Refused(why)),
            };
            let done = move |started: Result<(), String>, _: &mut App| {
                if let Err(error) = &started {
                    log::info!("[remote] the download didn't start: {error}");
                }
                let failed = End::Failed("no-start");
                over(id, started.map_or(failed, |()| End::Done(None)));
            };
            if downloads::has_active_download(cx) {
                downloads::add_to_queue(payload, done, cx);
            } else {
                downloads::start(payload, done, cx);
            }
        },
    );
}

/// Answers first: a PC that sleeps can't. Whoever sits in front of it sees
/// why. Windows still lets a program with unsaved work stop it.
fn power(id: String, off: bool) {
    use crate::marelle::say;
    use hydra_core::system_power::{SystemPower, SystemPowerAction};
    super::notify::show_silent(
        if off {
            say("This PC is turning off", "Ce PC va s'éteindre")
        } else {
            say("This PC is going to sleep", "Ce PC va se mettre en veille")
        }
        .into(),
        say("Asked from your phone.", "Demandé depuis votre téléphone.").into(),
    );
    std::thread::spawn(move || {
        if let Err(error) = remote::settle(&app::api(), &id, &End::Done(None)) {
            log::info!("[remote] the answer was lost: {error}");
        }
        std::thread::sleep(Duration::from_secs(5));
        let action = if off {
            SystemPowerAction::PowerOff
        } else {
            SystemPowerAction::Suspend
        };
        // a game may have been started meanwhile; the action logs its failure
        if off && games::running_or_starting() {
            log::info!("[remote] a game was started: this PC stays on");
        } else {
            let _ = SystemPower::new().execute(action);
        }
    });
}

/// The free room of the drives the games are on. Not on the UI thread: a
/// drive that sleeps takes seconds to answer.
fn disks(drives: &Value) -> Value {
    drives
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|drive| {
            let root = format!("{drive}\\");
            let usage = hydra_downloads::manager::disk_usage(std::path::Path::new(&root))?;
            Some(json!({ "name": drive, "free": usage.free, "total": usage.total }))
        })
        .collect()
}

/// `D:` of `d:\Games\a.exe`; nothing of a network folder.
fn drive_of(path: &str) -> Option<String> {
    let (letter, rest) = path.split_at_checked(1)?;
    (letter.as_bytes()[0].is_ascii_alphabetic() && rest.starts_with(':'))
        .then(|| format!("{}:", letter.to_ascii_uppercase()))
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
        let mut room: Option<(Value, Value, Instant)> = None;
        while state(|s| s.watched.is_some_and(|at| at.elapsed() < WATCHED)) && choice().on {
            let (send, receive) = std::sync::mpsc::channel();
            ui_thread::invoke(move |cx| {
                let _ = send.send(now(cx));
            });
            let Ok(mut now) = receive.recv_timeout(Duration::from_secs(10)) else {
                break;
            };
            let drives = now["disks"].take();
            if room
                .as_ref()
                .is_none_or(|(of, _, at)| *of != drives || at.elapsed() > DISKS_AGAIN)
            {
                room = Some((drives.clone(), disks(&drives), Instant::now()));
            }
            now["disks"] = room
                .as_ref()
                .map(|(_, room, _)| room.clone())
                .unwrap_or_default();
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
        .map(|(key, ms)| {
            json!({
                "key": key,
                "title": title(&key),
                "minutes": ms / 60_000,
                "held": super::game_pause::is_held(&key),
                "canHold": super::game_pause::possible(),
            })
        })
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
    let drives: std::collections::BTreeSet<String> = library
        .iter()
        .flat_map(|group| group.members.iter())
        .filter_map(|game| drive_of(game.executable_path()?))
        .collect();
    json!({
        "running": running,
        "downloads": rows.into_iter().map(|(_, row)| row).take(100).collect::<Vec<_>>(),
        "updates": updates,
        "installs": installs,
        "clips": crate::screenshots::clips::ready(),
        "battery": super::battery::charge()
            .map(|(percent, plugged)| json!({ "percent": percent, "plugged": plugged })),
        // their free room is read by the thread that tells
        "disks": drives,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_game_elsewhere_is_offered() {
        let pc = |name: &str, at: i64, playing: bool, online: bool| Device {
            id: name.into(),
            name: name.into(),
            phone: false,
            web: false,
            online,
            mine: name == "ici",
            installed: BTreeMap::new(),
            pcs: false,
            lent: Vec::new(),
            last: Some(Last {
                game: "steam:400".into(),
                at,
                playing,
            }),
        };
        let now = 2 * RECENT_MS;
        let offered = |devices: &[Device], here: i64| latest(devices, here, now).map(|(pc, _)| pc);
        let tower = pc("tour", now - 10, false, true);
        let both = [pc("ici", now - 1, false, true), tower.clone()];
        assert_eq!(offered(&both, now - 20).as_deref(), Some("tour"));
        // played here since
        assert_eq!(offered(&both, now - 5), None);
        assert_eq!(offered(&[pc("tour", now - 10, true, true)], 0), None);
        // it was turned off in the middle of the game
        assert!(offered(&[pc("tour", now - 10, true, false)], 0).is_some());
        assert_eq!(offered(&[pc("tour", 5, false, true)], 0), None);
    }

    #[test]
    fn the_drive_of_a_game() {
        assert_eq!(super::drive_of(r"d:\Jeux\a.exe").as_deref(), Some("D:"));
        for none in [r"\\nas\Jeux\a.exe", "/games/a", "", "é:"] {
            assert_eq!(super::drive_of(none), None, "{none}");
        }
    }
}
