//! Rain: many single drops of different size over a soft bed of the far ones.
//! Some drops tap a surface, some strike water and leave a ringing bubble.

use super::parts::{CONTROL, Clock, Grain, Grains, Macros, Noise, Ramp, Wander, loudness};
use crate::dsp::{Rng, Svf, lerp, octaves};
use crate::patch::Patch;
use crate::strike::limit;

pub struct Rain {
    sample_rate: f32,
    countdown: u32,
    macros: Macros,
    noise: Noise,
    /// Showers grow and thin out.
    showers: [Wander; 2],
    bed: [Svf; 2],
    roar: [Svf; 2],
    soften: [Svf; 2],
    levels: [Ramp; 2],
    clock: Clock,
    drops: Rng,
    rate: f32,
    grains: Grains<48>,
}

impl Rain {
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
            showers: [0.12, 0.33].map(|hz| Wander::new(seed(), hz)),
            bed: pair(),
            roar: pair(),
            soften: pair(),
            levels: [Ramp::default(); 2],
            clock: Clock::new(seed()),
            drops: Rng::new(seed()),
            rate: 0.0,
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
        let pace = octaves(m.motion, 2.0);
        let [a, b] = &mut self.showers;
        let shower = 0.7 * a.advance(seconds, pace) + 0.4 * b.advance(seconds, pace);
        let shower = 1.0 + lerp(0.1, 0.5, m.motion) * shower;
        let dense = lerp(0.0, 1.0, m.motion);
        self.rate = lerp(20.0, 520.0, dense * dense) * lerp(0.6, 1.4, m.intensity) * shower;
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -1.0);
        for f in &mut self.bed {
            f.set(1_900.0 * tone * lerp(0.6, 1.4, m.intensity), 0.4, sr);
        }
        for f in &mut self.soften {
            f.set(5_000.0 * tone * lerp(0.6, 1.5, m.intensity), 0.6, sr);
        }
        for f in &mut self.roar {
            f.set(420.0 * tone, 0.6, sr);
        }
        let loud = 2.3 * loudness(m.intensity) * shower * lerp(0.45, 1.4, m.motion) / tone.sqrt();
        let [bed, roar] = &mut self.levels;
        bed.aim(0.09 * loud * lerp(1.3, 0.7, m.grit));
        roar.aim(0.2 * loud * lerp(0.2, 1.8, m.size));
    }

    /// Always draws the same numbers, whatever the sliders say.
    fn drop_one(&mut self) {
        let [kind, pitch, weight, ring, pan]: [f32; 5] =
            std::array::from_fn(|_| self.drops.unipolar());
        let m = self.macros;
        let tone = octaves(m.pitch, 2.0) * octaves(m.size, -1.6);
        let slow = octaves(m.size, 2.0);
        // Many small drops, few big ones.
        let big = weight * weight * weight * weight * weight;
        let loud = 2.1 * loudness(m.intensity) * (0.14 + 1.0 * big);
        let grain = Grain {
            wait: 0.0,
            attack: 0.0,
            decay: 0.0,
            hz: 0.0,
            q: 0.0,
            gain: 0.0,
            pan: 1.6 * pan - 0.8,
            tone: false,
            rise: 0.0,
        };
        self.grains.start(if kind < 0.2 {
            Grain {
                attack: 0.0015,
                decay: lerp(0.015, 0.05, ring) * slow,
                hz: 700.0 * tone * octaves(pitch, 2.4) * lerp(1.3, 0.7, big),
                gain: 0.11 * loud * lerp(1.3, 0.6, m.grit),
                tone: true,
                rise: 0.35,
                ..grain
            }
        } else {
            Grain {
                attack: lerp(0.0015, 0.0004, m.grit),
                decay: lerp(0.008, 0.035, ring) * slow * lerp(1.3, 0.6, m.grit),
                hz: 2_400.0
                    * tone
                    * octaves(pitch, 2.6)
                    * lerp(1.25, 0.6, big)
                    * octaves(m.grit, 0.8),
                q: lerp(0.9, 2.2, ring),
                gain: 0.55 * loud * lerp(0.4, 1.8, m.grit),
                ..grain
            }
        });
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        if self.clock.tick(self.rate / self.sample_rate) {
            self.drop_one();
        }
        let levels = [0, 1].map(|i| self.levels[i].next_value());
        let noise = self.noise.stereo();
        let burst = self.noise.mono();
        let mut out = self.grains.next_frame(burst);
        for (c, out) in out.iter_mut().enumerate() {
            let far = self.bed[c].process(noise[c]).band * levels[0];
            *out +=
                self.soften[c].process(far).low + self.roar[c].process(noise[c]).low * levels[1];
            *out = limit(*out);
        }
        out
    }
}
