//! Guarantees for sounds that play until they are stopped.

mod common;

use ambiton_core::engine::engine;
use ambiton_core::patch::{Category, PARAM_COUNT, Patch};
use ambiton_core::render::{peak, render_loop};
use ambiton_core::voice::Voice;
use common::{Limits, SR, patch, variants};

const CATEGORIES: [Category; 2] = [Category::Ambience, Category::Engines];

fn limits(category: Category) -> Limits {
    Limits {
        category,
        seconds: (3.9, 4.1),
        floor: |_| 0.05,
        ends_silent: false,
        quiet_start: false,
    }
}

/// Largest change from one sample to the next.
fn steepest(frames: &[[f32; 2]]) -> f32 {
    let steps = frames.windows(2).map(|w| (w[1][0] - w[0][0]).abs());
    steps.fold(0.0, f32::max)
}

fn all() -> impl Iterator<Item = Patch> {
    CATEGORIES
        .into_iter()
        .flat_map(|c| variants(c).map(move |v| patch(c, v)))
}

#[test]
fn slider_extremes_are_clean_at_common_sample_rates() {
    for category in CATEGORIES {
        common::slider_extremes_are_clean_at_common_sample_rates(limits(category));
    }
}

#[test]
fn seeds_matter_and_repeat() {
    for category in CATEGORIES {
        common::same_seed_is_identical_and_other_seed_differs(category);
    }
}

#[test]
fn sustained_sounds_never_end_by_themselves() {
    for patch in all() {
        let mut voice = Voice::new(&patch, SR);
        let mut last_second = 0.0_f32;
        for i in 0..20 * SR as usize {
            let frame = voice.next_frame();
            assert!(!voice.is_finished());
            if i >= 15 * SR as usize {
                last_second = last_second.max(frame[0].abs());
            }
        }
        assert!(last_second > 0.02, "{patch:?}: {last_second}");
    }
}

#[test]
fn loops_have_no_seam() {
    for patch in all() {
        for seconds in [0.5, 3.0] {
            let frames = render_loop(&patch, SR, seconds);
            assert_eq!(frames.len(), (seconds * SR) as usize);
            let seam = [frames[frames.len() - 1], frames[0]];
            assert!(steepest(&seam) <= steepest(&frames), "{patch:?}");
        }
    }
}

#[test]
fn moving_a_slider_is_heard_at_once_and_does_not_click() {
    for patch in all() {
        for param in 0..PARAM_COUNT {
            let mut ends = [patch, patch];
            ends[0].params[param] = 0.0;
            ends[1].params[param] = 1.0;
            let steady = ends.map(|p| steepest(&render_loop(&p, SR, 3.0)));

            let mut voice = Voice::new(&ends[0], SR);
            let mut still = Voice::new(&ends[0], SR);
            let mut frames = Vec::new();
            for i in 0..SR as usize {
                if i == SR as usize / 2 {
                    voice.tune(ends[1].params);
                }
                frames.push(voice.next_frame());
                if i < SR as usize / 2 {
                    assert_eq!(Some(&still.next_frame()), frames.last());
                }
            }
            let differs = frames[SR as usize * 6 / 10..]
                .iter()
                .any(|f| (f[0] - still.next_frame()[0]).abs() > 0.01);
            assert!(differs, "{patch:?} {param}");
            let allowed = 1.3 * steady[0].max(steady[1]);
            assert!(steepest(&frames) <= allowed, "{patch:?} {param}");
        }
    }
}

#[test]
fn stop_lets_the_sound_die_away() {
    for patch in all() {
        let (mut control, mut engine) = engine(SR, 1.0);
        control.play(patch);
        let mut block = [[0.0; 2]; 480];
        for _ in 0..100 {
            engine.process(&mut block);
        }
        control.stop();
        let mut peaks = [0.0; 50];
        for loudest in &mut peaks {
            engine.process(&mut block);
            *loudest = peak(&block);
        }
        assert!(peaks[5] > 0.01, "{patch:?} stopped at once");
        assert!(peaks[36..].iter().all(|&p| p == 0.0), "{patch:?}");
    }
}
