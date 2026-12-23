//! Ready-made sounds that come with Ambiton.

use crate::patch::{Category, PARAM_COUNT, Patch};

pub struct FactoryPreset {
    pub name: &'static str,
    category: Category,
    /// By name, so that reordering variants does not change a preset.
    variant: &'static str,
    /// Pitch, size, decay, grit and intensity.
    params: [f32; PARAM_COUNT],
    seed: u64,
}

const fn preset(
    name: &'static str,
    category: Category,
    variant: &'static str,
    params: [f32; PARAM_COUNT],
    seed: u64,
) -> FactoryPreset {
    FactoryPreset {
        name,
        category,
        variant,
        params,
        seed,
    }
}

use Category::{Ambience, Impacts, SciFi, Ui, Whooshes};

#[rustfmt::skip]
const PRESETS: [FactoryPreset; 30] = [
    preset("Light step",       Impacts, "Footstep", [0.65, 0.30, 0.35, 0.25, 0.50], 11),
    preset("Heavy boot",       Impacts, "Footstep", [0.28, 0.80, 0.50, 0.45, 0.90], 12),
    preset("Small wood knock", Impacts, "Wood",     [0.72, 0.25, 0.30, 0.15, 0.60], 13),
    preset("Big metal plate",  Impacts, "Metal",    [0.25, 0.82, 0.72, 0.35, 0.85], 14),
    preset("Dropped pebble",   Impacts, "Stone",    [0.75, 0.22, 0.25, 0.20, 0.55], 15),
    preset("Broken window",    Impacts, "Glass",    [0.50, 0.75, 0.65, 0.50, 0.92], 16),
    preset("Falling debris",   Impacts, "Rubble",   [0.35, 0.80, 0.70, 0.55, 0.90], 17),

    preset("Quick swipe",      Whooshes, "Swipe",   [0.70, 0.30, 0.25, 0.15, 0.65], 21),
    preset("Blade cut",        Whooshes, "Sword",   [0.60, 0.45, 0.35, 0.20, 0.80], 22),
    preset("Giant's swing",    Whooshes, "Heavy",   [0.25, 0.85, 0.65, 0.30, 0.92], 23),
    preset("Slow pass",        Whooshes, "Fly-by",  [0.40, 0.65, 0.75, 0.15, 0.75], 24),

    preset("Soft click",       Ui, "Click",         [0.45, 0.35, 0.25, 0.05, 0.50], 31),
    preset("Bright click",     Ui, "Click",         [0.78, 0.25, 0.20, 0.10, 0.65], 32),
    preset("Low beep",         Ui, "Beep",          [0.25, 0.55, 0.45, 0.10, 0.60], 33),
    preset("Item collected",   Ui, "Confirm",       [0.70, 0.45, 0.50, 0.05, 0.70], 34),
    preset("Access denied",    Ui, "Error",         [0.30, 0.60, 0.50, 0.40, 0.75], 35),
    preset("Small switch",     Ui, "Toggle",        [0.60, 0.30, 0.25, 0.10, 0.60], 36),

    preset("Toy laser",        SciFi, "Laser",      [0.78, 0.25, 0.30, 0.10, 0.65], 41),
    preset("Laser cannon",     SciFi, "Laser",      [0.25, 0.82, 0.60, 0.45, 0.92], 42),
    preset("Sidearm",          SciFi, "Blaster",    [0.60, 0.35, 0.35, 0.30, 0.75], 43),
    preset("Slow power-up",    SciFi, "Charge",     [0.40, 0.65, 0.75, 0.20, 0.80], 44),
    preset("Electric spark",   SciFi, "Zap",        [0.70, 0.30, 0.25, 0.55, 0.75], 45),
    preset("Portal",           SciFi, "Teleport",   [0.40, 0.75, 0.70, 0.20, 0.80], 46),

    preset("Gentle breeze",    Ambience, "Wind",    [0.45, 0.40, 0.35, 0.10, 0.45], 51),
    preset("Winter storm",     Ambience, "Wind",    [0.55, 0.80, 0.72, 0.35, 0.95], 52),
    preset("Haunted house",    Ambience, "Howl",    [0.40, 0.60, 0.70, 0.15, 0.80], 53),
    preset("Drizzle",          Ambience, "Rain",    [0.65, 0.25, 0.30, 0.15, 0.45], 54),
    preset("Downpour",         Ambience, "Rain",    [0.40, 0.75, 0.55, 0.35, 0.95], 55),
    preset("Camp fire",        Ambience, "Fire",    [0.50, 0.40, 0.50, 0.40, 0.65], 56),
    preset("Deep cave",        Ambience, "Cave",    [0.30, 0.85, 0.50, 0.10, 0.65], 57),
];

/// The ready-made sounds of a category, in the order to show them.
pub fn presets(category: Category) -> impl Iterator<Item = &'static FactoryPreset> {
    PRESETS.iter().filter(move |p| p.category == category)
}

impl FactoryPreset {
    pub fn patch(&self) -> Patch {
        let variants = self.category.variants();
        // A test makes sure that every name is found.
        let variant = variants.iter().position(|&name| name == self.variant);
        Patch {
            category: self.category,
            variant: variant.unwrap_or_default() as u8,
            params: self.params,
            seed: self.seed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_valid_and_different() {
        for (i, preset) in PRESETS.iter().enumerate() {
            let patch = preset.patch();
            assert_eq!(patch.variant_name(), preset.variant, "{}", preset.name);
            assert!(preset.params.iter().all(|v| (0.0..=1.0).contains(v)));
            for other in &PRESETS[i + 1..] {
                assert_ne!(other.name, preset.name);
                assert_ne!(other.patch(), patch, "{}", preset.name);
            }
        }
    }
}
