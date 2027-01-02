//! From a device's rate to ours and back, block after block.

pub struct Resampler {
    /// How far to move in the input for one sample out.
    step: f64,
    /// Where the next one is, from the last sample of the block before.
    at: f64,
    last: f32,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Resampler {
            step: f64::from(from.max(1)) / f64::from(to.max(1)),
            at: 1.,
            last: 0.,
        }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        // the same rate goes through as it is
        if self.step == 1. {
            out.extend_from_slice(input);
            return;
        }
        let sample = |i: usize| if i == 0 { self.last } else { input[i - 1] };
        while self.at < input.len() as f64 {
            let (whole, part) = (self.at as usize, self.at.fract() as f32);
            out.push(sample(whole) * (1. - part) + sample(whole + 1) * part);
            self.at += self.step;
        }
        self.at -= input.len() as f64;
        if let Some(last) = input.last() {
            self.last = *last;
        }
    }

    /// How much of the input gives `count` samples, at least.
    pub fn needed(&self, count: usize) -> usize {
        (count as f64 * self.step + self.at).ceil() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_stays_the_same_whatever_the_blocks() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000)] {
            let tone =
                |i: usize, rate: u32| (i as f32 / rate as f32 * 440. * std::f32::consts::TAU).sin();
            let input: Vec<f32> = (0..from as usize).map(|i| tone(i, from)).collect();
            let (mut resampler, mut out) = (Resampler::new(from, to), Vec::new());
            for block in input.chunks(441) {
                resampler.push(block, &mut out);
            }
            assert!(out.len().abs_diff(to as usize) <= 3, "{}", out.len());
            for (i, sample) in out.iter().enumerate().skip(10) {
                assert!((sample - tone(i, to)).abs() < 0.03, "{from} {to} {i}");
            }
        }
    }

    #[test]
    fn what_is_needed_is_enough() {
        let mut resampler = Resampler::new(48_000, 44_100);
        for _ in 0..50 {
            let mut out = Vec::new();
            let input = vec![0.5; resampler.needed(441)];
            resampler.push(&input, &mut out);
            assert!(out.len() >= 441, "{}", out.len());
        }
    }
}
