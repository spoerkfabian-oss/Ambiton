//! Two sounds, A and B, to switch between. Each has its own undo history.

use crate::history::History;
use ambiton_core::patch::Patch;

#[derive(Default)]
pub struct Compare {
    /// The sound that is not on screen. `None` until B is used for the first time.
    other: Option<(Patch, History)>,
    is_b: bool,
}

impl Compare {
    /// `other` is the sound that was not on screen when Ambiton was closed.
    pub fn new(other: Option<Patch>, is_b: bool) -> Self {
        Self {
            is_b: is_b && other.is_some(),
            other: other.map(|patch| (patch, History::default())),
        }
    }

    /// Whether B is on screen.
    pub fn is_b(&self) -> bool {
        self.is_b
    }

    pub fn other(&self) -> Option<Patch> {
        self.other.as_ref().map(|(patch, _)| *patch)
    }

    /// Swaps the sound on screen for the other one. B starts as a copy of A.
    pub fn switch(&mut self, patch: &mut Patch, history: &mut History) {
        history.finish_edit(patch);
        let other = self
            .other
            .get_or_insert_with(|| (*patch, History::default()));
        std::mem::swap(patch, &mut other.0);
        std::mem::swap(history, &mut other.1);
        self.is_b = !self.is_b;
    }

    /// Makes the other sound the same as this one. Undo there brings it back.
    pub fn copy_to_other(&mut self, patch: Patch) {
        match &mut self.other {
            Some((other, history)) if *other != patch => {
                history.replace(other);
                *other = patch;
            }
            Some(_) => {}
            None => self.other = Some((patch, History::default())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(seed: u64) -> Patch {
        Patch {
            seed,
            ..Patch::default()
        }
    }

    #[test]
    fn each_side_keeps_its_sound_and_its_history() {
        let mut compare = Compare::default();
        let (mut patch, mut history) = (sound(1), History::default());
        history.replace(&patch);
        patch = sound(2);

        compare.switch(&mut patch, &mut history);
        assert!(compare.is_b());
        assert_eq!(patch, sound(2), "B starts as a copy");
        assert!(!history.can_undo());
        patch = sound(3);

        compare.switch(&mut patch, &mut history);
        assert!(!compare.is_b());
        assert_eq!((patch, compare.other()), (sound(2), Some(sound(3))));
        assert_eq!(history.undo(&patch), Some(sound(1)));
    }

    #[test]
    fn copying_can_be_undone_on_the_other_side() {
        let mut compare = Compare::new(Some(sound(5)), true);
        let (mut patch, mut history) = (sound(1), History::default());
        compare.copy_to_other(patch);
        compare.copy_to_other(patch);
        compare.switch(&mut patch, &mut history);
        assert_eq!((patch, compare.is_b()), (sound(1), false));
        assert_eq!(history.undo(&patch), Some(sound(5)));
        assert!(!history.can_undo());
    }

    #[test]
    fn without_a_second_sound_it_starts_on_a() {
        assert!(!Compare::new(None, true).is_b());
    }
}
