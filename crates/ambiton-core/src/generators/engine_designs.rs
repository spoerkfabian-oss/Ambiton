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
    /// What we hear is how fast the pressure at the open end changes, not the
    /// pressure itself. Below this, the sound gets weaker by 6 dB per octave.
    pub radiation_hz: f32,
    /// How much weaker single combustions may turn out.
    pub misfire: f32,
    /// Noise of the gas inside the pipes, which pulses with the pressure.
    pub tearing: f32,
    /// How loud each ear hears its own pipe and the other one.
    pub ears: [f32; 2],
    /// Time a pulse takes to the end of each pipe and back.
    pub pipe_seconds: [f32; PIPES],
    /// Share of the pulse that is reflected.
    pub reflection: f32,
    /// The silencer lets less through above this.
    pub silencer_hz: f32,
    /// A flap in the exhaust that opens with the speed and lets out more gas noise
    /// and highs: 0 for none.
    pub flap: f32,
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
        radiation_hz: 320.0,
        misfire: 1.0,
        tearing: 1.0,
        ears: [0.8, 0.4],
        pipe_seconds: [0.0061, 0.0083],
        reflection: 0.55,
        silencer_hz: 2600.0,
        flap: 0.0,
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
            fires(0.0, 1.0, 0.1),
            fires(0.125, 0.1, 0.87),
            fires(0.25, 1.0, 0.1),
            fires(0.375, 1.0, 0.1),
            fires(0.5, 0.1, 0.87),
            fires(0.625, 1.0, 0.1),
            fires(0.75, 0.1, 0.87),
            fires(0.875, 0.1, 0.87),
        ],
        rpm: 2_000.0,
        rpm_range: 3.6,
        spread: 0.08,
        rise_seconds: 0.000_9,
        fall_seconds: 0.0045,
        radiation_hz: 200.0,
        misfire: 0.3,
        tearing: 0.4,
        ears: [0.66, 0.54],
        pipe_seconds: [0.0088, 0.0105],
        // More would make the firing tone jump in loudness as the speed changes.
        reflection: 0.4,
        silencer_hz: 1_700.0,
        flap: 0.0,
        chamber_seconds: [0.0016, 0.0027],
        chamber_reflection: 0.3,
        flow: 0.07,
        intake: 0.15,
        intake_hz: 260.0,
        knock: 0.03,
        clatter: 0.25,
        block_hz: 600.0,
        knock_seconds: 0.004,
        gain: 0.63,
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
        rpm: 1_050.0,
        rpm_range: 2.0,
        spread: 0.07,
        rise_seconds: 0.001_1,
        fall_seconds: 0.0075,
        radiation_hz: 170.0,
        misfire: 0.25,
        tearing: 0.4,
        ears: [0.7, 0.5],
        pipe_seconds: [0.0105, 0.0133],
        reflection: 0.5,
        silencer_hz: 1500.0,
        flap: 0.0,
        chamber_seconds: [0.0021, 0.0034],
        chamber_reflection: 0.35,
        flow: 0.07,
        intake: 0.2,
        intake_hz: 240.0,
        knock: 0.08,
        clatter: 0.35,
        block_hz: 620.0,
        knock_seconds: 0.008,
        gain: 0.62,
    };
    /// Two pairs of cylinders in a V: a pair of shots, then a pause, as in a
    /// V-twin, but fast enough to become a tone.
    pub const MOTORBIKE: Self = Self {
        cylinders: &[
            fires(0.0, 0.8, 0.5),
            fires(0.125, 0.5, 0.75),
            fires(0.403, 0.8, 0.5),
            fires(0.528, 0.5, 0.75),
        ],
        rpm: 3_600.0,
        rpm_range: 2.6,
        spread: 0.1,
        rise_seconds: 0.000_35,
        fall_seconds: 0.0023,
        radiation_hz: 260.0,
        misfire: 0.5,
        tearing: 0.7,
        ears: [0.68, 0.52],
        pipe_seconds: [0.0041, 0.005],
        reflection: 0.55,
        silencer_hz: 3200.0,
        flap: 0.0,
        chamber_seconds: [0.0009, 0.0015],
        chamber_reflection: 0.35,
        flow: 0.13,
        intake: 0.28,
        intake_hz: 420.0,
        knock: 0.06,
        clatter: 0.35,
        block_hz: 1000.0,
        knock_seconds: 0.003,
        gain: 0.455,
    };
    /// Four cylinders in a row that scream up to 14,200 turns, after a BMW
    /// S 1000 RR. It fires evenly; pairs of cylinders share a pipe, four into two
    /// into one, and the airbox howls.
    pub const SUPERBIKE: Self = Self {
        cylinders: &[
            fires(0.0, 0.95, 0.4),
            fires(0.25, 0.4, 0.8),
            fires(0.5, 0.95, 0.4),
            fires(0.75, 0.4, 0.8),
        ],
        rpm: 6_000.0,
        rpm_range: 2.5,
        spread: 0.2,
        rise_seconds: 0.000_22,
        fall_seconds: 0.0014,
        radiation_hz: 300.0,
        misfire: 0.8,
        tearing: 1.0,
        ears: [0.66, 0.54],
        pipe_seconds: [0.0029, 0.0037],
        reflection: 0.6,
        silencer_hz: 5_000.0,
        flap: 0.6,
        chamber_seconds: [0.000_62, 0.001_05],
        chamber_reflection: 0.5,
        flow: 0.14,
        intake: 0.6,
        intake_hz: 620.0,
        knock: 0.05,
        clatter: 0.15,
        block_hz: 1_300.0,
        knock_seconds: 0.002,
        gain: 0.275,
    };
}
