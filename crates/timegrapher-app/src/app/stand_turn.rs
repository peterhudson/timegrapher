//! A station's stand turning the watch for its bench's guided test
//! (#3030, "During a test"; S9b). With a stand picked for the station,
//! the Positions Test and the Dynamic Poise Test don't wait for the
//! watch to be turned by hand: the stand turns it to the first position
//! before the test begins, and on to the next as each is measured. Its
//! torque is off from the end of each move, so it settles and is
//! measured as when turned by hand. As each measurement starts and ends
//! the stand reads both servos back, and core notes a reading it moved
//! more than 1° during under the test's table. With no stand the user
//! turns the watch as before.
//!
//! The stand's controller is opened as the test begins and held by a
//! thread of the test's own, so a move never holds up the window. Stop
//! Test, the test's end, quitting, or the stand failing stops any move
//! where the stand is, its torque off ([`TestStand`]). A failed powered
//! turn leaves the test to be stopped. A reading core refuses to start
//! (a servo more than 2° from the position, Norm 200 on #3182) is a
//! failure too: the stand stops, and the step's measurement is given up,
//! so nothing is kept against a position the stand isn't at. Every move,
//! read-back and note is core's
//! ([`timegrapher_core::stand::turn`]).

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::JoinHandle;
use timegrapher_core::plan;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::setup;
use timegrapher_core::stand::turn::{TestOrder, Turner, Unready};
use timegrapher_core::stop::Stop;

/// Why the stand stops when listening stops under its test.
const LISTENING_STOPPED: &str = "listening stopped";
/// Why a turn failed when the stand's thread ended with no answer.
const STOPPED_ANSWERING: &str = "it stopped answering";

/// What a test asks of its stand: core's [`Turner`], or one in a test.
pub(crate) trait Drive: Send {
    /// Turn the watch to `stop`, a named position, a dial stop or typed
    /// angles (#3062), waiting until it is there, torque off.
    fn turn(&mut self, stop: Stop) -> Result<(), String>;
    /// A reading starts: both servos read.
    fn reading_starts(&mut self) -> Result<(), String>;
    /// The reading of the position labelled `label` ends: core's note
    /// when the stand moved during it.
    fn reading_ends(&mut self, label: &str) -> Option<String>;
    /// While the test waits: read both servos, so every turn is followed
    /// (#3099).
    fn tick(&mut self) {}
}

impl Drive for Turner {
    fn turn(&mut self, stop: Stop) -> Result<(), String> {
        Turner::turn(self, stop)
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        Turner::reading_starts(self)
    }
    fn reading_ends(&mut self, label: &str) -> Option<String> {
        Turner::reading_ends(self, label)
    }
    fn tick(&mut self) {
        if let Err(e) = Turner::tick(self) {
            applog::info(&format!("stand: the cable wind wasn't kept: {e}"));
        }
    }
}

/// What the test asks its stand's thread to do.
#[derive(Debug, PartialEq)]
enum Ask {
    Turn(Stop),
    Start,
    /// End the reading open: of step `step`, labelled `label`, to note;
    /// `None` for one given up (Restart, Pause), whose note isn't kept.
    End(Option<(usize, String)>),
}

/// What the stand's thread answers.
#[derive(Debug, PartialEq)]
enum Answer {
    /// The watch is where the last turn asked.
    Arrived,
    /// The stand couldn't be opened, or failed to turn the watch, and
    /// why: its torque is off, and it does nothing more.
    Failed(String),
    /// Step `step`'s reading ended, with core's note when flagged.
    Ended(usize, Option<String>),
    /// Core refused to start the reading, and why: the stand isn't at the
    /// position (Norm 200 on #3182). Its torque is off, and it does
    /// nothing more.
    NotStarted(String),
}

/// The thread that holds the stand while its test runs. It ends when the
/// test lets the stand go, or once a turn fails; dropping the stand
/// switches its torque off where it is.
fn run(
    open: impl FnOnce() -> Result<Box<dyn Drive>, String>,
    asks: Receiver<Ask>,
    answers: Sender<Answer>,
) {
    let mut stand = match open() {
        Ok(s) => s,
        Err(e) => {
            let _ = answers.send(Answer::Failed(e));
            return;
        }
    };
    loop {
        // Waiting, the stand is read every tick, so a turn by hand (or a
        // knock) is followed through every full turn (#3099).
        let ask = match asks.recv_timeout(setup::FOLLOW_EVERY) {
            Ok(ask) => ask,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                stand.tick();
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let answer = match ask {
            Ask::Turn(stop) => match stand.turn(stop) {
                Ok(()) => Answer::Arrived,
                Err(e) => Answer::Failed(e),
            },
            // One that fails to start ends the stand's part in the test:
            // no reading is kept against a position not reached (Norm 200
            // on #3182, Norm 212 on #3185).
            Ask::Start => match stand.reading_starts() {
                Ok(()) => continue,
                Err(e) => Answer::NotStarted(e),
            },
            Ask::End(of) => {
                let label = of.as_ref().map_or("", |(_, l)| l.as_str());
                let note = stand.reading_ends(label);
                match of {
                    Some((step, _)) => Answer::Ended(step, note),
                    None => continue,
                }
            }
        };
        let failed = matches!(answer, Answer::Failed(_) | Answer::NotStarted(_));
        if answers.send(answer).is_err() || failed {
            break;
        }
    }
}

/// A station's stand while its bench's guided test runs: its thread, and
/// the step whose reading is open on it.
pub(crate) struct TestStand {
    /// Gone once the test lets the stand go: the thread then ends.
    asks: Option<Sender<Ask>>,
    answers: Receiver<Answer>,
    /// Set to stop a move part way, torque off.
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// The step whose reading is open on the stand.
    reading: Option<usize>,
}

/// Why stand `id` can't turn the watch in a test, from the stands'
/// settings, by the check [`TestStand::open`]'s [`Turner::open`] makes
/// ([`Turner::unready`]). On a test thread whose stands are the test's
/// own, [`tests::UNREADY`] says.
pub(super) fn unready(id: &StandId) -> Option<Unready> {
    #[cfg(test)]
    if tests::OPENER.with(|o| o.borrow().is_some()) {
        return tests::UNREADY.with(std::cell::Cell::get);
    }
    Turner::unready(id)
}

/// Why a test whose order is `order` can't start on stand `id`: a stop
/// its limits place off the operating range, or a turn between them that
/// leaves it ([`Turner::order_refusal`], Norm 200 on #3144). On a test
/// thread whose stands are the test's own, [`tests::ORDER`] says (none
/// unset).
pub(super) fn order_refusal(
    id: &StandId,
    order: &TestOrder,
    names: PositionNames,
) -> Option<String> {
    #[cfg(test)]
    if tests::OPENER.with(|o| o.borrow().is_some()) {
        return tests::ORDER
            .with(|o| o.borrow().clone())
            .and_then(|check| order.refusal(|stops| check(stops, names)));
    }
    Turner::order_refusal(id, order, names)
}

impl TestStand {
    /// Open stand `id` for a test: its thread opens the controller now.
    /// A refusal names positions in `names`, the user's Position Names.
    pub(super) fn open(id: StandId, names: PositionNames) -> TestStand {
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(test)]
        if let Some(open) = tests::OPENER.with(|o| o.borrow().clone()) {
            return TestStand::with(stop, move || open());
        }
        let flag = Arc::clone(&stop);
        TestStand::with(stop, move || {
            Turner::open(&id, flag, names).map(|t| Box::new(t) as Box<dyn Drive>)
        })
    }

    /// A stand opened by `open` on a thread of its own, stopped by `stop`.
    pub(crate) fn with(
        stop: Arc<AtomicBool>,
        open: impl FnOnce() -> Result<Box<dyn Drive>, String> + Send + 'static,
    ) -> TestStand {
        let (asks, asked) = mpsc::channel();
        let (answered, answers) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("stand test".into())
            .spawn(move || run(open, asked, answered))
            .ok();
        TestStand {
            asks: Some(asks),
            answers,
            stop,
            thread,
            reading: None,
        }
    }

    fn ask(&self, ask: Ask) {
        if let Some(a) = &self.asks {
            let _ = a.send(ask);
        }
    }

    /// Turn the watch to `stop`, outside a guided test (a plan's Hold a
    /// Position, #3062): [`Self::answer`] says when it is there.
    pub(super) fn turn(&mut self, stop: Stop) {
        self.ask(Ask::Turn(stop));
    }

    /// The stand's answer to [`Self::turn`], once it has come: there, or
    /// why it couldn't turn the watch (its torque then off). None while
    /// it turns.
    pub(super) fn answer(&mut self) -> Option<Result<(), String>> {
        loop {
            match self.answers.try_recv() {
                Ok(Answer::Arrived) => return Some(Ok(())),
                Ok(Answer::Failed(why) | Answer::NotStarted(why)) => return Some(Err(why)),
                Ok(Answer::Ended(..)) => {}
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return Some(Err(STOPPED_ANSWERING.into())),
            }
        }
    }

    /// The test is done with the stand: a move under way stops where it
    /// is, torque off, and nothing more is asked. Answers already on their
    /// way still come in, the last reading's note among them.
    pub(crate) fn let_go(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.asks = None;
    }
}

/// However the test's stand goes (the test ends, the app quits), a move
/// under way stops, and the thread is waited for, so its torque is off
/// before the app goes.
impl Drop for TestStand {
    fn drop(&mut self) {
        self.let_go();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl TimegrapherApp {
    /// A Positions Test's stops, for a test on its own or in a plan.
    fn positions_stops(&self, list: guided::List) -> Vec<Stop> {
        match list {
            guided::List::Mine => self.my_list.stops.clone(),
            l => l.order().iter().map(|p| p.core().into()).collect(),
        }
    }

    /// The turns Start Test checks, including the Power Reserve cycle.
    pub(super) fn guided_stops(&self, kind: NewTake) -> TestOrder {
        let test = &self.bench.test;
        let stops = match kind {
            NewTake::PowerReserve => {
                let cycle =
                    self.reserve_stand_positions(&test.reserve_positions, test.positions_list);
                return TestOrder::with_cycle(Vec::new(), &cycle);
            }
            NewTake::Poise => Stop::poise(self.bench.test.poise_stops.into()).unwrap_or_default(),
            NewTake::Positions => {
                let list = test
                    .guided_earlier
                    .as_ref()
                    .map_or(test.positions_list, guided::FullWind::list);
                self.positions_stops(list)
            }
            _ => Vec::new(),
        };
        TestOrder::once(stops)
    }

    /// The turns Start Plan and Resume check on the station picked.
    /// Cycling the list needs a named position (#3114). Steps after
    /// Run Down never start, as the watch has stopped.
    pub(super) fn plan_stops(
        &self,
        steps: &[plan::Step],
        list: guided::List,
    ) -> Result<TestOrder, &'static str> {
        let mut out = Vec::new();
        for step in steps {
            match step {
                plan::Step::PositionsTest { .. } => out.extend(self.positions_stops(list)),
                plan::Step::DynamicPoise { stops } => {
                    out.extend(Stop::poise((*stops).into()).unwrap_or_default());
                }
                plan::Step::RunDown { positions } => {
                    let cycle = self.reserve_stand_positions(positions, list);
                    if matches!(positions, plan::RunDownPositions::CycleList) && cycle.is_empty() {
                        return Err(reserve_cycle::NO_NAMED_STOP);
                    }
                    return Ok(TestOrder::with_cycle(out, &cycle));
                }
                plan::Step::HoldAPosition { .. } => out.extend(step.held().map(Stop::from)),
            }
        }
        Ok(TestOrder::once(out))
    }

    /// Why a test in `order` can't start on this station's stand, its
    /// stops or the turns between them off the operating range: Start,
    /// Start Plan and Resume are greyed by it, and nothing moves (Norm
    /// 200 on #3144, 7676648348 item 3). None with no stand.
    pub(super) fn stand_order_why_not(&self, order: &TestOrder) -> Option<String> {
        let id = self.station().stand.as_ref()?;
        order_refusal(id, order, self.position_names)
    }

    /// Open the station's stand and turn the watch to the first step or
    /// back to a paused step after a reading was refused. A retry can
    /// only use the stand this test started on.
    pub(super) fn stand_begins_test(&mut self) {
        let station = self.bench.station;
        let stand = self
            .stations
            .get(station)
            .and_then(|s| s.stand.clone())
            .map(|id| (station, id));
        let Some(test) = self.bench.test.guided.as_mut() else {
            return;
        };
        if test.retry_on_stand() && test.stand != stand {
            test.stand = None;
            return;
        }
        let Some((_, id)) = stand else { return };
        if test.kind == guided::Kind::Complication {
            return;
        }
        test.stand = Some((station, id.clone()));
        applog::info(&format!("stand turns the test's watch: {}", id.detail()));
        self.test_stand_turns(TestStand::open(id, self.position_names));
    }

    /// `stand` turns the watch to this step's stop. The test waits for it.
    fn test_stand_turns(&mut self, stand: TestStand) {
        let Some(test) = self.bench.test.guided.as_mut() else {
            return;
        };
        test.stand_moving = true;
        stand.ask(Ask::Turn(test.this_stop().clone()));
        self.bench.test.stand = Some(stand);
    }

    /// The test's stand let go as the test ends (Stop Test, or its last
    /// position measured): a move stops where it is, torque off; the last
    /// reading's note still comes in.
    pub(super) fn stand_test_ended(&mut self) {
        if let Some(s) = self.bench.test.stand.as_mut() {
            s.let_go();
        }
    }

    /// Follow this bench's guided test with its stand, each frame, shown
    /// or not: take in what the stand did, start and end the read-back
    /// with each measurement, and turn the watch on once a position is
    /// measured.
    pub(super) fn follow_stand(&mut self) {
        let now = self.bench.recording.live.as_ref().map(|l| l.duration_s());
        self.follow_stand_at(now);
    }

    /// [`Self::follow_stand`] at `now` in the take's sound.
    fn follow_stand_at(&mut self, now: Option<f64>) {
        let Some(stand) = self.bench.test.stand.as_ref() else {
            return;
        };
        let mut answers = Vec::new();
        let gone = loop {
            match stand.answers.try_recv() {
                Ok(a) => answers.push(a),
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        for a in answers {
            self.stand_answered(a, now);
        }
        // Its thread has ended, every answer taken in.
        if gone {
            self.bench.test.stand = None;
            return;
        }
        // Listening stopped under the test (an input that failed): the
        // stand stops too.
        let held = self
            .bench
            .test
            .stand
            .as_ref()
            .is_some_and(|s| s.asks.is_some());
        if held && !self.running() {
            return self.stand_failed(LISTENING_STOPPED.into(), now);
        }
        let (Some(now), Some(stand), Some(test)) = (
            now,
            self.bench.test.stand.as_mut(),
            self.bench.test.guided.as_mut(),
        ) else {
            return;
        };
        if stand.asks.is_none() {
            return;
        }
        let phase = test.tick(now);
        follow_reading(stand, test, phase);
        // Measured, with a position to come: on to it.
        if phase == guided::Phase::Turn && !test.stand_moving {
            if let Some(next) = test.next_stop().cloned() {
                test.stand_moving = true;
                stand.ask(Ask::Turn(next));
            }
        }
    }

    /// What the stand's thread answered, at `now` in the take's sound.
    fn stand_answered(&mut self, a: Answer, now: Option<f64>) {
        match a {
            Answer::Ended(step, Some(note)) => {
                if let Some(t) = self.bench.test.guided.as_mut() {
                    t.note_stand(step, note);
                }
            }
            Answer::Ended(_, None) => {}
            Answer::Arrived => self.stand_arrived(now),
            Answer::Failed(why) => self.stand_failed(why, now),
            Answer::NotStarted(why) => self.stand_not_at_position(why, now),
        }
    }

    /// Core refused to start the reading at `now`: the stand isn't at the
    /// position. It stops as after a failed turn, and the step's
    /// measurement is given up (Pause), so no row or Average takes it;
    /// Resume repeats the turn and arrival check (#3144, 7677382311).
    fn stand_not_at_position(&mut self, why: String, now: Option<f64>) {
        if let (Some(test), Some(now)) = (self.stand_stopped(why), now) {
            test.stand_moving = false;
            test.pause(now);
        }
    }

    /// The stand has turned the watch where it was asked: the test settles
    /// there from `now`. On from a position measured, as Start pressed
    /// does, so the take notes the move.
    fn stand_arrived(&mut self, now: Option<f64>) {
        let Some(test) = self.bench.test.guided.as_mut() else {
            return;
        };
        if !std::mem::take(&mut test.stand_moving) {
            return;
        }
        if test.retry_on_stand() {
            if let Some(now) = now {
                test.stand_fault = None;
                self.apply_guided_action(guided::Action::Resume, now);
            }
            return;
        }
        let measured = test.stretches().len() > test.step;
        if let (true, Some(now)) = (measured, now) {
            self.apply_guided_action(guided::Action::Next, now);
        }
    }

    /// The stand couldn't be opened or failed to turn the watch: its torque
    /// is off. A failed turn leaves the test to be stopped, saying why.
    /// One not yet begun waits paused.
    fn stand_failed(&mut self, why: String, now: Option<f64>) {
        let Some(test) = self.stand_stopped(why) else {
            return;
        };
        test.stand = None;
        let moving = std::mem::take(&mut test.stand_moving);
        let begun = test.began_s().is_some();
        if let (true, false, Some(now)) = (moving, begun, now) {
            test.pause(now);
        }
    }

    /// Let go of the controller and keep the reason on the step panel.
    fn stand_stopped(&mut self, why: String) -> Option<&mut guided::Test> {
        applog::info(&format!("stand stopped turning the test's watch: {why}"));
        if let Some(s) = self.bench.test.stand.as_mut() {
            s.let_go();
        }
        let test = self.bench.test.guided.as_mut()?;
        test.stand_fault = Some(why);
        Some(test)
    }
}

/// Start the stand's read-back as a measurement starts, and end it as it
/// ends: measured, its note is kept for that step; given up (Restart,
/// Pause), it isn't.
fn follow_reading(stand: &mut TestStand, test: &guided::Test, phase: guided::Phase) {
    let measuring = matches!(phase, guided::Phase::Measuring(_));
    match stand.reading {
        Some(step) if !measuring || step != test.step => {
            let measured = test.stretches().len() > step;
            stand.ask(Ask::End(measured.then(|| (step, test.row_label(step)))));
            stand.reading = None;
        }
        _ => {}
    }
    if measuring && stand.reading.is_none() {
        stand.ask(Ask::Start);
        stand.reading = Some(test.step);
    }
}

#[cfg(test)]
#[path = "stand_turn_tests.rs"]
pub(crate) mod tests;
