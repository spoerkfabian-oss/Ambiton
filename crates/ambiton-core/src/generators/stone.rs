//! Two stones knocked together.
//!
//! Stone barely rings. What we hear is one hard contact, which lasts a fraction
//! of a millisecond, a few milliseconds of dense resonance, and two much weaker
//! touches afterwards. Touches that follow closely on each other merge
//! into the sound of dragging, resonances around 1 kHz turn it into wood, and a
//! low thud into a game punch.

use crate::dsp::{Rng, Svf, lerp, octaves};
use crate::patch::{Param, Patch};
use crate::strike::{Body, Contact, Echoes, LAST_ECHO_SECONDS, db, fade_seconds, limit};

/// Modes inside the stones, spread evenly in pitch.
const MODES: usize = 14;
/// First hit, the touches after it and the chips that fall off.
const HITS: usize = 1 + BOUNCES + CHIPS;
const BOUNCES: usize = 2;
const CHIPS: usize = 4;
/// Chips break off only above this Grit.
const CHIP_GRIT: f32 = 0.6;
/// Resonances below this sound like wood, so they are weaker and shorter.
const WOODY_HZ: f32 = 1_500.0;
/// The middle of the Size slider is the stone the owner liked best.
const SIZE_OFFSET: f32 = 0.25;
/// Keeps the grain of the contact apart from the other random details.
const GRAIN_STREAM: u64 = 0x4752_4149;
const FADE_OUT_SECONDS: f32 = 0.01;

#[derive(Clone, Copy, Default)]
struct Hit {
    at: u32,
    strength: f32,
}

pub struct Stone {
    position: u32,
    length: u32,
    fade_out: f32,
    sample_rate: f32,
    rng: Rng,
    grain_rng: Rng,
    /// How rough the surfaces are where they touch.
    grain: f32,
    body: Body<MODES>,
    contact: Contact,
    contact_seconds: f32,
    /// In order of time.
    hits: [Hit; HITS],
    next_hit: usize,
    click_cut: Svf,
    click_pan: [f32; 2],
    echoes: Echoes,
    level: f32,
}

impl Stone {
    pub fn new(patch: &Patch, sample_rate: f32) -> Self {
        let pitch = patch.get(Param::Pitch);
        let size = patch.get(Param::Size) + SIZE_OFFSET;
        let decay = patch.get(Param::Decay);
        let grit = patch.get(Param::Grit);
        let intensity = patch.get(Param::Intensity);
        let mut rng = Rng::new(patch.seed);

        let tone = octaves(pitch, 1.8) * octaves(size, -1.6);
        let ring = octaves(decay, 2.0) * octaves(size, 0.8);

        let mut body = Body::silent();
        for i in 0..MODES {
            let x = (i as f32 + rng.unipolar()) / MODES as f32;
            // From 1 to 9 kHz, strongest in the middle.
            let hz = 1_000.0 * 9.0_f32.powf(x) * tone;
            let woody = (WOODY_HZ / hz).log2().max(0.0);
            let level = -10.0 * (2.0 * x - 1.0).powi(2) - 9.0 * woody + 4.0 * rng.bipolar();
            let seconds = fade_seconds(hz / tone, 45.0, 0.006) * ring * (hz / WOODY_HZ).min(1.0);
            body.set(
                i,
                hz,
                seconds,
                0.42 * db(level),
                0.5 * rng.bipolar(),
                sample_rate,
            );
        }
        body.move_strike_point(&mut rng);

        let mut hits = [Hit::default(); HITS];
        hits[0].strength = 1.0;
        // Each later touch is far enough from the one before to be heard on its
        // own, and much weaker.
        let mut at = 0.0;
        for (i, hit) in hits.iter_mut().enumerate().skip(1).take(BOUNCES) {
            let gap = lerp(0.022, 0.034, rng.unipolar()) * (1.0 - 0.3 * (i - 1) as f32);
            at += gap * ring.sqrt();
            *hit = Hit {
                at: (at * sample_rate) as u32,
                strength: db(-5.0 - 8.0 * i as f32 + 2.0 * rng.bipolar()),
            };
        }
        let bounces_end = at;
        // Chips fall one by one.
        let chips = ((grit - CHIP_GRIT) / (1.0 - CHIP_GRIT)).max(0.0);
        for hit in hits.iter_mut().skip(1 + BOUNCES) {
            at += lerp(0.022, 0.05, rng.unipolar()) * ring.sqrt();
            *hit = Hit {
                at: (at * sample_rate) as u32,
                strength: chips * db(-14.0 - 8.0 * rng.unipolar()),
            };
        }
        let last_hit = if chips > 0.0 { at } else { bounces_end };
        // Seven fade times are 60 dB.
        let end = last_hit + 7.0 * 0.006 * ring + LAST_ECHO_SECONDS + FADE_OUT_SECONDS;

        // Harder hits are shorter and therefore brighter.
        let contact_seconds =
            lerp(0.00042, 0.00013, intensity) * octaves(size, 1.0) / octaves(pitch, 0.8);
        let pan = 0.2 * rng.bipolar();
        Self {
            position: 0,
            length: (end * sample_rate) as u32,
            fade_out: FADE_OUT_SECONDS * sample_rate,
            sample_rate,
            grain_rng: Rng::new(patch.seed ^ GRAIN_STREAM),
            // White noise leaves less in the audible band at higher rates.
            grain: 1.5 * grit * (sample_rate / 48_000.0).sqrt(),
            body,
            contact: Contact::default(),
            contact_seconds,
            hits,
            next_hit: 0,
            click_cut: Svf::new(900.0 * tone, 0.7, sample_rate),
            click_pan: [1.0 - pan, 1.0 + pan],
            echoes: Echoes::new(&mut rng, sample_rate),
            level: lerp(0.4, 1.1, intensity),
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
        if let Some(hit) = self.hits.get(self.next_hit)
            && self.position >= hit.at
        {
            if self.next_hit > 0 {
                self.body.move_strike_point(&mut self.rng);
            }
            // Later touches are lighter and never quite the same.
            let seconds = self.contact_seconds * lerp(0.7, 1.3, self.rng.unipolar());
            self.contact = Contact::new(seconds, hit.strength, self.sample_rate);
            self.next_hit += 1;
        }
        let (force, change) = self.contact.next_force();
        let ringing = self.body.process(force);
        let rough = change * (1.0 + self.grain * self.grain_rng.bipolar());
        let click = 0.6 * self.click_cut.process(rough).high;
        let dry = [
            ringing[0] + click * self.click_pan[0],
            ringing[1] + click * self.click_pan[1],
        ];
        // Half the usual echoes: more of them smear the clack into a scrape.
        let echoed = self.echoes.process(dry);
        let out = [0, 1].map(|i| 0.5 * (dry[i] + echoed[i]));

        let remaining = (self.length - self.position - 1) as f32;
        let gain = self.level * (remaining / self.fade_out).min(1.0);
        self.position += 1;
        out.map(|v| limit(v * gain))
    }
}
