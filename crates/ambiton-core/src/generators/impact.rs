//! Footsteps and impacts.
//!
//! Three layers feed a soft clipper: a bank of decaying sine modes (the body of
//! the struck object), filtered noise (contact and debris) and a pitch-dropping
//! sine (weight). Footsteps strike twice, heel then toe.

use crate::dsp::{Rng, Svf, decay_coef, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use std::f32::consts::{FRAC_PI_4, TAU};

const MODES: usize = 12;
const MAX_SECONDS: f32 = 6.0;
const FADE_OUT_SECONDS: f32 = 0.01;

struct Material {
    ratios: [f32; MODES],
    base_hz: f32,
    /// 60 dB decay time of the lowest mode.
    t60: f32,
    /// How much faster higher modes die away.
    damping: f32,
    modes: f32,
    noise: f32,
    noise_hz: f32,
    noise_t60: f32,
    thump: f32,
    /// Debris grains per second at full grit.
    grains: f32,
    second_hit: bool,
}

/// Same order as `Category::Impacts.variants()`.
const MATERIALS: [Material; 5] = [
    // Footstep
    Material {
        ratios: [
            1.0, 1.43, 1.91, 2.47, 3.1, 3.72, 4.41, 5.2, 6.1, 7.05, 8.1, 9.3,
        ],
        base_hz: 150.0,
        t60: 0.07,
        damping: 0.35,
        modes: 0.35,
        noise: 0.55,
        noise_hz: 1_300.0,
        noise_t60: 0.09,
        thump: 0.4,
        grains: 900.0,
        second_hit: true,
    },
    // Wood
    Material {
        ratios: [
            1.0, 2.57, 3.4, 4.95, 6.1, 7.3, 8.9, 10.6, 12.2, 14.1, 16.3, 18.8,
        ],
        base_hz: 230.0,
        t60: 0.22,
        damping: 0.3,
        modes: 1.0,
        noise: 0.3,
        noise_hz: 1_900.0,
        noise_t60: 0.04,
        thump: 0.4,
        grains: 260.0,
        second_hit: false,
    },
    // Metal
    Material {
        ratios: [
            1.0, 1.58, 2.14, 2.65, 3.16, 3.9, 4.63, 5.42, 6.3, 7.25, 8.6, 10.1,
        ],
        base_hz: 420.0,
        t60: 1.5,
        damping: 0.12,
        modes: 1.0,
        noise: 0.2,
        noise_hz: 4_500.0,
        noise_t60: 0.03,
        thump: 0.2,
        grains: 160.0,
        second_hit: false,
    },
    // Stone
    Material {
        ratios: [
            1.0, 1.37, 1.9, 2.33, 2.9, 3.41, 4.2, 5.1, 6.0, 7.1, 8.4, 9.9,
        ],
        base_hz: 520.0,
        t60: 0.08,
        damping: 0.15,
        modes: 0.7,
        noise: 0.55,
        noise_hz: 2_600.0,
        noise_t60: 0.08,
        thump: 0.3,
        grains: 700.0,
        second_hit: false,
    },
    // Glass
    Material {
        ratios: [
            1.0, 1.013, 2.32, 2.35, 4.25, 4.31, 5.4, 6.63, 7.9, 9.38, 10.9, 12.2,
        ],
        base_hz: 1_150.0,
        t60: 0.7,
        damping: 0.18,
        modes: 1.0,
        noise: 0.25,
        noise_hz: 7_000.0,
        noise_t60: 0.03,
        thump: 0.05,
        grains: 420.0,
        second_hit: false,
    },
];

/// A decaying sine, advanced by rotating (x, y) and shrinking it slightly.
#[derive(Clone, Copy, Default)]
struct Mode {
    x: f32,
    y: f32,
    cos: f32,
    sin: f32,
    left: f32,
    right: f32,
}

pub struct Impact {
    sample_rate: f32,
    position: u32,
    length: u32,
    fade_out: u32,
    modes: [Mode; MODES],

    rng: Rng,
    filters: [Svf; 2],
    noise_level: f32,
    noise_env: f32,
    noise_decay: f32,
    /// Smooths the noise onset so soft hits do not click.
    noise_attack: f32,
    noise_smooth: f32,
    debris_env: f32,
    debris_decay: f32,
    grain_chance: f32,
    grain_level: f32,
    grain: [f32; 2],
    grain_decay: f32,

    thump_level: f32,
    thump_env: f32,
    thump_decay: f32,
    thump_hz: f32,
    thump_phase: f32,
    thump_sweep: f32,
    thump_sweep_decay: f32,

    second_hit_at: Option<u32>,
    second_noise_hz: f32,

    drive: f32,
    level: f32,
}

impl Impact {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let mat = &MATERIALS[usize::from(patch.variant).min(MATERIALS.len() - 1)];
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size);
        let decay = patch.get(Param::Decay);
        let grit = patch.get(Param::Grit);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        let pitch_mul = octaves(pitch, 3.0);
        let base_hz = mat.base_hz * pitch_mul * octaves(size, -2.0);
        let time_mul = octaves(decay, 5.0) * octaves(size, 1.0);

        // Harder hits have a shorter contact time and excite more high modes.
        let brightness_hz = mat.base_hz * pitch_mul * lerp(1.5, 14.0, intensity * intensity);
        let nyquist_guard = sample_rate * 0.45;
        let mode_t60 = (mat.t60 * time_mul).clamp(0.015, MAX_SECONDS / 1.2);
        let mut modes = [Mode::default(); MODES];
        let mut amps = [0.0_f32; MODES];
        for ((mode, amp), &ratio) in modes.iter_mut().zip(&mut amps).zip(&mat.ratios) {
            // Draw first, so skipping a mode never shifts the random stream.
            let (detune, strike, pan) = (rng.bipolar(), rng.unipolar(), rng.bipolar());
            let hz = base_hz * ratio * (1.0 + 0.02 * detune);
            if hz >= nyquist_guard {
                continue;
            }
            *amp = lerp(0.35, 1.0, strike) / (1.0 + (hz / brightness_hz).powi(2));
            let r = decay_coef(mode_t60 / (1.0 + mat.damping * (ratio - 1.0)), sample_rate);
            let (sin, cos) = (TAU * hz / sample_rate).sin_cos();
            // Equal-power pan, wider for larger objects.
            let angle = FRAC_PI_4 * (1.0 + pan * lerp(0.15, 0.7, size));
            *mode = Mode {
                x: 1.0,
                y: 0.0,
                cos: cos * r,
                sin: sin * r,
                left: angle.cos(),
                right: angle.sin(),
            };
        }
        let sum: f32 = amps.iter().sum();
        let mode_gain = mat.modes * 1.6 / sum.max(1.0e-3);
        for (mode, amp) in modes.iter_mut().zip(amps) {
            mode.left *= amp * mode_gain;
            mode.right *= amp * mode_gain;
        }

        let noise_hz = mat.noise_hz * octaves(pitch, 1.5) * octaves(size, -1.5);
        let noise_t60 = (mat.noise_t60 * time_mul.sqrt() * lerp(0.7, 1.8, grit)).min(1.0);
        let debris_t60 = (mat.noise_t60 * 3.0 * time_mul).clamp(0.03, 2.0);
        let thump_t60 = (0.16 * octaves(size, 2.0) * octaves(decay, 2.0)).min(1.0);

        let second_hit = mat
            .second_hit
            .then(|| lerp(0.06, 0.13, size) * lerp(0.85, 1.15, rng.unipolar()));

        let hit_tail = noise_t60.max(debris_t60 * grit.sqrt()).max(thump_t60);
        let seconds =
            (mode_t60.max(hit_tail + second_hit.unwrap_or(0.0)) * 1.2).clamp(0.05, MAX_SECONDS);

        let filter = Svf::new(noise_hz * lerp(0.6, 1.5, intensity), 0.6, sample_rate);
        Self {
            sample_rate,
            position: 0,
            length: (seconds * sample_rate) as u32,
            fade_out: (FADE_OUT_SECONDS * sample_rate) as u32,
            modes,
            rng,
            filters: [filter.clone(), filter],
            noise_level: mat.noise * lerp(0.35, 1.5, grit) * 2.0,
            noise_env: 1.0,
            noise_decay: decay_coef(noise_t60, sample_rate),
            noise_attack: 1.0 - decay_coef(lerp(0.012, 0.001, intensity), sample_rate),
            noise_smooth: 0.0,
            debris_env: 1.0,
            debris_decay: decay_coef(debris_t60, sample_rate),
            grain_chance: mat.grains * grit / sample_rate,
            grain_level: grit * 2.5,
            grain: [0.0; 2],
            grain_decay: decay_coef(lerp(0.012, 0.005, pitch), sample_rate),
            thump_level: mat.thump * lerp(0.5, 1.4, size),
            thump_env: 1.0,
            thump_decay: decay_coef(thump_t60, sample_rate),
            thump_hz: 62.0 * octaves(pitch, 1.0) * octaves(size, -1.0),
            thump_phase: 0.0,
            thump_sweep: 1.0,
            thump_sweep_decay: decay_coef(0.06, sample_rate),
            second_hit_at: second_hit.map(|s| (s * sample_rate) as u32),
            second_noise_hz: noise_hz * lerp(0.6, 1.5, intensity) * 1.6,
            drive: lerp(1.0, 2.0, intensity) + 3.0 * grit * grit,
            level: lerp(0.35, 0.95, intensity),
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
        if self.second_hit_at == Some(self.position) {
            self.start_second_hit();
        }

        let (mut left, mut right) = (0.0, 0.0);
        for m in &mut self.modes {
            let x = m.x * m.cos - m.y * m.sin;
            let y = m.x * m.sin + m.y * m.cos;
            m.x = flush(x);
            m.y = flush(y);
            left += y * m.left;
            right += y * m.right;
        }

        self.noise_smooth =
            flush(self.noise_smooth + self.noise_attack * (self.noise_env - self.noise_smooth));
        if self.rng.unipolar() < self.grain_chance * self.debris_env {
            let amp = self.grain_level * self.rng.unipolar() * self.debris_env.sqrt();
            let pan = self.rng.unipolar();
            self.grain[0] += amp * (1.0 - pan);
            self.grain[1] += amp * pan;
        }
        // A shared component keeps the burst centred and mono-compatible.
        let shared = self.rng.bipolar();
        let mut noise = [0.0_f32; 2];
        for ((out, filter), grain) in noise.iter_mut().zip(&mut self.filters).zip(&mut self.grain) {
            let white = 0.7 * shared + 0.5 * self.rng.bipolar();
            let f = filter.process(white * (self.noise_smooth + *grain));
            *out = (f.band + 0.4 * f.low) * self.noise_level;
            *grain = flush(*grain * self.grain_decay);
        }
        self.noise_env = flush(self.noise_env * self.noise_decay);
        self.debris_env = flush(self.debris_env * self.debris_decay);

        let thump = (TAU * self.thump_phase).sin() * self.thump_env * self.thump_level;
        self.thump_phase += self.thump_hz * (1.0 + 2.0 * self.thump_sweep) / self.sample_rate;
        self.thump_phase -= self.thump_phase.floor();
        self.thump_env = flush(self.thump_env * self.thump_decay);
        self.thump_sweep = flush(self.thump_sweep * self.thump_sweep_decay);

        let remaining = self.length - self.position - 1;
        let fade = (remaining as f32 / self.fade_out as f32).min(1.0);
        self.position += 1;

        let gain = self.level * fade;
        [
            ((left + noise[0] + thump) * self.drive).tanh() * gain,
            ((right + noise[1] + thump) * self.drive).tanh() * gain,
        ]
    }

    /// The toe: brighter and lighter than the heel, with less weight behind it.
    /// Envelopes only ever rise here, so nothing jumps down and clicks.
    fn start_second_hit(&mut self) {
        self.noise_env = self.noise_env.max(0.6);
        self.debris_env = self.debris_env.max(0.7);
        self.thump_sweep = self.thump_sweep.max(0.4);
        for filter in &mut self.filters {
            filter.set(self.second_noise_hz, 0.6, self.sample_rate);
        }
    }
}
