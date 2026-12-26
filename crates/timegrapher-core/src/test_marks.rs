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

/// Seconds of sound a take can hold past what its test had heard at Stop.
/// Under this it gives no reading of its own; more is sound heard since, as
/// Listen carries the same take on (Norm 262 on #4415).
const UNHEARD_AT_STOP_S: f64 = 1.0;

/// Whether `now` is another time than `was` ([`SAME_TIME_S`]).
fn moved(was: f64, now: f64) -> bool {
    (was - now).abs() > SAME_TIME_S
}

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
    /// an hour is gone from before some of the sound: that ends an entry too
    /// ([`Manifest::placed_to_s`]), and what the test measured while the
    /// sound was whole stands.
    pub fn moved_since(&self, m: &Manifest) -> bool {
        m.placed_to_s.is_none()
            && (self.measured.iter().zip(&m.recordings)).any(|(&(from, to), e)| {
                moved(from, e.start_s.unwrap_or(0.0)) || e.end_s.is_some_and(|end| moved(to, end))
            })
    }

    /// These marks where the take's positions lie now, `entries` the start
    /// and end of each as its session file lists them, so what is marked is
    /// never what the file reads (#4326). The marks between two measured
    /// stretches move together, by as much as the end of the stretch before
    /// them, and are cut where the next one now starts; those before the
    /// first and after the last stay. The last one's end can't be dragged,
    /// and an hour gone from the sound can end it sooner, so it stays too.
    /// All stay where the entries aren't one for each measured.
    pub fn placed(&self, entries: &[(f64, Option<f64>)]) -> Self {
        let mut out = self.clone();
        let was = &self.measured;
        if entries.len() != was.len() {
            return out;
        }
        let at = |was: f64, now: f64| if moved(was, now) { now } else { was };
        let last = was.len().saturating_sub(1);
        for (i, (m, &(from, to))) in out.measured.iter_mut().zip(entries).enumerate() {
            let to = to.filter(|_| i < last);
            *m = (at(m.0, from), to.map_or(m.1, |to| at(m.1, to)));
        }
        let now = &out.measured;
        for m in &mut out.marks {
            let next = was.partition_point(|w| w.1 <= m.start_s + SAME_TIME_S);
            let by = match next.checked_sub(1) {
                Some(before) => now[before].1 - was[before].1,
                None => 0.0,
            };
            let cut = now.get(next).map_or(f64::INFINITY, |n| n.0);
            m.start_s += by;
            m.end_s = (m.end_s + by).min(cut);
        }
        out.marks.retain(|m| m.start_s < m.end_s);
        out
    }

    /// What the test marked last, run to the end of the take's sound,
    /// `end_s`: the test ends with its sound, but the file can hold a last
    /// moment of it the test hadn't heard yet at Stop (#4406). A test that
    /// ended measuring marks nothing after it, so nothing is run on, nor
    /// over sound heard after the test ([`UNHEARD_AT_STOP_S`]).
    pub fn run_to(&mut self, end_s: f64) {
        let ends = self.marks.iter().map(|m| m.end_s);
        let last = ends.fold(f64::NEG_INFINITY, f64::max);
        let unheard = end_s - last;
        if unheard <= 0.0
            || unheard > UNHEARD_AT_STOP_S
            || self.measured.iter().any(|m| m.1 >= last)
        {
            return;
        }
        // A pause in a settling ends with it: both run on.
        for m in self.marks.iter_mut().filter(|m| m.end_s == last) {
            m.end_s = end_s;
        }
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

    /// A test's marks follow its stretches (#4326): a position tried twice
    /// moves whole, a settling the next stretch now starts in is cut there,
    /// and nothing moves by a rounding, at the sound's end or where a
    /// stretch is gone.
    #[test]
    fn marks_go_where_the_stretches_now_lie() {
        use Mark::{BeforeTest, NotUsed, Settling};
        let of = |marks: &[(f64, f64, Mark)], measured: &[(f64, f64)]| {
            let marks = marks.iter().map(|&(start_s, end_s, mark)| Marked {
                start_s,
                end_s,
                mark,
            });
            TestMarks::new(Test::Positions, marks.collect(), measured.to_vec())
        };
        let ran = of(
            &[
                (0.0, 5.0, BeforeTest),
                (5.0, 20.0, Settling),
                (60.0, 63.0, NotUsed),
                (63.0, 73.0, Settling),
                (73.0, 80.0, NotUsed),
                (80.0, 90.0, Settling),
                (120.0, 122.0, NotUsed),
                (122.0, 132.0, Settling),
                (160.0, 170.0, NotUsed),
            ],
            &[(20.0, 60.0), (90.0, 120.0), (132.0, 160.0)],
        );
        // As it ran, its last bits off, and its last end cut or left out.
        for end in [Some(160.0), Some(150.0), None] {
            let same = [
                (20.0, Some(60.0 + 1e-9)),
                (90.0 - 1e-9, Some(120.0)),
                (132.0, end),
            ];
            assert_eq!(ran.placed(&same), ran, "{end:?}");
        }
        // The hour with the last stretch gone, and the one before cut.
        assert_eq!(ran.placed(&[(20.0, Some(60.0)), (90.0, Some(100.0))]), ran);
        // The first change 6 s later; the second dragged into the first's
        // settling once, which ends at 94 for good, then to 125.
        let now = [(20.0, Some(66.0)), (94.0, Some(125.0)), (137.0, None)];
        let placed = of(
            &[
                (0.0, 5.0, BeforeTest),
                (5.0, 20.0, Settling),
                (66.0, 69.0, NotUsed),
                (69.0, 79.0, Settling),
                (79.0, 86.0, NotUsed),
                (86.0, 94.0, Settling),
                (125.0, 127.0, NotUsed),
                (127.0, 137.0, Settling),
                (160.0, 170.0, NotUsed),
            ],
            &[(20.0, 66.0), (94.0, 125.0), (137.0, 160.0)],
        );
        assert_eq!(ran.placed(&now), placed);
        // A mark whose start is a last bit before its stretch's end goes with
        // it, and one the next stretch now covers is gone.
        let bit = SAME_TIME_S / 2.0;
        let ran = of(
            &[(60.0 - bit, 70.0, NotUsed), (70.0, 80.0, Settling)],
            &[(20.0, 60.0), (80.0, 120.0)],
        );
        let placed = of(
            &[(60.0 - bit + 6.0, 74.0, NotUsed)],
            &[(20.0, 66.0), (74.0, 120.0)],
        );
        assert_eq!(ran.placed(&[(20.0, Some(66.0)), (74.0, None)]), placed);
    }

    /// Only what the test marked last runs on to the sound's end, a pause
    /// in it too; not past a position measured last, back to a shorter sound,
    /// or over a take carried on since (#4406).
    #[test]
    fn the_last_mark_runs_to_the_sounds_end() {
        use Mark::{NotUsed, Settling};
        let ran = |marks: &[(f64, f64, Mark)], end| {
            let marks = marks.iter().map(|&(start_s, end_s, mark)| Marked {
                start_s,
                end_s,
                mark,
            });
            let mut m = TestMarks::new(Test::Positions, marks.collect(), vec![(5.0, 25.0)]);
            m.run_to(end);
            m.marks.iter().map(|m| m.end_s).collect::<Vec<_>>()
        };
        let first = (0.0, 5.0, Settling);
        let stopped = [first, (30.0, 33.0, Settling), (32.0, 33.0, NotUsed)];
        assert_eq!(ran(&stopped, 33.067), [5.0, 33.067, 33.067]);
        assert_eq!(ran(&stopped, 33.9), [5.0, 33.9, 33.9]);
        for end in [32.5, 34.1, 93.0] {
            assert_eq!(ran(&stopped, end), [5.0, 33.0, 33.0], "{end}");
        }
        assert_eq!(ran(&[first], 25.067), [5.0]);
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
