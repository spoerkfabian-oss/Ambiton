//! Wind that blows until it is stopped.
//!
//! Wind is noise whose colour follows its speed: gusts are louder and brighter.
//! Edges and gaps in its way add a faint whistle.

use crate::dsp::{Drift, Rng, Svf, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::limit;

/// Samples between updates of the filters.
const CONTROL: u32 = 16;
const BANDS: usize = 3;
/// Brings the default sound to the loudness that all sustained sounds share.
const LEVEL: f32 = 0.12;

pub struct Wind {
    sample_rate: f32,
    rng: Rng,
    countdown: u32,
    gusts: Drift,
    filters: [[Svf; BANDS]; 2],
    levels: [f32; BANDS],
    gain: f32,
    gain_step: f32,
    noise_rate: f32,
    tone: f32,
    size: f32,
    motion: f32,
    grit: f32,
    intensity: f32,
}

impl Wind {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let mut rng = Rng::new(patch.seed);
        let gusts = Drift::new([0.05, 0.11, 0.23, 0.47], &mut rng, sample_rate);
        let filter = Svf::new(400.0, 1.0, sample_rate);
        let mut wind = Self {
            sample_rate,
            rng,
            countdown: 0,
            gusts,
            filters: std::array::from_fn(|_| std::array::from_fn(|_| filter.clone())),
            levels: [0.0; BANDS],
            gain: 0.0,
            gain_step: 0.0,
            noise_rate: (sample_rate / 48_000.0).sqrt(),
            tone: 1.0,
            size: 0.0,
            motion: 0.0,
            grit: 0.0,
            intensity: 0.0,
        };
        wind.tune(patch);
        wind
    }

    /// Takes over new slider values. They arrive smoothed.
    pub fn tune(&mut self, patch: &Patch) {
        self.tone = octaves(patch.get(Param::Pitch), 2.0) * octaves(patch.get(Param::Size), -1.4);
        self.size = patch.get(Param::Size);
        self.motion = patch.get(Param::Decay);
        self.grit = patch.get(Param::Grit);
        self.intensity = patch.get(Param::Intensity);
    }

    /// Puts whole gusts into a loop of `samples`. A piece of a slow one would make
    /// some loops a single lull and others a single storm.
    pub fn fit_loop(&mut self, samples: usize) {
        self.gusts.fit_loop(samples as f32 * self.pace());
    }

    /// How fast gusts follow each other.
    fn pace(&self) -> f32 {
        octaves(self.motion, 2.0)
    }

    fn update(&mut self) {
        let gust = self.gusts.advance(CONTROL, self.pace());
        // Speed of the air, around 1. It swells and calms down by the same factor,
        // so that a lull never runs into a hard floor.
        let speed = (lerp(0.15, 1.1, self.motion) * gust).exp();
        let hz = self.tone * lerp(0.7, 1.3, self.intensity) * speed;
        let bands = [
            (180.0 * hz, 0.7, 0.0),
            (520.0 * hz, 1.1, 1.0),
            (1_300.0 * hz, lerp(1.0, 14.0, self.grit), 2.0),
        ];
        for channel in &mut self.filters {
            for (filter, (hz, q, _)) in channel.iter_mut().zip(bands) {
                filter.set(hz, q, self.sample_rate);
            }
        }
        self.levels = [
            lerp(0.5, 1.6, self.size),
            1.0,
            lerp(0.12, 0.35, self.grit) * lerp(0.6, 1.4, self.intensity),
        ];
        let target = LEVEL * lerp(0.6, 1.7, self.intensity) * speed.powf(1.5) / self.tone.sqrt();
        self.gain_step = (target - self.gain) / CONTROL as f32;
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        self.gain = flush(self.gain + self.gain_step);
        // Mostly shared noise, so that the channels survive a mono mixdown.
        let shared = 0.85 * self.rng.bipolar();
        let mut out = [0.0; 2];
        for (channel, out) in self.filters.iter_mut().zip(&mut out) {
            let noise = (shared + 0.5 * self.rng.bipolar()) * self.noise_rate;
            for (filter, level) in channel.iter_mut().zip(self.levels) {
                *out += filter.process(noise).band * level;
            }
            *out = limit(*out * self.gain);
        }
        out
    }
}
