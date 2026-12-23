//! A deep rumble that lasts until it is stopped: an earthquake, a far-off
//! thunderstorm or a very large machine.
//!
//! Low noise alone is a dull hiss. What makes it rumble are slow swells, heavy
//! lumps that roll past at random, and a room of rock that resonates. A little
//! saturation adds overtones, so that small speakers have something to play.

use crate::dsp::{Drift, Rng, Svf, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::limit;

/// Samples between updates of the filters and levels.
const CONTROL: u32 = 16;
/// Resonances of the ground, next to the main tone.
const GROUND: [(f32, f32); 3] = [(0.62, 1.0), (1.0, 0.9), (1.71, 0.6)];
const GROUND_HZ: f32 = 62.0;
/// Below this, speakers only waste power.
const LOWEST_HZ: f32 = 28.0;
/// Brings the default sound to the loudness that all sustained sounds share.
/// Applied last, so that it does not change the saturation.
const LEVEL: f32 = 0.43;
const LUMP_RISE_SECONDS: f32 = 0.03;
const LUMP_FALL_SECONDS: f32 = 0.22;

pub struct Rumble {
    sample_rate: f32,
    rng: Rng,
    countdown: u32,
    drift: Drift,
    ground: [[Svf; GROUND.len()]; 2],
    rubble: [Svf; 2],
    /// Air and distance swallow everything high.
    distance: [Svf; 2],
    lowest: [Svf; 2],
    /// Something heavy rolling past: a target that decays, and its smoothed level.
    lump: f32,
    lump_level: f32,
    lump_chance: f32,
    lump_rise: f32,
    lump_fall: f32,
    /// Brings filtered noise back to a spread of about 1.
    ground_gain: f32,
    rubble_gain: f32,
    drive: f32,
    noise_rate: f32,
    gain: f32,
    gain_step: f32,
    tone: f32,
    motion: f32,
    grit: f32,
    intensity: f32,
}

impl Rumble {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let mut rng = Rng::new(patch.seed);
        let drift = Drift::new([0.13, 0.37, 0.9, 2.3], &mut rng, sample_rate);
        let any = Svf::new(100.0, 1.0, sample_rate);
        let lowest = Svf::new(LOWEST_HZ, 0.7, sample_rate);
        let mut rumble = Self {
            sample_rate,
            rng,
            countdown: 0,
            drift,
            ground: std::array::from_fn(|_| std::array::from_fn(|_| any.clone())),
            rubble: [any.clone(), any.clone()],
            distance: [any.clone(), any],
            lowest: [lowest.clone(), lowest],
            lump: 0.0,
            lump_level: 0.0,
            lump_chance: 0.0,
            lump_rise: 1.0 - (-1.0 / (LUMP_RISE_SECONDS * sample_rate)).exp(),
            lump_fall: (-1.0 / (LUMP_FALL_SECONDS * sample_rate)).exp(),
            ground_gain: 0.0,
            rubble_gain: 0.0,
            drive: 1.0,
            noise_rate: (sample_rate / 48_000.0).sqrt(),
            gain: 0.0,
            gain_step: 0.0,
            tone: 1.0,
            motion: 0.0,
            grit: 0.0,
            intensity: 0.0,
        };
        rumble.tune(patch);
        rumble
    }

    /// Takes over new slider values. They arrive smoothed.
    pub fn tune(&mut self, patch: &Patch) {
        self.tone = octaves(patch.get(Param::Pitch), 1.8) * octaves(patch.get(Param::Size), -1.0);
        self.motion = patch.get(Param::Decay);
        self.grit = patch.get(Param::Grit);
        self.intensity = patch.get(Param::Intensity);
    }

    fn update(&mut self) {
        let sr = self.sample_rate;
        let swell = self.drift.advance(CONTROL, octaves(self.motion, 2.0));
        let hz = GROUND_HZ * self.tone * (1.0 + 0.25 * self.motion * swell);
        for channel in &mut self.ground {
            for (filter, (ratio, _)) in channel.iter_mut().zip(GROUND) {
                filter.set(hz * ratio, 1.8, sr);
            }
        }
        for filter in &mut self.rubble {
            filter.set(hz * lerp(5.0, 9.0, self.intensity), 0.7, sr);
        }
        for filter in &mut self.distance {
            let open = lerp(5.0, 14.0, self.intensity) * lerp(0.7, 1.8, self.grit);
            filter.set(hz * open, 0.6, sr);
        }
        self.ground_gain = (sr / hz).sqrt();
        self.rubble_gain = lerp(0.6, 6.0, self.grit * self.grit) * self.noise_rate;
        self.lump_chance = lerp(1.5, 7.0, self.motion) / sr;
        self.drive = lerp(0.8, 2.2, self.intensity);
        let level = (1.0 + lerp(0.1, 0.9, self.motion) * swell).max(0.1);
        self.gain_step = (level - self.gain) / CONTROL as f32;
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        self.gain += self.gain_step;

        // Always drawn, so another chance never reshuffles the noise.
        let (chance, weight) = (self.rng.unipolar(), self.rng.unipolar());
        if chance < self.lump_chance {
            self.lump = self.lump.max(lerp(0.4, 1.0, weight));
        }
        self.lump_level = flush(self.lump_level + self.lump_rise * (self.lump - self.lump_level));
        self.lump = flush(self.lump * self.lump_fall);
        let lumps = 0.45 + lerp(0.4, 1.6, self.motion) * self.lump_level;

        // Mostly shared noise, so that the channels survive a mono mixdown.
        let shared = 0.85 * self.rng.bipolar();
        let mut out = [0.0; 2];
        for (i, out) in out.iter_mut().enumerate() {
            let white = shared + 0.5 * self.rng.bipolar();
            let mut ground = 0.0;
            for (filter, (_, level)) in self.ground[i].iter_mut().zip(GROUND) {
                ground += filter.process(white).band * level;
            }
            let ground = 0.16 * ground * self.ground_gain * lumps;
            // Loose stones grind where the ground moves most.
            let rubble =
                self.rubble[i].process(white).band * self.rubble_gain * ground.abs().min(2.0);
            let near = self.lowest[i].process(ground + rubble).high;
            let mix = self.distance[i].process(near).low * self.gain;
            let bent = (mix * self.drive).tanh();
            *out = LEVEL * limit(bent * lerp(0.45, 0.85, self.intensity));
        }
        out
    }
}
