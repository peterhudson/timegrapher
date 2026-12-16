//! The Current Position card turning a paired stand (#3236). With a stand
//! set up on the bench's station, a position picked on the card (a
//! button, its menu or its key) turns the watch there with the turn a
//! plan's Hold a Position uses ([`stand_turn::TestStand`], core's
//! [`timegrapher_core::stand::turn::Turner`]), so the same limits and
//! refusals hold, and the card takes the position once the stand is
//! there. With no stand, or one not set up, or while a test or a plan
//! holds the stand, the card takes the position at once, the watch
//! turned by hand, as before.

use super::*;
use std::collections::VecDeque;
use timegrapher_core::stand::pairing::StandId;

/// The card's stand turning the watch: the positions asked, in order,
/// each taken by the card as the stand gets there. Dropped, a move under
/// way stops where it is, torque off.
pub(crate) struct CardTurn {
    stand: stand_turn::TestStand,
    to: VecDeque<Position>,
}

impl TimegrapherApp {
    /// Position `p` picked on the Current Position card: turned to by the
    /// station's stand when [`Self::card_stand`] gives one, else taken at
    /// once.
    pub(super) fn pick_position(&mut self, p: Position) {
        let Some(id) = self.card_stand() else {
            return self.change_position(p);
        };
        if self.refuse_faulted_recording() {
            return;
        }
        applog::info(&format!("stand turns the watch to {}", p.code()));
        let names = self.position_names;
        let turn = (self.bench.test.card_turn).get_or_insert_with(|| CardTurn {
            stand: stand_turn::TestStand::open(id, names),
            to: VecDeque::new(),
        });
        turn.stand.turn(p.core().into());
        turn.to.push_back(p);
    }

    /// The station's stand, when it can turn the watch for the card: set
    /// up, and no test or plan holding it.
    fn card_stand(&self) -> Option<StandId> {
        if self.stand_taken() {
            return None;
        }
        let id = self.station().stand.clone()?;
        stand_turn::unready(&id).is_none().then_some(id)
    }

    /// Whether a test or a plan runs on the bench, the stand theirs.
    fn stand_taken(&self) -> bool {
        self.guided_running() || self.reserve_running() || self.plan_running()
    }

    /// Take in the card's stand's answers, each frame: the card takes each
    /// position as the stand gets there; once at the last, the stand is
    /// let go. A turn that fails says why and leaves the card where the
    /// watch last got to.
    pub(super) fn follow_card_turn(&mut self) {
        // A test or plan has taken the stand: the card's turn under way
        // stops where it is, torque off.
        if self.stand_taken() {
            self.bench.test.card_turn = None;
        }
        while let Some(t) = self.bench.test.card_turn.as_mut() {
            match t.stand.answer() {
                None => return,
                Some(Ok(())) => {
                    let p = t.to.pop_front();
                    if t.to.is_empty() {
                        self.bench.test.card_turn = None;
                    }
                    if let Some(p) = p.filter(|&p| p != self.bench.take.position) {
                        self.change_position(p);
                    }
                }
                Some(Err(why)) => {
                    self.bench.test.card_turn = None;
                    return self.error(reserve_cycle::couldnt_turn(&why));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "card_turn_tests.rs"]
mod tests;
