//! What a motorised stand found wrong with a reading (#3053), kept with
//! the take as facts and worded here whenever it is shown (#3191).
//!
//! A take keeps them in its `session.json`, each with the stretch of the
//! sound it is of. Builds before v1.3 refuse a `session.toml` with a key
//! they don't know, and pass over one in `session.json` (#3801).

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::session::{Position, RecordingEntry};

/// The key they are kept under, in `session.json` and on a row of
/// `positions-test.json`.
const KEY: &str = "stand_notes";

/// Why a reading is flagged ([`super::turn::Turner::reading_ends`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "fault", rename_all = "snake_case")]
pub enum Fault {
    /// A servo moved this far while it was measured, more than was
    /// allowed then.
    Moved {
        deg: f64,
        allowed_deg: f64,
    },
    /// It ended this far from the position, more than was allowed then.
    OffPosition {
        deg: f64,
        allowed_deg: f64,
    },
    LeftLimits,
    /// The stand couldn't be read back, and why.
    NotReadBack {
        why: String,
    },
    /// A note kept as finished words, as takes had it before #3191.
    Words {
        words: String,
    },
    /// One a newer version keeps: the reading is flagged all the same.
    #[serde(other)]
    Unknown,
}

impl Fault {
    /// In words, for the reading labelled `label`.
    pub fn words(&self, label: &str) -> String {
        match self {
            Fault::Moved { deg, allowed_deg } => format!(
                "{label}: the stand moved {deg:.1}° while this position was measured, more than \
                 the {allowed_deg:.0}° a reading allows."
            ),
            Fault::OffPosition { deg, allowed_deg } => format!(
                "{label}: the stand was {deg:.1}° from this position as it was measured, more \
                 than the {allowed_deg:.0}° a reading allows."
            ),
            Fault::LeftLimits => {
                format!("{label}: the stand left its limits while this position was measured.")
            }
            Fault::NotReadBack { why } => format!(
                "{label}: the stand couldn't be read back after this position was measured \
                 ({why}), so it may have moved."
            ),
            Fault::Words { words } => words.clone(),
            Fault::Unknown => format!("{label}: the stand flagged this reading."),
        }
    }
}

impl From<&str> for Fault {
    fn from(words: &str) -> Fault {
        Fault::Words {
            words: words.into(),
        }
    }
}

/// A flagged reading: its position, where it is in the take's sound, and
/// its fault.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StandNote {
    /// The position's code ([`Position::file_code`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
    /// Seconds into the sound, as `session.toml`'s entries give them; left
    /// out on a row of a test's results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_s: Option<f64>,
    #[serde(flatten)]
    pub fault: Fault,
}

impl From<&str> for StandNote {
    fn from(words: &str) -> StandNote {
        StandNote {
            position: None,
            start_s: None,
            end_s: None,
            fault: words.into(),
        }
    }
}

impl StandNote {
    /// The position it is of, where it names one this build knows.
    pub fn at(&self) -> Option<Position> {
        self.position.as_deref().and_then(Position::parse)
    }

    /// Whether any of its sound is between `start_s` and `end_s`, one left
    /// out reaching past the sound.
    pub fn overlaps(&self, start_s: Option<f64>, end_s: Option<f64>) -> bool {
        let from = |s: Option<f64>| s.unwrap_or(f64::NEG_INFINITY);
        let to = |e: Option<f64>| e.unwrap_or(f64::INFINITY);
        from(start_s) < to(self.end_s) && from(self.start_s) < to(end_s)
    }
}

/// `notes` in words, each once and in order, its position as `label`
/// names it.
pub fn words(notes: &[StandNote], label: impl Fn(Position) -> String) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in notes {
        let label = match n.at() {
            Some(p) => label(p),
            None => n.position.clone().unwrap_or_default(),
        };
        let w = n.fault.words(&label);
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

/// The notes `session.toml`'s `entries` keep as finished words, one to a
/// line: takes a development build of v1.3 saved.
pub fn in_entries(entries: &[RecordingEntry]) -> Vec<StandNote> {
    let of = |e: &RecordingEntry| {
        let mut notes = lines(e.stand_note.as_deref().unwrap_or_default());
        for n in &mut notes {
            n.position.clone_from(&e.position);
            (n.start_s, n.end_s) = (e.start_s, e.end_s);
        }
        notes
    };
    entries.iter().flat_map(of).collect()
}

/// The notes a take's `session.json`, read as `about`, keeps.
pub fn in_record(about: &Value) -> Vec<StandNote> {
    about.get(KEY).map(read).unwrap_or_default()
}

/// [`in_record`] of the take in the folder `dir`; none where its
/// `session.json` can't be read, which its breaks say.
pub fn in_folder(dir: &Path) -> Vec<StandNote> {
    let about = crate::breaks::read_session(&dir.join(crate::take::RECORD));
    about
        .ok()
        .flatten()
        .map(|v| in_record(&v))
        .unwrap_or_default()
}

/// For a results row's field: its notes, or the finished words an earlier
/// build kept there.
pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<StandNote>, D::Error> {
    Value::deserialize(d).map(|v| read(&v))
}

/// The notes in `v`. One this build can't read still flags its reading.
fn read(v: &Value) -> Vec<StandNote> {
    let one = |v: &Value| {
        StandNote::deserialize(v).unwrap_or_else(|_| StandNote {
            position: v["position"].as_str().map(String::from),
            start_s: v["start_s"].as_f64(),
            end_s: v["end_s"].as_f64(),
            fault: Fault::Unknown,
        })
    };
    match v {
        Value::String(words) => lines(words),
        Value::Array(notes) => notes.iter().map(one).collect(),
        _ => Vec::new(),
    }
}

fn lines(words: &str) -> Vec<StandNote> {
    let lines = words.lines().map(str::trim).filter(|l| !l.is_empty());
    lines.map(StandNote::from).collect()
}

#[cfg(test)]
#[path = "note_tests.rs"]
mod tests;
