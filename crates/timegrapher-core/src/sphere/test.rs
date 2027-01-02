//! The whole-sphere Positions Test as it is picked and run (#3064): its
//! three sizes, the stops it visits, and every word the app says of it
//! before and while it runs.

use serde::{Deserialize, Serialize};

use super::figures::Reading;
use super::{SphereList, SPHERE_100, SPHERE_26, SPHERE_50};
use crate::position_names::PositionNames;
use crate::stop::Stop;

/// How many positions a whole-sphere test has; kept as that number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "usize", try_from = "usize")]
pub enum SphereSize {
    P26,
    P50,
    P100,
}

impl From<SphereSize> for usize {
    fn from(size: SphereSize) -> usize {
        size.positions()
    }
}

impl TryFrom<usize> for SphereSize {
    type Error = String;

    fn try_from(n: usize) -> Result<Self, String> {
        (SphereSize::ALL.into_iter().find(|s| s.positions() == n))
            .ok_or_else(|| format!("no whole-sphere test of {n} positions"))
    }
}

/// The menu row's name, before its [`SphereSize::name`]s.
pub const WHOLE_SPHERE: &str = "Whole Sphere";
/// The menu row's hover at a station with no servo stand.
pub const NEEDS_STAND: &str = "A whole-sphere test needs a servo stand on this station.";
/// The hover of what sets a test against one 24 hours before, with a
/// whole-sphere test picked.
pub const FULL_WIND_ONLY: &str = "A whole-sphere test runs at full wind only.";
/// The banner over the move-through.
pub const WATCH_THE_CABLES: &str = "Watch the strap and cables. Press E-STOP if anything touches.";

/// A move of the stand between two positions, seconds, for the time a test
/// takes.
const MOVE_S: f64 = 11.0;

impl SphereSize {
    pub const ALL: [SphereSize; 3] = [SphereSize::P26, SphereSize::P50, SphereSize::P100];

    pub(super) fn list(self) -> &'static SphereList {
        match self {
            SphereSize::P26 => &SPHERE_26,
            SphereSize::P50 => &SPHERE_50,
            SphereSize::P100 => &SPHERE_100,
        }
    }

    pub fn positions(self) -> usize {
        self.list().first.len()
    }

    /// Its name in the menu: "50 Positions".
    pub fn name(self) -> String {
        format!("{} Positions", self.positions())
    }

    /// Its positions, in the order round 1 visits them.
    pub fn stops(self) -> Vec<Stop> {
        self.list().stops()
    }

    /// Its positions named in `names`, for the words of a limit that misses
    /// one (`Turner::reaches`).
    pub fn stops_in(self, names: PositionNames) -> Vec<Stop> {
        self.list().stops_in(names)
    }

    /// Every position once, in order of rotation: the move-through.
    pub fn move_through(self) -> Vec<Stop> {
        self.at(&self.list().move_through())
    }

    /// Every position twice: round 1, then round 2.
    pub fn two_rounds(self) -> Vec<Stop> {
        self.at(&self.list().two_rounds())
    }

    /// The third visits that two rounds of `visits` ask for, in order of
    /// rotation. Asked once, as round 2 ends.
    pub fn third_visits(self, visits: &[super::table::Visit]) -> Vec<Stop> {
        self.at(&self.list().third_round(&self.readings(visits)))
    }

    /// The rates of `visits`, each at its position in the list. A visit
    /// with no rate, or to a position not in the list, gives none.
    pub(super) fn readings(self, visits: &[super::table::Visit]) -> Vec<Reading> {
        let keys = self.keys();
        (visits.iter())
            .filter_map(|v| {
                Some(Reading {
                    position: keys.iter().position(|k| *k == v.figures.0)?,
                    at_s: v.at_s,
                    rate_s_per_day: v.figures.1?,
                })
            })
            .collect()
    }

    /// Each position's key, in the list's order.
    pub(super) fn keys(self) -> Vec<crate::session::Position> {
        self.stops().iter().filter_map(Stop::key).collect()
    }

    fn at(self, order: &[usize]) -> Vec<Stop> {
        let stops = self.stops();
        order.iter().map(|&i| stops[i].clone()).collect()
    }

    /// What the menu says under the positions with this picked, at
    /// `settle_s` and `measure_s` a position.
    pub fn picked_words(self, settle_s: f64, measure_s: f64) -> String {
        let n = self.positions();
        format!(
            "{n} positions spread evenly over the sphere, the usual six among them. The stand \
             visits each one twice, in two different orders. About {}, a little longer where two \
             visits differ.",
            about(visits_s(2 * n, settle_s, measure_s))
        )
    }

    /// Where a test is at visit `step` (from 0) of `visits`: "Round 1: 22
    /// of 50", then "Third visits: 2 of 4".
    pub fn place_words(self, step: usize, visits: usize) -> String {
        let n = self.positions();
        match step / n {
            0 => format!("Round 1: {} of {n}", step + 1),
            1 => format!("Round 2: {} of {n}", step - n + 1),
            _ => format!("Third visits: {} of {}", step - 2 * n + 1, visits - 2 * n),
        }
    }
}

/// How long `visits` more visits take, each with its move.
fn visits_s(visits: usize, settle_s: f64, measure_s: f64) -> f64 {
    visits as f64 * (settle_s + measure_s + MOVE_S)
}

/// The time a test has left, with `left_s` of the visit under way and then
/// `visits` more: "About 2 h left".
pub fn left_words(left_s: f64, visits: usize, settle_s: f64, measure_s: f64) -> String {
    let s = left_s + visits_s(visits, settle_s, measure_s);
    format!("About {} left", about(s))
}

/// A length of time as an estimate: to ten minutes from an hour up, to
/// five from ten minutes, else to one. "2 h 30 min", "45 min", "1 min".
fn about(s: f64) -> String {
    let min = s / 60.0;
    let to = match min {
        m if m >= 60.0 => 10.0,
        m if m >= 10.0 => 5.0,
        _ => 1.0,
    };
    let min = ((min / to).round() * to).max(1.0) as u64;
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

#[cfg(test)]
#[path = "test_tests.rs"]
mod tests;
