//! Dev-OS fork: every capture and clip in one place (`/captures`): this PC's
//! files, and those the player's other PCs gathered on the own server. When
//! it is turned on, this PC sends its new ones there, never while a game
//! runs. The server's are copies: it lets the oldest go when it lacks room.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use gpui::App;
use hydra_core::api::{ApiError, Options};
use hydra_core::own_server;
use hydra_core::screenshots::LocalScreenshot;
use hydra_core::screenshots::compression;
use serde_json::{Map, Value, json};

use crate::app;
use crate::components::toast::Kind as Tone;
use crate::marelle::say;

/// Since when this PC sends its captures (milliseconds); none: it doesn't.
const SINCE: &str = "gatherCapturesSince";
/// Those the server had, by their id: one it let go isn't sent again.
const SENT: &str = "capturesSent";
const START: Duration = Duration::from_secs(90);
const AGAIN: Duration = Duration::from_secs(10 * 60);
/// A clip being written isn't read yet.
const SETTLED: Duration = Duration::from_secs(10);
const SEND_TIME: Duration = Duration::from_secs(20 * 60);
/// What the server takes of a film.
const LARGEST_FILM: u64 = 400 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Video,
}

/// One on this PC.
#[derive(Clone, Debug)]
pub struct Local {
    pub id: String,
    pub kind: Kind,
    pub path: PathBuf,
    pub title: String,
    pub source: String,
    pub shop: Option<String>,
    pub object_id: Option<String>,
    pub at: i64,
}

/// One on the server.
#[derive(Clone, Debug)]
pub struct Remote {
    pub id: String,
    pub url: String,
    pub thumbnail: String,
}

#[derive(Clone, Debug)]
pub struct Capture {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub source: String,
    pub at: i64,
    pub path: Option<PathBuf>,
    pub remote: Option<Remote>,
    /// What its tile shows, once it is known.
    pub picture: Option<String>,
}

thread_local! {
    static SHOWN: RefCell<Rc<Vec<Capture>>> = RefCell::default();
    static LOOKING: Cell<bool> = const { Cell::new(false) };
}

/// Only where there is a server of the player's to gather them on.
pub fn possible() -> bool {
    own_server::saved().is_some() || own_server::overridden()
}

fn since() -> Option<i64> {
    super::prefs::get().get(SINCE).and_then(Value::as_i64)
}

pub fn gathers() -> bool {
    possible() && since().is_some()
}

pub fn set_gathers(on: bool, cx: &mut App) {
    if on {
        let now = chrono::Utc::now().timestamp_millis();
        super::prefs::update(Map::from_iter([(SINCE.into(), now.into())]), cx);
    } else {
        super::prefs::remove(&[SINCE], cx);
    }
}

pub fn init() {
    std::thread::spawn(|| {
        let (start, again) = match dev_folder() {
            Some(_) => (SETTLED, SETTLED),
            None => (START, AGAIN),
        };
        std::thread::sleep(start);
        loop {
            send_new();
            std::thread::sleep(again);
        }
    });
}

// ── What is on this PC ───────────────────────────────────────────────────

/// The same on every start: a clip has no record of its own.
fn id_of(path: &Path, size: u64) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // FNV-1a
    let hash = name
        .bytes()
        .chain(size.to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("file-{hash:016x}")
}

/// The films and pictures of `folder`, one folder a game.
fn in_folder(folder: &Path, source: &str) -> Vec<Local> {
    let games = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut found = Vec::new();
    for game in games.filter(|game| game.path().is_dir()) {
        let title = game.file_name().to_string_lossy().into_owned();
        let files = std::fs::read_dir(game.path()).into_iter().flatten();
        for file in files.flatten() {
            let path = file.path();
            let end = path
                .extension()
                .map(|end| end.to_string_lossy().to_lowercase());
            let kind = match end.as_deref() {
                Some("mp4") => Kind::Video,
                Some("jpg" | "jpeg" | "png") => Kind::Image,
                _ => continue,
            };
            let Ok(info) = file.metadata() else { continue };
            let at = info
                .modified()
                .ok()
                .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map_or(0, |at| at.as_millis() as i64);
            found.push(Local {
                id: id_of(&path, info.len()),
                kind,
                path,
                title: title.clone(),
                source: source.to_string(),
                shop: None,
                object_id: None,
                at,
            });
        }
    }
    found
}

fn screenshots(source: &str) -> Vec<Local> {
    app::db()
        .entries::<LocalScreenshot>(hydra_db::keys::SCREENSHOTS)
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, shot)| shot.state != "deleted" && Path::new(&shot.path).is_file())
        .map(|(id, shot)| Local {
            id,
            kind: Kind::Image,
            title: hydra_core::screenshots::mine::local_title(&shot).to_string(),
            path: shot.path.into(),
            source: source.to_string(),
            shop: Some(shot.shop).filter(|shop| shop != "custom"),
            object_id: shot.object_id,
            at: shot.captured_at,
        })
        .collect()
}

/// Other folders to gather, each with the name of where it comes from.
fn other_folders() -> Vec<(PathBuf, String)> {
    dev_folder()
        .map(|folder| (folder, "Dev".to_string()))
        .into_iter()
        .collect()
}

/// `HYDRA_DEV_CAPTURES=<folder>`: a folder more, and a test run sends too,
/// to the server of its own data folder.
fn dev_folder() -> Option<PathBuf> {
    std::env::var_os("HYDRA_DEV_CAPTURES").map(PathBuf::from)
}

/// Every one, the newest first. On a worker.
fn here() -> Vec<Local> {
    let pc = super::remote_control::pc_name();
    let mut found = screenshots(&pc);
    found.extend(in_folder(&crate::screenshots::clips::folder(), &pc));
    for (folder, source) in other_folders() {
        found.extend(in_folder(&folder, &source));
    }
    found.sort_by_key(|one| std::cmp::Reverse(one.at));
    found
}

/// The last pictures taken on this PC, for the screensaver.
pub fn pictures_here(most: usize) -> Vec<Local> {
    let mut all = screenshots("");
    all.sort_by_key(|one| std::cmp::Reverse(one.at));
    all.truncate(most);
    all
}

// ── To the server ────────────────────────────────────────────────────────

fn sent(id: &str) -> bool {
    app::db().get_in::<Value>(SENT, id).is_some()
}

fn mark_sent(id: &str) {
    let now = chrono::Utc::now().timestamp_millis();
    let _ = app::db().put_in(SENT, id, &json!(now));
}

fn options() -> Options {
    Options {
        needs_auth: true,
        timeout: Some(Duration::from_secs(60)),
    }
}

fn playing() -> bool {
    crate::screenshots::a_game_runs()
}

/// Sends what is new, the oldest first, one at a time. On a worker.
pub fn send_new() {
    static ROUND: Mutex<()> = Mutex::new(());
    let _round = ROUND.lock().unwrap_or_else(|e| e.into_inner());
    let Some(since) = since().filter(|_| possible() && app::api().is_logged_in()) else {
        return;
    };
    if dev_folder().is_none() && hydra_core::test_mode::skip("captures (POST /profile/captures)") {
        return;
    }
    let before = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |now| (now - SETTLED).as_millis() as i64);
    let mut new = here();
    new.retain(|one| one.at >= since && one.at < before && !sent(&one.id));
    for one in new.iter().rev() {
        // the network is the game's
        if playing() {
            return;
        }
        match send(one) {
            Ok(()) => mark_sent(&one.id),
            Err(Refused::Never(why)) => {
                log::warn!("[captures] {} stays here: {why}", one.path.display());
                mark_sent(&one.id);
            }
            Err(Refused::Later(why)) => {
                log::info!("[captures] later: {why}");
                return;
            }
        }
    }
}

enum Refused {
    /// This one will never do.
    Never(String),
    Later(String),
}

impl From<ApiError> for Refused {
    fn from(error: ApiError) -> Self {
        match &error {
            ApiError::Status {
                status: 400 | 413 | 422,
                ..
            } => Refused::Never(format!("{error}")),
            _ => Refused::Later(format!("{error}")),
        }
    }
}

/// A small JPEG of a film's first picture.
fn poster(path: &Path) -> Option<Vec<u8>> {
    let frame = hydra_media::clip::first_frame_of_file(path)?;
    let small = image::DynamicImage::ImageRgba8(frame).thumbnail(480, 480);
    compression::encode_jpeg(&small.into_rgb8(), 80).ok()
}

fn send(one: &Local) -> Result<(), Refused> {
    let later = |why: std::io::Error| Refused::Later(why.to_string());
    let never = |why: &str| Refused::Never(why.to_string());
    let (image, thumbnail, length) = match one.kind {
        Kind::Image => {
            let bytes = std::fs::read(&one.path).map_err(later)?;
            let made = compression::compress_for_upload(&bytes, "CLOUD").map_err(Refused::Never)?;
            let length = made.image.len() as u64;
            (Some(made.image), made.thumbnail, length)
        }
        Kind::Video => {
            let length = std::fs::metadata(&one.path).map_err(later)?.len();
            if length > LARGEST_FILM {
                return Err(never("too long for the server"));
            }
            let poster = poster(&one.path).ok_or_else(|| never("unreadable"))?;
            (None, poster, length)
        }
    };
    let api = app::api();
    let body = json!({
        "clientId": one.id,
        "kind": if one.kind == Kind::Image { "image" } else { "video" },
        "source": one.source, "title": one.title, "shop": one.shop, "objectId": one.object_id,
        "length": length, "thumbnailLength": thumbnail.len(), "capturedAt": one.at,
    });
    let place = api.post("/profile/captures", &body, options())?;
    if place["known"] == true {
        return Ok(());
    }
    let put = |url: &str, body: reqwest::blocking::Body| {
        hydra_store::http_client()
            .put(place[url].as_str().unwrap_or_default())
            .timeout(SEND_TIME)
            .body(body)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map(|_| ())
            .map_err(|error| Refused::Later(error.without_url().to_string()))
    };
    match image {
        Some(image) => put("fileUrl", image.into())?,
        None => {
            let file = std::fs::File::open(&one.path).map_err(later)?;
            put("fileUrl", reqwest::blocking::Body::sized(file, length))?;
        }
    }
    put("thumbnailUrl", thumbnail.into())?;
    let id = place["id"].as_str().unwrap_or_default();
    api.post(
        &format!("/profile/captures/{id}/complete"),
        &json!({}),
        options(),
    )?;
    log::info!("[captures] sent {}", one.path.display());
    Ok(())
}

fn tell(tone: Tone, words: &'static str, cx: &mut App) {
    super::server_away::tell(tone, words, String::new(), cx);
}

// ── The page ─────────────────────────────────────────────────────────────

pub fn looking() -> bool {
    LOOKING.with(Cell::get)
}

pub fn shown() -> Rc<Vec<Capture>> {
    SHOWN.with(|shown| shown.borrow().clone())
}

/// Every page of the server's answer; none when it doesn't answer, or before
/// 0.9.0.
fn there() -> Vec<Value> {
    let api = app::api();
    if !possible() || !api.is_logged_in() {
        return Vec::new();
    }
    let mut all = Vec::new();
    let mut cursor = Some(0_i64);
    while let Some(from) = cursor {
        let query = [("cursor", from.to_string()), ("take", "200".to_string())];
        let answer = match api.get("/profile/captures", &query, options()) {
            Ok(answer) => answer,
            Err(error) => {
                log::info!("[captures] the server's: {error}");
                break;
            }
        };
        all.extend(answer["items"].as_array().cloned().unwrap_or_default());
        cursor = answer["next"].as_i64();
    }
    all
}

/// Both together: one that is here and there is a single one.
fn merged(here: Vec<Local>, there: &[Value]) -> Vec<Capture> {
    let mut all: Vec<Capture> = here
        .into_iter()
        .map(|one| Capture {
            picture: (one.kind == Kind::Image).then(|| format!("local:{}", one.path.display())),
            id: one.id,
            kind: one.kind,
            title: one.title,
            source: one.source,
            at: one.at,
            path: Some(one.path),
            remote: None,
        })
        .collect();
    let at: HashMap<String, usize> = all
        .iter()
        .enumerate()
        .map(|(i, one)| (one.id.clone(), i))
        .collect();
    for item in there {
        let word = |key: &str| item[key].as_str().unwrap_or_default().to_string();
        let remote = Remote {
            id: word("id"),
            url: word("url"),
            thumbnail: word("thumbnailUrl"),
        };
        if let Some(one) = at.get(&word("clientId")).and_then(|i| all.get_mut(*i)) {
            one.picture = one.picture.take().or(Some(remote.thumbnail.clone()));
            one.remote = Some(remote);
            continue;
        }
        all.push(Capture {
            id: word("clientId"),
            kind: if item["kind"] == "video" {
                Kind::Video
            } else {
                Kind::Image
            },
            title: word("title"),
            source: word("source"),
            at: item["capturedAt"].as_i64().unwrap_or(0),
            path: None,
            picture: Some(remote.thumbnail.clone()),
            remote: Some(remote),
        });
    }
    all.sort_by_key(|one| std::cmp::Reverse(one.at));
    all
}

fn show(captures: Vec<Capture>, cx: &mut App) {
    SHOWN.with(|shown| *shown.borrow_mut() = Rc::new(captures));
    cx.refresh_windows();
}

/// This PC's at once, the server's as soon as it answers, then the pictures
/// of the clips that have none.
pub fn look(cx: &mut App) {
    if LOOKING.with(|l| l.replace(true)) {
        return;
    }
    let _ = cx;
    crate::ui_thread::spawn(
        "captures",
        || {
            let here = here();
            let first = merged(here.clone(), &[]);
            crate::ui_thread::invoke(move |cx| {
                if shown().is_empty() {
                    show(first, cx);
                }
            });
            merged(here, &there())
        },
        |all, cx| {
            LOOKING.with(|l| l.set(false));
            let bare: Vec<(String, PathBuf)> = all
                .iter()
                .filter(|one| one.picture.is_none())
                .filter_map(|one| Some((one.id.clone(), one.path.clone()?)))
                .collect();
            show(all, cx);
            crate::ui_thread::spawn("capture-posters", move || draw_posters(&bare), |(), _| {});
        },
    );
}

fn draw_posters(bare: &[(String, PathBuf)]) {
    let folder = hydra_db::paths::native_user_data()
        .unwrap_or_default()
        .join("clip-posters");
    for (id, path) in bare {
        let file = folder.join(format!("{id}.jpg"));
        if !file.is_file() {
            let Some(bytes) = poster(path) else { continue };
            let _ = std::fs::create_dir_all(&folder);
            if std::fs::write(&file, bytes).is_err() {
                return;
            }
        }
        let id = id.clone();
        crate::ui_thread::invoke(move |cx| {
            let mut all = shown().to_vec();
            if let Some(one) = all.iter_mut().find(|one| one.id == id) {
                one.picture = Some(format!("local:{}", file.display()));
                show(all, cx);
            }
        });
    }
}

/// A film plays in the PC's own player. One of another PC comes first.
pub fn play(capture: &Capture, cx: &mut App) {
    if let Some(path) = &capture.path {
        return open(path);
    }
    let Some(remote) = capture.remote.clone() else {
        return;
    };
    let file = std::env::temp_dir()
        .join("marelle-clips")
        .join(format!("{}.mp4", remote.id));
    if file.is_file() {
        return open(&file);
    }
    tell(
        Tone::Success,
        say("Fetching the clip…", "L’extrait arrive…"),
        cx,
    );
    crate::ui_thread::spawn(
        "capture-fetch",
        move || {
            fetch(&remote.url, &file)
                .map(|()| file)
                .map_err(|error| log::warn!("[captures] {error}"))
        },
        |file, cx| match file {
            Ok(file) => open(&file),
            Err(()) => tell(
                Tone::Warning,
                say("The clip didn’t come", "L’extrait n’a pas pu venir"),
                cx,
            ),
        },
    );
}

fn fetch(url: &str, file: &Path) -> Result<(), String> {
    let part = file.with_extension("part");
    let folder = file.parent().ok_or("no folder")?;
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut answer = hydra_store::http_client()
        .get(url)
        .timeout(SEND_TIME)
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|e| e.without_url().to_string())?;
    let mut out = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    answer.copy_to(&mut out).map_err(|e| e.to_string())?;
    drop(out);
    std::fs::rename(&part, file).map_err(|e| e.to_string())
}

fn open(path: &Path) {
    if hydra_core::test_mode::block("open a clip") {
        return;
    }
    if let Err(error) = {
        let program = if cfg!(windows) {
            "explorer"
        } else {
            "xdg-open"
        };
        hydra_core::process::command(program).arg(path).spawn()
    } {
        log::warn!("[captures] {}: {error}", path.display());
    }
}

/// The first press only asks: a button of the pad is soon pressed by mistake.
pub fn ask_remove(capture: &Capture, cx: &mut App) {
    thread_local! {
        static ASKED: RefCell<Option<(String, std::time::Instant)>> = const { RefCell::new(None) };
    }
    if capture.remote.is_none() {
        return tell(
            Tone::Success,
            say(
                "Only on this PC: nothing to remove",
                "Seulement sur ce PC : rien à retirer",
            ),
            cx,
        );
    }
    let again = ASKED.with(|asked| {
        let now = std::time::Instant::now();
        let before = asked.replace(Some((capture.id.clone(), now)));
        before.is_some_and(|(id, at)| id == capture.id && now - at < Duration::from_secs(5))
    });
    if again {
        return remove_from_server(capture, cx);
    }
    tell(
        Tone::Success,
        say(
            "Press again to remove it from the server",
            "Appuyez encore pour la retirer du serveur",
        ),
        cx,
    );
}

/// Off the server; the file stays on the PC that made it.
pub fn remove_from_server(capture: &Capture, cx: &mut App) {
    let Some(remote) = capture.remote.clone() else {
        return;
    };
    let id = capture.id.clone();
    crate::ui_thread::spawn(
        "capture-remove",
        move || {
            app::api()
                .delete(&format!("/profile/captures/{}", remote.id), options())
                .is_ok()
        },
        move |done, cx| {
            if !done {
                return tell(
                    Tone::Warning,
                    say(
                        "The server didn’t remove it",
                        "Le serveur ne l’a pas retirée",
                    ),
                    cx,
                );
            }
            let mut all = shown().to_vec();
            for one in all.iter_mut().filter(|one| one.id == id) {
                one.remote = None;
            }
            all.retain(|one| one.path.is_some() || one.remote.is_some());
            show(all, cx);
        },
    );
    let _ = cx;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(id: &str, at: i64) -> Local {
        Local {
            id: id.into(),
            kind: Kind::Image,
            path: PathBuf::from("a.jpg"),
            title: "Celeste".into(),
            source: "ROG".into(),
            shop: None,
            object_id: None,
            at,
        }
    }

    #[test]
    fn one_here_and_there_is_a_single_one() {
        let there = [
            json!({"id": "r1", "clientId": "a", "kind": "image", "capturedAt": 5, "url": "u", "thumbnailUrl": "t"}),
            json!({"id": "r2", "clientId": "z", "kind": "video", "source": "PC", "capturedAt": 9, "url": "u", "thumbnailUrl": "t"}),
        ];
        let all = merged(vec![local("a", 5), local("b", 1)], &there);
        let ids: Vec<&str> = all.iter().map(|one| one.id.as_str()).collect();
        assert_eq!(ids, ["z", "a", "b"]);
        assert!(all[1].path.is_some() && all[1].remote.is_some());
        assert_eq!(all[0].kind, Kind::Video);
        assert!(all[2].remote.is_none());
    }

    #[test]
    fn a_clip_keeps_its_id() {
        let id = id_of(Path::new("C:/a/Hades 1.mp4"), 42);
        assert_eq!(id, id_of(Path::new("D:/b/Hades 1.mp4"), 42));
        assert_ne!(id, id_of(Path::new("D:/b/Hades 2.mp4"), 42));
        assert!(id.len() < 100 && id.starts_with("file-"));
    }
}
