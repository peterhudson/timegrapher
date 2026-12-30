//! The trial correction of a Dynamic Poise take kept in a Watches folder
//! (#2672): how much more to correct the heavy spot after a trial, as the
//! app's Balance view gives it. The trial and the tests it rests on are
//! found by core alone ([`poise_balance::trial_tests`]), and the answer is
//! core's ([`poise_correction::correct`]); here the tests are only read.

use super::{open_take, read_entries, Ctx, Options, Say};
use crate::library::{self, Library, WatchEntry};
use crate::poise_balance::{self, Tested, TrialTests};
use crate::poise_compare::State;
use crate::poise_correction::{self, Correction, Test};
use crate::session::Reading;
use std::path::Path;

/// `poise_trial` in the session's JSON: the trial correction where the
/// take is a Dynamic Poise test after a kept trial, or why it can't be
/// given.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(untagged)]
pub enum PoiseTrial {
    Found {
        /// The take the trial was recorded after, by its folder's name.
        before: String,
        /// The first Dynamic Poise take after the trial, by its folder's
        /// name; null where it is this session's take.
        after: Option<String>,
        /// A later take after more of the same correction: always this
        /// session's take, null; left out where there is none.
        #[serde(skip_serializing_if = "Option::is_none")]
        later: Option<Option<String>>,
        correction: Box<Correction>,
    },
    /// The newest trial, or a test it rests on, can't be read: no older
    /// trial stands in for it (Felix 121 on #2690).
    Unread { error: String },
}

impl PoiseTrial {
    /// What the text and the HTML report say: core's words, with the
    /// correction's hours named as `names` names them (core
    /// `PositionNames::poise_text`, #2940), or why none. An error is
    /// given as it is: the folder or path it names keeps its real name,
    /// "Poise 6H" never read as "Poise 12 Down" (Max 125 on #2972).
    pub fn text_in(&self, names: crate::position_names::PositionNames) -> String {
        match self {
            PoiseTrial::Found { correction, .. } => names.poise_text(&correction.text),
            PoiseTrial::Unread { error } => error.clone(),
        }
    }
}

/// The trial correction for the take in `folder`, read as `readings`:
/// none where it is not a Dynamic Poise take of a watch in a Watches
/// folder, or no older Dynamic Poise take of that watch keeps a trial.
/// No two-amplitude comparison is passed, as in the app: a test it rests
/// on is at one state of wind, or there is no answer.
pub(super) fn of_take(
    folder: &Path,
    readings: &[Reading],
    o: &Options,
    say: Say,
) -> Option<PoiseTrial> {
    if !library::is_poise_test(folder) {
        return None;
    }
    let folder = std::path::absolute(folder).ok()?;
    // A take sits in <Watches>/<watch>/takes/<take>.
    let root = folder.parent()?.parent()?.parent()?;
    if !Library::is_library(root) {
        return None;
    }
    let lib = match Library::read(root) {
        Ok(l) => l,
        Err(e) => {
            return Some(PoiseTrial::Unread {
                error: poise_balance::watches_unread(&e),
            })
        }
    };
    let entry = lib.watch_of(&folder)?;
    let tests = match poise_balance::trial_tests(entry, Some(&folder)) {
        Ok(t) => t?,
        Err(error) => return Some(PoiseTrial::Unread { error }),
    };
    Some(
        answer(entry, &folder, &tests, readings, o, say)
            .unwrap_or_else(|error| PoiseTrial::Unread { error }),
    )
}

/// Core's answer over the tests `tests` names, the kept ones read here
/// and this take's from `readings`; or why there is none, in core's
/// words.
fn answer(
    entry: &WatchEntry,
    folder: &Path,
    tests: &TrialTests,
    readings: &[Reading],
    o: &Options,
    say: Say,
) -> Result<PoiseTrial, String> {
    let state_of = |t: &Tested, test: Test| -> Result<State, String> {
        match t {
            Tested::Kept(dir) => {
                let kept =
                    kept_readings(dir, o, say).map_err(|e| poise_balance::tests_unread(&e))?;
                one_test(&kept, entry, dir, test)
            }
            Tested::OnShow => one_test(readings, entry, folder, test),
        }
    };
    let before = state_of(&Tested::Kept(tests.before.clone()), Test::Before)?;
    let after = state_of(&tests.after, Test::After)?;
    let later = tests
        .later
        .as_ref()
        .map(|t| state_of(t, Test::Later))
        .transpose()?;
    let correction = poise_correction::correct(
        &before,
        &after,
        later.as_ref(),
        &tests.trial.trial(),
        None,
        None,
    );
    Ok(PoiseTrial::Found {
        before: name_of(&tests.before),
        after: kept_name(&tests.after),
        later: tests.later.as_ref().map(kept_name),
        correction: Box::new(correction),
    })
}

/// A test as core takes it, the take in `dir` read as `readings`; core's
/// words why not where its upright positions span more than one state of
/// wind ([`poise_balance::winds_mixed`]).
fn one_test(
    readings: &[Reading],
    entry: &WatchEntry,
    dir: &Path,
    test: Test,
) -> Result<State, String> {
    match poise_balance::winds_mixed(readings, test) {
        Some(why) => Err(why),
        None => Ok(State::of(readings, wind_h(entry, dir))),
    }
}

/// A test's take by its folder's name; None for this session's take.
fn kept_name(t: &Tested) -> Option<String> {
    match t {
        Tested::Kept(dir) => Some(name_of(dir)),
        Tested::OnShow => None,
    }
}

fn name_of(dir: &Path) -> String {
    dir.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The hours since full wind the watch's library keeps for the take in
/// `dir`, as the app's Balance view takes them.
fn wind_h(entry: &WatchEntry, dir: &Path) -> Option<f64> {
    entry
        .takes
        .iter()
        .find(|k| entry.take_dir(k) == dir)
        .and_then(|k| k.wind_h)
}

/// The readings of the kept take in `dir`, read as `session` reads its
/// own take with the same options ([`open_take`], [`read_entries`]):
/// entries with nothing to read are left out, as from a session's
/// readings.
fn kept_readings(dir: &Path, o: &Options, say: Say) -> Result<Vec<Reading>, String> {
    let (m, base, selection) = open_take(std::slice::from_ref(&dir.to_path_buf()), o, say)?;
    let ctx = Ctx::of(&m, &selection, &base, o, say, true);
    Ok(read_entries(&m, &ctx, |_| {})?.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poise::{amplitude_factor, Point};
    use crate::position_names::PositionNames::{Crown, HourDown};

    /// A test of 8 stops whose heavy spot of size `u` is at `deg`.
    fn state(u: f64, deg: f64) -> State {
        let points = (0..8)
            .map(|i| {
                let a = 45.0 * i as f64;
                Point {
                    angle_deg: a,
                    rate_s_per_day: 5.0
                        + amplitude_factor(270.0) * u * (a - deg).to_radians().cos(),
                    rate_se: Some(0.3),
                    amplitude_deg: Some(270.0),
                    amplitude_se: Some(1.0),
                }
            })
            .collect();
        State {
            wind_h: None,
            marked: None,
            points,
        }
    }

    /// The correction's words follow the names chosen; an error that
    /// can't read a trial is given as it is, so a folder named "Poise 6H"
    /// keeps its name in Hour Down (Max 125 on #2972).
    #[test]
    fn only_the_corrections_words_are_renamed() {
        let error = "The trial kept with 2026-12-01 09.00 Poise 6H can't be read: bad".to_string();
        let unread = PoiseTrial::Unread {
            error: error.clone(),
        };
        assert_eq!(unread.text_in(HourDown), error);
        assert_eq!(unread.text_in(Crown), error);
        let trial = poise_correction::Trial {
            place_deg: 0.0,
            balance: poise_correction::Balance::Rim,
        };
        let c = poise_correction::correct(
            &state(20.0, 0.0),
            &state(12.0, 0.0),
            None,
            &trial,
            None,
            None,
        );
        let found = PoiseTrial::Found {
            before: "a".into(),
            after: None,
            later: None,
            correction: Box::new(c.clone()),
        };
        assert_eq!(found.text_in(Crown), c.text);
        assert_eq!(found.text_in(HourDown), HourDown.poise_text(&c.text));
        assert!(
            c.text.contains("at the top"),
            "the case names an hour: {}",
            c.text
        );
        assert_ne!(found.text_in(HourDown), c.text);
    }
}
