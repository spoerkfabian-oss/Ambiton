//! A [`Patch`] fully describes one sound. It is `Copy` and heap-free, so it can
//! cross the command queue to the audio thread without allocation.

pub const PARAM_COUNT: usize = 5;

/// The macro controls shared by every generator, each in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Param {
    Pitch,
    Size,
    Decay,
    Grit,
    Intensity,
}

impl Param {
    pub const ALL: [Self; PARAM_COUNT] = [
        Self::Pitch,
        Self::Size,
        Self::Decay,
        Self::Grit,
        Self::Intensity,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Pitch => "Pitch",
            Self::Size => "Size",
            Self::Decay => "Decay",
            Self::Grit => "Grit",
            Self::Intensity => "Intensity",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Impacts,
    Ambience,
    Whooshes,
    Ui,
    SciFi,
    Engines,
}

impl Category {
    pub const ALL: [Self; 6] = [
        Self::Impacts,
        Self::Ambience,
        Self::Whooshes,
        Self::Ui,
        Self::SciFi,
        Self::Engines,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Impacts => "Footsteps / Impacts",
            Self::Ambience => "Wind / Ambience",
            Self::Whooshes => "Whooshes / Swipes",
            Self::Ui => "UI Clicks / Beeps",
            Self::SciFi => "Sci-Fi / Lasers",
            Self::Engines => "Engines / Rumbles",
        }
    }

    /// Names of the flavours the generator offers. Empty until it is implemented.
    pub fn variants(self) -> &'static [&'static str] {
        match self {
            Self::Impacts => &["Footstep", "Wood", "Metal", "Stone", "Glass", "Rubble"],
            Self::Whooshes => &["Swipe", "Sword", "Heavy", "Fly-by"],
            Self::Ui => &["Click", "Beep", "Confirm", "Error", "Toggle"],
            Self::SciFi => &["Laser", "Blaster", "Charge", "Zap", "Teleport"],
            Self::Ambience => &["Wind", "Howl", "Rain", "Fire", "Cave"],
            Self::Engines => &["Car", "V8", "Truck", "Motorbike", "Superbike", "Rumble"],
        }
    }

    /// Sustained sounds play until stopped and follow the sliders live.
    pub fn is_sustained(self) -> bool {
        matches!(self, Self::Ambience | Self::Engines)
    }

    /// What a slider is called here. Endless sounds have no decay, so there the
    /// slider sets how much the sound moves.
    pub fn param_name(self, param: Param) -> &'static str {
        match param {
            Param::Decay if self.is_sustained() => "Motion",
            _ => param.name(),
        }
    }

    pub fn is_available(self) -> bool {
        !self.variants().is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub category: Category,
    /// Index into [`Category::variants`].
    pub variant: u8,
    pub params: [f32; PARAM_COUNT],
    /// Drives every random detail of the sound.
    pub seed: u64,
}

impl Default for Patch {
    fn default() -> Self {
        Self {
            category: Category::Impacts,
            variant: 0,
            params: [0.5, 0.5, 0.5, 0.4, 0.7],
            seed: 1,
        }
    }
}

impl Patch {
    /// Name of the chosen variant, or an empty text if there is none.
    pub fn variant_name(&self) -> &'static str {
        let variants = self.category.variants();
        variants
            .get(usize::from(self.variant))
            .copied()
            .unwrap_or_default()
    }

    /// The parameter, forced into `0.0..=1.0`. NaN reads as 0.5.
    pub fn get(&self, param: Param) -> f32 {
        let v = self.params[param as usize];
        if v.is_nan() { 0.5 } else { v.clamp(0.0, 1.0) }
    }

    pub fn set(&mut self, param: Param, value: f32) {
        self.params[param as usize] = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_sanitizes_out_of_range_values() {
        let mut p = Patch::default();
        p.set(Param::Pitch, f32::NAN);
        p.set(Param::Size, 7.0);
        p.set(Param::Decay, f32::NEG_INFINITY);
        assert_eq!(p.get(Param::Pitch), 0.5);
        assert_eq!(p.get(Param::Size), 1.0);
        assert_eq!(p.get(Param::Decay), 0.0);
    }
}
