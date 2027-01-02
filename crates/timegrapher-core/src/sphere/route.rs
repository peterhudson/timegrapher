//! Where the stand goes in a whole-sphere Positions Test (#3064), from
//! Start to its last visit: every order here is one to hand to the run
//! every guided test on a stand has, which turns to each stop in turn and
//! can be stopped at any moment. Each is of indices into
//! [`SphereList::stops`].
//!
//! 1. [`Turner::reaches`] is asked of [`SphereList::stops_in`] before
//!    anything moves.
//! 2. [`SphereList::move_through`], without listening, so that the person
//!    can see the strap and cables stay clear. Nothing later needs it, so
//!    Skip goes on to the rounds from any part of it.
//! 3. [`SphereList::two_rounds`]. Their first stop is 6 Down, where the
//!    stand waits for Start Listening.
//! 4. [`SphereList::third_round`], asked once, as the rounds end.

#[cfg(doc)]
use crate::stand::turn::Turner;

use super::figures::Reading;
use super::{leaning_words, SphereList};
use crate::position_names::PositionNames;
use crate::stop::Stop;

impl SphereList {
    /// The list's stops, the leaning ones named in `names`, for a
    /// refusal's words; a take keeps [`SphereList::stops`].
    pub(crate) fn stops_in(&self, names: PositionNames) -> Vec<Stop> {
        let mut stops = self.stops();
        for (stop, row) in stops.iter_mut().zip(self.first) {
            if let Stop::Typed { name, .. } = stop {
                *name = leaning_words(row.angles(), names);
            }
        }
        stops
    }

    /// Every position once, in order of rotation.
    pub(crate) fn move_through(&self) -> Vec<usize> {
        self.by_rotation((0..self.first.len()).collect())
    }

    /// Every position twice: round 1, then round 2.
    pub(crate) fn two_rounds(&self) -> Vec<usize> {
        (0..self.first.len())
            .chain(self.second.iter().copied())
            .collect()
    }

    /// The third visits that the two rounds' `readings` ask for
    /// ([`SphereList::third_visits`]), in order of rotation.
    pub(crate) fn third_round(&self, readings: &[Reading]) -> Vec<usize> {
        self.by_rotation(self.third_visits(readings))
    }

    fn by_rotation(&self, mut positions: Vec<usize>) -> Vec<usize> {
        let rotation = |i: usize| self.first[i].angles().rotation_deg;
        positions.sort_by(|&a, &b| rotation(a).total_cmp(&rotation(b)));
        positions
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
