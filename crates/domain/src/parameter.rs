use crate::{Id, Time};
use serde::{Deserialize, Serialize};

/// Stable keys for exposed musical controls. Distinct mixes keep each Splitter preset independent.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Param {
    VelocityScale,
    Mute,
    Solo,
    Direction,
    ArpStyle,
    ArpRate,
    ArpGate,
    ArpHold,
    ArpDistance,
    ArpUnit,
    ArpSteps,
    ArpFollowScale,
    ArpRoot,
    ArpScale,
    ArpOffset,
    ArpGroove,
    ArpGrooveAmount,
    ArpRetrigger,
    ArpInterval,
    ArpRepeats,
    ArpVelocity,
    ArpTarget,
    ArpDecay,
    ArpVelocityReset,
    Bypass,
    Volume,
    Pan,
    Attack,
    Release,
    Send,
    Tap,
    LowCut,
    HighShelf,
    ShelfFrequency,
    Decay,
    ReverbMix,
    Time,
    Feedback,
    Threshold,
    Ratio,
    Drive,
    SaturatorMix,
    #[cfg(feature = "registry-fixtures")]
    JetDepth,
    #[cfg(feature = "registry-fixtures")]
    HollowDepth,
    Effect,
    Frequency,
    Gain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    pub name: &'static str,
    pub units: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub precision: u8,
    pub choices: &'static [&'static str],
}

impl Spec {
    const fn range(
        name: &'static str,
        units: &'static str,
        min: f64,
        max: f64,
        default: f64,
        precision: u8,
    ) -> Self {
        Self {
            name,
            units,
            min,
            max,
            default,
            precision,
            choices: &[],
        }
    }

    const fn discrete(name: &'static str, choices: &'static [&'static str]) -> Self {
        Self {
            choices,
            ..Self::range(name, "", 0., choices.len() as f64 - 1., 0., 0)
        }
    }

    pub fn accepts(self, value: f64) -> bool {
        (self.min..=self.max).contains(&value) && (self.choices.is_empty() || value.fract() == 0.)
    }
}

impl Param {
    pub const fn spec(self) -> Spec {
        match self {
            Self::VelocityScale => Spec::range("Velocity scale", "%", 1., 150., 100., 0),
            Self::Mute => Spec::discrete("Mute", &["Off", "On"]),
            Self::Solo => Spec::discrete("Solo", &["Off", "On"]),
            Self::Direction => Spec::discrete("Direction", &["Up", "Down"]),
            Self::ArpStyle => Spec::discrete("Style", crate::ArpeggioStyle::NAMES),
            Self::ArpRate => Spec::range("Rate", "ms", 1., 6000., 250., 0),
            Self::ArpGate => Spec::range("Gate", "%", 1., 200., 100., 0),
            Self::ArpHold => Spec::discrete("Hold", &["Off", "On"]),
            Self::ArpDistance => Spec::range("Distance", "", -48., 48., 12., 0),
            Self::ArpUnit => Spec::discrete("Unit", &["Semitones", "Octaves", "Scale degrees"]),
            Self::ArpSteps => Spec::range("Steps", "", 0., 8., 0., 0),
            Self::ArpFollowScale => Spec::discrete("Project scale", &["Off", "On"]),
            Self::ArpRoot => Spec::discrete(
                "Root",
                &[
                    "C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B",
                ],
            ),
            Self::ArpScale => Spec::discrete(
                "Scale",
                &[
                    "Major",
                    "Minor",
                    "Dorian",
                    "Phrygian",
                    "Lydian",
                    "Mixolydian",
                    "Locrian",
                ],
            ),
            Self::ArpOffset => Spec::range("Offset", "", 0., 127., 0., 0),
            Self::ArpGroove => {
                const GROOVES: &[&str] = &[
                    crate::Groove::Straight.label(),
                    crate::Groove::Swing.label(),
                    crate::Groove::PushPull.label(),
                ];
                Spec::discrete("Groove", GROOVES)
            }
            Self::ArpGrooveAmount => Spec::range("Amount", "%", 0., 100., 100., 0),
            Self::ArpRetrigger => Spec::discrete("Retrigger", &["Off", "Note", "Beat"]),
            Self::ArpInterval => Spec::discrete(
                "Interval",
                &[
                    "1 bar", "2 bars", "4 bars", "8 bars", "1/32", "1/16", "1/12", "1/8", "1/6",
                    "1/4", "1/3", "1/2", "1/1",
                ],
            ),
            Self::ArpRepeats => Spec::range("Repeats", "", 0., 64., 0., 0),
            Self::ArpVelocity => Spec::discrete("Velocity", &["Off", "On"]),
            Self::ArpTarget => Spec::range("Target", "", 0., 127., 64., 0),
            Self::ArpDecay => Spec::range("Decay", "ms", 1., 60000., 1000., 0),
            Self::ArpVelocityReset => Spec::discrete("Reset velocity", &["Off", "On"]),
            Self::Bypass => Spec::discrete("Bypass", &["Off", "On"]),
            Self::Volume => Spec::range("Volume", "dB", -30., 6., 0., 1),
            Self::Pan => Spec::range("Pan", "", -100., 100., 0., 0),
            Self::Attack => Spec::range("Attack", "ms", 0., 6000., 40., 0),
            Self::Release => Spec::range("Release", "ms", 0., 6000., 640., 0),
            Self::Send => Spec::range("Send", "dB", -48., 12., 0., 1),
            Self::Tap => Spec::discrete("Tap", &["Post", "Pre"]),
            Self::LowCut => Spec::range("Low cut", "Hz", 20., 500., 86., 0),
            Self::HighShelf => Spec::range("High shelf", "dB", -9., 9., 3., 1),
            Self::ShelfFrequency => Spec::range("Shelf freq", "Hz", 20., 10000., 5000., 0),
            Self::Frequency => Spec::range("Frequency", "Hz", 20., 10000., 1000., 0),
            Self::Gain => Spec::range("Gain", "dB", -9., 9., 0., 1),
            Self::Decay => Spec::range("Decay", "s", 0.001, 8., 2.4, 3),
            Self::ReverbMix => Spec::range("Mix", "%", 0., 100., 38., 0),
            Self::Time => Spec::range("Time", "ms", 1., 6000., 324., 0),
            Self::Feedback => Spec::range("Feedback", "%", 0., 95., 42., 0),
            Self::Threshold => Spec::range("Threshold", "dB", -48., 0., -18., 1),
            Self::Ratio => Spec::range("Ratio", ":1", 1., 10., 3., 1),
            Self::Drive => Spec::range("Drive", "dB", 0., 24., 6., 1),
            Self::SaturatorMix => Spec::range("Mix", "%", 0., 100., 67., 0),
            #[cfg(feature = "registry-fixtures")]
            Self::JetDepth | Self::HollowDepth => Spec::range("Depth", "%", 0., 100., 50., 0),
            Self::Effect => Spec::discrete("Effect", &crate::Effect::CHOICES),
        }
    }

    pub const fn stepped(self) -> bool {
        !self.spec().choices.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    Node(Id, Param),
    Connection(Id, Param),
    /// The node owns the band. Its position and frequency are never part of the key.
    Band(Id, Id, Param),
}

impl Target {
    pub fn owner(self) -> Id {
        match self {
            Self::Node(id, _) | Self::Connection(id, _) | Self::Band(id, _, _) => id,
        }
    }

    pub fn param(self) -> Param {
        match self {
            Self::Node(_, key) | Self::Connection(_, key) | Self::Band(_, _, key) => key,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub id: Id,
    pub time: Time,
    pub value: f64,
    /// Shape of the segment from this point to the next. Zero means linear.
    #[serde(default, skip_serializing_if = "is_linear")]
    pub bend: f64,
}

fn is_linear(bend: &f64) -> bool {
    *bend == 0.
}

impl Point {
    /// A bounded rational easing in parameter units. Both extremes retain
    /// finite slope and have a midpoint at 10% or 90% of the transition.
    pub fn interpolate(a: f64, b: f64, bend: f64, fraction: f64) -> f64 {
        let u = fraction.clamp(0., 1.);
        let t = if bend == 0. {
            u
        } else {
            let k = 0.8 * bend;
            u * (1. + k) / (1. + k * (2. * u - 1.))
        };
        a + (b - a) * t
    }

    pub fn new(time: Time, value: f64) -> Self {
        Self {
            id: Id::new(),
            time,
            value,
            bend: 0.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub id: Id,
    pub target: Target,
    pub base: f64,
    pub points: Vec<Point>,
    pub visible: bool,
    /// None means active automation. A manual override never alters the base or the points.
    pub override_value: Option<f64>,
    /// Base and points are whole-note fractions in Sync, physical values otherwise.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub synced: bool,
    /// Switching the linked control's mode affects only its manual override.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub override_synced: bool,
}

impl Curve {
    pub fn new(target: Target, base: f64) -> Self {
        Self {
            id: Id::new(),
            target,
            base,
            points: vec![Point::new(Time::ZERO, base)],
            visible: true,
            override_value: None,
            synced: false,
            override_synced: false,
        }
    }

    pub fn stepped(&self) -> bool {
        self.synced || self.target.param().stepped()
    }

    /// Evaluate in the active control's native units. Project::value resolves physical units.
    pub fn value(&self, time: Time) -> f64 {
        self.override_value
            .unwrap_or_else(|| self.automated_value(time))
    }

    pub fn automated_value(&self, time: Time) -> f64 {
        let next = self.points.partition_point(|p| p.time <= time);
        match self.points.split_at(next) {
            ([], []) => self.base,
            ([], [first, ..]) => first.value,
            ([.., last], []) => last.value,
            ([.., a], [b, ..]) => {
                if self.stepped() {
                    return a.value;
                }
                // Subtract before converting to avoid losing tiny intervals late in a song.
                let delta = |t: Time| {
                    let n = t.num() as i128 * a.time.den() as i128
                        - a.time.num() as i128 * t.den() as i128;
                    n as f64 / t.den() as f64
                };
                Point::interpolate(a.value, b.value, a.bend, delta(time) / delta(b.time))
            }
        }
    }
}
