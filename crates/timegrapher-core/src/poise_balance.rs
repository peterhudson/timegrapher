//! The watch's balance, as the Dynamic Poise pane draws it and a trial
//! correction is made on it (#2672): its kind and its screws' places,
//! kept with the watch, and the trial a watchmaker records on a test's
//! take. Every place here is as seen from the back, where the watchmaker
//! works, clockwise from 12H seen from there, unless it says otherwise;
//! [`crate::poise_correction::back_view_deg`] turns a heavy spot's name
//! into such a place, and [`crate::poise_correction::from_back_view_deg`]
//! turns one back.

use crate::library::Library;
use crate::poise_correction::{self, back_view_deg, from_back_view_deg, Level, ScrewSplit};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

/// How many screws a screwed balance can be given (Hugh's spec on #2672).
pub const SCREW_COUNTS: RangeInclusive<usize> = 2..=24;

/// The screws a balance is given when its kind is first set to one with
/// screws, evenly spaced from 12H, until the user sets the count.
pub const FIRST_SCREW_COUNT: usize = 16;

/// The nuts a balance of [`Kind::Nuts`] is first given: two pairs
/// (minus4plus6.com, "Regulating a Rolex"; Monochrome Watches, "The Rolex
/// regulator", 2019; Norm 92 on #2704, fact 4).
pub const FIRST_NUT_COUNT: usize = 4;

/// The weights a balance of [`Kind::TurningWeights`] is first given: 4, 6
/// or 8, most often 8 (Wikipedia, "Gyromax"; relojes-especiales.com,
/// "Volante Gyromax", 2012; Norm 92 on #2704, fact 4).
pub const FIRST_WEIGHT_COUNT: usize = 8;

/// The kinds of balance a watchmaker corrects differently (the reporter
/// on #2672): material comes off a plain rim; a screw is turned in or out,
/// or a washer put under it or taken away; a nut is moved in or out along
/// its radius (Rolex Microstella); an off-centre weight is turned on its
/// post (Patek Philippe Gyromax). The last two are Norm 92's ruling on
/// #2704 (R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    PlainRim,
    Screws,
    ScrewsWithWashers,
    Nuts,
    TurningWeights,
}

impl Kind {
    /// Every kind, in the order offered.
    pub const ALL: [Kind; 5] = [
        Kind::PlainRim,
        Kind::Screws,
        Kind::ScrewsWithWashers,
        Kind::Nuts,
        Kind::TurningWeights,
    ];

    /// The kind in words, Title Case.
    pub fn words(self) -> &'static str {
        match self {
            Kind::PlainRim => "Plain Rim",
            Kind::Screws => "Screws",
            Kind::ScrewsWithWashers => "Screws with Washers",
            Kind::Nuts => "Nuts",
            Kind::TurningWeights => "Turning Weights",
        }
    }

    /// What the kind is, for a hover.
    pub fn hint(self) -> &'static str {
        match self {
            Kind::PlainRim => "Plain Rim: no screws; a trial takes material off the rim",
            Kind::Screws => "Screws: a trial turns one screw in or out",
            Kind::ScrewsWithWashers => {
                "Screws with Washers: a trial puts a washer under one screw or takes one away"
            }
            Kind::Nuts => {
                "Nuts: a trial moves one nut in or out along its radius, as on a Microstella \
                 balance"
            }
            Kind::TurningWeights => {
                "Turning Weights: a trial turns one off-centre weight a half turn on its post, \
                 as on a Gyromax balance"
            }
        }
    }

    /// Whether the kind has parts on the rim a trial is made at: screws,
    /// nuts or weights. Each one's place is kept in
    /// [`Balance::screws_back_deg`].
    pub fn has_screws(self) -> bool {
        self != Kind::PlainRim
    }

    /// What one of its parts is called, and more than one, lower case:
    /// "screw", "nut" or "weight". Empty on a plain rim.
    pub fn part(self) -> (&'static str, &'static str) {
        match self {
            Kind::PlainRim => ("", ""),
            Kind::Screws | Kind::ScrewsWithWashers => poise_correction::SCREWS,
            Kind::Nuts => poise_correction::NUTS,
            Kind::TurningWeights => poise_correction::WEIGHTS,
        }
    }

    /// The name of how many parts it has, Title Case: "Screw Count",
    /// "Nut Count" or "Weight Count".
    pub fn count_words(self) -> &'static str {
        match self {
            Kind::PlainRim => "",
            Kind::Screws | Kind::ScrewsWithWashers => "Screw Count",
            Kind::Nuts => "Nut Count",
            Kind::TurningWeights => "Weight Count",
        }
    }

    /// How many parts a balance of this kind is first given.
    pub fn first_count(self) -> usize {
        match self {
            Kind::PlainRim => 0,
            Kind::Screws | Kind::ScrewsWithWashers => FIRST_SCREW_COUNT,
            Kind::Nuts => FIRST_NUT_COUNT,
            Kind::TurningWeights => FIRST_WEIGHT_COUNT,
        }
    }

    /// Whether some of its screws can be marked timing (meantime) screws,
    /// which a correction never uses (#2704 item 3). Only screwed
    /// balances: on nuts and turning weights every weight both times and
    /// poises (Norm 92 on #2704, R8).
    pub fn has_timing_screws(self) -> bool {
        matches!(self, Kind::Screws | Kind::ScrewsWithWashers)
    }

    /// What a trial on this kind can be, in the order offered.
    pub fn acts(self) -> &'static [Act] {
        match self {
            Kind::PlainRim => &[Act::Removed],
            Kind::Screws => &[Act::TurnedIn, Act::TurnedOut],
            Kind::ScrewsWithWashers => &[Act::WasherAdded, Act::WasherRemoved],
            Kind::Nuts => &[Act::MovedIn, Act::MovedOut],
            Kind::TurningWeights => &[Act::SlotTurnedOut, Act::SlotTurnedIn],
        }
    }
}

/// A watch's balance (`[balance]` in `watch.toml`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    pub kind: Kind,
    /// Each screw's place, degrees 0 to 360, as stored: a screw keeps its
    /// index as it is dragged, and [`Balance::numbers`] gives the numbers
    /// shown. Empty for a plain rim. On nuts and turning weights, each
    /// nut's or weight's place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screws_back_deg: Vec<f64>,
    /// The timing (meantime) screws, by their index in
    /// `screws_back_deg`, in order: a correction never uses them (#2704
    /// item 3). Only on a kind that [`Kind::has_timing_screws`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timing_screws: Vec<usize>,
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
        Balance {
            kind,
            screws_back_deg: even_screws(kind.first_count()),
            timing_screws: Vec::new(),
        }
    }

    /// Change the kind: a plain rim loses its screws; a kind with the
    /// same parts (screws, with or without washers) keeps those it has;
    /// any other is given its [`Kind::first_count`] evenly spaced. Timing
    /// screws are kept only where the new kind has them.
    pub fn set_kind(&mut self, kind: Kind) {
        let same_parts = self.kind.part() == kind.part();
        self.kind = kind;
        if !same_parts {
            self.screws_back_deg = even_screws(kind.first_count());
        }
        if !kind.has_timing_screws() {
            self.timing_screws.clear();
        }
    }

    /// Set the number of screws: they go back to evenly spaced, none a
    /// timing screw. Refused outside [`SCREW_COUNTS`] or on a plain rim.
    pub fn set_count(&mut self, n: usize) -> Result<(), String> {
        if !self.kind.has_screws() {
            return Err("a plain rim has no screws".into());
        }
        if !SCREW_COUNTS.contains(&n) {
            return Err(format!(
                "a balance has {} to {} {}",
                SCREW_COUNTS.start(),
                SCREW_COUNTS.end(),
                self.kind.part().1
            ));
        }
        self.screws_back_deg = even_screws(n);
        self.timing_screws.clear();
        Ok(())
    }

    /// Whether screw `i` (as stored) is a timing screw.
    pub fn is_timing(&self, i: usize) -> bool {
        self.timing_screws.contains(&i)
    }

    /// Mark screw `i` (as stored) a timing screw, or a poising screw again.
    /// Refused on a kind without timing screws, for a screw it hasn't, or
    /// where fewer than two poising screws would be left to correct on.
    pub fn set_timing(&mut self, i: usize, timing: bool) -> Result<(), String> {
        if !self.kind.has_timing_screws() {
            return Err(format!(
                "a balance of {} has no timing screws",
                self.kind.words()
            ));
        }
        if i >= self.screws_back_deg.len() {
            return Err("there is no such screw".into());
        }
        if !timing {
            self.timing_screws.retain(|&t| t != i);
            return Ok(());
        }
        if self.is_timing(i) {
            return Ok(());
        }
        if self.poising().len() <= 2 {
            return Err("two screws must be left to correct the poise on".into());
        }
        self.timing_screws.push(i);
        self.timing_screws.sort_unstable();
        Ok(())
    }

    /// The timing screw a place at `back_deg` is nearer than every
    /// poising screw, where there is one: a trial is never made there
    /// (Hugh 79 on #2722).
    pub fn timing_at(&self, back_deg: f64) -> Option<usize> {
        if self.timing_screws.is_empty() {
            return None;
        }
        self.screw_near(back_deg, 180.0)
            .filter(|&i| self.is_timing(i))
    }

    /// The stored screws a correction may use, in stored order: every
    /// screw but the timing screws.
    pub fn poising(&self) -> Vec<usize> {
        (0..self.screws_back_deg.len())
            .filter(|&i| !self.is_timing(i))
            .collect()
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
        let n = self.screws_back_deg.len();
        let t = &self.timing_screws;
        let timing_ok = t.is_empty()
            || (self.kind.has_timing_screws()
                && t.windows(2).all(|w| w[0] < w[1])
                && t.iter().all(|&i| i < n)
                && n - t.len() >= 2);
        timing_ok
            && match self.kind {
                Kind::PlainRim => n == 0,
                _ => {
                    SCREW_COUNTS.contains(&n) && self.screws_back_deg.iter().all(|d| d.is_finite())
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
    /// 12H seen from the dial, the hour at the top when it hangs lowest).
    pub fn screws_named(&self) -> Vec<f64> {
        self.screws_back_deg
            .iter()
            .map(|&d| from_back_view_deg(d))
            .collect()
    }

    /// The poising screws' places, named as [`Balance::screws_named`]
    /// names them, as the correction takes them: never a timing screw.
    pub fn poising_named(&self) -> Vec<f64> {
        let named = self.screws_named();
        self.poising().into_iter().map(|i| named[i]).collect()
    }

    /// The stored screws a split puts weight on, each with its level: the
    /// one or two to work on, never a timing screw. One with nothing to
    /// do (no level) is left out.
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
                self.poising()
                    .into_iter()
                    .filter(|&i| named[i].rem_euclid(360.0) == deg)
                    .map(|i| (i, level)),
            );
        }
        out
    }

    /// The poising screw or screws nearest a heavy spot named
    /// `bearing_deg`: those the heavy spot falls between, by
    /// [`poise_correction::screw_split`], that would carry a share of it.
    /// Empty on a plain rim.
    pub fn heavy_screws(&self, bearing_deg: f64) -> Vec<usize> {
        if !self.kind.has_screws() {
            return Vec::new();
        }
        poise_correction::screw_split(1.0, bearing_deg, &self.poising_named())
            .map(|w| self.split_screws(&w).into_iter().map(|(i, _)| i).collect())
            .unwrap_or_default()
    }

    /// The stored screw nearest `back_deg`, where it is within `reach_deg`:
    /// where a click on the drawing snaps to.
    pub fn screw_near(&self, back_deg: f64, reach_deg: f64) -> Option<usize> {
        self.near(back_deg, reach_deg, 0..self.screws_back_deg.len())
    }

    /// The poising screw nearest `back_deg`, within `reach_deg`: where a
    /// trial's place snaps to, never a timing screw.
    pub fn poising_near(&self, back_deg: f64, reach_deg: f64) -> Option<usize> {
        self.near(back_deg, reach_deg, self.poising())
    }

    fn near(
        &self,
        back_deg: f64,
        reach_deg: f64,
        among: impl IntoIterator<Item = usize>,
    ) -> Option<usize> {
        let gap = |i: usize| from_twelve(self.screws_back_deg[i] - back_deg);
        among
            .into_iter()
            .filter(|&i| gap(i) <= reach_deg)
            .min_by(|&a, &b| gap(a).total_cmp(&gap(b)))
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
    /// A nut moved in towards the staff (Norm 92 on #2704, R2).
    MovedIn,
    MovedOut,
    /// A weight turned a half turn on its post so its slot faces out and
    /// its mass in (R5). A part turn is never a trial.
    SlotTurnedOut,
    SlotTurnedIn,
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
            Act::MovedIn => "Moved In",
            Act::MovedOut => "Moved Out",
            Act::SlotTurnedOut => "Slot Turned Out",
            Act::SlotTurnedIn => "Slot Turned In",
        }
    }

    /// What the act was, for a hover where its words don't say it all;
    /// empty where they do.
    pub fn hint(self) -> &'static str {
        match self {
            Act::MovedIn => "One nut moved in towards the staff",
            Act::MovedOut => "One nut moved out away from the staff",
            Act::SlotTurnedOut => {
                "One weight turned a half turn, from slot facing in to slot facing out: its \
                 mass moves in"
            }
            Act::SlotTurnedIn => {
                "One weight turned a half turn, from slot facing out to slot facing in: its \
                 mass moves out"
            }
            _ => "",
        }
    }

    /// Whether it added weight at its place: a screw turned out, a washer
    /// put under it, a nut moved out, or a weight's mass turned out (its
    /// slot turned in).
    pub fn adds(self) -> bool {
        matches!(
            self,
            Act::TurnedOut | Act::WasherAdded | Act::MovedOut | Act::SlotTurnedIn
        )
    }
}

/// The file a trial correction is kept in, beside the sound of the test
/// it was recorded after.
pub const TRIAL_FILE: &str = "poise-trial.json";
/// [`TRIAL_FILE`]'s format.
pub const TRIAL_FORMAT: &str = "timegrapher.poise-trial/1";

/// Where the balance a watch starts from comes from (#2704 item 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartsFrom {
    /// The watch's own `[balance]`, which always wins.
    Watch,
    /// The sourced kind and count of the watch's calibre, by its name:
    /// the calibre's design, not where this watch's screws sit.
    Calibre(String),
    /// Nothing given: a plain rim.
    Nothing,
}

impl Kind {
    /// The kind a calibre row names
    /// ([`crate::calibres::CalibreBalance::kind`]); None for one this build
    /// doesn't know.
    pub fn of_calibre(kind: &str) -> Option<Kind> {
        match kind {
            "screws" => Some(Kind::Screws),
            "nuts" => Some(Kind::Nuts),
            "turning_weights" => Some(Kind::TurningWeights),
            _ => None,
        }
    }
}

impl Balance {
    /// A calibre's balance as its sources give it: its kind, with its
    /// count evenly spaced from 12H, none a timing screw. None for a kind
    /// or count this build can't draw.
    pub fn of_calibre(c: &crate::calibres::CalibreBalance) -> Option<Balance> {
        let mut b = Balance::new(Kind::of_calibre(&c.kind)?);
        b.set_count(usize::from(c.count)).ok()?;
        Some(b)
    }
}

/// The balance the Dynamic Poise pane starts `watch` from, and where it
/// comes from (#2704 item 1): the watch's own `[balance]` where kept and
/// usable, which always wins; else its calibre's sourced kind and count
/// (the table's, through `user`'s catalogue); else a plain rim. Where the
/// screws sit is a fact about one watch, so a calibre's are evenly spaced
/// until moved, and the first change keeps the whole balance with the
/// watch.
pub fn of_watch(
    watch: &crate::library::Watch,
    user: &crate::calibre_store::UserCalibres,
) -> (Balance, StartsFrom) {
    if let Some(b) = watch.balance() {
        return (b, StartsFrom::Watch);
    }
    let cat = crate::calibre_store::Catalog::new(user);
    let given = cat
        .find(watch.calibre.as_deref().unwrap_or_default())
        .and_then(|e| Some((e.name().to_string(), Balance::of_calibre(e.balance()?)?)));
    match given {
        Some((name, b)) => (b, StartsFrom::Calibre(name)),
        None => (Balance::new(Kind::PlainRim), StartsFrom::Nothing),
    }
}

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
        if let Some(i) = balance.timing_at(back_deg) {
            return Err(format!(
                "screw {} is a timing screw: a trial is made on a poising screw",
                balance.numbers()[i]
            ));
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
            balance: {
                let (places_deg, adds) = (self.balance.poising_named(), self.act.adds());
                match self.balance.kind {
                    Kind::PlainRim => poise_correction::Balance::Rim,
                    Kind::Screws | Kind::ScrewsWithWashers => {
                        poise_correction::Balance::Screws { places_deg, adds }
                    }
                    Kind::Nuts => poise_correction::Balance::Nuts { places_deg, adds },
                    Kind::TurningWeights => {
                        poise_correction::Balance::TurningWeights { places_deg, adds }
                    }
                }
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
            || t.balance.timing_at(back_view_deg(t.place_deg)).is_some()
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

/// Why no trial correction is given where a test it rests on can't be
/// read, `e` saying what failed; every surface says it in these words
/// (Hugh 90 on #2760).
pub fn tests_unread(e: &str) -> String {
    format!("Couldn't read the tests the trial rests on: {e}")
}

/// Why no trial correction is given where the test `test` holds upright
/// positions at more than one state of wind, as [`poise::by_state`]
/// groups them: it is not one test, and pooled its heavy spot would rest
/// on two amplitudes (Norm 109 on #2760). None where its upright
/// positions are at one state.
///
/// [`poise::by_state`]: crate::poise::by_state
pub fn winds_mixed(
    readings: &[crate::session::Reading],
    test: poise_correction::Test,
) -> Option<String> {
    let upright =
        |r: &&crate::session::Reading| crate::poise::point(r.position, &r.measurement).is_some();
    mixed(readings.iter().filter(upright).map(|r| r.wind_h), test)
}

/// [`winds_mixed`] for a take read as one table, its `readings` one to a
/// position with no wind of their own: the winds are those `m`, its
/// session file, gives the entries at the upright positions read.
pub fn take_winds_mixed(
    readings: &[crate::session::Reading],
    m: &crate::session::Manifest,
    test: poise_correction::Test,
) -> Option<String> {
    let read = |code: &str| {
        let at = crate::session::Position::parse(code);
        readings.iter().any(|r| {
            Some(r.position) == at && crate::poise::point(r.position, &r.measurement).is_some()
        })
    };
    let entries = m.recordings.iter();
    let upright = entries.filter(|e| e.position.as_deref().is_some_and(read));
    mixed(upright.map(|e| e.wind_h), test)
}

/// Core's words where `winds`, a test's upright positions', are more than
/// one state of wind.
fn mixed(winds: impl Iterator<Item = Option<f64>>, test: poise_correction::Test) -> Option<String> {
    let mut keys = winds.map(crate::session::wind_key);
    let first = keys.next()?;
    keys.any(|k| k != first).then(|| {
        format!(
            "{}: {} holds upright positions at more than one state of wind, so it is not one \
             test.",
            poise_correction::CANT_SAY_HOW,
            poise_correction::test_name(test)
        )
    })
}

/// Why no trial correction is given where the Watches folder that holds
/// the take can't be read, `e` saying what failed (Hugh 90 on #2760).
pub fn watches_unread(e: &str) -> String {
    format!("Couldn't read the Watches folder: {e}")
}

#[cfg(test)]
#[path = "poise_balance_tests.rs"]
mod tests;
