//! Interface sounds: clicks, beeps and short note figures.
//!
//! Every pitch is a note of the C major pentatonic scale in equal temperament,
//! so no slider position sounds out of tune and figures never clash.

use crate::dsp::{Phasor, Rng, Svf, flush, lerp, octaves, pan_gains};
use crate::patch::{Param, Patch};
use crate::strike::limit;

const NOTES: usize = 3;
/// Fundamental, octave below and two harmonics.
const PARTIALS: usize = 4;
/// Semitones of the scale above C.
const SCALE: [i32; 5] = [0, 2, 4, 7, 9];
const C5_HZ: f32 = 523.251;
const RELEASE_SECONDS: f32 = 0.005;
/// Time in which the noise at the start of a note fades to about a third.
const TICK_SECONDS: f32 = 0.0015;
const TICK_ATTACK_SECONDS: f32 = 0.000_3;
const TICK_Q: f32 = 1.2;

/// The frequency `step` scale notes above C5.
fn note_hz(step: i32) -> f32 {
    let len = SCALE.len() as i32;
    let semitones = 12 * step.div_euclid(len) + SCALE[step.rem_euclid(len) as usize];
    C5_HZ * (semitones as f32 / 12.0).exp2()
}

/// One note of a figure, with times as shares of the whole sound.
#[derive(Clone, Copy)]
struct Part {
    start: f32,
    end: f32,
    step: i32,
    level: f32,
    pan: f32,
}

const fn part(start: f32, end: f32, step: i32, level: f32, pan: f32) -> Part {
    Part {
        start,
        end,
        step,
        level,
        pan,
    }
}

struct Figure {
    seconds: f32,
    /// How often the level falls to a third within one note.
    fall: f32,
    /// Harmonics above the fundamental.
    harmonics: [f32; 2],
    /// Level of the noise tick at the start of each note.
    tick: f32,
    parts: &'static [Part],
}

const CLICK: Figure = Figure {
    seconds: 0.065,
    fall: 7.0,
    harmonics: [2.0, 3.0],
    tick: 0.9,
    parts: &[part(0.0, 1.0, 5, 0.8, 0.0)],
};
const BEEP: Figure = Figure {
    seconds: 0.14,
    fall: 0.8,
    harmonics: [2.0, 3.0],
    tick: 0.0,
    parts: &[part(0.0, 1.0, 2, 0.85, 0.0)],
};
const CONFIRM: Figure = Figure {
    seconds: 0.2,
    fall: 2.5,
    harmonics: [2.0, 3.0],
    tick: 0.1,
    parts: &[
        part(0.0, 0.45, 0, 0.7, -0.2),
        part(0.22, 0.68, 2, 0.75, 0.0),
        part(0.44, 1.0, 5, 0.8, 0.2),
    ],
};
/// Falls, and its odd harmonics give it a buzz.
const ERROR: Figure = Figure {
    seconds: 0.2,
    fall: 1.3,
    harmonics: [3.0, 5.0],
    tick: 0.1,
    parts: &[
        part(0.0, 0.45, -3, 0.75, 0.0),
        part(0.45, 1.0, -6, 0.85, 0.0),
    ],
};
const TOGGLE: Figure = Figure {
    seconds: 0.1,
    fall: 4.0,
    harmonics: [2.0, 3.0],
    tick: 0.45,
    parts: &[
        part(0.0, 0.42, 0, 0.65, -0.15),
        part(0.45, 1.0, 4, 0.85, 0.15),
    ],
};

#[derive(Clone, Copy, Default)]
struct Note {
    start: u32,
    end: u32,
    /// Where the noise tick of this note sits.
    tick_hz: f32,
    step: [f32; PARTIALS],
    phase: [Phasor; PARTIALS],
    gain: [f32; 2],
    envelope: f32,
}

pub struct Ui {
    position: u32,
    length: u32,
    rng: Rng,
    notes: [Note; NOTES],
    levels: [f32; PARTIALS],
    fall: f32,
    attack: f32,
    release: f32,
    tick: f32,
    /// When the current tick started.
    tick_start: u32,
    tick_attack: f32,
    tick_level: f32,
    tick_coef: f32,
    tick_filter: Svf,
    sample_rate: f32,
    noise_rate: f32,
}

impl Ui {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size);
        let decay = patch.get(Param::Decay);
        let grit = patch.get(Param::Grit);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        // Same order as `Category::variants`.
        let figure = match patch.variant {
            0 => &CLICK,
            1 => &BEEP,
            2 => &CONFIRM,
            3 => &ERROR,
            _ => &TOGGLE,
        };
        // A larger control sits a little lower.
        let shift = (14.0 * (pitch - 0.5)).round() as i32 - (4.0 * (size - 0.5)).round() as i32;
        let seconds = figure.seconds * octaves(size, 0.6) * octaves(decay, 1.2);
        let length = (seconds * sample_rate) as u32;

        // Seeds change the colour and the touch, never the pitch.
        let mut vary = || 1.0 + 0.12 * rng.bipolar();
        let levels = [
            1.0,
            0.6 * size * size * vary(),
            (0.05 + 0.6 * grit * grit + 0.08 * intensity) * vary(),
            (0.01 + 0.5 * grit * grit) * vary(),
        ];
        let touch = vary();

        let mut notes = [Note::default(); NOTES];
        for (note, part) in notes.iter_mut().zip(figure.parts) {
            let hz = note_hz(part.step + shift);
            let ratios = [1.0, 0.5, figure.harmonics[0], figure.harmonics[1]];
            // A partial the sample rate cannot carry does not move and stays silent.
            let step = ratios.map(|r| {
                let hz = hz * r;
                if hz < 0.45 * sample_rate {
                    hz / sample_rate
                } else {
                    0.0
                }
            });
            let [left, right] = pan_gains(part.pan);
            *note = Note {
                start: (part.start * length as f32) as u32,
                end: (part.end * length as f32) as u32,
                tick_hz: 3.0 * hz,
                step,
                phase: [Phasor::default(); PARTIALS],
                gain: [part.level * left, part.level * right],
                envelope: 1.0,
            };
        }
        let note_seconds = figure
            .parts
            .first()
            .map_or(seconds, |p| (p.end - p.start) * seconds);
        let total: f32 = levels.iter().sum();

        Self {
            position: 0,
            length,
            notes,
            levels: levels.map(|l| l / total.sqrt() * lerp(0.55, 1.05, intensity) * touch),
            fall: (-figure.fall / (note_seconds.max(0.001) * sample_rate)).exp(),
            attack: lerp(0.006, 0.0012, intensity) * sample_rate,
            release: RELEASE_SECONDS * sample_rate,
            tick: 0.0,
            tick_start: 0,
            tick_attack: TICK_ATTACK_SECONDS * sample_rate,
            tick_level: (figure.tick + 0.8 * grit * grit) * lerp(0.55, 1.05, intensity),
            tick_coef: (-1.0 / (TICK_SECONDS * sample_rate)).exp(),
            tick_filter: Svf::new(1_000.0, TICK_Q, sample_rate),
            sample_rate,
            noise_rate: (sample_rate / 48_000.0).sqrt(),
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
        let mut out = [0.0; 2];
        for note in &mut self.notes {
            if self.position < note.start || self.position >= note.end {
                continue;
            }
            let since = (self.position - note.start) as f32;
            if since == 0.0 {
                self.tick = 1.0;
                self.tick_start = self.position;
                self.tick_filter.set(note.tick_hz, TICK_Q, self.sample_rate);
            }
            let left = (note.end - self.position - 1) as f32;
            let shape =
                note.envelope * (since / self.attack).min(1.0) * (left / self.release).min(1.0);
            let mut tone = 0.0;
            for ((phase, &step), &level) in note.phase.iter_mut().zip(&note.step).zip(&self.levels)
            {
                if step > 0.0 {
                    tone += phase.sine(step) * level;
                }
            }
            note.envelope = flush(note.envelope * self.fall);
            out[0] += tone * shape * note.gain[0];
            out[1] += tone * shape * note.gain[1];
        }

        let white = self.rng.bipolar() * self.noise_rate;
        let since_tick = (self.position - self.tick_start) as f32;
        let onset = (since_tick / self.tick_attack).min(1.0);
        let ending = ((self.length - self.position - 1) as f32 / self.release).min(1.0);
        let tick =
            self.tick_filter.process(white).band * self.tick * self.tick_level * onset * ending;
        self.tick = flush(self.tick * self.tick_coef);

        self.position += 1;
        out.map(|v| limit(v + tick))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_is_a_pentatonic_note_in_equal_temperament() {
        for step in -20..20 {
            let semitones = 12.0 * (note_hz(step) / C5_HZ).log2();
            assert!((semitones - semitones.round()).abs() < 1.0e-3, "{step}");
            assert!(SCALE.contains(&(semitones.round() as i32).rem_euclid(12)));
            assert!(note_hz(step + 1) > note_hz(step));
        }
    }
}
