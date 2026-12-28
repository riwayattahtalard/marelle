//! The last seconds of compressed video. A picture only makes sense from a
//! whole one (a "key"), so what is too old goes by whole groups.

use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    pub data: Arc<[u8]>,
    /// When it shows, in microseconds since the recording started.
    pub at: i64,
    /// When it is read (pictures may be read out of order).
    pub read_at: i64,
    pub key: bool,
}

pub struct Ring {
    packets: VecDeque<Packet>,
    span: i64,
    bytes: usize,
    most: usize,
}

impl Ring {
    /// `span` in microseconds, `most` in bytes.
    pub fn new(span: i64, most: usize) -> Self {
        Ring {
            packets: VecDeque::new(),
            span,
            bytes: 0,
            most,
        }
    }

    pub fn push(&mut self, packet: Packet) {
        if self.packets.is_empty() && !packet.key {
            return;
        }
        self.bytes += packet.data.len();
        self.packets.push_back(packet);
        // the oldest group goes once the next one covers the whole time
        while let Some(next) = self.packets.iter().skip(1).position(|p| p.key) {
            let next = next + 1;
            let newest = self.packets.back().map_or(0, |p| p.at);
            if self.packets[next].at > newest - self.span && self.bytes <= self.most {
                break;
            }
            for gone in self.packets.drain(..next) {
                self.bytes -= gone.data.len();
            }
        }
    }

    pub fn clear(&mut self) {
        self.packets.clear();
        self.bytes = 0;
    }

    /// The last `span`, from a whole picture.
    pub fn clip(&self) -> Vec<Packet> {
        let Some(newest) = self.packets.back().map(|p| p.at) else {
            return Vec::new();
        };
        let start = self
            .packets
            .iter()
            .rposition(|p| p.key && p.at <= newest - self.span)
            .unwrap_or(0);
        self.packets.iter().skip(start).cloned().collect()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: i64 = 1_000_000;

    /// Ten pictures a second, a whole one every two.
    fn filled(seconds: i64, ring: &mut Ring) {
        for n in 0..seconds * 10 {
            ring.push(Packet {
                data: vec![0; 100].into(),
                at: n * SECOND / 10,
                read_at: n * SECOND / 10,
                key: n % 20 == 0,
            });
        }
    }

    #[test]
    fn only_the_last_seconds_stay_and_they_start_on_a_whole_picture() {
        let mut ring = Ring::new(5 * SECOND, usize::MAX);
        filled(60, &mut ring);
        let clip = ring.clip();
        assert!(clip[0].key);
        let length = clip.last().unwrap().at - clip[0].at;
        assert!((5 * SECOND..=7 * SECOND).contains(&length), "{length}");
        assert_eq!(ring.bytes(), ring.packets.len() * 100);
        assert!(ring.packets.len() <= 80);
    }

    #[test]
    fn a_short_recording_is_kept_whole() {
        let mut ring = Ring::new(30 * SECOND, usize::MAX);
        assert!(ring.clip().is_empty());
        filled(3, &mut ring);
        assert_eq!(ring.clip().len(), 30);
        ring.clear();
        assert_eq!((ring.clip().len(), ring.bytes()), (0, 0));
    }

    #[test]
    fn memory_has_a_limit() {
        let mut ring = Ring::new(600 * SECOND, 5_000);
        filled(60, &mut ring);
        assert!(ring.bytes() <= 5_000 + 2_000, "{}", ring.bytes());
        assert!(ring.clip()[0].key);
    }

    #[test]
    fn nothing_is_kept_before_the_first_whole_picture() {
        let mut ring = Ring::new(SECOND, usize::MAX);
        ring.push(Packet {
            data: vec![1].into(),
            at: 0,
            read_at: 0,
            key: false,
        });
        assert!(ring.clip().is_empty());
    }
}
