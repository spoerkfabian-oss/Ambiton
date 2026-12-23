//! Stones knocked together.
//!
//! A compact stone hardly rings: its own tones lie mostly above hearing. What we
//! hear is the pressure pulse of two bodies that stop suddenly, higher for small
//! stones than for large ones, and the crushing of the points that touch. Tones
//! that ring around 1 kHz turn stone into wood at once (see `NOTES.md`).

use crate::dsp::{Rng, Svf, flush, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::{Body, Contact, Echoes, LAST_ECHO_SECONDS, db, limit};
use std::f32::consts::{PI, TAU};

const SPEED_OF_SOUND: f32 = 343.0;
const RINGS: usize = 7;
/// Most times the stones touch within one hit.
const TOUCHES: usize = 3;
const CHIPS: usize = 7;
const FADE_OUT_SECONDS: f32 = 0.01;

/// What tells the two kinds of stone apart. Values are for the default sliders.
pub struct Kind {
    /// Of the larger stone, in metres.
    radius: f32,
    contact_seconds: f32,
    /// How often the uneven surfaces touch within one hit, and how far apart.
    touches: usize,
    touch_gap: f32,
    crush_level: f32,
    crush_attack: f32,
    crush_seconds: f32,
    /// Lowest and highest tone of a stone hard and thin enough to ring a little.
    ring_hz: (f32, f32),
    ring_level: f32,
    chip_level: f32,
    level: f32,
}

impl Kind {
    /// Hard flint: bright and dry, with a trace of a very high ring.
    pub const FLINT: Self = Self {
        radius: 0.037,
        contact_seconds: 0.000_15,
        touches: 1,
        touch_gap: 0.0,
        crush_level: 0.5,
        crush_attack: 0.000_15,
        crush_seconds: 0.0013,
        ring_hz: (4_300.0, 9_500.0),
        ring_level: 0.3,
        chip_level: 0.0,
        level: 1.0,
    };
    /// Uneven stones that land softly and lose a few chips.
    pub const RUBBLE: Self = Self {
        radius: 0.022,
        contact_seconds: 0.000_45,
        touches: 3,
        touch_gap: 0.0018,
        crush_level: 0.5,
        crush_attack: 0.001,
        crush_seconds: 0.005,
        ring_hz: (4_300.0, 9_500.0),
        ring_level: 0.0,
        chip_level: 0.2,
        level: 1.5,
    };
}

/// One pair of stones meeting: the pressure pulse and the crushing.
struct Knock {
    contact: Contact,
    /// Brings the peak of the contact force to 1, however long it lasts.
    force_gain: f32,
    /// Both stones and a protruding corner, as band-passes around their size.
    bodies: [Svf; 3],
    /// Rise and fall of the crushing, as decaying exponentials.
    rise: f32,
    fall: f32,
    rise_coef: f32,
    fall_coef: f32,
    crush_edges: (Svf, Svf),
    crush_level: f32,
    pan: f32,
}

/// Loudness of the bodies. They move in opposite directions, hence the signs.
const BODY_GAINS: [f32; 3] = [1.0, -0.8, 0.5];
const BODY_Q: f32 = 0.75;

impl Knock {
    fn silent(sample_rate: f32) -> Self {
        let any = Svf::new(1_000.0, BODY_Q, sample_rate);
        Self {
            contact: Contact::default(),
            force_gain: 0.0,
            bodies: [any.clone(), any.clone(), any.clone()],
            rise: 0.0,
            fall: 0.0,
            rise_coef: 0.0,
            fall_coef: 0.0,
            crush_edges: (any.clone(), any),
            crush_level: 0.0,
            pan: 0.0,
        }
    }

    /// Prepares a knock without starting it. `parts` are the sizes of the second
    /// stone and of a corner, next to `radius`. `crush` is the level, attack and
    /// length of the crushing.
    fn new(radius: f32, parts: [f32; 2], crush: [f32; 3], pan: f32, sample_rate: f32) -> Self {
        // An accelerated ball radiates mostly around this frequency.
        let hz = |radius: f32| 1.414 * SPEED_OF_SOUND / (TAU * radius);
        let [second, corner] = parts;
        let [level, attack, seconds] = crush;
        let coef = |seconds: f32| (-1.0 / (seconds.max(1.0e-5) * sample_rate)).exp();
        Self {
            bodies: [1.0, second, corner]
                .map(|part| Svf::new(hz(radius * part), BODY_Q, sample_rate)),
            rise_coef: coef(attack),
            fall_coef: coef(seconds),
            crush_edges: (
                Svf::new(1_700.0 * (0.035 / radius).sqrt(), 0.7, sample_rate),
                Svf::new(8_500.0, 0.5, sample_rate),
            ),
            // White noise leaves less in the audible band at higher rates.
            crush_level: level * (sample_rate / 48_000.0).sqrt(),
            pan,
            ..Self::silent(sample_rate)
        }
    }

    fn touch(&mut self, seconds: f32, strength: f32, sample_rate: f32) {
        self.contact = Contact::new(seconds, strength, sample_rate);
        self.force_gain = 0.5 * (seconds * sample_rate).max(3.0);
    }

    fn crush(&mut self, strength: f32) {
        self.rise = strength;
        self.fall = strength;
    }

    /// The force of the contact with an area of 1, and the sound per channel.
    #[inline]
    fn process(&mut self, noise: f32) -> (f32, [f32; 2]) {
        let (force, _) = self.contact.next_force();
        let push = force * self.force_gain;
        let mut sound = 0.0;
        for (body, gain) in self.bodies.iter_mut().zip(BODY_GAINS) {
            sound += gain / BODY_Q * body.process(push).band;
        }
        self.rise = flush(self.rise * self.rise_coef);
        self.fall = flush(self.fall * self.fall_coef);
        let (low_edge, high_edge) = &mut self.crush_edges;
        let crushing = noise * (self.fall - self.rise).max(0.0) * self.crush_level;
        sound += high_edge.process(low_edge.process(crushing).high).low;
        (force, [sound * (1.0 - self.pan), sound * (1.0 + self.pan)])
    }
}

fn draw_parts(rng: &mut Rng) -> [f32; 2] {
    [
        lerp(0.55, 0.75, rng.unipolar()),
        lerp(0.3, 0.4, rng.unipolar()),
    ]
}

#[derive(Clone, Copy, Default)]
struct Touch {
    at: u32,
    strength: f32,
    seconds: f32,
}

#[derive(Clone, Copy, Default)]
struct Chip {
    at: u32,
    strength: f32,
    radius: f32,
    /// Its other bodies, next to `radius`.
    parts: [f32; 2],
    pan: f32,
}

pub struct Stone {
    position: u32,
    length: u32,
    fade_out: f32,
    sample_rate: f32,
    rng: Rng,
    main: Knock,
    touches: [Touch; TOUCHES],
    next_touch: usize,
    ring: Body<RINGS>,
    /// A chip is over before the next one falls, so they share a knock.
    chip: Knock,
    chips: [Chip; CHIPS],
    next_chip: usize,
    echoes: Echoes,
    level: f32,
}

impl Stone {
    pub fn new(kind: &Kind, patch: &Patch, sample_rate: f32) -> Self {
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size);
        let decay = patch.get(Param::Decay);
        let grit = patch.get(Param::Grit);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        let tone = octaves(pitch, 1.8) * octaves(size, -1.8);
        let long = octaves(decay, 2.4) * octaves(size, 0.8);
        // Harder hits and smaller stones touch for a shorter time. The default
        // Intensity is 0.7.
        let force = intensity - 0.7;
        let softness = (-1.6 * force).exp2() / tone.powf(0.75);

        let crush_seconds = kind.crush_seconds * long * octaves(grit + 0.1, 1.0);
        let crush = [
            kind.crush_level * lerp(0.4, 1.9, grit) * (1.0 + 0.6 * force),
            // An attack as long as the fall would leave nothing to hear.
            (kind.crush_attack * softness).min(0.25 * crush_seconds),
            crush_seconds,
        ];
        let pan = 0.15 * rng.bipolar();
        let parts = draw_parts(&mut rng);
        let main = Knock::new(kind.radius / tone, parts, crush, pan, sample_rate);

        let mut touches = [Touch::default(); TOUCHES];
        let mut at = 0.0;
        // The first touch is a light one if others follow.
        let weights = if kind.touches > 1 {
            [0.55, 1.0, 0.6]
        } else {
            [1.0, 0.0, 0.0]
        };
        for (touch, weight) in touches.iter_mut().zip(weights) {
            *touch = Touch {
                at: (at * sample_rate) as u32,
                strength: weight * lerp(0.85, 1.15, rng.unipolar()),
                seconds: kind.contact_seconds * softness * lerp(0.8, 1.25, rng.unipolar()),
            };
            at += kind.touch_gap * softness * lerp(0.5, 1.5, rng.unipolar());
        }

        let mut ring = Body::silent();
        let (low, high) = kind.ring_hz;
        for i in 0..RINGS {
            let x = i as f32 / (RINGS - 1) as f32;
            let hz = low * (high / low).powf(x) * lerp(0.93, 1.07, rng.unipolar()) * tone;
            // Low stones ring neither longer nor in the range of wood.
            let seconds = (110.0 / (PI * hz)).min(0.009) * long;
            let gain =
                (hz / 2_500.0).min(1.0).powi(3) * kind.ring_level * lerp(0.3, 1.0, rng.unipolar());
            ring.set(i, hz, seconds, gain, 0.6 * rng.bipolar(), sample_rate);
        }

        let mut chips = [Chip::default(); CHIPS];
        let mut at = 0.035 * long.sqrt();
        for (i, chip) in chips.iter_mut().enumerate() {
            // Mostly close together, now and then a longer gap.
            let gap = 0.008 - 0.022 * (1.0 - 0.95 * rng.unipolar()).ln();
            at += gap * long.sqrt();
            let quieter = db(-1.7 * i as f32 - 6.0 * rng.unipolar());
            *chip = Chip {
                at: (at * sample_rate) as u32,
                strength: kind.chip_level * lerp(0.4, 1.9, grit) * quieter,
                radius: lerp(0.008, 0.016, rng.unipolar()) / tone,
                parts: draw_parts(&mut rng),
                pan: 0.6 * rng.bipolar(),
            };
        }
        let last = if kind.chip_level > 0.0 { at } else { 0.0 };
        // Seven fade times are 60 dB.
        let tail = 7.0 * (crush[2] + crush[1]).max(0.009 * long);
        let end = last + tail + LAST_ECHO_SECONDS + FADE_OUT_SECONDS;

        Self {
            position: 0,
            length: (end * sample_rate) as u32,
            fade_out: FADE_OUT_SECONDS * sample_rate,
            sample_rate,
            main,
            touches,
            next_touch: 0,
            ring,
            chip: Knock::silent(sample_rate),
            chips,
            next_chip: 0,
            echoes: Echoes::new(&mut rng, sample_rate),
            level: kind.level * lerp(0.55, 1.19, intensity),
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
        if let Some(touch) = self.touches.get(self.next_touch)
            && self.position >= touch.at
        {
            if touch.strength > 0.0 {
                self.main
                    .touch(touch.seconds, touch.strength, self.sample_rate);
            }
            if self.next_touch == 0 {
                self.main.crush(1.0);
            }
            self.next_touch += 1;
        }
        if let Some(chip) = self.chips.get(self.next_chip)
            && self.position >= chip.at
        {
            if chip.strength > 0.0 {
                let crush = [0.5, 0.000_3, 0.001_5];
                self.chip = Knock::new(chip.radius, chip.parts, crush, chip.pan, self.sample_rate);
                self.chip.touch(0.000_2, chip.strength, self.sample_rate);
                self.chip.crush(chip.strength);
            }
            self.next_chip += 1;
        }

        let (force, main) = self.main.process(self.rng.bipolar());
        let ring = self.ring.process(force);
        let (_, chip) = self.chip.process(self.rng.bipolar());
        let out = [0, 1].map(|i| main[i] + ring[i] + chip[i]);
        let out = self.echoes.process(out);

        let remaining = (self.length - self.position - 1) as f32;
        let gain = self.level * (remaining / self.fade_out).min(1.0);
        self.position += 1;
        out.map(|v| limit(v * gain))
    }
}
