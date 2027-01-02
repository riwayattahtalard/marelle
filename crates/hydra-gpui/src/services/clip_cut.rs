//! Dev-OS fork: the clip being cut (`/captures/<id>` of a video): the part
//! chosen, its pictures, and the file it makes beside the first one, which
//! stays. What cuts is hydra-clips/src/cut.rs.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::{App, RenderImage};
use hydra_clips::cut::{self, Mark, Reel, Still};

use super::captures::{self, Capture};
use crate::components::toast::Kind as Tone;
use crate::marelle::say;

/// The pictures of the whole clip, in a line.
pub const STRIP: usize = 10;
/// The least that is kept, in seconds.
const LEAST: f64 = 1.;
/// What is kept around something that happened.
const BEFORE: f64 = 8.;
const AFTER: f64 = 4.;
const STRIP_WIDTH: u32 = 220;
const STILL_WIDTH: u32 = 760;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub start: f64,
    pub end: f64,
}

impl Part {
    fn whole(length: f64) -> Self {
        Part {
            start: 0.,
            end: length,
        }
    }

    fn moved(self, edge: Edge, by: f64, length: f64) -> Self {
        let Part { start, end } = self;
        match edge {
            Edge::Start => Part {
                start: (start + by).min(end - LEAST).max(0.),
                end,
            },
            Edge::End => Part {
                start,
                end: (end + by).max(start + LEAST).min(length),
            },
        }
    }

    fn around(mark: f64, length: f64) -> Self {
        Part {
            start: (mark - BEFORE).max(0.),
            end: (mark + AFTER).min(length),
        }
    }

    pub fn length(self) -> f64 {
        (self.end - self.start).max(0.)
    }
}

#[derive(Clone)]
pub struct Cutting {
    pub id: String,
    pub path: PathBuf,
    title: String,
    /// None while it is read.
    pub reel: Option<Result<Reel, ()>>,
    pub part: Part,
    pub strip: Vec<Option<Arc<RenderImage>>>,
    /// The pictures of the part's first and last moments.
    pub stills: [Option<Arc<RenderImage>>; 2],
    /// What `stills` are of.
    drawn: Option<Part>,
    drawing: bool,
    pub saving: bool,
}

impl Cutting {
    pub fn length(&self) -> f64 {
        match &self.reel {
            Some(Ok(reel)) => reel.length,
            _ => 0.,
        }
    }

    pub fn marks(&self) -> &[Mark] {
        match &self.reel {
            Some(Ok(reel)) => &reel.marks,
            _ => &[],
        }
    }

    pub fn is_whole(&self) -> bool {
        self.part == Part::whole(self.length())
    }

    pub fn can_save(&self) -> bool {
        !self.saving && !self.is_whole() && self.part.length() >= LEAST
    }
}

thread_local! {
    static OPEN: RefCell<Option<Cutting>> = const { RefCell::new(None) };
}
/// One more each time a clip is opened or left: older pictures aren't drawn.
static TURN: AtomicU64 = AtomicU64::new(0);

pub fn open_now() -> Option<Cutting> {
    OPEN.with(|open| open.borrow().clone())
}

fn change(turn: u64, with: impl FnOnce(&mut Cutting)) -> bool {
    TURN.load(Ordering::Acquire) == turn
        && OPEN.with(|open| open.borrow_mut().as_mut().map(with).is_some())
}

fn image(still: Still) -> Option<Arc<RenderImage>> {
    let pixels = image::RgbaImage::from_raw(still.width, still.height, still.pixels)?;
    Some(crate::images::render_image(pixels))
}

/// A picture that is no longer shown gives its memory back.
fn drop_images(gone: Vec<Arc<RenderImage>>) {
    if gone.is_empty() {
        return;
    }
    crate::ui_thread::invoke(move |cx| {
        for image in gone {
            cx.drop_image(image, None);
        }
    });
}

/// The clip of the page; nothing to do when it is that one already.
pub fn open(capture: &Capture) {
    let Some(path) = capture.path.clone() else {
        return;
    };
    if OPEN.with(|open| {
        open.borrow()
            .as_ref()
            .is_some_and(|now| now.id == capture.id)
    }) {
        return;
    }
    close();
    let turn = TURN.load(Ordering::Acquire);
    OPEN.with(|open| {
        *open.borrow_mut() = Some(Cutting {
            id: capture.id.clone(),
            path: path.clone(),
            title: capture.title.clone(),
            reel: None,
            part: Part::default(),
            strip: vec![None; STRIP],
            stills: [None, None],
            drawn: None,
            drawing: false,
            saving: false,
        })
    });
    crate::ui_thread::spawn(
        "clip-read",
        move || {
            let reel = cut::read(&path)
                .map_err(|error| log::warn!("[clips] {}: {error}", path.display()))
                .and_then(|reel| if reel.length > 0. { Ok(reel) } else { Err(()) });
            (reel, path)
        },
        move |(reel, path), cx| {
            let length = reel.as_ref().map_or(0., |reel| reel.length);
            let good = reel.is_ok();
            if !change(turn, |now| {
                now.part = Part::whole(length);
                now.reel = Some(reel);
            }) {
                return;
            }
            cx.refresh_windows();
            if good {
                draw_stills(turn);
                crate::ui_thread::spawn(
                    "clip-strip",
                    move || draw_strip(turn, &path, length),
                    |(), _| {},
                );
            }
        },
    );
}

pub fn close() {
    TURN.fetch_add(1, Ordering::AcqRel);
    if let Some(gone) = OPEN.with(|open| open.borrow_mut().take()) {
        drop_images(
            gone.strip
                .into_iter()
                .chain(gone.stills)
                .flatten()
                .collect(),
        );
    }
}

/// The middle of each tenth of the clip.
fn strip_at(n: usize, length: f64) -> f64 {
    length * (n as f64 + 0.5) / STRIP as f64
}

fn draw_strip(turn: u64, path: &Path, length: f64) {
    for n in 0..STRIP {
        if TURN.load(Ordering::Acquire) != turn {
            return;
        }
        let Some(still) = cut::still(path, strip_at(n, length), STRIP_WIDTH, false) else {
            continue;
        };
        crate::ui_thread::invoke(move |cx| {
            let Some(image) = image(still) else { return };
            if change(turn, |now| now.strip[n] = Some(image)) {
                cx.refresh_windows();
            }
        });
    }
}

/// The part's first and last pictures, one drawing at a time: the last choice
/// is the one that counts.
fn draw_stills(turn: u64) {
    let wanted = OPEN.with(|open| {
        let mut open = open.borrow_mut();
        let now = open.as_mut()?;
        if now.drawing || now.drawn == Some(now.part) {
            return None;
        }
        now.drawing = true;
        Some((now.path.clone(), now.part, now.drawn))
    });
    let Some((path, part, drawn)) = wanted else {
        return;
    };
    crate::ui_thread::spawn(
        "clip-stills",
        move || {
            let again = |before: Option<f64>, at: f64| {
                (before != Some(at)).then(|| cut::still(&path, at, STILL_WIDTH, true))
            };
            [
                again(drawn.map(|part| part.start), part.start),
                // the end itself isn't kept
                again(drawn.map(|part| part.end), part.end),
            ]
        },
        move |stills, cx| {
            let mut gone = Vec::new();
            let images = stills.map(|still| still.map(|still| still.and_then(image)));
            if !change(turn, |now| {
                for (slot, image) in now.stills.iter_mut().zip(images) {
                    if let Some(image) = image {
                        gone.extend(std::mem::replace(slot, image));
                    }
                }
                now.drawing = false;
                now.drawn = Some(part);
            }) {
                return;
            }
            drop_images(gone);
            cx.refresh_windows();
            draw_stills(turn);
        },
    );
}

fn choose(part: impl FnOnce(&Cutting) -> Part, cx: &mut App) {
    let turn = TURN.load(Ordering::Acquire);
    if change(turn, |now| now.part = part(now)) {
        draw_stills(turn);
        cx.refresh_windows();
    }
}

pub fn shift(edge: Edge, by: f64, cx: &mut App) {
    choose(|now| now.part.moved(edge, by, now.length()), cx);
}

pub fn around(mark: f64, cx: &mut App) {
    choose(|now| Part::around(mark, now.length()), cx);
}

pub fn whole(cx: &mut App) {
    choose(|now| Part::whole(now.length()), cx);
}

/// A name that isn't taken, beside the first file.
fn beside(path: &Path, word: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n| match n {
            1 => path.with_file_name(format!("{stem} ({word}).mp4")),
            n => path.with_file_name(format!("{stem} ({word} {n}).mp4")),
        })
        .find(|file| !file.exists())
        .unwrap_or_default()
}

pub fn save(cx: &mut App) {
    let Some(now) = open_now().filter(Cutting::can_save) else {
        return;
    };
    let turn = TURN.load(Ordering::Acquire);
    change(turn, |now| now.saving = true);
    cx.refresh_windows();
    crate::ui_thread::spawn(
        "clip-cut",
        move || {
            let out = beside(&now.path, say("cut", "coupé"));
            cut::cut(&now.path, &out, now.part.start, now.part.end, &now.title)
                .map_err(|error| log::warn!("[clips] {}: {error}", now.path.display()))
        },
        move |made, cx| {
            change(turn, |now| now.saving = false);
            match made {
                Ok(length) => {
                    let seconds = length.round();
                    super::server_away::tell(
                        Tone::Success,
                        say("The cut clip is saved", "L’extrait coupé est enregistré"),
                        match crate::marelle::french() {
                            true => format!("{seconds} s. L’original est toujours là."),
                            false => format!("{seconds} s. The first one is still there."),
                        },
                        cx,
                    );
                    captures::look(cx);
                }
                Err(()) => super::server_away::tell(
                    Tone::Warning,
                    say(
                        "The clip couldn’t be cut",
                        "L’extrait n’a pas pu être coupé",
                    ),
                    say(
                        "Check the disk's free space.",
                        "Vérifiez la place sur le disque.",
                    )
                    .to_string(),
                    cx,
                ),
            }
            cx.refresh_windows();
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_stays_in_the_clip() {
        let all = Part::whole(30.);
        let part = all.moved(Edge::Start, 5., 30.).moved(Edge::End, -10., 30.);
        assert_eq!((part.start, part.end, part.length()), (5., 20., 15.));
        assert_eq!(part.moved(Edge::Start, 60., 30.).start, 19.);
        assert_eq!(part.moved(Edge::Start, -60., 30.).start, 0.);
        assert_eq!(part.moved(Edge::End, 60., 30.).end, 30.);
        assert_eq!(part.moved(Edge::End, -60., 30.).end, 6.);
        assert_eq!(Part::around(3., 30.), Part { start: 0., end: 7. });
        assert_eq!(
            Part::around(28., 30.),
            Part {
                start: 20.,
                end: 30.
            }
        );
        // shorter than the least that is kept
        assert_eq!(Part::whole(0.5).moved(Edge::Start, 1., 0.5).start, 0.);
    }

    #[test]
    fn a_cut_clip_never_takes_the_place_of_another() {
        let folder = std::env::temp_dir().join(format!("marelle-beside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = beside(&folder.join("Hades 1.mp4"), "cut");
        assert_eq!(first, folder.join("Hades 1 (cut).mp4"));
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(
            beside(&folder.join("Hades 1.mp4"), "cut"),
            folder.join("Hades 1 (cut 2).mp4")
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
