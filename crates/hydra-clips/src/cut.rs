//! Keeps a part of a clip, without compressing it again: it starts on the
//! whole picture before the moment asked for, two seconds away at most. Also what
//! is needed to choose that part: the marks, and the picture of a moment.

use std::path::Path;

use ffmpeg_next as ff;

use crate::Error;

/// Something that happened in a clip, in seconds from its start.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub at: f64,
    pub words: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reel {
    /// In seconds.
    pub length: f64,
    pub marks: Vec<Mark>,
}

/// A picture of a clip: its size, and its pixels (RGBA).
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The marks are kept in the film's own comment.
const COMMENT: &str = "comment";
const HEAD: &str = "marelle-marks";

pub(crate) fn written(marks: &[Mark]) -> Option<String> {
    (!marks.is_empty()).then(|| {
        marks.iter().fold(HEAD.to_string(), |all, mark| {
            let words = mark.words.replace(['\n', '\t'], " ");
            format!("{all}\n{:.1}\t{words}", mark.at)
        })
    })
}

fn marks_in(comment: &str) -> Vec<Mark> {
    let Some(lines) = comment.strip_prefix(HEAD) else {
        return Vec::new();
    };
    lines
        .lines()
        .filter_map(|line| {
            let (at, words) = line.split_once('\t')?;
            Some(Mark {
                at: at.parse().ok().filter(|at: &f64| *at >= 0.)?,
                words: words.to_string(),
            })
        })
        .collect()
}

pub(crate) fn data(title: &str, marks: &[Mark]) -> ff::Dictionary<'static> {
    let mut data = ff::Dictionary::new();
    data.set("title", title);
    if let Some(comment) = written(marks) {
        data.set(COMMENT, &comment);
    }
    data
}

fn failed(error: ff::Error) -> Error {
    Error::File(error.to_string())
}

fn seconds(ticks: i64, clock: ff::Rational) -> f64 {
    ticks as f64 * f64::from(clock)
}

/// What a clip is made of. On a worker.
pub fn read(path: &Path) -> Result<Reel, Error> {
    ff::init().map_err(failed)?;
    let input = ff::format::input(path).map_err(failed)?;
    Ok(Reel {
        length: input.duration().max(0) as f64 / f64::from(ff::ffi::AV_TIME_BASE),
        marks: input
            .metadata()
            .get(COMMENT)
            .map(marks_in)
            .unwrap_or_default(),
    })
}

fn to(input: &mut ff::format::context::Input, at: f64) -> Result<(), ff::Error> {
    let at = (at.max(0.) * f64::from(ff::ffi::AV_TIME_BASE)) as i64;
    input.seek(at, ..at + 1)
}

/// The picture shown at a moment, `width` wide; not `exact`, the whole picture
/// before it, much sooner found. On a worker.
pub fn still(path: &Path, at: f64, width: u32, exact: bool) -> Option<Still> {
    ff::init().ok()?;
    let mut input = ff::format::input(path).ok()?;
    let stream = input.streams().best(ff::media::Type::Video)?;
    let (index, clock) = (stream.index(), stream.time_base());
    let mut decoder = ff::codec::context::Context::from_parameters(stream.parameters())
        .ok()?
        .decoder()
        .video()
        .ok()?;
    to(&mut input, at).ok()?;
    let mut picture = ff::frame::Video::empty();
    let mut kept: Option<ff::frame::Video> = None;
    // the last one before the moment; the end of a clip has nothing after it
    let mut take = |decoder: &mut ff::decoder::Video| {
        while decoder.receive_frame(&mut picture).is_ok() {
            let after = picture
                .timestamp()
                .is_some_and(|ticks| seconds(ticks, clock) > at);
            if !after || kept.is_none() {
                kept = Some(picture.clone());
            }
            if after || !exact {
                return true;
            }
        }
        false
    };
    let mut done = false;
    for (stream, packet) in input.packets() {
        if stream.index() == index && decoder.send_packet(&packet).is_ok() {
            done = take(&mut decoder);
            if done {
                break;
            }
        }
    }
    if !done && decoder.send_eof().is_ok() {
        take(&mut decoder);
    }
    scaled(&kept?, width)
}

fn scaled(picture: &ff::frame::Video, width: u32) -> Option<Still> {
    let (w, h) = (picture.width().max(1), picture.height().max(1));
    let width = width.clamp(2, w.max(2));
    let height = (u64::from(width) * u64::from(h) / u64::from(w)).max(2) as u32;
    let mut scaler = ff::software::scaling::Context::get(
        picture.format(),
        w,
        h,
        ff::format::Pixel::RGBA,
        width,
        height,
        ff::software::scaling::Flags::BILINEAR,
    )
    .ok()?;
    let mut rgba = ff::frame::Video::empty();
    scaler.run(picture, &mut rgba).ok()?;
    let (stride, row) = (rgba.stride(0), width as usize * 4);
    let data = rgba.data(0);
    let pixels = (0..height as usize)
        .flat_map(|y| &data[y * stride..y * stride + row])
        .copied()
        .collect();
    Some(Still {
        width,
        height,
        pixels,
    })
}

/// Writes the part from `start` to `end` in another file; its length. The
/// first one stays as it is.
pub fn cut(from: &Path, out: &Path, start: f64, end: f64, title: &str) -> Result<f64, Error> {
    if end - start < 0.2 || from == out {
        return Err(Error::Empty);
    }
    let marks = read(from)?.marks;
    let part = out.with_extension("part");
    let result = copy(from, &part, start, end, title, &marks)
        .map_err(failed)
        .and_then(|length| {
            if length <= 0. {
                return Err(Error::Empty);
            }
            std::fs::rename(&part, out)
                .map(|()| length)
                .map_err(|e| Error::File(format!("{}: {e}", out.display())))
        });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn copy(
    from: &Path,
    part: &Path,
    start: f64,
    end: f64,
    title: &str,
    marks: &[Mark],
) -> Result<f64, ff::Error> {
    ff::init()?;
    let video = {
        let input = ff::format::input(from)?;
        input
            .streams()
            .best(ff::media::Type::Video)
            .ok_or(ff::Error::StreamNotFound)?
            .index()
    };
    // where it can start: the whole picture before that moment
    let first = {
        let mut input = ff::format::input(from)?;
        to(&mut input, start)?;
        input
            .packets()
            .find(|(stream, packet)| stream.index() == video && packet.is_key())
            .map(|(stream, packet)| seconds(packet.pts().unwrap_or(0), stream.time_base()))
            .ok_or(ff::Error::InvalidData)?
    };

    let mut input = ff::format::input(from)?;
    let mut output = ff::format::output_as(part, "mp4")?;
    let marks: Vec<Mark> = marks
        .iter()
        .filter(|mark| (first..end).contains(&mark.at))
        .map(|mark| Mark {
            at: mark.at - first,
            words: mark.words.clone(),
        })
        .collect();
    output.set_metadata(data(title, &marks));
    // ours of each of theirs, its clock, and the last moment it was read at
    let mut places: Vec<Option<(usize, ff::Rational, i64)>> = Vec::new();
    for stream in input.streams() {
        let kind = stream.parameters().medium();
        if !matches!(kind, ff::media::Type::Video | ff::media::Type::Audio) {
            places.push(None);
            continue;
        }
        let mut ours = output.add_stream(ff::encoder::find(ff::codec::Id::None))?;
        ours.set_parameters(stream.parameters());
        ours.set_time_base(stream.time_base());
        // SAFETY: the stream's own parameters, before the header is written:
        // the tag of another container isn't kept
        unsafe { (*(*ours.as_mut_ptr()).codecpar).codec_tag = 0 };
        places.push(Some((ours.index(), stream.time_base(), i64::MIN)));
    }
    let mut options = ff::Dictionary::new();
    options.set("movflags", "+faststart");
    output.write_header_with(options)?;

    to(&mut input, start)?;
    let mut length = 0f64;
    let mut over = vec![false; places.len()];
    for (stream, mut packet) in input.packets() {
        let n = stream.index();
        let Some(Some((ours, clock, last))) = places.get_mut(n) else {
            continue;
        };
        let (Some(shown), Some(read)) =
            (packet.pts().or(packet.dts()), packet.dts().or(packet.pts()))
        else {
            continue;
        };
        let at = seconds(shown, *clock);
        if seconds(read, *clock) >= end {
            over[n] = true;
            if places
                .iter()
                .zip(&over)
                .all(|(place, over)| place.is_none() || *over)
            {
                break;
            }
            continue;
        }
        if at + 1e-6 < first || at >= end {
            continue;
        }
        let back = (first / f64::from(*clock)).round() as i64;
        let to = output.stream(*ours).map_or(*clock, |s| s.time_base());
        let read = (read - back).max(last.saturating_add(1));
        *last = read;
        packet.set_pts(Some((shown - back).max(read)));
        packet.set_dts(Some(read));
        if n == video {
            length = length.max(at - first + seconds(packet.duration(), *clock));
        }
        packet.rescale_ts(*clock, to);
        packet.set_stream(*ours);
        packet.set_position(-1);
        packet.write_interleaved(&mut output)?;
    }
    output.write_trailer()?;
    Ok(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight seconds at ten pictures a second, a whole one each second; each
    /// second is a shade lighter.
    fn film(path: &Path, marks: &[Mark]) {
        ff::init().unwrap();
        let mut out = ff::format::output_as(path, "mp4").unwrap();
        out.set_metadata(data("A game", marks));
        let codec = ff::encoder::find(ff::codec::Id::MPEG4).unwrap();
        let mut encoder = ff::codec::context::Context::new_with_codec(codec)
            .encoder()
            .video()
            .unwrap();
        encoder.set_width(320);
        encoder.set_height(180);
        encoder.set_format(ff::format::Pixel::YUV420P);
        encoder.set_time_base((1, 10));
        encoder.set_gop(10);
        encoder.set_bit_rate(400_000);
        encoder.set_flags(ff::codec::Flags::GLOBAL_HEADER);
        let mut encoder = encoder.open_as(codec).unwrap();
        let clock = {
            let mut stream = out.add_stream(codec).unwrap();
            stream.set_time_base((1, 10));
            stream.set_parameters(&encoder);
            stream.index()
        };
        out.write_header().unwrap();
        let to = out.stream(clock).unwrap().time_base();
        let mut packet = ff::Packet::empty();
        for n in 0..=80 {
            if n == 80 {
                encoder.send_eof().unwrap();
            } else {
                let mut picture = ff::frame::Video::new(ff::format::Pixel::YUV420P, 320, 180);
                picture.data_mut(0).fill(20 + (n / 10) as u8 * 25);
                picture.data_mut(1).fill(128);
                picture.data_mut(2).fill(128);
                picture.set_pts(Some(n));
                encoder.send_frame(&picture).unwrap();
            }
            while encoder.receive_packet(&mut packet).is_ok() {
                packet.set_stream(0);
                packet.set_duration(1);
                packet.rescale_ts((1, 10), to);
                packet.write_interleaved(&mut out).unwrap();
            }
        }
        out.write_trailer().unwrap();
    }

    fn mark(at: f64, words: &str) -> Mark {
        Mark {
            at,
            words: words.into(),
        }
    }

    #[test]
    fn a_part_is_kept_with_its_marks() {
        let folder = std::env::temp_dir().join(format!("marelle-cut-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (whole, part) = (folder.join("whole.mp4"), folder.join("part.mp4"));
        let marks = [
            mark(1., "Before"),
            mark(4.5, "Boss\tdown"),
            mark(7.5, "After"),
        ];
        film(&whole, &marks);
        let reel = read(&whole).unwrap();
        assert!((reel.length - 8.).abs() < 0.2, "{}", reel.length);
        assert_eq!(reel.marks.len(), 3);

        // 3.4 is between two whole pictures: it starts at 3
        let length = cut(&whole, &part, 3.4, 6., "A game").unwrap();
        assert!((length - 3.).abs() < 0.15, "{length}");
        let kept = read(&part).unwrap();
        assert!((kept.length - 3.).abs() < 0.2, "{}", kept.length);
        assert_eq!(kept.marks, [mark(1.5, "Boss down")]);

        let shade = |path: &Path, at: f64| {
            let still = still(path, at, 64, true).unwrap();
            assert_eq!((still.width, still.height), (64, 36));
            i32::from(still.pixels[64 * 4 * 18 + 32 * 4])
        };
        // the same picture at the same moment
        for at in [0.2, 1.5, 2.8] {
            assert!((shade(&part, at) - shade(&whole, at + 3.)).abs() < 8);
        }
        assert!(shade(&whole, 7.9) > shade(&whole, 0.) + 100);
        // the whole picture before it is that of the second
        let near = still(&whole, 5.9, 64, false).unwrap();
        assert!((i32::from(near.pixels[64 * 4 * 18 + 32 * 4]) - shade(&whole, 5.)).abs() < 8);
        // after the end: the last picture
        assert!((shade(&whole, 20.) - shade(&whole, 7.9)).abs() < 8);

        assert_eq!(cut(&whole, &part, 5., 5.1, ""), Err(Error::Empty));
        assert!(cut(&folder.join("none.mp4"), &part, 0., 2., "").is_err());
        assert!(!part.with_extension("part").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn another_films_comment_has_no_marks() {
        assert!(marks_in("Recorded with love").is_empty());
        let marks = [mark(3.2, "One"), mark(10., "Two")];
        assert_eq!(marks_in(&written(&marks).unwrap()), marks);
        assert_eq!(written(&[]), None);
    }
}
