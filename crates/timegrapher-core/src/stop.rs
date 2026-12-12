//! A stop a guided test measures (#3062, Norm 175 Q6a, Hugh 151): a
//! [`Position`], one of the named ones or a dial stop of a 12 or 16 stop
//! Dynamic Poise test that falls between them ([`Position::Dial`],
//! named by the hour at its top on the quarter-hour grid through the same
//! naming rules, [`crate::position_names`]), or tilt and rotation angles
//! typed for a stand. A typed stop is never counted as a position, even
//! where its angles land on one (no snapping).
//!
//! Stored, a named position is its code as today ("3H", "CH"); a dial
//! stop is its angle with its Crown-form code beside it,
//! `{"dial_deg": 22.5, "code": "12H45"}`; a typed stop its name and
//! angles, `{"name": "Wrist Out", "tilt_deg": 30.0, "rotation_deg": 90.0}`.
//!
//! The app's stand thread asks its stand to turn to a `Stop` (#3062,
//! step A1a), and its My List builds typed stops (step A1c). Stops 8 /
//! 12 / 16 and the table over a list call the rest (steps A1b, A2).
#![cfg_attr(not(test), allow(dead_code))]

use crate::position_names::{self, PositionNames, QUARTERS};
use crate::session::Position;
use serde::{Deserialize, Serialize, Serializer};

/// Degrees of dial between quarter hours.
const QUARTER_DEG: f64 = 360.0 / QUARTERS as f64;

/// How near a whole quarter hour an angle must be to be one: float
/// rounding only, never a tolerance on what the user meant.
const ON_GRID: f64 = 1e-9;

/// The Dynamic Poise test's stop counts (the toolbar's `Stops`), the first
/// the default.
pub(crate) const POISE_STOPS: [usize; 3] = [8, 12, 16];

/// A stop a test measures.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// A position: one of the named ones, or a 12 or 16 stop test's dial
    /// stop ([`Position::Dial`]).
    Position(Position),
    /// Angles typed for a stand, with the name the user gave them.
    Typed {
        name: String,
        tilt_deg: f64,
        rotation_deg: f64,
    },
}

/// A position's stop: typed angles' key ([`Position::Typed`]) gives
/// the typed stop back, every other position its own stop.
impl From<Position> for Stop {
    fn from(p: Position) -> Stop {
        match p {
            Position::Typed(t) => {
                let (tilt_deg, rotation_deg) = t.angles();
                Stop::Typed {
                    name: t.name().into(),
                    tilt_deg,
                    rotation_deg,
                }
            }
            p => Stop::Position(p),
        }
    }
}

/// A stop is a named position only when it is that position: a dial
/// stop or typed angles never are, wherever they land (no snapping).
impl PartialEq<Position> for Stop {
    fn eq(&self, p: &Position) -> bool {
        self.position() == Some(*p)
    }
}

impl Stop {
    /// The upright stop with `deg` (clockwise from 12) at the top: the
    /// named position where it is a multiple of 45°, else a dial stop.
    /// None off the quarter-hour grid.
    pub(crate) fn dial(deg: f64) -> Option<Stop> {
        let q = deg.rem_euclid(360.0) / QUARTER_DEG;
        let whole = q.round();
        ((q - whole).abs() < ON_GRID).then(|| Stop::of_quarters(whole as usize % QUARTERS))
    }

    /// The upright stop `quarters` from 12 at the top
    /// ([`Position::at_quarters`]).
    fn of_quarters(quarters: usize) -> Stop {
        Stop::Position(Position::at_quarters(quarters))
    }

    /// The stops of a Dynamic Poise test of `count` ([`POISE_STOPS`]),
    /// evenly round the dial in the order the stand turns them, 9H first,
    /// as [`Position::UPRIGHT`] does; none for another count.
    pub fn poise(count: usize) -> Option<Vec<Stop>> {
        if !POISE_STOPS.contains(&count) {
            return None;
        }
        let step = QUARTERS / count;
        let start = quarters_of(Position::H9);
        Some(
            (0..count)
                .map(|i| Stop::of_quarters((start + QUARTERS - i * step) % QUARTERS))
                .collect(),
        )
    }

    /// The turn between the stops of a Dynamic Poise test of `count`
    /// ([`Stop::poise`]), degrees: 45, 30 or 22.5.
    pub fn poise_step_deg(count: usize) -> f64 {
        360.0 / count.max(1) as f64
    }

    /// Typed angles named `name` as the user enters them, refused
    /// without a name, with a name [`Stop::parse`] reads as a position or
    /// a dial stop (it would sit beside that position's row under the
    /// same name, Hugh 151 on #3067), or with an angle that is not a
    /// number.
    pub fn typed(name: &str, tilt_deg: f64, rotation_deg: f64) -> Result<Stop, String> {
        if Stop::parse(name.trim()).is_some() {
            return Err(format!(
                "\u{201c}{}\u{201d} names a position: give the typed angles another name",
                name.trim()
            ));
        }
        Stop::kept_typed(name, tilt_deg, rotation_deg)
    }

    /// Typed angles as a file keeps them: refused without a name or with
    /// an angle that is not a number, but not for a name a later release
    /// reads as a position, so a take kept before still opens with every
    /// mark (Felix 40 on #3067).
    fn kept_typed(name: &str, tilt_deg: f64, rotation_deg: f64) -> Result<Stop, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A typed stop needs a name".into());
        }
        if !(tilt_deg.is_finite() && rotation_deg.is_finite()) {
            return Err(format!("{name}: tilt and rotation must be numbers"));
        }
        Ok(Stop::Typed {
            name: name.into(),
            tilt_deg,
            rotation_deg,
        })
    }

    /// The position, for a stop that is one, named or a dial stop; none
    /// for typed angles, which no position figure takes in.
    pub fn position(&self) -> Option<Position> {
        match self {
            Stop::Position(p) => p.named(),
            _ => None,
        }
    }

    /// The key a test's rows, readings and files take the stop by (#3062,
    /// step A1d2): its position, or typed angles' own
    /// [`Position::Typed`], never a named position's. None only for typed
    /// angles with no name or an angle that is not a number, which
    /// [`Stop::typed`] and a file's reading refuse.
    pub fn key(&self) -> Option<Position> {
        match self {
            Stop::Position(p) => Some(*p),
            Stop::Typed {
                name,
                tilt_deg,
                rotation_deg,
            } => typed::Typed::of(name, *tilt_deg, *rotation_deg).map(Position::Typed),
        }
    }

    /// The named position the stop is, one of the ten: none for a dial
    /// stop ([`Position::Dial`]) or typed angles. A stand turns to it by
    /// its own ways, and a run-down cycles only through these.
    pub fn named(&self) -> Option<Position> {
        self.position().filter(|p| !matches!(p, Position::Dial(_)))
    }

    /// Quarter hours from 12 at the top, upright; none lying flat or typed.
    fn quarters(&self) -> Option<usize> {
        match self {
            Stop::Position(p) => p.top_deg().map(|_| quarters_of(*p)),
            Stop::Typed { .. } => None,
        }
    }

    /// The angle at the top, degrees clockwise from 12; none lying flat or
    /// typed.
    pub(crate) fn top_deg(&self) -> Option<f64> {
        self.quarters().map(|q| q as f64 * QUARTER_DEG)
    }

    /// Witschi's code in Crown form: a position's ("CH", "3H"), a dial
    /// stop's "12H45"; none for typed angles.
    pub(crate) fn code(&self) -> Option<String> {
        match self {
            Stop::Position(p) => Some(p.code().to_string()),
            Stop::Typed { .. } => None,
        }
    }

    /// The short name in `names`: a position's, a dial stop's "12H45" or
    /// in Hour Down "6:45D"; typed angles' own name.
    pub fn short_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.short_in(names),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The name in words in `names`: a position's, a dial stop's "12:45
    /// Up" or in Hour Down "6:45 Down"; typed angles' own name.
    pub(crate) fn words_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.words_in(names),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The label a table row gives the stop in `names`: a position's
    /// ([`Position::label_in`]), a dial stop's words with its short name,
    /// "12:45 Up (12H45)", "6:45 Down (6:45D)"; typed angles' own name.
    pub fn label_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.label_in(names),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The label the Dynamic Poise table gives the stop in `names`: a
    /// position's ([`Position::poise_label_in`]); a dial stop's is its
    /// label, which already names the hour at the top.
    pub(crate) fn poise_label_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.poise_label_in(names),
            Stop::Typed { .. } => self.label_in(names),
        }
    }

    /// The hover's other names, once each: a position's
    /// ([`Position::also_in`]); a dial stop's by the same rule; none for
    /// typed angles.
    pub(crate) fn also_in(&self, names: PositionNames) -> Option<String> {
        match self {
            Stop::Position(p) => p.also_in(names),
            Stop::Typed { .. } => None,
        }
    }

    /// The line under a My List row's name: "Position" for a named stop,
    /// "Typed: tilt 30°, rotation 90°" for typed angles (#3062 spec 3A).
    pub fn kind_line(&self) -> String {
        match self {
            Stop::Typed {
                tilt_deg,
                rotation_deg,
                ..
            } => format!(
                "Typed: tilt {}°, rotation {}°",
                degrees(*tilt_deg),
                degrees(*rotation_deg)
            ),
            _ => "Position".into(),
        }
    }

    /// The stop a name gives: any name [`Position::parse`] takes, else a
    /// dial stop's code or hour, "12h45", "12:45 up", "6:45d", "6:45
    /// down", "1H", "7D", ignoring case, spaces, hyphens and underscores.
    pub(crate) fn parse(s: &str) -> Option<Stop> {
        Position::parse(s).map(Stop::Position)
    }
}

/// Quarter hours from 12 at the top of upright `p`; 0 lying flat.
fn quarters_of(p: Position) -> usize {
    position_names::top_quarters(p).unwrap_or(0)
}

/// An angle as the user typed it: whole degrees bare, else to a tenth.
fn degrees(deg: f64) -> String {
    let tenths = (deg * 10.0).round() / 10.0;
    if tenths.fract() == 0.0 {
        format!("{tenths:.0}")
    } else {
        format!("{tenths:.1}")
    }
}

impl Serialize for Stop {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Stop::Position(p @ Position::Dial(q)) => Stored::Dial(StoredDial {
                dial_deg: q.get() as f64 * QUARTER_DEG,
                code: Some(p.code().to_string()),
            })
            .serialize(s),
            Stop::Position(p) => p.serialize(s),
            Stop::Typed {
                name,
                tilt_deg,
                rotation_deg,
            } => Stored::Typed(StoredTyped {
                name: name.clone(),
                tilt_deg: *tilt_deg,
                rotation_deg: *rotation_deg,
            })
            .serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Stop {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        match Stored::deserialize(d)? {
            Stored::Named(code) => Position::parse(&code)
                .map(Stop::Position)
                .ok_or_else(|| D::Error::custom(format!("{code:?} names no position"))),
            Stored::Dial(StoredDial { dial_deg, code }) => {
                let stop = Stop::dial(dial_deg).ok_or_else(|| {
                    D::Error::custom(format!("dial_deg {dial_deg} is not on a quarter hour"))
                })?;
                match (code, stop.code()) {
                    (Some(c), Some(want)) if c != want => Err(D::Error::custom(format!(
                        "code {c} is not {dial_deg}°'s {want}"
                    ))),
                    _ => Ok(stop),
                }
            }
            Stored::Typed(StoredTyped {
                name,
                tilt_deg,
                rotation_deg,
            }) => Stop::kept_typed(&name, tilt_deg, rotation_deg).map_err(D::Error::custom),
        }
    }
}

/// A stop as it is stored: a position's code, a dial stop's angle or
/// typed angles.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    Named(String),
    Dial(StoredDial),
    Typed(StoredTyped),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredDial {
    dial_deg: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredTyped {
    name: String,
    tilt_deg: f64,
    rotation_deg: f64,
}

#[path = "stop_table.rs"]
pub mod table;

#[path = "stop_typed.rs"]
pub mod typed;

#[cfg(test)]
#[path = "stop_tests.rs"]
mod tests;
