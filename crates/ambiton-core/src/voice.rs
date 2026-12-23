//! A playing instance of a patch. New generators are added to [`Generator`];
//! enum dispatch keeps every voice inline and heap-free.

use crate::generators::footstep::Footstep;
use crate::generators::impact::{Impact, Material};
use crate::generators::laser::Laser;
use crate::generators::stone::{Kind, Stone};
use crate::generators::ui::Ui;
use crate::generators::whoosh::Whoosh;
use crate::patch::{Category, Patch};

#[allow(clippy::large_enum_variant)] // Boxing would allocate on the audio thread.
enum Generator {
    Silent,
    Footstep(Footstep),
    Impact(Impact),
    Stone(Stone),
    Whoosh(Whoosh),
    Ui(Ui),
    Laser(Laser),
}

pub struct Voice(Generator);

impl Voice {
    pub const fn silent() -> Self {
        Self(Generator::Silent)
    }

    /// Real-time safe: bounded work, no allocation.
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        Self(match patch.category {
            // Same order as `Category::variants`.
            Category::Impacts => match patch.variant {
                0 => Generator::Footstep(Footstep::new(patch, sample_rate)),
                1 => Generator::Impact(Impact::new(&Material::WOOD, patch, sample_rate)),
                2 => Generator::Impact(Impact::new(&Material::METAL, patch, sample_rate)),
                3 => Generator::Stone(Stone::new(&Kind::FLINT, patch, sample_rate)),
                4 => Generator::Impact(Impact::new(&Material::GLASS, patch, sample_rate)),
                _ => Generator::Stone(Stone::new(&Kind::RUBBLE, patch, sample_rate)),
            },
            Category::Whooshes => Generator::Whoosh(Whoosh::new(patch, sample_rate)),
            Category::Ui => Generator::Ui(Ui::new(patch, sample_rate)),
            Category::SciFi => Generator::Laser(Laser::new(patch, sample_rate)),
            Category::Ambience | Category::Engines => Generator::Silent,
        })
    }

    pub fn is_finished(&self) -> bool {
        match &self.0 {
            Generator::Silent => true,
            Generator::Footstep(g) => g.is_finished(),
            Generator::Impact(g) => g.is_finished(),
            Generator::Stone(g) => g.is_finished(),
            Generator::Whoosh(g) => g.is_finished(),
            Generator::Ui(g) => g.is_finished(),
            Generator::Laser(g) => g.is_finished(),
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        match &mut self.0 {
            Generator::Silent => [0.0; 2],
            Generator::Footstep(g) => g.next_frame(),
            Generator::Impact(g) => g.next_frame(),
            Generator::Stone(g) => g.next_frame(),
            Generator::Whoosh(g) => g.next_frame(),
            Generator::Ui(g) => g.next_frame(),
            Generator::Laser(g) => g.next_frame(),
        }
    }
}
