//! A fire: the low roar of the flames, a soft hiss, sizzling wood and crackles
//! that come irregularly and in little bursts.

use super::parts::{CONTROL, Clock, Grain, Grains, Macros, Noise, Ramp, Wander, loudness};
use crate::dsp::{Rng, Svf, lerp, octaves};
use crate::patch::Patch;
use crate::strike::limit;

/// How long a burst of crackles lasts.
const BURST_SECONDS: f32 = 0.12;

pub struct Fire {
    sample_rate: f32,
    countdown: u32,
    macros: Macros,
    noise: Noise,
    /// The flames lick: a slow swell and two quicker flickers.
    flames: [Wander; 3],
    breeze: Wander,
    roar: [Svf; 2],
    flare: [Svf; 2],
    hiss: [Svf; 2],
    levels: [Ramp; 3],
    crackle_clock: Clock,
    crackles: Rng,
    crackle_rate: f32,
    /// Seconds for which crackles still come in quick succession.
    burst: f32,
    sizzle_clock: Clock,
    sizzles: Rng,
    sizzle_rate: f32,
    grains: Grains<32>,
}

impl Fire {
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
            flames: [0.35, 1.3, 3.0].map(|hz| Wander::new(seed(), hz)),
            breeze: Wander::new(seed(), 0.5),
            roar: pair(),
            flare: pair(),
            hiss: pair(),
            levels: [Ramp::default(); 3],
            crackle_clock: Clock::new(seed()),
            crackles: Rng::new(seed()),
            crackle_rate: 0.0,
            burst: 0.0,
            sizzle_clock: Clock::new(seed()),
            sizzles: Rng::new(seed()),
            sizzle_rate: 0.0,
            grains: Grains::new(sample_rate),
        }
    }

    pub fn tune(&mut self, patch: &Patch) {
        self.macros = Macros::new(patch);
    }

    fn update(&mut self) {
        let m = self.macros;
        let sr = self.sample_rate;
        let seconds = CONTROL as f32 / sr;
        let pace = octaves(m.motion, 1.6);
        let [swell, lick, flicker] = &mut self.flames;
        let flame = 0.6 * swell.advance(seconds, pace)
            + 0.45 * lick.advance(seconds, pace)
            + 0.25 * flicker.advance(seconds, pace);
        let flame = octaves(0.5 + flame * lerp(0.15, 0.5, m.motion), 1.8);
        let breeze = self.breeze.advance(seconds, pace);
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -1.4);
        for f in &mut self.roar {
            f.set(190.0 * tone * flame.sqrt(), 0.65, sr);
        }
        for f in &mut self.flare {
            f.set(520.0 * tone * flame, 0.6, sr);
        }
        for f in &mut self.hiss {
            f.set(
                5_200.0 * octaves(m.pitch, 1.2) * (1.0 + 0.2 * breeze),
                0.6,
                sr,
            );
        }
        let loud = 0.85 * loudness(m.intensity);
        let [roar, flare, hiss] = &mut self.levels;
        roar.aim(1.1 * loud * lerp(0.5, 1.75, m.size) * flame / tone.sqrt());
        flare.aim(0.3 * loud * lerp(0.5, 1.6, m.intensity) * flame * flame / tone.sqrt());
        hiss.aim(0.022 * loud * lerp(0.5, 2.0, m.grit) * octaves(0.5 + 0.5 * breeze, 1.6));
        self.crackle_rate = lerp(1.5, 16.0, m.motion * m.motion) * lerp(0.5, 2.0, m.grit);
        self.sizzle_rate = lerp(0.15, 1.2, m.motion);
    }

    fn crackle(&mut self) {
        let [pitch, weight, ring, pan, more]: [f32; 5] =
            std::array::from_fn(|_| self.crackles.unipolar());
        let m = self.macros;
        if more < 0.3 {
            self.burst = BURST_SECONDS;
        }
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -1.0);
        let loud = 1.25 * loudness(m.intensity) * lerp(0.7, 1.8, m.grit);
        // Now and then a bigger piece of wood bursts: lower and longer.
        let pop = weight > 0.93;
        let grain = if pop {
            Grain {
                wait: 0.0,
                attack: 0.0012,
                decay: lerp(0.03, 0.07, ring) * octaves(m.size, 1.2),
                hz: 800.0 * tone * octaves(pitch, 1.4),
                q: 0.9,
                gain: 0.5 * loud,
                pan: pan - 0.5,
                tone: false,
                rise: 0.0,
            }
        } else {
            let big = weight * weight * weight;
            Grain {
                wait: 0.0,
                attack: lerp(0.0007, 0.0002, m.grit),
                decay: lerp(0.003, 0.018, ring * ring),
                hz: 2_600.0 * tone * octaves(pitch, 2.4),
                q: lerp(0.8, 1.6, ring),
                gain: (0.08 + 0.7 * big) * loud,
                pan: 1.4 * pan - 0.7,
                tone: false,
                rise: 0.0,
            }
        };
        self.grains.start(grain);
    }

    fn sizzle(&mut self) {
        let [pitch, length, weight, pan]: [f32; 4] =
            std::array::from_fn(|_| self.sizzles.unipolar());
        let m = self.macros;
        self.grains.start(Grain {
            wait: 0.0,
            attack: lerp(0.08, 0.25, length),
            decay: lerp(0.3, 1.2, length),
            hz: 3_500.0 * octaves(m.pitch, 1.2) * octaves(pitch, 1.2),
            q: 0.8,
            gain: lerp(0.02, 0.07, weight) * loudness(m.intensity) * lerp(0.5, 1.6, m.grit),
            pan: pan - 0.5,
            tone: false,
            rise: 0.0,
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
        let hurry = if self.burst > 0.0 { 6.0 } else { 1.0 };
        self.burst = (self.burst - seconds).max(0.0);
        if self.crackle_clock.tick(self.crackle_rate * hurry * seconds) {
            self.crackle();
        }
        if self.sizzle_clock.tick(self.sizzle_rate * seconds) {
            self.sizzle();
        }
        let levels = [0, 1, 2].map(|i| self.levels[i].next_value());
        let noise = self.noise.stereo();
        let burst = self.noise.mono();
        let mut out = self.grains.next_frame(burst);
        for (c, out) in out.iter_mut().enumerate() {
            *out += self.roar[c].process(noise[c]).low * levels[0]
                + self.flare[c].process(noise[c]).band * levels[1]
                + self.hiss[c].process(noise[c]).band * levels[2];
            *out = limit(*out);
        }
        out
    }
}
