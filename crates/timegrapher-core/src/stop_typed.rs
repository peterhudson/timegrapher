//! Typed angles as a row of a Positions Test (#3062, step A1d2): a
//! [`Typed`] handle, the key [`Position::Typed`] carries, so a stop typed
//! for a stand is read, kept, charted, reported and opened again by the
//! same Position-keyed paths a named position is, and never taken for
//! one (no snapping: a typed stop is its own key, whatever its angles).
//!
//! Its written form is its name with its angles, "Wrist Out (tilt 30°,
//! rotation 90°)": the session file's `position`, the results file's
//! rows and the JSON's codes give it, and [`Position::parse`] reads it
//! back to the same key, with nothing else to look up. The angles are
//! written to round trip exactly, so the key read back is the key kept.
//!
//! Each distinct typed stop (its name and both angles) is kept once for
//! the life of the program, so a handle is `Copy` like the named
//! positions: a list holds a few, each kept once, however often read.

use crate::session::Position;
use std::sync::{Mutex, OnceLock};

/// Typed angles' key: one per distinct name and angles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Typed(u32);

/// One typed stop as kept: its name, angles and written form.
#[derive(Debug)]
struct Kept {
    name: &'static str,
    tilt_deg: f64,
    rotation_deg: f64,
    code: &'static str,
}

/// Every typed stop met so far, a handle its index.
fn kept() -> &'static Mutex<Vec<&'static Kept>> {
    static KEPT: OnceLock<Mutex<Vec<&'static Kept>>> = OnceLock::new();
    KEPT.get_or_init(|| Mutex::new(Vec::new()))
}

/// An angle as its key keeps it: −0 is 0, so the two are one stop.
fn key_deg(deg: f64) -> u64 {
    (deg + 0.0).to_bits()
}

/// An angle as the written form gives it: the shortest decimal that
/// reads back to the same number, "30", "22.5".
fn written_deg(deg: f64) -> String {
    format!("{}", deg + 0.0)
}

/// The most characters a name for typed angles takes where it is typed
/// (the app's Add Angles), so every place that shows one has a known
/// longest name to fit (Hugh 180 on #3152).
pub const NAME_MAX_CHARS: usize = 24;

/// The written form of typed angles: "Wrist Out (tilt 30°, rotation 90°)".
fn written(name: &str, tilt_deg: f64, rotation_deg: f64) -> String {
    format!("{name} ({})", angle_words(tilt_deg, rotation_deg))
}

/// The angles alone, as the written form gives them: "tilt 30°,
/// rotation 90°".
fn angle_words(tilt_deg: f64, rotation_deg: f64) -> String {
    format!(
        "tilt {}°, rotation {}°",
        written_deg(tilt_deg),
        written_deg(rotation_deg)
    )
}

impl Typed {
    /// The key of typed angles named `name` (trimmed), the same for the
    /// same name and angles; none without a name or for an angle that is
    /// not a number.
    pub(crate) fn of(name: &str, tilt_deg: f64, rotation_deg: f64) -> Option<Typed> {
        let name = name.trim();
        if name.is_empty() || !tilt_deg.is_finite() || !rotation_deg.is_finite() {
            return None;
        }
        let mut all = kept().lock().unwrap_or_else(|e| e.into_inner());
        let same = |k: &&Kept| {
            k.name == name
                && key_deg(k.tilt_deg) == key_deg(tilt_deg)
                && key_deg(k.rotation_deg) == key_deg(rotation_deg)
        };
        if let Some(i) = all.iter().position(same) {
            return Some(Typed(i as u32));
        }
        let code = written(name, tilt_deg, rotation_deg);
        let one: &'static Kept = Box::leak(Box::new(Kept {
            name: Box::leak(name.to_string().into_boxed_str()),
            tilt_deg: tilt_deg + 0.0,
            rotation_deg: rotation_deg + 0.0,
            code: Box::leak(code.into_boxed_str()),
        }));
        all.push(one);
        Some(Typed((all.len() - 1) as u32))
    }

    fn get(self) -> &'static Kept {
        let all = kept().lock().unwrap_or_else(|e| e.into_inner());
        all[self.0 as usize]
    }

    /// The name the user gave the angles.
    pub fn name(self) -> &'static str {
        self.get().name
    }

    /// The tilt and rotation, degrees, as typed.
    pub fn angles(self) -> (f64, f64) {
        let k = self.get();
        (k.tilt_deg, k.rotation_deg)
    }

    /// The written form, "Wrist Out (tilt 30°, rotation 90°)".
    pub fn code(self) -> &'static str {
        self.get().code
    }

    /// The angles alone, without the name: "tilt 30°, rotation 90°".
    pub fn angle_words(self) -> String {
        let (tilt, rotation) = self.angles();
        angle_words(tilt, rotation)
    }

    /// The typed angles a written form gives: a name, then " (tilt <t>°,
    /// rotation <r>°)" at its end, each angle a number. None for any
    /// other text, a position's names among them.
    pub(crate) fn parse(s: &str) -> Option<Typed> {
        let body = s.trim().strip_suffix("°)")?;
        let (head, rotation) = body.rsplit_once("°, rotation ")?;
        let (name, tilt) = head.rsplit_once(" (tilt ")?;
        let deg = |t: &str| t.parse::<f64>().ok().filter(|d| d.is_finite());
        Typed::of(name, deg(tilt)?, deg(rotation)?)
    }
}

impl From<Typed> for Position {
    fn from(t: Typed) -> Position {
        Position::Typed(t)
    }
}
