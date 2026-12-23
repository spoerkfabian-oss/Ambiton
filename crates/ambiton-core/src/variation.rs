//! Chooses new sounds by chance: surprising ones, or siblings of a given one.

use crate::dsp::{Rng, lerp};
use crate::patch::{PARAM_COUNT, Param, Patch};

/// Most a full-strength variation moves a slider, to either side.
const VARIATION_REACH: f32 = 0.2;

/// The part of a slider's range that reliably sounds good.
fn usable_range(param: Param) -> (f32, f32) {
    match param {
        Param::Pitch => (0.2, 0.8),
        Param::Size => (0.2, 0.85),
        Param::Decay => (0.2, 0.75),
        Param::Grit => (0.05, 0.65),
        Param::Intensity => (0.45, 0.95),
    }
}

/// A random sound of the same kind as `patch`. Values near the middle of their
/// usable range come up more often than its edges.
pub fn randomize(patch: &Patch, rng: &mut Rng) -> Patch {
    let mut out = *patch;
    for param in Param::ALL {
        let (low, high) = usable_range(param);
        let centred = 0.5 * (rng.unipolar() + rng.unipolar());
        out.set(param, lerp(low, high, centred));
    }
    out.seed = rng.next_u64();
    out
}

/// A sibling of `patch`. An `amount` of 0 keeps the sliders and changes only the
/// natural randomness, 1 also moves every slider noticeably.
pub fn vary(patch: &Patch, amount: f32, rng: &mut Rng) -> Patch {
    let mut out = *patch;
    let offsets: [f32; PARAM_COUNT] = std::array::from_fn(|_| rng.bipolar());
    for (param, offset) in Param::ALL.into_iter().zip(offsets) {
        let value = patch.get(param) + offset * VARIATION_REACH * amount.clamp(0.0, 1.0);
        out.set(param, value.clamp(0.0, 1.0));
    }
    out.seed = rng.next_u64();
    out
}

/// `count` sounds for a batch: `patch` itself, then its variations. The same
/// arguments always give the same batch, another `seed` gives other variations.
pub fn batch(patch: &Patch, amount: f32, count: usize, seed: u64) -> Vec<Patch> {
    let mut rng = Rng::new(seed);
    std::iter::once(*patch)
        .chain(std::iter::repeat_with(|| vary(patch, amount, &mut rng)))
        .take(count)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn randomize_stays_usable_and_keeps_the_kind() {
        let start = Patch {
            variant: 3,
            ..Patch::default()
        };
        let mut rng = Rng::new(5);
        for _ in 0..1_000 {
            let p = randomize(&start, &mut rng);
            assert_eq!((p.category, p.variant), (start.category, 3));
            for param in Param::ALL {
                let (low, high) = usable_range(param);
                assert!((low..=high).contains(&p.get(param)));
            }
        }
        assert_ne!(randomize(&start, &mut rng), randomize(&start, &mut rng));
    }

    #[test]
    fn variations_stay_close_and_in_range() {
        let mut start = Patch::default();
        start.set(Param::Grit, 0.0);
        start.set(Param::Intensity, 1.0);
        let mut rng = Rng::new(5);
        for _ in 0..1_000 {
            let p = vary(&start, 0.5, &mut rng);
            for param in Param::ALL {
                let value = p.params[param as usize];
                assert!((0.0..=1.0).contains(&value));
                assert!((value - start.get(param)).abs() <= 0.5 * VARIATION_REACH + 1.0e-6);
            }
        }
        let same_sliders = vary(&start, 0.0, &mut rng);
        assert_eq!(same_sliders.params, start.params);
        assert_ne!(same_sliders.seed, start.seed);
    }

    #[test]
    fn a_batch_starts_with_the_original_and_is_repeatable() {
        let start = Patch::default();
        let sounds = batch(&start, 0.5, 20, 7);
        assert_eq!(sounds.len(), 20);
        assert_eq!(sounds[0], start);
        assert_eq!(sounds, batch(&start, 0.5, 20, 7));
        assert_ne!(sounds[1..], batch(&start, 0.5, 20, 8)[1..]);
        for (i, a) in sounds.iter().enumerate() {
            assert!(sounds[i + 1..].iter().all(|b| a.seed != b.seed));
        }
        assert!(batch(&start, 0.5, 0, 7).is_empty());
    }
}
