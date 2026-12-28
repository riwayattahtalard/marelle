//! The last seconds of the sound played, in stereo, placed on the clock of
//! the pictures: Windows gives nothing while nothing plays, and a sound card
//! never counts time exactly as the computer does.

use std::collections::VecDeque;

pub type Sample = [i16; 2];

pub struct Sound {
    rate: u32,
    /// The place in time of the first sample, counted in samples.
    start: i64,
    samples: VecDeque<Sample>,
    most: usize,
}

impl Sound {
    pub fn new(rate: u32, seconds: u32) -> Self {
        Sound {
            rate: rate.max(1),
            start: 0,
            samples: VecDeque::new(),
            most: rate as usize * seconds as usize,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    fn place(&self, at: i64) -> i64 {
        (i128::from(at) * i128::from(self.rate) / 1_000_000) as i64
    }

    /// Adds what was heard from `at` (microseconds). A tenth of a second of
    /// difference is only the sound card's way of giving its blocks.
    pub fn push(&mut self, at: i64, block: &[Sample]) {
        let slack = i64::from(self.rate / 10);
        let place = self.place(at);
        let next = self.start + self.samples.len() as i64;
        let ahead = next - place;
        if self.samples.is_empty() || -ahead >= self.most as i64 {
            self.samples.clear();
            self.start = place;
        } else if -ahead > slack {
            self.samples
                .extend(std::iter::repeat_n([0, 0], (-ahead) as usize));
        }
        let skip = if !self.samples.is_empty() && ahead > slack {
            (ahead as usize).min(block.len())
        } else {
            0
        };
        self.samples.extend(&block[skip..]);
        let over = self.samples.len().saturating_sub(self.most);
        self.samples.drain(..over);
        self.start += over as i64;
    }

    /// What was heard between two moments, silence where nothing played.
    pub fn read(&self, from: i64, to: i64) -> Vec<Sample> {
        let (from, to) = (self.place(from), self.place(to));
        (from..to.max(from))
            .map(|place| {
                usize::try_from(place - self.start)
                    .ok()
                    .and_then(|at| self.samples.get(at))
                    .copied()
                    .unwrap_or_default()
            })
            .collect()
    }
}

/// Any number of channels to two. The usual order: left, right, centre, low,
/// then the ones behind and beside, by pairs.
pub fn stereo(frame: &[f32]) -> Sample {
    let to = |value: f32| (value.clamp(-1., 1.) * f32::from(i16::MAX)) as i16;
    match frame {
        [] => [0, 0],
        [one] => [to(*one), to(*one)],
        [left, right] => [to(*left), to(*right)],
        [left, right, rest @ ..] => {
            let centre = if rest.len() >= 2 { rest[0] * 0.7 } else { 0. };
            let (mut l, mut r) = (left + centre, right + centre);
            for pair in rest.iter().skip(2).collect::<Vec<_>>().chunks(2) {
                if let [a, b] = pair {
                    l += *a * 0.5;
                    r += *b * 0.5;
                }
            }
            [to(l), to(r)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: i64 = 1_000_000;

    #[test]
    fn a_silence_keeps_its_length() {
        let mut sound = Sound::new(1_000, 30);
        sound.push(0, &[[1, 1]; 500]);
        // nothing played for two seconds
        sound.push(5 * SECOND / 2, &[[2, 2]; 500]);
        let heard = sound.read(0, 3 * SECOND);
        assert_eq!(heard.len(), 3_000);
        assert_eq!((heard[499], heard[500]), ([1, 1], [0, 0]));
        assert_eq!((heard[2_499], heard[2_500]), ([0, 0], [2, 2]));
        assert_eq!(sound.read(10 * SECOND, 11 * SECOND), vec![[0, 0]; 1_000]);
        assert!(sound.read(SECOND, 0).is_empty());
    }

    #[test]
    fn only_the_last_seconds_stay() {
        let mut sound = Sound::new(1_000, 2);
        for second in 0..10i64 {
            sound.push(second * SECOND, &[[second as i16, 0]; 1_000]);
        }
        assert_eq!(sound.samples.len(), 2_000);
        assert_eq!(sound.read(8 * SECOND, 10 * SECOND)[0], [8, 0]);
        // away for longer than what is kept
        sound.push(60 * SECOND, &[[7, 7]; 10]);
        assert_eq!(sound.samples.len(), 10);
        assert_eq!(sound.read(60 * SECOND, 60 * SECOND + 1_000), [[7, 7]]);
    }

    #[test]
    fn a_card_that_counts_too_fast_is_brought_back() {
        let mut sound = Sound::new(1_000, 60);
        // 1 % too many samples, a second at a time
        for second in 0..50i64 {
            sound.push(second * SECOND, &[[1, 1]; 1_010]);
        }
        let end = sound.start + sound.samples.len() as i64;
        assert!((50_000..50_150).contains(&end), "{end}");
    }

    #[test]
    fn every_number_of_channels_makes_two() {
        assert_eq!(stereo(&[]), [0, 0]);
        assert_eq!(stereo(&[1.]), [i16::MAX, i16::MAX]);
        assert_eq!(stereo(&[1., -2.]), [i16::MAX, -i16::MAX]);
        // 5.1: the voice in the middle reaches both sides
        let six = stereo(&[0., 0., 0.5, 1., 0.2, 0.]);
        assert!(six[0] > six[1] && six[1] > 0);
        assert_eq!(stereo(&[0., 0., 0.4]), [0, 0]);
    }
}
