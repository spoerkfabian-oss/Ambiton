//! The measures of each combustion engine: cylinders, speed, pipes and levels.

/// Exhaust pipes per engine.
pub const PIPES: usize = 2;

/// One cylinder: when it fires, as a share of the cycle of two turns, and how
/// much of its gas goes into each pipe.
pub struct Cylinder {
    pub at: f32,
    pub feed: [f32; PIPES],
}

const fn fires(at: f32, left: f32, right: f32) -> Cylinder {
    Cylinder {
        at,
        feed: [left, right],
    }
}

/// What tells the engines apart. Values are for the default sliders.
pub struct Design {
    pub cylinders: &'static [Cylinder],
    /// Turns per minute, and the octaves that Pitch covers.
    pub rpm: f32,
    pub rpm_range: f32,
    /// Lasting difference between the cylinders.
    pub spread: f32,
    /// Rise and fall of a pressure pulse.
    pub rise_seconds: f32,
    pub fall_seconds: f32,
    /// Time a pulse takes to the end of each pipe and back.
    pub pipe_seconds: [f32; PIPES],
    /// Share of the pulse that is reflected.
    pub reflection: f32,
    /// The silencer lets less through above this.
    pub silencer_hz: f32,
    /// Hammering of the engine block at each combustion.
    pub knock: f32,
    pub knock_hz: [f32; 2],
    pub knock_seconds: f32,
    pub gain: f32,
}

impl Design {
    /// Four cylinders in a row: an even hum.
    pub const CAR: Self = Self {
        cylinders: &[
            fires(0.0, 0.7, 0.7),
            fires(0.25, 0.7, 0.7),
            fires(0.5, 0.7, 0.7),
            fires(0.75, 0.7, 0.7),
        ],
        rpm: 2_100.0,
        rpm_range: 3.0,
        spread: 0.22,
        rise_seconds: 0.000_5,
        fall_seconds: 0.0034,
        pipe_seconds: [0.0061, 0.0083],
        reflection: 0.55,
        silencer_hz: 1_500.0,
        knock: 0.1,
        knock_hz: [900.0, 2_300.0],
        knock_seconds: 0.004,
        gain: 0.69,
    };
    /// Eight cylinders on a cross-plane crankshaft. The engine as a whole fires
    /// evenly, but each side of it does not, and that makes the burble.
    pub const V8: Self = Self {
        cylinders: &[
            fires(0.0, 1.0, 0.0),
            fires(0.125, 0.0, 1.0),
            fires(0.25, 1.0, 0.0),
            fires(0.375, 1.0, 0.0),
            fires(0.5, 0.0, 1.0),
            fires(0.625, 1.0, 0.0),
            fires(0.75, 0.0, 1.0),
            fires(0.875, 0.0, 1.0),
        ],
        rpm: 1_300.0,
        rpm_range: 3.0,
        spread: 0.12,
        rise_seconds: 0.000_6,
        fall_seconds: 0.0045,
        pipe_seconds: [0.0088, 0.0105],
        reflection: 0.6,
        silencer_hz: 1_300.0,
        knock: 0.05,
        knock_hz: [650.0, 1_800.0],
        knock_seconds: 0.004,
        gain: 0.81,
    };
    /// A large six-cylinder diesel: slow, with hard combustion.
    pub const TRUCK: Self = Self {
        cylinders: &[
            fires(0.0, 0.7, 0.7),
            fires(1.0 / 6.0, 0.7, 0.7),
            fires(2.0 / 6.0, 0.7, 0.7),
            fires(3.0 / 6.0, 0.7, 0.7),
            fires(4.0 / 6.0, 0.7, 0.7),
            fires(5.0 / 6.0, 0.7, 0.7),
        ],
        rpm: 850.0,
        rpm_range: 2.0,
        spread: 0.2,
        rise_seconds: 0.000_8,
        fall_seconds: 0.006,
        pipe_seconds: [0.0105, 0.0133],
        reflection: 0.5,
        silencer_hz: 800.0,
        knock: 0.4,
        knock_hz: [1_100.0, 2_700.0],
        knock_seconds: 0.005,
        gain: 0.95,
    };
    /// A V-twin: two shots close together, then a pause.
    pub const MOTORBIKE: Self = Self {
        cylinders: &[fires(0.0, 1.0, 0.25), fires(0.4375, 0.25, 1.0)],
        rpm: 1_500.0,
        rpm_range: 2.8,
        spread: 0.1,
        rise_seconds: 0.000_35,
        fall_seconds: 0.005,
        pipe_seconds: [0.0052, 0.0063],
        reflection: 0.6,
        silencer_hz: 2_100.0,
        knock: 0.12,
        knock_hz: [1_300.0, 3_100.0],
        knock_seconds: 0.003,
        gain: 0.95,
    };
}
