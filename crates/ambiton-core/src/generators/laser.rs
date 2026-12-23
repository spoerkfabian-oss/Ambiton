//! Science fiction weapons and devices.
//!
//! Sines and FM are kept below Nyquist by limiting their depth; pulses and
//! sawtooths are corrected with polyBLEP (see `dsp::Phasor`).

use crate::dsp::{Phasor, Rng, Svf, flush, lerp, octaves, pan_gains};
use crate::patch::{Param, Patch};
use crate::strike::{Echoes, LAST_ECHO_SECONDS, limit, swell};

const CONTROL: u32 = 16;
const FADE_SECONDS: f32 = 0.006;
const ATTACK_SECONDS: f32 = 0.0015;
/// Short stretches of constant pitch that make up a zap. Enough for the longest,
/// so that the pattern does not start again.
const SEGMENTS: usize = 80;
/// Keeps a jump between segments from clicking.
const SEGMENT_SMOOTH_SECONDS: f32 = 0.000_7;
const SHIMMERS: usize = 6;
/// How often per second sparks and crackle can change.
const CRACKLE_HZ: f32 = 300.0;
/// Higher than this, a sweep turns into a thin whistle.
const HIGHEST_HZ: f32 = 6_000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Laser,
    Blaster,
    Charge,
    Zap,
    Teleport,
}

#[derive(Clone, Copy, Default)]
struct Segment {
    /// Length in samples.
    length: u32,
    pitch: f32,
    ratio: f32,
    level: f32,
}

#[derive(Clone, Copy, Default)]
struct Shimmer {
    ratio: f32,
    carrier: Phasor,
    wobble: Phasor,
    wobble_step: f32,
    gain: [f32; 2],
}

pub struct Laser {
    kind: Kind,
    position: u32,
    length: u32,
    sample_rate: f32,
    rng: Rng,
    tone: f32,
    grit: f32,
    intensity: f32,
    fade: f32,
    attack: f32,
    level: f32,
    noise_rate: f32,

    /// One per channel, slightly detuned.
    carrier: [Phasor; 2],
    modulator: Phasor,
    second: Phasor,
    wobble: Phasor,
    filters: [Svf; 2],
    noise_filters: [Svf; 2],
    crackle: Svf,
    segments: [Segment; SEGMENTS],
    segment: usize,
    segment_end: u32,
    /// Level of the segment, smoothed.
    segment_level: f32,
    segment_coef: f32,
    shimmers: [Shimmer; SHIMMERS],
    echoes: Option<Echoes>,
}

impl Laser {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size);
        let decay = patch.get(Param::Decay);
        let grit = patch.get(Param::Grit);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        // Same order as `Category::variants`.
        let (kind, seconds, gain) = match patch.variant {
            0 => (Kind::Laser, 0.34, 0.5),
            1 => (Kind::Blaster, 0.36, 0.34),
            2 => (Kind::Charge, 0.95, 0.42),
            3 => (Kind::Zap, 0.4, 0.75),
            _ => (Kind::Teleport, 1.2, 0.85),
        };
        let tone = octaves(pitch, 2.0) * octaves(size, -1.1) * (1.0 + 0.04 * rng.bipolar());
        let stretch = octaves(size, 1.2) * lerp(0.95, 1.05, rng.unipolar());
        let seconds = seconds * stretch * octaves(decay, 2.0);

        let segments = std::array::from_fn(|_| Segment {
            length: (lerp(0.004, 0.022, rng.unipolar()) * stretch * sample_rate) as u32 + 1,
            pitch: (2.4 * rng.bipolar()).exp2().sqrt(),
            ratio: lerp(0.4, 2.8, rng.unipolar()),
            level: lerp(0.15, 1.0, rng.unipolar()),
        });
        let shimmers = std::array::from_fn(|i| {
            let ratio = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0][i] * (1.0 + 0.012 * rng.bipolar());
            let side = if i % 2 == 0 { -1.0 } else { 1.0 };
            let [left, right] = pan_gains(side * 0.55 * rng.unipolar());
            // Upper partials grow with intensity.
            let level = lerp(0.3, 1.2, intensity).powi(i as i32);
            Shimmer {
                ratio,
                carrier: Phasor::new(rng.unipolar()),
                wobble: Phasor::new(rng.unipolar()),
                wobble_step: lerp(7.0, 21.0, rng.unipolar()) / sample_rate,
                gain: [level * left, level * right],
            }
        });
        let echoes = Echoes::new(&mut rng, sample_rate);
        let tail = if kind == Kind::Blaster {
            LAST_ECHO_SECONDS
        } else {
            0.0
        };
        let filter = Svf::new(1_000.0, 0.8, sample_rate);
        let noise_filter = Svf::new(2_000.0, 1.0, sample_rate);

        Self {
            kind,
            position: 0,
            length: ((seconds + tail) * sample_rate) as u32,
            sample_rate,
            tone,
            grit,
            intensity,
            fade: FADE_SECONDS * sample_rate,
            attack: ATTACK_SECONDS * sample_rate,
            level: gain * lerp(0.4, 1.15, intensity),
            noise_rate: (sample_rate / 48_000.0).sqrt(),
            carrier: [Phasor::default(); 2],
            modulator: Phasor::default(),
            second: Phasor::default(),
            wobble: Phasor::default(),
            filters: [filter.clone(), filter],
            noise_filters: [noise_filter.clone(), noise_filter],
            crackle: Svf::new(CRACKLE_HZ, 0.7, sample_rate),
            segments,
            segment: 0,
            segment_end: segments[0].length,
            segment_level: segments[0].level,
            segment_coef: 1.0 - (-1.0 / (SEGMENT_SMOOTH_SECONDS * sample_rate)).exp(),
            shimmers,
            echoes: (kind == Kind::Blaster).then_some(echoes),
            rng,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.position >= self.length
    }

    /// Sine with frequency modulation, as deep as asked but never so deep that
    /// its sidebands would pass Nyquist. Returns one sample per channel.
    #[inline]
    fn fm(&mut self, hz: f32, ratio: f32, index: f32, spread: f32) -> [f32; 2] {
        let hz = hz.min(0.4 * self.sample_rate);
        let mod_hz = hz * ratio;
        let room = ((0.45 * self.sample_rate - hz) / mod_hz.max(1.0) - 1.0).max(0.0);
        let shift = self.modulator.sine(mod_hz / self.sample_rate) * index.min(room)
            / std::f32::consts::TAU;
        let mut out = [0.0; 2];
        for (i, carrier) in self.carrier.iter_mut().enumerate() {
            let detune = 1.0 + if i == 0 { -spread } else { spread };
            let phase = carrier.advance(hz * detune / self.sample_rate);
            out[i] = (std::f32::consts::TAU * (phase + shift)).sin();
        }
        out
    }

    /// Independent noise on both sides, with a shared part for mono.
    #[inline]
    fn noise(&mut self) -> [f32; 2] {
        let shared = 0.85 * self.rng.bipolar();
        let left = shared + 0.4 * self.rng.bipolar();
        let right = shared + 0.4 * self.rng.bipolar();
        [left * self.noise_rate, right * self.noise_rate]
    }

    /// Slow random bursts with a spread of about 1 at any sample rate.
    #[inline]
    fn uneven(&mut self, noise: f32) -> f32 {
        self.crackle.process(noise).low * (48_000.0 / CRACKLE_HZ).sqrt()
    }

    /// A falling sweep: fast at first, then settling.
    fn laser(&mut self, x: f32, noise: [f32; 2]) -> [f32; 2] {
        let start = (2_700.0 * self.tone * octaves(self.intensity, 0.8)).min(HIGHEST_HZ);
        let end = 240.0 * self.tone;
        let hz = end + (start - end) * (-4.2 * x).exp();
        let sweep = self.fm(hz, 1.5, 0.3 + 4.0 * self.grit * self.grit, 0.001);
        let body = self.second.pulse(0.5 * hz / self.sample_rate, 0.3);
        let envelope = (-3.0 * x).exp();
        std::array::from_fn(|i| {
            envelope * (0.8 * sweep[i] + 0.3 * body + 0.3 * self.grit * self.grit * noise[i])
        })
    }

    /// A shot: a burst of noise and a buzzing drop.
    fn blaster(&mut self, x: f32, noise: [f32; 2]) -> [f32; 2] {
        if self.position.is_multiple_of(CONTROL) {
            let burst = self.tone * (350.0 + 2_600.0 * (-9.0 * x).exp());
            let open = self.tone * (600.0 + 5_000.0 * self.intensity * (-5.0 * x).exp());
            for filter in &mut self.noise_filters {
                filter.set(burst, 0.9, self.sample_rate);
            }
            for filter in &mut self.filters {
                filter.set(open, 1.6, self.sample_rate);
            }
        }
        let hz = self.tone * (110.0 + 800.0 * (-11.0 * x).exp());
        let buzz = self
            .second
            .pulse(hz / self.sample_rate, 0.5 - 0.3 * self.grit);
        let uneven = self.uneven(noise[0]);
        let crackle = 1.0 + self.grit * (uneven * uneven - 1.0).min(3.0);
        let punch = (-11.0 * x).exp();
        let body = (-4.5 * x).exp();
        std::array::from_fn(|i| {
            let burst = self.noise_filters[i].process(noise[i]).band;
            let hiss = burst * (2.2 * punch + (0.25 + 1.4 * self.grit) * body) * crackle;
            self.filters[i].process(hiss + 0.55 * buzz * body).low
        })
    }

    /// Energy building up: rising pitch, rising level and a faster pulse.
    fn charge(&mut self, x: f32, noise: [f32; 2]) -> [f32; 2] {
        let rise = x.powf(1.4);
        let hz = 130.0 * self.tone * (rise * lerp(2.5, 3.7, self.intensity)).exp2();
        if self.position.is_multiple_of(CONTROL) {
            for filter in &mut self.filters {
                filter.set(hz * lerp(2.0, 6.0, self.intensity), 2.5, self.sample_rate);
            }
        }
        let wave = self.second.saw(hz / self.sample_rate);
        let whine = self.fm(hz * 2.0, 0.5, 2.0 * self.grit, 0.002);
        let pulse = self.wobble.sine((7.0 + 30.0 * rise) / self.sample_rate);
        let tremolo = 1.0 - lerp(0.3, 0.7, self.grit) * (0.5 + 0.5 * pulse);
        // Sparks come more often as the charge fills.
        let sparks = self.grit * self.grit * rise * (self.uneven(noise[0]).abs() - 1.6).max(0.0);
        // Swells to the end, then lets go within the last twentieth.
        let envelope = (0.12 + 0.88 * rise) * ((1.0 - x) / 0.05).min(1.0) * (x / 0.04).min(1.0);
        std::array::from_fn(|i| {
            let tone = self.filters[i].process(wave + 0.4 * whine[i]).low;
            envelope * tremolo * (0.7 * tone + sparks * noise[i])
        })
    }

    /// Electricity jumping: irregular short stretches of buzz and crackle.
    fn zap(&mut self, x: f32, noise: [f32; 2]) -> [f32; 2] {
        if self.position >= self.segment_end {
            self.segment = (self.segment + 1) % SEGMENTS;
            self.segment_end += self.segments[self.segment].length;
        }
        let segment = self.segments[self.segment];
        let hz = 620.0 * self.tone * segment.pitch;
        let index = 1.0 + 6.0 * self.grit + 2.0 * self.intensity;
        let buzz = self.fm(hz, segment.ratio, index, 0.003);
        let rasp = self.second.pulse(0.25 * hz / self.sample_rate, 0.12);
        if self.position.is_multiple_of(CONTROL) {
            for filter in &mut self.noise_filters {
                filter.set(hz * 4.0, 1.5, self.sample_rate);
            }
        }
        self.segment_level =
            flush(self.segment_level + self.segment_coef * (segment.level - self.segment_level));
        let envelope = (-2.2 * x).exp() * self.segment_level;
        let spit = (0.2 + 1.5 * self.grit) * (self.uneven(noise[0]).abs() - 0.8).clamp(0.0, 1.5);
        std::array::from_fn(|i| {
            let crackle = self.noise_filters[i].process(noise[i]).band;
            envelope * (0.6 * buzz[i] + 0.4 * rasp + spit * crackle)
        })
    }

    /// A chord of wobbling partials that glides upward through rushing air.
    fn teleport(&mut self, x: f32, noise: [f32; 2]) -> [f32; 2] {
        let glide = (1.4 * x * x).exp2();
        let base = 330.0 * self.tone * glide;
        if self.position.is_multiple_of(CONTROL) {
            for filter in &mut self.noise_filters {
                filter.set(base * 5.0, 4.0, self.sample_rate);
            }
        }
        let shift =
            self.modulator.sine(1.41 * base / self.sample_rate) * 0.4 * self.grit * self.grit;
        let mut chord = [0.0; 2];
        for s in &mut self.shimmers {
            let hz = base * s.ratio;
            let beat = 0.5 + 0.5 * s.wobble.sine(s.wobble_step * (1.0 + 1.5 * x));
            let phase = s.carrier.advance(hz / self.sample_rate);
            // Fades out before the partial or its modulation reaches Nyquist.
            let top = hz + 6.0 * self.grit * base;
            let room =
                ((0.45 * self.sample_rate - top) / (0.05 * self.sample_rate)).clamp(0.0, 1.0);
            let wave = (std::f32::consts::TAU * (phase + shift)).sin() * beat * beat * room;
            chord[0] += wave * s.gain[0];
            chord[1] += wave * s.gain[1];
        }
        let envelope = swell(x, 2, 2);
        std::array::from_fn(|i| {
            let air = self.noise_filters[i].process(noise[i]).band;
            envelope * (0.35 * chord[i] + (0.25 + 1.2 * self.grit) * air)
        })
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.is_finished() {
            return [0.0; 2];
        }
        let tail = if self.echoes.is_some() {
            LAST_ECHO_SECONDS * self.sample_rate
        } else {
            0.0
        };
        // The position within the sound itself, without the echo tail.
        let x = (self.position as f32 / (self.length as f32 - tail).max(1.0)).min(1.0);
        let noise = self.noise();
        let mut out = match self.kind {
            Kind::Laser => self.laser(x, noise),
            Kind::Blaster => self.blaster(x, noise),
            Kind::Charge => self.charge(x, noise),
            Kind::Zap => self.zap(x, noise),
            Kind::Teleport => self.teleport(x, noise),
        };
        let start = (self.position as f32 / self.attack).min(1.0);
        out = out.map(|v| flush(v * start * self.level));
        if let Some(echoes) = &mut self.echoes {
            out = echoes.process(out);
        }
        let remaining = (self.length - self.position - 1) as f32;
        let end = (remaining / self.fade).min(1.0);
        self.position += 1;
        out.map(|v| limit(v * end))
    }
}
