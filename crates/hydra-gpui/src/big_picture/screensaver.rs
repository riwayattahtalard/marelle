//! Dev-OS fork: what Big Picture shows when nothing was pressed for a while:
//! the player's own games and captures, one after the other, with the time.
//! The words change corner each time, so that no pixel of a screen stays lit.
//! The first press only brings Big Picture back. The screen still turns off
//! when Windows decides so.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, FontWeight, ImageSource, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderImage, Styled, StyledImage, Window, div, img, prelude::*, px,
};
use serde_json::{Map, Value};

use crate::big_picture::{nav, theme};
use crate::marelle::{self, french, say};
use crate::theme::hex;

pub const PREF: &str = "bigPictureScreensaverMinutes";
/// The choices, in minutes; 0: never.
pub const CHOICES: [u64; 5] = [0, 2, 5, 10, 20];
const DEFAULT: u64 = 5;
const LOOK: Duration = Duration::from_secs(4);
/// Looks for one picture.
const STAY: u32 = 4;
/// The press that brings Big Picture back does nothing else.
const SHIELD: Duration = Duration::from_millis(500);
const MOST_GAMES: usize = 60;
const MOST_CAPTURES: usize = 40;

#[derive(Clone)]
struct Slide {
    url: String,
    title: String,
    line: String,
}

#[derive(Default)]
struct Show {
    slides: Vec<Slide>,
    /// The slide shown, counted from the start.
    at: usize,
    looks: u32,
    now: Option<(usize, Arc<RenderImage>)>,
    before: Option<Arc<RenderImage>>,
}

thread_local! {
    static SHOW: RefCell<Option<Show>> = const { RefCell::new(None) };
}

pub fn title() -> &'static str {
    say("Screensaver", "Écran de veille")
}

pub fn label(minutes: u64) -> String {
    match (minutes, french()) {
        (0, true) => "Jamais".into(),
        (0, false) => "Never".into(),
        (n, true) => format!("Après {n} min"),
        (n, false) => format!("After {n} min"),
    }
}

pub fn minutes() -> u64 {
    crate::services::prefs::get()
        .get(PREF)
        .and_then(Value::as_u64)
        .filter(|m| CHOICES.contains(m))
        .unwrap_or(DEFAULT)
}

pub fn set(minutes: u64, cx: &mut App) {
    crate::services::prefs::update(Map::from_iter([(PREF.into(), minutes.into())]), cx);
}

/// `HYDRA_DEV_SCREENSAVER=1`: after a few seconds.
fn wait() -> Option<Duration> {
    if std::env::var_os("HYDRA_DEV_SCREENSAVER").is_some() {
        return Some(Duration::from_secs(8));
    }
    Some(minutes())
        .filter(|m| *m > 0)
        .map(|m| Duration::from_secs(m * 60))
}

fn showing() -> bool {
    SHOW.with(|show| show.borrow().is_some())
}

pub fn init(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LOOK).await;
            cx.update(look);
        }
    })
    .detach();
}

fn look(cx: &mut App) {
    if !crate::big_picture::is_open() {
        return stop();
    }
    if showing() {
        // a game started from the phone
        if crate::screenshots::a_game_runs() {
            stop();
            return cx.refresh_windows();
        }
        let next = SHOW.with(|show| {
            let mut show = show.borrow_mut();
            let show = show.as_mut()?;
            show.looks += 1;
            (show.looks >= STAY).then(|| show.looks = 0)
        });
        if next.is_some() {
            load(1, cx);
        }
        // the time
        return cx.refresh_windows();
    }
    let due = wait().is_some_and(|wait| nav::input::idle_for().is_some_and(|idle| idle >= wait));
    if due {
        // the window says whether it is the one in front
        cx.refresh_windows();
    }
}

fn stop() {
    let gone = SHOW.with(|show| show.borrow_mut().take());
    let Some(gone) = gone else { return };
    let images: Vec<_> = gone
        .now
        .map(|(_, image)| image)
        .into_iter()
        .chain(gone.before)
        .collect();
    crate::ui_thread::invoke(move |cx| {
        for image in images {
            cx.drop_image(image, None);
        }
        cx.refresh_windows();
    });
}

/// Something was pressed or moved: true when that only ends the slides.
pub fn wake() -> Option<Duration> {
    showing().then(|| {
        stop();
        SHIELD
    })
}

/// The games that have a large picture, and the last captures, one of each
/// in turn.
fn slides(seed: u64) -> Vec<Slide> {
    let games: Vec<Slide> = crate::app::library()
        .iter()
        .filter(|group| !group.game.flag("isConcealed"))
        .filter_map(|group| {
            let played = group.game.displayed_play_time();
            Some(Slide {
                url: marelle::hero_url(&group.game)?,
                title: group.game.title().to_string(),
                line: if played < 60_000. {
                    String::new()
                } else {
                    marelle::hours(played)
                },
            })
        })
        .collect();
    let captures = crate::services::captures::pictures_here(MOST_CAPTURES)
        .into_iter()
        .map(|one| Slide {
            line: crate::captures_face::day(one.at),
            url: format!("local:{}", one.path.display()),
            title: one.title,
        })
        .collect();
    mixed(
        shuffled(games, seed, MOST_GAMES),
        shuffled(captures, seed, MOST_CAPTURES),
    )
}

fn shuffled(mut all: Vec<Slide>, seed: u64, most: usize) -> Vec<Slide> {
    all.sort_by_cached_key(|one| {
        one.url.bytes().fold(seed | 1, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    });
    all.truncate(most);
    all
}

/// One of each in turn, then what is left.
fn mixed(a: Vec<Slide>, b: Vec<Slide>) -> Vec<Slide> {
    let (mut a, mut b) = (a.into_iter(), b.into_iter());
    let mut all = Vec::new();
    loop {
        let (one, two) = (a.next(), b.next());
        if one.is_none() && two.is_none() {
            return all;
        }
        all.extend(one);
        all.extend(two);
    }
}

fn start() {
    SHOW.with(|show| *show.borrow_mut() = Some(Show::default()));
    let seed = chrono::Utc::now().timestamp_millis() as u64;
    crate::ui_thread::invoke(move |cx| {
        let all = slides(seed);
        SHOW.with(|show| {
            if let Some(show) = show.borrow_mut().as_mut() {
                show.slides = all;
            }
        });
        load(0, cx);
    });
}

/// Loads the slide `by` after this one, and shows it once it is there.
fn load(by: usize, cx: &mut App) {
    let wanted = SHOW.with(|show| {
        let mut show = show.borrow_mut();
        let show = show.as_mut()?;
        let count = show.slides.len();
        if count == 0 {
            return None;
        }
        show.at += by;
        Some((show.at, show.slides[show.at % count].url.clone()))
    });
    let Some((at, url)) = wanted else { return };
    let _ = cx;
    crate::images::load_max_width(url, 2560, move |image, cx| {
        let gone = SHOW.with(|show| {
            let mut show = show.borrow_mut();
            match show.as_mut() {
                Some(show) if show.at == at => {
                    let before = show.now.replace((at, image)).map(|(_, image)| image);
                    std::mem::replace(&mut show.before, before)
                }
                // it came too late
                _ => Some(image),
            }
        });
        if let Some(gone) = gone {
            cx.drop_image(gone, None);
        }
        cx.refresh_windows();
    });
}

fn whole(image: Arc<RenderImage>) -> gpui::Div {
    div().absolute().inset_0().child(
        img(ImageSource::Render(image))
            .size_full()
            .object_fit(ObjectFit::Cover),
    )
}

/// Over everything in Big Picture, while nothing is pressed.
pub fn layer(window: &mut Window) -> Option<AnyElement> {
    if !showing() {
        let due =
            wait().is_some_and(|wait| nav::input::idle_for().is_some_and(|idle| idle >= wait));
        if !due || !nav::input::active(window) || crate::screenshots::a_game_runs() {
            return None;
        }
        start();
    }
    let (now, before, slide) = SHOW.with(|show| {
        let show = show.borrow();
        let show = show.as_ref()?;
        let slide = show
            .now
            .as_ref()
            .map(|(at, _)| show.slides[at % show.slides.len()].clone());
        Some((show.now.clone(), show.before.clone(), slide))
    })?;
    let at = now.as_ref().map_or(0, |(at, _)| *at);
    let still = crate::big_picture::motion::battery_saver()
        || crate::components::gamification::reduced_motion();
    let top = now.map(|(at, image)| {
        if still {
            return whole(image).into_any_element();
        }
        use gpui::AnimationExt;
        whole(image)
            .with_animation(
                ("screensaver", at),
                gpui::Animation::new(Duration::from_millis(1400)),
                |el, done| el.opacity(done),
            )
            .into_any_element()
    });
    let (right, lift) = (at % 2 == 1, [0., 60., 24., 90.][(at / 2) % 4]);
    let words = div()
        .absolute()
        .bottom(px(56. + lift))
        .map(|d| {
            if right {
                d.right(px(theme::spacing(20.))).items_end()
            } else {
                d.left(px(theme::spacing(20.))).items_start()
            }
        })
        .flex()
        .flex_col()
        .child(marelle::title(
            chrono::Local::now().format("%H:%M").to_string(),
            76.,
        ))
        .children(slide.map(|slide| {
            div()
                .flex()
                .items_baseline()
                .gap(px(12.))
                .text_size(px(20.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(marelle::INK))
                        .child(slide.title),
                )
                .child(div().text_color(hex(marelle::INK)).child(slide.line))
        }));
    Some(
        div()
            .id("screensaver")
            .absolute()
            .inset_0()
            .occlude()
            .bg(hex(marelle::GROUND))
            .children(before.map(whole))
            .children(top)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(340.))
                    .bg(gpui::linear_gradient(
                        0.,
                        gpui::linear_color_stop(theme::rgba8(0x1b, 0x11, 0x20, 0.9), 0.),
                        gpui::linear_color_stop(theme::rgba8(0x1b, 0x11, 0x20, 0.), 1.),
                    )),
            )
            .child(words)
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(name: &str, count: usize) -> Vec<Slide> {
        (0..count)
            .map(|n| Slide {
                url: format!("{name}{n}"),
                title: String::new(),
                line: String::new(),
            })
            .collect()
    }

    #[test]
    fn games_and_captures_take_turns() {
        let urls: Vec<String> = mixed(some("g", 3), some("c", 1))
            .into_iter()
            .map(|one| one.url)
            .collect();
        assert_eq!(urls, ["g0", "c0", "g1", "g2"]);
    }

    #[test]
    fn another_start_is_another_order() {
        let order = |seed| -> Vec<String> {
            let all = shuffled(some("game", 20), seed, 12);
            assert_eq!(all.len(), 12);
            all.into_iter().map(|one| one.url).collect()
        };
        assert_eq!(order(3), order(3));
        assert_ne!(order(3), order(5));
    }
}
