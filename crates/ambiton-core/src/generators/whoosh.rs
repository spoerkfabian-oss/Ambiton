//! Something moving quickly through air.
//!
//! The air around a moving object sheds vortices. Their frequency rises in
//! proportion to the speed and their loudness rises much faster than that, so a
//! whoosh is noise in a few bands whose centres and level follow one speed
//! curve. A large object gives low bands, a thin blade high ones, and its steel
//! sings along (see `NOTES.md`).

use crate::dsp::{Phasor, Rng, Svf, flush, lerp, octaves, pan_gains};
use crate::patch::{Param, Patch};
use crate::strike::{db, limit};

const BANDS: usize = 4;
/// Samples between updates of the filters, gains and position.
const CONTROL: u32 = 16;
const FADE_SECONDS: f32 = 0.004;
/// Share of the band frequency that remains when the object is slowest.
const SLOW_PITCH: f32 = 0.4;
/// Keeps at least this much of a panned sound in the far channel.
const WIDEST_PAN: f32 = 0.65;

#[derive(Clone, Copy)]
struct Band {
    hz: f32,
    q: f32,
    level: f32,
}

const fn band(hz: f32, q: f32, level: f32) -> Band {
    Band { hz, q, level }
}

struct Shape {
    seconds: f32,
    /// Where the object is fastest, as a share of the duration.
    peak_at: f32,
    /// Turbulence that flutters the level, in Hz.
    flutter_hz: f32,
    /// How strongly, next to the other shapes.
    flutter: f32,
    gain: f32,
    bands: [Band; BANDS],
}

const SWIPE: Shape = Shape {
    seconds: 0.3,
    peak_at: 0.45,
    flutter_hz: 90.0,
    flutter: 1.0,
    gain: 0.85,
    bands: [
        band(700.0, 1.1, -7.0),
        band(1_700.0, 1.3, 0.0),
        band(3_600.0, 1.2, -3.0),
        band(7_500.0, 0.8, -12.0),
    ],
};

/// A thin edge moves little air, so there is no low band: that would be a stick.
const SWORD: Shape = Shape {
    seconds: 0.3,
    peak_at: 0.42,
    flutter_hz: 140.0,
    flutter: 0.6,
    gain: 0.75,
    bands: [
        band(2_300.0, 1.6, -9.0),
        band(4_200.0, 1.2, -1.0),
        band(7_200.0, 1.1, 0.0),
        band(11_000.0, 0.8, -6.0),
    ],
};

const HEAVY: Shape = Shape {
    seconds: 0.95,
    peak_at: 0.5,
    flutter_hz: 28.0,
    flutter: 1.0,
    gain: 0.9,
    bands: [
        band(130.0, 1.3, -1.0),
        band(290.0, 1.8, 0.0),
        band(640.0, 1.4, -8.0),
        band(1_500.0, 0.8, -21.0),
    ],
};

/// Wide bands: narrow ones flutter by themselves, which sounds gritty.
const FLY_BY: Shape = Shape {
    seconds: 1.7,
    peak_at: 0.45,
    flutter_hz: 20.0,
    flutter: 0.3,
    gain: 0.75,
    bands: [
        band(210.0, 0.9, -5.0),
        band(560.0, 1.1, 0.0),
        band(1_250.0, 1.0, -5.0),
        band(3_200.0, 0.7, -16.0),
    ],
};

/// The steel of a blade: tones that swell with the swing and ring on. Their
/// ratios are those of a bar that vibrates freely, squeezed together.
const STEEL: [f32; STEEL_TONES] = [1.0, 1.46, 1.93, 2.52, 3.08, 3.71];
const STEEL_TONES: usize = 6;
const STEEL_HZ: f32 = 2_350.0;
const STEEL_SECONDS: f32 = 0.16;
const STEEL_LEVEL: f32 = 0.17;
/// Keeps the steel apart from the noise.
const STEEL_STREAM: u64 = 0x5354_4545;

/// Each tone is a slightly detuned pair, which makes it shimmer.
#[derive(Clone, Copy, Default)]
struct Tone {
    pair: [Phasor; 2],
    step: [f32; 2],
    gain: [f32; 2],
    /// Smoothed swell and fade.
    level: f32,
    seconds: f32,
}

struct Steel {
    tones: [Tone; STEEL_TONES],
    /// When the blade is fastest.
    peak: f32,
    smooth: f32,
}

impl Steel {
    fn new(patch: &Patch, peak: f32, sample_rate: f32) -> Self {
        let mut rng = Rng::new(patch.seed ^ STEEL_STREAM);
        let tone = octaves(patch.get(Param::Pitch), 1.4) * octaves(patch.get(Param::Size), -1.0);
        let long = octaves(patch.get(Param::Decay), 2.4) * octaves(patch.get(Param::Size), 0.8);
        let bright = patch.get(Param::Intensity) - 0.7;
        let tones = std::array::from_fn(|i| {
            let hz = STEEL_HZ * tone * STEEL[i] * (1.0 + 0.02 * rng.bipolar());
            let beat = lerp(4.0, 13.0, rng.unipolar());
            let audible = hz < 0.42 * sample_rate;
            let level = db((8.0 * bright - 2.0) * i as f32 + 3.0 * rng.bipolar());
            let sides = pan_gains(0.5 * rng.bipolar());
            Tone {
                pair: [Phasor::new(rng.unipolar()), Phasor::new(rng.unipolar())],
                step: [hz / sample_rate, (hz + beat) / sample_rate],
                gain: sides.map(|side| {
                    if audible {
                        STEEL_LEVEL * level * side
                    } else {
                        0.0
                    }
                }),
                level: 0.0,
                // High tones fade sooner.
                seconds: STEEL_SECONDS * long / STEEL[i].sqrt(),
            }
        });
        Self {
            tones,
            peak,
            smooth: 1.0 - (-1.0 / (0.004 * sample_rate)).exp(),
        }
    }

    /// Longest time the steel rings on after the peak: 55 dB down.
    fn tail(&self) -> f32 {
        6.3 * self.tones[0].seconds
    }

    #[inline]
    fn process(&mut self, t: f32) -> [f32; 2] {
        let swell = smooth(t / self.peak);
        let since_peak = (t - self.peak).max(0.0);
        let mut out = [0.0; 2];
        for tone in &mut self.tones {
            let target = swell * swell * (-since_peak / tone.seconds).exp();
            tone.level = flush(tone.level + self.smooth * (target - tone.level));
            let [a, b] = &mut tone.pair;
            let wave = (a.sine(tone.step[0]) + 0.7 * b.sine(tone.step[1])) * tone.level;
            out[0] += wave * tone.gain[0];
            out[1] += wave * tone.gain[1];
        }
        out
    }
}

/// How the object moves past the listener, at one moment.
struct Motion {
    /// 0 at rest, 1 at full speed.
    speed: f32,
    loudness: f32,
    doppler: f32,
    pan: f32,
}

enum Path {
    /// Speeds up, then slows down, while moving from one side to the other.
    Swing {
        rise: f32,
        fall: f32,
        exponent: f32,
        width: f32,
    },
    /// Past the listener in a straight line. The sound gets a little brighter
    /// near the closest point, on top of the Doppler shift. `before` and
    /// `after` are the times in which the distance changes noticeably.
    Pass {
        closest: f32,
        before: f32,
        after: f32,
        end: f32,
        mach: f32,
    },
}

impl Path {
    fn at(&self, t: f32) -> Motion {
        match *self {
            Self::Swing {
                rise,
                fall,
                exponent,
                width,
            } => {
                let x = if t < rise {
                    t / rise
                } else {
                    1.0 - (t - rise) / fall
                };
                let speed = smooth(x);
                let travelled = t / (rise + fall);
                Motion {
                    speed,
                    loudness: speed.powf(exponent),
                    doppler: 1.0,
                    pan: width * (2.0 * travelled - 1.0).clamp(-1.0, 1.0),
                }
            }
            Self::Pass {
                closest,
                before,
                after,
                end,
                mach,
            } => {
                let u = (t - closest) / if t < closest { before } else { after };
                let distance = (1.0 + u * u).sqrt();
                let towards = u / distance;
                let edges =
                    smooth(t / (0.6 * closest)) * smooth((end - t) / (0.5 * (end - closest)));
                Motion {
                    speed: 0.7 + 0.3 / distance,
                    loudness: distance.powf(-1.7) * edges,
                    doppler: 1.0 / (1.0 + mach * towards),
                    pan: WIDEST_PAN * towards,
                }
            }
        }
    }
}

/// Eases from 0 to 1 over `x` in 0..1.
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

pub struct Whoosh {
    position: u32,
    length: u32,
    fade: f32,
    sample_rate: f32,
    rng: Rng,
    path: Path,
    /// Seeded tuning and level of each band.
    bands: [Band; BANDS],
    filters: [[Svf; BANDS]; 2],
    /// Gain per channel, moving by `gain_step` every sample.
    gain: [f32; 2],
    gain_step: [f32; 2],
    /// Mirrors the movement to the other side.
    direction: f32,
    flutter: Svf,
    flutter_gain: f32,
    flutter_depth: f32,
    noise_rate: f32,
    steel: Option<Steel>,
    level: f32,
}

impl Whoosh {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size);
        let decay = patch.get(Param::Decay);
        let grit = patch.get(Param::Grit);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        // Same order as `Category::variants`.
        let shape = match patch.variant {
            0 => &SWIPE,
            1 => &SWORD,
            2 => &HEAVY,
            _ => &FLY_BY,
        };
        let tone = octaves(pitch, 2.0) * octaves(size, -1.2) * octaves(intensity, 0.7);
        let seconds = shape.seconds * octaves(size, 1.3) * lerp(0.93, 1.07, rng.unipolar());
        // Decay mostly stretches the way out.
        let rise = seconds * shape.peak_at * octaves(decay, 0.4);
        let fall = seconds * (1.0 - shape.peak_at) * octaves(decay, 2.2);
        let direction = if rng.bipolar() < 0.0 { -1.0 } else { 1.0 };

        let bands = std::array::from_fn(|i| {
            let b = shape.bands[i];
            let hz = b.hz * tone * (1.0 + 0.07 * rng.bipolar());
            // The top band brightens with a harder swing and a rougher surface.
            let extra = if i == BANDS - 1 {
                14.0 * (grit - 0.4) + 10.0 * (intensity - 0.7)
            } else {
                0.0
            };
            // A narrower band lets less noise through, so it gets more gain.
            let level = db(b.level + extra + 1.5 * rng.bipolar()) * (b.q * 1_000.0 / b.hz).sqrt();
            band(hz, b.q, level)
        });

        let is_pass = patch.variant >= 3;
        let path = if is_pass {
            let sharpness = lerp(1.35, 0.8, intensity);
            Path::Pass {
                closest: rise,
                before: 0.28 * rise * sharpness,
                after: 0.22 * fall * sharpness,
                end: rise + fall,
                mach: lerp(0.05, 0.14, intensity),
            }
        } else {
            Path::Swing {
                rise,
                fall,
                exponent: lerp(1.6, 3.0, intensity),
                width: 0.5,
            }
        };
        let filters = std::array::from_fn(|_| {
            std::array::from_fn(|i| Svf::new(bands[i].hz * SLOW_PITCH, bands[i].q, sample_rate))
        });

        let steel = (patch.variant == 1).then(|| Steel::new(patch, rise, sample_rate));
        let end = steel
            .as_ref()
            .map_or(rise + fall, |s| (rise + fall).max(rise + s.tail()));
        Self {
            position: 0,
            length: (end * sample_rate) as u32,
            fade: FADE_SECONDS * sample_rate,
            sample_rate,
            path,
            bands,
            filters,
            gain: [0.0; 2],
            gain_step: [0.0; 2],
            direction,
            flutter: Svf::new(shape.flutter_hz, 0.7, sample_rate),
            // Brings the filtered noise back to a spread of about 1.
            flutter_gain: (sample_rate / shape.flutter_hz).sqrt(),
            flutter_depth: shape.flutter * (1.1 * grit * grit + 0.12),
            // Keeps the noise level in the audible band the same at any rate.
            noise_rate: (sample_rate / 48_000.0).sqrt(),
            steel,
            level: shape.gain * lerp(0.6, 1.12, intensity),
            rng,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.position >= self.length
    }

    /// Retunes the bands and aims the gains at where the object will be.
    fn update(&mut self) {
        let ahead = (self.position + CONTROL) as f32 / self.sample_rate;
        let motion = self.path.at(ahead);
        let pitch = lerp(SLOW_PITCH, 1.0, motion.speed) * motion.doppler;
        for channel in &mut self.filters {
            for (filter, band) in channel.iter_mut().zip(&self.bands) {
                filter.set(band.hz * pitch, band.q, self.sample_rate);
            }
        }
        let sides = pan_gains(self.direction * motion.pan);
        for (i, side) in sides.iter().enumerate() {
            let target = motion.loudness * side;
            self.gain_step[i] = (target - self.gain[i]) / CONTROL as f32;
        }
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.is_finished() {
            return [0.0; 2];
        }
        if self.position.is_multiple_of(CONTROL) {
            self.update();
        }
        let uneven = self.flutter.process(self.rng.bipolar()).low * self.flutter_gain;
        let turbulence = (1.0 + self.flutter_depth * uneven).clamp(0.0, 2.5);
        // Mostly shared noise, so that the channels survive a mono mixdown.
        let shared = 0.85 * self.rng.bipolar();
        let remaining = (self.length - self.position - 1) as f32;
        let edge = (remaining / self.fade).min(1.0);

        let steel = match &mut self.steel {
            Some(steel) => steel.process(self.position as f32 / self.sample_rate),
            None => [0.0; 2],
        };

        let mut out = [0.0; 2];
        for (i, channel) in self.filters.iter_mut().enumerate() {
            let noise = (shared + 0.4 * self.rng.bipolar()) * self.noise_rate;
            let mut sum = 0.0;
            for (filter, band) in channel.iter_mut().zip(&self.bands) {
                sum += filter.process(noise).band * band.level;
            }
            self.gain[i] = flush(self.gain[i] + self.gain_step[i]);
            out[i] = limit((sum * self.gain[i] * turbulence + steel[i]) * edge * self.level);
        }
        self.position += 1;
        out
    }
}
