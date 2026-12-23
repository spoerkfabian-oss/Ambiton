//! Small allocation-free DSP building blocks.

use std::f32::consts::PI;

/// Values below this are flushed to zero to avoid slow denormal arithmetic.
const DENORMAL_FLOOR: f32 = 1.0e-15;

#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < DENORMAL_FLOOR { 0.0 } else { x }
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Maps a 0..1 control to a multiplier spanning `octaves`, with 0.5 mapping to 1.
#[inline]
pub fn octaves(control: f32, octaves: f32) -> f32 {
    ((control - 0.5) * octaves).exp2()
}

/// Per-sample factor of an exponential decay that falls 60 dB in `seconds`.
#[inline]
pub fn decay_coef(seconds: f32, sample_rate: f32) -> f32 {
    // ln(0.001)
    (-6.907_755 / (seconds.max(1.0e-4) * sample_rate)).exp()
}

/// Seeded xorshift64* generator. Not cryptographic, but fast and reproducible.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        // One splitmix64 step, so that neighbouring seeds give unrelated streams.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        Self(if z == 0 { 0x9E37_79B9_7F4A_7C15 } else { z })
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform in `0.0..1.0`.
    #[inline]
    pub fn unipolar(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u32 << 24) as f32
    }

    /// Uniform in `-1.0..1.0`.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.unipolar() * 2.0 - 1.0
    }
}

/// Topology-preserving state-variable filter, stable up to just below Nyquist.
#[derive(Clone, Debug)]
pub struct Svf {
    k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: f32,
    ic2: f32,
}

pub struct SvfOut {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    pub fn new(hz: f32, q: f32, sample_rate: f32) -> Self {
        let mut svf = Self {
            k: 1.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            ic1: 0.0,
            ic2: 0.0,
        };
        svf.set(hz, q, sample_rate);
        svf
    }

    /// Changes the tuning and keeps the filter state.
    pub fn set(&mut self, hz: f32, q: f32, sample_rate: f32) {
        let g = (PI * hz.clamp(10.0, sample_rate * 0.45) / sample_rate).tan();
        self.k = 1.0 / q.max(0.1);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> SvfOut {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = flush(2.0 * v1 - self.ic1);
        self.ic2 = flush(2.0 * v2 - self.ic2);
        SvfOut {
            low: v2,
            // Scaled by k for unity gain at the centre frequency.
            band: v1 * self.k,
            high: x - v1 * self.k - v2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_reproducible_and_in_range() {
        let (mut a, mut b) = (Rng::new(7), Rng::new(7));
        for _ in 0..10_000 {
            let x = a.unipolar();
            assert_eq!(x, b.unipolar());
            assert!((0.0..1.0).contains(&x));
        }
        assert_ne!(Rng::new(7).next_u64(), Rng::new(8).next_u64());
    }

    #[test]
    fn decay_reaches_minus_60_db() {
        let c = decay_coef(0.5, 48_000.0);
        let end = (0..24_000).fold(1.0_f32, |v, _| v * c);
        assert!((end - 0.001).abs() < 1.0e-4, "{end}");
    }

    #[test]
    fn svf_lowpass_passes_dc_and_band_rejects_it() {
        let mut f = Svf::new(1_000.0, 0.7, 48_000.0);
        let mut out = f.process(1.0);
        for _ in 0..48_000 {
            out = f.process(1.0);
        }
        assert!((out.low - 1.0).abs() < 1.0e-3);
        assert!(out.band.abs() < 1.0e-3);
    }
}
