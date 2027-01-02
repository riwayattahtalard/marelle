//! Dev-OS fork: what is left in the batteries of the controllers, as the
//! sampler last read it. A wired one, or one that doesn't say, isn't there.

use std::sync::Mutex;
use std::time::Duration;

/// A battery changes slowly.
pub(crate) const PERIOD: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadCharge {
    pub percent: u8,
    pub charging: bool,
}

static PADS: Mutex<Vec<PadCharge>> = Mutex::new(Vec::new());

pub(crate) fn set(pads: Vec<PadCharge>) {
    *PADS.lock().unwrap_or_else(|e| e.into_inner()) = pads;
}

/// The controller that needs a cable first.
pub fn lowest() -> Option<PadCharge> {
    first_to_plug(&PADS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn first_to_plug(pads: &[PadCharge]) -> Option<PadCharge> {
    pads.iter()
        .min_by_key(|pad| (pad.charging, pad.percent))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_that_needs_a_cable_comes_first() {
        let pad = |percent, charging| PadCharge { percent, charging };
        assert_eq!(first_to_plug(&[]), None);
        assert_eq!(
            first_to_plug(&[pad(5, true), pad(60, false), pad(40, false)]),
            Some(pad(40, false))
        );
        assert_eq!(first_to_plug(&[pad(5, true)]), Some(pad(5, true)));
    }
}
