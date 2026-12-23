//! Building blocks for objects that hit each other: the force of a contact, a
//! body that resonates when pushed, and the first echoes from the surroundings.

use crate::dsp::{Rng, Svf, flush, lerp};
use std::f32::consts::{FRAC_PI_4, PI, TAU};

/// The force while two objects touch: a smooth hump, longer for softer contacts.
/// Its area is always 1, so softness changes the colour of a hit, not its weight.
#[derive(Clone, Copy, Default)]
pub struct Contact {
    phase: f32,
    step: f32,
    strength: f32,
}

impl Contact {
    pub fn new(seconds: f32, strength: f32, sample_rate: f32) -> Self {
        Self {
            phase: 0.0,
            // Shorter than three samples would no longer be a hump.
            step: 1.0 / (seconds * sample_rate).max(3.0),
            strength,
        }
    }

    /// The force for the next sample, and how fast it changes, scaled to ±1.
    #[inline]
    pub fn next_force(&mut self) -> (f32, f32) {
        if self.strength == 0.0 || self.phase >= 1.0 {
            return (0.0, 0.0);
        }
        self.phase += self.step;
        let (sin, cos) = (TAU * self.phase.min(1.0)).sin_cos();
        (self.strength * self.step * (1.0 - cos), self.strength * sin)
    }
}

#[derive(Clone, Copy, Default)]
struct Mode {
    x: f32,
    y: f32,
    cos: f32,
    sin: f32,
    push: f32,
    left: f32,
    right: f32,
}

/// Damped resonances that sound only while and after something pushes them.
pub struct Body<const N: usize>([Mode; N]);

impl<const N: usize> Body<N> {
    pub fn silent() -> Self {
        Self([Mode::default(); N])
    }

    /// `seconds` is the time in which the mode fades to about a third. `pan`
    /// runs from -1 to 1.
    pub fn set(&mut self, i: usize, hz: f32, seconds: f32, gain: f32, pan: f32, sample_rate: f32) {
        // Modes the sample rate cannot carry stay silent.
        if let Some(mode) = self.0.get_mut(i)
            && hz < sample_rate * 0.45
        {
            let radius = (-1.0 / (seconds.max(1.0e-4) * sample_rate)).exp();
            let (sin, cos) = (TAU * hz / sample_rate).sin_cos();
            let angle = FRAC_PI_4 * (1.0 + pan);
            *mode = Mode {
                cos: cos * radius,
                sin: sin * radius,
                push: 1.0,
                left: gain * angle.cos(),
                right: gain * angle.sin(),
                ..Mode::default()
            };
        }
    }

    /// Hitting another spot excites every mode by a different amount.
    pub fn move_strike_point(&mut self, rng: &mut Rng) {
        for mode in &mut self.0 {
            mode.push =
                lerp(0.3, 1.0, rng.unipolar()) * if rng.bipolar() < 0.0 { -1.0 } else { 1.0 };
        }
    }

    #[inline]
    pub fn process(&mut self, force: f32) -> [f32; 2] {
        let mut out = [0.0; 2];
        for m in &mut self.0 {
            let x = m.x * m.cos - m.y * m.sin + force * m.push;
            let y = m.x * m.sin + m.y * m.cos;
            m.x = flush(x);
            m.y = flush(y);
            out[0] += y * m.left;
            out[1] += y * m.right;
        }
        out
    }
}

/// Longest echo in samples: 30 ms at 192 kHz, rounded up to a power of two.
const HISTORY: usize = 8_192;
const TAPS: usize = 6;
/// Dry synthetic hits sound like they happen nowhere. A few quiet early echoes
/// put them near a floor and a wall without adding an audible reverb tail.
const FIRST_ECHO_SECONDS: f32 = 0.004;
pub const LAST_ECHO_SECONDS: f32 = 0.030;

pub struct Echoes {
    history: [f32; HISTORY],
    position: usize,
    damping: Svf,
    /// Delay in samples, left and right gain.
    taps: [(usize, f32, f32); TAPS],
}

impl Echoes {
    pub fn new(rng: &mut Rng, sample_rate: f32) -> Self {
        let taps = std::array::from_fn(|i| {
            let t = (i as f32 + lerp(0.2, 0.8, rng.unipolar())) / TAPS as f32;
            let seconds = lerp(FIRST_ECHO_SECONDS, LAST_ECHO_SECONDS, t);
            // -13 dB for the first echo down to -24 dB for the last.
            let gain = 0.22 * (-1.3 * t).exp();
            let angle = FRAC_PI_4 * (1.0 + 0.8 * rng.bipolar());
            let delay = ((seconds * sample_rate) as usize).clamp(1, HISTORY - 1);
            (delay, gain * angle.cos(), gain * angle.sin())
        });
        Self {
            history: [0.0; HISTORY],
            position: 0,
            damping: Svf::new(4_500.0, 0.6, sample_rate),
            taps,
        }
    }

    /// Returns the dry sound plus its echoes.
    #[inline]
    pub fn process(&mut self, [left, right]: [f32; 2]) -> [f32; 2] {
        self.position = (self.position + 1) % HISTORY;
        self.history[self.position] = self.damping.process(0.5 * (left + right)).low;
        let mut out = [left, right];
        for &(delay, l, r) in &self.taps {
            let echo = self.history[(self.position + HISTORY - delay) % HISTORY];
            out[0] += echo * l;
            out[1] += echo * r;
        }
        out
    }
}

/// Leaves everything up to 0.6 untouched and bends only louder peaks, always
/// staying below 1. Constant saturation is what makes hits sound like game punches.
#[inline]
pub fn limit(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    let over = x.abs() - KNEE;
    if over <= 0.0 {
        x
    } else {
        x.signum() * (KNEE + (0.97 - KNEE) * (over / (0.97 - KNEE)).tanh())
    }
}

/// A smooth swell from 0 to 1 and back over `x` in 0..1. Larger `late` moves the
/// peak towards the end, larger `early` towards the start.
#[inline]
pub fn swell(x: f32, late: i32, early: i32) -> f32 {
    if !(0.0..1.0).contains(&x) {
        return 0.0;
    }
    let (a, b) = (late as f32, early as f32);
    let peak = a / (a + b);
    (x / peak).powi(late) * ((1.0 - x) / (1.0 - peak)).powi(early)
}

/// Gain for a level in decibels.
pub fn db(level: f32) -> f32 {
    10.0_f32.powf(level / 20.0)
}

/// Fade time for a mode with quality `q`, as in real materials: high modes die
/// faster. `longest` caps the low ones.
pub fn fade_seconds(hz: f32, q: f32, longest: f32) -> f32 {
    (q / (PI * hz)).min(longest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contact_has_the_same_weight_however_long_it_is() {
        for seconds in [0.0001, 0.001, 0.02] {
            let mut contact = Contact::new(seconds, 1.0, 48_000.0);
            let area: f32 = (0..2_000).map(|_| contact.next_force().0).sum();
            assert!((area - 1.0).abs() < 0.02, "{seconds}: {area}");
        }
    }

    #[test]
    fn a_softer_contact_excites_high_modes_less() {
        let loudness = |seconds: f32| {
            let mut body = Body::<1>::silent();
            body.set(0, 3_000.0, 0.01, 1.0, 0.0, 48_000.0);
            let mut contact = Contact::new(seconds, 1.0, 48_000.0);
            (0..2_000)
                .map(|_| body.process(contact.next_force().0)[0].abs())
                .fold(0.0, f32::max)
        };
        assert!(loudness(0.0001) > 10.0 * loudness(0.002));
    }

    #[test]
    fn the_limiter_is_clean_below_its_knee_and_never_reaches_one() {
        assert_eq!(limit(0.5), 0.5);
        assert_eq!(limit(-0.6), -0.6);
        assert!(limit(0.61) < 0.61 && limit(0.61) > 0.6);
        assert!(limit(1.0e6) < 1.0 && limit(-1.0e6) > -1.0);
    }

    #[test]
    fn a_swell_peaks_at_one_and_is_silent_outside() {
        let peak = (0..1_000)
            .map(|i| swell(i as f32 / 1_000.0, 3, 2))
            .fold(0.0, f32::max);
        assert!((peak - 1.0).abs() < 1.0e-3);
        assert_eq!(swell(0.0, 1, 4), 0.0);
        assert_eq!(swell(1.0, 1, 4), 0.0);
        assert_eq!(swell(-0.1, 2, 2), 0.0);
    }
}
