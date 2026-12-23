//! Wind through cracks and gaps: a quiet bed of air and three resonances whose
//! pitch and strength follow the speed of the gusts.

use super::parts::{CONTROL, Macros, Noise, Ramp, Wander, loudness};
use crate::dsp::{Phasor, Rng, Svf, lerp, octaves};
use crate::patch::Patch;
use crate::strike::limit;

/// Pitch at rest, the wind speed at which it starts to speak, and position.
const GAPS: [(f32, f32, f32); 3] = [(330.0, 0.5, -0.35), (505.0, 0.7, 0.4), (760.0, 0.9, 0.0)];

struct Gap {
    /// Makes this gap differ from the others and from moment to moment.
    wander: Wander,
    /// A slight, irregular unsteadiness of the tone.
    waver: Wander,
    tone: Phasor,
    overtone: Phasor,
    step: f32,
    breath: Svf,
    tone_level: Ramp,
    breath_level: Ramp,
}

pub struct Howl {
    sample_rate: f32,
    countdown: u32,
    macros: Macros,
    noise: Noise,
    gusts: [Wander; 3],
    gaps: [Gap; 3],
    low: [Svf; 2],
    body: [Svf; 2],
    bed: [Ramp; 2],
    overtone_level: f32,
}

impl Howl {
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
            gusts: [0.11, 0.29, 0.65].map(|hz| Wander::new(seed(), hz)),
            gaps: std::array::from_fn(|i| Gap {
                wander: Wander::new(seed(), 0.23 + 0.08 * i as f32),
                waver: Wander::new(seed(), 3.1 + 0.7 * i as f32),
                tone: Phasor::default(),
                overtone: Phasor::default(),
                step: 0.0,
                breath: filter.clone(),
                tone_level: Ramp::default(),
                breath_level: Ramp::default(),
            }),
            low: pair(),
            body: pair(),
            bed: [Ramp::default(); 2],
            overtone_level: 0.0,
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
        let [slow, mid, quick] = &mut self.gusts;
        let gust = 0.65 * slow.advance(seconds, pace)
            + 0.3 * mid.advance(seconds, pace)
            + 0.1 * quick.advance(seconds, pace);
        let speed = octaves(0.5 + gust * lerp(0.2, 0.8, m.motion), 2.0);
        let tune = octaves(m.pitch, 2.0) * octaves(m.size, -1.4);
        let loud = loudness(m.intensity);
        for f in &mut self.low {
            f.set(150.0 * tune * speed.sqrt(), 0.7, sr);
        }
        for f in &mut self.body {
            f.set(480.0 * tune * speed * lerp(0.8, 1.3, m.intensity), 0.6, sr);
        }
        let [low, body] = &mut self.bed;
        low.aim(1.0 * loud * lerp(0.4, 1.8, m.size) * speed / tune.sqrt());
        body.aim(0.35 * loud * lerp(0.7, 1.8, m.grit) * speed.powf(1.5) / tune.sqrt());
        self.overtone_level = lerp(0.04, 0.3, m.intensity * m.intensity);
        for (i, (gap, (hz, threshold, _))) in self.gaps.iter_mut().zip(GAPS).enumerate() {
            let wander = gap.wander.advance(seconds, pace);
            let waver = gap.waver.advance(seconds, 1.0);
            let local = speed * (1.0 + 0.25 * wander);
            // The pitch rises with the wind, as vortices are shed faster.
            let hz = hz * tune * local.max(0.1).powf(0.6) * (1.0 + 0.006 * waver);
            gap.step = hz / sr;
            // A gap speaks only once enough air goes through it.
            let open = ((local - 0.6 * threshold) / 0.8).clamp(0.0, 1.0);
            let open = open * open * (3.0 - 2.0 * open);
            let strength = loud * open * (1.0 - 0.12 * i as f32);
            gap.tone_level
                .aim(0.038 * strength * lerp(1.15, 0.55, m.grit) * (1.0 + 0.15 * waver));
            let q = lerp(38.0, 7.0, m.grit) * lerp(0.8, 1.3, m.size);
            gap.breath.set(hz * 1.003, q, sr);
            // Narrow bands pass less noise, so they are raised to match.
            gap.breath_level
                .aim(0.24 * strength * q.sqrt() * lerp(0.6, 1.5, m.grit) / (hz / 400.0).sqrt());
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        let noise = self.noise.stereo();
        let shared = self.noise.mono();
        let bed = [0, 1].map(|i| self.bed[i].next_value());
        let mut out = [0.0; 2];
        for (c, out) in out.iter_mut().enumerate() {
            *out = self.low[c].process(noise[c]).low * bed[0]
                + self.body[c].process(noise[c]).band * bed[1];
        }
        for (gap, (_, _, pan)) in self.gaps.iter_mut().zip(GAPS) {
            let tone = gap.tone.sine(gap.step)
                + self.overtone_level * gap.overtone.sine((2.0 * gap.step).min(0.45));
            let v = tone * gap.tone_level.next_value()
                + gap.breath.process(shared).band * gap.breath_level.next_value();
            out[0] += v * (0.75 - 0.4 * pan);
            out[1] += v * (0.75 + 0.4 * pan);
        }
        out.map(limit)
    }
}
