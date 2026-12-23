//! Guarantees for sounds that play until they are stopped.

mod common;

use ambiton_core::dsp::Svf;
use ambiton_core::engine::engine;
use ambiton_core::patch::{Category, PARAM_COUNT, Param, Patch};
use ambiton_core::render::{peak, render_loop};
use ambiton_core::voice::Voice;
use common::{Limits, SR, patch, variants};

const CATEGORIES: [Category; 2] = [Category::Ambience, Category::Engines];

fn limits(category: Category) -> Limits {
    Limits {
        category,
        seconds: (3.9, 4.1),
        // Rumble at its lowest and calmest is a far-off murmur.
        floor: |_| 0.02,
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

fn rms(frames: &[[f32; 2]]) -> f32 {
    let sum: f32 = frames.iter().flatten().map(|v| v * v).sum();
    (sum / (2 * frames.len()) as f32).sqrt()
}

/// Loudness in dB of the part that repeats `times` times within `frames`.
fn repeating(frames: &[[f32; 2]], times: f64) -> f32 {
    let step = std::f64::consts::TAU * times / frames.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, [l, r]) in frames.iter().enumerate() {
        let (sin, cos) = (step * i as f64).sin_cos();
        re += f64::from(l + r) * cos;
        im += f64::from(l + r) * sin;
    }
    (10.0 * (re * re + im * im).log10()) as f32
}

#[test]
fn every_engine_has_the_rhythm_of_its_cylinders() {
    const SECONDS: f32 = 4.0;
    let orders = |variant: u8, rpm: f32| {
        let frames = render_loop(&patch(Category::Engines, variant), SR, SECONDS);
        let cycles = (rpm / 120.0 * SECONDS).round() as usize;
        let levels: Vec<_> = (1..=16)
            .map(|i| repeating(&frames, (i * cycles) as f64))
            .collect();
        levels
    };
    // Order n/2 is at index n - 1 of the half orders.
    let strongest = |levels: &[f32]| (1..=6).max_by(|&a, &b| levels[a].total_cmp(&levels[b]));
    let car = orders(0, 2_100.0);
    let v8 = orders(1, 2_000.0);
    let truck = orders(2, 1_050.0);
    let motorbike = orders(3, 3_600.0);
    assert_eq!(strongest(&car), Some(3), "four cylinders: {car:?}");
    assert_eq!(strongest(&truck), Some(5), "six cylinders: {truck:?}");
    // The sides of a V8 fire unevenly, which is heard as strong half orders.
    assert!(v8[2].max(v8[4]) > v8[7] - 10.0, "{v8:?}");
    assert!(car[2].max(car[4]) < car[3] - 15.0, "{car:?}");
    // The shots of a V4 come in pairs, which is no even beat either.
    assert!(motorbike[2] > motorbike[3] - 10.0, "{motorbike:?}");
}

#[test]
fn an_engine_does_not_stumble_where_its_loop_starts_again() {
    // Turns per minute, and shots per cycle that are heard most.
    for (variant, rpm, shots) in [(0, 2_100.0, 4), (1, 2_000.0, 8), (2, 1_050.0, 6)] {
        let mut patch = patch(Category::Engines, variant);
        patch.set(Param::Decay, 0.0);
        patch.set(Param::Grit, 0.0);
        // Lengths that hold no whole number of cycles by themselves.
        for uneven in [0.38, 0.44] {
            let cycles = 12;
            let seconds = (cycles as f32 + uneven) * 120.0 / rpm;
            let frames = render_loop(&patch, SR, seconds);
            // A steady beat repeats exactly this often. A stumble spreads it.
            let beat = repeating(&frames, (cycles * shots) as f64);
            for near in [cycles * shots - 1, cycles * shots + 1] {
                let stray = repeating(&frames, near as f64);
                assert!(stray < beat - 20.0, "{variant} {seconds} s: {stray} {beat}");
            }
            // Equal pulses must not add up to more where both parts overlap.
            let (blended, rest) = frames.split_at(SR as usize / 2);
            let change = rms(&blended[6_000..18_000]) / rms(rest);
            assert!((0.85..1.15).contains(&change), "{variant}: {change}");
        }
    }
}

#[test]
fn an_uneven_engine_keeps_its_tone_where_its_loop_starts_again() {
    // The speed wanders, but has to be back in step at the end of the loop.
    const SECONDS: f32 = 4.0;
    const WINDOW: usize = 4_800;
    // Turns per minute at Pitch 0.8, and shots per cycle.
    for (variant, rpm, shots) in [
        (0, 2_100.0 * 0.9_f32.exp2(), 4.0),
        (1, 2_000.0 * 1.08_f32.exp2(), 8.0),
    ] {
        for (motion, seed) in [0.5, 0.75]
            .into_iter()
            .flat_map(|m| (1..=12).map(move |s| (m, s)))
        {
            let mut patch = Patch {
                seed,
                ..patch(Category::Engines, variant)
            };
            patch.set(Param::Pitch, 0.8);
            patch.set(Param::Decay, motion);
            let frames = render_loop(&patch, SR, SECONDS);
            let hz = (rpm / 120.0 * SECONDS).round() / SECONDS * shots;
            let times = f64::from(hz) * WINDOW as f64 / f64::from(SR);
            let levels: Vec<_> = frames
                .chunks_exact(WINDOW)
                .map(|w| repeating(w, times))
                .collect();
            // Both parts are blended within the first half second. The drift alone
            // weakens a window too, so the rest of the loop is the measure.
            let weakest = |part: &[f32]| part.iter().copied().fold(f32::MAX, f32::min);
            let (seam, rest) = (weakest(&levels[..5]), weakest(&levels[5..]));
            assert!(
                seam > rest - 5.0,
                "{variant} {motion} {seed}: {seam} {rest}"
            );
        }
    }
}

/// Loudness in LUFS as in ITU-R BS.1770, without gating. Expects 48 kHz.
fn loudness(frames: &[[f32; 2]]) -> f64 {
    // A shelf for the head, then a high-pass: b0, b1, b2, a1, a2.
    const FILTERS: [[f64; 5]; 2] = [
        [
            1.53512485958697,
            -2.69169618940638,
            1.19839281085285,
            -1.69065929318241,
            0.73248077421585,
        ],
        [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621],
    ];
    let mut sum = 0.0;
    for channel in 0..2 {
        let mut state = [[0.0; 2]; 2];
        for frame in frames {
            let mut x = f64::from(frame[channel]);
            for ([b0, b1, b2, a1, a2], [s1, s2]) in FILTERS.into_iter().zip(&mut state) {
                let y = b0 * x + *s1;
                *s1 = b1 * x - a1 * y + *s2;
                *s2 = b2 * x - a2 * y;
                x = y;
            }
            sum += x * x;
        }
    }
    -0.691 + 10.0 * (sum / frames.len() as f64).log10()
}

#[test]
fn sustained_sounds_have_the_loudness_the_owner_asked_for() {
    let levels: Vec<_> = all()
        .map(|p| (p, loudness(&render_loop(&p, SR, 20.0))))
        .collect();
    for (patch, lufs) in &levels {
        println!("{:?} {} {lufs:.1}", patch.category, patch.variant);
    }
    for (patch, lufs) in levels {
        // Wind lies behind other sounds, so it is quieter.
        let wanted = match patch.category {
            Category::Ambience => -26.0,
            _ => -20.0,
        };
        assert!((lufs - wanted).abs() < 1.5, "{patch:?}: {lufs}");
    }
}

/// Level of what lies above 2 kHz, and its share of the whole sound, in dB.
fn highs(patch: &Patch) -> (f32, f32) {
    let frames = render_loop(patch, SR, 4.0);
    let mut filter = Svf::new(2_000.0, 0.7, SR);
    let high: Vec<_> = frames
        .iter()
        .map(|[l, r]| [filter.process(0.5 * (l + r)).high; 2])
        .collect();
    let level = 20.0 * rms(&high).log10();
    (level, level - 20.0 * rms(&frames).log10())
}

#[test]
fn rushing_gas_gives_engines_highs_that_grow_with_load_and_speed() {
    // Car has the sound the owner approved. The others are darker on purpose.
    let (_, car) = highs(&patch(Category::Engines, 0));
    assert!(car > -17.0, "{car}");
    for variant in 0..5 {
        let usual = patch(Category::Engines, variant);
        for param in [Param::Intensity, Param::Pitch] {
            let [low, high] = [0.2, 0.9].map(|value| {
                let mut patch = usual;
                patch.set(param, value);
                highs(&patch).0
            });
            assert!(high > low + 1.0, "{variant} {param:?}: {low} {high}");
        }
    }
}

#[test]
fn a_v8_never_drops_out_while_it_revs_up() {
    let mut patch = patch(Category::Engines, 1);
    let levels: Vec<_> = (0..=20)
        .map(|i| {
            patch.set(Param::Pitch, i as f32 / 20.0);
            20.0 * rms(&render_loop(&patch, SR, 3.0)).log10()
        })
        .collect();
    println!("{levels:.1?}");
    for pair in levels.windows(2) {
        assert!((pair[1] - pair[0]).abs() < 3.5, "{levels:.1?}");
    }
    // Between the middle and full speed as well.
    let upper = levels[10..].iter().copied();
    let range = upper.clone().fold(f32::MIN, f32::max) - upper.fold(f32::MAX, f32::min);
    assert!(range < 6.0, "{range} {levels:.1?}");
}

#[test]
fn short_wind_loops_are_neither_a_lull_nor_a_storm() {
    let levels: Vec<_> = (1..=24)
        .map(|seed| {
            let patch = Patch {
                seed,
                ..patch(Category::Ambience, 0)
            };
            20.0 * rms(&render_loop(&patch, SR, 4.0)).log10()
        })
        .collect();
    let range = levels.iter().copied().fold(f32::MIN, f32::max)
        - levels.iter().copied().fold(f32::MAX, f32::min);
    println!("{range} {levels:.1?}");
    assert!(range < 5.0, "{range} {levels:.1?}");
}

#[test]
fn highs_do_not_depend_on_the_sample_rate() {
    for patch in all() {
        let [low, high] = [48_000.0, 192_000.0].map(|sr| {
            let frames = render_loop(&patch, sr, 4.0);
            let mut filter = Svf::new(2_000.0, 0.7, sr);
            // Only what both rates can hold.
            let mut top = Svf::new(8_000.0, 0.7, sr);
            let band: Vec<_> = frames
                .iter()
                .map(|[l, r]| [top.process(filter.process(0.5 * (l + r)).high).low; 2])
                .collect();
            20.0 * rms(&band).log10()
        });
        println!("{} {low} {high}", patch.variant);
        assert!((high - low).abs() < 2.0, "{patch:?}: {low} {high}");
    }
}

#[test]
fn a_motorbike_is_never_silent_between_two_shots() {
    let frames = render_loop(&patch(Category::Engines, 3), SR, 4.0);
    let mut levels: Vec<_> = frames.chunks_exact(240).map(rms).collect();
    levels.sort_by(f32::total_cmp);
    // The quietest twentieth against the loudest, in dB.
    let gap = 20.0 * (levels[levels.len() * 19 / 20] / levels[levels.len() / 20]).log10();
    assert!(gap < 20.0, "{gap}");
}

#[test]
fn loudness_does_not_depend_on_the_sample_rate() {
    for patch in all() {
        let [low, high] = [48_000.0, 192_000.0].map(|sr| rms(&render_loop(&patch, sr, 4.0)));
        assert!(
            (0.8..1.25).contains(&(high / low)),
            "{patch:?}: {low} {high}"
        );
    }
}
