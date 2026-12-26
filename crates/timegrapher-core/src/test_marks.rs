//! A guided test's own marks on its take: where it settled, the time it
//! didn't use (turns, a position given up, a pause) and what it measured,
//! in the sound's own seconds, kept in a file of their own beside the
//! session file so a take opened again shows them as the test did
//! (#1957). A file of its own, not a key in `session.toml`, so every
//! release that reads session files still opens the take; a take with
//! none reads as it always has.

use crate::session::Manifest;
use serde::{Deserialize, Serialize};
use std::path::Path;

macro_rules! none_measured {
    () => {
        "The test was stopped before any position was measured."
    };
}

/// The file's name, beside `session.toml`.
pub const FILE: &str = "test-marks.json";
/// Over the empty table of a test stopped before any position was
/// measured, after Stop and opened again (#2147, #3756).
pub const NONE_MEASURED: &str = none_measured!();
/// Of a test that went through every position and heard no regular beat in
/// any (#3870).
pub const NOTHING_HEARD: &str = "No regular beat was heard in any position.";
/// What `session` says before the figures of such a test's take: it reads
/// the sound, of which the test read nothing (Felix 88 on #3756).
pub const TEST_NOTE: &str = concat!(
    none_measured!(),
    " These figures are of the take's sound, not of a test."
);
/// What the file says it is.
pub const FORMAT: &str = "timegrapher.test-marks/1";

/// Seconds within which two times are one: a change of position dragged
/// away and back can differ in its last bits, far under a sample.
const SAME_TIME_S: f64 = 1e-6;

/// What one stretch of a test's take was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// Before the test's first position.
    BeforeTest,
    /// Settling after a move, before its measuring.
    Settling,
    /// Time the test didn't use: a turn, a position given up, a pause.
    NotUsed,
}

/// Which guided test made the take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    Positions,
    DynamicPoise,
    Complication,
}

/// One marked stretch, start and end in seconds of the take's sound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marked {
    pub start_s: f64,
    pub end_s: f64,
    pub mark: Mark,
}

/// A guided test's marks on its take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestMarks {
    pub format: String,
    pub test: Test,
    /// What it settled, didn't use and waited before, oldest first.
    pub marks: Vec<Marked>,
    /// What it measured, oldest first: as the session file's entries list.
    pub measured: Vec<(f64, f64)>,
    /// The stop each of `measured` was, in its order (#3062), where the
    /// test measured typed angles. Left out, as every take
    /// before kept it and as a take of named positions still does: then
    /// the session file's positions are the stops, so older releases
    /// still open it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) stops: Vec<crate::stop::Stop>,
}

impl TestMarks {
    pub fn new(test: Test, marks: Vec<Marked>, measured: Vec<(f64, f64)>) -> Self {
        TestMarks {
            format: FORMAT.to_string(),
            test,
            marks,
            measured,
            stops: Vec::new(),
        }
    }

    /// The marks with the stop of each of `measured`, kept only where one
    /// is not a named position ([`TestMarks::stops`]); refused where
    /// there is not one stop for each, as [`TestMarks::read`] would refuse
    /// the file and lose every mark with it.
    pub fn with_stops(mut self, stops: Vec<crate::stop::Stop>) -> Result<Self, String> {
        if stops.len() != self.measured.len() {
            return Err(stops_count_error(stops.len(), self.measured.len()));
        }
        self.stops = if stops.iter().all(|s| s.position().is_some()) {
            Vec::new()
        } else {
            stops
        };
        Ok(self)
    }

    /// The stop each of `measured` was, where the file keeps them; none
    /// where the session file's positions are the stops.
    #[cfg(test)]
    pub(crate) fn stops(&self) -> Option<&[crate::stop::Stop]> {
        (!self.stops.is_empty()).then_some(self.stops.as_slice())
    }

    /// Whether the test was stopped before any position was measured: its
    /// take's session file then lists where the watch lay, but the test
    /// read nothing (#3756, #3762). Not a Complication Test's, whose
    /// session file names each stretch it measured.
    pub fn none_measured(&self) -> bool {
        self.test != Test::Complication && self.measured.is_empty()
    }

    /// Whether one of the entries of the take's session file `m`, as it is
    /// now, starts or ends elsewhere than what the test measured: a change
    /// of position was dragged since (#4273). An end left out runs to the
    /// sound's, which isn't known here, so it is not compared. Never where
    /// an hour is gone from the middle of the sound: that ends an entry too
    /// ([`Manifest::placed_to_s`]), and what the test measured while the
    /// sound was whole stands.
    pub fn moved_since(&self, m: &Manifest) -> bool {
        let moved = |a: f64, b: f64| (a - b).abs() > SAME_TIME_S;
        m.placed_to_s.is_none()
            && (self.measured.iter().zip(&m.recordings)).any(|(&(from, to), e)| {
                moved(from, e.start_s.unwrap_or(0.0)) || e.end_s.is_some_and(|end| moved(to, end))
            })
    }

    /// The file's text.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// The marks kept in the take `dir`: none where it has no file, and
    /// why where its file can't be read, which is said, never taken for
    /// none.
    pub fn read(dir: &Path) -> Result<Option<Self>, String> {
        let path = dir.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{FILE}: {e}")),
        };
        let marks: TestMarks = serde_json::from_str(&text).map_err(|e| format!("{FILE}: {e}"))?;
        if marks.format != FORMAT {
            return Err(format!("{FILE}: format {} is not {FORMAT}", marks.format));
        }
        if !marks.stops.is_empty() && marks.stops.len() != marks.measured.len() {
            return Err(stops_count_error(marks.stops.len(), marks.measured.len()));
        }
        Ok(Some(marks))
    }
}

/// Whether the take in `dir`, whose session file is `m`, is of a test
/// stopped before any position was measured
/// ([`TestMarks::none_measured`]), with no position painted on it since,
/// which is read. Marks that can't be read are why.
pub fn none_measured_in(dir: &Path, m: &crate::session::Manifest) -> Result<bool, String> {
    let marks = TestMarks::read(dir)?;
    Ok(m.recorded.is_empty() && marks.is_some_and(|t| t.none_measured()))
}

/// Why a list of `stops` stops can't be the stops of `measured` stretches.
fn stops_count_error(stops: usize, measured: usize) -> String {
    format!("{FILE}: {stops} stops for {measured} measured")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written and read back the same; no file is none; a broken one says
    /// why.
    #[test]
    fn marks_written_read_back_the_same() {
        let dir = std::env::temp_dir().join(format!("tg-test-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(TestMarks::read(&dir), Ok(None));
        let m = TestMarks::new(
            Test::Positions,
            vec![
                Marked {
                    start_s: 0.0,
                    end_s: 4.0,
                    mark: Mark::BeforeTest,
                },
                Marked {
                    start_s: 4.0,
                    end_s: 14.0,
                    mark: Mark::Settling,
                },
                Marked {
                    start_s: 74.0,
                    end_s: 130.0,
                    mark: Mark::NotUsed,
                },
            ],
            vec![(14.0, 74.0)],
        );
        std::fs::write(dir.join(FILE), m.to_json()).unwrap();
        assert_eq!(TestMarks::read(&dir), Ok(Some(m)));
        std::fs::write(dir.join(FILE), "{").unwrap();
        assert!(TestMarks::read(&dir).unwrap_err().starts_with(FILE));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A stretch dragged to start or end elsewhere is told from what the
    /// test measured, at any position; one put back, its last bits off, or
    /// with its end left out, is not (#4273).
    #[test]
    fn a_stretch_moved_since_is_told() {
        let m = TestMarks::new(Test::Positions, vec![], vec![(20.0, 60.0), (80.0, 120.0)]);
        let moved = |spans: [(Option<f64>, Option<f64>); 2]| {
            let entry = |(start_s, end_s)| crate::session::RecordingEntry {
                start_s,
                end_s,
                ..Default::default()
            };
            m.moved_since(&Manifest {
                recordings: spans.map(entry).to_vec(),
                ..Default::default()
            })
        };
        let (a, b) = ((Some(20.0), Some(60.0)), (Some(80.0), Some(120.0)));
        assert!(!moved([a, b]));
        assert!(!moved([(Some(20.0 + 1e-9), Some(60.0)), b]));
        assert!(!moved([a, (Some(80.0), None)]));
        assert!(moved([(Some(20.1), Some(60.0)), b]));
        assert!(moved([(None, Some(60.0)), b]));
        assert!(moved([(Some(20.0), Some(60.1)), b]));
        assert!(moved([a, (Some(80.1), Some(120.0))]));
        assert!(moved([a, (Some(80.0), Some(119.9))]));
    }
}
