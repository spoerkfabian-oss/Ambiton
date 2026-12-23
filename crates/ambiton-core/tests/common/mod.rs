//! Guarantees every one-shot category has to keep, shared by their tests.

// Each test binary uses a different part.
#![allow(dead_code)]

use ambiton_core::dsp::Rng;
use ambiton_core::patch::{Category, PARAM_COUNT, Param, Patch};
use ambiton_core::render::{peak, render};
use std::ops::RangeInclusive;

pub const SR: f32 = 48_000.0;
pub const RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

/// What differs between categories.
#[derive(Clone, Copy)]
pub struct Limits {
    pub category: Category,
    /// Shortest and longest allowed duration.
    pub seconds: (f32, f32),
    /// The quietest a variant may get at any slider position.
    pub floor: fn(u8) -> f32,
    /// Whether the first sample has to be near silence. A hit may start loud.
    pub quiet_start: bool,
    /// Loops do not end in silence.
    pub ends_silent: bool,
}

pub fn variants(category: Category) -> std::ops::Range<u8> {
    0..category.variants().len() as u8
}

pub fn patch(category: Category, variant: u8) -> Patch {
    Patch {
        category,
        variant,
        ..Patch::default()
    }
}

pub fn check(limits: Limits, patch: &Patch, sr: f32) {
    let frames = render(patch, sr);
    let seconds = frames.len() as f32 / sr;
    let range: RangeInclusive<f32> = limits.seconds.0..=limits.seconds.1;
    assert!(range.contains(&seconds), "{seconds}s {patch:?}");
    assert!(frames.iter().flatten().all(|v| v.is_finite()), "{patch:?}");
    let p = peak(&frames);
    assert!(
        ((limits.floor)(patch.variant)..=1.0).contains(&p),
        "peak {p} {patch:?}"
    );
    // Ends close to silence, and starts there unless the sound is a hit.
    let first = frames.first().filter(|_| limits.quiet_start);
    let last = frames.last().filter(|_| limits.ends_silent);
    for edge in [first, last].into_iter().flatten() {
        assert!(
            edge[0].abs().max(edge[1].abs()) < 1.0e-3,
            "{edge:?} {patch:?}"
        );
    }
    // The two channels must not cancel in mono.
    let mono = frames
        .iter()
        .fold(0.0_f32, |m, [l, r]| m.max((0.5 * (l + r)).abs()));
    assert!(mono > 0.5 * p, "mono {mono} of {p} {patch:?}");
}

/// Runs `f` for every variant, each on its own thread.
pub fn for_each_variant(category: Category, f: impl Fn(u8) + Sync) {
    std::thread::scope(|s| {
        for variant in variants(category) {
            let f = &f;
            s.spawn(move || f(variant));
        }
    });
}

pub fn random_patches_are_clean_and_audible(limits: Limits) {
    for_each_variant(limits.category, |variant| {
        let mut rng = Rng::new(42 + u64::from(variant));
        for _ in 0..80 {
            let patch = Patch {
                params: std::array::from_fn(|_| rng.unipolar()),
                seed: rng.next_u64(),
                ..patch(limits.category, variant)
            };
            check(limits, &patch, SR);
        }
    });
}

pub fn slider_extremes_are_clean_at_common_sample_rates(limits: Limits) {
    for_each_variant(limits.category, |variant| {
        for sr in RATES {
            for corner in 0..1u32 << PARAM_COUNT {
                let patch = Patch {
                    params: std::array::from_fn(|i| ((corner >> i) & 1) as f32),
                    ..patch(limits.category, variant)
                };
                check(limits, &patch, sr);
            }
        }
    });
}

pub fn same_seed_is_identical_and_other_seed_differs(category: Category) {
    for variant in variants(category) {
        let a = patch(category, variant);
        assert_eq!(render(&a, SR), render(&a, SR), "{variant}");
        assert_ne!(
            render(&a, SR),
            render(&Patch { seed: 2, ..a }, SR),
            "{variant}"
        );
    }
}

/// Sign changes per sample, a rough measure of how high a sound is.
pub fn crossings(patch: &Patch) -> f32 {
    let f = render(patch, SR);
    let n = f
        .windows(2)
        .filter(|w| (w[0][0] < 0.0) != (w[1][0] < 0.0))
        .count();
    n as f32 / f.len() as f32
}

pub fn decay_slider_lengthens_and_pitch_slider_raises(category: Category) {
    for variant in variants(category) {
        let base = patch(category, variant);
        let (mut short, mut long, mut low, mut high) = (base, base, base, base);
        short.set(Param::Decay, 0.2);
        long.set(Param::Decay, 0.8);
        low.set(Param::Pitch, 0.1);
        high.set(Param::Pitch, 0.9);
        assert!(
            render(&long, SR).len() > render(&short, SR).len(),
            "{variant}"
        );
        assert!(crossings(&high) > crossings(&low), "{variant}");
    }
}
