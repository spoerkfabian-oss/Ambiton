//! Sound cues for the Ungine game engine: a `.ucue` file that plays one of several
//! variations by chance. The fields are explained in `NOTES.md`.

use crate::patch::{Category, Param, Patch};
use crate::variation::batch;
use serde::Serialize;

/// The first sound is the one the user made, so it plays a little more often.
const ORIGINAL_WEIGHT: f32 = 1.5;
/// Loops are at least this important, above the usual 128.
const LOOP_PRIORITY: u8 = 192;

/// How the engine plays a cue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    /// Each time, volume and pitch are drawn from these ranges.
    pub volume: (f32, f32),
    pub pitch: (f32, f32),
    /// 0 to 255. If too many sounds play, the least important give way.
    pub priority: u8,
    /// How often this cue may sound at once, 0 for any number.
    pub max_instances: u32,
}

impl Cue {
    /// Ranges that suit a kind of sound.
    pub fn new(category: Category, priority: u8, max_instances: u32) -> Self {
        let (volume, pitch) = match category {
            Category::Impacts | Category::Whooshes => ((0.85, 1.0), (0.94, 1.06)),
            Category::SciFi => ((0.9, 1.0), (0.97, 1.03)),
            // These are tuned to a scale, so only a hair of detuning is allowed.
            Category::Ui => ((0.95, 1.0), (0.995, 1.005)),
            Category::Ambience | Category::Engines => ((1.0, 1.0), (1.0, 1.0)),
        };
        // A loop that had to give way would not come back.
        let (priority, max_instances) = if category.is_sustained() {
            (priority.max(LOOP_PRIORITY), 0)
        } else {
            (priority, max_instances)
        };
        Self {
            volume,
            pitch,
            priority,
            max_instances,
        }
    }

    /// The text of the `.ucue` file. `sounds` are file names next to it.
    pub fn to_json(&self, sounds: &[String]) -> String {
        let variants = sounds.iter().enumerate().map(|(i, sound)| Variant {
            sound,
            weight: if i == 0 { ORIGINAL_WEIGHT } else { 1.0 },
            volume: 1.0,
            pitch: 1.0,
        });
        let file = File {
            version: 1,
            variants: variants.collect(),
            volume_min: self.volume.0,
            volume_max: self.volume.1,
            pitch_min: self.pitch.0,
            pitch_max: self.pitch.1,
            no_repeat: true,
            priority: self.priority,
            max_instances: self.max_instances,
            limit_mode: "steal",
        };
        // Plain numbers and texts always become JSON.
        let mut text = serde_json::to_string_pretty(&file).unwrap_or_default();
        text.push('\n');
        text
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct File<'a> {
    version: u32,
    variants: Vec<Variant<'a>>,
    volume_min: f32,
    volume_max: f32,
    pitch_min: f32,
    pitch_max: f32,
    no_repeat: bool,
    priority: u8,
    max_instances: u32,
    limit_mode: &'static str,
}

#[derive(Serialize)]
struct Variant<'a> {
    sound: &'a str,
    weight: f32,
    volume: f32,
    pitch: f32,
}

/// Like [`batch`], but UI sounds keep their note, so that a click does not play
/// a melody by chance.
pub fn cue_batch(patch: &Patch, amount: f32, count: usize, seed: u64) -> Vec<Patch> {
    let mut patches = batch(patch, amount, count, seed);
    if patch.category == Category::Ui {
        for sibling in &mut patches {
            for param in [Param::Pitch, Param::Size] {
                sibling.set(param, patch.get(param));
            }
        }
    }
    patches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_exactly_what_the_engine_reads() {
        let cue = Cue::new(Category::Impacts, 128, 8);
        let text = cue.to_json(&["step_001.wav".into(), "step_002.wav".into()]);
        let expected = r#"{
  "version": 1,
  "variants": [
    {
      "sound": "step_001.wav",
      "weight": 1.5,
      "volume": 1.0,
      "pitch": 1.0
    },
    {
      "sound": "step_002.wav",
      "weight": 1.0,
      "volume": 1.0,
      "pitch": 1.0
    }
  ],
  "volumeMin": 0.85,
  "volumeMax": 1.0,
  "pitchMin": 0.94,
  "pitchMax": 1.06,
  "noRepeat": true,
  "priority": 128,
  "maxInstances": 8,
  "limitMode": "steal"
}
"#;
        assert_eq!(text, expected);
    }

    #[test]
    fn every_kind_of_sound_gets_fitting_ranges() {
        for category in Category::ALL {
            let cue = Cue::new(category, 64, 8);
            let least = if category.is_sustained() { 192 } else { 64 };
            assert_eq!(cue.priority, least);
            for (low, high) in [cue.volume, cue.pitch] {
                assert!(0.8 <= low && low <= high && high <= 1.1, "{category:?}");
            }
            // Loops neither change by chance nor get cut off.
            let still = cue.volume == (1.0, 1.0) && cue.pitch == (1.0, 1.0);
            assert_eq!(still, category.is_sustained(), "{category:?}");
            assert_eq!(cue.max_instances == 0, category.is_sustained());
        }
        let ui = Cue::new(Category::Ui, 0, 0).pitch;
        // Less than ten cents, a tenth of a semitone.
        assert!(ui.1 / ui.0 < 1.006 * 1.006);
    }

    #[test]
    fn only_ui_sounds_keep_their_note() {
        for category in [Category::Ui, Category::Impacts] {
            let patch = Patch {
                category,
                ..Patch::default()
            };
            let patches = cue_batch(&patch, 1.0, 8, 3);
            assert_eq!(patches.len(), 8);
            assert_eq!(patches[0], patch);
            let same_note = patches[1..].iter().all(|p| {
                p.get(Param::Pitch) == patch.get(Param::Pitch)
                    && p.get(Param::Size) == patch.get(Param::Size)
            });
            assert_eq!(same_note, category == Category::Ui);
            assert!(patches[1..].iter().all(|p| p.seed != patch.seed));
            assert!(patches[1..].iter().any(|p| p.get(Param::Grit) != 0.4));
        }
    }
}
