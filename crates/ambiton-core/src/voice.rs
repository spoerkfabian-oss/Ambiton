//! A playing instance of a patch. New generators are added to [`Generator`];
//! enum dispatch keeps every voice inline and heap-free.

use crate::generators::impact::Impact;
use crate::patch::{Category, Patch};

#[allow(clippy::large_enum_variant)] // Boxing would allocate on the audio thread.
enum Generator {
    Silent,
    Impact(Impact),
}

pub struct Voice(Generator);

impl Voice {
    pub const fn silent() -> Self {
        Self(Generator::Silent)
    }

    /// Real-time safe: bounded work, no allocation.
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        Self(match patch.category {
            Category::Impacts => Generator::Impact(Impact::new(patch, sample_rate)),
            _ => Generator::Silent,
        })
    }

    pub fn is_finished(&self) -> bool {
        match &self.0 {
            Generator::Silent => true,
            Generator::Impact(g) => g.is_finished(),
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        match &mut self.0 {
            Generator::Silent => [0.0; 2],
            Generator::Impact(g) => g.next_frame(),
        }
    }
}
