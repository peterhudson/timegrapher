//! A session's life: listening, paused, the positions the watch was put
//! in, the settling after each move, and what has been saved. The app asks
//! the session to act and draws what it says; the stretches, the settling,
//! the unsaved sound and the saved take's position ranges are all worked
//! out from its events and recording timeline.
//!
//! Event times are the session's seconds, the clock the strip and the
//! charts run on (it counts pauses). A move also keeps the seconds of
//! saved sound at that moment. Pause and resume anchors map elapsed
//! seconds to saved sound, which leaves pauses out, for `session.toml`.
//!
//! What each state allows ([`Session::allows`]):
//!
//! | State          | Pause | Resume | Move | Save | Stop |
//! |----------------|-------|--------|------|------|------|
//! | Idle           |       |        |      |      |      |
//! | Listening      | yes   |        | yes  | yes  | yes  |
//! | Paused         |       | yes    | yes  | yes  |      |
//! | Replaying      |       |        | yes  |      | yes  |
//! | ReplayStopped  |       |        |      |      |      |
//! | Analysing      |       |        |      |      | yes  |
//! | Analysed       |       |        |      |      |      |
//!
//! Listen, Open and New Session are allowed in every state: each stops
//! what is under way first. Replaying and ReplayStopped are reached only
//! from tests, which play a recording through as if live. Save needs the sound kept as well. A recording
//! fault overrides Resume, Move and Save until the recorder is released; its
//! files are retained for manual recovery rather than treated as a valid take.

use crate::app::Position;
use crate::strip::showing;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;
use timegrapher_core::recorder::{is_another_take, sound_not_in, NotIn, Recorder};
use timegrapher_core::take_context::{stretches_of, Stretches};

/// Where an opened take's last position stops being read, as its session
/// file ends it (core `take::read_to`), none where it runs to the end of
/// the sound; and the stretches painted after that, which are read (one
/// painted to the newest beat ends at infinity). What lies after the end
/// and isn't painted is in no position (#2975).
pub type Ends = (Option<f64>, Vec<(f64, f64)>);

/// A layer of positions: the changes, oldest first, and the settling.
pub type Layer = (Vec<(f64, Position)>, Vec<(f64, f64)>);

/// A stretch in one position as a session file lists it: start, end and
/// the position's code.
pub type Range = (Option<f64>, Option<f64>, String);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The watch is in `pos` from `at_s`; `audio_s` is the saved sound's
    /// length then, when the session is being kept.
    Position {
        at_s: f64,
        audio_s: Option<f64>,
        pos: Position,
    },
    /// The watch settling after a move: nothing is read from `from_s` to
    /// `to_s`.
    Settle { from_s: f64, to_s: f64 },
    /// A copy of the sound up to `through_s` seconds of it was saved in
    /// `to`.
    Saved { through_s: f64, to: PathBuf },
}

/// User-controlled inputs to saved metadata. Audio-derived duration, detected
/// Auto BPH and headline readings are deliberately absent: this tracks edits,
/// not byte equality with a snapshot taken before more sound arrived.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub watch: String,
    pub calibre: String,
    pub position: String,
    pub bph: Option<u32>,
    pub lift_deg: f64,
    pub lift_known: bool,
    pub escapement: Option<timegrapher_core::escapement::Escapement>,
    pub wheels: std::collections::BTreeMap<String, f64>,
    pub guided_ranges: Vec<(Position, f64, f64)>,
    pub guided_wind_h: Option<f64>,
    pub full_wind: Option<crate::guided::FullWind>,
    /// Stretches masked out on the strip, in the session's seconds.
    pub masked: Vec<(f64, f64)>,
}

/// The metadata inputs captured before a save transaction begins.
pub struct MetadataSnapshot {
    key: Metadata,
    events: Vec<Event>,
    notes_revision: u64,
}

/// A recording whose last write/close may be incomplete. Keep its files for
/// manual recovery; it cannot safely resume or replace a known-good saved take.
#[derive(Debug, Clone)]
pub struct RecordingFault {
    pub reason: String,
    pub recovery_dir: PathBuf,
    /// The take in its own folder already, and how many seconds of the
    /// sound it holds, when the recording failed (#3868).
    pub saved: Option<(f64, PathBuf)>,
    /// The seconds after those, only in `recovery_dir`, as the next start
    /// measures them there.
    pub only_here_s: f64,
    pub marker_error: Option<String>,
}

impl RecordingFault {
    pub fn description(&self) -> String {
        let mut text = match &self.saved {
            Some((through_s, take)) => format!(
                "Recording stopped: {}. The take is saved up to {} in {}. It can't go on.",
                self.reason,
                timegrapher_core::take_length::length_text(*through_s),
                take.display()
            ),
            None => format!(
                "Recording stopped: {}. Remaining files may be incomplete and need manual recovery: {}. \
                 This session cannot Resume or Save. New Session or quitting leaves these files on disk.",
                self.reason, self.recovery_dir.display()
            ),
        };
        if self.saved.is_some() && more_than_seconds(self.only_here_s) {
            text.push_str(&format!(
                " The last {} are kept apart, and offered at the next start.",
                timegrapher_core::take_length::length_text(self.only_here_s)
            ));
        }
        if let (None, Some(error)) = (&self.saved, &self.marker_error) {
            text.push_str(&format!(
                " Couldn't write the recording-error marker: {error}."
            ));
        }
        text
    }
}

/// An unsaved Quick Listen longer than this, seconds, is asked about before
/// it is thrown away; a shorter one goes without a question (#4788).
pub const QUICK_ASKS_S: f64 = 300.0;

/// Whether `unsaved_s` is more than the last seconds, which go unasked.
pub fn more_than_seconds(unsaved_s: f64) -> bool {
    unsaved_s > 5.0
}

/// Where a session is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum State {
    /// Nothing heard yet, or a new session.
    #[default]
    Idle,
    /// Listening to the microphone.
    Listening,
    /// A microphone session let go for now, since then: it can carry on
    /// or be saved.
    Paused { since: Instant },
    /// A recording played through at its own pace. The app offers no
    /// replay; tests use one to feed the live path from a file.
    #[cfg_attr(not(test), allow(dead_code))]
    Replaying,
    /// A replay at its end, or stopped.
    ReplayStopped,
    /// A recording or a take being analysed whole.
    Analysing,
    /// A recording or a take analysed whole.
    Analysed,
}

/// The actions whose state matters; see the module's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Move,
    Save,
    Stop,
}

/// An action the session's state doesn't allow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Refused {
    pub action: Action,
    pub state: State,
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} isn't possible while {:?}", self.action, self.state)
    }
}

/// An elapsed-time boundary, anchored to the actual recorded sample count.
struct AudioAnchor {
    at_s: f64,
    audio_s: f64,
    advancing: bool,
}

/// The shortest stretch in one position a change can be dragged to leave.
pub const MIN_STRETCH_S: f64 = 0.5;

#[derive(Default)]
pub struct Session {
    state: State,
    /// The sound kept as it comes in, for saving.
    pub recorder: Option<Recorder>,
    /// Moved while paused: the settling starts on Resume.
    settle_pending: bool,
    /// The end of the settling under way, when the readings start afresh.
    settle_to: Option<f64>,
    /// How long the watch settles after every change of position: the
    /// Positions Test pane's Settle, for free takes and guided tests alike.
    /// The one record of it (#1988): the strip, the cards, each guided
    /// test as it starts and the saved Settings all read it here.
    settle_s: Option<f64>,
    /// The Settle an opened take came with ([`Session::load_turns`]),
    /// until Settle is set on it.
    opened_settle_s: Option<f64>,
    /// An opened take's length, seconds: a settling it ends in was cut
    /// short there.
    opened_s: Option<f64>,
    /// What an opened take had masked: a settling that began with one, the
    /// stand's turn, is counted from its end ([`settled_after`]).
    turns: Vec<(f64, f64)>,
    events: Vec<Event>,
    /// The positions and settling as recorded, kept under what the
    /// Position Brush painted over them, and under a settling that a
    /// dragged change cuts short or an entry's end parts (#4378): `None`
    /// while they are the positions and settling in `events`.
    recorded: Option<Vec<Event>>,
    /// Where an opened take's sound runs from one entry of its session file
    /// into one that says something else, such as another wind: Save keeps
    /// them apart, so painting does too, one position or not.
    joins: Vec<f64>,
    /// Where an opened take's positions stop being read ([`Ends`]).
    ends: Ends,
    audio_timeline: Vec<AudioAnchor>,
    saved_metadata: Option<MetadataSnapshot>,
    notes_revision: u64,
    recording_fault: Option<RecordingFault>,
    /// Loaded history is immutable while replaying; position choices filter it.
    imported_context: bool,
    /// Listening with nobody knowing which position the watch is in
    /// (#3449): no stretch is in one.
    unplaced: bool,
    /// Each guided test's stretch of the session, start and end seconds:
    /// a changed Settle never redraws the settling in one (#1956).
    tests: Vec<(f64, f64)>,
    /// When listening last started again after a pause or a break, audio
    /// seconds (Stop With No Beat counts its silence from there, #1934).
    resumed_s: Option<f64>,
}

impl Session {
    /// Forget everything but the recorder, which the caller discards or
    /// keeps.
    pub fn clear(&mut self) {
        // Clearing views cannot make a damaged recorder usable again. Only
        // releasing that recorder (discard_recording) resets its fault.
        if self.recorder.is_none() {
            self.recording_fault = None;
        }
        self.state = State::Idle;
        self.imported_context = false;
        self.unplaced = false;
        self.settle_pending = false;
        self.settle_to = None;
        self.opened_settle_s = None;
        self.opened_s = None;
        self.turns.clear();
        self.events.clear();
        self.recorded = None;
        self.joins.clear();
        self.ends = Ends::default();
        self.audio_timeline.clear();
        self.saved_metadata = None;
        self.notes_revision = 0;
        self.tests.clear();
        self.resumed_s = None;
    }

    /// When listening last started again after a pause or a break, audio
    /// seconds; `None` before any in this session.
    pub fn resumed_s(&self) -> Option<f64> {
        self.resumed_s
    }

    /// A guided test runs from `from` to `to`, seconds of the session: one
    /// already noted from `from` grows to `to`.
    pub fn note_test(&mut self, from: f64, to: f64) {
        match self.tests.iter_mut().find(|t| t.0 == from) {
            Some(t) => t.1 = to,
            None => self.tests.push((from, to)),
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Whether `action` is allowed now.
    pub fn allows(&self, action: Action) -> bool {
        if self.recording_fault.is_some()
            && matches!(action, Action::Resume | Action::Save | Action::Move)
        {
            return false;
        }
        use State::*;
        match action {
            Action::Pause => self.state == Listening,
            Action::Resume => matches!(self.state, Paused { .. }),
            Action::Move => {
                matches!(self.state, Listening | Paused { .. } | Replaying)
                    && !self.has_replay_context()
            }
            Action::Save => {
                matches!(self.state, Listening | Paused { .. }) && self.recorder.is_some()
            }
            Action::Stop => matches!(self.state, Listening | Replaying | Analysing),
        }
    }

    fn check(&self, action: Action) -> Result<(), Refused> {
        if self.allows(action) {
            Ok(())
        } else {
            Err(Refused {
                action,
                state: self.state,
            })
        }
    }

    /// A microphone session, which can be paused and carried on; a
    /// recording opened is not one.
    pub fn mic(&self) -> bool {
        matches!(self.state, State::Listening | State::Paused { .. })
    }

    pub fn paused(&self) -> bool {
        matches!(self.state, State::Paused { .. })
    }

    /// A new microphone session is listening (after [`Session::clear`]).
    pub fn listen(&mut self) {
        self.state = State::Listening;
    }

    /// A recording is playing through (tests only; see `State::Replaying`).
    #[cfg(test)]
    pub fn replay(&mut self) {
        self.state = State::Replaying;
    }

    /// A recording or take is being analysed whole.
    pub fn analyse(&mut self) {
        self.state = State::Analysing;
    }

    /// The analysis is done (from a file, or a log read back).
    pub fn analysed(&mut self) {
        self.state = State::Analysed;
    }

    /// Stop what is under way: a microphone session pauses, a replay or
    /// an analysis stops where it is.
    pub fn stop(&mut self, now: f64) -> Result<io::Result<()>, Refused> {
        self.check(Action::Stop)?;
        match self.state {
            State::Listening => return self.pause(now),
            State::Replaying => self.state = State::ReplayStopped,
            _ => self.state = State::Idle,
        }
        Ok(Ok(()))
    }

    /// Paused now (the microphone let go). The inner error is the
    /// recorder's, when it couldn't close the stretch.
    pub fn pause(&mut self, now: f64) -> Result<io::Result<()>, Refused> {
        self.pause_with(now, Recorder::pause)
    }

    /// [`Session::pause`] where the input lost sound and listening runs
    /// on: the recorder keeps writing the same file (#2605).
    pub fn pause_here(&mut self, now: f64) -> Result<io::Result<()>, Refused> {
        self.pause_with(now, Recorder::pause_here)
    }

    fn pause_with(
        &mut self,
        now: f64,
        pause: fn(&mut Recorder) -> io::Result<()>,
    ) -> Result<io::Result<()>, Refused> {
        self.check(Action::Pause)?;
        self.anchor_audio(now, false);
        self.state = State::Paused {
            since: Instant::now(),
        };
        Ok(self.recorder.as_mut().map_or(Ok(()), pause))
    }

    /// Carrying on at `device`: the seconds the pause lasted, for the
    /// session's clock.
    pub fn resume(&mut self, device: &str) -> Result<f64, Refused> {
        self.check(Action::Resume)?;
        let State::Paused { since } = self.state else {
            unreachable!("checked")
        };
        self.state = State::Listening;
        // The recorder starts a break, on this input.
        if let Some(r) = self.recorder.as_mut() {
            r.resume(device);
        }
        Ok(since.elapsed().as_secs_f64())
    }

    /// After [`Session::resume`] has moved the session's clock on to `now`:
    /// anchor the recording timeline and start any settling left waiting.
    pub fn resumed_at(&mut self, now: f64) {
        self.resumed_s = Some(now);
        self.anchor_audio(now, true);
        if self.settle_pending {
            self.start_settle(now);
        }
    }

    fn anchor_audio(&mut self, at_s: f64, advancing: bool) {
        let Some(r) = self.recorder.as_ref() else {
            return;
        };
        // A zero-length pause/resume has one boundary; the latest state wins.
        if self.audio_timeline.last().is_some_and(|a| a.at_s == at_s) {
            self.audio_timeline.pop();
        }
        self.audio_timeline.push(AudioAnchor {
            at_s,
            audio_s: r.duration_s(),
            advancing,
        });
    }

    /// For a test: as if in `state`.
    #[cfg(test)]
    pub fn set_state(&mut self, state: State) {
        self.state = state;
    }

    /// The watch put in `pos` at `at` (it was in `old`), while listening,
    /// replaying or paused.
    pub fn move_to(&mut self, at: f64, old: Position, pos: Position) -> Result<(), Refused> {
        self.check(Action::Move)?;
        let audio = (
            self.recorder.as_ref().map(|_| 0.0),
            self.recorder.as_ref().map(Recorder::duration_s),
        );
        record_move(&mut self.events, at, audio, old, pos);
        // A move is recorded under any painting, too.
        if let Some(r) = self.recorded.as_mut() {
            record_move(r, at, audio, old, pos);
        }
        // The watch settles in its new position, from now while
        // listening, else from Resume.
        if self.paused() {
            self.settle_pending = true;
        } else {
            self.start_settle(at);
        }
        Ok(())
    }

    /// The moves from `at_s` on (`audio_s` in the saved sound) never came
    /// about, the watch still in `was`: they go, with their settling, from
    /// the take and from its recording's file (#3515).
    pub fn take_back_moves(
        &mut self,
        (at_s, audio_s): (f64, f64),
        was: Position,
    ) -> io::Result<()> {
        let gone = |e: &Event| matches!(e, Event::Position { at_s: t, .. } if *t >= at_s);
        for events in std::iter::once(&mut self.events).chain(self.recorded.as_mut()) {
            events.retain(|e| !gone(e));
        }
        self.unsettle(at_s, f64::INFINITY);
        let code = if self.unplaced { "" } else { was.code() };
        match self.recorder.as_mut() {
            Some(r) => r.never_moved(audio_s, code),
            None => Ok(()),
        }
    }

    /// The settling under way goes on past `t`, however short the Settle:
    /// a stand still turning the watch (#3237, Norm 230). Run out by `t`,
    /// it is drawn out a Settle more (never open-ended: its end is
    /// written), and the next [`Session::start_settle`] cuts it there.
    /// Whether it was drawn out.
    pub fn settle_through(&mut self, t: f64) -> bool {
        let to = t + self.settle_len();
        let through = |events: &mut Vec<Event>| {
            let last = events.iter_mut().rev().find_map(|e| match e {
                Event::Settle { to_s, .. } => Some(to_s),
                _ => None,
            });
            match last.filter(|to_s| **to_s <= t) {
                Some(to_s) => {
                    *to_s = to;
                    true
                }
                None => false,
            }
        };
        let drawn = through(&mut self.events);
        if let Some(r) = self.recorded.as_mut() {
            through(r);
        }
        if drawn {
            self.settle_to = Some(to);
        }
        drawn
    }

    /// A stand that began turning the watch at `from` got there at `at`:
    /// the settling marked since `from` goes, the turn being masked
    /// instead, and the watch settles from `at` (#3265).
    pub fn settle_after_turn(&mut self, from: f64, at: f64) {
        self.unsettle(from, at);
        self.start_settle(at);
    }

    /// The settling marked from `from` up to `at` goes: a stretch masked
    /// instead, a turn's or an E-STOP's hold, needs none of its own, and
    /// one left after a hold the take stopped in would make the time read
    /// before it the position's settling (#3305).
    pub fn unsettle(&mut self, from: f64, at: f64) {
        let gone =
            |e: &Event| matches!(e, Event::Settle { from_s, .. } if (from..at).contains(from_s));
        self.events.retain(|e| !gone(e));
        if let Some(r) = self.recorded.as_mut() {
            r.retain(|e| !gone(e));
        }
        // The settling under way went with it: none is under way now
        // (Vernon 379 on #3328).
        if self
            .settle_to
            .is_some_and(|t| !self.settles().iter().any(|s| s.1 == t))
        {
            self.settle_to = None;
        }
    }

    /// Start the settling at `t`.
    pub fn start_settle(&mut self, t: f64) {
        self.settle_pending = false;
        let len = self.settle_len();
        record_settle(&mut self.events, t, len);
        if let Some(r) = self.recorded.as_mut() {
            record_settle(r, t, len);
        }
        self.settle_to = Some(t + len);
    }

    /// Set how long the watch settles after a change of position, from the
    /// next change on.
    pub fn set_settle_s(&mut self, s: f64) {
        self.settle_s = Some(s);
    }

    /// Settle set to `s` on the Positions Test pane: from the next change
    /// on, and every settling already marked redrawn to it, each still
    /// ending by the next change of position. A guided test's settling
    /// stays as the test read it: its table is fixed (#1956).
    pub fn resettle(&mut self, s: f64) {
        self.set_settle_s(s);
        self.keep_settle_reset();
        let turns = &self.turns;
        let under_way = self.settle_to.is_some();
        let tests = self.tests.clone();
        match self.recorded.as_mut() {
            Some(r) => {
                redraw_settles(r, s, &tests, turns, false);
                self.compose();
            }
            None => redraw_settles(&mut self.events, s, &tests, turns, true),
        }
        // A settling under way ends where its band now does.
        if under_way {
            self.settle_to = self.settles().last().map(|x| x.1);
        }
    }

    /// How long the watch settles after a change of position.
    pub fn settle_len(&self) -> f64 {
        self.settle_s.unwrap_or(crate::guided::SETTLE_S)
    }

    /// The settling the positions on show were read with, for the Settle
    /// field: an opened take's own, never the app's setting (Hugh 215 on
    /// #2263), else [`Session::settle_len`].
    pub fn settle_read(&self) -> f64 {
        self.opened_settle_s.unwrap_or_else(|| self.settle_len())
    }

    /// The Settle set on an opened take since it opened, to be saved with
    /// its positions.
    pub fn settle_reset(&self) -> Option<f64> {
        let set = self.opened_s.is_some() && self.opened_settle_s.is_none();
        (set && !self.settles().is_empty()).then(|| self.settle_len())
    }

    /// An opened take's Settle is the one set since it opened
    /// ([`Session::settle_reset`]), not the one it came with.
    pub fn keep_settle_reset(&mut self) {
        self.opened_settle_s = None;
    }

    /// While listening at `now`: `Some(true)` while settling (read
    /// nothing), `Some(false)` once, as it ends (start the readings
    /// afresh), `None` otherwise.
    pub fn settling_now(&mut self, now: f64) -> Option<bool> {
        let end = self.settle_to?;
        if now < end {
            return Some(true);
        }
        self.settle_to = None;
        Some(false)
    }

    /// The end of the settling under way.
    #[cfg(test)]
    pub fn settle_to(&self) -> Option<f64> {
        self.settle_to
    }

    /// Whether `t` falls in a settling after a move.
    pub fn settling_at(&self, t: f64) -> bool {
        settling_in(&self.settles(), t)
    }

    /// Seconds of settling still to come at `t`. In one cut short, by the
    /// next move or the end of an opened take, to where it would have
    /// ended, as it was counted then (#3889); a guided test's to its end.
    pub fn settling_left(&self, t: f64) -> Option<f64> {
        let settles = self.settles();
        let &(from, to) = settles.iter().find(|s| t >= s.0 && t < s.1)?;
        let in_test = self.tests.iter().any(|&(a, b)| from >= a && from < b);
        let end = if !in_test && self.cut_short(to, &self.stretches(), &settles) {
            to.max(settled_after(from, &self.turns) + self.settle_read())
        } else {
            to
        };
        Some(end - t)
    }

    /// Whether the one of `settles` that ends at `to` ended there because
    /// the watch was moved, by hand or by a stand (`changes`), or the take
    /// stopped.
    fn cut_short(&self, to: f64, changes: &[(f64, Position)], settles: &[(f64, f64)]) -> bool {
        changes.iter().any(|c| same_time(c.0, to))
            || settles.iter().any(|s| same_time(s.0, to))
            || self
                .opened_s
                .is_some_and(|end| to >= end || same_time(to, end))
    }

    /// Where the watch was put in a new position: the time and the
    /// position from then on, oldest first. Empty while it has stayed put.
    pub fn stretches(&self) -> Vec<(f64, Position)> {
        changes_in(&self.events)
    }

    /// The changes of position: the time and the position from then on,
    /// oldest first, the first at the start; one while the watch stayed
    /// put in `now`.
    fn changes(&self, now: Position) -> Vec<(f64, Position)> {
        let s = self.stretches();
        if s.is_empty() {
            vec![(0.0, now)]
        } else {
            s
        }
    }

    /// Paint the stretch from `from` to `to` as position `pos`, the watch
    /// being in `now` and the take reaching `end`: what the Position Brush
    /// does. What came after `to` carries on there, unless the stretch
    /// runs to the end, which puts the watch in `pos` from then on.
    /// Painting is a correction, so it starts no settling; a change painted
    /// over goes with its settling, and one painted from inside a settling
    /// cuts it short. What was recorded stays underneath, for
    /// [`Session::remove_painting`]. Returns the position at the end.
    pub fn paint(
        &mut self,
        from: f64,
        to: f64,
        pos: Position,
        now: Position,
        end: f64,
    ) -> Position {
        self.keep_recorded(now);
        let old = self.changes(now);
        let at = |t: f64| position_at(&old, t);
        let from = from.max(0.0);
        let to_end = to >= end - 1e-6;
        if let (Some(e), read) = &mut self.ends {
            let to = if to_end { f64::INFINITY } else { to };
            if to > *e {
                read.push((from.max(*e), to));
            }
        }
        let after = at(to);
        let mut new: Vec<(f64, Position)> = old
            .iter()
            .copied()
            .filter(|c| c.0 < from || !to_end && c.0 > to)
            .collect();
        new.push((from, pos));
        if !to_end {
            new.push((to, after));
        }
        self.set_changes(new, end)
    }

    /// Move the change of position at `was` to `to`, between the changes
    /// either side of it, its settling with it; the take reaches `end`.
    /// Returns the position at the end.
    pub fn move_change(&mut self, was: f64, to: f64, now: Position, end: f64) -> Position {
        let mut old = self.changes(now);
        // A join that changes no position is no neighbour.
        old.dedup_by(|b, a| a.1 == b.1 && self.joins.iter().any(|&j| same_time(j, b.0)));
        let Some(i) = (1..old.len()).find(|&i| same_time(old[i].0, was)) else {
            return old.last().map_or(now, |c| c.1);
        };
        self.keep_recorded(now);
        // Short of where its own stretch stops being read.
        let end = (self.unread().iter())
            .find(|u| u.0 > old[i].0)
            .map_or(end, |u| end.min(u.0 - MIN_STRETCH_S));
        let recorded = changes_in(self.recorded.as_deref().unwrap_or_default());
        // A recorded change moves in both layers, so it stays short of the
        // recorded changes either side as well.
        let j = (1..recorded.len()).find(|&j| same_time(recorded[j].0, was));
        let mut lo = old[i - 1].0 + MIN_STRETCH_S;
        let mut hi = old.get(i + 1).map_or(end, |c| c.0 - MIN_STRETCH_S);
        if let Some(j) = j {
            lo = lo.max(recorded[j - 1].0 + MIN_STRETCH_S);
            hi = hi.min(recorded.get(j + 1).map_or(end, |c| c.0 - MIN_STRETCH_S));
        }
        if hi < lo {
            return old.last().map_or(now, |c| c.1);
        }
        let to = to.clamp(lo, hi);
        let shift = to - old[i].0;
        if j.is_some() {
            let audio = self.recorder.as_ref().and_then(|_| self.audio_of(to));
            for e in self.recorded.iter_mut().flatten() {
                match e {
                    Event::Position { at_s, audio_s, .. } if same_time(*at_s, was) => {
                        *at_s = to;
                        *audio_s = audio;
                    }
                    Event::Settle { from_s, to_s } if same_time(*from_s, was) => {
                        // Exactly where the change is: a last bit before
                        // it, the change would part the two (#4378).
                        *from_s = to;
                        *to_s += shift;
                    }
                    _ => {}
                }
            }
        }
        for t in self.ends.1.iter_mut().flat_map(|(a, b)| [a, b]) {
            if *t == old[i].0 {
                *t = to;
            }
        }
        let mut new = old;
        new[i].0 = to;
        self.set_changes(new, end)
    }

    /// Take the painting off the painted stretch over `t`, the watch being
    /// in `now` and the take reaching `end`: the positions recorded there
    /// come back, with their changes and settling. Returns the position at
    /// the end, or `None` where nothing painted shows at `t`.
    pub fn remove_painting(&mut self, t: f64, now: Position, end: f64) -> Option<Position> {
        let (from, to) = self
            .painted_spans(now)
            .into_iter()
            .find(|&(a, b, _)| t >= a && t < b)
            .map(|(a, b, _)| (a, b))?;
        let shown = self.changes(now);
        let recorded = changes_in(self.recorded.as_deref()?);
        let mut times: Vec<f64> = shown
            .iter()
            .chain(&recorded)
            .map(|c| c.0)
            .chain([from, to])
            .filter(|t| t.is_finite())
            .collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let new = times
            .into_iter()
            .map(|x| {
                let layer = if x >= from && x < to {
                    &recorded
                } else {
                    &shown
                };
                (x, position_at(layer, x))
            })
            .collect();
        self.ends.1 = (self.ends.1.iter())
            .flat_map(|&(a, b)| showing(a, b, std::iter::once((from, to))))
            .collect();
        Some(self.set_changes(new, end))
    }

    /// Where painting shows over what was recorded: start, end and the
    /// position painted, oldest first; a stretch painted to the end ends
    /// at infinity.
    pub fn painted_spans(&self, now: Position) -> Vec<(f64, f64, Position)> {
        let Some(r) = self.recorded.as_deref() else {
            return Vec::new();
        };
        let shown = self.changes(now);
        let recorded = changes_in(r);
        let mut times: Vec<f64> = shown.iter().chain(&recorded).map(|c| c.0).collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let mut spans: Vec<(f64, f64, Position)> = Vec::new();
        for (k, &a) in times.iter().enumerate() {
            let b = times.get(k + 1).copied().unwrap_or(f64::INFINITY);
            let p = position_at(&shown, a);
            if p == position_at(&recorded, a) {
                continue;
            }
            match spans.last_mut() {
                Some(last) if last.1 == a && last.2 == p => last.1 = b,
                _ => spans.push((a, b, p)),
            }
        }
        self.read_of(spans)
    }

    /// The positions and settling as recorded, under any painting: the
    /// changes and the settling, as [`Session::stretches`] and
    /// [`Session::settles`] give them; `None` while nothing painted shows.
    pub fn recorded(&self) -> Option<Layer> {
        self.under().filter(|_| self.painted())
    }

    /// What is kept under the positions and settling shown, painted or
    /// not: with it a settling a dragged change cut short is whole again
    /// once the change is dragged back (#4378).
    pub fn under(&self) -> Option<Layer> {
        let r = self.recorded.as_deref()?;
        Some((changes_in(r), settles_in(r)))
    }

    /// Whether other positions show than those recorded.
    fn painted(&self) -> bool {
        let recorded = self.recorded.as_deref().map(changes_in);
        recorded.is_some_and(|r| !same_positions(self.stretches(), r))
    }

    /// Before painting: what was recorded, kept to paint over, the watch
    /// being in `now`.
    fn keep_recorded(&mut self, now: Position) {
        if self.recorded.is_some() {
            return;
        }
        let mut r: Vec<Event> = self
            .events
            .iter()
            .filter(|e| matches!(e, Event::Position { .. } | Event::Settle { .. }))
            .cloned()
            .collect();
        if self.stretches().is_empty() {
            r.insert(
                0,
                Event::Position {
                    at_s: 0.0,
                    audio_s: self.recorder.as_ref().map(|_| 0.0),
                    pos: now,
                },
            );
        }
        self.recorded = Some(r);
    }

    /// The settling shown, from what was recorded: a recorded settling
    /// stays where the change that began it still shows and nothing is
    /// painted where it starts, cut short at the next change shown. Where
    /// the positions and settling shown are the recorded ones, nothing is
    /// kept under them.
    fn compose(&mut self) {
        let Some(r) = self.recorded.as_deref() else {
            return;
        };
        let shown = self.stretches();
        let recorded = changes_in(r);
        // Where the watch shows in another position than before.
        let moves: Vec<f64> = (shown.windows(2))
            .filter(|w| w[0].1 != w[1].1)
            .map(|w| w[1].0)
            .collect();
        let settles: Vec<(f64, f64)> = settles_in(r)
            .into_iter()
            .filter_map(|(a, b)| {
                let began = recorded.iter().rposition(|c| c.0 <= a + 1e-9);
                let kept = began.is_none_or(|j| {
                    j == 0
                        || recorded[j - 1].1 == recorded[j].1
                        || moves.iter().any(|&t| same_time(t, recorded[j].0))
                });
                let unpainted =
                    shown.is_empty() || position_at(&shown, a) == position_at(&recorded, a);
                let b = (moves.iter().copied())
                    .chain(recorded.iter().map(|c| c.0))
                    .filter(|&c| c > a + 1e-9)
                    .fold(b, f64::min);
                (kept && unpainted && b > a).then_some((a, b))
            })
            // In two where it runs over a join, one to each stretch.
            .flat_map(|(a, b)| {
                let mut at: Vec<f64> = (shown.iter().map(|c| c.0))
                    .filter(|&c| c > a && c < b)
                    .collect();
                at.insert(0, a);
                at.push(b);
                at.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
            })
            .collect();
        let back = shown == recorded && settles == settles_in(r);
        self.events.retain(|e| !matches!(e, Event::Settle { .. }));
        self.events.extend(
            settles
                .iter()
                .map(|&(from_s, to_s)| Event::Settle { from_s, to_s }),
        );
        if back {
            self.recorded = None;
        }
    }

    /// Make `changes` the positions shown over what was recorded, the take
    /// reaching `end`: a change to the position already in place goes, and
    /// the settling is what [`Session::compose`] keeps of the recorded
    /// settling. A stretch over one of the `joins` is cut there, and one
    /// recorded as begun again in the same position stays so where nothing
    /// is painted over it. Returns the position at the end.
    fn set_changes(&mut self, mut changes: Vec<(f64, Position)>, end: f64) -> Position {
        changes.sort_by(|a, b| a.0.total_cmp(&b.0));
        // No position begins in time not read.
        let unread = self.unread();
        changes.retain(|c| !unread.iter().any(|u| c.0 >= u.0 && c.0 < u.1));
        changes.dedup_by(|b, a| a.1 == b.1);
        let recorded = changes_in(self.recorded.as_deref().unwrap_or_default());
        let again = (recorded.windows(2))
            .filter(|w| w[0].1 == w[1].1 && position_at(&changes, w[1].0) == w[1].1)
            .map(|w| w[1].0);
        let cuts: Vec<f64> = self.joins.iter().copied().chain(again).collect();
        for t in cuts {
            if !changes.iter().any(|c| same_time(c.0, t)) {
                let i = changes.partition_point(|c| c.0 < t);
                changes.insert(i, (t, position_at(&changes, t)));
            }
        }
        let audio = |s: &Self, t: f64| s.recorder.as_ref().and_then(|_| s.audio_of(t));
        let positions: Vec<Event> = changes
            .iter()
            .map(|&(at_s, pos)| Event::Position {
                at_s,
                audio_s: audio(self, at_s),
                pos,
            })
            .collect();
        self.events.retain(|e| !matches!(e, Event::Position { .. }));
        self.events.extend(positions);
        self.compose();
        // A settling still under way at the end goes on; one painted over
        // ends.
        self.settle_to = self.settles().iter().map(|s| s.1).find(|&to| to > end);
        changes.last().map_or(Position::DialUp, |c| c.1)
    }

    /// The settling after each move: start and end, oldest first.
    pub fn settles(&self) -> Vec<(f64, f64)> {
        settles_in(&self.events)
    }

    /// The positions and settling a take's session file gives, for a
    /// recording opened.
    pub fn load(&mut self, stretches: &[(f64, Position)], settles: &[(f64, f64)]) {
        self.ends = Ends::default();
        self.imported_context = !stretches.is_empty() || !settles.is_empty();
        self.settle_pending = false;
        self.settle_to = None;
        self.recorded = None;
        self.events.retain(|e| matches!(e, Event::Saved { .. }));
        for &(at_s, pos) in stretches {
            self.events.push(Event::Position {
                at_s,
                audio_s: None,
                pos,
            });
        }
        for &(from_s, to_s) in settles {
            self.events.push(Event::Settle { from_s, to_s });
        }
        self.load_turns(&[], None, f64::INFINITY);
    }

    /// What the take loaded, `length_s` long, had `masked`, the stand's
    /// turns with it: the watch settled from where each ends, not from
    /// where it began. Its Settle is the middle length of the settlings
    /// not cut short; where each was, the one it was taken with (`kept`),
    /// else, in a take that keeps none, the middle one all the same. What
    /// is kept under those shown says it before them: a change dragged into
    /// a settling and not saved cuts only the one shown (#4438).
    pub fn load_turns(&mut self, masked: &[(f64, f64)], kept: Option<f64>, length_s: f64) {
        self.turns = masked.to_vec();
        self.opened_s = Some(length_s);
        let shown = || (self.stretches(), self.settles());
        let (changes, settles) = self.under().unwrap_or_else(shown);
        let whole: Vec<(f64, f64)> = (settles.iter().copied())
            .filter(|s| !self.cut_short(s.1, &changes, &settles))
            .collect();
        let kept = kept.filter(|_| whole.is_empty() && !settles.is_empty());
        let of = if whole.is_empty() { settles } else { whole };
        let mut lengths: Vec<f64> = (of.iter())
            .map(|&(from, to)| {
                // Masked right through, by hand or in a take saved with
                // #3750's fault, it shows its whole length (Norm 262).
                let at = Some(settled_after(from, masked)).filter(|t| *t <= to);
                to - at.unwrap_or(from)
            })
            .collect();
        lengths.sort_by(f64::total_cmp);
        self.opened_settle_s = kept.or_else(|| lengths.get(lengths.len() / 2).copied());
    }

    /// Where the positions loaded stop being read.
    pub fn load_ends(&mut self, ends: Ends) {
        self.ends = ends;
    }

    /// Where the positions stop being read ([`Session::load_ends`]), with
    /// what was painted after.
    pub fn ends(&self) -> &Ends {
        &self.ends
    }

    /// The time after the last position's end that nothing painted covers:
    /// in no position, so nothing of it is read.
    fn unread(&self) -> Vec<(f64, f64)> {
        let (end, read) = &self.ends;
        end.map_or_else(Vec::new, |e| {
            showing(e, f64::INFINITY, read.iter().copied())
        })
    }

    /// `spans` without the time not read ([`Session::unread`]).
    fn read_of(&self, spans: Vec<(f64, f64, Position)>) -> Vec<(f64, f64, Position)> {
        let unread = self.unread();
        if unread.is_empty() {
            return spans;
        }
        spans
            .into_iter()
            .flat_map(|(a, b, p)| {
                let read = showing(a, b, unread.iter().copied());
                read.into_iter().map(move |(a, b)| (a, b, p))
            })
            .collect()
    }

    /// Where the last stretch in one position stops being read; infinity
    /// where it runs on.
    pub fn read_end(&self, now: Position) -> f64 {
        (self.position_spans(now).last()).map_or(f64::INFINITY, |s| s.1)
    }

    /// The positions and settling a take's session file gives as recorded,
    /// under the painting [`Session::load`] loaded, the watch being in
    /// `now`.
    pub fn load_recorded(
        &mut self,
        stretches: &[(f64, Position)],
        settles: &[(f64, f64)],
        now: Position,
    ) {
        let mut r: Vec<Event> = stretches
            .iter()
            .map(|&(at_s, pos)| Event::Position {
                at_s,
                audio_s: None,
                pos,
            })
            .collect();
        r.extend(
            settles
                .iter()
                .map(|&(from_s, to_s)| Event::Settle { from_s, to_s }),
        );
        if r.is_empty() {
            return;
        }
        self.recorded = Some(r);
        // Kept only where it differs from what shows.
        let shown = self.changes(now);
        if same_positions(shown, stretches.to_vec()) && settles == self.settles() {
            self.recorded = None;
        }
    }

    /// Where the entries of the take opened that say different things meet.
    pub fn set_joins(&mut self, joins: Vec<f64>) {
        self.joins = joins;
    }

    /// A replay's positions came from its manifest, rather than manual moves.
    pub fn has_replay_context(&self) -> bool {
        self.imported_context && matches!(self.state, State::Replaying | State::ReplayStopped)
    }

    /// Saved moves and settling ends bound readings in audio time, including
    /// boundaries the replay has not reached yet. Never create a live move.
    #[cfg(test)]
    pub fn replay_breaks(&self) -> Option<Vec<f64>> {
        if !self.has_replay_context() {
            return None;
        }
        let mut breaks: Vec<f64> = self
            .stretches()
            .iter()
            .skip(1)
            .map(|s| s.0)
            .chain(self.settles().iter().map(|s| s.1))
            .collect();
        breaks.sort_by(f64::total_cmp);
        breaks.dedup();
        Some(breaks)
    }

    /// Imported settling intervals apply to the reading's timestamp, which
    /// can lag received audio. Other session modes keep their existing policy.
    pub fn replay_reading_allowed(&self, at_s: f64) -> bool {
        !self.has_replay_context() || !self.settling_at(at_s)
    }

    /// Whether nobody knows which position the watch has been in so far.
    pub fn set_unplaced(&mut self, unplaced: bool) {
        self.unplaced = unplaced;
    }

    /// Whether nobody knows it ([`Self::set_unplaced`]), or an opened take
    /// reads nothing until it is painted ([`Ends`], #4570).
    pub fn unplaced(&self) -> bool {
        self.unplaced || self.ends == (Some(f64::NEG_INFINITY), Vec::new())
    }

    /// Each stretch in one position: start, end and position, with `now`
    /// the position the watch is in. One stretch over everything while it
    /// stayed put; none while nobody knows where it is, nor of the time an
    /// opened take doesn't read ([`Session::unread`]).
    pub fn position_spans(&self, now: Position) -> Vec<(f64, f64, Position)> {
        if self.unplaced() {
            return Vec::new();
        }
        let stretches = self.stretches();
        if stretches.is_empty() {
            return vec![(f64::NEG_INFINITY, f64::INFINITY, now)];
        }
        let spans = (0..stretches.len())
            .map(|i| {
                let (a, p) = stretches[i];
                let b = stretches.get(i + 1).map_or(f64::INFINITY, |s| s.0);
                (if i == 0 { f64::NEG_INFINITY } else { a }, b, p)
            })
            .collect();
        self.read_of(spans)
    }

    /// The stretches in position `now`, each without the settling it began
    /// with.
    pub fn current_spans(&self, now: Position) -> Vec<(f64, f64)> {
        self.settled_spans(now, now)
    }

    /// The runs in position `now` the distributions and the steadiness
    /// tests read, joined, as core's `take_context::stretches_of` reads a
    /// take's: each stretch without the settling it began with; two
    /// stretches in `now` one after the other (the measurement restarted,
    /// or a take's entries in one position) one run, with the settling
    /// between them a hole in it, kept at its width as a mask is.
    pub fn current_runs(&self, now: Position) -> Stretches<Position> {
        // From the session's start: the first stretch runs from before it,
        // and one that ends there (a take's entries all starting at 0)
        // holds no sound and leaves no hole.
        let windows = self
            .settled_position_spans(now)
            .into_iter()
            .map(|(a, b, p)| (a.max(0.0), b, p))
            .filter(|(a, b, _)| a < b)
            .map(|(a, b, p)| (a, b, false, p));
        // The app's stretches follow one another, so none overlap.
        let all = stretches_of(windows).unwrap_or_default();
        let read: Vec<(f64, f64)> = all
            .read
            .iter()
            .zip(&all.at)
            .filter(|(_, &p)| p == now)
            .map(|(&s, _)| s)
            .collect();
        let holes = all
            .holes
            .into_iter()
            .filter(|h| read.iter().any(|r| h.0 >= r.0 && h.1 <= r.1))
            .collect();
        Stretches {
            at: vec![now; read.len()],
            read,
            holes,
        }
    }

    /// The stretches in position `of`, each without the settling it began
    /// with, the watch being in position `now`.
    pub fn settled_spans(&self, now: Position, of: Position) -> Vec<(f64, f64)> {
        self.settled_position_spans(now)
            .into_iter()
            .filter(|s| s.2 == of)
            .map(|(a, b, _)| (a, b))
            .collect()
    }

    /// Each stretch ([`Self::position_spans`]) without the settling it
    /// began with, and its position; one with nothing left once settled
    /// is left out, and so is an opening stretch that is the watch being
    /// handled ([`Self::opening_handled`]).
    fn settled_position_spans(&self, now: Position) -> Vec<(f64, f64, Position)> {
        let settles = self.settles();
        self.position_spans(now)
            .into_iter()
            .enumerate()
            .filter(|&(i, (_, b, _))| i > 0 || !self.opening_handled(b))
            .filter_map(|(_, (a, b, p))| {
                let a = settles
                    .iter()
                    .filter(|s| s.0 >= a && s.0 < b)
                    .fold(a, |a, s| a.max(s.1));
                (a < b).then_some((a, b, p))
            })
            .collect()
    }

    /// Each stretch marked that ended within its Settle, so nothing of it
    /// is read ([`Self::settled_position_spans`] keeps nothing of it):
    /// start, end and position, the watch being in `now`. The watch was
    /// moved again before it settled, or, once the take has `stopped` at
    /// that time, the take stopped there; the opening stretch the watch
    /// was being handled in is one ([`Self::opening_handled`]). While
    /// listening (`stopped` none), the stretch under way is not one yet:
    /// it runs on with no end, so its settled part is never empty (Hugh
    /// 102 on #2159).
    pub fn ended_in_settle(
        &self,
        now: Position,
        stopped: Option<f64>,
    ) -> Vec<(f64, f64, Position)> {
        if self.stretches().is_empty() {
            return Vec::new();
        }
        let settled = self.settled_position_spans(now);
        self.position_spans(now)
            .into_iter()
            .filter_map(|(a, b, p)| {
                let end = stopped.map_or(b, |t| b.min(t));
                let a = a.max(0.0);
                // Nothing settled of it before its end, or before the stop.
                let read = settled.iter().any(|s| s.1 == b && s.0 < end);
                (a < end && !read).then_some((a, end, p))
            })
            .collect()
    }

    /// The positions read in the take, the watch being in `now`: those
    /// with a settled stretch ([`Self::settled_position_spans`]), each
    /// once, so a stretch that is the watch being handled is not one.
    pub fn positions_read(&self, now: Position) -> Vec<Position> {
        let mut positions: Vec<Position> = self
            .settled_position_spans(now)
            .into_iter()
            .map(|s| s.2)
            .collect();
        positions.sort_unstable_by_key(|p| p.name());
        positions.dedup();
        positions
    }

    /// Whether the take's opening stretch, from its start to `end`, the
    /// watch first moved there, is the watch being handled and not a
    /// position (core `take::handled`, Norm on #1980): no move settles it,
    /// so one no longer than the Settle is left out, as a later stretch
    /// that never settled is. A take opened is read as its session file
    /// lists it (core `take::reading_window`), its own settling kept.
    fn opening_handled(&self, end: f64) -> bool {
        if self.imported_context {
            return false;
        }
        // Always one of several: a take's only stretch runs on with no
        // end ([`Self::position_spans`]), so it is never handled.
        self.stretches().first().is_some_and(|first| {
            timegrapher_core::take::handled(true, end - first.0.max(0.0), self.settle_len())
        })
    }

    /// Whether a reading ending at `t` comes from position `now`, settled.
    #[cfg(test)]
    pub fn in_position(&self, t: f64, now: Position) -> bool {
        self.in_position_test(now)(t)
    }

    /// [`Self::in_position`] for many readings: the positions and their
    /// settlings read once, not once a reading, as a long take's tens of
    /// thousands of 2 s stretches need (#2171).
    pub fn in_position_test(&self, now: Position) -> impl Fn(f64) -> bool {
        let anywhere = self.stretches().is_empty();
        let settles = self.settles();
        let spans = self.position_spans(now);
        move |t| {
            anywhere
                || !settling_in(&settles, t)
                    && spans.iter().any(|s| s.2 == now && t > s.0 && t <= s.1)
        }
    }

    /// The stretches to mark on the strip and the charts, once there is
    /// more than one: start, end and the position's label.
    pub fn position_bands(&self, now: Position) -> Vec<(f64, f64, &'static str)> {
        if self.stretches().len() < 2 {
            return Vec::new();
        }
        self.position_spans(now)
            .into_iter()
            .map(|(a, b, p)| (a.max(0.0), b, p.label()))
            .collect()
    }

    /// Where the sound was last saved.
    pub fn saved_to(&self) -> Option<&Path> {
        self.saved_copy().map(|(_, to)| to)
    }

    /// A take saved to was moved from `from` to `to`: Save Again follows.
    pub fn saved_moved(&mut self, from: &Path, to: &Path) {
        for e in &mut self.events {
            if let Event::Saved { to: at, .. } = e {
                if let Ok(rest) = at.strip_prefix(from) {
                    *at = to.join(rest);
                }
            }
        }
    }

    /// The copy saved last: how many seconds of the sound it holds, and
    /// where it is now.
    pub fn saved_copy(&self) -> Option<(f64, &Path)> {
        self.events.iter().rev().find_map(|e| match e {
            Event::Saved { through_s, to } => Some((*through_s, to.as_path())),
            _ => None,
        })
    }

    /// The settings the last saved copy was saved with.
    pub fn saved_settings(&self) -> Option<&Metadata> {
        self.saved_metadata.as_ref().map(|m| &m.key)
    }

    fn saved_through_s(&self) -> f64 {
        self.saved_copy().map_or(0.0, |(s, _)| s)
    }

    /// A position note is append-only even if the user moves back before any
    /// more audio arrives, leaving the current position/ranges unchanged.
    pub fn note_metadata_change(&mut self) {
        self.notes_revision += 1;
    }

    pub fn metadata_snapshot(&self, key: Metadata) -> MetadataSnapshot {
        MetadataSnapshot {
            key,
            events: self.metadata_events().cloned().collect(),
            notes_revision: self.notes_revision,
        }
    }

    fn metadata_events(&self) -> impl Iterator<Item = &Event> {
        self.events
            .iter()
            .filter(|e| !matches!(e, Event::Saved { .. }))
    }

    /// Edits since a successful save, independently of the sound's duration.
    pub fn metadata_changed(&self, key: &Metadata) -> bool {
        self.recorder.is_some()
            && self.saved_metadata.as_ref().is_some_and(|saved| {
                saved.key != *key
                    || saved.notes_revision != self.notes_revision
                    || !self.metadata_events().eq(saved.events.iter())
            })
    }

    pub fn mark_saved(&mut self, through_s: f64, to: PathBuf, metadata: MetadataSnapshot) {
        self.events.push(Event::Saved { through_s, to });
        self.saved_metadata = Some(metadata);
    }

    /// A finished test's results, read again from its saved take and
    /// written into it again: the saved copy holds `full_wind` now, so
    /// it is no edit (#2106). Every other input keeps its saved value,
    /// and an edit made meanwhile still shows as unsaved.
    pub fn results_saved(&mut self, full_wind: Option<crate::guided::FullWind>) {
        if let Some(saved) = &mut self.saved_metadata {
            saved.key.full_wind = full_wind;
        }
    }

    /// The saved take moved into the watch `name`: its session file names
    /// that watch now, so the Bench's watch following it is no edit
    /// (#3043). Every other input keeps its saved value.
    pub fn watch_moved(&mut self, name: &str) {
        if let Some(saved) = &mut self.saved_metadata {
            saved.key.watch = name.to_string();
            // A finished test's results are named by the Bench's watch too.
            if let Some(f) = &mut saved.key.full_wind {
                f.watch = name.to_string();
            }
        }
    }

    /// Kept sound not in the last saved copy, seconds: all of it once that
    /// copy was found gone (#3897).
    pub fn unsaved_s(&self) -> f64 {
        match &self.recorder {
            Some(r) if r.saved_copy_gone() => r.duration_s(),
            Some(r) => (r.duration_s() - self.saved_through_s()).max(0.0),
            None => 0.0,
        }
    }

    pub fn recording_fault(&self) -> Option<&RecordingFault> {
        self.recording_fault.as_ref()
    }

    /// Stop the session without discarding a possibly usable prefix. A marker
    /// is best effort: a full/broken filesystem may reject even that write.
    pub fn recording_failed(&mut self, now: f64, reason: String) {
        let Some(r) = &self.recorder else { return };
        let recovery_dir = r.dir().to_path_buf();
        let saved = (self.saved_copy())
            .filter(|(_, take)| take.is_dir() && !is_another_take(&recovery_dir, take))
            .map(|(through_s, take)| (through_s, take.to_path_buf()));
        // What is on the disk, as the next start offers it: what was still
        // to be written is in neither (#4118).
        let only_here_s = match (saved.as_ref()).map(|(_, take)| sound_not_in(&recovery_dir, take))
        {
            Some(NotIn::Lacks(s)) => s,
            _ => self.unsaved_s(),
        };
        self.anchor_audio(now, false);
        self.state = State::Paused {
            since: Instant::now(),
        };
        let mut fault = RecordingFault {
            reason,
            recovery_dir,
            saved,
            only_here_s,
            marker_error: None,
        };
        if let Err(e) = std::fs::write(
            fault.recovery_dir.join("RECORDING-ERROR.txt"),
            fault.description() + "\n",
        ) {
            crate::applog::info(&format!("the recording-error marker wasn't written: {e}"));
            fault.marker_error = Some(e.to_string());
        }
        self.recording_fault = Some(fault);
    }

    /// Release the recorder, finishing its files and leaving them where
    /// they are, for the next start to offer back (the app is quitting
    /// without having asked about them).
    pub fn keep_recording(&mut self) {
        // One keeping no sound has nothing to offer back: it goes, unless
        // it holds the analysis of a take not yet written (#1514).
        if self.recorder.as_ref().is_some_and(|r| !r.keeps_sound()) {
            return self.discard_recording();
        }
        if let Some(r) = self.recorder.take() {
            if self.recording_fault.is_some() {
                drop(r);
            } else {
                let _ = r.finish(None);
            }
        }
    }

    /// Release the recorder and forget the saves. Healthy unsaved scratch is
    /// deleted; faulted scratch is left untouched for manual recovery.
    pub fn discard_recording(&mut self) {
        if let Some(r) = self.recorder.take() {
            if self.recording_fault.is_some() {
                // Drop closes handles best-effort, without writing a normal
                // completed session.json or deleting uncertain audio.
                drop(r);
            } else if timegrapher_core::checkpoint::exists(r.dir()) {
                // A take kept as its analysis alone and not yet written:
                // its folder keeps the analysis kept as it went (#1514).
                let _ = r.finish(None);
            } else if let Ok(dir) = r.finish(None) {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
        self.recording_fault = None;
        self.events.retain(|e| !matches!(e, Event::Saved { .. }));
        self.audio_timeline.clear();
        self.saved_metadata = None;
        self.notes_revision = 0;
    }

    /// `t` elapsed seconds as seconds of kept sound. Time stands still in
    /// the sound during a pause, independently of any position changes.
    /// Endpoints beyond the sound kept so far are bounded by its duration.
    pub fn audio_of(&self, t: f64) -> Option<f64> {
        let end = self.recorder.as_ref()?.duration_s();
        Some(self.sound_of(t).clamp(0.0, end))
    }

    /// [`Self::audio_of`] on past the sound kept so far, for a time still
    /// to come, such as a Settle's end.
    pub fn sound_of(&self, t: f64) -> f64 {
        match self.anchor_at(t).map(|i| &self.audio_timeline[i]) {
            Some(a) if a.advancing => a.audio_s + (t - a.at_s),
            Some(a) => a.audio_s,
            None => t,
        }
    }

    /// [`Self::audio_of`], none in a pause, where no sound was kept.
    pub fn sound_at(&self, t: f64) -> Option<f64> {
        let advancing = |i: usize| self.audio_timeline[i].advancing;
        self.audio_of(t)
            .filter(|_| self.anchor_at(t).is_none_or(advancing))
    }

    /// `audio_s` seconds of kept sound as elapsed seconds, the other way
    /// from [`Self::audio_of`]: the pauses before that sound added back.
    pub fn elapsed_of(&self, audio_s: f64) -> Option<f64> {
        self.recorder.as_ref()?;
        let from = (self.audio_timeline.iter()).rfind(|a| a.advancing && a.audio_s < audio_s);
        Some(from.map_or(audio_s, |a| a.at_s + (audio_s - a.audio_s)))
    }

    /// The latest anchor of the recording timeline at or before `t`, by
    /// index: the stretch of sound `t` falls in, or none before the first.
    fn anchor_at(&self, t: f64) -> Option<usize> {
        self.audio_timeline.iter().rposition(|a| a.at_s <= t)
    }

    /// How far the session's time runs ahead of the sound kept (the
    /// pauses and breaks before it), when one stretch of sound covers
    /// `from` to `to`: none across a pause or break, or with no recording.
    pub fn sound_shift(&self, from: f64, to: f64) -> Option<f64> {
        self.recorder.as_ref()?;
        let i = self.anchor_at(from);
        if self.anchor_at(to) != i {
            return None;
        }
        // The same rule as `audio_of`: an advancing anchor runs on from
        // its sound time; a paused one holds still.
        match i.map(|i| &self.audio_timeline[i]) {
            Some(a) if a.advancing => Some(a.at_s - a.audio_s),
            Some(_) => None,
            None => Some(0.0),
        }
    }

    /// The saved take's positions in its sound's own seconds (which leave
    /// out the pauses): start, end and position code. Each later position
    /// starts once it has settled; one entry with no times while the watch
    /// stayed put.
    pub fn take_ranges(&self) -> Vec<Range> {
        self.ranges_of(&self.events)
    }

    /// The positions as recorded under the painting, as
    /// [`Session::take_ranges`] gives those shown; `None` while nothing
    /// painted shows.
    pub fn recorded_ranges(&self) -> Option<Vec<Range>> {
        let r = self.recorded.as_deref().filter(|_| self.painted())?;
        Some(self.ranges_of(r))
    }

    fn ranges_of(&self, events: &[Event]) -> Vec<Range> {
        let Some(r) = self.recorder.as_ref() else {
            return Vec::new();
        };
        let settles = settles_in(events);
        let moves = events.iter().filter_map(|e| match e {
            Event::Position {
                at_s,
                audio_s: Some(a),
                pos,
            } => Some((*at_s, *a, pos.code().to_string())),
            _ => None,
        });
        // The settling that began a position may start at Resume, or
        // finish during a pause: its real end, in the sound's seconds.
        let settled = |at: f64, until: f64| {
            let to = settles
                .iter()
                .find(|s| s.0 >= at && s.0 < until)
                .map_or(at, |s| s.1);
            self.audio_of(to).expect("recorder present")
        };
        let mut ranges = timegrapher_core::recorder::saved_ranges(
            r.first_position().to_string(),
            moves,
            self.settle_len(),
            r.duration_s(),
            settled,
        );
        // A take that began with its position not known (#3449): its first
        // stretch is read from the settling after the stand's first turn,
        // which no move marks.
        let unknown = r.first_position().is_empty();
        if let Some(first) = ranges.first_mut().filter(|_| unknown) {
            let end = first.1.unwrap_or(r.duration_s());
            let mut own = (settles.iter())
                .filter_map(|s| Some((self.audio_of(s.0)?, self.audio_of(s.1)?)))
                .filter(|s| s.0 < end);
            if let Some((_, to)) = own.next_back() {
                first.0 = Some(to.min(end));
            }
        }
        ranges
    }
}

/// Whether `a` and `b` put the watch in the same positions at the same
/// times, wherever one goes on in the same position.
fn same_positions(mut a: Vec<(f64, Position)>, mut b: Vec<(f64, Position)>) -> bool {
    for x in [&mut a, &mut b] {
        x.dedup_by(|b, a| a.1 == b.1);
    }
    a == b
}

/// The changes of position in `events`, oldest first.
fn changes_in(events: &[Event]) -> Vec<(f64, Position)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Position { at_s, pos, .. } => Some((*at_s, *pos)),
            _ => None,
        })
        .collect()
}

/// Whether `t` falls in one of `settles` (start, end]: one rule for
/// [`Session::settling_at`] and [`Session::in_position_test`].
fn settling_in(settles: &[(f64, f64)], t: f64) -> bool {
    settles.iter().any(|s| t > s.0 && t <= s.1)
}

/// The settling in `events`, oldest first.
fn settles_in(events: &[Event]) -> Vec<(f64, f64)> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Settle { from_s, to_s } => Some((*from_s, *to_s)),
            _ => None,
        })
        .collect()
}

/// Whether two times of the session are one.
fn same_time(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// The position at `t` given `changes`, oldest first, the first from the
/// start.
fn position_at(changes: &[(f64, Position)], t: f64) -> Position {
    changes
        .iter()
        .rev()
        .find(|c| c.0 <= t)
        .or(changes.first())
        .map_or(Position::DialUp, |c| c.1)
}

/// The watch put in `pos` at `at` (it was in `old`), in `events`; `audio`
/// is the sound's length at the start and now.
fn record_move(
    events: &mut Vec<Event>,
    at: f64,
    audio: (Option<f64>, Option<f64>),
    old: Position,
    pos: Position,
) {
    if !events.iter().any(|e| matches!(e, Event::Position { .. })) {
        events.push(Event::Position {
            at_s: 0.0,
            audio_s: audio.0,
            pos: old,
        });
    }
    // A position changed back before any beats came is undone.
    if let Some(i) = events
        .iter()
        .rposition(|e| matches!(e, Event::Position { .. }))
    {
        if let Event::Position { at_s, .. } = events[i] {
            if at_s >= at {
                events.remove(i);
            }
        }
    }
    if changes_in(events).last().is_none_or(|s| s.1 != pos) {
        events.push(Event::Position {
            at_s: at,
            audio_s: audio.1,
            pos,
        });
    }
}

/// A settling `len` long from `t`, in `events`: a move during a settling
/// starts it again, the first ending there.
fn record_settle(events: &mut Vec<Event>, t: f64, len: f64) {
    for e in events.iter_mut().rev() {
        if let Event::Settle { from_s, to_s } = e {
            if *to_s > t {
                *to_s = t.max(*from_s);
            }
            break;
        }
    }
    events.retain(|e| !matches!(e, Event::Settle { from_s, to_s } if to_s <= from_s));
    events.push(Event::Settle {
        from_s: t,
        to_s: t + len,
    });
}

/// Where the watch began to settle in a settling from `from`: the end of
/// the stretch in `turns` that covers its start, the stand still turning
/// until then (#3750), else its start.
fn settled_after(from: f64, turns: &[(f64, f64)]) -> f64 {
    (turns.iter())
        .find(|t| (t.0 <= from || same_time(t.0, from)) && t.1 > from)
        .map_or(from, |t| t.1)
}

/// Every settling in `events` redrawn `s` long from where the watch began
/// to settle ([`settled_after`] its `turns`), each still ending by the
/// next change of position where they are `cut` there, not left whole for
/// [`Session::compose`] to cut. One running right up to the next settling
/// (a stand's turn in a take kept before #3265, settled again from its
/// arrival, #3237) keeps its end: redrawn shorter, it would leave the
/// turn read.
fn redraw_settles(
    events: &mut [Event],
    s: f64,
    tests: &[(f64, f64)],
    turns: &[(f64, f64)],
    cut: bool,
) {
    let changes: Vec<f64> = changes_in(events).iter().map(|c| c.0).collect();
    let starts: Vec<f64> = settles_in(events).iter().map(|x| x.0).collect();
    let in_test = |t: f64| tests.iter().any(|&(a, b)| t >= a && t < b);
    for e in events.iter_mut() {
        if let Event::Settle { from_s, to_s } = e {
            // Cut there by `record_settle` at an arrival, not a move: the
            // next starts at its end (Norm 230 on #3237).
            let joined = starts.contains(to_s) && !changes.contains(to_s);
            if in_test(*from_s) || joined {
                continue;
            }
            let next = changes
                .iter()
                .copied()
                .find(|&c| cut && c > *from_s + 1e-9)
                .unwrap_or(f64::INFINITY);
            *to_s = (settled_after(*from_s, turns) + s).min(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settling these tests were written for: the pane's Settle set
    /// to 10 s.
    const SETTLE_S: f64 = 10.0;

    fn ten() -> Session {
        let mut s = Session::default();
        s.set_settle_s(SETTLE_S);
        s
    }

    /// A new session forgets the last one's Resume, so Stop With No Beat
    /// counts a new take's silence from its own last beat (#1934).
    #[test]
    fn a_new_session_forgets_the_last_resume() {
        let mut s = Session::default();
        assert_eq!(s.resumed_s(), None);
        s.resumed_at(3000.0);
        assert_eq!(s.resumed_s(), Some(3000.0));
        s.clear();
        assert_eq!(s.resumed_s(), None);
    }

    /// The settling after a move is the Positions Test pane's Settle: 20 s
    /// unless set, and whatever it is set to from the next move on.
    #[test]
    fn the_settling_after_a_move_is_the_settle_setting() {
        let mut s = Session::default();
        s.listen();
        assert_eq!(s.settle_len(), crate::guided::SETTLE_S);
        s.move_to(30.0, Position::DialUp, Position::DialDown)
            .unwrap();
        assert_eq!(s.settles(), [(30.0, 50.0)]);
        s.set_settle_s(45.0);
        s.move_to(100.0, Position::DialDown, Position::CrownUp)
            .unwrap();
        assert_eq!(s.settles(), [(30.0, 50.0), (100.0, 145.0)]);
    }

    /// Settle changed on the pane redraws every settle band already
    /// marked, each still ending by the next change of position.
    #[test]
    fn a_new_settle_redraws_every_settle_band() {
        let mut s = Session::default();
        s.listen();
        s.move_to(30.0, Position::DialUp, Position::DialDown)
            .unwrap();
        s.move_to(60.0, Position::DialDown, Position::CrownUp)
            .unwrap();
        assert_eq!(s.settles(), [(30.0, 50.0), (60.0, 80.0)]);
        s.resettle(10.0);
        assert_eq!(s.settles(), [(30.0, 40.0), (60.0, 70.0)]);
        // Longer than the time to the next change: it ends at the change.
        s.resettle(45.0);
        assert_eq!(s.settles(), [(30.0, 60.0), (60.0, 105.0)]);
        assert_eq!(s.settle_len(), 45.0);
    }

    /// A guided test's settling is as the test read it: a Settle changed
    /// after it redraws only the settling outside the test (#1956).
    #[test]
    fn a_new_settle_leaves_a_tests_settling_alone() {
        let mut s = Session::default();
        s.listen();
        s.move_to(30.0, Position::DialUp, Position::DialDown)
            .unwrap();
        s.note_test(55.0, 90.0);
        s.move_to(60.0, Position::DialDown, Position::CrownUp)
            .unwrap();
        s.move_to(100.0, Position::CrownUp, Position::CrownDown)
            .unwrap();
        assert_eq!(s.settles(), [(30.0, 50.0), (60.0, 80.0), (100.0, 120.0)]);
        s.resettle(10.0);
        assert_eq!(s.settles(), [(30.0, 40.0), (60.0, 80.0), (100.0, 110.0)]);
        s.resettle(20.0);
        assert_eq!(s.settles(), [(30.0, 50.0), (60.0, 80.0), (100.0, 120.0)]);
    }

    /// The Position Brush: a stretch painted in the middle of a take
    /// puts what was there back after it, with no settling, since painting
    /// is a correction; one painted to the end leaves the watch in the
    /// painted position; a stretch painted over a change takes the change
    /// away.
    #[test]
    fn painting_a_stretch_sets_its_position() {
        use Position::*;
        let mut s = ten();
        s.listen();
        // Never moved: painted in the middle.
        assert_eq!(s.paint(100.0, 200.0, CrownDown, DialUp, 600.0), DialUp);
        assert_eq!(
            s.stretches(),
            [(0.0, DialUp), (100.0, CrownDown), (200.0, DialUp)]
        );
        assert!(s.settles().is_empty());
        // Painted over the change back to Dial Up and on to the end.
        assert_eq!(s.paint(150.0, 600.0, CrownDown, DialUp, 600.0), CrownDown);
        assert_eq!(s.stretches(), [(0.0, DialUp), (100.0, CrownDown)]);
        assert!(s.settles().is_empty());
        // Painted from the start: the first position changes, and painted
        // the same as what follows, the change goes.
        assert_eq!(s.paint(0.0, 100.0, CrownDown, CrownDown, 600.0), CrownDown);
        assert_eq!(s.stretches(), [(0.0, CrownDown)]);
        assert!(s.settles().is_empty());
        assert!(s.position_bands(CrownDown).is_empty());
    }

    /// A change of position dragged moves with its settling, and stops
    /// short of the changes either side.
    #[test]
    fn a_change_of_position_can_be_moved() {
        use Position::*;
        let mut s = ten();
        s.listen();
        s.move_to(100.0, DialUp, CrownDown).unwrap();
        s.move_to(200.0, CrownDown, DialUp).unwrap();
        assert_eq!(s.move_change(100.0, 80.0, DialUp, 600.0), DialUp);
        assert_eq!(
            s.stretches(),
            [(0.0, DialUp), (80.0, CrownDown), (200.0, DialUp)]
        );
        assert_eq!(s.settles(), [(80.0, 90.0), (200.0, 210.0)]);
        // Past the next change: stops half a second before it.
        s.move_change(200.0, 50.0, DialUp, 600.0);
        assert_eq!(s.stretches()[2], (80.0 + MIN_STRETCH_S, DialUp));
        assert_eq!(s.settles()[0], (80.0, 80.0 + MIN_STRETCH_S));
        // The start of the take is not a change.
        s.move_change(0.0, 30.0, DialUp, 600.0);
        assert_eq!(s.stretches()[0], (0.0, DialUp));
    }

    /// A settling cut short by a change dragged into it is whole again once
    /// the change is dragged back, moved on itself or set to another Settle
    /// meanwhile (#4378); nothing is painted, so none of it is listed as
    /// recorded under painting.
    #[test]
    fn a_settling_cut_by_a_drag_comes_back_with_the_change() {
        use Position::*;
        let moved = || {
            let mut s = ten();
            s.listen();
            s.move_to(100.0, DialUp, CrownDown).unwrap();
            s.move_to(200.0, CrownDown, DialUp).unwrap();
            s.move_change(200.0, 104.0, DialUp, 600.0);
            assert_eq!(s.settles(), [(100.0, 104.0), (104.0, 114.0)]);
            assert!(s.recorded().is_none() && s.recorded_ranges().is_none());
            s
        };
        let mut s = moved();
        s.move_change(104.0, 107.0, DialUp, 600.0);
        assert_eq!(s.settles(), [(100.0, 107.0), (107.0, 117.0)]);
        s.move_change(107.0, 200.0, DialUp, 600.0);
        assert_eq!(s.settles(), [(100.0, 110.0), (200.0, 210.0)]);
        assert!(s.under().is_none(), "as recorded");
        // The one cut short dragged itself.
        let mut s = moved();
        s.move_change(100.0, 90.0, DialUp, 600.0);
        assert_eq!(s.settles(), [(90.0, 100.0), (104.0, 114.0)]);
        // Another Settle while it is cut.
        let mut s = moved();
        s.resettle(20.0);
        assert_eq!(s.settles(), [(100.0, 104.0), (104.0, 124.0)]);
        s.move_change(104.0, 200.0, DialUp, 600.0);
        assert_eq!(s.settles(), [(100.0, 120.0), (200.0, 220.0)]);
        // Painted from inside it meanwhile, and the paint taken off.
        let mut s = moved();
        s.paint(102.0, 300.0, CrownLeft, DialUp, 600.0);
        assert_eq!(s.settles(), [(100.0, 102.0)]);
        s.remove_painting(150.0, DialUp, 600.0);
        s.move_change(104.0, 200.0, DialUp, 600.0);
        assert_eq!(s.settles(), [(100.0, 110.0), (200.0, 210.0)]);
    }

    /// A change dragged keeps its settling wherever it lands: worked out by
    /// the shift, the settling began a last bit before the change, which
    /// then parted the two (Norm 268 on #4378).
    #[test]
    fn a_dragged_change_and_its_settling_begin_together() {
        use Position::*;
        let mut s = ten();
        s.listen();
        s.move_to(25.0, DialUp, CrownDown).unwrap();
        s.move_change(25.0, 3.2, CrownDown, 600.0);
        assert_eq!(s.settles().len(), 1, "{:?}", s.settles());
        assert_eq!(s.settles()[0].0, s.stretches()[1].0);
    }

    /// Painting over recorded switches (the design guide's marks 49 to
    /// 51): a recorded switch keeps its settling unless painting covers
    /// it, painting from inside a settling cuts it short, painting the
    /// position already recorded changes nothing, and Remove Painting
    /// brings back what was recorded.
    #[test]
    fn painting_keeps_the_recorded_positions_underneath() {
        use Position::*;
        let recorded = || {
            let mut s = ten();
            s.listen();
            s.move_to(60.0, DialUp, DialDown).unwrap();
            s.move_to(120.0, DialDown, CrownUp).unwrap();
            s
        };
        let mut s = recorded();
        let was = (s.stretches(), s.settles());
        assert_eq!(was.1, [(60.0, 70.0), (120.0, 130.0)]);
        assert!(s.recorded().is_none());
        // (50) Across the switch at 120 s: its settling goes, and nothing
        // painted settles.
        s.paint(90.0, 150.0, CrownLeft, CrownUp, 300.0);
        assert_eq!(
            s.stretches(),
            [
                (0.0, DialUp),
                (60.0, DialDown),
                (90.0, CrownLeft),
                (150.0, CrownUp)
            ]
        );
        assert_eq!(s.settles(), [(60.0, 70.0)]);
        assert_eq!(s.painted_spans(CrownUp), [(90.0, 150.0, CrownLeft)]);
        assert_eq!(s.recorded(), Some(was.clone()));
        // Remove Painting: the switch and its settling come back.
        assert_eq!(s.remove_painting(100.0, CrownUp, 300.0), Some(CrownUp));
        assert_eq!((s.stretches(), s.settles()), was);
        assert!(s.recorded().is_none() && s.painted_spans(CrownUp).is_empty());
        assert_eq!(s.remove_painting(100.0, CrownUp, 300.0), None);
        // (51) From inside a settling: the band is cut where the paint
        // begins.
        s.paint(65.0, 100.0, CrownRight, CrownUp, 300.0);
        assert_eq!(s.settles(), [(60.0, 65.0), (120.0, 130.0)]);
        // (49) Inside a recorded stretch: neither painted edge settles.
        let mut s = recorded();
        s.paint(20.0, 40.0, CrownDown, CrownUp, 300.0);
        assert_eq!(
            s.stretches()[..3],
            [(0.0, DialUp), (20.0, CrownDown), (40.0, DialUp)]
        );
        assert_eq!(s.settles(), [(60.0, 70.0), (120.0, 130.0)]);
        // The position already recorded, painted: nothing changes.
        let mut s = recorded();
        s.paint(70.0, 110.0, DialDown, CrownUp, 300.0);
        assert_eq!((s.stretches(), s.settles()), was);
        assert!(s.recorded().is_none());
        // A move while a painting shows is recorded under it too.
        let mut s = recorded();
        s.paint(130.0, 300.0, CrownLeft, CrownUp, 300.0);
        s.move_to(310.0, CrownLeft, DialUp).unwrap();
        let (under, settles) = s.recorded().expect("still painted");
        assert_eq!(under.last(), Some(&(310.0, DialUp)));
        assert_eq!(settles.last(), Some(&(310.0, 320.0)));
        assert_eq!(s.settles().last(), Some(&(310.0, 320.0)));
    }

    /// The positions recorded, from a session file, load under the
    /// painting; where they are what shows, nothing is kept.
    #[test]
    fn the_positions_recorded_load_under_the_painting() {
        use Position::*;
        let mut s = ten();
        let shown = [(0.0, DialUp), (20.0, CrownDown), (40.0, DialUp)];
        s.load(&shown, &[]);
        s.load_recorded(&[(0.0, DialUp)], &[], DialUp);
        assert_eq!(s.painted_spans(DialUp), [(20.0, 40.0, CrownDown)]);
        assert_eq!(s.remove_painting(30.0, DialUp, 60.0), Some(DialUp));
        assert_eq!(s.stretches(), [(0.0, DialUp)]);
        let mut s = ten();
        s.load(&shown, &[]);
        s.load_recorded(&shown, &[], DialUp);
        assert!(s.recorded().is_none());
    }

    // These are recorder/timeline tests only: no capture device or DSP.
    fn recording(name: &str) -> Session {
        let dir = std::env::temp_dir().join(format!("tg-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let info = timegrapher_core::recorder::SessionInfo {
            watch: "test".into(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: None,
            device: "test".into(),
            sample_rate: 100,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let mut s = ten();
        s.listen();
        s.recorder = Some(Recorder::start(&dir, info).unwrap());
        s
    }

    fn record(s: &mut Session, seconds: usize, elapsed_end: u64) {
        s.recorder
            .as_mut()
            .unwrap()
            .write(&timegrapher_core::capture::Block {
                samples: vec![0.0; seconds * 100],
                at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(elapsed_end),
            })
            .unwrap();
    }

    fn resume_at(s: &mut Session, now: f64) {
        s.resume("test").unwrap();
        s.resumed_at(now);
    }

    /// #1156: a take's two entries in one position, the second settling
    /// after the first ends, read as one run with the settling a hole in
    /// it, as `series` reads them; a run in the same position with
    /// another between is joined, no hole.
    #[test]
    fn a_settling_between_two_stretches_in_one_position_is_a_hole() {
        let mut s = ten();
        s.replay();
        s.load(
            &[
                (0.0, Position::CrownRight),
                (337.0, Position::CrownRight),
                (900.0, Position::DialUp),
                (1000.0, Position::CrownRight),
            ],
            &[
                (0.0, 20.0),
                (337.0, 377.0),
                (900.0, 920.0),
                (1000.0, 1030.0),
            ],
        );
        // A stretch that ends at the start, as a take whose entries all
        // start at 0 gives, is no run and leaves no hole (dd3235_DU_30min).
        let mut both = ten();
        both.replay();
        both.load(
            &[(0.0, Position::DialUp), (0.0, Position::DialUp)],
            &[(0.0, 20.0), (0.0, 20.0)],
        );
        let up = both.current_runs(Position::DialUp);
        assert_eq!((up.read, up.holes), (vec![(20.0, f64::INFINITY)], vec![]));
        let runs = s.current_runs(Position::CrownRight);
        assert_eq!(runs.read, [(20.0, 900.0), (1030.0, f64::INFINITY)]);
        assert_eq!(runs.holes, [(337.0, 377.0)]);
        assert_eq!(runs.at, [Position::CrownRight; 2]);
        let up = s.current_runs(Position::DialUp);
        assert_eq!((up.read, up.holes), (vec![(920.0, 1000.0)], vec![]));
    }

    #[test]
    fn imported_replay_history_is_immutable_and_uses_saved_settling_times() {
        let mut s = ten();
        s.replay();
        let positions = [
            (0.0, Position::DialUp),
            (30.0, Position::DialDown),
            (60.0, Position::DialUp),
        ];
        s.load(&positions, &[(30.0, 40.0), (60.0, 70.0), (60.0, 70.0)]);
        assert!(s.has_replay_context());
        assert_eq!(s.replay_breaks(), Some(vec![30.0, 40.0, 60.0, 70.0]));
        assert!(s
            .move_to(10.0, Position::DialUp, Position::CrownUp)
            .is_err());
        assert_eq!(s.stretches(), positions);
        assert_eq!(
            s.settling_now(35.0),
            None,
            "imported settling is not a live timer"
        );
        for (time, allowed) in [
            (30.0, true),
            (30.001, false),
            (40.0, false),
            (40.001, true),
            (60.001, false),
            (70.001, true),
        ] {
            assert_eq!(s.replay_reading_allowed(time), allowed, "{time}");
        }
        s.stop(45.0).unwrap().unwrap();
        assert!(s.has_replay_context());
        assert!(!s.replay_reading_allowed(35.0));
        s.clear();
        s.replay();
        assert!(!s.has_replay_context());
        s.move_to(10.0, Position::DialUp, Position::DialDown)
            .unwrap();
        assert!(
            !s.has_replay_context(),
            "manual replay history is not imported"
        );
        assert_eq!(s.settling_now(15.0), Some(true));
        s.load(&[], &[]);
        assert_eq!(s.settling_now(15.0), None);
        assert_eq!(s.replay_breaks(), None);
    }

    #[test]
    fn a_single_imported_position_is_still_a_replay_filter() {
        let mut s = ten();
        s.replay();
        s.load(&[(0.0, Position::DialDown)], &[]);
        assert!(s.has_replay_context());
        assert_eq!(s.replay_breaks(), Some(vec![]));
        assert!(!s.allows(Action::Move));
        assert!(s.replay_reading_allowed(20.0));
        s.analysed();
        assert!(!s.has_replay_context(), "whole-take policy is unchanged");
    }

    /// A take whose folder is gone as the recording fails isn't said to be
    /// saved.
    #[test]
    fn a_recording_that_fails_with_its_take_gone_says_nothing_is_saved() {
        let mut s = recording("fault-gone");
        record(&mut s, 1, 1);
        let dir = s.recorder.as_ref().unwrap().dir().to_path_buf();
        let snapshot = s.metadata_snapshot(Metadata::default());
        s.mark_saved(1.0, dir.join("gone"), snapshot);
        s.recording_failed(1.0, "write failed".into());
        let said = s.recording_fault().unwrap().description();
        assert!(said.contains("cannot Resume or Save"), "{said}");
        s.discard_recording();
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn recording_fault_survives_view_reset_and_retains_files_on_release() {
        let mut s = recording("fault-retention");
        record(&mut s, 1, 1);
        let dir = s.recorder.as_ref().unwrap().dir().to_path_buf();
        s.recording_failed(1.0, "write failed".into());
        assert!(s.paused());
        assert!(!s.allows(Action::Save));
        assert!(s.resume("test").is_err());
        assert!(dir.join("RECORDING-ERROR.txt").is_file());
        s.clear();
        assert!(s.recording_fault().is_some());
        s.discard_recording();
        assert!(s.recording_fault().is_none());
        assert!(dir.join("audio-001.wav").is_file());
        assert!(dir.join("clock.csv").is_file());
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn recovery_marker_failure_does_not_erase_the_recording_fault() {
        let mut s = recording("fault-marker");
        record(&mut s, 1, 1);
        let dir = s.recorder.as_ref().unwrap().dir().to_path_buf();
        std::fs::create_dir(dir.join("RECORDING-ERROR.txt")).unwrap();
        s.recording_failed(1.0, "original write failure".into());
        let fault = s.recording_fault().unwrap();
        assert_eq!(fault.reason, "original write failure");
        assert!(fault.marker_error.is_some());
        assert!(fault
            .description()
            .contains("Couldn't write the recording-error marker"));
        assert!(!s.allows(Action::Resume));
        s.discard_recording();
        assert!(dir.is_dir());
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn metadata_edits_reverts_and_audio_have_independent_saved_state() {
        let mut s = recording("metadata");
        record(&mut s, 6, 6);
        let original = Metadata {
            watch: "first".into(),
            ..Default::default()
        };
        assert!(!s.metadata_changed(&original), "no prior saved metadata");
        s.mark_saved(6.0, "saved".into(), s.metadata_snapshot(original.clone()));
        assert!(!s.metadata_changed(&original));
        let edited = Metadata {
            watch: "edited".into(),
            ..original.clone()
        };
        assert!(s.metadata_changed(&edited));
        assert_eq!(s.unsaved_s(), 0.0);
        assert!(
            !s.metadata_changed(&original),
            "reverting the edit restores saved meaning"
        );
        record(&mut s, 1, 7);
        assert_eq!(s.unsaved_s(), 1.0);
        assert!(
            !s.metadata_changed(&original),
            "audio alone is not a metadata edit"
        );

        let captured = s.metadata_snapshot(edited.clone());
        // Preparing a save does not commit it: a failure would leave this dirty.
        assert!(s.metadata_changed(&edited));
        s.note_metadata_change();
        s.mark_saved(7.0, "saved".into(), captured);
        assert!(
            s.metadata_changed(&edited),
            "an edit after the captured snapshot remains dirty"
        );
        s.mark_saved(7.0, "saved".into(), s.metadata_snapshot(edited.clone()));
        assert!(!s.metadata_changed(&edited));
        s.clear();
        assert!(!s.metadata_changed(&original));
        s.discard_recording();
    }

    #[test]
    fn extending_a_clipped_settling_range_is_not_a_metadata_edit() {
        let mut s = recording("metadata-settling");
        record(&mut s, 6, 6);
        s.move_to(6.0, Position::DialUp, Position::DialDown)
            .unwrap();
        record(&mut s, 1, 7);
        let key = Metadata::default();
        s.mark_saved(7.0, "saved".into(), s.metadata_snapshot(key.clone()));
        let before = s.take_ranges();
        record(&mut s, 1, 8);
        assert_ne!(
            s.take_ranges(),
            before,
            "the saved range's clipped endpoint advances"
        );
        assert_eq!(s.unsaved_s(), 1.0);
        assert!(!s.metadata_changed(&key));
        s.pause(8.0).unwrap().unwrap();
        s.move_to(8.0, Position::DialDown, Position::CrownUp)
            .unwrap();
        assert!(
            s.metadata_changed(&key),
            "a real position event is different"
        );
        s.discard_recording();
        assert!(!s.metadata_changed(&key));
    }

    #[test]
    fn resuming_a_saved_pending_move_adds_unsaved_settling_metadata() {
        for moved in [false, true] {
            let mut s = recording(if moved {
                "metadata-resume-move"
            } else {
                "metadata-resume"
            });
            record(&mut s, 6, 6);
            s.pause(6.0).unwrap().unwrap();
            if moved {
                s.move_to(6.0, Position::DialUp, Position::DialDown)
                    .unwrap();
            }
            let key = Metadata::default();
            s.mark_saved(6.0, "saved".into(), s.metadata_snapshot(key.clone()));
            assert!(!s.metadata_changed(&key));
            resume_at(&mut s, 12.0);
            assert_eq!(s.unsaved_s(), 0.0);
            // Resume without a move only changes the audio clock. A pending
            // move starts a new settling interval, which is new metadata even
            // before another sample arrives, unlike a clipped endpoint growing.
            assert_eq!(s.metadata_changed(&key), moved);
            assert_eq!(s.settles().len(), usize::from(moved));
            s.discard_recording();
        }
    }

    #[test]
    fn audio_time_leaves_out_pauses_without_position_changes() {
        let mut s = recording("pause");
        record(&mut s, 60, 60);
        s.pause(60.0).unwrap().unwrap();
        assert_eq!(s.audio_of(90.0), Some(60.0));
        resume_at(&mut s, 120.0);
        assert_eq!(s.audio_of(130.0), Some(60.0), "no new sound yet");
        record(&mut s, 10, 130);
        for (elapsed, audio) in [
            (-1.0, 0.0),
            (0.0, 0.0),
            (59.5, 59.5),
            (60.0, 60.0),
            (90.0, 60.0),
            (120.0, 60.0),
            (125.0, 65.0),
            (130.0, 70.0),
            (200.0, 70.0),
        ] {
            assert_eq!(s.audio_of(elapsed), Some(audio), "elapsed {elapsed}");
        }
        assert_eq!(s.take_ranges(), [(None, None, "DU".into())]);
        s.discard_recording();
        assert_eq!(s.audio_of(130.0), None);
    }

    #[test]
    fn repeated_pauses_and_zero_length_boundaries_keep_audio_time() {
        let mut s = recording("repeated");
        record(&mut s, 60, 60);
        s.pause(60.0).unwrap().unwrap();
        resume_at(&mut s, 120.0);
        record(&mut s, 10, 130);
        s.pause(130.0).unwrap().unwrap();
        resume_at(&mut s, 150.0);
        // Pause again before a single new frame arrives.
        s.pause(150.0).unwrap().unwrap();
        resume_at(&mut s, 160.0);
        record(&mut s, 10, 170);
        s.pause(170.0).unwrap().unwrap();
        resume_at(&mut s, 170.0);
        record(&mut s, 10, 180);
        for (elapsed, audio) in [
            (60.0, 60.0),
            (120.0, 60.0),
            (130.0, 70.0),
            (140.0, 70.0),
            (150.0, 70.0),
            (155.0, 70.0),
            (160.0, 70.0),
            (165.0, 75.0),
            (170.0, 80.0),
            (175.0, 85.0),
            (180.0, 90.0),
        ] {
            assert_eq!(s.audio_of(elapsed), Some(audio), "elapsed {elapsed}");
        }
        s.clear();
        assert_eq!(s.audio_of(80.0), Some(80.0), "new session forgets pauses");
        s.discard_recording();
    }

    /// [`Session::elapsed_of`] is the other way from
    /// [`Session::audio_of`], each pause added back; sound that ended at a
    /// pause is at the pause's start.
    #[test]
    fn elapsed_time_adds_back_the_pauses_before_the_sound() {
        let mut s = recording("elapsed-of");
        assert_eq!(s.elapsed_of(0.0), Some(0.0));
        record(&mut s, 60, 60);
        s.pause(60.0).unwrap().unwrap();
        resume_at(&mut s, 120.0);
        record(&mut s, 10, 130);
        s.pause(130.0).unwrap().unwrap();
        resume_at(&mut s, 150.0);
        record(&mut s, 10, 160);
        for (audio, elapsed) in [
            (59.5, 59.5),
            (60.0, 60.0),
            (60.5, 120.5),
            (70.0, 130.0),
            (75.0, 155.0),
            (80.0, 160.0),
        ] {
            assert_eq!(s.elapsed_of(audio), Some(elapsed), "sound {audio}");
            assert_eq!(s.audio_of(elapsed), Some(audio), "elapsed {elapsed}");
        }
        s.discard_recording();
        assert_eq!(s.elapsed_of(59.5), None);
    }

    #[test]
    fn position_settling_ends_in_elapsed_time_even_across_a_pause() {
        for moved_at in [55, 60] {
            let mut s = recording(&format!("settle-{moved_at}"));
            record(&mut s, moved_at, moved_at as u64);
            s.move_to(moved_at as f64, Position::DialUp, Position::DialDown)
                .unwrap();
            if moved_at < 60 {
                record(&mut s, 60 - moved_at, 60);
            }
            s.pause(60.0).unwrap().unwrap();
            resume_at(&mut s, 120.0);
            record(&mut s, 10, 130);
            assert_eq!(
                s.take_ranges(),
                [
                    (Some(0.0), Some(moved_at as f64), "DU".into()),
                    (Some(60.0), None, "DD".into()),
                ],
                "moved at {moved_at}"
            );
            s.discard_recording();
        }
    }

    #[test]
    fn uninterrupted_position_ranges_keep_their_settling_and_undo_behavior() {
        let mut s = recording("uninterrupted");
        record(&mut s, 30, 30);
        s.move_to(30.0, Position::DialUp, Position::DialDown)
            .unwrap();
        record(&mut s, 30, 60);
        s.move_to(60.0, Position::DialDown, Position::CrownUp)
            .unwrap();
        s.move_to(60.0, Position::CrownUp, Position::DialDown)
            .unwrap();
        record(&mut s, 30, 90);
        assert_eq!(
            s.take_ranges(),
            [
                (Some(0.0), Some(30.0), "DU".into()),
                (Some(40.0), None, "DD".into()),
            ]
        );
        s.discard_recording();
    }

    #[test]
    fn position_moved_while_paused_settles_from_resume() {
        let mut s = recording("paused-move");
        record(&mut s, 60, 60);
        s.pause(60.0).unwrap().unwrap();
        s.move_to(60.0, Position::DialUp, Position::CrownUp)
            .unwrap();
        s.move_to(60.0, Position::CrownUp, Position::DialDown)
            .unwrap();
        assert_eq!(
            s.take_ranges(),
            [
                (Some(0.0), Some(60.0), "DU".into()),
                (Some(60.0), None, "DD".into()),
            ]
        );
        resume_at(&mut s, 120.0);
        record(&mut s, 5, 125);
        assert_eq!(
            s.take_ranges()[1].0,
            Some(65.0),
            "unfinished settling is bounded by kept sound"
        );
        record(&mut s, 15, 140);
        assert_eq!(s.settles(), [(120.0, 130.0)]);
        assert_eq!(
            s.take_ranges(),
            [
                (Some(0.0), Some(60.0), "DU".into()),
                (Some(70.0), None, "DD".into()),
            ]
        );
        s.discard_recording();
    }

    /// #1980 (Shane, reopened): a take that starts in the last take's
    /// position and is moved at once has an opening stretch no move
    /// settles. One no longer than the Settle is the watch being handled:
    /// it is saved reading nothing, as `session` and the Watches row read
    /// it, and is in neither the table's stretches nor the positions read.
    /// One just past the Settle is a position, read from the take's start.
    #[test]
    fn an_opening_stretch_no_longer_than_the_settle_is_not_a_position() {
        for (moved_at, handled) in [(2, true), (10, true), (11, false)] {
            let mut s = recording(&format!("opening-{moved_at}"));
            record(&mut s, moved_at, moved_at as u64);
            s.move_to(moved_at as f64, Position::DialUp, Position::DialDown)
                .unwrap();
            record(&mut s, 40, moved_at as u64 + 40);
            let at = moved_at as f64;
            let ranges = s.take_ranges();
            let opening = if handled { at } else { 0.0 };
            assert_eq!(
                ranges,
                [
                    (Some(opening), Some(at), "DU".into()),
                    (Some(at + SETTLE_S), None, "DD".into()),
                ],
                "moved at {moved_at}"
            );
            // Core reads the take's session file as saved (settle_s = 0).
            let entry = |(start_s, end_s, code): (Option<f64>, Option<f64>, String)| {
                timegrapher_core::session::RecordingEntry {
                    file: ".".into(),
                    position: Some(code),
                    start_s,
                    end_s,
                    settle_s: Some(0.0),
                    ..Default::default()
                }
            };
            let m = timegrapher_core::session::Manifest {
                recordings: ranges.into_iter().map(entry).collect(),
                ..Default::default()
            };
            let unread: Vec<bool> = m
                .recordings
                .iter()
                .map(|e| timegrapher_core::take::listed_unread(e, &m))
                .collect();
            assert_eq!(unread, [handled, false], "moved at {moved_at}");
            let du = s.settled_spans(Position::DialDown, Position::DialUp);
            assert_eq!(du.is_empty(), handled, "moved at {moved_at}");
            let read = s.positions_read(Position::DialDown);
            let want: &[Position] = if handled {
                &[Position::DialDown]
            } else {
                &[Position::DialDown, Position::DialUp]
            };
            assert_eq!(read, want, "moved at {moved_at}");
            s.discard_recording();
        }
        // A take of one stretch reads whatever it has.
        let mut s = recording("opening-alone");
        record(&mut s, 2, 2);
        assert_eq!(s.take_ranges(), [(None, None, "DU".into())]);
        assert!(!s
            .settled_spans(Position::DialUp, Position::DialUp)
            .is_empty());
        s.discard_recording();
    }

    /// The events give the stretches, the settling and the spans; a move
    /// back before any beats undoes the move; a move while paused settles
    /// from Resume.
    #[test]
    fn events_give_stretches_settles_and_spans() {
        let mut s = ten();
        s.listen();
        assert_eq!(
            s.position_spans(Position::DialUp),
            [(f64::NEG_INFINITY, f64::INFINITY, Position::DialUp)]
        );
        s.move_to(30.0, Position::DialUp, Position::DialDown)
            .unwrap();
        assert_eq!(
            s.stretches(),
            [(0.0, Position::DialUp), (30.0, Position::DialDown)]
        );
        assert_eq!(s.settles(), [(30.0, 30.0 + SETTLE_S)]);
        assert_eq!(s.settling_now(35.0), Some(true));
        assert_eq!(s.settling_now(41.0), Some(false));
        assert_eq!(s.settling_now(42.0), None);
        assert_eq!(
            s.current_spans(Position::DialDown),
            [(30.0 + SETTLE_S, f64::INFINITY)]
        );
        assert!(!s.in_position(35.0, Position::DialDown));
        assert!(s.in_position(45.0, Position::DialDown));
        // Moved again and straight back before a beat: undone.
        s.move_to(60.0, Position::DialDown, Position::CrownUp)
            .unwrap();
        s.move_to(60.0, Position::CrownUp, Position::DialDown)
            .unwrap();
        assert_eq!(s.stretches().len(), 2, "{:?}", s.stretches());
        // Paused, moved: the settling waits for Resume.
        let mut p = ten();
        p.listen();
        p.pause(20.0).unwrap().unwrap();
        p.move_to(20.0, Position::DialUp, Position::CrownLeft)
            .unwrap();
        assert!(p.settles().is_empty());
        p.resumed_at(80.0);
        assert_eq!(p.settles(), [(80.0, 80.0 + SETTLE_S)]);
        assert_eq!(
            p.position_bands(Position::CrownLeft)
                .iter()
                .map(|b| b.2)
                .collect::<Vec<_>>(),
            ["Dial Up (DU)", "Crown Left (CL, 6H)"]
        );
    }

    /// Each action is done where the table allows it and refused, leaving
    /// the state as it was, everywhere else.
    #[test]
    fn every_action_in_every_state() {
        let since = Instant::now();
        let states = [
            State::Idle,
            State::Listening,
            State::Paused { since },
            State::Replaying,
            State::ReplayStopped,
            State::Analysing,
            State::Analysed,
        ];
        let actions = [
            Action::Pause,
            Action::Resume,
            Action::Move,
            Action::Save,
            Action::Stop,
        ];
        let allowed = |st: State, a: Action| match a {
            Action::Pause => st == State::Listening,
            Action::Resume => st == State::Paused { since },
            Action::Move => matches!(
                st,
                State::Listening | State::Paused { .. } | State::Replaying
            ),
            // No sound kept here, so never.
            Action::Save => false,
            Action::Stop => matches!(st, State::Listening | State::Replaying | State::Analysing),
        };
        for st in states {
            for a in actions {
                let mut s = ten();
                s.set_state(st);
                assert_eq!(s.allows(a), allowed(st, a), "{a:?} in {st:?}");
                let done = match a {
                    Action::Pause => s.pause(5.0).map(|_| ()),
                    Action::Resume => s.resume("test").map(|_| ()),
                    Action::Move => s.move_to(5.0, Position::DialUp, Position::DialDown),
                    Action::Save => continue,
                    Action::Stop => s.stop(5.0).map(|_| ()),
                };
                assert_eq!(done.is_ok(), allowed(st, a), "{a:?} in {st:?}");
                if done.is_err() {
                    assert_eq!(s.state(), st, "{a:?} in {st:?}");
                }
            }
        }
        // Where each one leads.
        let mut s = ten();
        s.listen();
        s.stop(5.0).unwrap().unwrap();
        assert!(s.paused() && s.mic());
        s.resume("test").unwrap();
        assert_eq!(s.state(), State::Listening);
        s.replay();
        s.stop(5.0).unwrap().unwrap();
        assert_eq!(s.state(), State::ReplayStopped);
        s.analyse();
        s.stop(5.0).unwrap().unwrap();
        assert_eq!(s.state(), State::Idle);
    }

    /// The Settle of a take opened with other positions over those recorded
    /// is that of the settling recorded, before the one kept, and stays so
    /// once they are taken off (#4438).
    #[test]
    fn an_opened_takes_settle_is_read_from_under_a_cut_one() {
        use Position::*;
        let recorded = [(0.0, DialUp), (30.0, DialDown), (90.0, DialUp)];
        for kept in [None, Some(45.0)] {
            let mut s = Session::default();
            let shown = [(0.0, DialUp), (30.0, DialDown), (34.0, DialUp)];
            s.load(&shown, &[(30.0, 34.0)]);
            s.load_recorded(&recorded, &[(30.0, 50.0)], DialUp);
            s.load_turns(&[], kept, 95.0);
            assert_eq!(s.settle_read(), 20.0, "{kept:?}");
            s.remove_painting(60.0, DialUp, 95.0);
            assert_eq!(s.settles(), [(30.0, 50.0)]);
            assert_eq!(s.settle_read(), 20.0, "{kept:?}");
        }
        // One a move recorded cut short, painted over since, is still that.
        let mut s = Session::default();
        s.load(&recorded, &[(30.0, 40.0)]);
        let moved = [recorded[0], recorded[1], (40.0, CrownUp), recorded[2]];
        s.load_recorded(&moved, &[(30.0, 40.0)], DialUp);
        s.load_turns(&[], Some(45.0), 95.0);
        assert_eq!(s.settle_read(), 45.0);
    }

    /// An opened take's Settle: the settlings no move, arrival or Stop cut
    /// short say it, before what the take keeps, which one set later can
    /// differ from; with none, the one kept; in an older take, which keeps
    /// none, the middle of those there are (#3889).
    #[test]
    fn an_opened_takes_settle_is_read_from_those_not_cut_short() {
        let opened = |settles: &[(f64, f64)], kept: Option<f64>| {
            let mut s = Session::default();
            let to = [(0.0, Position::DialUp), (30.0, Position::DialDown)];
            let more = [(40.0, Position::CrownUp), (90.0, Position::DialUp)];
            s.load(&[to, more].concat(), settles);
            s.load_turns(&[], kept, 95.0);
            s
        };
        let cut = [(30.0, 40.0), (90.0, 95.0)];
        let one_whole = [(30.0, 40.0), (40.0, 60.0), (90.0, 95.0)];
        for kept in [None, Some(20.0), Some(45.0)] {
            let s = opened(&one_whole, kept);
            assert_eq!(s.settle_read(), 20.0, "{kept:?}");
            assert_eq!(s.settling_left(35.0), Some(15.0), "to its full time");
            assert_eq!(s.settling_left(50.0), Some(10.0), "whole");
            assert_eq!(s.settling_left(92.0), Some(18.0), "past the end");
        }
        assert_eq!(opened(&cut, Some(20.0)).settle_read(), 20.0);
        assert_eq!(opened(&cut, None).settle_read(), 10.0);
        // One arrival after another, with no move between them (#3237).
        let arrivals = [(30.0, 37.0), (37.0, 40.0)];
        assert_eq!(opened(&arrivals, Some(20.0)).settle_read(), 20.0);
        // Never moved, nothing settled: the pane's own, as ever.
        let mut still = Session::default();
        still.load(&[], &[]);
        still.load_turns(&[], Some(45.0), 95.0);
        assert_eq!(still.settle_read(), crate::guided::SETTLE_S);
        // Only one set anew goes into the take with its positions.
        assert_eq!(still.settle_reset(), None);
        let mut s = opened(&cut, Some(20.0));
        assert_eq!(s.settle_reset(), None);
        s.resettle(3.0);
        assert_eq!(s.settle_reset(), Some(3.0));
    }
}
