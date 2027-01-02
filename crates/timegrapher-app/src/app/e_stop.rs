//! The E-STOP and All Clear (#3285, Hugh 200's spec, issuecomment-7824886198).
//!
//! **The stop.** Esc, from anywhere in the app, is caught once a frame
//! before egui or any widget reads the input ([`catch_esc`], from
//! `raw_input_hook`), so no dialog, menu or field ever gets it. It stops
//! every servo stand on every station at once: a move under way stops
//! where the stand is, its torque off, as core's stop leaves it (Hugh 200,
//! issuecomment-7824951005), and no move starts on a held stand until All
//! Clear. Each held stand's servos are read back; one that can't be read
//! is "Not known", and can't be resumed before Set Up. Esc with no stand
//! paired anywhere does nothing, and Esc never resumes anything.
//!
//! **While held.** Every take keeps recording. Nothing heard from the
//! stop until All Clear counts for any position: the stretch is masked
//! in the take, as a card turn is (#3265). A Positions Test or Dynamic
//! Poise measuring on a held stand pauses. The status bar shows a red
//! chip, and the station's Current Position card says so, each opening
//! the All Clear sheet.
//!
//! **All Clear.** One row per held station, ticked unless its stand
//! isn't known. Resume finishes each ticked stand's interrupted turn
//! (asking first whether it matches its drawing, where core lost track
//! of it), and its test settles and measures that position again.
//! Unticked stands stay held. Giving a test or a plan step its measuring
//! time back is the next step of #3285; this one starts the position's
//! settle and measure again.

use super::stand_turn::{HeldAt, TestStand};
use super::*;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Weak};
use timegrapher_core::plan;
use timegrapher_core::stand::pairing::{self, StandId};
use timegrapher_core::stand::turn::Turner;
pub(super) use timegrapher_core::stand::window::QUIT_WAIT;

/// The held station's Current Position card, under its name, and the
/// Stand pane's state line.
pub(crate) const HELD_LINE: &str = "Held by E-STOP";
/// The held station's Current Position card, in place of its buttons:
/// short enough to sit whole on one line in the rect Stop Esc fills.
/// The hatch, the red chip and its hover already say it is held (#3359).
pub(crate) const HELD_BUTTON: &str = "All Clear…";
/// The sheet's title.
pub(crate) const TITLE: &str = "All Clear";
/// The sheet's foot line.
pub(crate) const FOOT: &str =
    "Each stand finishes or repeats its turn, settles, then its test goes on.";
/// A row whose station has nothing running.
pub(crate) const FREE: &str = "Free listen: nothing to resume";
/// Where a stand is when it couldn't be read back.
pub(crate) const NOT_KNOWN: &str = "Not known";
/// The sheet's buttons.
pub(crate) const KEEP_ALL: &str = "Keep All Held";
/// A row whose stand is being read back: it can't be ticked yet.
pub(crate) const READING: &str = "Reading where it stopped…";
/// Where a stand is that isn't plugged in, and what Resume does then.
pub(crate) const NOT_CONNECTED: &str = "Not connected";
pub(crate) const LET_GO: &str =
    "It can't turn. Plug it in, or click Resume to go on listening without it.";
/// [`LET_GO`] where Set Up moved the watch and the stand was to turn it
/// back: nothing heard then is in the position named (#3625).
pub(crate) const LET_GO_BACK: &str =
    "It can't turn the watch back. Plug it in, or click Resume to stop listening.";
/// Set Up, on a row whose stand isn't known.
pub(crate) const SET_UP: &str = "Set Up…";

/// The status bar's chip: "E-STOP: 2 stands held · All Clear…".
pub(crate) fn chip(n: usize) -> String {
    let stands = if n == 1 { "stand" } else { "stands" };
    format!("E-STOP: {n} {stands} held · All Clear…")
}

/// What stopped every stand: Esc, or the red Stop  Esc button on the
/// Current Position card or the Stand pane (Hugh 200 on #3290).
pub(crate) const BY_ESC: &str = "Esc";
pub(crate) const BY_BUTTON: &str = "the Stop button";

/// The sheet's line under its title, the stop at `at`, local time, by
/// `by` ([`BY_ESC`] or [`BY_BUTTON`]).
pub(crate) fn stopped_line(at: &str, by: &str) -> String {
    format!(
        "Stopped at {at} by {by}. Each stand stopped where it was and won't move until it's \
         resumed. Untick any stand to keep it held."
    )
}

/// The default button: "Resume 2 Stands".
pub(crate) fn resume_button(n: usize) -> String {
    let stands = if n == 1 { "Stand" } else { "Stands" };
    format!("Resume {n} {stands}")
}

/// A row's red line when its stand isn't known: its fault, in core's
/// words.
pub(crate) fn unknown_line(why: &str) -> String {
    format!("The stand couldn't be read back ({why}). Set Up first")
}

/// Where a stand is that has yet to make its first turn, to `to`.
pub(crate) fn not_yet_at(to: &str) -> String {
    format!("Not yet at {to}")
}

/// Where a stand stopped part way: "Between 6 Down and 9 Down".
pub(crate) fn between(from: &str, to: &str) -> String {
    format!("Between {from} and {to}")
}

/// Whether the raw input holds Esc pressed.
pub(crate) fn esc_in(raw: &egui::RawInput) -> bool {
    (raw.events.iter()).any(|e| is_esc(e) && matches!(e, egui::Event::Key { pressed: true, .. }))
}

fn is_esc(e: &egui::Event) -> bool {
    let esc = egui::Key::Escape;
    matches!(e, egui::Event::Key { key, .. } if *key == esc)
}

/// Whether the raw input holds Esc pressed, and take every Esc out of it
/// first (#3285): egui, its dialogs, menus, fields and drags never see
/// it, so the E-STOP is its only job.
pub(crate) fn catch_esc(raw: &mut egui::RawInput) -> bool {
    let pressed = esc_in(raw);
    raw.events.retain(|e| !is_esc(e));
    pressed
}

/// Where the pointer goes as Esc lets go of a button: far outside the
/// window.
const AWAY: f32 = -1e5;

/// Whether Esc let go of the mouse this frame: a tab it dragged stays where
/// it was.
pub(super) fn drag_let_go(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        i.events
            .contains(&egui::Event::PointerMoved(egui::pos2(AWAY, AWAY)))
    })
}

/// Esc in `raw` lets go of what the mouse and the keys hold, so nothing
/// pressed before it acts after it: a button held down isn't clicked as it
/// comes up, and a held key's repeats, `let_go`, are dropped until the key
/// comes up (#3649).
fn let_go_at_esc(
    let_go: &mut std::collections::HashSet<egui::Key>,
    ctx: &egui::Context,
    raw: &mut egui::RawInput,
) {
    use egui::{Event, PointerButton as Button};
    let (mut down, mut keys, mut at) = ctx.input(|i| {
        let mut down = vec![Button::Primary, Button::Secondary, Button::Middle];
        down.retain(|b| i.pointer.button_down(*b));
        (down, i.keys_down.clone(), i.pointer.latest_pos())
    });
    for e in std::mem::take(&mut raw.events) {
        match &e {
            Event::Key { pressed: true, .. } if is_esc(&e) => {
                let_go.extend(keys.drain());
                for button in down.drain(..) {
                    // Moved far away first, its release is no click.
                    raw.events.push(Event::PointerMoved(egui::pos2(AWAY, AWAY)));
                    raw.events.push(Event::PointerButton {
                        pos: at.unwrap_or(egui::pos2(AWAY, AWAY)),
                        button,
                        pressed: false,
                        modifiers: raw.modifiers,
                    });
                }
            }
            // Let go where this window can't hear it; egui forgets its keys
            // too.
            Event::WindowFocused(false) => {
                keys.clear();
                let_go.clear();
            }
            Event::Key { key, pressed, .. } => {
                match pressed {
                    true if let_go.contains(key) => continue,
                    true => keys.insert(*key),
                    false => keys.remove(key) | let_go.remove(key),
                };
            }
            Event::PointerMoved(pos) => at = Some(*pos),
            Event::PointerButton {
                pos,
                button,
                pressed,
                ..
            } => {
                at = Some(*pos);
                down.retain(|b| b != button);
                if *pressed {
                    down.push(*button);
                }
            }
            _ => {}
        }
        raw.events.push(e);
    }
}

/// An E-STOP holding stands, until each is given the All Clear.
pub(crate) struct EStop {
    /// When it stopped, local time ("14:32").
    pub(super) at: String,
    /// What stopped it first: [`BY_ESC`] or [`BY_BUTTON`].
    pub(super) by: &'static str,
    /// One row per held station, in station order.
    pub(super) rows: Vec<Row>,
    /// The All Clear sheet is open.
    pub(super) open: bool,
    /// Set Up was open last frame: as it closes, each stand not known is
    /// read back again (Walter 253 on #3289).
    set_up_open: bool,
    /// The sheet was open last frame: as it opens, too, so a stand turned
    /// by hand meanwhile is read where it is (Walter 299 on #3687).
    was_open: bool,
    /// When the ports were last listed for a stand that couldn't be read
    /// (#3444): every [`pairing::LIST_EVERY_S`].
    listed: Option<Instant>,
}

/// A held station on the All Clear sheet.
pub(crate) struct Row {
    pub(super) station: usize,
    /// Ticked to resume.
    pub(super) tick: bool,
    /// Its stand read back where it stopped, when nothing of a test's
    /// held it open: under way, or done (`Err` with why it couldn't be).
    read: Option<Read>,
    /// Its stand's controller isn't plugged in: it can't turn, so it can
    /// be let go (#3444). None until a read of it fails.
    unplugged: Option<bool>,
}

impl Row {
    fn new(station: usize) -> Row {
        Row {
            station,
            tick: true,
            read: None,
            unplugged: None,
        }
    }
}

/// A stand's read-back when no test had it open.
enum Read {
    Reading(Receiver<Result<(), String>>),
    /// Under way when the E-STOP was pressed again: its answer isn't
    /// taken, and the stand is read afresh once it ends, as its port
    /// opens for one at a time (#3419).
    Stale(Receiver<Result<(), String>>),
    Done(Result<(), String>),
}

impl Read {
    /// Take in the answer, if it has come; none to be read afresh.
    fn follow(self) -> Option<Read> {
        let (rx, stale) = match &self {
            Read::Reading(rx) => (rx, false),
            Read::Stale(rx) => (rx, true),
            Read::Done(_) => return Some(self),
        };
        let done = match rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return Some(self),
            Err(TryRecvError::Disconnected) => Err("it stopped answering".into()),
        };
        (!stale).then_some(Read::Done(done))
    }

    /// This read once the E-STOP is pressed again.
    fn again(self) -> Option<Read> {
        match self {
            Read::Reading(rx) | Read::Stale(rx) => Some(Read::Stale(rx)),
            Read::Done(_) => None,
        }
    }
}

/// What a row says, worked out from what the station's bench does.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowWords {
    pub(crate) name: String,
    /// The station's mark before its name (#3225).
    pub(crate) mark: super::stations::Mark,
    /// Where the stand is.
    pub(crate) at: String,
    /// What resumes, or the red line when the stand isn't known.
    pub(crate) resumes: String,
    /// False when the stand isn't known: it can't be ticked, unless it
    /// isn't plugged in.
    pub(crate) known: bool,
    /// Its read-back is under way (#3419).
    pub(crate) reading: bool,
    /// It isn't known and isn't plugged in (#3444).
    pub(crate) unplugged: bool,
}

impl RowWords {
    /// Whether the row can be ticked: its stand was read back, or can't
    /// turn as it isn't plugged in.
    fn can_go(&self) -> bool {
        self.known || self.unplugged
    }

    /// Whether its stand was read and couldn't be: Set Up first.
    fn unknown(&self) -> bool {
        !self.can_go() && !self.reading
    }
}

/// Whether stand `id`'s controller is plugged in now: lists the ports
/// and opens none.
fn plugged_in(id: &StandId) -> bool {
    #[cfg(test)]
    if super::stand_turn::tests::OPENER.with(|o| o.borrow().is_some()) {
        return !tests::UNPLUGGED.with(std::cell::Cell::get);
    }
    !pairing::connected(std::slice::from_ref(id)).is_empty()
}

/// Read stand `id`'s servos back where it is, on a thread of its own: it
/// moves nothing. In a test on this thread, the test's stand.
fn read_back(
    id: StandId,
    names: timegrapher_core::position_names::PositionNames,
) -> Receiver<Result<(), String>> {
    let (tx, rx) = mpsc::channel();
    #[cfg(test)]
    if let Some(open) = super::stand_turn::tests::OPENER.with(|o| o.borrow().clone()) {
        let _ = tx.send(open().and_then(|mut s| s.pose().map(|_| ())));
        return rx;
    }
    let _ = std::thread::Builder::new()
        .name("stand read back".into())
        .spawn(move || {
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let read = timegrapher_core::stand::turn::Turner::open(&id, stop, names)
                .and_then(|mut t| t.pose().map(|_| ()));
            let _ = tx.send(read);
        });
    rx
}

/// Open each of `stands` once more, on a thread of its own, which takes its
/// torque off: one unplugged part way through a turn goes on with nothing
/// here driving it (#3655). One not plugged in, or held open by its own
/// thread, is refused.
fn let_go(stands: impl Iterator<Item = StandId>) -> Option<Weak<AtomicBool>> {
    let stands: Vec<StandId> = stands.collect();
    if stands.is_empty() {
        return None;
    }
    let ends = Arc::new(AtomicBool::new(true));
    let ending = Arc::downgrade(&ends);
    let _ = std::thread::Builder::new()
        .name("stands let go".into())
        .spawn(move || {
            for id in stands {
                drop(Turner::open(&id, Arc::clone(&ends), Default::default()));
            }
        });
    Some(ending)
}

/// Now, local time, as the sheet says when it stopped.
pub(super) fn local_now() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// egui's memory key for a press on the card's Held button this frame.
pub(super) fn open_id() -> egui::Id {
    egui::Id::new("all clear open")
}

impl TimegrapherApp {
    /// Esc in `raw` lets go of what is held down ([`let_go_at_esc`]).
    pub(super) fn let_go_at_esc(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let_go_at_esc(&mut self.esc_let_go, ctx, raw);
    }

    /// Take Esc out of `raw` before egui reads it, noting it pressed.
    pub(super) fn catch_esc(&mut self, raw: &mut egui::RawInput) {
        self.esc_pressed |= catch_esc(raw);
    }

    /// At the frame's start: the E-STOP, when Esc was pressed, and each
    /// held bench's span kept open. Whether it was, for
    /// [`Self::e_stop_over_the_frame`].
    pub(super) fn e_stop_if_pressed(&mut self) -> bool {
        let esc = std::mem::take(&mut self.esc_pressed);
        if esc {
            self.e_stop();
        }
        if self.e_stop.is_some() || self.stands.hold.is_some() || !self.stands.backs.is_empty() {
            for b in 0..self.bench_count() {
                self.with_bench(b, |a| a.held_span());
            }
        }
        esc
    }

    /// At the frame's end, Esc pressed in it: a click taken in the same
    /// frame may have started a move or cleared the stop, so all stops
    /// again. On a slow frame the two can come together.
    pub(super) fn e_stop_over_the_frame(&mut self, esc: bool) {
        if esc {
            self.e_stop();
        }
    }

    /// While this bench's station is held and listening, the held span is
    /// open, from the press or from when listening began, and the
    /// watch's settling goes on through it: nothing heard counts until
    /// All Clear (Norm 247 on #3289).
    pub(super) fn held_span(&mut self) {
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        let Some(now) = now.filter(|_| self.held_here() && self.running()) else {
            return;
        };
        if self.bench.test.e_stop_from.is_none() {
            self.bench.test.e_stop_from = Some(now);
            if self.settles_now() {
                self.bench.session.start_settle(now);
            }
            self.mask_engine();
        }
        self.held_settling(Some(now));
    }

    /// Listening stops while held: the held span closes at the take's
    /// end, masked, so the take is saved without it; listening again
    /// opens a new one (Norm 247 on #3289).
    pub(super) fn close_held_span(&mut self) {
        self.close_not_known();
        let from = self.bench.test.e_stop_from.take();
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        // A test's turn under way ends with it, masked too (#3749).
        let turn = (self.bench.test.guided.as_mut()).and_then(|t| t.turning_from.take());
        self.mask_turn(turn, now);
        self.mask_turn(from, now);
        // The hold's own settle goes with it: masked, it settles nothing,
        // and the time read before it stays the position's (#3305). Not
        // where the press cut a settle still running: nothing was read
        // before it, so the stretch still ended in settle (Norm 256).
        let cut = |f: f64| (self.bench.session.settles().iter()).any(|s| s.0 < f && s.1 == f);
        if let (Some(from), Some(now)) = (from.filter(|&f| !cut(f)), now) {
            self.bench.session.unsettle(from, now);
            self.bench.take.rev.breaks += 1;
        }
        self.mask_engine();
    }

    /// Esc pressed (#3285): every servo stand on every station stops where
    /// it is and is held until All Clear. With no stand paired anywhere,
    /// nothing happens.
    pub(super) fn e_stop(&mut self) {
        self.e_stop_by(BY_ESC);
    }

    /// The red Stop  Esc button pressed: the E-STOP, as Esc.
    pub(super) fn stop_pressed(&mut self) {
        self.e_stop_by(BY_BUTTON);
    }

    /// The E-STOP, by `by`, which the All Clear sheet names. Every stand
    /// the app has open is told to stop before anything is logged or
    /// written, whatever its station's menu says now, on every bench
    /// (#3416), and so are Set Up's and the one Find Pairs moves (#3417).
    fn e_stop_by(&mut self, by: &'static str) {
        let mut held: Vec<usize> = Vec::new();
        for b in 0..self.bench_count() {
            held.extend(self.with_bench(b, |a| a.stop_bench()).flatten());
        }
        // Set Up's jog or Try It move stops too, and it moves nothing by
        // itself after.
        if let Some(s) = self.stands.setup.as_mut() {
            s.e_stop();
        }
        self.e_stop_set_up_opening();
        if let Some(id) = self.stands.find.e_stop() {
            self.stand_motion(&id).set_lost(true);
        }
        // A step the cursor waits on never lands on a held stand (Hugh
        // 200 on #3290).
        for b in 0..self.bench_count() {
            self.with_bench(b, |a| a.bench.test.cursor = None);
        }
        held.extend((0..self.stations.len()).filter(|&i| self.stations[i].stand.is_some()));
        held.sort_unstable();
        held.dedup();
        if held.is_empty() {
            return;
        }
        // One press is said once: it stops all again at the frame's end
        // (#3609).
        if !held.iter().all(|&i| self.e_stop_holds(i)) {
            applog::info("E-STOP: every stand stopped and held");
        }
        for b in 0..self.bench_count() {
            self.with_bench(b, |a| {
                if !a.bench.take_only && held.contains(&a.bench.station) {
                    a.pause_bench();
                }
            });
        }
        let e = self.e_stop.get_or_insert_with(|| EStop {
            at: local_now(),
            by,
            rows: Vec::new(),
            open: false,
            set_up_open: false,
            was_open: false,
            listed: None,
        });
        // Read afresh: nothing read before this press says where a stand
        // is now (#3419).
        for r in &mut e.rows {
            r.read = r.read.take().and_then(Read::again);
            r.unplugged = None;
        }
        for i in held {
            if !e.rows.iter().any(|r| r.station == i) {
                e.rows.push(Row::new(i));
            }
        }
        e.rows.sort_by_key(|r| r.station);
        // The read-backs, which let each stand go, wait for Set Up to
        // close, and its own port may have been unplugged under it.
        if self.stands.setup.is_some() {
            let_go((self.stations.iter()).filter_map(|s| s.stand.clone()));
        }
        self.e_stop_follow();
    }

    /// Whether the E-STOP holds station `i`'s stand.
    pub(super) fn e_stop_holds(&self, i: usize) -> bool {
        (self.e_stop.iter()).any(|e| e.rows.iter().any(|r| r.station == i))
    }

    /// Whether the E-STOP, or Set Up opened during its take (#3348),
    /// holds this bench's station's stand.
    pub(super) fn held_here(&self) -> bool {
        let i = self.bench.station;
        !self.bench.take_only && (self.e_stop_holds(i) || self.set_up_holds(i))
    }

    /// Whether this bench's station's stand is held and stays still: not
    /// one turning back after Set Up closed, which only the E-STOP holds.
    pub(super) fn held_still(&self) -> bool {
        let i = self.bench.station;
        self.held_here() && (self.e_stop_holds(i) || !self.set_up_turns_back(i))
    }

    /// Every stand this bench's tests, run, plan or card hold open.
    pub(super) fn bench_stands(&mut self) -> Vec<&mut TestStand> {
        let test = &mut self.bench.test;
        let mut v: Vec<&mut TestStand> = Vec::new();
        v.extend(test.stand.as_mut());
        v.extend(test.card_turn.as_mut().map(|t| t.stand_mut()));
        v.extend((test.reserve_stand.as_mut()).and_then(|r| r.stand_mut()));
        v
    }

    /// Where the stand of bench `b`'s station is read, by a thread of the
    /// bench's that has its port open; or none, as Set Up had its port,
    /// or nothing has it open: it is read back on its own.
    fn bench_reads(&mut self) -> Option<Option<Result<(), String>>> {
        let open = self.bench_stands().iter().any(|s| !s.lent());
        open.then(|| self.bench_held_at().map(|h| h.read))
    }

    /// A stand opened for this bench's test, run or plan: while Set Up
    /// holds its station, opened only once Set Up closes (#3348); and
    /// [`Self::held_if_stopped`].
    pub(super) fn open_test_stand(
        &self,
        id: StandId,
        motion: std::sync::Arc<super::stand_turn::Motion>,
    ) -> TestStand {
        let lent = !self.bench.take_only && self.set_up_holds(self.bench.station);
        self.held_if_stopped(TestStand::open_as(id, self.position_names, motion, lent))
    }

    /// A stand just opened for this bench: held at once while the E-STOP
    /// or Set Up holds its station, so it turns nothing before All Clear
    /// or Set Up closes.
    pub(super) fn held_if_stopped(&self, mut s: TestStand) -> TestStand {
        if self.held_here() {
            s.hold();
        }
        s
    }

    /// The E-STOP on this bench: each stand it holds open stops and is
    /// held; a test measuring pauses. The held span opens the same frame
    /// ([`Self::held_span`]).
    pub(super) fn hold_bench(&mut self) {
        self.stop_bench();
        self.pause_bench();
    }

    /// Quitting: every moving stand stops where it is, on every bench, and
    /// none moves after (#3587). One a test, run, plan or card turns is
    /// waited for as it is dropped. Set Up's and Find Pairs' threads are
    /// given back, to wait for ([`Self::wait_for_stands`]), each by a flag
    /// it lets go of once its stand's torque is off; one of a Set Up
    /// closed just before quitting too.
    pub(super) fn stop_stands_to_quit(&mut self) -> Vec<Weak<AtomicBool>> {
        for b in 0..self.bench_count() {
            self.with_bench(b, |a| {
                for s in a.bench_stands() {
                    s.let_go();
                }
            });
        }
        // Set Up stops as it is dropped, and a hold keeps its flag.
        self.stands.setup = None;
        self.stands.hold = None;
        self.stands.backs.clear();
        let mut ending = std::mem::take(&mut self.stands.set_ups);
        ending.extend(self.stands.find.stop_to_quit());
        ending.extend(let_go(
            (self.stations.iter()).filter_map(|s| s.stand.clone()),
        ));
        ending
    }

    /// Wait until each of `ending` has ended, its stand's torque off, for
    /// at most `limit`, so a stand that doesn't answer can't keep the app
    /// from closing.
    pub(super) fn wait_for_stands(ending: &[Weak<AtomicBool>], limit: Duration) {
        let asked = Instant::now();
        while ending.iter().any(|f| f.strong_count() > 0) {
            if asked.elapsed() > limit {
                applog::warn("Quit: a stand didn't answer in time, so its torque may be on");
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Each stand this bench holds open stops and is held: its station,
    /// if it holds any.
    fn stop_bench(&mut self) -> Option<usize> {
        let mut stands = self.bench_stands();
        for s in &mut stands {
            s.hold();
        }
        (!stands.is_empty()).then_some(self.bench.station)
    }

    /// What this bench runs pauses, its stand held.
    fn pause_bench(&mut self) {
        self.plan_hold(plan_run::plan_clock());
        // The card's turn no longer goes on: the status bar says so
        // (Walter 253 on #3289).
        let said = (self.message.as_ref()).is_some_and(|(m, _)| m == HELD_LINE);
        if self.bench.test.card_turn.is_some() && !said {
            self.info_msg(HELD_LINE.into());
        }
        let Some(now) = self.bench.recording.live.as_ref().map(|l| l.duration_s()) else {
            return;
        };
        // A cycled run's visit stops counting its time (Norm 245 on
        // #3285).
        if let Some(c) = (self.bench.test.reserve.as_mut()).and_then(|t| t.cycle.as_mut()) {
            c.hold(now);
        }
        let Some(t) = self.bench.test.guided.as_mut() else {
            return;
        };
        if t.stand_moving || t.is_paused() || t.readings.is_some() {
            return;
        }
        t.hold(now);
    }

    /// All Clear on this bench: its stands go on, and the held stretch is
    /// masked. A test or cycled visit held part way settles, then
    /// measures the time it had left: the held stretch, to the end of
    /// that settle, is owed back and masked (Norm 245 on #3285). A turn
    /// still to finish settles the watch at its arrival; otherwise it
    /// settles from now, with a break (Norm 247 on #3289).
    fn clear_bench(&mut self) {
        let turning = self.bench_turning();
        self.release_bench();
        self.resume_bench(turning);
    }

    /// Whether a held stand of this bench's was stopped part way through
    /// a turn, which it finishes as it resumes.
    pub(super) fn bench_turning(&mut self) -> bool {
        self.bench_held_at().is_some_and(|h| h.to.is_some())
    }

    /// Let this bench's held stands go on: a turn stopped part way
    /// finishes; one lent to Set Up is opened afresh and turns back.
    pub(super) fn release_bench(&mut self) {
        let card = (self.bench.test.card_turn.as_ref()).filter(|t| t.turns_back());
        if let Some(p) = card.and_then(|t| t.going_to()) {
            self.info_msg(plan::words::card_turning(p.name_in(self.position_names)));
        }
        for s in self.bench_stands() {
            s.release();
        }
    }

    /// [`Self::clear_bench`] once its stands are released, `turning` if
    /// one was held part way through a turn. Where Set Up changed the
    /// stand's set-up while held, the measurement held part way measures
    /// its whole time again: the held stretch, masked, starts back where
    /// it began (Norm 258 on #3348).
    pub(super) fn resume_bench(&mut self, turning: bool) {
        // The card's turn goes on, and the status bar says so again; one
        // that had arrived has nothing left to say, and a move-through's
        // banner says where it goes.
        let through = self.move_through().is_some();
        let going = (self.bench.test.card_turn.as_mut())
            .filter(|_| !through)
            .and_then(|t| t.going_to().filter(|_| !t.stand_mut().catching_up()));
        let held = (self.message.as_ref()).is_some_and(|(m, _)| m == HELD_LINE);
        match going {
            Some(p) if held => {
                self.info_msg(plan::words::card_turning(p.name_in(self.position_names)));
            }
            None if held => self.message = None,
            _ => {}
        }
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        let mut from = self.bench.test.e_stop_from.take();
        if std::mem::take(&mut self.bench.test.set_up_changed) {
            if let (Some(n), Some(f)) = (now, from) {
                from = Some(self.hold_whole(n).map_or(f, |w| w.min(f)));
            }
        }
        // Sound from while it was held is still to come: masked with it.
        let late = self.late_s();
        let now = now.map(|n| n + late);
        let mut settle = now.map_or(0.0, |n| self.owed_settle(n));
        self.mask_turn(from, now.map(|n| n + settle));
        if let (Some(from), Some(now)) = (from, now) {
            if !turning && self.settles_now() {
                self.bench.session.settle_after_turn(from, now);
                self.bench.take.rev.breaks += 1;
                settle = settle.max(self.bench.session.settle_len());
            }
        }
        // A plan's step starts or ends only once that settle is over.
        self.plan_unhold(plan_run::plan_clock(), settle);
        // The hold's open mask goes, the hold itself now masked (#3298).
        self.mask_engine();
        // Set Up left the stand who knows where: masked on, with no gap
        // (#3657).
        if let Some(now) = now {
            self.not_known_from(now);
        }
    }

    /// Set Up changed the held stand's set-up (Norm 258 on #3348): the
    /// test, cycled visit or timed plan step held part way measures its
    /// whole time again. Where it began to be measured, in the take's
    /// sound, `now` heard; none when nothing was being measured.
    fn hold_whole(&mut self, now: f64) -> Option<f64> {
        let test = &mut self.bench.test;
        let guided = test.guided.as_mut().and_then(guided::Test::hold_whole);
        let cycle = (test.reserve.as_mut()).and_then(|t| t.cycle.as_mut());
        let cycle = cycle.and_then(|c| c.hold_whole());
        let plan = self.plan_hold_whole(now);
        [guided, cycle, plan].into_iter().flatten().reduce(f64::min)
    }

    /// At All Clear at `now`: the settle a test or cycled visit held part
    /// way takes before measuring the time it had left, its own; the
    /// held stretch runs to its end. None held: none.
    fn owed_settle(&mut self, now: f64) -> f64 {
        let test = &mut self.bench.test;
        if let Some(t) = test.guided.as_mut().filter(|t| t.is_held()) {
            t.unhold(now + t.settle_s);
            return t.settle_s;
        }
        let cycle = (test.reserve.as_mut()).and_then(|t| t.cycle.as_mut());
        match cycle.filter(|c| c.is_held()) {
            Some(c) => {
                let s = c.settle_s();
                c.unhold(now + s);
                s
            }
            None => 0.0,
        }
    }

    /// The stretch the strip hatches as held now: from the E-STOP to
    /// what is heard, while this bench's station is held.
    pub(super) fn e_stop_masked(&self) -> Option<(f64, f64)> {
        let from = self.bench.test.e_stop_from?;
        let now = self.bench.recording.live.as_ref()?.duration_s();
        (now > from).then_some((from, now))
    }

    /// Whether `row`'s stand is read by its bench, and what it read
    /// ([`Self::bench_reads`]).
    fn row_bench_reads(&mut self, station: usize) -> Option<Option<Result<(), String>>> {
        let b = self.bench_index_of(station)?;
        self.with_bench(b, |a| a.bench_reads())?
    }

    /// Take in the read-backs that have come, and read each stand that
    /// nothing has open and that hasn't been read since the E-STOP.
    pub(super) fn e_stop_follow(&mut self) {
        let set_up = self.stands.setup.is_some();
        let Some(e) = self.e_stop.as_mut() else {
            return;
        };
        let closed = std::mem::replace(&mut e.set_up_open, set_up) && !set_up;
        let opened = !std::mem::replace(&mut e.was_open, e.open) && e.open;
        // Which stands are plugged in, now and then: one plugged in again
        // is read again, and one that isn't can be let go (#3444).
        let every = Duration::from_secs_f64(pairing::LIST_EVERY_S);
        let list = e.listed.is_none_or(|t| t.elapsed() >= every);
        if list {
            e.listed = Some(Instant::now());
        }
        // One port, one user: Set Up, Find or a look may have it. Not a
        // stand turning back after Set Up: its own bench reads it.
        let busy = set_up
            || (self.stands.hold.as_ref()).is_some_and(|h| !h.turns_back_on(h.station))
            || self.stands.find.running()
            || self.stands.finding.is_some();
        let names = self.position_names;
        for k in 0..self.e_stop.as_ref().map_or(0, |e| e.rows.len()) {
            let Some(station) = (self.e_stop.as_ref()).map(|e| e.rows[k].station) else {
                return;
            };
            let id = self.stations.get(station).and_then(|s| s.stand.clone());
            let by_bench = self.row_bench_reads(station);
            let Some(r) = self.e_stop.as_mut().map(|e| &mut e.rows[k]) else {
                return;
            };
            r.read = r.read.take().and_then(Read::follow);
            let failed = match &by_bench {
                Some(at) => matches!(at, Some(Err(_))),
                None => matches!(r.read, Some(Read::Done(Err(_)))),
            };
            // Set Up closed, or the sheet opened: a stand not known is read
            // back again (Walter 253 on #3289).
            let mut again = (closed || opened && !busy) && failed;
            if let (true, true, Some(id)) = (list || r.unplugged.is_none(), failed, &id) {
                let was = r.unplugged.replace(!plugged_in(id));
                again |= was == Some(true) && r.unplugged == Some(false);
                // Plugged in, it may not have heard: let go again.
                if !again && r.unplugged == Some(false) {
                    let_go([id.clone()].into_iter());
                }
            }
            if again {
                (r.read, r.tick, r.unplugged) = (None, true, None);
            }
            if let (None, None, false, Some(id)) = (&r.read, &by_bench, busy, id) {
                r.read = Some(Read::Reading(read_back(id, names)));
                r.read = r.read.take().and_then(Read::follow);
            }
            if let (true, Some(b)) = (again, self.bench_index_of(station)) {
                // Its thread's own port failed: closed, so the stand is
                // read on a fresh one.
                self.with_bench(b, |a| a.bench_stands().iter_mut().for_each(|s| s.lend()));
            }
        }
    }

    /// Where the held stand of this bench's station is, read back by the
    /// thread of a stand it holds open: the first that has answered.
    pub(super) fn bench_held_at(&mut self) -> Option<HeldAt> {
        self.bench_stands()
            .into_iter()
            .find_map(|s| s.held_at.as_deref().cloned())
    }

    /// What resumes on this bench at All Clear: the turn it finishes `to`,
    /// or, Set Up having had its stand, the one `back` (#3625).
    pub(super) fn resumes_words(&self, to: Option<&str>, back: Option<&str>) -> String {
        let names = self.position_names;
        let finishes = |name: &str| match (to, back) {
            (Some(to), _) => format!("{name}: finishes the turn to {to}, then settles"),
            (None, Some(back)) => format!("{name}: turns back to {back}, then settles"),
            (None, None) => format!(
                "{name}: settles at {}, then measures the time it had left",
                self.watch_at().name_in(names)
            ),
        };
        if let Some(r) = self.bench.test.plan_run.as_ref() {
            if let Some(i) = self.plan_step() {
                let steps = &r.run.plan.steps;
                let short = steps.get(i).map_or("", plan::words::step_name);
                return format!(
                    "{}, step {} of {}: {short}",
                    plan::words::TEST_PLAN,
                    i + 1,
                    steps.len()
                );
            }
        }
        if let Some(t) = self
            .bench
            .test
            .guided
            .as_ref()
            .filter(|_| self.guided_running())
        {
            return finishes(t.kind.name());
        }
        if self.reserve_running() {
            return finishes("Power Reserve Test");
        }
        match (to, back) {
            (Some(to), _) => format!("Current Position: finishes the turn to {to}"),
            (None, Some(back)) => format!("Current Position: turns back to {back}"),
            (None, None) => FREE.to_string(),
        }
    }

    /// Row `row`'s words, from what station's bench does and where its
    /// stand was read back.
    pub(super) fn row_words(&mut self, row: usize) -> Option<RowWords> {
        let names = self.position_names;
        let e = self.e_stop.as_ref()?;
        let r = e.rows.get(row)?;
        let station = r.station;
        let unplugged = r.unplugged == Some(true);
        // A row whose station has no stand now has nothing to read.
        let own = match &r.read {
            _ if self.stations.get(station)?.stand.is_none() => Some(Ok(())),
            Some(Read::Done(d)) => Some(d.clone()),
            _ => None,
        };
        let read = self.row_bench_reads(station).unwrap_or(own);
        let name = self.station_title(station);
        let (at, resumes, let_go) = match self.bench_index_of(station) {
            Some(b) => self.with_bench(b, |a| {
                let held = a.bench_held_at();
                // A card's turn opens its stand afresh, the card already at
                // the turn's end: it began where the card's turn last was.
                let was = (a.bench.test.card_turn.as_ref())
                    .map_or_else(|| a.shown_position(), |t| t.at());
                let card = was.name_in(names);
                // As the card says it: left by Set Up who knows where, it
                // names none either (#3657).
                let here = match a.stand_lost() || a.position_not_known() {
                    true => NOT_KNOWN.to_string(),
                    // An opened take's position isn't the stand's (#3992).
                    false if a.opened_position() => {
                        let id = a.station().stand.as_ref();
                        let motion = id.and_then(|id| a.stands.motions.get(id));
                        (motion.and_then(|m| m.last_stop()))
                            .map_or(NOT_KNOWN.to_string(), |s| s.words_in(names).to_string())
                    }
                    false => card.to_string(),
                };
                let to = (held.as_ref().and_then(|h| h.to.as_ref())).map(|s| s.words_in(names));
                let from = (held.as_ref().and_then(|h| h.from.as_ref())).map(|s| s.words_in(names));
                let began = held.as_ref().is_some_and(|h| h.began);
                // Lent to Set Up, which left it somewhere else: it turns
                // back to the last stop it got to, or the card's.
                let lent = a.bench_stands().iter().any(|s| s.lent());
                let back = (lent && to.is_none()).then(|| from.clone().unwrap_or(card.into()));
                let card_back = (a.bench.test.card_turn.as_ref()).is_some_and(|t| t.turns_back());
                let let_go = match back.is_some() || card_back {
                    true => LET_GO_BACK,
                    false => LET_GO,
                };
                let at = match (from, &to) {
                    _ if back.is_some() => not_yet_at(back.as_deref().unwrap_or(card)),
                    // A test begun while held, at the position the card
                    // already shows (#3458), or the card's stand stopped
                    // as it turned back after Set Up (#3625).
                    (None, Some(to)) if !began && *to == here || card_back && *to == card => {
                        not_yet_at(to)
                    }
                    // Its first turn, from nobody knows where (#3449).
                    (None, Some(_)) if here == NOT_KNOWN => here,
                    // Stopped as it turned back after Set Up, to where it
                    // was before it.
                    (Some(from), Some(to)) if from == *to => not_yet_at(to),
                    (from, Some(to)) => between(from.as_deref().unwrap_or(&here), to),
                    (from, None) => from.unwrap_or(here),
                };
                (at, a.resumes_words(to.as_deref(), back.as_deref()), let_go)
            })?,
            None => (String::new(), FREE.to_string(), LET_GO),
        };
        let (at, resumes) = match &read {
            None => (String::new(), READING.to_string()),
            Some(Err(_)) if unplugged => (NOT_CONNECTED.to_string(), let_go.to_string()),
            Some(Err(why)) => (NOT_KNOWN.to_string(), unknown_line(why)),
            Some(Ok(())) => (at, resumes),
        };
        Some(RowWords {
            name,
            mark: self.station_mark(station),
            at,
            resumes,
            known: read == Some(Ok(())),
            reading: read.is_none(),
            unplugged: unplugged && matches!(read, Some(Err(_))),
        })
    }

    /// All Clear with every ticked row read back.
    #[cfg(test)]
    pub(super) fn all_clear(&mut self) {
        let ticked = |e: &EStop| (e.rows.iter().filter(|r| r.tick).map(|r| r.station)).collect();
        let go = self.e_stop.as_ref().map(ticked);
        self.all_clear_for(go.unwrap_or_default());
    }

    /// All Clear pressed: the stands of stations `go`, ticked and read
    /// back or not plugged in, resume; the others stay held, and so does
    /// the chip while any is.
    fn all_clear_for(&mut self, go: Vec<usize>) {
        let Some(e) = self.e_stop.as_mut() else {
            return;
        };
        e.rows.retain(|r| !go.contains(&r.station));
        if e.rows.is_empty() {
            self.e_stop = None;
        } else if let Some(e) = self.e_stop.as_mut() {
            e.open = false;
        }
        applog::info(&format!("All Clear: {} stands resume", go.len()));
        // One lent to Set Up under the hold turns back first (#3348).
        let go: Vec<usize> = (go.into_iter())
            .filter(|&i| !self.all_clear_after_set_up(i))
            .collect();
        for b in 0..self.bench_count() {
            self.with_bench(b, |a| {
                let i = a.bench.station;
                // Set Up still holds it: it resumes as Set Up closes.
                if !a.bench.take_only && go.contains(&i) && !a.set_up_holds(i) {
                    a.clear_bench();
                }
            });
        }
    }

    /// The card's Held button, pressed: the All Clear sheet opens.
    pub(super) fn held_button(&self, ui: &mut egui::Ui, rect: egui::Rect) {
        let pressed = position_card::red_button(ui, rect, HELD_BUTTON);
        if pressed.on_hover_text(HELD_LINE).clicked() {
            ui.data_mut(|d| d.insert_temp(open_id(), true));
        }
    }

    /// The status bar's red chip while any stand is held; clicked, the
    /// All Clear sheet opens.
    pub(super) fn e_stop_chip(&mut self, ui: &mut egui::Ui) {
        let Some(e) = self.e_stop.as_mut() else {
            return;
        };
        let pal = theme::pal(ui);
        let text = RichText::new(chip(e.rows.len())).color(Color32::WHITE);
        let chip = egui::Button::new(text)
            .fill(pal.bad)
            .corner_radius(theme::CONTROL_RADIUS);
        if ui.add(chip).clicked() {
            e.open = true;
        }
    }

    /// The All Clear sheet, while open; and each frame, the read-backs
    /// taken in.
    pub(super) fn all_clear_dialog(&mut self, ctx: &egui::Context) {
        self.e_stop_follow();
        let pressed = ctx.data_mut(|d| d.remove_temp::<bool>(open_id()));
        let Some(e) = self.e_stop.as_mut() else {
            return;
        };
        e.open |= pressed == Some(true);
        // With nobody at the window too, a stand plugged in again is let go
        // (Walter 299 on #3687).
        ctx.request_repaint_after(Duration::from_secs_f64(pairing::LIST_EVERY_S));
        if !e.open {
            return;
        }
        // A read-back under way, or a stand plugged in or out, shows.
        ctx.request_repaint_after(Duration::from_millis(100));
        let (at, by) = (e.at.clone(), e.by);
        let n = e.rows.len();
        let words: Vec<RowWords> = (0..n).filter_map(|r| self.row_words(r)).collect();
        let Some(e) = self.e_stop.as_mut() else {
            return;
        };
        // A stand not known can't be ticked.
        for (r, w) in e.rows.iter_mut().zip(&words) {
            r.tick &= !w.unknown();
        }
        let going = |rows: &[Row]| -> Vec<usize> {
            let go = rows.iter().zip(&words);
            (go.filter(|(r, w)| r.tick && w.can_go()))
                .map(|(r, _)| r.station)
                .collect()
        };
        let mut choice = None;
        let mut set_up = None;
        let modal = theme::sheet(egui::Id::new("all clear")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(TITLE).font(theme::semibold(15.0)));
            ui.add(egui::Label::new(stopped_line(&at, by)).wrap());
            ui.add_space(6.0);
            for (r, w) in e.rows.iter_mut().zip(&words) {
                ui.horizontal(|ui| {
                    // Not ticked while it is read back: its tick is kept.
                    let mut off = false;
                    let tick = if w.can_go() { &mut r.tick } else { &mut off };
                    ui.add_enabled(w.can_go(), egui::Checkbox::without_text(tick));
                    super::stations::mark(ui, w.mark);
                    ui.label(RichText::new(&w.name).strong());
                    ui.label(&w.at);
                });
                ui.indent(("all clear row", r.station), |ui| {
                    let pal = theme::pal(ui);
                    let line = RichText::new(&w.resumes).size(12.0);
                    match w.unknown() {
                        false => ui.add(egui::Label::new(line.color(pal.text_secondary)).wrap()),
                        true => ui.label(line.color(pal.bad)),
                    };
                    if w.unknown() && ui.button(SET_UP).clicked() {
                        set_up = Some(r.station);
                    }
                });
            }
            ui.add_space(6.0);
            ui.add(egui::Label::new(FOOT).wrap());
            ui.add_space(8.0);
            let resume = resume_button(going(&e.rows).len());
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(theme::Role::Cancel, KEEP_ALL, ""),
                    DialogButton::new(theme::Role::Default, &resume, "")
                        .enabled_unless(!going(&e.rows).is_empty(), "Tick a stand to resume"),
                ],
            );
        });
        // A click outside keeps them all held, as Keep All Held.
        if choice == Some(0) || (choice.is_none() && modal.should_close()) {
            e.open = false;
        }
        if choice == Some(1) {
            let go = going(&e.rows);
            self.all_clear_for(go);
        }
        if let Some(i) = set_up {
            if let Some(e) = self.e_stop.as_mut() {
                e.open = false;
            }
            self.open_settings(Tab::Stations);
            self.set_up_held_stand(ctx, i);
        }
    }
}

/// A frame of `draw` with `raw`, its Esc caught first and the E-STOP
/// run, as `raw_input_hook` and `update` do in the app.
#[cfg(test)]
pub(crate) fn esc_frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    mut raw: egui::RawInput,
    mut draw: impl FnMut(&mut TimegrapherApp, &egui::Context),
) -> egui::FullOutput {
    app.let_go_at_esc(ctx, &mut raw);
    app.catch_esc(&mut raw);
    let esc = app.e_stop_if_pressed();
    let out = ctx.run(raw, |ctx| draw(app, ctx));
    app.e_stop_over_the_frame(esc);
    out
}

#[cfg(test)]
#[path = "e_stop_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "e_stop_quit_tests.rs"]
mod quit_tests;

#[cfg(test)]
#[path = "e_stop_reach_tests.rs"]
mod reach_tests;
