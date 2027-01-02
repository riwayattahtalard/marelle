//! Dev-OS fork: talking together while playing (`server/src/voice.ts` hands
//! the voices over, `hydra-core/src/voice.rs` is the line to it).
//!
//! [`Microphone`] and [`Mixer`] are plain code: sound in, packets out, and the
//! other way round. [`Call`] holds both to this computer's devices. Everything
//! inside is 48 kHz, one channel, 20 ms at a time.

mod call;
mod gate;
mod microphone;
mod mixer;
mod rate;

pub use call::{Call, Device, devices};
pub use microphone::Microphone;
pub use mixer::Mixer;

pub const RATE: u32 = 48_000;
/// 20 ms.
pub const FRAME: usize = 960;

/// What the player chose; it can change during a call.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Only while the key is held, instead of whenever there is a voice.
    pub key: bool,
    /// Fans and keys out of the microphone's sound.
    pub clean: bool,
    /// The others come out of speakers, which this microphone hears too.
    pub speakers: bool,
    /// Of all the others, 1 being as it comes.
    pub volume: f32,
    /// The ids of [`devices`]; none: Windows' own choice, as it changes.
    pub input: Option<String>,
    pub output: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            key: false,
            clean: true,
            speakers: false,
            volume: 1.,
            input: None,
            output: None,
        }
    }
}

pub(crate) fn loudness(sound: &[f32]) -> f32 {
    if sound.is_empty() {
        return 0.;
    }
    (sound.iter().map(|s| s * s).sum::<f32>() / sound.len() as f32).sqrt()
}

/// Loud is squeezed rather than cut.
pub(crate) fn soften(sample: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let over = sample.abs() - KNEE;
    if over <= 0. {
        return sample;
    }
    (KNEE + (1. - KNEE) * (over / (1. - KNEE)).tanh()).copysign(sample)
}
