//! Wind over an open field: wide bands of noise that swell and brighten with
//! the gusts, and a rustle of leaves and sand.

use super::parts::{CONTROL, Clock, Macros, Noise, Ramp, Wander, loudness};
use crate::dsp::{Rng, Svf, decay_coef, flush, lerp, octaves};
use crate::patch::Patch;
use crate::strike::limit;

pub struct Wind {
    sample_rate: f32,
    countdown: u32,
    macros: Macros,
    noise: Noise,
    /// Slow, middle and quick part of the gusts.
    gusts: [Wander; 3],
    /// Moves the colour of the two upper bands apart from the gusts.
    colours: [Wander; 2],
    low: [Svf; 2],
    body: [Svf; 2],
    air: [Svf; 2],
    /// Takes the hiss off the noise bands.
    soften: [Svf; 2],
    levels: [Ramp; 3],
    /// Single leaves and grains of sand.
    rustle: Clock,
    rustle_rng: Rng,
    rustle_rate: f32,
    rustle_level: f32,
    rustle_fade: f32,
    rustle_band: [Svf; 2],
}

impl Wind {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let mut seeds = Rng::new(patch.seed);
        let mut seed = || seeds.next_u64();
        let filter = Svf::new(400.0, 0.7, sample_rate);
        let pair = || [filter.clone(), filter.clone()];
        Self {
            sample_rate,
            countdown: 0,
            macros: Macros::new(patch),
            noise: Noise::new(seed(), sample_rate),
            gusts: [0.13, 0.31, 0.8].map(|hz| Wander::new(seed(), hz)),
            colours: [0.19, 0.37].map(|hz| Wander::new(seed(), hz)),
            low: pair(),
            body: pair(),
            air: pair(),
            soften: pair(),
            levels: [Ramp::default(); 3],
            rustle: Clock::new(seed()),
            rustle_rng: Rng::new(seed()),
            rustle_rate: 0.0,
            rustle_level: 0.0,
            rustle_fade: decay_coef(0.02, sample_rate),
            rustle_band: pair(),
        }
    }

    pub fn tune(&mut self, patch: &Patch) {
        self.macros = Macros::new(patch);
    }

    fn update(&mut self) {
        let m = self.macros;
        let seconds = CONTROL as f32 / self.sample_rate;
        let pace = octaves(m.motion, 2.0);
        let [slow, mid, quick] = &mut self.gusts;
        let gust = 0.6 * slow.advance(seconds, pace)
            + 0.3 * mid.advance(seconds, pace)
            + 0.15 * quick.advance(seconds, pace);
        let [a, b] = &mut self.colours;
        let colour = [a.advance(seconds, pace), b.advance(seconds, pace)];
        // Speed of the air, around 1.
        let speed = octaves(0.5 + gust * lerp(0.15, 0.68, m.motion), 2.4);
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -1.2) * lerp(0.75, 1.3, m.intensity);
        let sr = self.sample_rate;
        for f in &mut self.low {
            f.set(170.0 * tone * speed.sqrt(), 0.7, sr);
        }
        for f in &mut self.body {
            f.set(430.0 * tone * speed * (1.0 + 0.25 * colour[0]), 0.6, sr);
        }
        for f in &mut self.air {
            f.set(1_500.0 * tone * speed * (1.0 + 0.3 * colour[1]), 0.55, sr);
        }
        for f in &mut self.soften {
            f.set(1_900.0 * tone * speed, 0.6, sr);
        }
        for f in &mut self.rustle_band {
            f.set(4_200.0 * octaves(m.pitch, 1.0), 0.9, sr);
        }
        let loud = 0.45 * loudness(m.intensity) / tone.sqrt();
        let [low, body, air] = &mut self.levels;
        low.aim(1.5 * loud * lerp(0.4, 1.8, m.size) * speed);
        body.aim(0.85 * loud * speed.powf(1.4));
        air.aim(0.3 * loud * lerp(0.5, 1.6, m.intensity) * speed * speed);
        self.rustle_rate = lerp(60.0, 500.0, m.grit) * speed * speed;
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        self.rustle_level = flush(self.rustle_level * self.rustle_fade);
        if self.rustle.tick(self.rustle_rate / self.sample_rate) {
            let size = self.rustle_rng.unipolar();
            self.rustle_level = (self.rustle_level + size * size).min(1.5);
        }
        let grit = self.macros.grit;
        let rustle = 0.45 * self.rustle_level * grit * grit * loudness(self.macros.intensity);
        let levels = [0, 1, 2].map(|i| self.levels[i].next_value());
        let noise = self.noise.stereo();
        let mut out = [0.0; 2];
        for (c, out) in out.iter_mut().enumerate() {
            let x = noise[c];
            let wind = self.low[c].process(x).low * levels[0]
                + self.body[c].process(x).band * levels[1]
                + self.air[c].process(x).band * levels[2];
            let v = self.soften[c].process(wind).low + self.rustle_band[c].process(x).band * rustle;
            *out = limit(v);
        }
        out
    }
}
