//! A guided test's own marks on its take: where it settled, the time it
//! didn't use (turns, a position given up, a pause) and what it measured,
//! in the sound's own seconds, kept in a file of their own beside the
//! session file so a take opened again shows them as the test did
//! (#1957). A file of its own, not a key in `session.toml`, so every
//! release that reads session files still opens the take; a take with
//! none reads as it always has.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// The file's name, beside `session.toml`.
pub const FILE: &str = "test-marks.json";
/// What the file says it is.
pub const FORMAT: &str = "timegrapher.test-marks/1";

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
    /// test measured a dial stop or typed angles. Left out, as every take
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
    #[cfg_attr(not(test), allow(dead_code))] // My List saves and reads them (#3062 A1)
    pub(crate) fn with_stops(mut self, stops: Vec<crate::stop::Stop>) -> Result<Self, String> {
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
    #[cfg_attr(not(test), allow(dead_code))] // My List saves and reads them (#3062 A1)
    pub(crate) fn stops(&self) -> Option<&[crate::stop::Stop]> {
        (!self.stops.is_empty()).then_some(self.stops.as_slice())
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
}
