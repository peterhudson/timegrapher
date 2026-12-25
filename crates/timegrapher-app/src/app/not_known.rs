//! A servo stand whose position isn't known: from launch, after a turn
//! that failed or was refused, or once Set Up closed unfinished (#3449,
//! Hugh 211's design A). Nothing turns it until a position is picked.
//! Until that pick's turn arrives, the Current Position card names no
//! position, and the take's sound is masked, as a turn's is, so no figure
//! is read in a position nobody knows. A take not yet turned anywhere is
//! kept with no position named.
//!
//! Only for a station whose stand is set up and connected, and only while
//! the card sets the position: a test turns the stand to its first stop
//! anyway.

use super::*;
use timegrapher_core::stand::position_not_known as words;

/// The stretch of the take on show heard before its stand's position was
/// known, in the sound's seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct NotKnown {
    pub(super) from: f64,
    /// Where it ends, or ended at the last Stop.
    pub(super) to: f64,
    /// Still so: no pick's turn has arrived since.
    pub(super) open: bool,
    /// A test's first turn ends it: its files name the first stop already.
    pub(super) named: bool,
}

impl TimegrapherApp {
    /// Whether nobody knows where the card's stand is: set up and
    /// connected, or left not set up by a Set Up that moved it.
    fn stand_not_known(&self) -> bool {
        use position_card::StandDoing::{EStopped, NotKnown};
        // Held by the E-STOP since, it is no better known.
        self.position_editable()
            && (matches!(self.stand_doing(), Some(NotKnown | EStopped)) && self.stand_lost()
                || self.left_by_set_up())
    }

    /// Whether Set Up moved the station's stand and closed with it unable
    /// to turn to a pick: the watch isn't where the card had it, until the
    /// person says where it is (Hugh 211 on #3657).
    fn left_by_set_up(&self) -> bool {
        self.station().stand.as_ref().is_some_and(|id| {
            (self.stands.motions.get(id)).is_some_and(|m| m.set_up_moved())
                && stand_turn::unready(id)
        })
    }

    /// Whether the station's stand is set up, so it turns to a position
    /// picked on the card (Hugh 211 on #3504): as listed, and still, for
    /// Set Up opened since may have left it not set up (Vernon 415).
    pub(super) fn stand_turns_picks(&self) -> bool {
        (self.station().stand.as_ref()).is_some_and(|id| {
            self.found_stand(id).is_some_and(|s| s.set_up) && !stand_turn::unready(id)
        })
    }

    /// Whether the card names no position: its stand's isn't known. As
    /// last followed ([`Self::follow_not_known`]).
    pub(super) fn position_not_known(&self) -> bool {
        self.bench.test.not_known && self.position_editable()
    }

    /// Whether the station's stand is set up to turn to picks and hasn't
    /// got anywhere known yet, its first turn under way or not.
    pub(super) fn stand_lost(&self) -> bool {
        let id = self.station().stand.as_ref();
        let motion = id.and_then(|id| self.stands.motions.get(id));
        self.stand_turns_picks() && motion.is_none_or(|m| m.lost())
    }

    /// Whether the E-STOP holds the station's stand part way through a
    /// turn: until All Clear it is nowhere the card could name.
    pub(super) fn held_part_way(&self) -> bool {
        let id = self.station().stand.as_ref();
        self.held_here()
            && id.is_some_and(|id| self.stands.motions.get(id).is_some_and(|m| m.turning()))
    }

    /// Whether the station's stand is held where nobody knows, as once
    /// Stop Plan ended the turn the E-STOP had stopped part way: a test or
    /// plan started since names no position either, until its turn (#3854).
    fn held_lost(&self) -> bool {
        !self.opened_position()
            && self.stand_doing() == Some(position_card::StandDoing::EStopped)
            && self.stand_lost()
    }

    /// Whether a test's stand was read away from the position it holds the
    /// watch in (#3708), which the test's next turn makes good.
    fn knocked(&self) -> bool {
        let id = self.station().stand.as_ref();
        let to = id.and_then(|id| self.stands.motions.get(id)?.last_stop());
        !self.position_editable()
            && self.stand_doing() == Some(position_card::StandDoing::NotKnown)
            && to == Some(self.shown_position().core().into())
    }

    /// Whether the stand of the Power Reserve run under way failed: the run
    /// listens on, the watch where the stand stopped, wherever that is, as
    /// the strip has it (#3761).
    fn run_lost(&self) -> bool {
        let run = self.bench.test.reserve.as_ref().filter(|t| t.running());
        run.and_then(|t| t.cycle.as_ref()?.lost_s()).is_some()
    }

    /// Whether the card names none: its stand's isn't known or was knocked
    /// from it in a test, the E-STOP stopped it part way, the app asks
    /// whether it matches its drawing (#3992), or the take opened never was in one
    /// ([`Self::opened_not_known`]) or is a run whose results can't be read.
    pub(super) fn names_no_position(&self) -> bool {
        self.position_not_known()
            || self.held_part_way()
            || self.held_lost()
            || self.stand_asks() && !self.opened_position()
            || self.knocked()
            || self.run_lost()
            || self.bench.test.reserve_unread
            || !self.bench.session.mic() && self.bench.session.unplaced()
    }

    /// A take opened that is masked from end to end and `unnamed` in its
    /// session file, as one stopped before its stand's first turn is kept:
    /// it names no position here either, until some of it is unmasked.
    pub(super) fn opened_not_known(&mut self, unnamed: bool) {
        let end = self.heard_now().unwrap_or(f64::INFINITY);
        let masked = &self.bench.take.masked;
        let all = masked.iter().any(|m| m.0 <= 0.0 && m.1 >= end - 0.1);
        self.bench.session.set_unplaced(unnamed && all);
    }

    /// The card's position by name; never one nobody knows it is in.
    pub(super) fn known_position_name(&self) -> &'static str {
        match self.names_no_position() {
            true => words::PICKER,
            false => self.watch_at().name_in(self.position_names),
        }
    }

    /// Where the card has the watch: the position shown, or where a test's
    /// stand turns it ([`Self::test_turns_to`]).
    pub(super) fn watch_at(&self) -> Position {
        self.test_turns_to()
            .unwrap_or_else(|| self.shown_position())
    }

    /// Where a test's stand turns the watch to, or has arrived while the
    /// sound still comes from the position before (Walter 299 on #3710):
    /// named as a pick is. None while it turns nothing.
    pub(super) fn test_turns_to(&self) -> Option<Position> {
        if self.position_editable() || self.opened_position() {
            return None;
        }
        let motion = self.stands.motions.get(self.station().stand.as_ref()?)?;
        let to = motion.last_stop().filter(|_| motion.moving())?;
        Position::of_core(to.key()?)
    }

    /// Each frame: whether the stand's position is known, and a take
    /// listening while it isn't masked from now on.
    pub(super) fn follow_not_known(&mut self) {
        self.not_known_from(self.heard_now().unwrap_or(0.0));
    }

    /// [`Self::follow_not_known`], what is heard masked from `from` on.
    pub(super) fn not_known_from(&mut self, from: f64) {
        self.bench.test.not_known = self.stand_not_known();
        if self.running() && self.not_known_open().is_none() {
            self.open_not_known(from);
        }
    }

    /// A take starts: not known where the stand is, it is masked from its
    /// start, before its recording is named.
    pub(super) fn take_starts(&mut self) {
        self.stand_watch_starts();
        self.list_stands();
        self.bench.test.not_known = self.stand_not_known();
        self.open_not_known(self.heard_now().unwrap_or(0.0));
    }

    /// The take is masked from `from` on, where its stand's position isn't
    /// known and nothing else has the stand.
    fn open_not_known(&mut self, from: f64) {
        // A look or Find on the Stations page changes nothing here: the
        // position isn't known all the same. A pick's turn under way, held
        // or not, says where the take will be.
        let free = self.stands.setup.is_none()
            && !self.plan_running()
            && self.stands.hold.is_none()
            && self.bench.test.card_turn.is_none()
            && self.bench.test.e_stop_from.is_none();
        if !self.bench.test.not_known || !free {
            return;
        }
        self.starts_not_known(from);
    }

    /// A take whose run ended at `now` with its stand never at its first
    /// position: masked whole, and kept in no position.
    pub(super) fn never_arrived(&mut self, now: f64) {
        self.starts_not_known(0.0);
        if let Some(n) = self.bench.take.not_known.as_mut() {
            n.to = now;
        }
        self.set_masked(self.bench.take.masked.clone());
    }

    /// The stretch not known opens at `from`.
    fn starts_not_known(&mut self, from: f64) {
        self.bench.take.not_known = Some(NotKnown {
            from,
            to: from,
            open: true,
            named: false,
        });
        // Its own file says so at once, for a take a crash cuts off.
        let at = self.bench.session.audio_of(from);
        let r = self.bench.session.recorder.as_mut();
        if let Some(Err(e)) = at.zip(r).map(|(at, r)| r.not_known_from(at)) {
            self.session_write_failed(&e);
        }
        self.bench.session.set_unplaced(self.never_placed());
        self.mask_engine();
    }

    /// Where the stretch still not known began.
    pub(super) fn not_known_open(&self) -> Option<f64> {
        (self.bench.take.not_known).and_then(|n| n.open.then_some(n.from))
    }

    /// Whether the take on show has been in no position anybody knows, so
    /// it names none.
    pub(super) fn never_placed(&self) -> bool {
        (self.bench.take.not_known).is_some_and(|n| n.open && n.from == 0.0 && !n.named)
    }

    /// Whether the take's files name no position: never placed, or a run's
    /// whose stand hasn't reached its first one yet (#3876).
    fn unnamed(&self) -> bool {
        self.never_placed() || self.reserve_first_turning()
    }

    /// The take's position as its files name it: none while in none.
    pub(super) fn position_code(&self) -> String {
        match self.unnamed() {
            true => String::new(),
            false => self.bench.take.position.code().into(),
        }
    }

    /// The position a problem report names: none for a run whose results
    /// can't be read either (Norm 268 on #3886).
    pub(super) fn reported_position(&self) -> String {
        match self.bench.test.reserve_unread {
            true => String::new(),
            false => self.position_code(),
        }
    }

    /// The position's code `code` in a saved take's list: none where the
    /// take names none. The time before a take's first pick turned the
    /// stand is masked, and goes with that pick.
    pub(super) fn listed_code(&self, code: String) -> Option<String> {
        match code.is_empty() {
            _ if self.reserve_first_turning() => None,
            false => Some(code),
            true if self.never_placed() => None,
            true => {
                let first = (self.bench.session).position_spans(self.bench.take.position);
                first.first().map(|s| s.2.code().to_string())
            }
        }
    }

    /// The first position picked for a take never placed: the take is in
    /// `pos` from its start, as what came before the turn is masked. Its
    /// recording notes when. False for any other pick.
    pub(super) fn first_placed(&mut self, pos: Position) -> bool {
        if !self.never_placed() || !self.running() {
            return false;
        }
        self.bench.take.position = pos;
        if let Some(l) = self.bench.recording.live.as_mut() {
            l.new_stretch();
        }
        self.bench.take.rev.breaks += 1;
        true
    }

    /// The watch is where the card says from `now` on: what was heard
    /// while that wasn't known ends here, masked. Where it began, if it
    /// was open.
    pub(super) fn now_known(&mut self, now: Option<f64>) -> Option<f64> {
        let now = now.filter(|_| self.running())?;
        let n = self.bench.take.not_known.as_mut().filter(|n| n.open)?;
        (n.to, n.open) = (now, false);
        let from = n.from;
        self.bench.session.set_unplaced(false);
        // Masks the stretch, and takes the engine's open mask off.
        self.set_masked(self.bench.take.masked.clone());
        self.note_settings();
        Some(from)
    }

    /// Listening stops while the position isn't known: what was heard so
    /// far is masked, so a save leaves it out.
    pub(super) fn close_not_known(&mut self) {
        let now = self.heard_now();
        if let (Some(n), Some(now)) = (self.bench.take.not_known.as_mut(), now) {
            if n.open {
                n.to = now;
                self.set_masked(self.bench.take.masked.clone());
            }
        }
    }

    /// The stretch not known as the strip hatches it, `now` heard.
    pub(super) fn not_known_span(&self, now: Option<f64>) -> Option<(f64, f64)> {
        let n = self.bench.take.not_known?;
        let to = now.filter(|_| n.open).unwrap_or(n.to);
        (to > n.from).then_some((n.from, to))
    }

    /// [`Self::not_known_span`], or a run's so far while its stand asks
    /// before its first turn ([`Self::reserve_first_asks`]): words alone,
    /// so no file has it (Norm 263 on #3714).
    pub(super) fn not_known_shown(&self) -> Option<(f64, f64)> {
        let now = self.heard_now();
        let asks = || now.filter(|_| self.reserve_first_asks());
        self.not_known_span(now)
            .or_else(|| asks().map(|now| (0.0, now)))
    }

    /// Whether the moment the cards show was heard before the stand's
    /// position was known.
    pub(super) fn cards_not_known(&self) -> bool {
        self.not_known_shown()
            .is_some_and(|s| timegrapher_core::session::in_mask(&[s], self.strip_end_s()))
    }

    /// A test begins on the take just started: it says where the watch is
    /// from here, turned there by the stand.
    pub(super) fn test_places(&mut self) {
        if self.bench.take.not_known.take().is_none() {
            return;
        }
        self.bench.test.not_known = false;
        self.bench.session.set_unplaced(false);
        self.mask_engine();
        let code = self.bench.take.position.code();
        if let Some(Err(e)) = (self.bench.session.recorder.as_mut()).map(|r| r.moved_to(code)) {
            self.session_write_failed(&e);
        }
        self.note_settings();
    }

    /// Why Start Test can't start `kind`, which stays in the position the
    /// card names, when it names none.
    pub(super) fn not_known_start(&self, kind: Option<NewTake>) -> Option<String> {
        let stays = match kind {
            Some(NewTake::Complication) => true,
            Some(NewTake::PowerReserve) => {
                self.bench.test.reserve_positions == RunDownPositions::Current
            }
            _ => false,
        };
        let why = match self.stand_turns_picks() {
            true => words::PICKER_HOVER,
            false => words::BY_HAND,
        };
        (stays && self.position_not_known()).then(|| why.into())
    }
}

#[cfg(test)]
#[path = "not_known_tests.rs"]
pub(in crate::app) mod tests;
