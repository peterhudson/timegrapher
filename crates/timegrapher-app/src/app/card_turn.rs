//! The Current Position card turning a paired stand (#3236). With a stand
//! set up on the bench's station, a position picked on the card (a
//! button, its menu or its key) turns the watch there with the turn a
//! test uses ([`stand_turn::TestStand`], core's
//! [`timegrapher_core::stand::turn::Turner`]), so the same limits and
//! refusals hold. With no stand, one not set up or not connected (said
//! on the status bar), or while a test, a plan or the Stations page holds
//! the stand, the watch is turned by hand, as before.
//!
//! The card takes the position at the pick, so the old position's
//! stretch ends where the turn begins. Nothing heard while the stand
//! turns counts for either position (Norm 230 on #3237, as Norm 193 for a
//! run's turns): the turn is masked, hatched on the strip as it goes, and
//! the watch settles from each arrival, not from the pick (#3265). Until
//! the stand is there, the settling since the pick is held open however
//! short the Settle, so the live readings leave the turn out as it goes.
//! The mask and the settle are kept in the take, so an opened take cuts
//! where the live one did. A turn that fails stops listening, as what is
//! heard after it names no position, takes the pick out of the take
//! (#3515), and puts the card back to where the
//! watch last was known to be (Walter 232 on #3237, #3448).
//!
//! It also turns the watch back after Set Up, for whatever listens with no
//! stand of its own open (#3625): [`TimegrapherApp::card_turns_back`].

use super::*;
use timegrapher_core::plan::words;
use timegrapher_core::stand::{pairing::StandId, setup};

/// The card's stand turning the watch: the positions asked and not yet
/// arrived, in turn, where the watch was last known to be (before the
/// first pick, then each arrival), and when in the take's sound the
/// stand began the turn under way, while listening. Dropped, a move
/// under way stops where it is, torque off.
pub(crate) struct CardTurn {
    stand: stand_turn::TestStand,
    asked: std::collections::VecDeque<Asked>,
    at: Position,
    from: Option<f64>,
    /// It turns the watch back after Set Up (#3348): the hold masks the
    /// turn and settles the watch after it, for a test or plan too.
    back: bool,
}

/// A position asked of the card's stand, and where the take was at its
/// pick, listening: in its sound's seconds, and in its saved sound's.
struct Asked {
    p: Position,
    picked: Option<(f64, f64)>,
}

impl CardTurn {
    /// Its stand, for the E-STOP to hold (#3285).
    pub(super) fn stand_mut(&mut self) -> &mut stand_turn::TestStand {
        &mut self.stand
    }

    /// Where the watch was last known to be: the turn under way began
    /// there.
    pub(super) fn at(&self) -> Position {
        self.at
    }

    /// The last position asked, the turn's end.
    pub(super) fn going_to(&self) -> Option<Position> {
        self.asked.back().map(|a| a.p)
    }

    /// Whether it waits for the person to say it matches its drawing.
    pub(super) fn asking(&self) -> bool {
        self.stand.asking()
    }

    /// Whether it turns the watch back after Set Up.
    pub(super) fn turns_back(&self) -> bool {
        self.back
    }
}

impl TimegrapherApp {
    /// Position `p` picked on the Current Position card: taken at once,
    /// and turned to by the station's stand when it is set up and no test
    /// or plan has it; a stand not set up says why on the status bar.
    pub(super) fn pick_position(&mut self, p: Position) {
        // Held by the E-STOP: nothing is taken or turned until All Clear
        // (#3285).
        if self.held_here() {
            return self.info_msg(e_stop::HELD_LINE.into());
        }
        let free = !self.stand_taken();
        let was = self.shown_position();
        self.card_takes(p);
        // Refused (a recording fault): nothing turns either.
        if free && self.shown_position() == p {
            self.card_turn_to(p, was);
        }
    }

    /// Set Up closed on this bench's station while it listened: the card's
    /// stand turns the watch back ([`Self::card_turns_back`]). Where Set Up
    /// sent no servo a move (`moved`) the watch is where it was, so what
    /// listens goes on (Hugh 211 on #3625), the status bar saying so of a
    /// stand not set up or not connected; but one whose set-up `changed` has
    /// that position elsewhere now, and turns there. Moved and left not set
    /// up, it can't turn back: a plain Listen goes on with its position not
    /// known (Hugh 211 on #3657), and a test stops.
    pub(super) fn card_after_set_up(&mut self, moved: bool, changed: bool) {
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        if !moved {
            if !self.card_owes_turn_back() || !self.card_stand_ready(&id) {
                return;
            }
            if !changed {
                return self.stand_motion(&id).set_lost(false);
            }
        } else if self.position_editable() && self.card_owes_turn_back() && stand_turn::unready(&id)
        {
            return self.info_msg(words::CARD_NOT_SET_UP.into());
        }
        self.card_turns_back();
    }

    /// Whether the watch is the card's stand's to turn back after Set Up:
    /// something listens, in a position known, and nothing else has the
    /// stand open.
    fn card_owes_turn_back(&mut self) -> bool {
        self.running()
            && !self.bench.take_only
            && self.bench_stands().is_empty()
            && self.bench.test.reserve_stand.is_none()
            // Not to a position nobody knew it was in (#3449).
            && self.not_known_open().is_none()
    }

    /// Set Up closed on this bench's station while it listened, and holds
    /// its stand still (#3348). Where nothing has the stand open to turn it
    /// back (a Quick Listen or a test in one position), the card's stand is
    /// opened for it, lent as a test's is: as the hold is released it turns
    /// to where the card says the watch is, and the take resumes only then
    /// (#3625). Not in a cycled run whose stand failed: it goes on in no
    /// named position.
    pub(super) fn card_turns_back(&mut self) {
        if !self.card_owes_turn_back() {
            return;
        }
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        let p = self.shown_position();
        applog::info(&format!("stand to turn the watch back to {}", p.code()));
        let motion = self.stand_motion(&id);
        let mut stand = self.open_test_stand(id, motion);
        stand.turn(p.core().into());
        self.bench.test.card_turn = Some(CardTurn {
            stand,
            asked: [Asked { p, picked: None }].into(),
            at: p,
            from: None,
            back: true,
        });
    }

    /// The stand couldn't turn the watch back after Set Up: nothing heard
    /// from here is in the position named, so what listens stops, a test
    /// by its own rule for a stand that fails (#3625).
    pub(super) fn not_turned_back(&mut self, why: String) {
        let said = reserve_cycle::couldnt_turn(&why);
        if self.guided_running() {
            return self.stand_failed(why);
        }
        if self.reserve_running() {
            self.stand_ends_reserve();
            return self.stand_error(format!("The Power Reserve Test stopped\n{said}"));
        }
        if self.running() {
            self.stop_listening();
        }
        self.stand_error(reserve_cycle::turn_failed(&why));
    }

    /// Set Up finished on stand `id`, which it leaves at 6 down: the card
    /// of each bench on its station takes that, and the stand is known
    /// (#3449). Not while one listens: the stand turns back to its card
    /// ([`Self::card_turns_back`]). With a take opened over the
    /// microphone's, the next take's position is the one set aside.
    pub(super) fn card_at_set_up_end(&mut self, id: &StandId) {
        let Some(rest) = Position::of_core(setup::FINISHED_AT) else {
            return;
        };
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| {
                // Listening from before the stand was known, it stays at
                // 6 down.
                let turns_back = a.running() && a.not_known_open().is_none();
                if a.bench.take_only || a.station().stand.as_ref() != Some(id) || turns_back {
                    return;
                }
                a.stand_motion(id).set_lost(false);
                if a.running() {
                    a.change_position(rest);
                    return a.said_by_hand();
                }
                match a.bench.take.mic_setup.as_mut() {
                    Some(s) => s.position = rest,
                    None => a.card_takes(rest),
                }
            });
        }
    }

    /// Where the card has the watch: the position it names, or, its stand
    /// turning, where the turn began.
    pub(super) fn card_has_watch_at(&self) -> Position {
        let turning = self.bench.test.card_turn.as_ref();
        turning.map_or(self.bench.take.position, CardTurn::at)
    }

    /// Whether the card's stand `id` can turn the watch: connected and set
    /// up. One that can't says why on the status bar, and the watch is where
    /// the hand put it.
    fn card_stand_ready(&mut self, id: &StandId) -> bool {
        // Listed afresh (it opens no port): plugged in or out since.
        let listed = (self.stands.lister)(std::slice::from_ref(id));
        self.stand_listed(id, &listed);
        let why = match stand_turn::unready(id) {
            _ if !listed.iter().any(|s| s.id == *id) => words::CARD_NOT_CONNECTED,
            true => words::CARD_NOT_SET_UP,
            false => return true,
        };
        let motion = self.stand_motion(id);
        motion.set_lost(true);
        motion.placed_by_hand();
        self.said_by_hand();
        self.info_msg(why.into());
        false
    }

    /// The station's stand turns the watch to `p`, the card at `p` now and
    /// at `was` before, when it is set up and connected; a stand not set
    /// up or not connected says why on the status bar.
    fn card_turn_to(&mut self, p: Position, was: Position) {
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        if !self.card_stand_ready(&id) {
            return;
        }
        applog::info(&format!("stand turns the watch to {}", p.code()));
        self.info_msg(words::card_turning(p.name_in(self.position_names)));
        let names = self.position_names;
        let now = self.heard_now().filter(|_| self.settles_now());
        let saved = (self.bench.session.recorder.as_ref()).map_or(0.0, |r| r.duration_s());
        let picked = self.heard_now().filter(|_| self.running());
        let motion = self.stand_motion(&id);
        let turn = (self.bench.test.card_turn).get_or_insert_with(|| CardTurn {
            stand: stand_turn::TestStand::open(id, names, motion),
            asked: Default::default(),
            at: was,
            from: None,
            back: false,
        });
        turn.stand.turn(p.core().into());
        turn.asked.push_back(Asked {
            p,
            picked: picked.map(|s| (s, saved)),
        });
        turn.from = turn.from.or(now);
    }

    /// The station's stand turns the watch to each of `ps` in turn, the card
    /// showing each as it goes there: the whole-sphere test's move-through
    /// ([`super::move_through`]). Whether it can; one that can't says why.
    pub(super) fn card_turn_through(&mut self, ps: &[Position]) -> bool {
        let Some(id) = self.station().stand.clone() else {
            return false;
        };
        if ps.is_empty() || !self.card_stand_ready(&id) {
            return false;
        }
        applog::info("stand moves through the whole-sphere test's positions");
        // A turn under way lets the stand go first: its port opens once.
        let (names, at) = (self.position_names, self.card_has_watch_at());
        self.card_turn_stops();
        let motion = self.stand_motion(&id);
        let mut turn = CardTurn {
            stand: stand_turn::TestStand::open(id, names, motion),
            asked: Default::default(),
            at,
            from: None,
            back: false,
        };
        // The stand is asked one at a time, so Skip ends with the turn
        // under way done.
        turn.stand.turn(ps[0].core().into());
        turn.asked
            .extend(ps.iter().map(|&p| Asked { p, picked: None }));
        self.bench.test.card_turn = Some(turn);
        self.card_takes(ps[0]);
        true
    }

    /// The watch is where the card says with no turn of the stand's: known
    /// from now on, and settling (#3449).
    fn said_by_hand(&mut self) {
        let late = self.late_s();
        let now = self.heard_now().map(|n| n + late);
        if let (Some(from), Some(at)) = (self.now_known(now), now) {
            self.bench.session.settle_after_turn(from, at);
            self.settles_changed();
        }
    }

    /// The card takes `p`: listening, or with nothing on show, as any
    /// change of position. After Stop, as the next take's only: the
    /// stopped take was never heard there, and Listen starts a new one
    /// ([`Self::new_session`] puts it in place), so nothing is noted in
    /// the stopped take (Walter 243 on #3263).
    fn card_takes(&mut self, p: Position) {
        if self.running() || self.bench.recording.live.is_none() {
            return self.change_position(p);
        }
        if self.refuse_faulted_recording() {
            return;
        }
        // Held even when back at the take's own: the watch has been
        // turned since, so the take can't carry on (Norm 238 on #3263).
        self.bench.take.next_position = Some(p);
        self.bench.test.ten_positions |= p.is_half_hour();
    }

    /// Whether something else has the stand: a test or a plan on the
    /// bench, or Set Up, a look or Find on the Stations page (a port
    /// opens for one at a time, Vernon 239).
    pub(super) fn stand_taken(&self) -> bool {
        let stands = &self.stands;
        self.guided_running()
            || self.reserve_running()
            || self.plan_running()
            || stands.setup.is_some()
            || stands.finding.is_some()
            || stands.find.running()
    }

    /// The card's stand, while it turns the watch or waits to be told it
    /// matches its drawing ([`Self::asking_stand`]).
    pub(super) fn card_test_stand(&mut self) -> Option<&mut stand_turn::TestStand> {
        self.bench.test.card_turn.as_mut().map(|t| &mut t.stand)
    }

    /// Whether any bench's card has its stand turning the watch.
    pub(super) fn card_turning(&self) -> bool {
        self.benches().any(|b| b.test.card_turn.is_some())
    }

    /// A test, a plan or a run opens the stand: the card's turn under way
    /// stops first, torque off, so the port is free for it.
    pub(super) fn card_turn_stops(&mut self) {
        self.bench.test.card_turn = None;
    }

    /// Take in the card's stand's answers, each frame: the watch settles
    /// again from each arrival; once at the last, the stand is let go and
    /// its turning line goes. A turn that fails says why, stops
    /// listening, and puts the card back to where the watch was last known
    /// to be.
    pub(super) fn follow_card_turn(&mut self) {
        self.follow_card_turn_at(self.heard_now());
    }

    /// How much of the take has been heard, in its sound's seconds.
    pub(super) fn heard_now(&self) -> Option<f64> {
        self.bench.recording.live.as_ref().map(|l| l.duration_s())
    }

    /// The stretches the strip hatches as masked: the take's, and the
    /// card's or a test's stand's turn under way, from its start to what is
    /// heard now (#3265, #3749), and an E-STOP's hold, joined where they meet: one
    /// hatch, one "Masked" (#3296).
    pub(super) fn masked_drawn(&self) -> Vec<(f64, f64)> {
        self.masked_drawn_at(self.heard_now())
    }

    /// [`Self::masked_drawn`] with `now` heard.
    fn masked_drawn_at(&self, now: Option<f64>) -> Vec<(f64, f64)> {
        let turning = (self.bench.test.card_turn.as_ref()).and_then(|t| t.from);
        let mut v = self.bench.take.masked.clone();
        if let (Some(from), Some(now)) = (turning, now) {
            v.extend((now > from).then_some((from, now)));
        }
        let test = self.test_turning().zip(now);
        v.extend(test.filter(|(from, now)| now > from));
        v.extend(self.e_stop_masked());
        v.extend(self.not_known_span(now));
        let spans: Vec<[f64; 2]> = v.iter().map(|&(a, b)| [a, b]).collect();
        timegrapher_core::session::masked_spans(&spans)
    }

    /// [`Self::follow_card_turn`] at `now` in the take's sound.
    fn follow_card_turn_at(&mut self, now: Option<f64>) {
        // A test or plan has taken the stand: the card's turn under way
        // stops where it is, torque off. One turning back after Set Up is
        // that test's or plan's own.
        let back = (self.bench.test.card_turn.as_ref()).is_some_and(CardTurn::turns_back);
        if self.stand_taken() && !back {
            self.bench.test.card_turn = None;
        }
        let through = self.move_through();
        while let Some(t) = self.bench.test.card_turn.as_mut() {
            match t.stand.answer() {
                // Still turning: nothing heard counts yet.
                None => {
                    // There, the sound up to then still to come: turning
                    // no more.
                    let there = t.going_to().filter(|_| t.stand.catching_up());
                    // Nor yet, while it asks whether it matches its
                    // drawing (#3459).
                    let there = there.or(t.going_to().filter(|_| t.asking()));
                    self.held_settling(now);
                    if let Some(p) = there {
                        self.turning_said(p);
                    }
                    return;
                }
                Some(Ok(())) => {
                    t.at = t.asked.pop_front().map_or(t.at, |a| a.p);
                    if through.is_some_and(|m| m.skipped()) {
                        t.asked.clear();
                    }
                    if let Some(a) = t.asked.front().filter(|_| through.is_some()) {
                        t.stand.turn(a.p.core().into());
                    }
                    let last = t.asked.is_empty().then_some(t.at);
                    let next = t.asked.front().map(|a| a.p);
                    let left = t.asked.len();
                    // On to the next asked: its turn begins here.
                    let from = std::mem::replace(&mut t.from, now.filter(|_| last.is_none()));
                    if last.is_some() {
                        self.bench.test.card_turn = None;
                    }
                    self.settle_from_arrival(from, now);
                    if through.is_some() {
                        self.moved_through(left);
                        if let Some(p) = next {
                            self.card_takes(p);
                        }
                    }
                    if let Some(p) = last {
                        self.turning_said(p);
                    }
                }
                Some(Err(why)) => {
                    let (at, from) = (t.at, t.from);
                    let picked = t.asked.front().and_then(|a| a.picked);
                    self.bench.test.card_turn = None;
                    if back {
                        return self.not_turned_back(why);
                    }
                    self.mask_turn(from, now);
                    if let Some(picked) = picked {
                        self.never_moved(picked, at);
                    }
                    if self.running() {
                        // What is still coming in as it stops is masked
                        // too, as an E-STOP's hold is.
                        let held = &mut self.bench.test.e_stop_from;
                        *held = held.or(from);
                        self.stop_listening();
                    }
                    // The card, and the next take, go back to where the
                    // watch last was, not where it never got to (#3448).
                    // The stand stopped who knows where, so the card names
                    // no position until it turns (Hugh 211 on #3449).
                    self.card_takes(at);
                    self.follow_not_known();
                    let mut said = reserve_cycle::turn_failed(&why);
                    if !self.position_not_known() {
                        said += " ";
                        said += &words::card_back(at.name_in(self.position_names));
                    }
                    return self.stand_error(said);
                }
            }
        }
    }

    /// The stand never got to the position picked at `picked`, nor to any
    /// after: the take keeps no visit to them, and was at `at` all along
    /// (#3515).
    fn never_moved(&mut self, picked: (f64, f64), at: Position) {
        let written = self.bench.session.take_back_moves(picked, at);
        self.bench.take.position = at;
        self.settles_changed();
        if let Err(e) = written {
            self.session_write_failed(&e);
        }
        self.note_settings();
    }

    /// The stand, turning since `from`, has got there at `now` in the
    /// take's sound: the turn is masked, and while listening the watch
    /// settles from here, the settling held open since `from` gone
    /// (#3265).
    fn settle_from_arrival(&mut self, from: Option<f64>, now: Option<f64>) {
        self.mask_turn(from, now);
        // The first turn of a take whose stand's position wasn't known
        // ends that too (#3449).
        let from = self.now_known(now).or(from);
        if let Some(at) = now.filter(|_| self.settles_now()) {
            let session = &mut self.bench.session;
            match from {
                Some(from) => session.settle_after_turn(from, at),
                None => session.start_settle(at),
            }
            self.settles_changed();
        }
    }

    /// Mask the stand's turn from `from` to `now`: nothing heard while it
    /// turned is read, and the strip hatches it (#3265).
    pub(super) fn mask_turn(&mut self, from: Option<f64>, now: Option<f64>) {
        if let (Some(a), Some(b)) = (from, now) {
            if b > a {
                let mut v = self.bench.take.masked.clone();
                v.push((a, b));
                self.set_masked(v);
            }
        }
    }

    /// While the stand turns, listening, the settling since the pick goes
    /// on past `now`, however short the Settle (Norm 230 on #3237).
    pub(super) fn held_settling(&mut self, now: Option<f64>) {
        if let Some(at) = now.filter(|_| self.settles_now()) {
            if self.bench.session.settle_through(at) {
                self.settles_changed();
            }
        }
    }

    /// Whether the session marks settling now: listening, not paused.
    pub(super) fn settles_now(&self) -> bool {
        let session = &self.bench.session;
        session.allows(Action::Move) && !session.paused()
    }

    /// The person said the stand matches its drawing: it turns, and the
    /// status bar says so of the card's (#3459).
    pub(super) fn stand_matches(&mut self) {
        if let Some(stand) = self.asking_stand() {
            stand.confirm(true);
        }
        let to = self.bench.test.card_turn.as_ref();
        // The move-through's banner says where it goes.
        let said = self.move_through().is_some();
        if let Some(p) = to.filter(|t| !t.back && !said).and_then(CardTurn::going_to) {
            self.info_msg(words::card_turning(p.name_in(self.position_names)));
        }
    }

    /// The stand is at `p`, the last asked: its turning line goes from
    /// the status bar, unless something since has taken its place.
    fn turning_said(&mut self, p: Position) {
        let said = words::card_turning(p.name_in(self.position_names));
        if self.message.as_ref().is_some_and(|(m, _)| *m == said) {
            self.message = None;
        }
    }
}

#[cfg(test)]
#[path = "card_turn_tests.rs"]
pub(in crate::app) mod tests;
