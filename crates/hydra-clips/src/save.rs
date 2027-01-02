//! Writes a clip: the pictures as they were compressed, the sound in AAC, in
//! an MP4 any player reads.

use std::path::Path;

use ffmpeg_next as ff;

use crate::Error;
use crate::cut::Mark;
use crate::ring::Packet;
use crate::sound::Sample;

/// The pictures' own settings, needed to read them.
#[derive(Clone, Debug, Default)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// H.264's headers (SPS and PPS), as the encoder gives them.
    pub headers: Vec<u8>,
}

pub struct Track {
    pub rate: u32,
    pub samples: Vec<Sample>,
}

const CLOCK: ff::Rational = ff::Rational(1, 1_000_000);
const SOUND_BITS: usize = 160_000;

/// H.264's headers from a whole picture, for the encoders that only put them
/// there.
pub fn headers_in(data: &[u8]) -> Vec<u8> {
    let mut starts: Vec<(usize, usize)> = Vec::new(); // (where it starts, its body)
    let mut at = 0;
    while at + 3 <= data.len() {
        if data[at..at + 3] == [0, 0, 1] {
            let before = usize::from(at > 0 && data[at - 1] == 0);
            starts.push((at - before, at + 3));
            at += 3;
        } else {
            at += 1;
        }
    }
    let mut headers = Vec::new();
    for (n, (start, body)) in starts.iter().enumerate() {
        let end = starts.get(n + 1).map_or(data.len(), |(next, _)| *next);
        // 7: SPS, 8: PPS
        if data.get(*body).is_some_and(|b| matches!(b & 0x1f, 7 | 8)) {
            headers.extend_from_slice(&data[*start..end]);
        }
    }
    headers
}

/// Writes beside, then gives its name: a clip is never half there.
pub fn write(
    path: &Path,
    format: &Format,
    packets: &[Packet],
    sound: Option<&Track>,
    title: &str,
    marks: &[Mark],
) -> Result<(), Error> {
    if packets.is_empty() {
        return Err(Error::Empty);
    }
    let failed = |why: String| Error::File(why);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| failed(e.to_string()))?;
    }
    let part = path.with_extension("part");
    let written =
        mux(&part, format, packets, sound, title, marks).map_err(|e| failed(e.to_string()));
    let written = written.and_then(|()| {
        std::fs::rename(&part, path).map_err(|e| failed(format!("{}: {e}", path.display())))
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

fn mux(
    path: &Path,
    format: &Format,
    packets: &[Packet],
    sound: Option<&Track>,
    title: &str,
    marks: &[Mark],
) -> Result<(), ff::Error> {
    ff::init()?;
    let mut out = ff::format::output_as(path, "mp4")?;
    out.set_metadata(crate::cut::data(title, marks));

    let video = {
        let mut stream = out.add_stream(ff::codec::Id::H264)?;
        stream.set_time_base(CLOCK);
        stream.set_avg_frame_rate((format.fps as i32, 1));
        // SAFETY: the stream's own parameters, filled before the header is
        // written; the headers go in a buffer FFmpeg frees.
        unsafe {
            let parameters = (*stream.as_mut_ptr()).codecpar;
            (*parameters).codec_type = ff::ffi::AVMediaType::AVMEDIA_TYPE_VIDEO;
            (*parameters).codec_id = ff::ffi::AVCodecID::AV_CODEC_ID_H264;
            (*parameters).width = format.width as i32;
            (*parameters).height = format.height as i32;
            (*parameters).format = ff::ffi::AVPixelFormat::AV_PIX_FMT_YUV420P as i32;
            (*parameters).color_range = ff::ffi::AVColorRange::AVCOL_RANGE_MPEG;
            (*parameters).color_primaries = ff::ffi::AVColorPrimaries::AVCOL_PRI_BT709;
            (*parameters).color_trc = ff::ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            (*parameters).color_space = ff::ffi::AVColorSpace::AVCOL_SPC_BT709;
            let room = format.headers.len() + ff::ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize;
            let headers = ff::ffi::av_mallocz(room) as *mut u8;
            if headers.is_null() {
                return Err(ff::Error::from(ff::ffi::AVERROR(ff::ffi::ENOMEM)));
            }
            std::ptr::copy_nonoverlapping(format.headers.as_ptr(), headers, format.headers.len());
            (*parameters).extradata = headers;
            (*parameters).extradata_size = format.headers.len() as i32;
        }
        stream.index()
    };

    let mut voice = sound
        .filter(|track| !track.samples.is_empty())
        .map(|track| Voice::new(&mut out, track))
        .transpose()?;

    // the index first: a player starts before it has the whole file
    let mut options = ff::Dictionary::new();
    options.set("movflags", "+faststart");
    out.write_header_with(options)?;

    let clock = out.stream(video).map_or(CLOCK, |s| s.time_base());
    let start = packets[0].at;
    let mut last = i64::MIN;
    for (n, packet) in packets.iter().enumerate() {
        if let Some(voice) = &mut voice {
            voice.write_until(&mut out, packet.at - start)?;
        }
        let mut written = ff::Packet::copy(&packet.data);
        // read in order, whatever the encoder said
        let read_at = (packet.read_at - start).max(last.saturating_add(1));
        last = read_at;
        written.set_stream(video);
        written.set_pts(Some((packet.at - start).max(read_at)));
        written.set_dts(Some(read_at));
        let next = packets
            .get(n + 1)
            .map_or(1_000_000 / i64::from(format.fps.max(1)), |p| {
                p.at - packet.at
            });
        written.set_duration(next.max(1));
        if packet.key {
            written.set_flags(ff::codec::packet::Flags::KEY);
        }
        written.rescale_ts(CLOCK, clock);
        written.write_interleaved(&mut out)?;
    }
    if let Some(mut voice) = voice {
        voice.write_until(&mut out, i64::MAX)?;
        voice.finish(&mut out)?;
    }
    out.write_trailer()
}

/// The sound's side of the file.
struct Voice<'a> {
    encoder: ff::encoder::Audio,
    stream: usize,
    track: &'a Track,
    /// Samples already given.
    given: usize,
    size: usize,
}

impl<'a> Voice<'a> {
    fn new(out: &mut ff::format::context::Output, track: &'a Track) -> Result<Self, ff::Error> {
        let codec = ff::encoder::find(ff::codec::Id::AAC).ok_or(ff::Error::EncoderNotFound)?;
        let mut encoder = ff::codec::context::Context::new_with_codec(codec)
            .encoder()
            .audio()?;
        encoder.set_rate(track.rate as i32);
        encoder.set_channel_layout(ff::ChannelLayout::STEREO);
        encoder.set_format(ff::format::Sample::F32(ff::format::sample::Type::Planar));
        encoder.set_bit_rate(SOUND_BITS);
        encoder.set_time_base((1, track.rate as i32));
        encoder.set_flags(ff::codec::Flags::GLOBAL_HEADER);
        let encoder = encoder.open_as(codec)?;
        let mut stream = out.add_stream(codec)?;
        stream.set_time_base((1, track.rate as i32));
        stream.set_parameters(&encoder);
        let size = (encoder.frame_size() as usize).max(1);
        Ok(Voice {
            stream: stream.index(),
            encoder,
            track,
            given: 0,
            size,
        })
    }

    /// Gives the sound up to a moment of the clip (microseconds).
    fn write_until(
        &mut self,
        out: &mut ff::format::context::Output,
        until: i64,
    ) -> Result<(), ff::Error> {
        let rate = i128::from(self.track.rate);
        while self.given < self.track.samples.len()
            && self.given as i128 * 1_000_000 / rate <= i128::from(until)
        {
            let end = (self.given + self.size).min(self.track.samples.len());
            let block = &self.track.samples[self.given..end];
            let mut frame = ff::frame::Audio::new(
                ff::format::Sample::F32(ff::format::sample::Type::Planar),
                self.size,
                ff::ChannelLayout::STEREO,
            );
            frame.set_rate(self.track.rate);
            frame.set_pts(Some(self.given as i64));
            for side in 0..2 {
                let plane = frame.plane_mut::<f32>(side);
                for (at, to) in plane.iter_mut().enumerate() {
                    let sample = block.get(at).map_or(0, |s| s[side]);
                    *to = f32::from(sample) / f32::from(i16::MAX);
                }
            }
            self.encoder.send_frame(&frame)?;
            self.given = end;
            self.drain(out)?;
        }
        Ok(())
    }

    fn finish(&mut self, out: &mut ff::format::context::Output) -> Result<(), ff::Error> {
        self.encoder.send_eof()?;
        self.drain(out)
    }

    fn drain(&mut self, out: &mut ff::format::context::Output) -> Result<(), ff::Error> {
        let from = ff::Rational(1, self.track.rate as i32);
        let to = out.stream(self.stream).map_or(from, |s| s.time_base());
        let mut packet = ff::Packet::empty();
        while self.encoder.receive_packet(&mut packet).is_ok() {
            packet.set_stream(self.stream);
            packet.rescale_ts(from, to);
            packet.write_interleaved(out)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_headers_are_found_in_a_whole_picture() {
        let picture = [
            0, 0, 0, 1, 0x09, 0x10, // a delimiter
            0, 0, 0, 1, 0x67, 1, 2, 3, // SPS
            0, 0, 1, 0x68, 4, 5, // PPS
            0, 0, 1, 0x65, 9, 9, 9, // the picture
        ];
        assert_eq!(
            headers_in(&picture),
            [0, 0, 0, 1, 0x67, 1, 2, 3, 0, 0, 1, 0x68, 4, 5]
        );
        assert!(headers_in(&[0, 0, 1]).is_empty());
        assert!(headers_in(&[]).is_empty());
    }

    #[test]
    fn nothing_recorded_writes_nothing() {
        let path = std::env::temp_dir().join("marelle-no-clip.mp4");
        let written = write(&path, &Format::default(), &[], None, "", &[]);
        assert_eq!(written, Err(Error::Empty));
        assert!(!path.exists());
    }
}
