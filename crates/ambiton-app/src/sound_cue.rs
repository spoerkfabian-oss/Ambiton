//! Sound Cues (`.ucue`) for the Ungine game engine: a list of sounds of which
//! one is picked at random. The format is defined in Ungine's `SoundCue.cpp`.

use anyhow::{Context, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const LARGEST_SPREAD_PERCENT: f32 = 50.0;
pub const MOST_INSTANCES: u32 = 64;
/// Loops are at least this important, above the usual 128.
const LOOP_PRIORITY: u8 = 192;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CueSettings {
    /// How much quieter a sound may be played, in percent.
    pub volume_spread: f32,
    /// How much higher or lower a sound may be played, in percent.
    pub pitch_spread: f32,
    /// 0 to 255, more important sounds have higher numbers.
    pub priority: u8,
    /// How often the cue may sound at the same time. 0 means without limit.
    pub instances: u32,
}

impl Default for CueSettings {
    fn default() -> Self {
        Self {
            volume_spread: 10.0,
            pitch_spread: 5.0,
            priority: 128,
            instances: 4,
        }
    }
}

impl CueSettings {
    pub fn sanitized(mut self) -> Self {
        self.volume_spread = self.volume_spread.clamp(0.0, LARGEST_SPREAD_PERCENT);
        self.pitch_spread = self.pitch_spread.clamp(0.0, LARGEST_SPREAD_PERCENT);
        self.instances = self.instances.min(MOST_INSTANCES);
        self
    }

    /// The game does not start a loop again that had to give way to other sounds, so
    /// loops have no limit and a high priority.
    pub fn suited_to(mut self, is_loop: bool) -> Self {
        if is_loop {
            self.instances = 0;
            self.priority = self.priority.max(LOOP_PRIORITY);
        }
        self
    }

    /// `sounds` are file names in the folder of the cue.
    fn to_json(self, sounds: &[String]) -> String {
        let variants: Vec<_> = sounds
            .iter()
            .map(|sound| json!({ "sound": sound, "weight": 1.0, "volume": 1.0, "pitch": 1.0 }))
            .collect();
        // Divided last, so that 7 % gives 0.93 and not 0.9299999999999999.
        let share = |percent: f32| f64::from(percent.round()) / 100.0;
        let cue = json!({
            "version": 1,
            "variants": variants,
            "volumeMin": share(100.0 - self.volume_spread),
            "volumeMax": 1.0,
            "pitchMin": share(100.0 - self.pitch_spread),
            "pitchMax": share(100.0 + self.pitch_spread),
            "noRepeat": true,
            "priority": self.priority,
            "maxInstances": self.instances,
            "limitMode": "steal",
        });
        format!("{cue:#}\n")
    }
}

pub fn file_for(name: &str) -> String {
    format!("{name}.ucue")
}

/// Fails if the cue exists. Call it before writing the sounds, which take longer.
pub fn check_free(folder: &Path, name: &str) -> anyhow::Result<()> {
    if folder.join(file_for(name)).exists() {
        bail!(
            "{} already exists, choose another name or folder",
            file_for(name)
        );
    }
    Ok(())
}

/// Writes the cue next to its sounds. Never replaces a file.
pub fn write(
    folder: &Path,
    name: &str,
    sounds: &[String],
    settings: CueSettings,
) -> anyhow::Result<PathBuf> {
    let path = folder.join(file_for(name));
    let context = || format!("could not write {}", path.display());
    let mut file = File::create_new(&path).with_context(context)?;
    if let Err(e) = file.write_all(settings.to_json(sounds).as_bytes()) {
        // Do not leave half a cue behind.
        let _ = std::fs::remove_file(&path);
        return Err(e).with_context(context);
    }
    Ok(path)
}

/// Whether Ungine will find sounds in this folder.
pub fn is_in_content(folder: &Path) -> bool {
    folder
        .components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case("content"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cue_has_the_fields_that_ungine_reads() {
        let sounds = ["step_001.wav".to_owned(), "step_002.wav".to_owned()];
        let text = CueSettings::default().to_json(&sounds);
        let cue: serde_json::Value = serde_json::from_str(&text).unwrap();
        let expected = json!({
            "version": 1,
            "variants": [
                { "sound": "step_001.wav", "weight": 1.0, "volume": 1.0, "pitch": 1.0 },
                { "sound": "step_002.wav", "weight": 1.0, "volume": 1.0, "pitch": 1.0 },
            ],
            "volumeMin": 0.9, "volumeMax": 1.0,
            "pitchMin": 0.95, "pitchMax": 1.05,
            "noRepeat": true, "priority": 128, "maxInstances": 4, "limitMode": "steal",
        });
        assert_eq!(cue, expected);

        let odd = CueSettings {
            volume_spread: 7.0,
            ..CueSettings::default()
        };
        assert!(odd.to_json(&sounds).contains("\"volumeMin\": 0.93\n"));
    }

    #[test]
    fn damaged_settings_come_back_into_range() {
        let odd = CueSettings {
            volume_spread: 900.0,
            pitch_spread: -3.0,
            priority: 255,
            instances: 9_999,
        };
        let expected = CueSettings {
            volume_spread: LARGEST_SPREAD_PERCENT,
            pitch_spread: 0.0,
            priority: 255,
            instances: MOST_INSTANCES,
        };
        assert_eq!(odd.sanitized(), expected);
    }

    #[test]
    fn only_loops_are_protected_from_giving_way() {
        let usual = CueSettings::default();
        assert_eq!(usual.suited_to(false), usual);
        let chosen = CueSettings {
            priority: 250,
            ..usual
        };
        assert_eq!(chosen.suited_to(true).priority, 250);
    }

    #[test]
    fn the_content_folder_is_recognized() {
        let folder: PathBuf = ["Game", "Content", "Sounds"].iter().collect();
        assert!(is_in_content(&folder));
        let other: PathBuf = ["Game", "Contents"].iter().collect();
        assert!(!is_in_content(&other));
    }
}
