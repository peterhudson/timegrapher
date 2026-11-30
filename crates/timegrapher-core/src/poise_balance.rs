//! The watch's balance, as the Dynamic Poise pane draws it and a trial
//! correction is made on it (#2672): its kind and its screws' places,
//! kept with the watch, and the trial a watchmaker records on a test's
//! take. Every place here is as seen from the back, where the watchmaker
//! works, clockwise from 12H seen from there, unless it says otherwise;
//! [`crate::poise_correction::back_view_deg`] turns a heavy spot's name
//! into such a place, and [`crate::poise_correction::from_back_view_deg`]
//! turns one back.

use crate::library::Library;
use crate::poise_correction::{self, from_back_view_deg, Level, ScrewSplit};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

/// How many screws a screwed balance can be given (Hugh's spec on #2672).
pub const SCREW_COUNTS: RangeInclusive<usize> = 2..=24;

/// The screws a balance is given when its kind is first set to one with
/// screws, evenly spaced from 12H, until the user sets the count.
pub const FIRST_SCREW_COUNT: usize = 16;

/// The kinds of balance a watchmaker corrects differently (the reporter
/// on #2672): material comes off a plain rim; a screw is turned in or out,
/// or a washer put under it or taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    PlainRim,
    Screws,
    ScrewsWithWashers,
}

impl Kind {
    /// Every kind, in the order offered.
    pub const ALL: [Kind; 3] = [Kind::PlainRim, Kind::Screws, Kind::ScrewsWithWashers];

    /// The kind in words, Title Case.
    pub fn words(self) -> &'static str {
        match self {
            Kind::PlainRim => "Plain Rim",
            Kind::Screws => "Screws",
            Kind::ScrewsWithWashers => "Screws with Washers",
        }
    }

    pub fn has_screws(self) -> bool {
        self != Kind::PlainRim
    }

    /// What a trial on this kind can be, in the order offered.
    pub fn acts(self) -> &'static [Act] {
        match self {
            Kind::PlainRim => &[Act::Removed],
            Kind::Screws => &[Act::TurnedIn, Act::TurnedOut],
            Kind::ScrewsWithWashers => &[Act::WasherAdded, Act::WasherRemoved],
        }
    }
}

/// A watch's balance (`[balance]` in `watch.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub kind: Kind,
    /// Each screw's place, degrees 0 to 360, as stored: a screw keeps its
    /// index as it is dragged, and [`Balance::numbers`] gives the numbers
    /// shown. Empty for a plain rim.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screws_back_deg: Vec<f64>,
}

/// `n` screws evenly spaced, the first at 12H.
pub fn even_screws(n: usize) -> Vec<f64> {
    (0..n).map(|i| 360.0 * i as f64 / n as f64).collect()
}

/// How far `deg` is from 12H either way round, degrees 0 to 180.
fn from_twelve(deg: f64) -> f64 {
    let d = deg.rem_euclid(360.0);
    d.min(360.0 - d)
}

impl Balance {
    /// A balance of `kind`, its screws (if it has them) evenly spaced.
    pub fn new(kind: Kind) -> Balance {
        let mut b = Balance {
            kind,
            screws_back_deg: Vec::new(),
        };
        b.set_kind(kind);
        b
    }

    /// Change the kind: a plain rim loses its screws; a kind with screws
    /// keeps those it has, or is given [`FIRST_SCREW_COUNT`] evenly spaced.
    pub fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        if !kind.has_screws() {
            self.screws_back_deg.clear();
        } else if self.screws_back_deg.is_empty() {
            self.screws_back_deg = even_screws(FIRST_SCREW_COUNT);
        }
    }

    /// Set the number of screws: they go back to evenly spaced. Refused
    /// outside [`SCREW_COUNTS`] or on a plain rim.
    pub fn set_count(&mut self, n: usize) -> Result<(), String> {
        if !self.kind.has_screws() {
            return Err("a plain rim has no screws".into());
        }
        if !SCREW_COUNTS.contains(&n) {
            return Err(format!(
                "a balance has {} to {} screws",
                SCREW_COUNTS.start(),
                SCREW_COUNTS.end()
            ));
        }
        self.screws_back_deg = even_screws(n);
        Ok(())
    }

    /// Put screw `i` (as stored) at `back_deg`.
    pub fn move_screw(&mut self, i: usize, back_deg: f64) {
        if let Some(s) = self.screws_back_deg.get_mut(i) {
            if back_deg.is_finite() {
                *s = back_deg.rem_euclid(360.0);
            }
        }
    }

    /// Whether the balance can be drawn and used as kept: a plain rim with
    /// no screws, or a count in [`SCREW_COUNTS`] of finite places. A
    /// `watch.toml` edited by hand can hold anything else, and is then
    /// read as if no balance were given ([`crate::library::Watch::balance`]).
    pub fn usable(&self) -> bool {
        match self.kind {
            Kind::PlainRim => self.screws_back_deg.is_empty(),
            _ => {
                SCREW_COUNTS.contains(&self.screws_back_deg.len())
                    && self.screws_back_deg.iter().all(|d| d.is_finite())
            }
        }
    }

    /// Each stored screw's number, 1 to N: clockwise seen from the back,
    /// from the screw nearest 12H (of two as near, the one clockwise of
    /// 12H).
    pub fn numbers(&self) -> Vec<usize> {
        let s = &self.screws_back_deg;
        let Some(first) = (0..s.len()).min_by(|&a, &b| {
            from_twelve(s[a])
                .total_cmp(&from_twelve(s[b]))
                .then(s[a].rem_euclid(360.0).total_cmp(&s[b].rem_euclid(360.0)))
        }) else {
            return Vec::new();
        };
        let round = |i: usize| (s[i] - s[first]).rem_euclid(360.0);
        let mut order: Vec<usize> = (0..s.len()).collect();
        order.sort_by(|&a, &b| round(a).total_cmp(&round(b)).then(a.cmp(&b)));
        let mut numbers = vec![0; s.len()];
        for (n, i) in order.into_iter().enumerate() {
            numbers[i] = n + 1;
        }
        numbers
    }

    /// The screws' places as a heavy spot's place is named (degrees from
    /// 12H seen from the dial, the hour at the top when it hangs lowest),
    /// as the correction takes them.
    pub fn screws_named(&self) -> Vec<f64> {
        self.screws_back_deg
            .iter()
            .map(|&d| from_back_view_deg(d))
            .collect()
    }

    /// The stored screws a split puts weight on, each with its level: the
    /// one or two to work on. One with nothing to do (no level) is left
    /// out.
    pub fn split_screws(&self, split: &ScrewSplit) -> Vec<(usize, Level)> {
        let named = self.screws_named();
        let mut out = Vec::new();
        for (deg, level) in [
            (split.first_deg, split.first_level),
            (split.second_deg, split.second_level),
        ] {
            let Some(level) = level else { continue };
            let deg = deg.rem_euclid(360.0);
            out.extend(
                (0..named.len())
                    .filter(|&i| named[i].rem_euclid(360.0) == deg)
                    .map(|i| (i, level)),
            );
        }
        out
    }

    /// The screw or screws nearest a heavy spot named `bearing_deg`: those
    /// the heavy spot falls between, by [`poise_correction::screw_split`],
    /// that would carry a share of it. Empty on a plain rim.
    pub fn heavy_screws(&self, bearing_deg: f64) -> Vec<usize> {
        if !self.kind.has_screws() {
            return Vec::new();
        }
        poise_correction::screw_split(1.0, bearing_deg, &self.screws_named())
            .map(|w| self.split_screws(&w).into_iter().map(|(i, _)| i).collect())
            .unwrap_or_default()
    }

    /// The stored screw nearest `back_deg`, where it is within `reach_deg`:
    /// where a click on the drawing snaps to.
    pub fn screw_near(&self, back_deg: f64, reach_deg: f64) -> Option<usize> {
        let gap = |d: f64| from_twelve(d - back_deg);
        (0..self.screws_back_deg.len())
            .filter(|&i| gap(self.screws_back_deg[i]) <= reach_deg)
            .min_by(|&a, &b| gap(self.screws_back_deg[a]).total_cmp(&gap(self.screws_back_deg[b])))
    }
}

/// What a trial correction did at its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Removed,
    TurnedIn,
    TurnedOut,
    WasherAdded,
    WasherRemoved,
}

impl Act {
    /// The act in words, Title Case.
    pub fn words(self) -> &'static str {
        match self {
            Act::Removed => "Removed",
            Act::TurnedIn => "Turned In",
            Act::TurnedOut => "Turned Out",
            Act::WasherAdded => "Washer Added",
            Act::WasherRemoved => "Washer Removed",
        }
    }

    /// Whether it added weight at its place: a screw turned out, or a
    /// washer put under it.
    pub fn adds(self) -> bool {
        matches!(self, Act::TurnedOut | Act::WasherAdded)
    }
}

/// The file a trial correction is kept in, beside the sound of the test
/// it was recorded after.
pub const TRIAL_FILE: &str = "poise-trial.json";
/// [`TRIAL_FILE`]'s format.
pub const TRIAL_FORMAT: &str = "timegrapher.poise-trial/1";

/// A trial correction as kept with a test's take: where, what, and the
/// balance as it was then, so a later change to the watch's screws
/// doesn't change what the trial was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeptTrial {
    pub format: String,
    /// Its place as a heavy spot's place is named
    /// ([`poise_correction::Trial::place_deg`]).
    pub place_deg: f64,
    pub act: Act,
    pub balance: Balance,
}

impl KeptTrial {
    /// A trial of `act` at `back_deg` (a place on the drawing) on
    /// `balance`. Refused where the act is not one the balance's kind
    /// offers.
    pub fn new(back_deg: f64, act: Act, balance: &Balance) -> Result<KeptTrial, String> {
        if !balance.kind.acts().contains(&act) {
            return Err(format!(
                "\"{}\" is not a trial on a balance of {}",
                act.words(),
                balance.kind.words()
            ));
        }
        if !back_deg.is_finite() || !balance.usable() {
            return Err("the trial needs a place on a balance that can be drawn".into());
        }
        Ok(KeptTrial {
            format: TRIAL_FORMAT.into(),
            place_deg: from_back_view_deg(back_deg),
            act,
            balance: balance.clone(),
        })
    }

    /// The trial as [`poise_correction::correct`] takes it.
    pub fn trial(&self) -> poise_correction::Trial {
        poise_correction::Trial {
            place_deg: self.place_deg,
            balance: match self.balance.kind {
                Kind::PlainRim => poise_correction::Balance::Rim,
                _ => poise_correction::Balance::Screws {
                    places_deg: self.balance.screws_named(),
                    adds: self.act.adds(),
                },
            },
        }
    }

    /// Keep it with the take in `take_dir`, in place of any trial kept
    /// there before; through [`Library::keep_trial`], which checks the
    /// take may be written first.
    pub(crate) fn write(&self, take_dir: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        crate::library::write_atomic(&take_dir.join(TRIAL_FILE), (text + "\n").as_bytes())
    }

    /// The trial kept with the take in `take_dir`: none where there is no
    /// [`TRIAL_FILE`], an error where it can't be read or is not one this
    /// build reads.
    pub fn read(take_dir: &Path) -> Result<Option<KeptTrial>, String> {
        let p = take_dir.join(TRIAL_FILE);
        let text = match std::fs::read_to_string(&p) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{}: {e}", p.display())),
        };
        let t: KeptTrial =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        if t.format != TRIAL_FORMAT {
            return Err(format!(
                "{}: format {} is not read here",
                p.display(),
                t.format
            ));
        }
        if !t.place_deg.is_finite()
            || !t.balance.usable()
            || !t.balance.kind.acts().contains(&t.act)
        {
            return Err(format!("{}: not a trial this build can use", p.display()));
        }
        Ok(Some(t))
    }
}

impl Library {
    /// Keep `trial` with `take`, a take of one of these watches (not
    /// Unsorted's), where the Watches folder may be written: not in a
    /// second copy of the app, nor while it moves, nor into a take being
    /// recorded (Felix 121 on #2690).
    pub fn keep_trial(&self, take: &Path, trial: &KeptTrial) -> Result<(), String> {
        self.take_in_library(take)?;
        if self.is_unsorted(take) {
            return Err("a trial is kept with a take of a watch, not Unsorted".into());
        }
        trial.write(take)
    }
}

/// A test a trial correction is judged from: a Dynamic Poise take kept
/// in the watch, or the test on show (the take opened, or the test on the
/// Bench not kept yet), whose readings the pane already has.
#[derive(Debug, Clone, PartialEq)]
pub enum Tested {
    Kept(PathBuf),
    OnShow,
}

/// The tests a trial correction is judged from: the test the trial was
/// recorded after, the first Dynamic Poise test after it, and the test on
/// show where it is later still.
#[derive(Debug, Clone, PartialEq)]
pub struct TrialTests {
    pub before: PathBuf,
    pub after: Tested,
    pub later: Option<Tested>,
    pub trial: KeptTrial,
}

/// The trial the test on show is set against, among `entry`'s takes
/// ([`trial_tests_in`]).
pub fn trial_tests(
    entry: &crate::library::WatchEntry,
    on_show: Option<&Path>,
) -> Result<Option<TrialTests>, String> {
    let takes: Vec<PathBuf> = entry.takes.iter().map(|t| entry.take_dir(t)).collect();
    trial_tests_in(&takes, on_show)
}

/// The trial the test on show is set against: the newest trial kept with
/// a Dynamic Poise take among `takes` (take folders, newest first) older
/// than it. `on_show` is the take shown, or None for a test on the Bench
/// not kept yet, newer than every take. None where the take shown is not
/// one of the Dynamic Poise takes, or no older one has a trial. Where the
/// newest trial can't be read, an error naming its take: that correction
/// was made, so no older trial stands in for it (Felix 121 on #2690).
pub fn trial_tests_in(
    takes: &[PathBuf],
    on_show: Option<&Path>,
) -> Result<Option<TrialTests>, String> {
    let poise: Vec<&PathBuf> = takes
        .iter()
        .filter(|d| crate::library::is_poise_test(d))
        .collect();
    // The first take older than the test on show.
    let older = match on_show {
        Some(dir) => match poise.iter().position(|d| d.as_path() == dir) {
            Some(i) => i + 1,
            None => return Ok(None),
        },
        None => 0,
    };
    let Some(b) = (older..poise.len()).find(|&i| poise[i].join(TRIAL_FILE).exists()) else {
        return Ok(None);
    };
    let name = poise[b]
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let trial = match KeptTrial::read(poise[b]) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(None),
        Err(e) => return Err(format!("The trial kept with {name} can't be read: {e}")),
    };
    let (after, later) = if b == older {
        (Tested::OnShow, None)
    } else {
        (Tested::Kept(poise[b - 1].clone()), Some(Tested::OnShow))
    };
    Ok(Some(TrialTests {
        before: poise[b].clone(),
        after,
        later,
        trial,
    }))
}

#[cfg(test)]
#[path = "poise_balance_tests.rs"]
mod tests;
