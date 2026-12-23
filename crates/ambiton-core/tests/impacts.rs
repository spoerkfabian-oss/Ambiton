//! Sound-level guarantees that must hold for any Impacts patch.

mod common;

use ambiton_core::dsp::Svf;
use ambiton_core::patch::{Category, Param, Patch};
use ambiton_core::render::{peak, render};
use common::{Limits, SR};

const IMPACTS: Limits = Limits {
    category: Category::Impacts,
    seconds: (0.04, 6.01),
    // A soft step and the lightest tap of tiny pebbles are quiet.
    floor: |variant| if matches!(variant, 0 | 5) { 0.05 } else { 0.1 },
    quiet_start: false,
    ends_silent: true,
};

#[test]
fn random_patches_are_clean_and_audible() {
    common::random_patches_are_clean_and_audible(IMPACTS);
}

#[test]
fn slider_extremes_are_clean_at_common_sample_rates() {
    common::slider_extremes_are_clean_at_common_sample_rates(IMPACTS);
}

#[test]
fn same_seed_is_identical_and_other_seed_differs() {
    common::same_seed_is_identical_and_other_seed_differs(Category::Impacts);
}

#[test]
fn decay_slider_lengthens_and_pitch_slider_raises() {
    common::decay_slider_lengthens_and_pitch_slider_raises(Category::Impacts);
}

#[test]
fn moving_grit_does_not_reshuffle_the_sound() {
    for variant in [0, 3, 5] {
        // Averaged over seeds: how alike the sounds are, from 0 to 1.
        let seeds = 20;
        let likeness = (0..seeds)
            .map(|seed| {
                let mut patch = Patch {
                    variant,
                    seed,
                    ..Patch::default()
                };
                patch.set(Param::Grit, 0.35);
                let a = render(&patch, SR);
                patch.set(Param::Grit, 0.45);
                let b = render(&patch, SR);
                let dot = |x: &[[f32; 2]], y: &[[f32; 2]]| {
                    x.iter().zip(y).map(|(x, y)| x[0] * y[0]).sum::<f32>()
                };
                dot(&a, &b) / (dot(&a, &a) * dot(&b, &b)).sqrt()
            })
            .sum::<f32>()
            / seeds as f32;
        assert!(likeness > 0.98, "variant {variant}: {likeness}");
    }
}

#[test]
fn noise_level_does_not_depend_on_the_sample_rate() {
    // Footstep, whose bright part is mostly noise.
    let brightness = |sr: f32| {
        // Averaged over seeds, because the noise itself differs by rate.
        (0..60)
            .map(|seed| {
                let patch = Patch {
                    params: [0.5, 0.5, 0.5, 0.0, 0.3],
                    seed,
                    ..Patch::default()
                };
                let mut filter = Svf::new(2_500.0, 1.0, sr);
                let frames = render(&patch, sr);
                frames
                    .iter()
                    .map(|f| filter.process(f[0]).band.powi(2))
                    .sum::<f32>()
                    / sr
            })
            .sum::<f32>()
    };
    let ratio = brightness(96_000.0) / brightness(48_000.0);
    assert!((0.85..1.18).contains(&ratio), "{ratio}");
}

#[test]
fn approved_materials_stay_as_they_are() {
    for (variant, approved) in [(2, METAL), (4, GLASS)] {
        let patch = Patch {
            variant,
            ..Patch::default()
        };
        // Loudness of consecutive 25 ms windows, times 10000.
        let loudness: Vec<f32> = render(&patch, SR)
            .as_chunks::<1_200>()
            .0
            .iter()
            .take(approved.len())
            .map(|w| (w.iter().map(|[l, _]| l * l).sum::<f32>() / 1_200.0).sqrt() * 1.0e4)
            .collect();
        let same = loudness.len() == approved.len()
            && loudness
                .iter()
                .zip(approved)
                .all(|(a, b)| (a / b - 1.0).abs() < 0.02);
        assert!(same, "variant {variant}: {loudness:.0?}");
    }
}

const METAL: [f32; 12] = [
    4298.0, 3918.0, 3781.1, 3460.9, 3136.7, 2742.6, 2399.5, 2068.0, 1822.6, 1642.5, 1510.8, 1345.7,
];
const GLASS: [f32; 12] = [
    3858.1, 1982.6, 2060.7, 2133.7, 1108.8, 724.6, 1005.9, 662.2, 242.0, 419.6, 365.6, 134.0,
];

#[test]
fn stone_never_rings_like_wood_and_grit_always_matters() {
    for variant in [3, 5] {
        for corner in 0..16_u32 {
            let bit = |i: u32| ((corner >> i) & 1) as f32;
            let mut patch = Patch {
                variant,
                params: [bit(0), bit(1), bit(2), 0.0, bit(3)],
                ..Patch::default()
            };
            // Before the first chip falls.
            let hit = |patch: &Patch| render(patch, SR)[..480].to_vec();
            let smooth = hit(&patch);
            patch.set(Param::Grit, 0.4);
            assert_ne!(smooth, hit(&patch), "{patch:?}");

            // Quiet before the final fade, so nothing is cut off.
            let frames = render(&patch, SR);
            let end = &frames[frames.len() - 720..frames.len() - 480];
            assert!(peak(end) < 0.004 * peak(&frames), "{patch:?}");
        }
    }
}
