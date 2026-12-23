//! Sound-level guarantees of the Whooshes, UI and Sci-Fi categories.

mod common;

use ambiton_core::dsp::Svf;
use ambiton_core::patch::{Category, Param, Patch};
use ambiton_core::render::{peak, render};
use common::{Limits, RATES, SR, patch, variants};

const CATEGORIES: [Limits; 3] = [
    Limits {
        category: Category::Whooshes,
        seconds: (0.08, 6.0),
        floor: |_| 0.1,
        quiet_start: true,
        ends_silent: true,
    },
    Limits {
        category: Category::Ui,
        seconds: (0.028, 0.4),
        floor: |_| 0.08,
        quiet_start: true,
        ends_silent: true,
    },
    Limits {
        category: Category::SciFi,
        seconds: (0.08, 6.0),
        floor: |_| 0.1,
        quiet_start: true,
        ends_silent: true,
    },
];

#[test]
fn random_patches_are_clean_and_audible() {
    for limits in CATEGORIES {
        common::random_patches_are_clean_and_audible(limits);
    }
}

#[test]
fn slider_extremes_are_clean_at_common_sample_rates() {
    for limits in CATEGORIES {
        common::slider_extremes_are_clean_at_common_sample_rates(limits);
    }
}

#[test]
fn same_seed_is_identical_and_other_seed_differs() {
    for limits in CATEGORIES {
        common::same_seed_is_identical_and_other_seed_differs(limits.category);
    }
}

#[test]
fn decay_slider_lengthens_and_pitch_slider_raises() {
    for limits in CATEGORIES {
        common::decay_slider_lengthens_and_pitch_slider_raises(limits.category);
    }
}

#[test]
fn every_slider_changes_every_variant() {
    for limits in CATEGORIES {
        for variant in variants(limits.category) {
            for param in Param::ALL {
                let base = patch(limits.category, variant);
                let (mut low, mut high) = (base, base);
                low.set(param, 0.1);
                high.set(param, 0.9);
                assert_ne!(
                    render(&low, SR),
                    render(&high, SR),
                    "{:?} {variant} {param:?}",
                    limits.category
                );
            }
        }
    }
}

#[test]
fn size_stretches_and_intensity_is_louder() {
    for limits in CATEGORIES {
        for variant in variants(limits.category) {
            let base = patch(limits.category, variant);
            let (mut small, mut large, mut soft, mut hard) = (base, base, base, base);
            small.set(Param::Size, 0.1);
            large.set(Param::Size, 0.9);
            soft.set(Param::Intensity, 0.1);
            hard.set(Param::Intensity, 0.9);
            let at = format!("{:?} {variant}", limits.category);
            assert!(render(&large, SR).len() > render(&small, SR).len(), "{at}");
            assert!(peak(&render(&hard, SR)) > peak(&render(&soft, SR)), "{at}");
        }
    }
}

/// Energy around `hz`, averaged over seeds because noise differs by rate.
fn energy(base: Patch, hz: f32, sr: f32) -> f32 {
    (0..30)
        .map(|seed| {
            let mut filter = Svf::new(hz, 1.0, sr);
            render(&Patch { seed, ..base }, sr)
                .iter()
                .map(|f| filter.process(0.5 * (f[0] + f[1])).band.powi(2))
                .sum::<f32>()
                / sr
        })
        .sum()
}

#[test]
fn noise_level_does_not_depend_on_the_sample_rate() {
    // Variants that are mostly noise, quiet enough to stay below the limiter.
    for (category, variant, hz) in [
        (Category::Whooshes, 0, 2_500.0),
        (Category::Whooshes, 2, 500.0),
        (Category::SciFi, 1, 2_500.0),
    ] {
        let mut base = patch(category, variant);
        base.set(Param::Intensity, 0.3);
        let reference = energy(base, hz, SR);
        for sr in RATES {
            let ratio = energy(base, hz, sr) / reference;
            assert!(
                (0.83..1.2).contains(&ratio),
                "{category:?} {variant} at {sr}: {ratio}"
            );
        }
    }
}
