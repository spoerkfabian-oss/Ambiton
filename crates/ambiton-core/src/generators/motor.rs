//! Combustion engines that run until they are stopped.
//!
//! An engine is a train of pressure pulses, not a chord: every cylinder fires
//! once in two turns of the crankshaft and pushes gas into the exhaust, where the
//! pulse is reflected. Equal pulses at equal distances give only the firing tone
//! and its harmonics. What makes an engine throb are the differences between its
//! cylinders, their firing distances and their pipes (see `NOTES.md`).

use super::engine_designs::{Design, PIPES};
use super::pipe::Pipe;
use crate::dsp::{Drift, Rng, Svf, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::limit;
use std::f32::consts::{PI, TAU};

/// Samples between updates of the speed, filters and pipes.
const CONTROL: u32 = 16;
const MOST_CYLINDERS: usize = 8;
/// Streams of random numbers that must not disturb each other.
const LUCK_STREAM: u64 = 0x4C55_434B;
const FLOW_STREAM: u64 = 0x464C_4F57;
const INTAKE_STREAM: u64 = 0x494E_5441;
/// Chambers of the silencer, 5 ms at 192 kHz.
const CHAMBER_SAMPLES: usize = 1_024;
/// Noise of the gas at the open end: middle frequency and level of each band.
const FLOW: [(f32, f32); 2] = [(900.0, 1.0), (2_800.0, 0.6)];
/// How the block rings, relative to its lowest tone.
const BLOCK: [(f32, f32); 4] = [(1.0, 1.0), (1.63, 0.8), (2.71, 0.7), (4.35, 0.5)];
/// Exhaust and intake each take a quarter of the cycle, one after the other.
const STROKE: f32 = 0.25;
/// Longest pipe in samples: 21 ms at 192 kHz.
const PIPE_SAMPLES: usize = 4_096;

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
    pipes: [Pipe<PIPE_SAMPLES>; PIPES],
    /// Two chambers of unequal length after each pipe. Their resonances stay where
    /// they are at any speed, which gives an engine its voice.
    chambers: [[Pipe<CHAMBER_SAMPLES>; 2]; PIPES],
    silencer: [Svf; PIPES],
    /// Gas that rushes out, heard past the silencer.
    flow_rng: Rng,
    flow_bands: [[Svf; FLOW.len()]; PIPES],
    rush: f32,
    rush_step: f32,
    /// Air sucked in through whichever intake valve is open.
    intake_rng: Rng,
    intake: [Svf; 2],
    suction: f32,
    suction_step: f32,
    turbulence: Svf,
    knock_level: f32,
    knock_coef: f32,
    block: [Svf; BLOCK.len()],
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
            flow_coef: 1.0 - (-TAU * design.radiation_hz / sample_rate).exp(),
            pipes: std::array::from_fn(|_| Pipe::new(2_600.0, sample_rate)),
            chambers: std::array::from_fn(|_| {
                std::array::from_fn(|_| Pipe::new(5_000.0, sample_rate))
            }),
            silencer: [any.clone(), any.clone()],
            flow_rng: Rng::new(patch.seed ^ FLOW_STREAM),
            flow_bands: std::array::from_fn(|_| std::array::from_fn(|_| any.clone())),
            rush: 0.0,
            rush_step: 0.0,
            intake_rng: Rng::new(patch.seed ^ INTAKE_STREAM),
            intake: [any.clone(), any.clone()],
            suction: 0.0,
            suction_step: 0.0,
            turbulence: Svf::new(1_800.0, 0.5, sample_rate),
            knock_level: 0.0,
            knock_coef: (-1.0 / (design.knock_seconds * sample_rate)).exp(),
            block: std::array::from_fn(|_| any.clone()),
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
        let rise = design.rise_seconds * slow * lerp(2.4, 0.45, self.load);
        let fall = design.fall_seconds * slow;
        self.rise_coef = (-1.0 / (rise * sr)).exp();
        self.fall_coef = (-1.0 / (fall * sr)).exp();
        // Brings the peak of a pulse to 1.
        let ratio = fall / rise;
        let peak = ratio.powf(-1.0 / (ratio - 1.0)) - ratio.powf(-ratio / (ratio - 1.0));
        self.pulse_gain = 1.0 / peak;
        let heat = lerp(1.06, 0.95, self.load);
        for (pipe, seconds) in self.pipes.iter_mut().zip(design.pipe_seconds) {
            pipe.aim(seconds * octaves(self.size, 1.2) * heat * sr, CONTROL);
        }

        let open = octaves(self.load + 0.15 * (self.grit - 0.4) - 0.2, 3.2);
        let flap = self.speed.powf(design.flap);
        let silencer_hz = design.silencer_hz * flap * open * octaves(self.size, -0.8);
        for filter in &mut self.silencer {
            filter.set(silencer_hz, 0.6, sr);
        }
        let bulk = octaves(self.size, 1.0);
        for chambers in &mut self.chambers {
            for (chamber, seconds) in chambers.iter_mut().zip(design.chamber_seconds) {
                chamber.aim(seconds * bulk * sr, CONTROL);
            }
        }
        for (filter, (ratio, _)) in self.block.iter_mut().zip(BLOCK) {
            filter.set(design.block_hz * ratio * octaves(self.size, -0.9), 3.0, sr);
        }

        // The noise of a jet grows much faster than its speed.
        let throttle = lerp(0.35, 1.25, self.load);
        let jet = (self.speed * throttle).clamp(0.1, 2.5);
        for bands in &mut self.flow_bands {
            for (filter, (hz, _)) in bands.iter_mut().zip(FLOW) {
                filter.set(hz * jet.powf(0.25) * octaves(self.size, -0.8), 0.5, sr);
            }
        }
        let rush = design.flow * flap * jet.powf(1.1) * lerp(0.6, 1.6, self.grit);
        self.rush_step = (rush - self.rush) / CONTROL as f32;

        for (filter, ratio) in self.intake.iter_mut().zip([1.0, 2.6]) {
            filter.set(design.intake_hz * ratio * octaves(self.size, -0.9), 1.4, sr);
        }
        let suction = design.intake * throttle * throttle * self.open_intakes();
        self.suction_step = (suction - self.suction) / CONTROL as f32;

        // Pulses that overlap at high speed add up.
        let crowd = step * sr * design.cylinders.len() as f32 * fall;
        let target = design.gain * lerp(0.8, 1.35, self.load) / (0.5 + crowd).sqrt();
        self.gain_step = (target - self.gain) / CONTROL as f32;
    }

    /// How far all intake valves together are open.
    fn open_intakes(&self) -> f32 {
        let cylinders = self.design.cylinders.iter();
        let open = cylinders.map(|cylinder| {
            // It breathes in right after its exhaust stroke.
            let since = (self.cycle as f32 - cylinder.at - STROKE).rem_euclid(1.0);
            (since.min(STROKE) / STROKE * PI).sin()
        });
        open.sum()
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
        let loss = self.design.misfire * (0.08 + 0.8 * self.uneven * self.uneven) * luck * luck;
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
        self.rush += self.rush_step;
        self.suction += self.suction_step;
        self.turn();

        let white = self.rng.bipolar() * self.noise_rate;
        let swirl = 2.0 * self.turbulence.process(white).low;
        // Gas tears at the walls: noise that follows the pressure.
        let rough = self.design.tearing * lerp(0.08, 0.9, self.grit * self.grit);
        let mut pipes = [0.0; PIPES];
        for (i, out) in pipes.iter_mut().enumerate() {
            let pressure = (self.fall[i] - self.rise[i]) * self.pulse_gain;
            self.rise[i] = flush(self.rise[i] * self.rise_coef);
            self.fall[i] = flush(self.fall[i] * self.fall_coef);
            self.flow[i] = flush(self.flow[i] + self.flow_coef * (pressure - self.flow[i]));
            let gas = pressure - self.flow[i] + pressure * swirl * rough;
            let sound = self.pipes[i].process(gas, self.design.reflection);
            let [a, b] = &mut self.chambers[i];
            let reflection = self.design.chamber_reflection;
            let sound = 0.5 * (a.process(sound, reflection) + b.process(sound, reflection));
            *out = self.silencer[i].process(sound).low;
            // The gas pulses, but never stands still.
            let hiss = self.flow_rng.bipolar() * self.noise_rate;
            let stream = self.rush * (0.4 + 0.6 * pressure.min(2.0));
            for (filter, (_, level)) in self.flow_bands[i].iter_mut().zip(FLOW) {
                *out += filter.process(hiss * stream).band * level;
            }
        }

        // Chains, valves and bearings keep the block busy between combustions.
        let hammer = white * (self.knock_level * lerp(0.4, 2.2, self.grit) + self.design.clatter);
        self.knock_level = flush(self.knock_level * self.knock_coef);
        let mut block = 0.0;
        for (filter, (_, level)) in self.block.iter_mut().zip(BLOCK) {
            block += filter.process(hammer).band * level;
        }
        let block = block * self.design.knock * lerp(0.7, 1.15, self.load);

        // Each stroke sucks in a gulp of air, a thud and a hiss in one.
        let air = self.intake_rng.bipolar() * self.noise_rate;
        let gulp = self.suction * (air + 0.5);
        let [low, high] = &mut self.intake;
        let intake = low.process(gulp).band + 0.5 * high.process(gulp).band;
        let near = block + intake;

        // Both pipes reach both ears, so that nothing cancels in mono.
        let [a, b] = pipes;
        let [near_ear, far_ear] = self.design.ears;
        [near_ear * a + far_ear * b, far_ear * a + near_ear * b]
            .map(|v| limit((v + near) * self.gain))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generators::engine_designs::Cylinder;

    /// Level of what lies above `hz`, in dB.
    fn above(hz: f32, design: &'static Design, patch: &Patch) -> f32 {
        let mut motor = Motor::new(design, patch, 48_000.0);
        let mut filter = Svf::new(hz, 0.7, 48_000.0);
        let sum: f32 = (0..96_000)
            .map(|_| filter.process(motor.next_frame()[0]).high.powi(2))
            .sum();
        10.0 * (sum / 96_000.0).log10()
    }

    #[test]
    fn block_and_silencer_flap_are_heard() {
        static NO_CLATTER: Design = Design {
            clatter: 0.0,
            ..Design::TRUCK
        };
        static NO_BLOCK: Design = Design {
            knock: 0.0,
            ..Design::TRUCK
        };
        static NO_FLAP: Design = Design {
            flap: 0.0,
            ..Design::SUPERBIKE
        };
        let mut patch = Patch::default();
        let truck = above(1_500.0, &Design::TRUCK, &patch);
        let no_clatter = above(1_500.0, &NO_CLATTER, &patch);
        let no_block = above(1_500.0, &NO_BLOCK, &patch);
        println!("{truck} {no_clatter} {no_block}");
        assert!(truck > no_clatter + 0.3 && no_clatter > no_block + 0.3);
        patch.set(Param::Pitch, 1.0);
        let superbike = above(3_000.0, &Design::SUPERBIKE, &patch);
        let no_flap = above(3_000.0, &NO_FLAP, &patch);
        println!("{superbike} {no_flap}");
        assert!(superbike > no_flap + 2.0);
    }

    #[test]
    fn the_chambers_of_the_silencer_colour_the_sound() {
        static PLAIN: Design = Design {
            chamber_reflection: 0.0,
            ..Design::CAR
        };
        let patch = Patch::default();
        let [mut with, mut without] =
            [&Design::CAR, &PLAIN].map(|d| Motor::new(d, &patch, 48_000.0));
        let (mut change, mut sum) = (0.0, 0.0);
        for _ in 0..48_000 {
            let (a, b) = (with.next_frame()[0], without.next_frame()[0]);
            change += (a - b).powi(2);
            sum += b * b;
        }
        println!("{}", change / sum);
        assert!(change > 0.02 * sum);
    }

    #[test]
    fn a_cylinder_breathes_in_right_after_its_exhaust_stroke() {
        static ONE: Design = Design {
            cylinders: &[Cylinder {
                at: 0.0,
                feed: [1.0; PIPES],
            }],
            ..Design::CAR
        };
        let mut motor = Motor::new(&ONE, &Patch::default(), 48_000.0);
        let mut open_at = |cycle: f64| {
            motor.cycle = cycle;
            motor.open_intakes()
        };
        assert!(open_at(0.125).abs() < 1.0e-6);
        assert!((open_at(0.375) - 1.0).abs() < 1.0e-3);
        assert!(open_at(0.75).abs() < 1.0e-6);
    }
}
