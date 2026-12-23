//! Combustion engines that run until they are stopped.
//!
//! An engine is a train of pressure pulses, not a chord: every cylinder fires
//! once in two turns of the crankshaft and pushes gas into the exhaust, where the
//! pulse is reflected. Equal pulses at equal distances give only the firing tone
//! and its harmonics. What makes an engine throb are the differences between its
//! cylinders, their firing distances and their pipes (see `NOTES.md`).

use crate::dsp::{Drift, Rng, Svf, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::limit;
use std::f32::consts::TAU;

/// Samples between updates of the speed, filters and pipes.
const CONTROL: u32 = 16;
const MOST_CYLINDERS: usize = 8;
const PIPES: usize = 2;
/// Keeps the luck of each combustion apart from the noise.
const LUCK_STREAM: u64 = 0x4C55_434B;
/// Longest pipe in samples: 21 ms at 192 kHz.
const PIPE_SAMPLES: usize = 4_096;
/// What we hear is how fast the pressure at the open end changes, not the
/// pressure itself. Below this, the sound gets weaker by 6 dB per octave.
const RADIATION_HZ: f32 = 320.0;

/// One cylinder: when it fires, as a share of the cycle of two turns, and how
/// much of its gas goes into each pipe.
struct Cylinder {
    at: f32,
    feed: [f32; PIPES],
}

const fn fires(at: f32, left: f32, right: f32) -> Cylinder {
    Cylinder {
        at,
        feed: [left, right],
    }
}

/// What tells the engines apart. Values are for the default sliders.
pub struct Design {
    cylinders: &'static [Cylinder],
    /// Turns per minute, and the octaves that Pitch covers.
    rpm: f32,
    rpm_range: f32,
    /// Lasting difference between the cylinders.
    spread: f32,
    /// Rise and fall of a pressure pulse.
    rise_seconds: f32,
    fall_seconds: f32,
    /// Time a pulse takes to the end of each pipe and back.
    pipe_seconds: [f32; PIPES],
    /// Share of the pulse that is reflected.
    reflection: f32,
    /// The silencer lets less through above this.
    silencer_hz: f32,
    /// Hammering of the engine block at each combustion.
    knock: f32,
    knock_hz: [f32; 2],
    knock_seconds: f32,
    gain: f32,
}

impl Design {
    /// Four cylinders in a row: an even hum.
    pub const CAR: Self = Self {
        cylinders: &[
            fires(0.0, 0.7, 0.7),
            fires(0.25, 0.7, 0.7),
            fires(0.5, 0.7, 0.7),
            fires(0.75, 0.7, 0.7),
        ],
        rpm: 2_100.0,
        rpm_range: 3.0,
        spread: 0.22,
        rise_seconds: 0.000_5,
        fall_seconds: 0.0034,
        pipe_seconds: [0.0061, 0.0083],
        reflection: 0.55,
        silencer_hz: 1_500.0,
        knock: 0.1,
        knock_hz: [900.0, 2_300.0],
        knock_seconds: 0.004,
        gain: 0.69,
    };
    /// Eight cylinders on a cross-plane crankshaft. The engine as a whole fires
    /// evenly, but each side of it does not, and that makes the burble.
    pub const V8: Self = Self {
        cylinders: &[
            fires(0.0, 1.0, 0.0),
            fires(0.125, 0.0, 1.0),
            fires(0.25, 1.0, 0.0),
            fires(0.375, 1.0, 0.0),
            fires(0.5, 0.0, 1.0),
            fires(0.625, 1.0, 0.0),
            fires(0.75, 0.0, 1.0),
            fires(0.875, 0.0, 1.0),
        ],
        rpm: 1_300.0,
        rpm_range: 3.0,
        spread: 0.12,
        rise_seconds: 0.000_6,
        fall_seconds: 0.0045,
        pipe_seconds: [0.0088, 0.0105],
        reflection: 0.6,
        silencer_hz: 1_300.0,
        knock: 0.05,
        knock_hz: [650.0, 1_800.0],
        knock_seconds: 0.004,
        gain: 0.81,
    };
    /// A large six-cylinder diesel: slow, with hard combustion.
    pub const TRUCK: Self = Self {
        cylinders: &[
            fires(0.0, 0.7, 0.7),
            fires(1.0 / 6.0, 0.7, 0.7),
            fires(2.0 / 6.0, 0.7, 0.7),
            fires(3.0 / 6.0, 0.7, 0.7),
            fires(4.0 / 6.0, 0.7, 0.7),
            fires(5.0 / 6.0, 0.7, 0.7),
        ],
        rpm: 850.0,
        rpm_range: 2.0,
        spread: 0.2,
        rise_seconds: 0.000_8,
        fall_seconds: 0.006,
        pipe_seconds: [0.0105, 0.0133],
        reflection: 0.5,
        silencer_hz: 800.0,
        knock: 0.4,
        knock_hz: [1_100.0, 2_700.0],
        knock_seconds: 0.005,
        gain: 0.95,
    };
    /// A V-twin: two shots close together, then a pause.
    pub const MOTORBIKE: Self = Self {
        cylinders: &[fires(0.0, 1.0, 0.25), fires(0.4375, 0.25, 1.0)],
        rpm: 1_500.0,
        rpm_range: 2.8,
        spread: 0.1,
        rise_seconds: 0.000_35,
        fall_seconds: 0.005,
        pipe_seconds: [0.0052, 0.0063],
        reflection: 0.6,
        silencer_hz: 2_100.0,
        knock: 0.12,
        knock_hz: [1_300.0, 3_100.0],
        knock_seconds: 0.003,
        gain: 0.95,
    };
}

/// A pipe that sends every pulse back from its open end, upside down.
struct Pipe {
    history: [f32; PIPE_SAMPLES],
    position: usize,
    /// In samples. Moves by `step` every sample, so that a slider bends the
    /// sound instead of tearing it.
    delay: f32,
    step: f32,
    /// Walls and open end swallow the high part of the reflection.
    damping: Svf,
}

impl Pipe {
    fn new(sample_rate: f32) -> Self {
        Self {
            history: [0.0; PIPE_SAMPLES],
            position: 0,
            delay: 0.0,
            step: 0.0,
            damping: Svf::new(2_600.0, 0.6, sample_rate),
        }
    }

    fn aim(&mut self, delay: f32) {
        let delay = delay.clamp(1.0, (PIPE_SAMPLES - 3) as f32);
        if self.delay == 0.0 {
            self.delay = delay;
        }
        self.step = (delay - self.delay) / CONTROL as f32;
    }

    #[inline]
    fn process(&mut self, x: f32, reflection: f32) -> f32 {
        self.delay += self.step;
        let whole = self.delay as usize;
        let back = |samples: usize| {
            self.history[(self.position + 2 * PIPE_SAMPLES - samples) % PIPE_SAMPLES]
        };
        let echo = lerp(back(whole), back(whole + 1), self.delay - whole as f32);
        let out = flush(x - reflection * self.damping.process(echo).low);
        self.history[self.position] = out;
        self.position = (self.position + 1) % PIPE_SAMPLES;
        out
    }
}

pub struct Motor {
    design: &'static Design,
    sample_rate: f32,
    rng: Rng,
    /// Its own stream, so that the speed never reshuffles weak combustions.
    luck: Rng,
    countdown: u32,
    /// Position in the cycle of two turns. Double precision, or rounding would
    /// shift the speed within minutes.
    cycle: f64,
    cycle_step: f64,
    next: usize,
    strengths: [f32; MOST_CYLINDERS],
    drift: Drift,
    /// Length of the loop this will be cut to, in samples.
    loop_samples: Option<f32>,

    /// The pulses in each pipe, as the difference of two decays.
    rise: [f32; PIPES],
    fall: [f32; PIPES],
    rise_coef: f32,
    fall_coef: f32,
    pulse_gain: f32,
    /// The slow part of the pressure, which does not leave the pipe as sound.
    flow: [f32; PIPES],
    flow_coef: f32,
    pipes: [Pipe; PIPES],
    silencer: [Svf; PIPES],
    turbulence: Svf,
    knock_level: f32,
    knock_coef: f32,
    knock_filters: [Svf; 2],
    noise_rate: f32,

    speed: f32,
    size: f32,
    uneven: f32,
    grit: f32,
    load: f32,
    gain: f32,
    gain_step: f32,
}

impl Motor {
    pub fn new(design: &'static Design, patch: &Patch, sample_rate: f32) -> Self {
        let mut rng = Rng::new(patch.seed);
        let strengths = std::array::from_fn(|_| 1.0 + design.spread * rng.bipolar());
        let drift = Drift::new([0.31, 0.73, 1.7, 3.1], &mut rng, sample_rate);
        let any = Svf::new(1_000.0, 0.7, sample_rate);
        let mut motor = Self {
            design,
            sample_rate,
            rng,
            luck: Rng::new(patch.seed ^ LUCK_STREAM),
            countdown: 0,
            cycle: 0.0,
            cycle_step: 0.0,
            next: 0,
            strengths,
            drift,
            loop_samples: None,
            rise: [0.0; PIPES],
            fall: [0.0; PIPES],
            rise_coef: 0.0,
            fall_coef: 0.0,
            pulse_gain: 0.0,
            flow: [0.0; PIPES],
            flow_coef: 1.0 - (-TAU * RADIATION_HZ / sample_rate).exp(),
            pipes: std::array::from_fn(|_| Pipe::new(sample_rate)),
            silencer: [any.clone(), any.clone()],
            turbulence: Svf::new(1_800.0, 0.5, sample_rate),
            knock_level: 0.0,
            knock_coef: (-1.0 / (design.knock_seconds * sample_rate)).exp(),
            knock_filters: [any.clone(), any],
            noise_rate: (sample_rate / 48_000.0).sqrt(),
            speed: 1.0,
            size: 0.0,
            uneven: 0.0,
            grit: 0.0,
            load: 0.0,
            gain: 0.0,
            gain_step: 0.0,
        };
        motor.tune(patch);
        motor
    }

    /// Takes over new slider values. They arrive smoothed.
    pub fn tune(&mut self, patch: &Patch) {
        self.speed = octaves(patch.get(Param::Pitch), self.design.rpm_range);
        self.size = patch.get(Param::Size);
        self.uneven = patch.get(Param::Decay);
        self.grit = patch.get(Param::Grit);
        self.load = patch.get(Param::Intensity);
    }

    /// Bends the speed and its drift a little, so that a loop of `samples` holds whole cycles.
    /// Otherwise the engine would stumble at the seam.
    pub fn fit_loop(&mut self, samples: usize) {
        self.loop_samples = Some(samples as f32);
        self.drift.fit_loop(samples as f32);
    }

    /// Cycles per sample without the drift.
    fn steady_step(&self) -> f32 {
        // Large engines turn more slowly. A cycle takes two turns.
        let rpm = self.design.rpm * self.speed * octaves(self.size, -0.6);
        let step = rpm / 120.0 / self.sample_rate;
        match self.loop_samples {
            Some(samples) => (step * samples).round().max(1.0) / samples,
            None => step,
        }
    }

    fn update(&mut self) {
        let design = self.design;
        let sr = self.sample_rate;
        let step = self.steady_step();
        let drift = self.drift.advance(CONTROL, 1.0);
        let depth = 0.002 + 0.05 * self.uneven * self.uneven;
        self.cycle_step = f64::from(step * (1.0 + depth * drift));

        // Load burns harder: the pressure rises faster and the gas is hotter, in
        // which sound travels faster.
        let slow = octaves(self.size, 0.8);
        let rise = design.rise_seconds * slow * lerp(2.4, 0.6, self.load);
        let fall = design.fall_seconds * slow;
        self.rise_coef = (-1.0 / (rise * sr)).exp();
        self.fall_coef = (-1.0 / (fall * sr)).exp();
        // Brings the peak of a pulse to 1.
        let ratio = fall / rise;
        let peak = ratio.powf(-1.0 / (ratio - 1.0)) - ratio.powf(-ratio / (ratio - 1.0));
        self.pulse_gain = 1.0 / peak;
        let heat = lerp(1.06, 0.95, self.load);
        for (pipe, seconds) in self.pipes.iter_mut().zip(design.pipe_seconds) {
            pipe.aim(seconds * octaves(self.size, 1.2) * heat * sr);
        }

        let open = octaves(self.load + 0.15 * (self.grit - 0.4) - 0.2, 3.2);
        let silencer_hz = design.silencer_hz * open * octaves(self.size, -0.8);
        for filter in &mut self.silencer {
            filter.set(silencer_hz, 0.6, sr);
        }
        for (filter, hz) in self.knock_filters.iter_mut().zip(design.knock_hz) {
            filter.set(hz * octaves(self.size, -0.9), 1.6, sr);
        }

        // Pulses that overlap at high speed add up.
        let crowd = step * sr * design.cylinders.len() as f32 * fall;
        let target = design.gain * lerp(0.8, 1.35, self.load) / (0.5 + crowd).sqrt();
        self.gain_step = (target - self.gain) / CONTROL as f32;
    }

    /// Moves the crankshaft and fires the cylinder whose turn has come.
    #[inline]
    fn turn(&mut self) {
        self.cycle += self.cycle_step;
        if self.cycle >= 1.0 {
            self.cycle -= 1.0;
            self.next = 0;
        }
        let Some(cylinder) = self.design.cylinders.get(self.next) else {
            return;
        };
        let late = self.cycle - f64::from(cylinder.at);
        if late < 0.0 {
            return;
        }
        // No two combustions are alike, least of all in a badly running engine.
        let luck = self.luck.unipolar();
        let loss = (0.08 + 0.8 * self.uneven * self.uneven) * luck * luck;
        let own = self.strengths.get(self.next).copied().unwrap_or(1.0);
        let strength = own * (1.0 - loss);
        // The pulse began between two samples.
        let late = (late / self.cycle_step.max(1.0e-9)).clamp(0.0, 1.0) as f32;
        let (rise, fall) = (self.rise_coef.powf(late), self.fall_coef.powf(late));
        for (i, feed) in cylinder.feed.into_iter().enumerate() {
            self.rise[i] += strength * feed * rise;
            self.fall[i] += strength * feed * fall;
        }
        self.knock_level += strength;
        self.next += 1;
    }

    #[inline]
    pub fn next_frame(&mut self) -> [f32; 2] {
        if self.countdown == 0 {
            self.update();
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        self.gain += self.gain_step;
        self.turn();

        let white = self.rng.bipolar() * self.noise_rate;
        let swirl = 2.0 * self.turbulence.process(white).low;
        // Gas tears at the walls: noise that follows the pressure.
        let rough = lerp(0.08, 0.9, self.grit * self.grit);
        let mut pipes = [0.0; PIPES];
        for (i, out) in pipes.iter_mut().enumerate() {
            let pressure = (self.fall[i] - self.rise[i]) * self.pulse_gain;
            self.rise[i] = flush(self.rise[i] * self.rise_coef);
            self.fall[i] = flush(self.fall[i] * self.fall_coef);
            self.flow[i] = flush(self.flow[i] + self.flow_coef * (pressure - self.flow[i]));
            let gas = pressure - self.flow[i] + pressure * swirl * rough;
            let sound = self.pipes[i].process(gas, self.design.reflection);
            *out = self.silencer[i].process(sound).low;
        }

        let hammer = white * self.knock_level * lerp(0.4, 2.2, self.grit);
        self.knock_level = flush(self.knock_level * self.knock_coef);
        let [low, high] = &mut self.knock_filters;
        let knock = (low.process(hammer).band + 0.7 * high.process(hammer).band)
            * self.design.knock
            * lerp(0.7, 1.15, self.load);

        // Both pipes reach both ears, so that nothing cancels in mono.
        let [a, b] = pipes;
        [0.8 * a + 0.4 * b, 0.4 * a + 0.8 * b].map(|v| limit((v + knock) * self.gain))
    }
}
