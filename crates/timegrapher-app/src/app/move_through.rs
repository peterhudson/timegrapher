//! The move-through before a whole-sphere Positions Test (#3064): the
//! station's stand goes once to every position, listening to nothing, so the
//! person can see the strap and cables stay clear, then waits at 6 Down for
//! Start Listening. It is the Current Position card's stand turning the
//! watch ([`card_turn`]), every position asked at once, so the limits,
//! the E-STOP, the check of its drawing and a turn that fails are as for a
//! position picked. The test's table and figures have nothing of it.

use super::*;
use timegrapher_core::sphere::{test::WATCH_THE_CABLES, SphereSize};

/// The move-through under way, or done and waiting for Start Listening.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct MoveThrough {
    size: SphereSize,
    /// The positions it has been to.
    been: usize,
    /// The stand is back at 6 Down, or where Skip left it, and round 1 can begin.
    done: bool,
    /// Skip: round 1 begins once the turn under way is done.
    skip: bool,
}

impl MoveThrough {
    pub(super) fn skipped(self) -> bool {
        self.skip
    }
}

/// Start Test's hover, greyed, while the stand goes through.
pub(super) const STILL_MOVING: &str =
    "The stand is going through the positions. Skip goes straight to round 1.";

/// The banner's, in place of the count, once Skip is pressed.
const SKIPPED: &str = "Round 1 begins after this turn.";

impl TimegrapherApp {
    /// The whole-sphere test the next Positions Test is, where the menu's
    /// pick is one: only with a stand on the station, and at full wind.
    pub(super) fn next_sphere(&self) -> Option<SphereSize> {
        let test = &self.bench.test;
        test.test_sphere.filter(|_| {
            self.station().stand.is_some() && !test.guided_after && test.guided_earlier.is_none()
        })
    }

    /// The move-through on the Bench, with the test set up over it.
    pub(super) fn move_through(&self) -> Option<MoveThrough> {
        self.bench.test.move_through
    }

    /// Whether Start Listening waits for the stand to have been through.
    pub(super) fn moving_through(&self) -> bool {
        self.move_through().is_some_and(|m| !m.done)
    }

    /// Why the station's stand can't hold the watch in every position of
    /// the whole-sphere test to start, in the words of a turn it refuses.
    pub(super) fn sphere_out_of_reach(&self) -> Option<String> {
        let (size, id) = (self.next_sphere()?, self.station().stand.as_ref()?);
        // Not set up, or already going through: said elsewhere.
        if self.move_through().is_some() || stand_turn::unready(id) {
            return None;
        }
        let names = self.position_names;
        let why = stand_turn::reaches(id, &size.stops_in(names), names).err()?;
        Some(stand_setup::capital(&why))
    }

    /// Start Test with a whole-sphere test set up: the stand goes through
    /// its positions, then to 6 Down.
    pub(super) fn begin_move_through(&mut self, size: SphereSize) {
        let first = size.stops().into_iter().next();
        let way = size.move_through().into_iter().chain(first);
        let ps: Vec<Position> = way.filter_map(|s| Position::of_core(s.key()?)).collect();
        if self.card_turn_through(&ps) {
            self.bench.test.move_through = Some(MoveThrough {
                size,
                been: 0,
                done: false,
                skip: false,
            });
        }
    }

    /// The stand got to one more position, `left` still to come.
    pub(super) fn moved_through(&mut self, left: usize) {
        let Some(m) = self.bench.test.move_through.as_mut() else {
            return;
        };
        (m.been, m.done) = ((m.been + 1).min(m.size.positions()), left == 0);
    }

    /// The move-through ends with the test set up over it, and with the
    /// stand let go before it was done: a turn that failed, or Set Up.
    /// Skipped, round 1 begins once the turn under way is done.
    pub(super) fn follow_move_through(&mut self) {
        let Some(m) = self.move_through() else { return };
        let set_up = self.ready_test() == Some(NewTake::Positions);
        let lost = !m.done && self.bench.test.card_turn.is_none();
        if !set_up {
            self.card_turn_stops();
        }
        if !set_up || lost {
            self.bench.test.move_through = None;
        } else if m.done && m.skip {
            self.end_move_through();
        }
    }

    /// Skip: the stand ends the turn under way, not stopped part way, where
    /// its position would no longer be known, and round 1 begins.
    pub(super) fn skip_move_through(&mut self) {
        if let Some(m) = self.bench.test.move_through.as_mut() {
            m.skip = true;
        }
    }

    /// Start Listening, the stand having been through: round 1 begins.
    pub(super) fn end_move_through(&mut self) {
        let was = self.bench.test.move_through.take();
        if self.start_test_why_not().is_some() {
            self.bench.test.move_through = was;
            return;
        }
        self.begin_ready_test(NewTake::Positions);
    }

    /// The move-through's banner over the Positions Test pane, where the
    /// running test's goes.
    pub(super) fn move_through_banner(&mut self, ui: &mut egui::Ui) {
        let Some(m) = self.move_through() else { return };
        let n = m.size.positions();
        let to = self.shown_position().name_in(self.position_names);
        let count = (m.been + 1).min(n);
        let words = match m.done {
            true => guided::BannerWords {
                title: to.into(),
                doing: match m.skip {
                    true => "The stand waits here.".into(),
                    false => format!("The stand has been to all {n} positions and waits here."),
                },
                place: String::new(),
                far: 1.0,
            },
            false => guided::BannerWords {
                title: to.into(),
                doing: WATCH_THE_CABLES.into(),
                place: match m.skip {
                    true => SKIPPED.into(),
                    false => format!("{count} of {n}"),
                },
                far: m.been as f32 / n as f32,
            },
        };
        let mut pressed = false;
        guided::plain_banner(ui, &words, |ui| {
            pressed = match m.done {
                true => ui
                    .add(theme::primary(ui, "Start Listening"))
                    .on_hover_text("Begin round 1: each position settles, then is measured")
                    .clicked(),
                false => ui
                    .add_enabled(!m.skip, theme::secondary(ui, "Skip"))
                    .on_hover_text("Go straight to round 1, without moving through the rest")
                    .clicked(),
            };
        });
        match pressed {
            true if m.done => self.end_move_through(),
            true => self.skip_move_through(),
            false => {}
        }
    }
}

#[cfg(test)]
#[path = "move_through_tests.rs"]
mod tests;
