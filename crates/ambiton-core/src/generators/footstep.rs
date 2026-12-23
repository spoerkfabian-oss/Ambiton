//! A single footstep on a hard floor.
//!
//! A step is not a drum hit. Most of what we hear is the sole rubbing on the
//! floor while the weight rolls from heel to ball, as in the published models
//! that drive friction noise with the force curve of a walking foot (see
//! `NOTES.md`). The heel adds a faint, dull contact made of noise. There are no
//! floor resonances: in the listening test they were heard as a "dudu".

use crate::dsp::{Rng, Svf, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::{Echoes, LAST_ECHO_SECONDS, limit, swell};

/// How loud the heel contact is next to the friction noise.
const HEEL_LEVEL: f32 = 0.28;
/// The friction noise the owner approved starts this far into the random
/// stream. Changing it gives every seed another texture.
const DRAWS_BEFORE_PACE: usize = 21;
/// Keeps the noise of the heel contact apart from the friction noise.
const HEEL_STREAM: u64 = 0x4845_454C;
const FADE_OUT_SECONDS: f32 = 0.01;

/// When a phase of the step starts and how long it takes, in samples.
#[derive(Clone, Copy)]
struct Phase {
    start: f32,
    length: f32,
}

impl Phase {
    fn new(start: f32, length: f32, sample_rate: f32) -> Self {
        Self {
            start: start * sample_rate,
            length: (length * sample_rate).max(1.0),
        }
    }

    /// 0 at the start of the phase, 1 at its end.
    #[inline]
    fn at(&self, position: u32) -> f32 {
        (position as f32 - self.start) / self.length
    }
}

pub struct Footstep {
    position: u32,
    length: u32,
    fade_out: f32,
    rng: Rng,

    /// Its own stream, so the friction noise does not depend on it.
    heel_rng: Rng,
    contact: Phase,
    /// Lower and upper edge of the dull heel contact.
    contact_edges: (Svf, Svf),
    contact_level: f32,

    heel: Phase,
    roll: Phase,
    ball: Phase,
    /// Lower and upper edge of the friction noise, per channel.
    friction: [(Svf, Svf); 2],
    friction_level: f32,
    /// Slow random unevenness of the ground under the sole.
    unevenness: Svf,
    unevenness_gain: f32,
    grit: f32,

    rumble_cut: [Svf; 2],
    echoes: Echoes,
    level: f32,
}

impl Footstep {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size);
        let decay = patch.get(Param::Decay);
        // The owner liked Grit 0.2 best, so that is now the default of 0.4.
        let grit = patch.get(Param::Grit).powf(1.756_5);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        // A heavier shoe is lower and slower.
        let tone = octaves(pitch, 1.6) * octaves(size, -0.9);
        let time = octaves(size, 0.7);

        for _ in 0..DRAWS_BEFORE_PACE {
            rng.next_u64();
        }

        // Walking pace: the ball follows the heel after roughly a tenth of a second.
        let ball_start = 0.095 * time * (1.0 + 0.12 * rng.bipolar());
        let ball_length = 0.11 * time * octaves(decay, 1.2);
        let ball = Phase::new(ball_start, ball_length, sample_rate);
        let end = ball_start + ball_length + LAST_ECHO_SECONDS + FADE_OUT_SECONDS;

        // White noise spreads over the whole band, so a higher rate leaves less
        // of it in the audible part. The levels were tuned at 48 kHz.
        let noise_rate = (sample_rate / 48_000.0).sqrt();
        let low_edge = 480.0 * tone;
        let high_edge = lerp(2_200.0, 4_800.0, 0.5 * (intensity + grit)) * tone.sqrt();
        let edges = (
            Svf::new(low_edge, 0.6, sample_rate),
            Svf::new(high_edge, 0.6, sample_rate),
        );
        let rub_level = lerp(0.14, 1.4, grit * grit);
        // Under quiet friction the heel must be quieter too, or it stands out as a
        // thud. The step the owner approved is at 0.19.
        let heel_balance = (rub_level / 0.19).min(1.0);
        let unevenness_hz = 90.0;
        let rumble_cut = Svf::new(75.0, 0.7, sample_rate);
        Self {
            position: 0,
            length: (end * sample_rate) as u32,
            fade_out: FADE_OUT_SECONDS * sample_rate,
            heel_rng: Rng::new(patch.seed ^ HEEL_STREAM),
            // Harder steps touch down faster.
            contact: Phase::new(0.0, lerp(0.022, 0.012, intensity) * time, sample_rate),
            contact_edges: (
                Svf::new(300.0 * tone, 0.6, sample_rate),
                Svf::new(1_100.0 * tone, 0.6, sample_rate),
            ),
            contact_level: HEEL_LEVEL * heel_balance * noise_rate,
            heel: Phase::new(0.0, 0.065 * time * octaves(decay, 1.2), sample_rate),
            roll: Phase::new(0.02 * time, ball_start + 0.04 * time, sample_rate),
            ball,
            friction: [edges.clone(), edges],
            friction_level: rub_level * noise_rate,
            unevenness: Svf::new(unevenness_hz, 0.7, sample_rate),
            // Brings the filtered noise back to a spread of about 1.
            unevenness_gain: (sample_rate / unevenness_hz).sqrt(),
            grit,
            rumble_cut: [rumble_cut.clone(), rumble_cut],
            echoes: Echoes::new(&mut rng, sample_rate),
            level: lerp(0.95, 1.69, intensity),
            rng,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.position >= self.length
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.is_finished() {
            return [0.0; 2];
        }
        let (low_edge, high_edge) = &mut self.contact_edges;
        let white = low_edge.process(self.heel_rng.bipolar()).high;
        let contact = high_edge.process(white).low
            * swell(self.contact.at(self.position), 1, 3)
            * self.contact_level;

        // The heel comes first; the ball only swells, about 10 dB below it.
        let pressure = 1.5 * swell(self.heel.at(self.position), 1, 4)
            + 0.25 * swell(self.roll.at(self.position), 2, 2)
            + 0.5 * swell(self.ball.at(self.position), 3, 2);
        let uneven = self.unevenness.process(self.rng.bipolar()).low * self.unevenness_gain;
        // Smooth floors vary a little. Grit makes the sole catch and release.
        let texture = lerp(
            1.0 + 0.3 * uneven,
            1.3 * uneven * uneven,
            self.grit * self.grit,
        );
        let rub = pressure * texture.clamp(0.0, 3.0) * self.friction_level;

        let shared = self.rng.bipolar();
        let mut out = [0.0; 2];
        for (i, (low_edge, high_edge)) in self.friction.iter_mut().enumerate() {
            let white = 0.75 * shared + 0.45 * self.rng.bipolar();
            let noise = high_edge.process(low_edge.process(white).high).low;
            let dry = contact + noise * rub;
            out[i] = self.rumble_cut[i].process(dry).high;
        }
        let out = self.echoes.process(out);

        let remaining = (self.length - self.position - 1) as f32;
        let gain = self.level * (remaining / self.fade_out).min(1.0);
        self.position += 1;
        out.map(|v| limit(v * gain))
    }
}
