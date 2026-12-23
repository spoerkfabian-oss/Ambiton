//! Footsteps and impacts.
//!
//! Every material mixes the same layers in different proportions: a bank of
//! decaying sine modes (the ringing body), a noise burst (contact), a low noise
//! thud (weight), chips (loose debris) and, for glass, a faint low sine. Weight
//! is noise on purpose: a loud sine that drops in pitch sounds like a kick drum.
//!
//! Solid objects need many close, inharmonic modes. With only a few, or with a
//! dominant lowest one, the ear hears a tuned instrument instead.

use crate::dsp::{Rng, Svf, decay_coef, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use std::f32::consts::{FRAC_PI_4, TAU};

const MODES: usize = 32;
const MAX_SECONDS: f32 = 6.0;
const FADE_OUT_SECONDS: f32 = 0.01;
/// Resonance of a chip: enough to give each tick a pitch, too short to ring.
const CHIP_Q: f32 = 2.5;

/// Where a material's modes lie, as multiples of the base frequency.
enum Partials {
    List(&'static [f32]),
    /// Evenly spread on average, like the modes of a plate or a solid block.
    Dense {
        count: usize,
        spacing: f32,
    },
}

impl Partials {
    fn len(&self) -> usize {
        match self {
            Self::List(ratios) => ratios.len(),
            Self::Dense { count, .. } => *count,
        }
    }

    fn ratio(&self, i: usize) -> f32 {
        match self {
            Self::List(ratios) => ratios.get(i).copied().unwrap_or(1.0),
            Self::Dense { spacing, .. } => 1.0 + i as f32 * spacing,
        }
    }
}

struct Material {
    partials: Partials,
    /// Random spread of each mode's frequency, as a fraction.
    detune: f32,
    base_hz: f32,
    /// Modes below this are weakened, so no single low tone dominates.
    low_cut_hz: f32,
    /// Multiplies the frequency up to which a hit excites the modes.
    brightness: f32,
    /// 60 dB decay time of the lowest mode.
    t60: f32,
    /// How much faster higher modes die away.
    damping: f32,
    /// Octaves of time covered by the Decay slider.
    decay_range: f32,
    modes: f32,
    noise: f32,
    noise_hz: f32,
    noise_t60: f32,
    /// How far full grit stretches the noise. Long noise tails sound synthetic.
    grit_stretch: f32,
    /// Noise grains per second at full grit.
    grains: f32,
    thud: f32,
    thud_hz: f32,
    thud_t60: f32,
    /// Filters the thud twice. Once leaves some hiss, which suits hard contacts
    /// but makes a shoe sound gritty.
    muffled: bool,
    chips: f32,
    /// Chips per second at full grit.
    chip_rate: f32,
    chip_hz: f32,
    debris_t60: f32,
    sine: f32,
    drive: f32,
    /// Output level at zero intensity.
    softest: f32,
    /// Time the objects touch, which rounds off the onset. Zero for a hard tick.
    contact: f32,
    second_hit: bool,
}

/// Same order as `Category::Impacts.variants()`.
const MATERIALS: [Material; 5] = [
    // Footstep: almost no ringing. A rubber heel lands softly, then the sole scuffs.
    Material {
        partials: Partials::Dense {
            count: 14,
            spacing: 0.55,
        },
        detune: 0.08,
        base_hz: 140.0,
        low_cut_hz: 160.0,
        brightness: 0.6,
        t60: 0.06,
        damping: 0.3,
        decay_range: 2.0,
        modes: 0.6,
        noise: 1.1,
        noise_hz: 480.0,
        noise_t60: 0.08,
        grit_stretch: 1.3,
        grains: 0.0,
        thud: 0.22,
        thud_hz: 150.0,
        thud_t60: 0.07,
        muffled: true,
        chips: 0.35,
        chip_rate: 600.0,
        chip_hz: 2_000.0,
        debris_t60: 0.12,
        sine: 0.0,
        drive: 0.75,
        softest: 0.75,
        contact: 0.0025,
        second_hit: true,
    },
    // Wood: a dense board whose high modes die quickly, behind a dry knock.
    Material {
        partials: Partials::Dense {
            count: 24,
            spacing: 0.47,
        },
        detune: 0.07,
        base_hz: 210.0,
        low_cut_hz: 300.0,
        brightness: 1.0,
        t60: 0.15,
        damping: 0.4,
        decay_range: 2.5,
        modes: 3.0,
        noise: 0.5,
        noise_hz: 2_200.0,
        noise_t60: 0.014,
        grit_stretch: 1.4,
        grains: 0.0,
        thud: 0.1,
        thud_hz: 190.0,
        thud_t60: 0.05,
        muffled: false,
        chips: 0.45,
        chip_rate: 260.0,
        chip_hz: 2_300.0,
        debris_t60: 0.12,
        sine: 0.0,
        drive: 0.8,
        softest: 0.35,
        contact: 0.0008,
        second_hit: false,
    },
    // Metal: a plate, with its energy spread over many high, long modes.
    Material {
        partials: Partials::Dense {
            count: MODES,
            spacing: 0.83,
        },
        detune: 0.045,
        base_hz: 290.0,
        low_cut_hz: 1_500.0,
        brightness: 2.6,
        t60: 1.7,
        damping: 0.035,
        decay_range: 4.0,
        modes: 4.5,
        noise: 0.35,
        noise_hz: 5_500.0,
        noise_t60: 0.012,
        grit_stretch: 1.4,
        grains: 0.0,
        thud: 0.04,
        thud_hz: 220.0,
        thud_t60: 0.04,
        muffled: false,
        chips: 0.3,
        chip_rate: 180.0,
        chip_hz: 6_000.0,
        debris_t60: 0.2,
        sine: 0.0,
        drive: 0.6,
        softest: 0.35,
        contact: 0.0004,
        second_hit: false,
    },
    // Stone on stone: a hard, bright clack that is over almost at once, then chips.
    // Strong modes below about 2 kHz would make it sound like wood hitting stone.
    Material {
        partials: Partials::Dense {
            count: 30,
            spacing: 0.21,
        },
        detune: 0.09,
        base_hz: 1_350.0,
        low_cut_hz: 1_900.0,
        brightness: 1.1,
        t60: 0.05,
        damping: 0.1,
        decay_range: 2.0,
        modes: 4.2,
        noise: 0.7,
        noise_hz: 4_400.0,
        noise_t60: 0.012,
        grit_stretch: 1.3,
        grains: 0.0,
        thud: 0.03,
        thud_hz: 320.0,
        thud_t60: 0.02,
        muffled: false,
        chips: 0.8,
        chip_rate: 420.0,
        chip_hz: 4_800.0,
        debris_t60: 0.2,
        sine: 0.0,
        drive: 0.6,
        softest: 0.35,
        contact: 0.0002,
        second_hit: false,
    },
    // Glass
    Material {
        partials: Partials::List(&[
            1.0, 1.013, 2.32, 2.35, 4.25, 4.31, 5.4, 6.63, 7.9, 9.38, 10.9, 12.2,
        ]),
        detune: 0.02,
        base_hz: 1_150.0,
        low_cut_hz: 0.0,
        brightness: 1.0,
        t60: 0.7,
        damping: 0.18,
        decay_range: 5.0,
        modes: 1.0,
        noise: 0.25,
        noise_hz: 7_000.0,
        noise_t60: 0.03,
        grit_stretch: 1.8,
        grains: 420.0,
        thud: 0.0,
        thud_hz: 200.0,
        thud_t60: 0.03,
        muffled: false,
        chips: 0.0,
        chip_rate: 0.0,
        chip_hz: 7_000.0,
        debris_t60: 0.03 * 3.0,
        sine: 0.05,
        drive: 1.0,
        softest: 0.35,
        contact: 0.0,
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

    sine_level: f32,
    sine_env: f32,
    sine_decay: f32,
    sine_hz: f32,
    sine_phase: f32,
    sine_sweep: f32,
    sine_sweep_decay: f32,

    debris_rng: Rng,
    thud_rng: Rng,
    thud: Svf,
    muffler: Option<Svf>,
    thud_level: f32,
    thud_env: f32,
    thud_smooth: f32,
    thud_decay: f32,
    thud_attack: f32,

    chips: [Svf; 2],
    chip_chance: f32,
    chip_level: f32,
    chip_hz: f32,

    second_hit_at: Option<u32>,
    second_noise_hz: f32,

    drive: f32,
    level: f32,
    /// Onset ramp per sample.
    attack: f32,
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
        // Separate, so the debris layers never shift the main stream.
        let mut debris_rng = Rng::new(!patch.seed);

        let pitch_mul = octaves(pitch, 3.0);
        let base_hz = mat.base_hz * pitch_mul * octaves(size, -2.0);
        let time_mul = octaves(decay, mat.decay_range) * octaves(size, 1.0);

        // Harder hits have a shorter contact time and excite more high modes.
        let brightness_hz =
            mat.base_hz * pitch_mul * lerp(1.5, 14.0, intensity * intensity) * mat.brightness;
        let nyquist_guard = sample_rate * 0.45;
        let mode_t60 = (mat.t60 * time_mul).clamp(0.015, MAX_SECONDS / 1.2);
        let mut modes = [Mode::default(); MODES];
        let mut amps = [0.0_f32; MODES];
        for (i, (mode, amp)) in modes
            .iter_mut()
            .zip(&mut amps)
            .enumerate()
            .take(mat.partials.len())
        {
            let ratio = mat.partials.ratio(i);
            // Draw first, so skipping a mode never shifts the random stream.
            let (detune, strike, pan) = (rng.bipolar(), rng.unipolar(), rng.bipolar());
            // Modes that all start in step add up to one loud spike.
            let sign = match mat.partials {
                Partials::Dense { .. } if debris_rng.bipolar() < 0.0 => -1.0,
                _ => 1.0,
            };
            let hz = base_hz * ratio * (1.0 + mat.detune * detune);
            if hz >= nyquist_guard {
                continue;
            }
            *amp = lerp(0.35, 1.0, strike) / (1.0 + (hz / brightness_hz).powi(2));
            *amp *= 1.0 / (1.0 + (mat.low_cut_hz * pitch_mul / hz).powi(2));
            let r = decay_coef(mode_t60 / (1.0 + mat.damping * (ratio - 1.0)), sample_rate);
            let (sin, cos) = (TAU * hz / sample_rate).sin_cos();
            // Equal-power pan, wider for larger objects.
            let angle = FRAC_PI_4 * (1.0 + pan * lerp(0.15, 0.7, size));
            *mode = Mode {
                x: 1.0,
                y: 0.0,
                cos: cos * r,
                sin: sin * r,
                left: angle.cos() * sign,
                right: angle.sin() * sign,
            };
        }
        let sum: f32 = amps.iter().sum();
        let mode_gain = mat.modes * 1.6 / sum.max(1.0e-3);
        for (mode, amp) in modes.iter_mut().zip(amps) {
            mode.left *= amp * mode_gain;
            mode.right *= amp * mode_gain;
        }

        let noise_hz = mat.noise_hz * octaves(pitch, 1.5) * octaves(size, -1.5);
        let noise_t60 =
            (mat.noise_t60 * time_mul.sqrt() * lerp(0.7, mat.grit_stretch, grit)).min(1.0);
        let debris_t60 = (mat.debris_t60 * time_mul).clamp(0.03, 2.0);
        let thud_t60 = (mat.thud_t60 * octaves(size, 1.5) * octaves(decay, 1.5)).min(0.4);
        let thud_hz = mat.thud_hz * octaves(size, -1.0) * octaves(pitch, 0.7);
        let sine_t60 = (0.16 * octaves(size, 2.0) * octaves(decay, 2.0)).min(1.0);

        let second_hit = mat
            .second_hit
            .then(|| lerp(0.06, 0.13, size) * lerp(0.85, 1.15, rng.unipolar()));

        let hit_tail = noise_t60
            .max(debris_t60 * grit.sqrt())
            .max(if mat.sine > 0.0 { sine_t60 } else { thud_t60 });
        let seconds =
            (mode_t60.max(hit_tail + second_hit.unwrap_or(0.0)) * 1.2).clamp(0.05, MAX_SECONDS);

        let filter = Svf::new(noise_hz * lerp(0.6, 1.5, intensity), 0.6, sample_rate);
        let chip_hz = mat.chip_hz * octaves(pitch, 1.0) * octaves(size, -1.0);
        let chip_filter = Svf::new(chip_hz, CHIP_Q, sample_rate);
        Self {
            sample_rate,
            position: 0,
            length: (seconds * sample_rate) as u32,
            fade_out: (FADE_OUT_SECONDS * sample_rate) as u32,
            modes,
            rng,
            filters: [filter.clone(), filter],
            // White noise spreads over the whole band, so a higher rate leaves less of
            // it in the audible part. The levels were tuned at 48 kHz.
            noise_level: mat.noise * lerp(0.35, 1.5, grit) * 2.0 * (sample_rate / 48_000.0).sqrt(),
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
            sine_level: mat.sine * lerp(0.5, 1.4, size),
            sine_env: 1.0,
            sine_decay: decay_coef(sine_t60, sample_rate),
            sine_hz: 62.0 * octaves(pitch, 1.0) * octaves(size, -1.0),
            sine_phase: 0.0,
            sine_sweep: 1.0,
            sine_sweep_decay: decay_coef(0.06, sample_rate),
            debris_rng,
            thud_rng: Rng::new(patch.seed ^ 0x7468_7564),
            thud: Svf::new(thud_hz, 0.7, sample_rate),
            muffler: mat
                .muffled
                .then(|| Svf::new(thud_hz * 1.5, 0.7, sample_rate)),
            // Undoes the energy the low-pass removes from white noise.
            thud_level: mat.thud * lerp(0.5, 1.6, size) * (sample_rate / thud_hz).sqrt(),
            thud_env: 1.0,
            thud_smooth: 0.0,
            thud_decay: decay_coef(thud_t60, sample_rate),
            thud_attack: 1.0 - decay_coef(lerp(0.02, 0.006, intensity), sample_rate),
            chips: [chip_filter.clone(), chip_filter],
            chip_chance: mat.chip_rate * grit / sample_rate,
            chip_level: mat.chips * lerp(0.3, 1.0, grit),
            chip_hz,
            second_hit_at: second_hit.map(|s| (s * sample_rate) as u32),
            second_noise_hz: noise_hz * lerp(0.6, 1.5, intensity) * 1.6,
            drive: (lerp(1.0, 2.0, intensity) + 3.0 * grit * grit) * mat.drive,
            level: lerp(mat.softest, 0.95, intensity),
            attack: 1.0
                / (mat.contact * lerp(2.0, 0.7, intensity) * octaves(size, 1.0) * sample_rate)
                    .max(1.0),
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
        let chips = self.next_chips();
        let thud = self.next_thud();
        self.noise_env = flush(self.noise_env * self.noise_decay);
        self.debris_env = flush(self.debris_env * self.debris_decay);

        let sine = (TAU * self.sine_phase).sin() * self.sine_env * self.sine_level;
        self.sine_phase += self.sine_hz * (1.0 + 2.0 * self.sine_sweep) / self.sample_rate;
        self.sine_phase -= self.sine_phase.floor();
        self.sine_env = flush(self.sine_env * self.sine_decay);
        self.sine_sweep = flush(self.sine_sweep * self.sine_sweep_decay);

        let remaining = self.length - self.position - 1;
        let fade = (remaining as f32 / self.fade_out as f32).min(1.0);
        self.position += 1;

        let onset = (self.position as f32 * self.attack).min(1.0);
        let gain = self.level * fade * onset * onset;
        [
            ((left + noise[0] + chips[0] + thud + sine) * self.drive).tanh() * gain,
            ((right + noise[1] + chips[1] + thud + sine) * self.drive).tanh() * gain,
        ]
    }

    /// Loose fragments: short ticks at random times, pitches and positions.
    #[inline]
    fn next_chips(&mut self) -> [f32; 2] {
        let mut hit = [0.0_f32; 2];
        // Always drawn, so another chip never reshuffles the ones after it.
        let [chance, hz, size, pan] = std::array::from_fn(|_| self.debris_rng.unipolar());
        if chance < self.chip_chance * self.debris_env {
            let hz = self.chip_hz * octaves(hz, 2.0);
            // Cubed, so a few fragments stand out from many small ones.
            let size = size.powi(3) * self.debris_env.sqrt();
            let pan = lerp(0.2, 0.8, pan);
            // A higher filter passes more of an impulse: keep chips level.
            let amp = self.chip_level * size * self.sample_rate / (hz * 3.0);
            hit = [amp * (1.0 - pan), amp * pan];
            for filter in &mut self.chips {
                filter.set(hz, CHIP_Q, self.sample_rate);
            }
        }
        let [left, right] = &mut self.chips;
        [left.process(hit[0]).band, right.process(hit[1]).band]
    }

    #[inline]
    fn next_thud(&mut self) -> f32 {
        self.thud_smooth =
            flush(self.thud_smooth + self.thud_attack * (self.thud_env - self.thud_smooth));
        self.thud_env = flush(self.thud_env * self.thud_decay);
        let white = self.thud_rng.bipolar();
        let thud = self.thud.process(white * self.thud_smooth).band * self.thud_level;
        match &mut self.muffler {
            Some(filter) => filter.process(thud).low,
            None => thud,
        }
    }

    /// The toe: brighter and lighter than the heel, with less weight behind it.
    /// Envelopes only ever rise here, so nothing jumps down and clicks.
    fn start_second_hit(&mut self) {
        self.noise_env = self.noise_env.max(0.45);
        self.debris_env = self.debris_env.max(0.5);
        self.thud_env = self.thud_env.max(0.25);
        // The sole rolls onto the ground, so its scuff swells instead of striking.
        self.noise_attack = 1.0 - decay_coef(0.03, self.sample_rate);
        for filter in &mut self.filters {
            filter.set(self.second_noise_hz, 0.6, self.sample_rate);
        }
    }
}
