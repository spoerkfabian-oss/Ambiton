//! A cave: the deep tone of still air in a large space, and now and then a drop
//! of water that echoes. Grit lets water trickle somewhere.

use super::parts::{CONTROL, Clock, Grain, Grains, Macros, Noise, Ramp, Wander, loudness};
use crate::dsp::{Rng, Svf, flush, lerp, octaves};
use crate::patch::Patch;
use crate::strike::limit;

/// The reverb runs near this rate, so that its memory stays small.
const REVERB_RATE: f32 = 12_000.0;
const LINE: usize = 1_024;
/// Travel times between the walls, without common factors.
const LINE_SECONDS: [f32; 4] = [0.031, 0.043, 0.059, 0.073];

/// A feedback delay network that turns single drops into a wash of echoes.
struct Reverb {
    lines: [[f32; LINE]; 4],
    lengths: [usize; 4],
    feedback: [f32; 4],
    damped: [f32; 4],
    position: usize,
    /// Samples per reverb step, how many are collected, and their sum.
    every: u32,
    count: u32,
    sum: f32,
    last: [f32; 2],
    next: [f32; 2],
    rate: f32,
}

impl Reverb {
    fn new(sample_rate: f32) -> Self {
        let every = ((sample_rate / REVERB_RATE).round() as u32).max(1);
        let rate = sample_rate / every as f32;
        Self {
            lines: [[0.0; LINE]; 4],
            lengths: LINE_SECONDS.map(|s| ((s * rate) as usize).clamp(1, LINE - 1)),
            feedback: [0.0; 4],
            damped: [0.0; 4],
            position: 0,
            every,
            count: 0,
            sum: 0.0,
            last: [0.0; 2],
            next: [0.0; 2],
            rate,
        }
    }

    /// Time in which the echoes fade by 60 dB.
    fn set_seconds(&mut self, seconds: f32) {
        for (feedback, length) in self.feedback.iter_mut().zip(self.lengths) {
            *feedback = 10.0_f32.powf(-3.0 * length as f32 / (seconds * self.rate));
        }
    }

    fn step(&mut self, input: f32) {
        self.position = (self.position + 1) % LINE;
        let mut out = [0.0; 4];
        for (i, out) in out.iter_mut().enumerate() {
            let read = (self.position + LINE - self.lengths[i]) % LINE;
            // Walls swallow the highs first.
            self.damped[i] = flush(lerp(self.damped[i], self.lines[i][read], 0.55));
            *out = self.damped[i] * self.feedback[i];
        }
        let [a, b, c, d] = out;
        let mixed = [a + b + c + d, a - b + c - d, a + b - c - d, a - b - c + d];
        for (line, v) in self.lines.iter_mut().zip(mixed) {
            line[self.position] = flush(0.5 * v + input);
        }
        self.last = self.next;
        self.next = [a + 0.6 * c, b + 0.6 * d];
    }

    #[inline]
    fn process(&mut self, input: f32) -> [f32; 2] {
        self.sum += input;
        self.count += 1;
        if self.count >= self.every {
            self.step(self.sum / self.every as f32);
            (self.count, self.sum) = (0, 0.0);
        }
        let t = self.count as f32 / self.every as f32;
        [0, 1].map(|c| lerp(self.last[c], self.next[c], t))
    }
}

pub struct Cave {
    sample_rate: f32,
    countdown: u32,
    macros: Macros,
    noise: Noise,
    /// Slow changes of the air: depth, two hollows and a faint draught.
    air: [Wander; 4],
    deep: [Svf; 2],
    hollows: [[Svf; 2]; 2],
    draught: [Svf; 2],
    levels: [Ramp; 4],
    drop_clock: Clock,
    drops: Rng,
    drop_rate: f32,
    trickle_clock: Clock,
    trickles: Rng,
    trickle_rate: f32,
    grains: Grains<32>,
    reverb: Reverb,
}

impl Cave {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let mut seeds = Rng::new(patch.seed);
        let mut seed = || seeds.next_u64();
        let filter = Svf::new(200.0, 0.7, sample_rate);
        let pair = || [filter.clone(), filter.clone()];
        Self {
            sample_rate,
            countdown: 0,
            macros: Macros::new(patch),
            noise: Noise::new(seed(), sample_rate),
            air: [0.13, 0.21, 0.17, 0.29].map(|hz| Wander::new(seed(), hz)),
            deep: pair(),
            hollows: [pair(), pair()],
            draught: pair(),
            levels: [Ramp::default(); 4],
            drop_clock: Clock::new(seed()),
            drops: Rng::new(seed()),
            drop_rate: 0.0,
            trickle_clock: Clock::new(seed()),
            trickles: Rng::new(seed()),
            trickle_rate: 0.0,
            grains: Grains::new(sample_rate),
            reverb: Reverb::new(sample_rate),
        }
    }

    pub fn tune(&mut self, patch: &Patch) {
        self.macros = Macros::new(patch);
    }

    fn update(&mut self) {
        let m = self.macros;
        let sr = self.sample_rate;
        let seconds = CONTROL as f32 / sr;
        let pace = octaves(m.motion, 2.0);
        let [a, b, c, d] = &mut self.air;
        let drift = [a, b, c, d].map(|d| d.advance(seconds, pace));
        let depth = lerp(0.2, 0.7, m.motion);
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -1.2);
        for f in &mut self.deep {
            f.set(95.0 * tone * (1.0 + 0.25 * drift[0]), 0.7, sr);
        }
        let hollows = [(170.0, drift[1]), (290.0, drift[2])];
        for (pair, (hz, drift)) in self.hollows.iter_mut().zip(hollows) {
            for f in pair {
                f.set(hz * tone * (1.0 + 0.12 * drift), 1.4, sr);
            }
        }
        for f in &mut self.draught {
            f.set(900.0 * tone * (1.0 + 0.4 * drift[3]), 0.5, sr);
        }
        let loud = loudness(m.intensity) / tone.sqrt();
        let swell = |x: f32| 1.0 + depth * x;
        let [deep, first, second, draught] = &mut self.levels;
        deep.aim(1.15 * loud * lerp(0.6, 1.5, m.size) * swell(drift[0]));
        first.aim(0.29 * loud * swell(drift[1]));
        second.aim(0.17 * loud * swell(drift[2]));
        draught.aim(0.054 * loud * lerp(0.3, 2.0, m.motion) * m.intensity * swell(drift[3]));
        self.reverb.set_seconds(lerp(1.0, 4.5, m.size));
        self.drop_rate = lerp(0.2, 3.0, m.motion * m.motion);
        self.trickle_rate = 60.0 * m.grit * m.grit;
    }

    fn drop_one(&mut self) {
        let [pitch, weight, ring, pan, echo]: [f32; 5] =
            std::array::from_fn(|_| self.drops.unipolar());
        let m = self.macros;
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -0.8);
        let loud = loudness(m.intensity);
        let drop = Grain {
            wait: 0.0,
            attack: 0.004,
            decay: lerp(0.07, 0.2, ring) * octaves(m.size, 1.0),
            hz: 950.0 * tone * octaves(pitch, 1.8),
            q: 1.0,
            gain: 0.36 * loud * lerp(0.35, 1.0, weight),
            pan: 1.4 * pan - 0.7,
            tone: true,
            rise: 0.3,
        };
        self.grains.start(drop);
        // The nearest wall answers.
        self.grains.start(Grain {
            wait: lerp(0.12, 0.3, echo) * octaves(m.size, 1.6),
            gain: 0.3 * drop.gain,
            pan: -drop.pan,
            ..drop
        });
    }

    fn trickle(&mut self) {
        let [pitch, weight, ring, pan]: [f32; 4] =
            std::array::from_fn(|_| self.trickles.unipolar());
        let m = self.macros;
        self.grains.start(Grain {
            wait: 0.0,
            attack: 0.0015,
            decay: lerp(0.015, 0.05, ring),
            hz: 1_900.0 * octaves(m.pitch, 2.0) * octaves(pitch, 1.8),
            q: 1.0,
            gain: lerp(0.06, 0.22, weight) * m.grit * loudness(m.intensity),
            pan: 0.4 + 0.5 * pan - 0.25,
            tone: true,
            rise: 0.4,
        });
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        let seconds = 1.0 / self.sample_rate;
        if self.drop_clock.tick(self.drop_rate * seconds) {
            self.drop_one();
        }
        if self.trickle_clock.tick(self.trickle_rate * seconds) {
            self.trickle();
        }
        let levels = [0, 1, 2, 3].map(|i| self.levels[i].next_value());
        let noise = self.noise.stereo();
        let water = self.grains.next_frame(0.0);
        let wash = self.reverb.process(0.5 * (water[0] + water[1]));
        let mut out = [0.0; 2];
        for (c, out) in out.iter_mut().enumerate() {
            let x = noise[c];
            let air = self.deep[c].process(x).low * levels[0]
                + self.hollows[0][c].process(x).band * levels[1]
                + self.hollows[1][c].process(x).band * levels[2]
                + self.draught[c].process(x).band * levels[3];
            *out = limit(air + water[c] + 0.55 * wash[c]);
        }
        out
    }
}
