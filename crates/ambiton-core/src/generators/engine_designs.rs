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
    /// Time through the two chambers of the silencer and back, and what they reflect.
    pub chamber_seconds: [f32; 2],
    pub chamber_reflection: f32,
    /// Rushing gas at the open end.
    pub flow: f32,
    /// Breathing of the intake.
    pub intake: f32,
    pub intake_hz: f32,
    /// Hammering of the engine block at each combustion, and how much its moving
    /// parts add all the time.
    pub knock: f32,
    pub clatter: f32,
    pub block_hz: f32,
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
        silencer_hz: 2600.0,
        chamber_seconds: [0.0013, 0.0021],
        chamber_reflection: 0.35,
        flow: 0.1,
        intake: 0.25,
        intake_hz: 330.0,
        knock: 0.1,
        clatter: 0.25,
        block_hz: 750.0,
        knock_seconds: 0.004,
        gain: 0.62,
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
        silencer_hz: 2300.0,
        chamber_seconds: [0.0016, 0.0027],
        chamber_reflection: 0.4,
        flow: 0.09,
        intake: 0.18,
        intake_hz: 260.0,
        knock: 0.06,
        clatter: 0.25,
        block_hz: 600.0,
        knock_seconds: 0.004,
        gain: 0.64,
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
        silencer_hz: 1500.0,
        chamber_seconds: [0.0021, 0.0034],
        chamber_reflection: 0.35,
        flow: 0.07,
        intake: 0.2,
        intake_hz: 240.0,
        knock: 0.22,
        clatter: 0.15,
        block_hz: 850.0,
        knock_seconds: 0.005,
        gain: 0.86,
    };
    /// A V-twin: two shots close together, then a pause.
    pub const BIKE_A: Self = Self {
        cylinders: &[fires(0.0, 1.0, 0.25), fires(0.4375, 0.25, 1.0)],
        rpm: 2_600.0,
        rpm_range: 2.6,
        spread: 0.1,
        rise_seconds: 0.000_35,
        fall_seconds: 0.003,
        pipe_seconds: [0.0046, 0.0057],
        reflection: 0.55,
        silencer_hz: 3200.0,
        chamber_seconds: [0.0009, 0.0015],
        chamber_reflection: 0.35,
        flow: 0.14,
        intake: 0.3,
        intake_hz: 420.0,
        knock: 0.08,
        clatter: 0.35,
        block_hz: 1000.0,
        knock_seconds: 0.003,
        gain: 0.62,
    };
    /// A parallel twin with an uneven crankshaft.
    pub const BIKE_B: Self = Self {
        cylinders: &[fires(0.0, 0.75, 0.7), fires(0.375, 0.7, 0.75)],
        rpm: 3_500.0,
        rpm_range: 2.4,
        spread: 0.1,
        rise_seconds: 0.000_35,
        fall_seconds: 0.0026,
        pipe_seconds: [0.0042, 0.005],
        reflection: 0.5,
        silencer_hz: 3200.0,
        chamber_seconds: [0.0009, 0.0015],
        chamber_reflection: 0.35,
        flow: 0.14,
        intake: 0.3,
        intake_hz: 420.0,
        knock: 0.08,
        clatter: 0.35,
        block_hz: 1000.0,
        knock_seconds: 0.003,
        gain: 0.52,
    };
    /// Four small cylinders in a row that turn fast.
    pub const BIKE_C: Self = Self {
        cylinders: &[
            fires(0.0, 0.7, 0.7),
            fires(0.25, 0.7, 0.7),
            fires(0.5, 0.7, 0.7),
            fires(0.75, 0.7, 0.7),
        ],
        rpm: 5_200.0,
        rpm_range: 2.4,
        spread: 0.1,
        rise_seconds: 0.000_35,
        fall_seconds: 0.0018,
        pipe_seconds: [0.0036, 0.0044],
        reflection: 0.5,
        silencer_hz: 3200.0,
        chamber_seconds: [0.0009, 0.0015],
        chamber_reflection: 0.35,
        flow: 0.14,
        intake: 0.3,
        intake_hz: 420.0,
        knock: 0.08,
        clatter: 0.35,
        block_hz: 1000.0,
        knock_seconds: 0.003,
        gain: 0.33,
    };
}
