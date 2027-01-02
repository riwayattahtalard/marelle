//! When the microphone is let through.

/// How sure RNNoise is that this is a voice.
const SURE: f32 = 0.6;
/// Once it speaks, less is enough.
const STILL: f32 = 0.3;
/// 300 ms, so the end of a sentence isn't cut.
const TAIL: u32 = 15;
/// What a microphone hears of the speakers stays under this.
const CLOSE: f32 = 0.09;

#[derive(Default)]
pub struct Gate {
    left: u32,
}

pub struct Heard {
    pub voice: f32,
    pub loudness: f32,
    /// The others are talking, out of speakers.
    pub echo: bool,
}

impl Gate {
    pub fn open(&mut self, heard: &Heard) -> bool {
        let enough = if self.left > 0 { STILL } else { SURE };
        let voice = heard.voice >= enough && heard.loudness > 0.002;
        if voice && (!heard.echo || heard.loudness > CLOSE) {
            self.left = TAIL;
        } else if heard.echo {
            // no tail: it would be the others' voices
            self.left = 0;
        } else {
            self.left = self.left.saturating_sub(1);
        }
        self.left > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(voice: f32, loudness: f32, echo: bool) -> Heard {
        Heard {
            voice,
            loudness,
            echo,
        }
    }

    #[test]
    fn a_voice_opens_it_and_a_short_silence_does_not_close_it() {
        let mut gate = Gate::default();
        assert!(!gate.open(&heard(0.4, 0.05, false)));
        assert!(gate.open(&heard(0.9, 0.05, false)));
        for _ in 0..TAIL - 1 {
            assert!(gate.open(&heard(0., 0., false)));
        }
        assert!(!gate.open(&heard(0., 0., false)));
    }

    #[test]
    fn speakers_do_not_open_it() {
        let mut gate = Gate::default();
        assert!(!gate.open(&heard(0.9, 0.05, true)));
        // the player talks over them
        assert!(gate.open(&heard(0.9, 0.2, true)));
        assert!(!gate.open(&heard(0.1, 0.05, true)));
    }
}
