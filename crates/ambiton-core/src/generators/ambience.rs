//! Surroundings that sound until they are stopped, one module per variant.

mod cave;
mod fire;
mod howl;
mod parts;
mod rain;
mod wind;

use crate::patch::Patch;
use cave::Cave;
use fire::Fire;
use howl::Howl;
use rain::Rain;
use wind::Wind;

#[allow(clippy::large_enum_variant)] // Boxing would allocate on the audio thread.
pub enum Ambience {
    Wind(Wind),
    Howl(Howl),
    Rain(Rain),
    Fire(Fire),
    Cave(Cave),
}

impl Ambience {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        // Same order as `Category::variants`.
        match patch.variant {
            0 => Self::Wind(Wind::new(patch, sample_rate)),
            1 => Self::Howl(Howl::new(patch, sample_rate)),
            2 => Self::Rain(Rain::new(patch, sample_rate)),
            3 => Self::Fire(Fire::new(patch, sample_rate)),
            _ => Self::Cave(Cave::new(patch, sample_rate)),
        }
    }

    /// Takes over new slider values. They arrive smoothed.
    pub fn tune(&mut self, patch: &Patch) {
        match self {
            Self::Wind(g) => g.tune(patch),
            Self::Howl(g) => g.tune(patch),
            Self::Rain(g) => g.tune(patch),
            Self::Fire(g) => g.tune(patch),
            Self::Cave(g) => g.tune(patch),
        }
    }

    /// See [`crate::voice::Voice::fit_loop`]. The curves of the others never repeat.
    pub fn fit_loop(&mut self, samples: usize) {
        if let Self::Wind(g) = self {
            g.fit_loop(samples);
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        match self {
            Self::Wind(g) => g.next_frame(),
            Self::Howl(g) => g.next_frame(),
            Self::Rain(g) => g.next_frame(),
            Self::Fire(g) => g.next_frame(),
            Self::Cave(g) => g.next_frame(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_stays_small() {
        assert!(size_of::<Ambience>() < 64 * 1_024);
    }
}
