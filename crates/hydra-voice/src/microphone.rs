//! From the microphone's sound to the packets sent.

use std::collections::VecDeque;

use nnnoiseless::DenoiseState;
use opusic_c::{Application, Bitrate, Channels, Encoder, InbandFec, SampleRate, Signal};

use crate::gate::{Gate, Heard};
use crate::{FRAME, Settings, loudness, soften};

const BITRATE: u32 = 40_000;
/// The longest packet the server takes.
const LONGEST: usize = 1275;
/// What was heard just before the voice: its first sound is in there.
const BEFORE: usize = 3;
/// How loud a voice should be, and how far a quiet one is raised.
const WANTED: f32 = 0.09;
const MOST: f32 = 8.;

/// What goes on around the microphone.
#[derive(Clone, Copy, Debug, Default)]
pub struct Now {
    pub muted: bool,
    /// The key to talk is held.
    pub key: bool,
    /// The others are talking.
    pub others: bool,
}

pub struct Microphone {
    noise: Box<DenoiseState<'static>>,
    encoder: Encoder,
    pending: Vec<f32>,
    before: VecDeque<Vec<f32>>,
    gate: Gate,
    gain: f32,
    talking: bool,
    number: u16,
}

impl Microphone {
    pub fn new() -> Result<Self, String> {
        let words = |error: opusic_c::ErrorCode| format!("opus: {error:?}");
        let mut encoder =
            Encoder::new(Channels::Mono, SampleRate::Hz48000, Application::Voip).map_err(words)?;
        encoder
            .set_bitrate(Bitrate::Value(BITRATE))
            .map_err(words)?;
        encoder.set_signal(Signal::Voice).map_err(words)?;
        // a slow link loses packets at the server: the next one tells again
        encoder.set_inband_fec(InbandFec::Mode1).map_err(words)?;
        encoder.set_packet_loss(5).map_err(words)?;
        // little work: a game runs beside
        encoder.set_complexity(5).map_err(words)?;
        Ok(Microphone {
            noise: DenoiseState::new(),
            encoder,
            pending: Vec::new(),
            before: VecDeque::new(),
            gate: Gate::default(),
            gain: 1.,
            talking: false,
            number: 0,
        })
    }

    pub fn talking(&self) -> bool {
        self.talking
    }

    /// `sound` at 48 kHz; each packet made goes to `send`, its number first.
    pub fn push(
        &mut self,
        sound: &[f32],
        settings: &Settings,
        now: Now,
        mut send: impl FnMut(Vec<u8>),
    ) {
        self.pending.extend_from_slice(sound);
        let mut frames = std::mem::take(&mut self.pending);
        let whole = frames.len() / FRAME * FRAME;
        for frame in frames[..whole].chunks_exact(FRAME) {
            self.frame(frame, settings, now, &mut send);
        }
        frames.drain(..whole);
        self.pending = frames;
    }

    fn frame(
        &mut self,
        sound: &[f32],
        settings: &Settings,
        now: Now,
        send: &mut impl FnMut(Vec<u8>),
    ) {
        let (clean, voice) = self.clean(sound);
        let heard = Heard {
            voice,
            loudness: loudness(&clean),
            echo: settings.speakers && now.others,
        };
        // it follows the voice even when the key decides
        let voice = self.gate.open(&heard);
        let open = !now.muted && if settings.key { now.key } else { voice };
        let mut kept = if settings.clean {
            clean
        } else {
            sound.to_vec()
        };
        if voice {
            self.follow(heard.loudness);
        }
        for sample in &mut kept {
            *sample = soften(*sample * self.gain);
        }
        if open {
            if !self.talking {
                // with the key, what came before it isn't to be heard
                for frame in std::mem::take(&mut self.before) {
                    if !settings.key {
                        self.send(&frame, send);
                    }
                }
            }
            self.send(&kept, send);
        } else {
            self.before.push_back(kept);
            if self.before.len() > BEFORE {
                self.before.pop_front();
            }
        }
        if now.muted {
            self.before.clear();
        }
        self.talking = open;
    }

    /// The sound without its noise, and how sure it is of a voice.
    fn clean(&mut self, sound: &[f32]) -> (Vec<f32>, f32) {
        const WHOLE: f32 = 32_767.;
        const PART: usize = DenoiseState::FRAME_SIZE;
        let loud: Vec<f32> = sound.iter().map(|s| s * WHOLE).collect();
        let mut out = vec![0.; loud.len()];
        let mut voice = 0f32;
        for (from, to) in loud.chunks_exact(PART).zip(out.chunks_exact_mut(PART)) {
            voice = voice.max(self.noise.process_frame(to, from));
        }
        for sample in &mut out {
            *sample /= WHOLE;
        }
        (out, voice)
    }

    /// The gain goes slowly to the one this voice needs, faster down than up.
    fn follow(&mut self, loudness: f32) {
        if loudness < 0.004 {
            return;
        }
        let wanted = (WANTED / loudness).clamp(0.3, MOST);
        let pace = if wanted < self.gain { 0.1 } else { 0.02 };
        self.gain += (wanted - self.gain) * pace;
    }

    fn send(&mut self, sound: &[f32], send: &mut impl FnMut(Vec<u8>)) {
        let mut packet = vec![0; 2 + LONGEST];
        match self.encoder.encode_float_to_slice(sound, &mut packet[2..]) {
            Ok(length) => {
                packet[..2].copy_from_slice(&self.number.to_be_bytes());
                packet.truncate(2 + length);
                self.number = self.number.wrapping_add(1);
                send(packet);
            }
            Err(error) => log::debug!("[voice] a packet wasn't made: {error:?}"),
        }
    }
}
