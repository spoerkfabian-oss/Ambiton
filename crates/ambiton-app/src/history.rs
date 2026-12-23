//! Undo and redo for whole sounds.

use ambiton_core::patch::Patch;

const LONGEST: usize = 100;

#[derive(Default)]
pub struct History {
    /// Earlier sounds, newest last.
    past: Vec<Patch>,
    /// Sounds that were undone, newest last.
    future: Vec<Patch>,
    /// The sound before the edit in progress, such as a slider being dragged.
    before_edit: Option<Patch>,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty() || self.before_edit.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn is_editing(&self) -> bool {
        self.before_edit.is_some()
    }

    /// Notes a change. All changes until [`Self::finish_edit`] are one step.
    pub fn edit(&mut self, before: Patch) {
        self.before_edit.get_or_insert(before);
    }

    pub fn finish_edit(&mut self, now: &Patch) {
        if let Some(before) = self.before_edit.take()
            && before != *now
        {
            self.remember(before);
        }
    }

    /// Call before replacing the whole sound.
    pub fn replace(&mut self, now: &Patch) {
        self.finish_edit(now);
        self.remember(*now);
    }

    pub fn undo(&mut self, now: &Patch) -> Option<Patch> {
        self.finish_edit(now);
        let patch = self.past.pop()?;
        self.future.push(*now);
        Some(patch)
    }

    pub fn redo(&mut self, now: &Patch) -> Option<Patch> {
        self.finish_edit(now);
        let patch = self.future.pop()?;
        self.past.push(*now);
        Some(patch)
    }

    fn remember(&mut self, patch: Patch) {
        if self.past.len() == LONGEST {
            self.past.remove(0);
        }
        self.past.push(patch);
        self.future.clear();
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
    fn undo_and_redo_walk_through_the_steps() {
        let mut history = History::default();
        assert_eq!(history.undo(&sound(1)), None);
        history.replace(&sound(1));
        history.replace(&sound(2));
        assert_eq!(history.undo(&sound(3)), Some(sound(2)));
        assert_eq!(history.undo(&sound(2)), Some(sound(1)));
        assert_eq!(history.redo(&sound(1)), Some(sound(2)));
        assert_eq!(history.redo(&sound(2)), Some(sound(3)));
        assert_eq!(history.redo(&sound(3)), None);
        // A new step ends the way forward.
        history.undo(&sound(3));
        history.replace(&sound(2));
        assert!(!history.can_redo());
    }

    #[test]
    fn a_whole_drag_is_one_step() {
        let mut history = History::default();
        for seed in 1..50 {
            history.edit(sound(seed));
        }
        history.finish_edit(&sound(50));
        assert_eq!(history.undo(&sound(50)), Some(sound(1)));
        assert_eq!(history.undo(&sound(1)), None);
    }

    #[test]
    fn a_drag_back_to_the_start_is_no_step_and_keeps_redo() {
        let mut history = History::default();
        history.replace(&sound(1));
        history.undo(&sound(2));
        history.edit(sound(1));
        history.finish_edit(&sound(1));
        assert!(history.can_redo() && !history.can_undo());
    }

    #[test]
    fn undo_in_the_middle_of_a_drag_takes_back_the_drag() {
        let mut history = History::default();
        history.replace(&sound(1));
        history.edit(sound(2));
        assert_eq!(history.undo(&sound(3)), Some(sound(2)));
        history.finish_edit(&sound(2));
        assert_eq!(history.redo(&sound(2)), Some(sound(3)));
        assert_eq!(history.undo(&sound(3)), Some(sound(2)));
        assert_eq!(history.undo(&sound(2)), Some(sound(1)));
    }

    #[test]
    fn the_oldest_steps_are_forgotten() {
        let mut history = History::default();
        for seed in 0..1_000 {
            history.replace(&sound(seed));
        }
        assert_eq!(history.past.len(), LONGEST);
        assert_eq!(history.undo(&sound(1_000)), Some(sound(999)));
    }
}
