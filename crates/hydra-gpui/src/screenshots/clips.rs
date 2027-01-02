//! Dev-OS fork: video clips of the last seconds of a game (`hydra-clips`).
//!
//! Off until turned on in the captures' settings. While a tracked game runs,
//! its window is recorded in memory; Alt+G or M1/M2 writes the last seconds
//! in `Videos\Marelle\<game>`. Windows only.

use std::path::PathBuf;

use serde_json::{Map, Value};

pub const ENABLED: &str = "gameClipsEnabled";
pub const SECONDS: &str = "gameClipsSeconds";
pub const QUALITY: &str = "gameClipsQuality";
pub const SOUND: &str = "gameClipsSound";

pub const LENGTHS: [u32; 3] = [15, 30, 60];
/// The shortcut, as `clip_binding` in hydra-capture has it.
pub const SHORTCUT: &str = "Alt+G";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub enabled: bool,
    pub seconds: u32,
    /// 1080p at 60 pictures a second, else 720p at 30.
    pub high: bool,
    pub sound: bool,
}

impl Config {
    pub fn from_prefs(prefs: &Map<String, Value>) -> Self {
        let flag =
            |key: &str, other: bool| prefs.get(key).and_then(Value::as_bool).unwrap_or(other);
        Config {
            enabled: available() && flag(ENABLED, false),
            seconds: prefs
                .get(SECONDS)
                .and_then(Value::as_u64)
                .and_then(|seconds| LENGTHS.into_iter().find(|l| u64::from(*l) == seconds))
                .unwrap_or(30),
            high: prefs.get(QUALITY).and_then(Value::as_str) != Some("light"),
            sound: flag(SOUND, true),
        }
    }
}

pub fn available() -> bool {
    cfg!(windows)
}

/// `Videos\Marelle`, or the data folder in a test run.
pub fn folder() -> PathBuf {
    if hydra_core::test_mode::account_writes_blocked() {
        return hydra_db::paths::native_user_data()
            .unwrap_or_default()
            .join("clips");
    }
    dirs::video_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join("Videos")))
        .unwrap_or_default()
        .join("Marelle")
}

pub fn open_folder() {
    if hydra_core::test_mode::block("open the clips folder") {
        return;
    }
    let folder = folder();
    match std::fs::create_dir_all(&folder) {
        Ok(()) => crate::game::options::reveal(&folder),
        Err(error) => log::error!("[clips] {}: {error}", folder.display()),
    }
}

/// Clips are on here, and can be asked for.
pub fn ready() -> bool {
    super::service().is_some_and(|s| Config::from_prefs(&s.preferences()).enabled)
}

#[cfg(windows)]
pub use live::{follow, mark, save};

/// The games running or the settings changed.
#[cfg(not(windows))]
pub fn follow() {}

#[cfg(not(windows))]
pub fn save() {}

/// Something happened in the game: the clip that has this moment says where.
#[cfg(not(windows))]
pub fn mark(_: String) {}

#[cfg(windows)]
mod live {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    use hydra_capture::foreground::foreground_window;
    use hydra_clips::{Error, Recorder, Settings};
    use hydra_core::screenshots::paths::{format_timestamp, screenshot_folder_name};

    use super::super::capture::TriggerSource;
    use super::super::foreground::{Lookup, resolve};
    use super::super::{Service, feedback, now_ms, service};
    use super::Config;
    use crate::marelle::say;

    /// How often the window in front is looked at.
    const LOOK_EVERY: Duration = Duration::from_secs(2);
    /// A window that isn't a game's is asked about again after this long: a
    /// game that starts isn't known at once.
    const AGAIN_AFTER: Duration = Duration::from_secs(15);
    /// Longer than the longest clip.
    const MARKS_KEPT: Duration = Duration::from_secs(120);
    /// Smaller is a launcher's box or a message, not the game.
    const SMALLEST: (i32, i32) = (480, 270);

    struct Live {
        recorder: Recorder,
        window: String,
        game: String,
        title: String,
        config: Config,
    }

    static LIVE: Mutex<Option<Live>> = Mutex::new(None);
    /// What happened lately, for the clips that will have it.
    static MARKS: Mutex<Vec<(Instant, String)>> = Mutex::new(Vec::new());
    static FOLLOWING: AtomicBool = AtomicBool::new(false);
    static CHANGED: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

    fn live() -> MutexGuard<'static, Option<Live>> {
        LIVE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn marks() -> MutexGuard<'static, Vec<(Instant, String)>> {
        MARKS.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Something happened in the game: the clip that has this moment says
    /// where.
    pub fn mark(words: String) {
        let mut marks = marks();
        marks.retain(|(at, _)| at.elapsed() < MARKS_KEPT);
        marks.push((Instant::now(), words));
    }

    fn wanted(service: &Service) -> Option<Config> {
        let config = Config::from_prefs(&service.preferences());
        (config.enabled && service.has_tracked_games_running()).then_some(config)
    }

    /// The games running or the settings changed.
    pub fn follow() {
        *CHANGED.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
        CHANGED.1.notify_all();
        let Some(service) = service() else { return };
        if wanted(&service).is_none() || FOLLOWING.swap(true, Ordering::AcqRel) {
            return;
        }
        std::thread::spawn(move || {
            loop {
                let mut skipped = Skipped::default();
                while let Some(config) = wanted(&service) {
                    look(&service, config, &mut skipped);
                    let changed = CHANGED.0.lock().unwrap_or_else(|e| e.into_inner());
                    let (mut changed, _) = CHANGED
                        .1
                        .wait_timeout_while(changed, LOOK_EVERY, |changed| !*changed)
                        .unwrap_or_else(|e| e.into_inner());
                    if std::mem::take(&mut *changed) {
                        skipped = Skipped::default();
                    }
                }
                drop(live().take());
                FOLLOWING.store(false, Ordering::Release);
                // a game that started in between found the thread still there
                if wanted(&service).is_none() || FOLLOWING.swap(true, Ordering::AcqRel) {
                    break;
                }
            }
        });
    }

    /// What isn't tried again at once.
    #[derive(Default)]
    struct Skipped {
        window: Option<(String, Instant)>,
        /// This computer can't: no use trying until something changes.
        encoder: bool,
    }

    /// Records the game in front, and goes on with it while another window
    /// is there.
    fn look(service: &Service, config: Config, skipped: &mut Skipped) {
        {
            let mut live = live();
            if let Some(now) = live.as_ref() {
                let over = now.recorder.is_over();
                if over && matches!(now.recorder.error(), Some(Error::Encoder(_))) {
                    skipped.encoder = true;
                }
                if over && now.recorder.error().is_some() {
                    skipped.window = Some((now.window.clone(), Instant::now()));
                }
                if over || now.config != config || !service.is_running(&now.game) {
                    drop(live.take());
                }
            }
        }
        let front = foreground_window().and_then(|window| window.window_handle);
        let Some(front) = front.filter(|_| !skipped.encoder) else {
            return;
        };
        let known = live().as_ref().is_some_and(|live| live.window == front);
        let refused = skipped
            .window
            .as_ref()
            .is_some_and(|(window, at)| *window == front && at.elapsed() < AGAIN_AFTER);
        if known || refused {
            return;
        }
        let found = match resolve(service, TriggerSource::Keyboard) {
            Lookup::Resolved {
                target, foreground, ..
            } => foreground
                .and_then(|window| window.window_handle)
                .filter(|window| *window == front && big_enough(window))
                .map(|_| target),
            Lookup::Unresolved { .. } => None,
        };
        let (Some(target), Ok(handle)) = (found, front.parse::<isize>()) else {
            skipped.window = Some((front, Instant::now()));
            return;
        };
        let settings = Settings {
            seconds: config.seconds,
            height: if config.high { 1080 } else { 720 },
            fps: if config.high { 60 } else { 30 },
            sound: config.sound,
        };
        // the old one stops first: one encoder at a time
        let mut live = live();
        drop(live.take());
        match Recorder::start(handle, settings) {
            Ok(recorder) => {
                marks().clear();
                log::info!("[clips] recording {}", target.game_key);
                *live = Some(Live {
                    recorder,
                    window: front,
                    game: target.game_key,
                    title: target.title,
                    config,
                });
            }
            Err(error) => log::error!("[clips] {error}"),
        }
    }

    fn big_enough(window: &str) -> bool {
        hydra_capture::window_capture::window_rects(window)
            .is_none_or(|(_, inside)| inside.width() >= SMALLEST.0 && inside.height() >= SMALLEST.1)
    }

    /// Writes the last seconds of the game, and says so.
    pub fn save() {
        static SAVING: AtomicBool = AtomicBool::new(false);
        let Some(service) = service() else { return };
        if !service.has_tracked_games_running() {
            log::info!("[clips] no game is running");
            return;
        }
        if !Config::from_prefs(&service.preferences()).enabled {
            feedback::show_clip_toast(false, || {
                (
                    say("Video clips are off", "Extraits vidéo désactivés").to_string(),
                    say(
                        "Turn them on in Settings > Screenshots.",
                        "Activez-les dans Réglages > Captures d’écran.",
                    )
                    .to_string(),
                )
            });
            return;
        }
        if SAVING.swap(true, Ordering::AcqRel) {
            return;
        }
        std::thread::spawn(move || {
            let saved = match live().as_ref() {
                Some(live) => {
                    let game = screenshot_folder_name(&live.title);
                    let name = format!("{game} {}.mp4", format_timestamp(now_ms()));
                    let path = super::folder().join(&game).join(name);
                    let marks: Vec<(Duration, String)> = marks()
                        .iter()
                        .map(|(at, words)| (at.elapsed(), words.clone()))
                        .collect();
                    live.recorder
                        .save(&path, &live.title, &marks)
                        .map(|length| (path, live.title.clone(), length))
                }
                None => Err(Error::Empty),
            };
            SAVING.store(false, Ordering::Release);
            match saved {
                Ok((path, title, length)) => {
                    log::info!("[clips] {} ({length:.1?})", path.display());
                    feedback::play_capture_sound();
                    let seconds = length.as_secs_f32().round() as u64;
                    feedback::show_clip_toast(true, move || {
                        (
                            say("Clip saved", "Extrait enregistré").to_string(),
                            format!("{title} · {seconds} s"),
                        )
                    });
                }
                Err(error) => {
                    log::warn!("[clips] {error}");
                    feedback::play_failure_sound();
                    feedback::show_clip_toast(false, move || {
                        (
                            say("No clip", "Extrait impossible").to_string(),
                            why(&error).to_string(),
                        )
                    });
                }
            }
        });
    }

    fn why(error: &Error) -> &'static str {
        match error {
            Error::Encoder(_) => say(
                "This computer's graphics card can't record video.",
                "La carte graphique de cet ordinateur ne sait pas enregistrer de vidéo.",
            ),
            Error::Window(_) => say(
                "The game's window can't be recorded.",
                "La fenêtre du jeu ne peut pas être filmée.",
            ),
            Error::Empty => say(
                "The recording has just started: try again in a moment.",
                "L’enregistrement vient de commencer : réessayez dans un instant.",
            ),
            Error::File(_) => say(
                "The file couldn't be written: check the disk's free space.",
                "Le fichier n’a pas pu être écrit : vérifiez la place sur le disque.",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn clips_are_off_until_asked_for_and_bad_values_are_left_out() {
        let of = |value: Value| Config::from_prefs(value.as_object().unwrap());
        assert_eq!(
            of(json!({})),
            Config {
                enabled: false,
                seconds: 30,
                high: true,
                sound: true
            }
        );
        let chosen = of(json!({
            ENABLED: true, SECONDS: 60, QUALITY: "light", SOUND: false
        }));
        assert_eq!(chosen.enabled, available());
        assert_eq!(
            (chosen.seconds, chosen.high, chosen.sound),
            (60, false, false)
        );
        assert_eq!(of(json!({ SECONDS: 5000 })).seconds, 30);
    }
}
