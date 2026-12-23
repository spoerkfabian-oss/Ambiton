//! What Ambiton remembers between two starts.

use crate::audio::Output;
use crate::export_window::ExportSettings;
use ambiton_core::patch::Patch;
use ambiton_core::preset::from_json;
use serde::{Deserialize, Serialize};

/// Fields missing in the file, such as those added later, get their default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f32,
    pub auto_play: bool,
    pub output: Output,
    pub export: ExportSettings,
    /// The last sound, in the format of a preset, see [`Settings::sound`].
    pub sound: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 0.8,
            auto_play: true,
            output: Output::default(),
            export: ExportSettings::default(),
            sound: String::new(),
        }
    }
}

impl Settings {
    /// Unreadable settings are replaced by the defaults.
    pub fn from_text(text: &str) -> Self {
        let mut settings: Self = serde_json::from_str(text).unwrap_or_default();
        settings.volume = settings.volume.clamp(0.0, 1.0);
        settings.export = settings.export.sanitized();
        settings.output.buffer = settings.output.buffer.filter(|&frames| frames > 0);
        settings
    }

    /// `None` if they cannot be written, so that the old ones are kept.
    pub fn to_text(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    pub fn sound(&self) -> Patch {
        from_json(&self.sound).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ambiton_core::preset::to_json;

    #[test]
    fn settings_survive_a_restart() {
        let mut settings = Settings {
            volume: 0.3,
            auto_play: false,
            ..Settings::default()
        };
        settings.output.buffer = Some(256);
        let patch = Patch {
            variant: 2,
            seed: 77,
            ..Patch::default()
        };
        settings.sound = to_json(&patch);
        let read = Settings::from_text(&settings.to_text().unwrap());
        assert_eq!(read, settings);
        assert_eq!(read.sound(), patch);
    }

    #[test]
    fn old_or_broken_settings_still_start_the_app() {
        for text in ["", "{", "[true]", r#"{"volume": "loud"}"#] {
            assert_eq!(Settings::from_text(text), Settings::default(), "{text}");
        }
        let odd = r#"{"volume": 9.0, "unknown": 1, "export": {"count": 0},
            "output": {"buffer": 0}}"#;
        let read = Settings::from_text(odd);
        assert_eq!(read.volume, 1.0);
        assert_eq!(read.export.count, 1);
        assert_eq!(read.output.buffer, None);
        assert!(read.auto_play);
        assert_eq!(read.sound(), Patch::default());
    }
}
