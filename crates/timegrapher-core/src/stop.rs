//! A stop a guided test measures (#3062, Norm 175 Q6a, Hugh 151): one of
//! the named [`Position`]s, or tilt and rotation angles typed for a
//! stand. A typed stop is never counted as a position, even where its
//! angles land on one (no snapping).
//!
//! Stored, a named position is its code as today ("3H", "CH"); a typed
//! stop its name and angles,
//! `{"name": "Wrist Out", "tilt_deg": 30.0, "rotation_deg": 90.0}`.
//!
//! The app's stand thread asks its stand to turn to a `Stop` (#3062,
//! step A1a), and its My List builds typed stops (step A1c).
#![cfg_attr(not(test), allow(dead_code))]

use crate::position_names::PositionNames;
use crate::session::Position;
use serde::{Deserialize, Serialize, Serializer};

/// A stop a test measures.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// One of the named positions.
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

/// A stop is a named position only when it is that position: typed
/// angles never are, wherever they land (no snapping).
impl PartialEq<Position> for Stop {
    fn eq(&self, p: &Position) -> bool {
        self.position() == Some(*p)
    }
}

impl Stop {
    /// The stops of a Dynamic Poise test: the eight upright positions,
    /// 45° apart, in the order the stand turns them, 9H first
    /// ([`Position::UPRIGHT`]).
    pub fn poise() -> Vec<Stop> {
        Position::UPRIGHT.map(Stop::Position).to_vec()
    }

    /// Typed angles named `name` as the user enters them, refused
    /// without a name, with a name [`Stop::parse`] reads as a position or
    /// (it would sit beside that position's row under the same name,
    /// Hugh 151 on #3067), or with an angle that is not a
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

    /// The named position, for a stop that is one; none for typed angles,
    /// which no position figure takes in. A stand turns to it by its own
    /// ways, and a run-down cycles only through these.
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

    /// The angle at the top, degrees clockwise from 12; none lying flat or
    /// typed.
    pub(crate) fn top_deg(&self) -> Option<f64> {
        self.position().and_then(Position::top_deg)
    }

    /// Witschi's code in Crown form: a position's ("CH", "3H"); none for
    /// typed angles.
    pub(crate) fn code(&self) -> Option<String> {
        match self {
            Stop::Position(p) => Some(p.code().to_string()),
            Stop::Typed { .. } => None,
        }
    }

    /// The short name in `names`: a position's; typed angles' own name.
    pub fn short_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.short_in(names),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The name in words in `names`: a position's; typed angles' own
    /// name.
    pub fn words_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.words_in(names),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The label a table row gives the stop in `names`: a position's
    /// ([`Position::label_in`]); typed angles' own name.
    pub fn label_in(&self, names: PositionNames) -> String {
        match self {
            Stop::Position(p) => p.label_in(names),
            Stop::Typed { name, .. } => name.clone(),
        }
    }

    /// The hover's other names, once each: a position's
    /// ([`Position::also_in`]); none for typed angles.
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

    /// The stop a name gives: any name [`Position::parse`] takes.
    pub(crate) fn parse(s: &str) -> Option<Stop> {
        Position::parse(s).map(Stop::Position)
    }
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
            Stored::Typed(StoredTyped {
                name,
                tilt_deg,
                rotation_deg,
            }) => Stop::kept_typed(&name, tilt_deg, rotation_deg).map_err(D::Error::custom),
        }
    }
}

/// A stop as it is stored: a position's code or typed angles.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Stored {
    Named(String),
    Typed(StoredTyped),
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
