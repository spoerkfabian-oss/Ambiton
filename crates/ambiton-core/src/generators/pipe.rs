//! A pipe that is open at one end, for sounds that echo inside it.

use crate::dsp::{Svf, flush, lerp};

/// A pipe that sends every pulse back from its open end, upside down.
pub struct Pipe<const N: usize> {
    history: [f32; N],
    position: usize,
    /// In samples. Moves by `step` every sample, so that a slider bends the
    /// sound instead of tearing it.
    delay: f32,
    step: f32,
    /// Walls and open end swallow the high part of the reflection.
    damping: Svf,
}

impl<const N: usize> Pipe<N> {
    /// The reflection loses what lies above `damping_hz`.
    pub fn new(damping_hz: f32, sample_rate: f32) -> Self {
        Self {
            history: [0.0; N],
            position: 0,
            delay: 0.0,
            step: 0.0,
            damping: Svf::new(damping_hz, 0.6, sample_rate),
        }
    }

    /// Reaches a new length, in samples, within the next `samples`.
    pub fn aim(&mut self, delay: f32, samples: u32) {
        let delay = delay.clamp(1.0, (N - 3) as f32);
        if self.delay == 0.0 {
            self.delay = delay;
        }
        self.step = (delay - self.delay) / samples as f32;
    }

    #[inline]
    pub fn process(&mut self, x: f32, reflection: f32) -> f32 {
        self.delay += self.step;
        let whole = self.delay as usize;
        let back = |samples: usize| self.history[(self.position + 2 * N - samples) % N];
        let echo = lerp(back(whole), back(whole + 1), self.delay - whole as f32);
        let out = flush(x - reflection * self.damping.process(echo).low);
        self.history[self.position] = out;
        self.position = (self.position + 1) % N;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pulse_comes_back_upside_down_after_the_length_of_the_pipe() {
        let mut pipe = Pipe::<256>::new(5_000.0, 48_000.0);
        pipe.aim(100.0, 16);
        let out: Vec<_> = (0..200)
            .map(|i| pipe.process(if i == 0 { 1.0 } else { 0.0 }, 0.5))
            .collect();
        assert_eq!(out[0], 1.0);
        assert!(out[1..100].iter().all(|&v| v == 0.0));
        let echo: f32 = out[100..160].iter().sum();
        assert!((-0.55..-0.45).contains(&echo), "{echo}");
    }
}
