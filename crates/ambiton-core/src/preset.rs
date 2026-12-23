//! Presets as JSON text. Sounds are stored by name, so reordering or adding
//! variants never changes what an old preset means.

use crate::patch::{Category, PARAM_COUNT, Param, Patch};
use serde::{Deserialize, Serialize};
use std::fmt;

const FORMAT: &str = "ambiton-preset";
const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    category: String,
    variant: String,
    pitch: f32,
    size: f32,
    decay: f32,
    grit: f32,
    intensity: f32,
    seed: u64,
}

/// Read first, so that a newer file is reported as such even if its other fields
/// have changed.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

#[derive(Debug, PartialEq)]
pub enum PresetError {
    NotAPreset,
    Newer(u32),
    UnknownSound(String),
    Damaged(String),
}

impl fmt::Display for PresetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAPreset => write!(f, "This file is not an Ambiton preset."),
            Self::Newer(version) => write!(
                f,
                "This preset was saved by a newer Ambiton (format {version}). Please update."
            ),
            Self::UnknownSound(name) => write!(
                f,
                "This version of Ambiton has no sound called \"{name}\". Please update."
            ),
            Self::Damaged(reason) => write!(f, "The preset is damaged: {reason}"),
        }
    }
}

impl std::error::Error for PresetError {}

fn category_key(category: Category) -> &'static str {
    match category {
        Category::Impacts => "impacts",
        Category::Ambience => "ambience",
        Category::Whooshes => "whooshes",
        Category::Ui => "ui",
        Category::SciFi => "sci-fi",
        Category::Engines => "engines",
    }
}

pub fn to_json(patch: &Patch) -> String {
    let file = File {
        format: FORMAT.into(),
        version: VERSION,
        category: category_key(patch.category).into(),
        variant: patch.variant_name().into(),
        pitch: patch.get(Param::Pitch),
        size: patch.get(Param::Size),
        decay: patch.get(Param::Decay),
        grit: patch.get(Param::Grit),
        intensity: patch.get(Param::Intensity),
        seed: patch.seed,
    };
    // Plain numbers and strings always serialize.
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Reads a preset. Slider values outside 0..1 are brought back into range.
pub fn from_json(text: &str) -> Result<Patch, PresetError> {
    let header: Header = serde_json::from_str(text).map_err(|_| PresetError::NotAPreset)?;
    if header.format != FORMAT {
        return Err(PresetError::NotAPreset);
    }
    if header.version > VERSION {
        return Err(PresetError::Newer(header.version));
    }
    let file: File = serde_json::from_str(text).map_err(|e| PresetError::Damaged(e.to_string()))?;
    let category = Category::ALL
        .into_iter()
        .find(|&c| category_key(c) == file.category)
        .ok_or_else(|| PresetError::UnknownSound(file.category.clone()))?;
    let variant = category
        .variants()
        .iter()
        .position(|&name| name == file.variant)
        .ok_or_else(|| PresetError::UnknownSound(file.variant.clone()))?;
    let params: [f32; PARAM_COUNT] = [file.pitch, file.size, file.decay, file.grit, file.intensity];
    Ok(Patch {
        category,
        variant: variant as u8,
        params: params.map(|v| v.clamp(0.0, 1.0)),
        seed: file.seed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_survives_saving_and_loading() {
        for category in Category::ALL {
            for variant in 0..category.variants().len() as u8 {
                let patch = Patch {
                    category,
                    variant,
                    params: [0.0, 0.123_456_79, 0.5, 0.987_654_3, 1.0],
                    seed: u64::MAX - u64::from(variant),
                };
                assert_eq!(from_json(&to_json(&patch)), Ok(patch));
            }
        }
    }

    /// Presets people already have must keep loading. Never change this text.
    #[test]
    fn a_version_1_file_still_loads() {
        let text = r#"{"format": "ambiton-preset", "version": 1, "category": "impacts",
            "variant": "Metal", "pitch": 0.25, "size": 0.5, "decay": 0.75, "grit": 0.0,
            "intensity": 1.0, "seed": 42}"#;
        let patch = from_json(text).unwrap();
        assert_eq!((patch.category, patch.variant), (Category::Impacts, 2));
        assert_eq!(patch.params, [0.25, 0.5, 0.75, 0.0, 1.0]);
        assert_eq!(patch.seed, 42);
    }

    #[test]
    fn bad_files_are_explained() {
        let good = to_json(&Patch::default());
        for text in ["", "[]", "{}", "not json", &good.replace(FORMAT, "other")] {
            assert_eq!(from_json(text), Err(PresetError::NotAPreset), "{text}");
        }
        assert_eq!(
            from_json(r#"{"format": "ambiton-preset", "version": 2, "new": true}"#),
            Err(PresetError::Newer(2))
        );
        assert!(matches!(
            from_json(&good.replace("Footstep", "Slime")),
            Err(PresetError::UnknownSound(name)) if name == "Slime"
        ));
        assert!(matches!(
            from_json(&good.replace("\"pitch\"", "\"pich\"")),
            Err(PresetError::Damaged(_))
        ));
        let loud = from_json(&good.replace("0.7", "7.0")).unwrap();
        assert_eq!(loud.get(Param::Intensity), 1.0);
    }
}
