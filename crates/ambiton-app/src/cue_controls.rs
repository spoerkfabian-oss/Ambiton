//! What the export window asks for when it writes an Ungine sound cue.

use crate::export::file_name;
use crate::export_window::readable_path;
use crate::ungine::cue_name;
use ambiton_core::cue::Cue;
use ambiton_core::patch::Patch;
use eframe::egui::{self, Slider};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MOST_VARIATIONS: usize = 32;
const MOST_INSTANCES: u32 = 32;
const PRIORITIES: [(u8, &str); 3] = [(64, "Low"), (128, "Normal"), (192, "High")];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CueSettings {
    pub enabled: bool,
    /// Empty for the name of the sound.
    name: String,
    pub count: usize,
    pub priority: u8,
    /// How often the cue may sound at once, 0 for any number.
    pub max_instances: u32,
    #[serde(serialize_with = "readable_path")]
    pub folder: Option<PathBuf>,
}

impl Default for CueSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            name: String::new(),
            count: 8,
            priority: 128,
            max_instances: 8,
            folder: None,
        }
    }
}

impl CueSettings {
    /// Brings numbers from an edited file back into range.
    pub fn sanitized(mut self) -> Self {
        self.count = self.count.clamp(1, MOST_VARIATIONS);
        self.max_instances = self.max_instances.min(MOST_INSTANCES);
        if !PRIORITIES.iter().any(|(value, _)| *value == self.priority) {
            self.priority = Self::default().priority;
        }
        self
    }

    /// The name of the cue without its ending, or `None` if it cannot be used.
    pub fn file_name(&self, patch: &Patch) -> Option<String> {
        match self.name.trim() {
            "" => cue_name(patch.variant_name()),
            name => cue_name(name),
        }
    }

    /// Rows for a grid with two columns.
    pub fn show(&mut self, ui: &mut egui::Ui, patch: &Patch) {
        ui.label("Cue name");
        let hint = file_name(patch.variant_name());
        ui.add(egui::TextEdit::singleline(&mut self.name).hint_text(hint));
        ui.end_row();

        ui.label("Sounds");
        ui.add(Slider::new(&mut self.count, 1..=MOST_VARIATIONS));
        ui.end_row();

        // Nothing may push out a loop, so there is nothing to choose for it.
        if !patch.category.is_sustained() {
            ui.label("Priority");
            ui.horizontal(|ui| {
                for (value, name) in PRIORITIES {
                    ui.selectable_value(&mut self.priority, value, name);
                }
            })
            .response
            .on_hover_text("If too many sounds play at once, the least important ones stop");
            ui.end_row();

            ui.label("At most at once");
            let slider = Slider::new(&mut self.max_instances, 0..=MOST_INSTANCES);
            ui.add(slider.custom_formatter(|value, _| match value {
                0.0 => "any number".into(),
                _ => format!("{value:.0}"),
            }))
            .on_hover_text("If the cue sounds this often already, one of them stops");
            ui.end_row();
        }
    }

    /// What the game engine will do with the files.
    pub fn explanation(&self, patch: &Patch) -> String {
        let cue = Cue::new(patch.category, self.priority, self.max_instances);
        let chance = if patch.category.is_sustained() {
            "Each start picks one of the loops, at the same volume and pitch.".into()
        } else {
            let percent = |(low, high): (f32, f32)| {
                format!("{:.1} to {:.1}%", 100.0 * low, 100.0 * high).replace(".0", "")
            };
            format!(
                "Each time, the game picks another variation, at {} volume and {} pitch.",
                percent(cue.volume),
                percent(cue.pitch)
            )
        };
        format!("{chance} Existing files are kept.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_a_file_are_brought_into_range() {
        let odd = r#"{"enabled": true, "count": 0, "priority": 7, "max_instances": 5000}"#;
        let read: CueSettings = serde_json::from_str(odd).unwrap();
        let read = read.sanitized();
        assert!(read.enabled);
        assert_eq!(
            (read.count, read.priority, read.max_instances),
            (1, 128, 32)
        );
        let good = CueSettings {
            enabled: true,
            name: "Gravel".into(),
            count: 16,
            priority: 192,
            max_instances: 0,
            folder: Some("/game/Content".into()),
        };
        let text = serde_json::to_string(&good).unwrap();
        let read: CueSettings = serde_json::from_str(&text).unwrap();
        assert_eq!(read.sanitized(), good);
    }

    #[test]
    fn an_empty_name_stands_for_the_sound() {
        let patch = Patch::default();
        let mut settings = CueSettings::default();
        assert_eq!(settings.file_name(&patch).as_deref(), Some("footstep"));
        settings.name = "Footsteps Gravel".into();
        assert_eq!(
            settings.file_name(&patch).as_deref(),
            Some("footsteps_gravel")
        );
        settings.name = "nul".into();
        assert_eq!(settings.file_name(&patch), None);
    }

    #[test]
    fn the_explanation_names_the_ranges_of_the_cue() {
        let settings = CueSettings::default();
        let text = settings.explanation(&Patch::default());
        assert!(text.contains("85 to 100% volume"), "{text}");
        assert!(text.contains("94 to 106% pitch"), "{text}");
    }
}
