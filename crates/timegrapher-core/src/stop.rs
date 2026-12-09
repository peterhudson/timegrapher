//! A stop a guided test measures (#3062, Norm 175 Q6a, Hugh 151): one of
//! the named [`Position`]s, a dial stop of a 12 or 16 stop Dynamic Poise
//! test that falls between them, or tilt and rotation angles typed for a
//! stand. A position keeps its name and its stored form; a dial stop is
//! named by the hour at its top on the quarter-hour grid, through the
//! same naming rules as the positions ([`crate::position_names`]); a typed
//! stop is never counted as a named position, even where its angles land
//! on one (no snapping).
//!
//! Stored, a position is its code as today ("3H", "CH"); a dial stop is
//! its angle with its Crown-form code beside it,
//! `{"dial_deg": 22.5, "code": "12H45"}`; a typed stop its name and
//! angles, `{"name": "Wrist Out", "tilt_deg": 30.0, "rotation_deg": 90.0}`.
//!
//! The app's My List, Stops 8 / 12 / 16 and the table over a list call
//! these (#3062 steps A1, A2); until then only tests do.
#![cfg_attr(not(test), allow(dead_code))]

use crate::position_names::{self, PositionNames, QUARTERS};
use crate::session::Position;
use serde::{Deserialize, Serialize, Serializer};

/// Degrees of dial between quarter hours.
const QUARTER_DEG: f64 = 360.0 / QUARTERS as f64;

/// Quarter hours between the named upright positions (45°).
const NAMED_EVERY: usize = 6;

/// How near a whole quarter hour an angle must be to be one: float
/// rounding only, never a tolerance on what the user meant.
const ON_GRID: f64 = 1e-9;

/// The Dynamic Poise test's stop counts (the toolbar's `Stops`), the first
/// the default.
pub(crate) const POISE_STOPS: [usize; 3] = [8, 12, 16];

/// A stop a test measures.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stop {
    /// One of the named positions.
    Position(Position),
    /// Upright with this many quarter hours from 12 at the top, on no
    /// named position (never a multiple of 45°: those are
    /// [`Stop::Position`]).
    Dial { quarters: usize },
    /// Angles typed for a stand, with the name the user gave them.
    Typed {
        name: String,
        tilt_deg: f64,
        rotation_deg: f64,
    },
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

    /// The upright stop `quarters` from 12 at the top.
    fn of_quarters(quarters: usize) -> Stop {
        let q = quarters % QUARTERS;
        if q.is_multiple_of(NAMED_EVERY) {
            let deg = q as f64 * QUARTER_DEG;
            if let Some(p) = Position::UPRIGHT
                .into_iter()
                .find(|p| p.top_deg() == Some(deg))
            {
                return Stop::Position(p);
            }
        }
        Stop::Dial { quarters: q }
    }

    /// The stops of a Dynamic Poise test of `count` ([`POISE_STOPS`]),
    /// evenly round the dial in the order the stand turns them, 9H first,
    /// as [`Position::UPRIGHT`] does; none for another count.
    pub(crate) fn poise(count: usize) -> Option<Vec<Stop>> {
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

    /// Typed angles named `name` as the user enters them, refused
    /// without a name, with a name [`Stop::parse`] reads as a position or
    /// a dial stop (it would sit beside that position's row under the
    /// same name, Hugh 151 on #3067), or with an angle that is not a
    /// number.
    pub(crate) fn typed(name: &str, tilt_deg: f64, rotation_deg: f64) -> Result<Stop, String> {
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

    /// The named position, for a stop that is one; none for a dial stop
    /// or typed angles, which no position figure takes in.
    pub(crate) fn position(&self) -> Option<Position> {
        match self {
            Stop::Position(p) => Some(*p),
            _ => None,
        }
    }

    /// Quarter hours from 12 at the top, upright; none lying flat or typed.
    fn quarters(&self) -> Option<usize> {
        match self {
            Stop::Position(p) => p.top_deg().map(|_| quarters_of(*p)),
            Stop::Dial { quarters } => Some(*quarters),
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
            Stop::Dial { quarters } => Some(position_names::quarter_code(*quarters)),
            Stop::Typed { .. } => None,
        }
    }

    /// The short name in `names`: a position's, a dial stop's "12H45" or
    /// in Hour Down "6:45D"; typed angles' own name.
    pub(crate) fn short_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.short_in(names),
            Stop::Dial { quarters } => match names {
                PositionNames::HourDown => {
                    format!("{}D", position_names::clock_quarter(bottom(*quarters)))
                }
                _ => position_names::quarter_code(*quarters),
            },
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The name in words in `names`: a position's, a dial stop's "12:45
    /// Up" or in Hour Down "6:45 Down"; typed angles' own name.
    pub(crate) fn words_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.words_in(names),
            Stop::Dial { quarters } => match names {
                PositionNames::HourDown => {
                    format!("{} Down", position_names::clock_quarter(bottom(*quarters)))
                }
                _ => format!("{} Up", position_names::clock_quarter(*quarters)),
            },
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The label a table row gives the stop in `names`: a position's
    /// ([`Position::label_in`]), a dial stop's words with its short name,
    /// "12:45 Up (12H45)", "6:45 Down (6:45D)"; typed angles' own name.
    pub(crate) fn label_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.label_in(names),
            Stop::Dial { .. } => format!("{} ({})", self.words_in(names), self.short_in(names)),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The label the Dynamic Poise table gives the stop in `names`: a
    /// position's ([`Position::poise_label_in`]); a dial stop's is its
    /// label, which already names the hour at the top.
    pub(crate) fn poise_label_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.poise_label_in(names),
            _ => self.label_in(names),
        }
    }

    /// The hover's other names, once each: a position's
    /// ([`Position::also_in`]); a dial stop's by the same rule; none for
    /// typed angles.
    pub(crate) fn also_in(&self, names: PositionNames) -> Option<String> {
        match self {
            Stop::Position(p) => p.also_in(names),
            Stop::Dial { .. } => position_names::also(
                &[self.label_in(names)],
                PositionNames::ALL.map(|n| self.words_in(n)),
                PositionNames::ALL.map(|n| self.short_in(n)),
            ),
            Stop::Typed { .. } => None,
        }
    }

    /// The line under a My List row's name: "Position" for a named stop,
    /// "Typed: tilt 30°, rotation 90°" for typed angles (#3062 spec 3A).
    pub(crate) fn kind_line(&self) -> String {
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
        if let Some(p) = Position::parse(s) {
            return Some(Stop::Position(p));
        }
        let k: String = s
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let bare = |q: usize| position_names::clock_quarter(q).replace(':', "");
        (0..QUARTERS)
            .filter(|q| !q.is_multiple_of(NAMED_EVERY))
            .find(|&q| {
                let down = bare(bottom(q));
                [
                    position_names::quarter_code(q).to_ascii_lowercase(),
                    format!("{}up", bare(q)),
                    format!("{down}d"),
                    format!("{down}down"),
                ]
                .contains(&k)
            })
            .map(|quarters| Stop::Dial { quarters })
    }
}

/// Quarter hours from 12 at the top of upright `p`; 0 lying flat.
fn quarters_of(p: Position) -> usize {
    p.top_deg()
        .map_or(0, |d| (d / QUARTER_DEG).round() as usize)
}

/// The quarter hour at the bottom when `quarters` is at the top.
fn bottom(quarters: usize) -> usize {
    (quarters + QUARTERS / 2) % QUARTERS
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
            Stop::Position(p) => p.serialize(s),
            Stop::Dial { quarters } => Stored::Dial(StoredDial {
                dial_deg: *quarters as f64 * QUARTER_DEG,
                code: Some(position_names::quarter_code(*quarters)),
            })
            .serialize(s),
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
pub(crate) mod table;

#[cfg(test)]
#[path = "stop_tests.rs"]
mod tests;
