//! What the ambiences are made of: noise, slow random movement, random events
//! and the short sounds those events start.

use crate::dsp::{Rng, Svf, decay_coef, flush, lerp, pan_gains};
use crate::patch::{Param, Patch};
use std::f32::consts::TAU;

/// Samples between updates of filters and levels.
pub const CONTROL: u32 = 16;

/// The sliders under the names used here.
#[derive(Clone, Copy)]
pub struct Macros {
    pub pitch: f32,
    pub size: f32,
    pub motion: f32,
    pub grit: f32,
    pub intensity: f32,
}

impl Macros {
    pub fn new(patch: &Patch) -> Self {
        Self {
            pitch: patch.get(Param::Pitch),
            size: patch.get(Param::Size),
            motion: patch.get(Param::Decay),
            grit: patch.get(Param::Grit),
            intensity: patch.get(Param::Intensity),
        }
    }
}

/// How loud the Intensity slider makes a sound, 9 dB from end to end.
pub fn loudness(intensity: f32) -> f32 {
    lerp(0.46, 1.3, intensity)
}

/// White noise whose level per hertz is the same at every sample rate.
pub struct Noise {
    rng: Rng,
    scale: f32,
}

impl Noise {
    pub fn new(seed: u64, sample_rate: f32) -> Self {
        Self {
            rng: Rng::new(seed),
            scale: (sample_rate / 48_000.0).sqrt(),
        }
    }

    #[inline]
    pub fn mono(&mut self) -> f32 {
        self.rng.bipolar() * self.scale
    }

    /// Mostly shared, so that the channels survive a mono mixdown.
    #[inline]
    pub fn stereo(&mut self) -> [f32; 2] {
        let shared = 0.85 * self.mono();
        [shared + 0.5 * self.mono(), shared + 0.5 * self.mono()]
    }
}

/// A smooth random curve between about -1 and 1 that never repeats. It starts
/// at 0 and passes through a new random point `hz` times a second.
pub struct Wander {
    rng: Rng,
    points: [f32; 4],
    phase: f32,
    hz: f32,
}

impl Wander {
    pub fn new(seed: u64, hz: f32) -> Self {
        let mut rng = Rng::new(seed);
        // At rest at first: a sound opens calmly and then builds.
        let points = [0.0, 0.0, rng.bipolar(), rng.bipolar()];
        Self {
            points,
            phase: 0.0,
            rng,
            hz,
        }
    }

    /// Moves on by `seconds`, at `speed` times the usual pace.
    #[inline]
    pub fn advance(&mut self, seconds: f32, speed: f32) -> f32 {
        self.phase += (self.hz * speed * seconds).min(0.5);
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            let [_, b, c, d] = self.points;
            self.points = [b, c, d, self.rng.bipolar()];
        }
        // Catmull-Rom: no corners at the points.
        let [a, b, c, d] = self.points;
        let t = self.phase;
        let first = c - a;
        let second = 2.0 * a - 5.0 * b + 4.0 * c - d;
        let third = 3.0 * (b - c) + d - a;
        b + 0.5 * t * (first + t * (second + t * third))
    }
}

/// Random moments, on average `rate` times a second. A new rate only stretches
/// the waiting time, so a slider does not reshuffle what follows.
pub struct Clock {
    rng: Rng,
    left: f32,
}

impl Clock {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        Self {
            left: rng.unipolar(),
            rng,
        }
    }

    /// Whether the moment has come. `expected` is rate times elapsed seconds.
    #[inline]
    pub fn tick(&mut self, expected: f32) -> bool {
        self.left -= expected;
        if self.left > 0.0 {
            return false;
        }
        self.left = -(1.0 - self.rng.unipolar()).max(1.0e-6).ln();
        true
    }
}

/// A value that moves in a straight line to its next target within [`CONTROL`]
/// samples, so that gains never step.
#[derive(Clone, Copy, Default)]
pub struct Ramp {
    value: f32,
    step: f32,
}

impl Ramp {
    pub fn aim(&mut self, target: f32) {
        self.step = (target - self.value) / CONTROL as f32;
    }

    #[inline]
    pub fn next_value(&mut self) -> f32 {
        self.value = flush(self.value + self.step);
        self.value
    }
}

/// One short sound: a drop, a crackle, a sizzle.
#[derive(Clone, Copy)]
pub struct Grain {
    /// Seconds until it starts.
    pub wait: f32,
    /// Seconds in which it swells to full level. Never zero, to avoid clicks.
    pub attack: f32,
    /// Seconds in which it then fades by 60 dB.
    pub decay: f32,
    pub hz: f32,
    /// Resonance of the noise band. Unused by tones.
    pub q: f32,
    pub gain: f32,
    pub pan: f32,
    /// A tone instead of a band of noise, as a bubble in water makes.
    pub tone: bool,
    /// How far a tone rises in pitch while it fades, as a fraction of `hz`.
    pub rise: f32,
}

#[derive(Clone)]
struct Playing {
    wait: u32,
    ramp: f32,
    ramp_step: f32,
    level: f32,
    fade: f32,
    filter: Svf,
    phase: f32,
    step: f32,
    glide: f32,
    tone: bool,
    gains: [f32; 2],
}

/// A fixed number of grains. When all are busy, new ones are left out.
pub struct Grains<const N: usize> {
    slots: [Playing; N],
    sample_rate: f32,
}

impl<const N: usize> Grains<N> {
    pub fn new(sample_rate: f32) -> Self {
        let idle = Playing {
            wait: 0,
            ramp: 0.0,
            ramp_step: 0.0,
            level: 0.0,
            fade: 0.0,
            filter: Svf::new(1_000.0, 1.0, sample_rate),
            phase: 0.0,
            step: 0.0,
            glide: 0.0,
            tone: false,
            gains: [0.0; 2],
        };
        Self {
            slots: std::array::from_fn(|_| idle.clone()),
            sample_rate,
        }
    }

    pub fn start(&mut self, grain: Grain) {
        let sr = self.sample_rate;
        let Some(slot) = self.slots.iter_mut().find(|s| s.level <= 0.0) else {
            return;
        };
        let hz = grain.hz.min(sr * 0.4);
        let decay = grain.decay.max(0.001);
        let [left, right] = pan_gains(grain.pan);
        *slot = Playing {
            wait: (grain.wait * sr) as u32,
            ramp: 0.0,
            ramp_step: 1.0 / (grain.attack * sr).max(8.0),
            level: 1.0,
            fade: decay_coef(decay, sr),
            filter: Svf::new(hz, grain.q, sr),
            phase: 0.0,
            step: hz / sr,
            glide: grain.rise * hz / (sr * decay * sr),
            tone: grain.tone,
            gains: [left * grain.gain, right * grain.gain],
        };
    }

    /// The sum of all grains. `noise` excites the ones that are not tones.
    #[inline]
    pub fn next_frame(&mut self, noise: f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        for s in &mut self.slots {
            if s.level <= 0.0 {
                continue;
            }
            if s.wait > 0 {
                s.wait -= 1;
                continue;
            }
            let rise = s.ramp * s.ramp * (3.0 - 2.0 * s.ramp);
            let source = if s.tone {
                let sine = (TAU * s.phase).sin();
                s.phase = (s.phase + s.step).fract();
                s.step = (s.step + s.glide).min(0.4);
                sine
            } else {
                s.filter.process(noise).band
            };
            let v = source * rise * s.level;
            out[0] += v * s.gains[0];
            out[1] += v * s.gains[1];
            if s.ramp < 1.0 {
                s.ramp = (s.ramp + s.ramp_step).min(1.0);
            } else {
                s.level *= s.fade;
                if s.level < 0.001 {
                    s.level = 0.0;
                }
            }
        }
        out
    }
}
