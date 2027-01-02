//! Writes a made-up clip of 30 seconds with two marks, to look at the page
//! that cuts them without recording a game:
//!
//!   cargo run -p hydra-clips --example sample_clip -- <file.mp4>
//!
//! Put it in `<folder>/<game>/` and start the app with
//! `HYDRA_DEV_CAPTURES=<folder>`.

use ffmpeg_next as ff;

const SIZE: (u32, u32) = (640, 360);
const FPS: i32 = 15;
const SECONDS: i64 = 30;

fn main() -> Result<(), ff::Error> {
    let file = std::env::args().nth(1).expect("the file to write");
    ff::init()?;
    let mut out = ff::format::output_as(&file, "mp4")?;
    let mut data = ff::Dictionary::new();
    data.set("title", "Hades");
    let marks = "marelle-marks\n9.5\tPremier pas\n22.0\tSans une égratignure";
    data.set("comment", marks);
    out.set_metadata(data);
    let codec = ff::encoder::find(ff::codec::Id::MPEG4).ok_or(ff::Error::EncoderNotFound)?;
    let mut encoder = ff::codec::context::Context::new_with_codec(codec)
        .encoder()
        .video()?;
    encoder.set_width(SIZE.0);
    encoder.set_height(SIZE.1);
    encoder.set_format(ff::format::Pixel::YUV420P);
    encoder.set_time_base((1, FPS));
    encoder.set_gop(FPS as u32 * 2);
    encoder.set_bit_rate(1_500_000);
    encoder.set_flags(ff::codec::Flags::GLOBAL_HEADER);
    let mut encoder = encoder.open_as(codec)?;
    let mut stream = out.add_stream(codec)?;
    stream.set_time_base((1, FPS));
    stream.set_parameters(&encoder);
    out.write_header()?;
    let to = out.stream(0).ok_or(ff::Error::StreamNotFound)?.time_base();
    let mut packet = ff::Packet::empty();
    let count = SECONDS * i64::from(FPS);
    for n in 0..=count {
        if n == count {
            encoder.send_eof()?;
        } else {
            encoder.send_frame(&picture(n, count))?;
        }
        while encoder.receive_packet(&mut packet).is_ok() {
            packet.set_stream(0);
            packet.set_duration(1);
            packet.rescale_ts((1, FPS), to);
            packet.write_interleaved(&mut out)?;
        }
    }
    out.write_trailer()
}

/// A light square that crosses the picture, on a ground that changes.
fn picture(n: i64, count: i64) -> ff::frame::Video {
    let (w, h) = (SIZE.0 as usize, SIZE.1 as usize);
    let mut picture = ff::frame::Video::new(ff::format::Pixel::YUV420P, SIZE.0, SIZE.1);
    let left = (w - 90) * n as usize / count as usize;
    let stride = picture.stride(0);
    let light = picture.data_mut(0);
    for y in 0..h {
        for x in 0..w {
            let square = (left..left + 90).contains(&x) && (135..225).contains(&y);
            light[y * stride + x] = if square { 220 } else { (40 + y / 6) as u8 };
        }
    }
    let shade = (n * 90 / count) as u8;
    picture.data_mut(1).fill(150 - shade / 2);
    picture.data_mut(2).fill(110 + shade);
    picture.set_pts(Some(n));
    picture
}
