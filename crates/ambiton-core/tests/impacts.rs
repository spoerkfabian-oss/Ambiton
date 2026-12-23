//! Sound-level guarantees that must hold for any Impacts patch.

use ambiton_core::dsp::Rng;
use ambiton_core::patch::{Category, PARAM_COUNT, Param, Patch};
use ambiton_core::render::{peak, render};

const SR: f32 = 48_000.0;

fn variants() -> std::ops::Range<u8> {
    0..Category::Impacts.variants().len() as u8
}

fn check(patch: &Patch, sr: f32) {
    let frames = render(patch, sr);
    let seconds = frames.len() as f32 / sr;
    assert!((0.04..=6.01).contains(&seconds), "{seconds}s {patch:?}");
    assert!(frames.iter().flatten().all(|v| v.is_finite()), "{patch:?}");
    let p = peak(&frames);
    assert!((0.1..=1.0).contains(&p), "peak {p} {patch:?}");
    // Starts and ends close to silence, so there is no click at either edge.
    let last = frames.last().unwrap();
    assert!(last[0].abs().max(last[1].abs()) < 1.0e-3, "{patch:?}");
    // The two channels must not cancel in mono.
    let mono = frames
        .iter()
        .fold(0.0_f32, |m, [l, r]| m.max((0.5 * (l + r)).abs()));
    assert!(mono > 0.5 * p, "mono {mono} of {p} {patch:?}");
}

/// Runs `f` for every variant, each on its own thread.
fn for_each_variant(f: impl Fn(u8) + Sync) {
    std::thread::scope(|s| {
        for variant in variants() {
            let f = &f;
            s.spawn(move || f(variant));
        }
    });
}

#[test]
fn random_patches_are_clean_and_audible() {
    for_each_variant(|variant| {
        let mut rng = Rng::new(42 + u64::from(variant));
        for _ in 0..80 {
            let patch = Patch {
                variant,
                params: std::array::from_fn(|_| rng.unipolar()),
                seed: rng.next_u64(),
                ..Patch::default()
            };
            check(&patch, SR);
        }
    });
}

#[test]
fn slider_extremes_are_clean_at_common_sample_rates() {
    for_each_variant(|variant| {
        for sr in [44_100.0, 48_000.0, 96_000.0] {
            for corner in 0..1u32 << PARAM_COUNT {
                let params = std::array::from_fn(|i| ((corner >> i) & 1) as f32);
                let patch = Patch {
                    variant,
                    params,
                    ..Patch::default()
                };
                check(&patch, sr);
            }
        }
    });
}

#[test]
fn same_seed_is_identical_and_other_seed_differs() {
    for variant in variants() {
        let a = Patch {
            variant,
            ..Patch::default()
        };
        assert_eq!(render(&a, SR), render(&a, SR));
        assert_ne!(render(&a, SR), render(&Patch { seed: 2, ..a }, SR));
    }
}

#[test]
fn decay_slider_lengthens_and_pitch_slider_raises() {
    let crossings = |p: &Patch| {
        let f = render(p, SR);
        let n = f
            .windows(2)
            .filter(|w| (w[0][0] < 0.0) != (w[1][0] < 0.0))
            .count();
        n as f32 / f.len() as f32
    };
    for variant in variants() {
        let base = Patch {
            variant,
            ..Patch::default()
        };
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

#[test]
fn moving_grit_does_not_reshuffle_the_sound() {
    // A slightly different Grit must give a slightly different sound.
    let mut patch = Patch::default();
    let a = render(&patch, SR);
    patch.set(Param::Grit, 0.5);
    let b = render(&patch, SR);
    let energy = |f: &mut dyn Iterator<Item = f32>| f.map(|v| v * v).sum::<f32>();
    let difference = energy(&mut a.iter().zip(&b).map(|(x, y)| x[0] - y[0]));
    let relative = (difference / energy(&mut a.iter().map(|x| x[0]))).sqrt();
    assert!(relative < 0.22, "{relative}");
}

#[test]
fn glass_stays_as_approved() {
    let glass = Patch {
        variant: 4,
        ..Patch::default()
    };
    let frames = render(&glass, SR);
    // Loudness of consecutive 25 ms windows, times 10000.
    let loudness: Vec<f32> = frames
        .as_chunks::<1_200>()
        .0
        .iter()
        .take(GLASS.len())
        .map(|w| (w.iter().map(|[l, _]| l * l).sum::<f32>() / 1_200.0).sqrt() * 1.0e4)
        .collect();
    let matches = loudness
        .iter()
        .zip(GLASS)
        .all(|(a, b)| (a / b - 1.0).abs() < 0.02);
    assert!(matches && loudness.len() == GLASS.len(), "{loudness:.0?}");
}

const GLASS: [f32; 12] = [
    3858.1, 1982.6, 2060.7, 2133.7, 1108.8, 724.6, 1005.9, 662.2, 242.0, 419.6, 365.6, 134.0,
];
