//! The others' voices, put back in order and played together.
//!
//! Packets come over a TCP link: none is out of order, but some come late and
//! the server leaves some out for a link that doesn't follow. Each voice waits
//! for a few of them before it is played, more when they come unevenly.

use std::collections::{BTreeMap, VecDeque};

use opusic_c::{Channels, Decoder, SampleRate};

use crate::{FRAME, RATE, loudness, soften};

/// What waits before a voice starts, in packets of 20 ms.
const LEAST: usize = 2;
const MOST: usize = 10;
/// More than this above what should wait: the oldest go, or the voice would
/// stay late for good.
const LATE: usize = 6;
/// A voice that comes back this soon hadn't stopped: its packets were late.
const SOON: u64 = RATE as u64 / 4;
/// Without a hitch for this long, one packet less has to wait.
const CALM: u64 = RATE as u64 * 15;
/// A voice that started has at most this to wait for more.
const PATIENCE: u64 = RATE as u64 / 8;

struct Voice {
    decoder: Decoder,
    waiting: VecDeque<(u16, Vec<u8>)>,
    /// Decoded, not played yet.
    ready: VecDeque<f32>,
    expected: Option<u16>,
    playing: bool,
    target: usize,
    /// When the first that waits came, when the sound ran out, the last hitch.
    came: u64,
    dried: Option<u64>,
    hitch: u64,
    level: f32,
    volume: f32,
}

impl Voice {
    fn new(volume: f32, now: u64) -> Option<Self> {
        Some(Voice {
            decoder: Decoder::new(Channels::Mono, SampleRate::Hz48000).ok()?,
            waiting: VecDeque::new(),
            ready: VecDeque::new(),
            expected: None,
            playing: false,
            target: LEAST,
            came: 0,
            dried: None,
            hitch: now,
            level: 0.,
            volume,
        })
    }

    fn push(&mut self, number: u16, opus: &[u8], now: u64) {
        if self.waiting.is_empty() && !self.playing {
            self.came = now;
            if self.dried.take().is_some_and(|at| now - at < SOON) {
                self.target = (self.target + 1).min(MOST);
                self.hitch = now;
            }
        }
        self.waiting.push_back((number, opus.to_vec()));
        while self.waiting.len() > self.target + LATE {
            self.waiting.pop_front();
            self.expected = None;
        }
    }

    fn decode(&mut self, packet: &[u8], again: bool) {
        let mut sound = [0.; FRAME * 6];
        // a lost one is as long as the others
        let room = if packet.is_empty() || again {
            FRAME
        } else {
            sound.len()
        };
        match self
            .decoder
            .decode_float_to_slice(packet, &mut sound[..room], again)
        {
            Ok(count) => self.ready.extend(&sound[..count.min(room)]),
            Err(error) => log::debug!("[voice] a packet couldn't be read: {error:?}"),
        }
    }

    /// Gets the next 20 ms ready.
    fn next(&mut self, now: u64) {
        if !self.playing {
            let enough = self.waiting.len() >= self.target
                || (!self.waiting.is_empty() && now - self.came >= PATIENCE);
            if !enough {
                return;
            }
            self.playing = true;
        }
        if now - self.hitch > CALM && self.target > LEAST {
            self.target -= 1;
            self.hitch = now;
        }
        let Some((number, packet)) = self.waiting.pop_front() else {
            // the end of a sentence, or a late packet: the sound fades out
            self.playing = false;
            self.dried = Some(now);
            self.decode(&[], false);
            let count = self.ready.len() as f32;
            for (i, sample) in self.ready.iter_mut().enumerate() {
                *sample *= 1. - i as f32 / count;
            }
            return;
        };
        let missing = self.expected.map_or(0, |e| number.wrapping_sub(e));
        if (1..=3).contains(&missing) {
            for _ in 1..missing {
                self.decode(&[], false);
            }
            // the last one lost is told again, roughly, in this one
            self.decode(&packet, true);
        }
        self.decode(&packet, false);
        self.expected = Some(number.wrapping_add(1));
    }
}

#[derive(Default)]
pub struct Mixer {
    voices: BTreeMap<u8, Voice>,
    volumes: BTreeMap<u8, f32>,
    /// Samples played.
    now: u64,
}

impl Mixer {
    /// A packet as the server gives it: who, its number, the voice.
    pub fn receive(&mut self, packet: &[u8]) {
        let [place, a, b, opus @ ..] = packet else {
            return;
        };
        if opus.is_empty() {
            return;
        }
        let volume = self.volumes.get(place).copied().unwrap_or(1.);
        if !self.voices.contains_key(place) {
            let Some(voice) = Voice::new(volume, self.now) else {
                return;
            };
            self.voices.insert(*place, voice);
        }
        if let Some(voice) = self.voices.get_mut(place) {
            voice.push(u16::from_be_bytes([*a, *b]), opus, self.now);
        }
    }

    /// Who is there now, and how loud each is wanted: a place can be taken
    /// again by somebody else.
    pub fn people(&mut self, volumes: BTreeMap<u8, f32>) {
        self.voices.retain(|place, _| volumes.contains_key(place));
        for (place, voice) in &mut self.voices {
            voice.volume = volumes[place];
        }
        self.volumes = volumes;
    }

    /// The next sound to play.
    pub fn fill(&mut self, out: &mut [f32], volume: f32) {
        out.fill(0.);
        for voice in self.voices.values_mut() {
            while voice.ready.len() < out.len() {
                let before = voice.ready.len();
                voice.next(self.now);
                if voice.ready.len() == before {
                    break;
                }
            }
            let count = voice.ready.len().min(out.len());
            let played: Vec<f32> = voice.ready.drain(..count).collect();
            voice.level = voice.level.max(loudness(&played));
            voice.level *= 0.9;
            for (out, sample) in out.iter_mut().zip(played) {
                *out += sample * voice.volume;
            }
        }
        for sample in out.iter_mut() {
            *sample = soften(*sample * volume);
        }
        self.now += out.len() as u64;
    }

    /// Who is heard now.
    pub fn talking(&self) -> Vec<u8> {
        self.voices
            .iter()
            .filter(|(_, voice)| voice.playing && voice.level > 0.005)
            .map(|(place, _)| *place)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::microphone::Now;
    use crate::{Microphone, Settings};

    /// A hum, sent as it is: the key is held, nothing is cleaned.
    fn packets(seconds: f32) -> Vec<Vec<u8>> {
        let mut microphone = Microphone::new().unwrap();
        let settings = Settings {
            key: true,
            clean: false,
            ..Default::default()
        };
        let now = Now {
            key: true,
            ..Default::default()
        };
        let tone: Vec<f32> = (0..(seconds * RATE as f32) as usize)
            .map(|i| (i as f32 / RATE as f32 * 300. * std::f32::consts::TAU).sin() * 0.3)
            .collect();
        let mut out = Vec::new();
        for block in tone.chunks(480) {
            microphone.push(block, &settings, now, |packet| out.push(packet));
        }
        out
    }

    fn from(place: u8, packet: &[u8]) -> Vec<u8> {
        [&[place], packet].concat()
    }

    #[test]
    fn a_voice_goes_through() {
        let packets = packets(1.);
        assert_eq!(packets.len(), 50);
        assert!(packets.iter().all(|p| p.len() < 400));
        let mut mixer = Mixer::default();
        let mut heard = Vec::new();
        for packet in &packets {
            mixer.receive(&from(3, packet));
            let mut out = [0.; FRAME];
            mixer.fill(&mut out, 1.);
            heard.extend(out);
        }
        assert_eq!(mixer.talking(), [3]);
        let level = loudness(&heard[heard.len() / 2..]);
        // brought to the loudness of a voice
        assert!((0.05..0.3).contains(&level), "{level}");
        // it stops by itself
        for _ in 0..40 {
            mixer.fill(&mut [0.; FRAME], 1.);
        }
        assert!(mixer.talking().is_empty());
        let mut out = [1.; FRAME];
        mixer.fill(&mut out, 1.);
        assert!(out.iter().all(|s| *s == 0.));
    }

    #[test]
    fn uneven_packets_make_it_wait_longer_then_less() {
        let packets = packets(12.);
        let mut mixer = Mixer::default();
        let mut sent = packets.iter();
        // five at a time, now after 140 ms, now after 60
        for turn in 0..60 {
            if matches!(turn % 10, 0 | 7) {
                for packet in sent.by_ref().take(5) {
                    mixer.receive(&from(0, packet));
                }
            }
            mixer.fill(&mut [0.; FRAME], 1.);
        }
        let target = mixer.voices[&0].target;
        assert!(target > LEAST, "{target}");
        let mut silent = 0;
        for turn in 0..60 {
            if matches!(turn % 10, 0 | 7) {
                for packet in sent.by_ref().take(5) {
                    mixer.receive(&from(0, packet));
                }
            }
            let mut out = [0.; FRAME];
            mixer.fill(&mut out, 1.);
            silent += usize::from(loudness(&out) < 0.01);
        }
        assert!(silent <= 2, "{silent}");
    }

    #[test]
    fn a_late_voice_catches_up_and_a_lost_packet_is_covered() {
        let packets = packets(2.);
        let mut mixer = Mixer::default();
        for packet in &packets[..30] {
            mixer.receive(&from(1, packet));
        }
        assert!(mixer.voices[&1].waiting.len() <= LEAST + LATE);
        let mut mixer = Mixer::default();
        let mut quiet = 0;
        for (i, packet) in packets.iter().enumerate() {
            if i % 10 != 9 {
                mixer.receive(&from(1, packet));
            }
            let mut out = [0.; FRAME];
            mixer.fill(&mut out, 1.);
            quiet += usize::from(i > 5 && loudness(&out) < 0.02);
        }
        assert!(quiet <= 8, "{quiet}");
    }

    #[test]
    fn somebody_who_left_is_not_heard_and_a_volume_counts() {
        let packets = packets(0.4);
        let mut mixer = Mixer::default();
        mixer.people(BTreeMap::from([(0, 0.), (1, 1.)]));
        for packet in &packets[..4] {
            mixer.receive(&from(0, packet));
        }
        let mut out = [0.; FRAME * 2];
        mixer.fill(&mut out, 1.);
        assert!(loudness(&out) < 1e-6);
        mixer.people(BTreeMap::from([(1, 1.)]));
        assert!(mixer.voices.is_empty());
        mixer.receive(&[1]);
        mixer.receive(&[1, 0, 0]);
        mixer.receive(&[1, 0, 0, 255, 255, 255]);
        mixer.fill(&mut out, 1.);
    }
}
