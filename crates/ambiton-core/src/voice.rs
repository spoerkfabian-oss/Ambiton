//! A playing instance of a patch. New generators are added to [`Generator`];
//! enum dispatch keeps every voice inline and heap-free.

use crate::dsp::{flush, lerp};
use crate::generators::ambience::Ambience;
use crate::generators::engine_designs::Design;
use crate::generators::footstep::Footstep;
use crate::generators::impact::{Impact, Material};
use crate::generators::laser::Laser;
use crate::generators::motor::Motor;
use crate::generators::rumble::Rumble;
use crate::generators::stone::{Kind, Stone};
use crate::generators::ui::Ui;
use crate::generators::whoosh::Whoosh;
use crate::patch::{Category, PARAM_COUNT, Param, Patch};

#[allow(clippy::large_enum_variant)] // Boxing would allocate on the audio thread.
enum Generator {
    Silent,
    Footstep(Footstep),
    Impact(Impact),
    Stone(Stone),
    Whoosh(Whoosh),
    Ui(Ui),
    Laser(Laser),
    Ambience(Ambience),
    Motor(Motor),
    Rumble(Rumble),
}

/// Samples between two looks at the sliders of a sustained sound.
const TUNE_INTERVAL: u32 = 32;
const TUNE_SMOOTH_SECONDS: f32 = 0.04;
const FADE_IN_SECONDS: f32 = 0.03;

/// Lets a sustained sound follow the sliders without steps.
struct Live {
    /// The slider values in use, on their way to `target`.
    patch: Patch,
    target: Patch,
    coef: f32,
    countdown: u32,
    fade_in: f32,
    fade_in_step: f32,
}

pub struct Voice {
    generator: Generator,
    /// Only for sustained sounds.
    live: Option<Live>,
}

impl Voice {
    pub const fn silent() -> Self {
        Self {
            generator: Generator::Silent,
            live: None,
        }
    }

    /// Real-time safe: bounded work, no allocation.
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let generator = match patch.category {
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
            Category::Ambience => Generator::Ambience(Ambience::new(patch, sample_rate)),
            Category::Engines => match patch.variant {
                0 => Generator::Motor(Motor::new(&Design::CAR, patch, sample_rate)),
                1 => Generator::Motor(Motor::new(&Design::V8, patch, sample_rate)),
                2 => Generator::Motor(Motor::new(&Design::TRUCK, patch, sample_rate)),
                3 => Generator::Motor(Motor::new(&Design::MOTORBIKE, patch, sample_rate)),
                4 => Generator::Motor(Motor::new(&Design::SUPERBIKE, patch, sample_rate)),
                _ => Generator::Rumble(Rumble::new(patch, sample_rate)),
            },
        };
        let live = patch.category.is_sustained().then(|| Live {
            patch: *patch,
            target: *patch,
            coef: 1.0 - (-(TUNE_INTERVAL as f32) / (TUNE_SMOOTH_SECONDS * sample_rate)).exp(),
            countdown: TUNE_INTERVAL,
            fade_in: 0.0,
            fade_in_step: 1.0 / (FADE_IN_SECONDS * sample_rate),
        });
        Self { generator, live }
    }

    pub fn is_sustained(&self) -> bool {
        self.live.is_some()
    }

    /// Moves a sustained sound towards new slider values. One-shots ignore it.
    pub fn tune(&mut self, params: [f32; PARAM_COUNT]) {
        if let Some(live) = &mut self.live {
            live.target.params = params;
        }
    }

    /// Call before the first frame if the sound will be cut into a loop of
    /// `samples`. Sounds with a rhythm or gusts adjust them so that they fit.
    pub fn fit_loop(&mut self, samples: usize) {
        match &mut self.generator {
            Generator::Motor(g) => g.fit_loop(samples),
            Generator::Ambience(g) => g.fit_loop(samples),
            _ => {}
        }
    }

    pub fn is_finished(&self) -> bool {
        match &self.generator {
            Generator::Silent => true,
            Generator::Ambience(_) | Generator::Motor(_) | Generator::Rumble(_) => false,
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
        let gain = match &mut self.live {
            Some(live) => {
                live.countdown -= 1;
                if live.countdown == 0 {
                    live.countdown = TUNE_INTERVAL;
                    for param in Param::ALL {
                        let (now, goal) = (live.patch.get(param), live.target.get(param));
                        live.patch.set(param, flush(lerp(now, goal, live.coef)));
                    }
                    match &mut self.generator {
                        Generator::Ambience(g) => g.tune(&live.patch),
                        Generator::Motor(g) => g.tune(&live.patch),
                        Generator::Rumble(g) => g.tune(&live.patch),
                        _ => {}
                    }
                }
                live.fade_in = (live.fade_in + live.fade_in_step).min(1.0);
                live.fade_in
            }
            None => 1.0,
        };
        let frame = match &mut self.generator {
            Generator::Silent => [0.0; 2],
            Generator::Footstep(g) => g.next_frame(),
            Generator::Impact(g) => g.next_frame(),
            Generator::Stone(g) => g.next_frame(),
            Generator::Whoosh(g) => g.next_frame(),
            Generator::Ui(g) => g.next_frame(),
            Generator::Laser(g) => g.next_frame(),
            Generator::Ambience(g) => g.next_frame(),
            Generator::Motor(g) => g.next_frame(),
            Generator::Rumble(g) => g.next_frame(),
        };
        frame.map(|v| v * gain)
    }
}
