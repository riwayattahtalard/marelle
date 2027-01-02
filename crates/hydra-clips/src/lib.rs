//! Dev-OS fork: clips of the last seconds of a game.
//!
//! While a game is recorded, its window goes from Windows Graphics Capture to
//! the graphics card's video encoder without passing by the processor, and
//! only the last seconds stay in memory, already compressed ([`ring`]). The
//! sound played is kept beside ([`sound`]). Nothing is written on the disk
//! until a clip is asked for ([`save`]).

pub mod cut;
pub mod ring;
pub mod save;
pub mod sound;

#[cfg(windows)]
mod loopback;
#[cfg(windows)]
mod record;
#[cfg(windows)]
pub use record::Recorder;

/// What is recorded, and how.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// How much is kept.
    pub seconds: u32,
    /// The clip's height at most; a smaller window keeps its size.
    pub height: u32,
    pub fps: u32,
    pub sound: bool,
}

impl Settings {
    /// Bits a second: about 0.1 a pixel, which a game in motion needs.
    pub fn bitrate(&self, width: u32, height: u32) -> i64 {
        let pixels = i64::from(width) * i64::from(height) * i64::from(self.fps);
        (pixels / 10).clamp(2_000_000, 16_000_000)
    }

    /// The clip's size for a window's: never bigger, sides even (4:2:0).
    pub fn size(&self, width: u32, height: u32) -> (u32, u32) {
        let height = height.max(2);
        let to = height.min(self.height);
        let wide = (u64::from(width) * u64::from(to) + u64::from(height) / 2) / u64::from(height);
        ((wide as u32).max(2) & !1, to.max(2) & !1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// This computer has no video encoder that can be used.
    Encoder(String),
    /// The window can't be captured.
    Window(String),
    /// Nothing was recorded yet.
    Empty,
    /// The file couldn't be written.
    File(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Encoder(why) => write!(f, "no video encoder: {why}"),
            Error::Window(why) => write!(f, "the window can't be captured: {why}"),
            Error::Empty => f.write_str("nothing is recorded yet"),
            Error::File(why) => write!(f, "the clip can't be written: {why}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_never_bigger_than_its_window() {
        let settings = Settings {
            seconds: 30,
            height: 1080,
            fps: 60,
            sound: true,
        };
        assert_eq!(settings.size(1920, 1080), (1920, 1080));
        assert_eq!(settings.size(3840, 2160), (1920, 1080));
        assert_eq!(settings.size(1281, 721), (1280, 720));
        assert_eq!(settings.size(2560, 1600), (1728, 1080));
        assert_eq!(settings.size(0, 0), (2, 2));
        assert_eq!(settings.bitrate(1920, 1080), 12_441_600);
        assert_eq!(settings.bitrate(320, 240), 2_000_000);
    }
}
