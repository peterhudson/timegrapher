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
//! where the stand is, its torque off ([`TestStand`]); after a failure the
//! test stops and says why (Hugh 179 on #3146). A reading core refuses to
//! start (a servo more than 2° from the position, Norm 200 on #3182) is a
//! failure too: the step's measurement is given up, so nothing is kept
//! against a position the stand isn't at. Every move, read-back and note
//! is core's ([`timegrapher_core::stand::turn`]).
//!
//! **Confirm once** (plan #3198 step 3). Before a stand turns the watch
//! for the first time since the app started or last lost track of it,
//! its thread reads where both servos are, and the app draws the stand
//! there and asks whether it matches ([`TimegrapherApp::stand_confirm_dialog`]).
//! Yes carries across tests and plans until core loses track of the stand
//! ([`Turner::confirmed`]); No turns nothing and opens Set Up at Match.

use super::stand_drawing::{Pose, StandDrawing};
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::sync::Mutex;
use std::thread::JoinHandle;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::power_reserve::{cycle, LeftOut};
use timegrapher_core::stand::bench::Details;
use timegrapher_core::stand::live::Live;
use timegrapher_core::stand::note::Fault;
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::setup;
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::stop::Stop;

/// Why the stand stops when listening stops under its test.
const LISTENING_STOPPED: &str = "listening stopped";
/// Why a turn failed when the stand's thread ended with no answer.
const STOPPED_ANSWERING: &str = "it stopped answering";
/// Why a stand in a test has no Details to give.
const NO_DETAILS: &str = "this stand can't read its servos";
/// Why the stand turns nothing after the person said it doesn't match
/// its drawing.
const NOT_MATCHED: &str = "you said it doesn't match its drawing";
/// Why a plan's step whose time ran out while that was still asked ended.
pub(super) const NOT_ANSWERED: &str = "nobody said whether it matches its drawing";

/// What a test asks of its stand: core's [`Turner`], or one in a test.
pub(crate) trait Drive: Send {
    /// Turn the watch to `stop`, a named position or typed angles
    /// (#3062), waiting until it is there, torque off.
    fn turn(&mut self, stop: Stop) -> Result<(), String>;
    /// A reading starts: both servos read.
    fn reading_starts(&mut self) -> Result<(), String>;
    /// The reading ends: core's fault when it is flagged.
    fn reading_ends(&mut self) -> Option<Fault>;
    /// Whether the person has said the stand matches its drawing since
    /// the app last lost track of it (core's [`Turner::confirmed`]).
    fn confirmed(&self) -> bool;
    /// Where both servos read, to draw the stand there and ask.
    fn pose(&mut self) -> Result<setup::Pose, String>;
    /// The person said the stand matches its drawing.
    fn confirm(&mut self);
    /// A cycled run's visit starts, or ends: both servos read, and why
    /// when the stand isn't in place (core's [`Turner::visit_starts`],
    /// [`Turner::visit_ends`]).
    fn visit_starts(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn visit_ends(&mut self) -> Result<(), String> {
        Ok(())
    }
    /// A reading of a test nobody watches ends (core's
    /// [`Turner::reading_held`]).
    fn reading_held(&mut self, _whole: bool) -> Result<Option<Fault>, String> {
        Ok(self.reading_ends())
    }
    /// Whether the last failure was a stand found off its position (core's
    /// [`Turner::moved`]).
    fn moved(&self) -> bool {
        false
    }
    /// Whether an unattended run carries on after the failure just given
    /// (core's [`Turner::carries_on`]).
    fn carries_on(&mut self) -> bool {
        false
    }
    /// The Stand pane's Details (#3342): both servos read, as core reads
    /// them. Moves nothing.
    fn details(&mut self) -> Result<Details, String> {
        Err(NO_DETAILS.into())
    }
    /// Tell `live` what both servos read as it turns, for the Stand pane
    /// (#3510).
    fn tell(&mut self, _live: Live) {}
}

impl Drive for Turner {
    fn turn(&mut self, stop: Stop) -> Result<(), String> {
        Turner::turn(self, stop)
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        Turner::reading_starts(self)
    }
    fn reading_ends(&mut self) -> Option<Fault> {
        Turner::reading_ends(self)
    }
    fn confirmed(&self) -> bool {
        Turner::confirmed(self)
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        Turner::pose(self)
    }
    fn confirm(&mut self) {
        Turner::confirm(self)
    }
    fn visit_starts(&mut self) -> Result<(), String> {
        Turner::visit_starts(self)
    }
    fn visit_ends(&mut self) -> Result<(), String> {
        Turner::visit_ends(self)
    }
    fn reading_held(&mut self, whole: bool) -> Result<Option<Fault>, String> {
        Turner::reading_held(self, whole)
    }
    fn moved(&self) -> bool {
        Turner::moved(self)
    }
    fn carries_on(&mut self) -> bool {
        Turner::carries_on(self)
    }
    fn details(&mut self) -> Result<Details, String> {
        Turner::details(self)
    }
    fn tell(&mut self, live: Live) {
        Turner::tell(self, live)
    }
}

/// What the test asks its stand's thread to do.
#[derive(Debug, PartialEq)]
enum Ask {
    Turn(Stop),
    Start,
    /// End the reading open: of this step, to note; `None` for one given
    /// up (Restart, Pause), whose fault isn't kept.
    End(Option<usize>),
    /// A cycled run's visit starts to be measured, its Settle over: read
    /// both servos (#3415).
    VisitStarts,
    /// It ends, or in one position runs another Each Position: read them
    /// again, before anything drives the stand.
    VisitEnds,
    /// The person's answer to [`Answer::Confirm`]: whether the stand
    /// matches its drawing.
    Confirm(bool),
    /// The E-STOP (#3285): read both servos back where the stand stopped.
    Held,
    /// All Clear (#3285): wakes a thread waiting while held. A stand
    /// lent to Set Up is taken back, opened afresh.
    Release,
    /// Set Up opens on the held stand while its take goes on (#3348): its
    /// port closes, so Set Up can open it, until the next release.
    Lend,
    /// The Stand pane's Details (#3342): read both servos, moving nothing,
    /// on the thread that holds the controller, so its port is never
    /// opened twice. Answered whenever the thread isn't turning, into
    /// [`Flags`]' `details`.
    Details,
}

impl Ask {
    /// Whether what the stand reads for it says if the sound is used: a
    /// cycled run's visit, or a test's reading when `unattended`.
    fn judged(&self, unattended: bool) -> bool {
        match self {
            Ask::VisitStarts | Ask::VisitEnds => true,
            Ask::Start | Ask::End(_) => unattended,
            _ => false,
        }
    }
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
    Ended(usize, Option<Fault>),
    /// Core refused to start the reading, and why: the stand isn't at the
    /// position (Norm 200 on #3182). Its torque is off, and it does
    /// nothing more.
    NotStarted(String),
    /// A cycled run's visit held to its end.
    VisitHeld,
    /// A cycled run's visit under way is left out, or what a plan's test
    /// measures in a position, and whether the run carries on; otherwise
    /// why it doesn't follows (#3415, #3855).
    LeftOut(LeftOut, bool),
    /// A cycled run's turn found the stand off the position it was sent
    /// to, and the run carries on.
    Missed,
    /// The stand isn't confirmed (plan #3198 step 3): the person is to
    /// say whether it matches its drawing at this pose. It turns nothing
    /// until then.
    Confirm(setup::Pose),
    /// Held by the E-STOP (#3285): both servos read back where the stand
    /// stopped, or why they couldn't be; the turn it stopped part way,
    /// if one was under way; the last stop it got to since it opened.
    Held(HeldAt),
}

/// Where an E-STOP left a stand, as its thread read it back (#3285).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeldAt {
    /// Both servos read back, or why they couldn't be.
    pub(crate) read: Result<(), String>,
    /// The turn stopped part way, if one was under way.
    pub(crate) to: Option<Stop>,
    /// The last stop it got to since it opened.
    pub(crate) from: Option<Stop>,
    /// Whether the turn to `to` had begun to move.
    pub(crate) began: bool,
}

/// A stand thread's flags (#3285): `stop` stops a move part way, torque
/// off (core's); `held` is set from the E-STOP until All Clear, and no
/// move starts while it is; `gone` once the test lets the stand go, so a
/// release never clears a stop the test asked for; `lent` once the
/// thread has closed the stand's port for Set Up, or ended (#3348).
#[derive(Clone, Default)]
pub(crate) struct Flags {
    stop: Arc<AtomicBool>,
    held: Arc<AtomicBool>,
    gone: Arc<AtomicBool>,
    lent: Arc<AtomicBool>,
    /// The Details last read for the Stand pane ([`Ask::Details`]), until
    /// the pane takes them: kept apart from the answers, which only the
    /// test, plan or card that opened the stand takes in.
    details: Arc<Mutex<Option<Result<Details, String>>>>,
    /// Set once a cycled run has begun ([`TestStand::cycles`]).
    cycling: Arc<AtomicBool>,
    /// Set for a plan's test: nobody watches it, so a reading the stand
    /// slipped in is taken again (#3855).
    unattended: Arc<AtomicBool>,
}

/// Why a lent stand does nothing until it is taken back.
const LENT: &str = "Set Up has it";

/// What opens a stand: core's [`Turner::open`], or one in a test.
type Opener = Box<dyn FnMut() -> Result<Box<dyn Drive>, String> + Send>;

/// The stand a thread holds, which Set Up can borrow while the take goes
/// on (#3348): lent, its port is closed, so Set Up opens it; taken back,
/// it is opened afresh by the one opener, so it reads the set-up Set Up
/// kept. A port, serial or COM, opens for one at a time.
struct Port {
    open: Opener,
    stand: Option<Box<dyn Drive>>,
    /// Lent to Set Up and not yet taken back.
    lent: bool,
    /// Why it couldn't be opened again when taken back.
    fault: Option<String>,
}

impl Port {
    /// The stand opened by `open`, or why it couldn't be.
    fn open(mut open: Opener) -> Result<Port, String> {
        let stand = open()?;
        Ok(Port {
            open,
            stand: Some(stand),
            lent: false,
            fault: None,
        })
    }

    /// A stand not yet opened: lent from the start, opened when taken
    /// back.
    fn lent(open: Opener) -> Port {
        Port {
            open,
            stand: None,
            lent: true,
            fault: None,
        }
    }

    /// Close the port for Set Up, the torque off where the stand is.
    fn lend(&mut self, flags: &Flags) {
        self.stand = None;
        self.lent = true;
        flags.lent.store(true, Ordering::SeqCst);
    }

    /// Open it again after Set Up, unless it is open: true when it was
    /// lent. One that can't be opened says why on its next turn or read.
    fn take_back(&mut self, flags: &Flags) -> bool {
        if !std::mem::take(&mut self.lent) {
            return false;
        }
        flags.lent.store(false, Ordering::SeqCst);
        match (self.open)() {
            Ok(s) => self.stand = Some(s),
            Err(e) => self.fault = Some(e),
        }
        true
    }

    fn why(&self) -> String {
        match (&self.fault, self.lent) {
            (Some(e), _) => e.clone(),
            (None, _) => LENT.into(),
        }
    }
}

impl Drive for Port {
    fn turn(&mut self, stop: Stop) -> Result<(), String> {
        match &mut self.stand {
            Some(s) => s.turn(stop),
            None => Err(self.why()),
        }
    }
    fn reading_starts(&mut self) -> Result<(), String> {
        match &mut self.stand {
            Some(s) => s.reading_starts(),
            None => Err(self.why()),
        }
    }
    fn reading_ends(&mut self) -> Option<Fault> {
        self.stand.as_mut().and_then(|s| s.reading_ends())
    }
    fn confirmed(&self) -> bool {
        self.stand.as_ref().is_some_and(|s| s.confirmed())
    }
    fn pose(&mut self) -> Result<setup::Pose, String> {
        match &mut self.stand {
            Some(s) => s.pose(),
            None => Err(self.why()),
        }
    }
    fn confirm(&mut self) {
        if let Some(s) = &mut self.stand {
            s.confirm();
        }
    }
    fn visit_starts(&mut self) -> Result<(), String> {
        match &mut self.stand {
            Some(s) => s.visit_starts(),
            None => Err(self.why()),
        }
    }
    fn visit_ends(&mut self) -> Result<(), String> {
        match &mut self.stand {
            Some(s) => s.visit_ends(),
            None => Err(self.why()),
        }
    }
    fn reading_held(&mut self, whole: bool) -> Result<Option<Fault>, String> {
        match &mut self.stand {
            Some(s) => s.reading_held(whole),
            None => Err(self.why()),
        }
    }
    fn moved(&self) -> bool {
        self.stand.as_ref().is_some_and(|s| s.moved())
    }
    fn carries_on(&mut self) -> bool {
        self.stand.as_mut().is_some_and(|s| s.carries_on())
    }
    // Lent, its port is free once Set Up has closed (the pane reads
    // nothing while Set Up is open): opened just for the read.
    fn details(&mut self) -> Result<Details, String> {
        match &mut self.stand {
            Some(s) => s.details(),
            None if self.lent => (self.open)()?.details(),
            None => Err(self.why()),
        }
    }
}

/// What a held stand's thread is about: the turn it waits to finish, and
/// the last stop it got to.
struct Course {
    to: Option<Stop>,
    from: Option<Stop>,
    /// Whether the turn to `to` has begun to move.
    began: bool,
}

impl Flags {
    /// Read both servos for the Stand pane's Details, and keep them.
    fn read_details(&self, stand: &mut dyn Drive) {
        let d = stand.details();
        *self.details.lock().unwrap_or_else(|e| e.into_inner()) = Some(d);
    }

    /// Wait while the E-STOP holds the stand, answering each [`Ask::Held`]
    /// with where it is and keeping any other ask for after. Then clear
    /// the stop (unless the test let the stand go), so the next move can
    /// start. False once the test has let the stand go.
    fn wait_release(
        &self,
        stand: &mut Port,
        course: &Course,
        asks: &Receiver<Ask>,
        answers: &Sender<Answer>,
        waiting: &mut VecDeque<Ask>,
    ) -> bool {
        // An E-STOP while the person was asked whether the stand matches
        // its drawing: answered now, with where the turn was going (Walter
        // 254, #3294).
        for ask in std::mem::take(waiting) {
            match ask {
                Ask::Held => {
                    let _ = answers.send(Answer::Held(held_at(stand, course)));
                }
                Ask::Lend => stand.lend(self),
                Ask::Details => self.read_details(stand),
                Ask::Release => {}
                ask => waiting.push_back(ask),
            }
        }
        loop {
            while self.held.load(Ordering::SeqCst) {
                match asks.recv() {
                    Ok(Ask::Held) => {
                        let _ = answers.send(Answer::Held(held_at(stand, course)));
                    }
                    Ok(Ask::Lend) => stand.lend(self),
                    Ok(Ask::Details) => self.read_details(stand),
                    Ok(Ask::Release) => {}
                    Ok(ask) => waiting.push_back(ask),
                    Err(_) => return false,
                }
            }
            // The stop cleared first, then looked at again: a let-go or
            // an E-STOP that came meanwhile sets it back (Vernon 359 on
            // #3289), so nothing moves that wasn't asked.
            self.stop.store(false, Ordering::SeqCst);
            if self.gone.load(Ordering::SeqCst) {
                self.stop.store(true, Ordering::SeqCst);
                return false;
            }
            if !self.held.load(Ordering::SeqCst) {
                // Lent to Set Up: opened afresh before it moves.
                stand.take_back(self);
                return true;
            }
            self.stop.store(true, Ordering::SeqCst);
        }
    }
}

/// Both servos read back where the stand is, for [`Answer::Held`]. Lent,
/// Set Up has it: it is read again as it is taken back and turns.
fn held_at(stand: &mut Port, course: &Course) -> HeldAt {
    HeldAt {
        read: match stand.lent {
            true => Ok(()),
            false => stand.pose().map(|_| ()),
        },
        to: course.to.clone(),
        from: course.from.clone(),
        began: course.began,
    }
}

/// Ask the person whether `stand` matches its drawing, before it turns
/// for the first time since the app started or last lost track of it
/// (plan #3198 step 3): asks that come meanwhile are kept in `waiting`.
/// False when they said No, or the test let the stand go; its answer
/// then sent.
fn confirm_first(
    stand: &mut dyn Drive,
    flags: &Flags,
    asks: &Receiver<Ask>,
    answers: &Sender<Answer>,
    waiting: &mut VecDeque<Ask>,
) -> bool {
    if stand.confirmed() {
        return true;
    }
    let pose = match stand.pose() {
        Ok(p) => p,
        Err(e) => {
            let _ = answers.send(Answer::Failed(e));
            return false;
        }
    };
    if answers.send(Answer::Confirm(pose)).is_err() {
        return false;
    }
    loop {
        match asks.recv() {
            Ok(Ask::Confirm(true)) => {
                stand.confirm();
                return true;
            }
            Ok(Ask::Confirm(false)) | Err(_) => {
                let _ = answers.send(Answer::Failed(NOT_MATCHED.into()));
                return false;
            }
            // Read while the person looks: nothing turns.
            Ok(Ask::Details) => flags.read_details(stand),
            Ok(ask) => waiting.push_back(ask),
        }
    }
}

/// Turn `stand` to `stop`, the E-STOP's hold kept (#3285): no move
/// starts while the stand is held; one it stops part way waits for All
/// Clear and then finishes, asking first whether the stand matches its
/// drawing where core lost track of it. None once the test has let the
/// stand go, or the person said it doesn't match (that answer sent).
fn turn_held(
    stand: &mut Port,
    stop: Stop,
    flags: &Flags,
    course: &mut Course,
    io: (&Receiver<Ask>, &Sender<Answer>),
    waiting: &mut VecDeque<Ask>,
) -> Option<Answer> {
    let (asks, answers) = io;
    (course.to, course.began) = (Some(stop.clone()), false);
    // Asked while held: All Clear says the turn it will make (#3458).
    if flags.held.load(Ordering::SeqCst) {
        let _ = answers.send(Answer::Held(held_at(stand, course)));
    }
    loop {
        if !flags.wait_release(stand, course, asks, answers, waiting) {
            return None;
        }
        if !confirm_first(stand, flags, asks, answers, waiting) {
            return None;
        }
        course.began = true;
        match stand.turn(stop.clone()) {
            Ok(()) => {
                course.from = course.to.take();
                return Some(Answer::Arrived);
            }
            // Stopped by the E-STOP: it waits for All Clear, then
            // finishes the turn.
            Err(_) if flags.held.load(Ordering::SeqCst) => {}
            Err(e) => return Some(Answer::Failed(e)),
        }
    }
}

/// The thread that holds the stand while its test runs. It ends when the
/// test lets the stand go, or once a turn fails; dropping the stand
/// switches its torque off where it is.
#[cfg(test)]
fn run(
    open: impl FnOnce() -> Result<Box<dyn Drive>, String> + Send + 'static,
    flags: &Flags,
    asks: Receiver<Ask>,
    answers: Sender<Answer>,
    motion: &Motion,
) {
    run_port(once(open), flags, asks, answers, motion);
}

/// `open` as an [`Opener`] that opens once: lent to Set Up, it can't be
/// opened again, and says so.
#[cfg(test)]
fn once(open: impl FnOnce() -> Result<Box<dyn Drive>, String> + Send + 'static) -> Opener {
    let mut open = Some(open);
    Box::new(move || open.take().map_or_else(|| Err(LENT.into()), |o| o()))
}

/// The thread's stand opened, and said to match its drawing where it
/// asks: none when it couldn't be, its failure answered, or the test let
/// it go. One opened while Set Up holds its station opens once Set Up
/// closes (#3348).
fn first_open(
    open: Opener,
    flags: &Flags,
    course: &Course,
    (asks, answers): (&Receiver<Ask>, &Sender<Answer>),
    waiting: &mut VecDeque<Ask>,
) -> Option<Port> {
    let mut stand = match flags.lent.load(Ordering::SeqCst) {
        true => {
            let mut port = Port::lent(open);
            if !flags.wait_release(&mut port, course, asks, answers, waiting) {
                return None;
            }
            port
        }
        false => match Port::open(open) {
            Ok(p) => p,
            Err(e) => {
                let _ = answers.send(Answer::Failed(e));
                return None;
            }
        },
    };
    if let Some(e) = stand.fault.take() {
        let _ = answers.send(Answer::Failed(e));
        return None;
    }
    confirm_first(&mut stand, flags, asks, answers, waiting).then_some(stand)
}

/// `ask`, to read a cycled run's visit (#3415) or a reading of a plan's
/// test (#3855) as it starts or ends, answered: nothing where there is
/// nothing to say. One off its goal or not read is left out, and is a
/// failure unless the run carries on.
fn read_judged(stand: &mut Port, ask: &Ask, motion: &Motion) -> Vec<Answer> {
    let read = match ask {
        Ask::VisitStarts => stand.visit_starts().map(|()| None),
        Ask::VisitEnds => stand.visit_ends().map(|()| Some(Answer::VisitHeld)),
        Ask::Start => stand.reading_starts().map(|()| None),
        Ask::End(Some(step)) => (stand.reading_held(true)).map(|f| Some(Answer::Ended(*step, f))),
        // Given up, it has nothing to lose: the next start is read.
        Ask::End(None) => stand.reading_held(false).map_or(Ok(None), |_| Ok(None)),
        _ => Ok(None),
    };
    let e = match read {
        Ok(said) => return said.into_iter().collect(),
        Err(e) => e,
    };
    motion.set_lost(true);
    let why = match stand.moved() {
        true => LeftOut::Moved,
        false => LeftOut::NotRead,
    };
    let on = stand.carries_on();
    let mut said = vec![Answer::LeftOut(why, on)];
    if !on {
        said.push(Answer::Failed(e));
    }
    said
}

/// [`read_judged`], sent: whether the thread goes on, and in `left_out`
/// whether what it read for is left out.
fn answer_judged(
    stand: &mut Port,
    ask: &Ask,
    motion: &Motion,
    answers: &Sender<Answer>,
    left_out: &mut bool,
) -> bool {
    let said = read_judged(stand, ask, motion);
    *left_out = matches!(said.first(), Some(Answer::LeftOut(..)));
    let failed = matches!(said.last(), Some(Answer::Failed(_)));
    said.into_iter().all(|a| answers.send(a).is_ok()) && !failed
}

/// [`run`] with an [`Opener`] that opens the stand again each time it is
/// taken back from Set Up (#3348).
fn run_port(
    open: Opener,
    flags: &Flags,
    asks: Receiver<Ask>,
    answers: Sender<Answer>,
    motion: &Motion,
) {
    // However the thread ends, nothing it was asked still turns; a turn
    // it never ended leaves the stand not known (Vernon 360 on #3290).
    // Its port is closed once it ends, so Set Up may open it (#3348).
    struct Ends<'a>(&'a Motion, &'a Flags);
    impl Drop for Ends<'_> {
        fn drop(&mut self) {
            if self.0.turning() {
                self.0.ended(false);
            }
            self.1.lent.store(true, Ordering::SeqCst);
        }
    }
    let _ends = Ends(motion, flags);
    // Let go before `_ends`: a turn asked as the thread ends is ended there,
    // or can't be sent, which its asker is told (#3991).
    let asks = asks;
    let mut course = Course {
        to: None,
        from: None,
        began: false,
    };
    // Asked before the person answered, kept for after.
    let mut waiting = VecDeque::new();
    // The visit or reading under way is left out already: not read again.
    let mut left_out = false;
    let io = (&asks, &answers);
    let Some(mut stand) = first_open(open, flags, &course, io, &mut waiting) else {
        return;
    };
    while let Some(ask) = waiting.pop_front().or_else(|| asks.recv().ok()) {
        let cycling = flags.cycling.load(Ordering::SeqCst);
        if ask.judged(flags.unattended.load(Ordering::SeqCst)) {
            match left_out || answer_judged(&mut stand, &ask, motion, &answers, &mut left_out) {
                true => continue,
                false => break,
            }
        }
        let answer = match ask {
            Ask::Turn(stop) => {
                left_out = false;
                motion.starts(Some(&stop));
                let io = (&asks, &answers);
                match turn_held(&mut stand, stop, flags, &mut course, io, &mut waiting) {
                    Some(a) => {
                        motion.ended(a == Answer::Arrived);
                        match a {
                            Answer::Failed(_) if cycling && stand.carries_on() => Answer::Missed,
                            a => a,
                        }
                    }
                    None => return,
                }
            }
            Ask::Held => Answer::Held(held_at(&mut stand, &course)),
            Ask::Details => {
                flags.read_details(&mut stand);
                continue;
            }
            Ask::Lend => {
                stand.lend(flags);
                continue;
            }
            // Back from Set Up (#3348): opened afresh, it turns back to
            // the last stop it got to, which the take is held at, asking
            // first whether it matches its drawing where core lost track.
            // Its arrival is the app's to see ([`Motion`]), not an answer.
            Ask::Release if stand.take_back(flags) => {
                let Some(back) = course.from.clone() else {
                    motion.moving.store(false, Ordering::Relaxed);
                    continue;
                };
                motion.starts(Some(&back));
                let io = (&asks, &answers);
                match turn_held(&mut stand, back, flags, &mut course, io, &mut waiting) {
                    Some(Answer::Arrived) => {
                        motion.ended(true);
                        continue;
                    }
                    Some(a) => {
                        motion.ended(false);
                        a
                    }
                    None => return,
                }
            }
            // One that fails to start ends the stand's part in the test:
            // no reading is kept against a position not reached (Norm 200
            // on #3182, Norm 212 on #3185).
            Ask::Start => match stand.reading_starts() {
                Ok(()) => continue,
                Err(e) => {
                    motion.set_lost(true);
                    Answer::NotStarted(e)
                }
            },
            Ask::End(of) => {
                let fault = stand.reading_ends();
                match of {
                    Some(step) => Answer::Ended(step, fault),
                    None => continue,
                }
            }
            Ask::VisitStarts | Ask::VisitEnds | Ask::Confirm(_) | Ask::Release => continue,
        };
        let failed = matches!(answer, Answer::Failed(_) | Answer::NotStarted(_));
        if answers.send(answer).is_err() || failed {
            break;
        }
    }
}

/// What a stand is doing, written by the one thread that turns it, for
/// whichever card, test, plan or reserve opened it, and kept by the app
/// for each stand after its thread ends (Vernon 360 on #3290): a turn
/// asked and not yet ended; and whether it is not known to be where it
/// was last asked: from launch (nothing in the app knows where a stand
/// is until it turns, Vernon 360 on #3290), or since a turn failed, was
/// stopped part way, or a pick found it unplugged or not set up. A turn
/// that arrives, or Set Up finished, makes it known. And how many turns
/// have ended, so the Stand pane reads again after a turn it wasn't drawn
/// for (#3384); where the turn under way goes, which the pane names
/// (Hugh 211 on #3567); and what both servos read as it turned, which the
/// pane shows as it comes (#3510).
#[derive(Debug)]
pub(crate) struct Motion {
    pub(crate) moving: AtomicBool,
    pub(crate) lost: AtomicBool,
    turns: AtomicUsize,
    to: Mutex<Option<Stop>>,
    pub(crate) live: Live,
    /// When its last turn arrived, and up to when the sound of the bench
    /// that turns it is taken in ([`Self::hears`]).
    sound: Mutex<(Option<Instant>, Option<Instant>)>,
    /// Each Set Up's word on whether it sent the stand a move
    /// ([`super::stand_setup::StandSetup::moved`]), since the watch was
    /// last known where it is.
    set_ups: Mutex<Vec<Arc<AtomicBool>>>,
}

impl Default for Motion {
    fn default() -> Motion {
        Motion {
            moving: AtomicBool::new(false),
            lost: AtomicBool::new(true),
            turns: AtomicUsize::new(0),
            to: Mutex::new(None),
            live: Live::default(),
            sound: Mutex::default(),
            set_ups: Mutex::default(),
        }
    }
}

impl Motion {
    /// Whether it turns, or has arrived but the sound taken in is still
    /// from before that ([`Self::unheard`]).
    pub(crate) fn moving(&self) -> bool {
        self.turning() || self.unheard()
    }

    /// Whether the stand itself turns, whatever is heard.
    pub(super) fn turning(&self) -> bool {
        self.moving.load(Ordering::Relaxed)
    }

    fn sound(&self) -> std::sync::MutexGuard<'_, (Option<Instant>, Option<Instant>)> {
        self.sound.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The bench that turns it has taken in its sound up to `to`; None
    /// where it waits for none.
    fn hears(&self, to: Option<Instant>) {
        self.sound().1 = to;
    }

    /// Whether the sound up to the last arrival is still to be taken in:
    /// a listening that runs behind is hearing the position before, so the
    /// turn ends for the app only once that sound is in.
    pub(super) fn unheard(&self) -> bool {
        matches!(*self.sound(), (Some(arrived), Some(to)) if to < arrived)
    }

    /// The E-STOP lets go of it: an arrival still unheard is from now, as
    /// a hand could have moved the watch while it was held.
    fn let_go_of(&self) {
        if self.unheard() {
            self.sound().0 = Some(Instant::now());
        }
    }

    /// The last stop asked of it.
    pub(super) fn last_stop(&self) -> Option<Stop> {
        self.to.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn lost(&self) -> bool {
        self.lost.load(Ordering::Relaxed)
    }

    pub(crate) fn set_lost(&self, lost: bool) {
        self.lost.store(lost, Ordering::Relaxed);
        if !lost {
            self.placed_by_hand();
        }
    }

    /// Set Up opens on the stand, and says in `moved` once it sent it a
    /// move.
    pub(super) fn set_up_opens(&self, moved: &Arc<AtomicBool>) {
        self.set_ups().push(Arc::clone(moved));
    }

    /// Whether Set Up moved the stand since the watch was last known where
    /// it is (#3657).
    pub(super) fn set_up_moved(&self) -> bool {
        self.set_ups().iter().any(|m| m.load(Ordering::Relaxed))
    }

    /// The person says where the watch is, so what Set Up did before
    /// doesn't matter.
    pub(super) fn placed_by_hand(&self) {
        self.set_ups().clear();
    }

    fn set_ups(&self) -> std::sync::MutexGuard<'_, Vec<Arc<AtomicBool>>> {
        self.set_ups.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// How many turns have ended since the app started.
    pub(crate) fn turns(&self) -> usize {
        self.turns.load(Ordering::Relaxed)
    }

    /// A turn starts, to `to` where that is known yet.
    pub(super) fn starts(&self, to: Option<&Stop>) {
        *self.to.lock().unwrap_or_else(|e| e.into_inner()) = to.cloned();
        self.sound().0 = None;
        self.moving.store(true, Ordering::Relaxed);
    }

    /// Where the turn under way goes, once its thread has it.
    pub(super) fn to(&self) -> Option<Stop> {
        self.last_stop().filter(|_| self.moving())
    }

    /// A turn ended: there (`arrived`), or not known where. One that
    /// finished goes in the log with its heaviest loads (#3537).
    pub(super) fn ended(&self, arrived: bool) {
        if let Some(line) = self.live.take_turned() {
            applog::info(&line);
        }
        self.set_lost(!arrived);
        self.sound().0 = arrived.then(Instant::now);
        self.turns.fetch_add(1, Ordering::Relaxed);
        self.moving.store(false, Ordering::Relaxed);
    }
}

/// A station's stand while its bench's guided test runs: its thread, and
/// the step whose reading is open on it.
pub(crate) struct TestStand {
    /// Gone once the test lets the stand go: the thread then ends.
    asks: Option<Sender<Ask>>,
    answers: Receiver<Answer>,
    /// Stop a move part way, torque off; hold it for the E-STOP.
    flags: Flags,
    thread: Option<JoinHandle<()>>,
    /// The step whose reading is open on the stand.
    reading: Option<usize>,
    /// The step whose reading was last asked to end, measured.
    read_back: Option<usize>,
    /// The pose the stand waits at for the person to say it matches its
    /// drawing, and the drawing ([`TimegrapherApp::stand_confirm_dialog`]).
    asking: Option<Box<(setup::Pose, Option<StandDrawing>)>>,
    /// Where the E-STOP left it, once its thread has read it back.
    pub(super) held_at: Option<Box<HeldAt>>,
    /// Read-backs asked for and not yet come: only the last E-STOP's
    /// answer says where the stand is (#3419).
    held_asked: usize,
    /// What the stand is doing, shared with its thread and the app.
    pub(super) motion: Arc<Motion>,
    /// How often its thread said it arrived, the sound up to then still to
    /// be taken in ([`Self::next_answer`]).
    arrived: usize,
    /// It was lent to Set Up, and turns back.
    back: bool,
}

/// What a cycled run's stand did, in order ([`TestStand::cycle_answer`]).
#[derive(Debug, PartialEq)]
pub(super) enum Cycled {
    /// The watch is where the last turn asked.
    Arrived,
    /// The turn missed its position; the run carries on.
    Missed,
    /// The visit under way was read in place.
    VisitHeld,
    /// The visit under way is left out; whether the run carries on.
    LeftOut(LeftOut, bool),
    /// The stand turns no more, and why.
    Stopped(String),
}

/// Whether stand `id` can't turn the watch in a test, from the stands'
/// settings, by the check [`TestStand::open`]'s [`Turner::open`] makes
/// ([`Turner::unready`]). On a test thread whose stands are the test's
/// own, [`tests::UNREADY`] says.
pub(super) fn unready(id: &StandId) -> bool {
    #[cfg(test)]
    if tests::OPENER.with(|o| o.borrow().is_some()) {
        return tests::UNREADY.with(std::cell::Cell::get);
    }
    Turner::unready(id)
}

/// Whether stand `id` can hold the watch at every one of `stops`, else why
/// not ([`Turner::reaches`]); [`tests::OUT_OF_REACH`] says on a test thread
/// whose stands are the test's own.
pub(super) fn reaches(id: &StandId, stops: &[Stop], names: PositionNames) -> Result<(), String> {
    #[cfg(test)]
    if tests::OPENER.with(|o| o.borrow().is_some()) {
        return tests::OUT_OF_REACH.with(|r| r.borrow().clone().map_or(Ok(()), Err));
    }
    Turner::reaches(id, stops, names)
}

impl TestStand {
    /// Open stand `id` for a test: its thread opens the controller now.
    /// A refusal names positions in `names`, the user's Position Names.
    /// `motion` is the app's for the stand ([`TimegrapherApp::stand_motion`]).
    pub(super) fn open(id: StandId, names: PositionNames, motion: Arc<Motion>) -> TestStand {
        TestStand::open_as(id, names, motion, false)
    }

    /// [`Self::open`]; `lent` while Set Up holds its station's stand
    /// (#3348): opened only once Set Up closes, held until then.
    pub(super) fn open_as(
        id: StandId,
        names: PositionNames,
        motion: Arc<Motion>,
        lent: bool,
    ) -> TestStand {
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(test)]
        if let Some(open) = tests::OPENER.with(|o| o.borrow().clone()) {
            return TestStand::spawn(stop, motion, lent, Box::new(move || open()));
        }
        let flag = Arc::clone(&stop);
        // The one opener, again for each time it is taken back from Set
        // Up: core's, which reads the set-up as kept then.
        let open = move || {
            let t = Turner::open(&id, Arc::clone(&flag), names)?;
            Ok(Box::new(t) as Box<dyn Drive>)
        };
        TestStand::spawn(stop, motion, lent, Box::new(open))
    }

    /// A stand opened by `open` on a thread of its own, stopped by `stop`.
    /// Lent to Set Up, it can't be opened again: it then says so.
    #[cfg(test)]
    pub(crate) fn with(
        stop: Arc<AtomicBool>,
        motion: Arc<Motion>,
        open: impl FnOnce() -> Result<Box<dyn Drive>, String> + Send + 'static,
    ) -> TestStand {
        TestStand::spawn(stop, motion, false, once(open))
    }

    /// A stand opened by `open` on a thread of its own, stopped by `stop`;
    /// lent from the start when `lent`.
    fn spawn(
        stop: Arc<AtomicBool>,
        motion: Arc<Motion>,
        lent: bool,
        mut open: Opener,
    ) -> TestStand {
        // However it is opened, and each time, it tells the pane.
        let live = motion.live.clone();
        let open: Opener = Box::new(move || {
            let mut stand = open()?;
            stand.tell(live.clone());
            Ok(stand)
        });
        let (asks, asked) = mpsc::channel();
        let (answered, answers) = mpsc::channel();
        let flags = Flags {
            stop,
            ..Flags::default()
        };
        // Lent from the start: held, so nothing moves before Set Up
        // closes; the thread opens nothing until then.
        flags.held.store(lent, Ordering::SeqCst);
        flags.lent.store(lent, Ordering::SeqCst);
        let theirs = flags.clone();
        let told = Arc::clone(&motion);
        let thread = std::thread::Builder::new()
            .name("stand test".into())
            .spawn(move || run_port(open, &theirs, asked, answered, &told))
            .ok();
        TestStand {
            asks: Some(asks),
            answers,
            flags,
            thread,
            reading: None,
            read_back: None,
            asking: None,
            held_at: None,
            held_asked: 0,
            motion,
            arrived: 0,
            back: false,
        }
    }

    /// The E-STOP (#3285): a move under way stops where the stand is,
    /// torque off; no move starts until [`Self::release`]; and its thread
    /// reads both servos back ([`Self::held_at`]).
    pub(super) fn hold(&mut self) {
        self.flags.held.store(true, Ordering::SeqCst);
        self.flags.stop.store(true, Ordering::SeqCst);
        self.held_at = None;
        self.held_asked += 1;
        self.ask(Ask::Held);
    }

    /// All Clear (#3285): a turn the E-STOP stopped finishes, and the
    /// moves asked since start. Lent to Set Up, the stand is opened
    /// afresh and turns back to where the take is held ([`Self::returning`]).
    pub(super) fn release(&mut self) {
        self.held_at = None;
        // Its return turn is under way from now, before its thread takes
        // the ask up.
        let back = self.flags.lent.load(Ordering::SeqCst) && !self.ended();
        if back {
            self.motion.starts(None);
            self.back = true;
        } else {
            self.motion.let_go_of();
        }
        self.flags.held.store(false, Ordering::SeqCst);
        if !self.ask(Ask::Release) && back {
            self.motion.ended(false);
        }
    }

    /// Set Up opens on the held stand while the take goes on (#3348): its
    /// thread closes the port ([`Self::lent`]). Held first.
    pub(super) fn lend(&mut self) {
        self.ask(Ask::Lend);
    }

    /// Whether the stand's port is closed for Set Up: lent, or its thread
    /// has ended.
    pub(super) fn lent(&self) -> bool {
        self.flags.lent.load(Ordering::SeqCst) || self.ended()
    }

    /// Whether the stand still turns back after Set Up, or waits to be
    /// told it matches its drawing first.
    pub(super) fn returning(&self) -> bool {
        !self.ended() && (self.motion.moving() || self.asking())
    }

    /// Whether its thread has ended.
    fn ended(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Keep `a` if it is where the E-STOP left the stand: true when it
    /// was, so the caller passes it over.
    fn kept_held(&mut self, a: &Answer) -> bool {
        if let Answer::Held(at) = a {
            self.held_asked = self.held_asked.saturating_sub(1);
            self.held_at = (self.held_asked == 0).then(|| Box::new(at.clone()));
        }
        matches!(a, Answer::Held(_))
    }

    /// Whether its thread, let go, still has the stand's port open: no
    /// one can ask it to read the servos, nor open the stand yet.
    pub(super) fn closing(&self) -> bool {
        self.asks.is_none() && !self.ended()
    }

    /// Ask its thread to read both servos for the Stand pane's Details
    /// (#3342), which [`Self::take_details`] gives once read. False when
    /// the test has let the stand go, so nothing would read them.
    pub(super) fn ask_details(&mut self) -> bool {
        self.ask(Ask::Details)
    }

    /// The Details its thread read since [`Self::ask_details`], once come.
    pub(super) fn take_details(&mut self) -> Option<Result<Details, String>> {
        (self.flags.details.lock().unwrap_or_else(|e| e.into_inner())).take()
    }

    /// The bench has taken in its sound up to `to`, None where it listens
    /// to none. Let go, the stand waits for no sound; held, it still does,
    /// so All Clear settles nothing from before the turn (#3710).
    pub(super) fn hears(&self, to: Option<Instant>) {
        self.motion.hears(to.filter(|_| self.asks.is_some()));
    }

    /// Whether it is there, its turn waiting only for the sound up to then.
    pub(super) fn catching_up(&self) -> bool {
        self.motion.unheard()
    }

    /// Its thread's next answer. An arrival comes only once the sound up
    /// to it is taken in, so the second it is noted at is never one still
    /// in the position before ([`Motion::unheard`]), nor while the stand
    /// turns back after Set Up.
    fn next_answer(&mut self) -> Result<Answer, TryRecvError> {
        if self.back && !self.motion.turning() {
            self.back = false;
            // It never got back: it is not there, but says why.
            if self.motion.lost() {
                self.arrived = 0;
            }
        }
        loop {
            if self.arrived > 0 && !self.back && !self.motion.unheard() {
                self.arrived -= 1;
                return Ok(Answer::Arrived);
            }
            // Where the E-STOP left it doesn't wait for the sound, or All
            // Clear would.
            if self.arrived > 0 && self.held_asked == 0 {
                return Err(TryRecvError::Empty);
            }
            match self.answers.try_recv()? {
                Answer::Arrived => self.arrived += 1,
                a => return Ok(a),
            }
        }
    }

    /// Whether its thread was there to be asked. A turn it wasn't there for
    /// ends at once, the stand not known where (#3991).
    fn ask(&self, ask: Ask) -> bool {
        let Some(a) = &self.asks else {
            return false;
        };
        // Turning from the ask, before its thread takes it up; one asked
        // during another turn waits for it.
        let starts = match &ask {
            Ask::Turn(stop) if !self.motion.moving() => {
                self.motion.starts(Some(stop));
                true
            }
            _ => false,
        };
        let sent = a.send(ask).is_ok();
        if starts && !sent {
            self.motion.ended(false);
        }
        sent
    }

    /// Turn the watch to `stop`, outside a guided test (the Current Position
    /// card's, #3237): [`Self::answer`] says when it is there.
    pub(super) fn turn(&mut self, stop: Stop) {
        self.ask(Ask::Turn(stop));
    }

    /// The stand's answer to [`Self::turn`], once it has come: there, or
    /// why it couldn't turn the watch (its torque then off). None while
    /// it turns.
    pub(super) fn answer(&mut self) -> Option<Result<(), String>> {
        loop {
            match self.cycle_answer()? {
                Cycled::Arrived => return Some(Ok(())),
                Cycled::Stopped(why) => return Some(Err(why)),
                Cycled::Missed | Cycled::VisitHeld | Cycled::LeftOut(..) => {}
            }
        }
    }

    /// What a cycled run's stand did next since last asked: none while it
    /// turns or waits.
    pub(super) fn cycle_answer(&mut self) -> Option<Cycled> {
        loop {
            match self.next_answer() {
                Ok(Answer::Confirm(pose)) => self.asking = Some(Box::new((pose, None))),
                Ok(a) if self.kept_held(&a) => {}
                Ok(Answer::Arrived) => return Some(Cycled::Arrived),
                Ok(Answer::Missed) => return Some(Cycled::Missed),
                Ok(Answer::LeftOut(why, on)) => return Some(Cycled::LeftOut(why, on)),
                Ok(Answer::VisitHeld) => return Some(Cycled::VisitHeld),
                Ok(Answer::Failed(why) | Answer::NotStarted(why)) => {
                    return Some(Cycled::Stopped(why))
                }
                Ok(Answer::Ended(..) | Answer::Held(_)) => {}
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    return Some(Cycled::Stopped(STOPPED_ANSWERING.into()))
                }
            }
        }
    }

    /// A cycled run has begun on the stand: from now a slip leaves out the
    /// visit it fell in and the run carries on ([`Turner::carries_on`]).
    pub(super) fn cycles(&self) {
        self.flags.cycling.store(true, Ordering::SeqCst);
    }

    /// A cycled run's visit starts to be measured: both servos are read.
    pub(super) fn visit_starts(&self) {
        self.ask(Ask::VisitStarts);
    }

    /// The visit ends, or runs on in one position: both are read again.
    pub(super) fn visit_ends(&self) {
        self.ask(Ask::VisitEnds);
    }

    /// The run is over: the stand let go and its thread waited for, so
    /// every answer it gave, the last visit's among them, is in.
    pub(super) fn finish(&mut self) {
        self.let_go();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    /// Whether the stand waits for the person to say it matches its
    /// drawing.
    pub(super) fn asking(&self) -> bool {
        self.asking.is_some()
    }

    /// Where the stand is as it waits so.
    pub(super) fn asked_pose(&self) -> Option<setup::Pose> {
        self.asking.as_ref().map(|a| a.0)
    }

    /// The person's answer: the stand matches its drawing (`yes`), and
    /// turns; or it doesn't, and it turns nothing, its torque off.
    pub(super) fn confirm(&mut self, yes: bool) {
        self.asking = None;
        self.ask(Ask::Confirm(yes));
    }

    /// The test is done with the stand: a move under way stops where it
    /// is, torque off, and nothing more is asked. Answers already on their
    /// way still come in, the last reading's note among them.
    pub(crate) fn let_go(&mut self) {
        self.flags.gone.store(true, Ordering::SeqCst);
        self.flags.stop.store(true, Ordering::SeqCst);
        self.asks = None;
        self.asking = None;
        self.hears(None);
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
    /// The guided test just begun on this bench: with a stand picked for
    /// its station, the stand opens and turns the watch to the first
    /// position, and the test waits for it. Not the Complication Test,
    /// which stays in one position.
    pub(super) fn stand_begins_test(&mut self) {
        let Some(id) = (self.stations.get(self.bench.station)).and_then(|s| s.stand.clone()) else {
            return;
        };
        let Some(test) = self.bench.test.guided.as_mut() else {
            return;
        };
        if test.kind == guided::Kind::Complication {
            return;
        }
        applog::info(&format!("stand turns the test's watch: {}", id.detail()));
        self.card_turn_stops();
        let motion = self.stand_motion(&id);
        let stand = self.open_test_stand(id, motion);
        self.test_stand_turns(stand);
    }

    /// `stand` turns the watch to the first stop of the test just begun,
    /// which waits for it.
    pub(super) fn test_stand_turns(&mut self, stand: TestStand) {
        let plan = self.plan_step_under_way().is_some();
        let Some(test) = self.bench.test.guided.as_mut() else {
            return;
        };
        test.stand_moving = true;
        test.unattended = plan;
        stand.flags.unattended.store(plan, Ordering::SeqCst);
        stand.ask(Ask::Turn(test.this_stop().clone()));
        self.bench.test.stand = Some(stand);
        self.test_turns(self.heard_now());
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
        let Some(stand) = self.bench.test.stand.as_mut() else {
            return;
        };
        let mut answers = Vec::new();
        let gone = loop {
            match stand.next_answer() {
                Ok(Answer::Confirm(pose)) => stand.asking = Some(Box::new((pose, None))),
                Ok(a) if stand.kept_held(&a) => {}
                Ok(a) => answers.push(a),
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        for a in answers {
            self.stand_answered(a, now);
        }
        // The test says it waits for the person while the sheet asks.
        let checking = (self.bench.test.stand.as_ref()).is_some_and(TestStand::asking);
        let arrived = (self.bench.test.stand.as_ref()).is_some_and(TestStand::catching_up);
        if let Some(t) = self.bench.test.guided.as_mut() {
            t.stand_checking = checking;
            t.stand_arrived = arrived;
        }
        // Its thread has ended, every answer taken in.
        if gone {
            self.bench.test.stand = None;
            return;
        }
        // Listening stopped under the test (an input that failed): the
        // stand stops too, and so does the test.
        let held = self
            .bench
            .test
            .stand
            .as_ref()
            .is_some_and(|s| s.asks.is_some());
        if held && !self.running() {
            return self.stand_failed(LISTENING_STOPPED.into());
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
                self.test_turns(Some(now));
            }
        }
    }

    /// What the stand's thread answered, at `now` in the take's sound.
    fn stand_answered(&mut self, a: Answer, now: Option<f64>) {
        // A stand the test has let go (Stop Test, listening stopped) answers
        // that it stopped: the test's doing, not the stand's (Vernon 333).
        let held = (self.bench.test.stand.as_ref()).is_some_and(|s| s.asks.is_some());
        match a {
            Answer::Ended(step, fault) => {
                if let Some(t) = self.bench.test.guided.as_mut() {
                    t.read_back();
                    if let Some(fault) = fault {
                        t.note_stand(step, fault);
                    }
                }
            }
            Answer::LeftOut(why, on) if held => self.position_fell(why, on, now),
            Answer::Arrived => {
                self.stand_arrived(now);
                self.bench_before_at(self.bench.take.position);
            }
            Answer::Failed(why) if held => self.stand_failed(why),
            Answer::NotStarted(why) if held => self.stand_not_at_position(why, now),
            Answer::Failed(_)
            | Answer::NotStarted(_)
            | Answer::Confirm(_)
            | Answer::Held(_)
            | Answer::VisitHeld
            | Answer::LeftOut(..)
            | Answer::Missed => {}
        }
    }

    /// Core refused to start the reading at `now`: the stand isn't at the
    /// position. The step's measurement is given up, so no row or Average
    /// takes it (Norm 212 on #3185), and the test stops as after a failed
    /// turn.
    fn stand_not_at_position(&mut self, why: String, now: Option<f64>) {
        if let (Some(test), Some(now)) = (self.bench.test.guided.as_mut(), now) {
            test.reading_refused(now);
        }
        self.stand_failed(why);
    }

    /// The stand slipped, or couldn't be read, in the position a plan's
    /// test measures, so nothing measured there is used (Norm 262 on
    /// #3855). `on`, the stand turns back to it, to settle and measure it
    /// again; else what it said follows, and the plan stops.
    fn position_fell(&mut self, why: LeftOut, on: bool, now: Option<f64>) {
        let test = &mut self.bench.test;
        let (Some(t), Some(stand), Some(at)) = (test.guided.as_mut(), test.stand.as_mut(), now)
        else {
            return;
        };
        t.pause(at);
        (stand.reading, stand.read_back) = (None, None);
        if !on {
            t.stand_fell = Some(why);
            return;
        }
        t.stand_moving = true;
        stand.ask(Ask::Turn(t.this_stop().clone()));
        let position = t.position().core().file_code();
        self.test_turns(now);
        let said = cycle::turned_back_now_text(position, why, self.position_names);
        self.info_msg(said);
        // Last, so a note that couldn't be written is what is shown.
        self.plan_leaves_out(position, why);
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
        let measured = test.stretches().len() > test.step;
        // Back in a position it slipped in.
        if let Some(now) = now.filter(|_| test.is_paused()) {
            test.resume(now);
        }
        self.test_turned(now);
        if let (true, Some(now)) = (measured, now) {
            self.apply_guided_action(guided::Action::Next, now);
        }
    }

    /// The test's stand is asked to turn the watch at `now` in the take's
    /// sound: nothing heard is read until it arrives (Norm 262 on #3749).
    /// The first turn's settling is the test's own, from the arrival.
    fn test_turns(&mut self, now: Option<f64>) {
        let (Some(now), Some(test)) = (now, self.bench.test.guided.as_mut()) else {
            return;
        };
        test.turning_from = Some(now);
        // Where the first turn starts isn't known, in a plan too.
        if self.stand_lost() && self.not_known_open().is_none() {
            self.bench.take.not_known = Some(not_known::NotKnown {
                from: now,
                to: now,
                open: true,
                named: true,
            });
        }
        self.bench.session.unsettle(now, f64::INFINITY);
        if let Some(l) = self.bench.recording.live.as_mut() {
            l.cut_at(now);
        }
    }

    /// The test's stand has got there at `now`: its turn is masked, as a
    /// pick's is (#3265), and the watch's position is known from here.
    fn test_turned(&mut self, now: Option<f64>) {
        let from = (self.bench.test.guided.as_mut()).and_then(|t| t.turning_from.take());
        self.mask_turn(from, now);
        self.now_known(now);
    }

    /// Cut the engine's readings where a test's stand's Settle ended, heard
    /// up to `now`: a mask alone is a watch not moved, which a long average
    /// reads back through.
    pub(super) fn cut_test_settle(&mut self, now: f64) {
        let Some(test) =
            (self.bench.test.guided.as_ref()).filter(|_| self.bench.test.stand.is_some())
        else {
            return;
        };
        let last = (self.bench.test.guided_unused.iter()).rfind(|s| s.2 == guided::SETTLING);
        // Held, its Settling goes on, though none is left to count.
        let over = last.filter(|_| test.settling_left(now).is_none() && !test.is_held());
        if let (Some(s), Some(l)) = (over, self.bench.recording.live.as_mut()) {
            l.cut_at(s.1);
        }
    }

    /// Where the turn under way of this bench's guided test was asked for.
    pub(super) fn test_turning(&self) -> Option<f64> {
        self.bench.test.guided.as_ref()?.turning_from
    }

    /// The stand couldn't be opened or failed to turn the watch: its torque
    /// is off, nothing more moves, and the test stops, saying why (Hugh
    /// 179 on #3146): nobody turns a watch held in the stand by hand.
    /// Before a position is measured whole it keeps nothing, and says it
    /// stopped before it began only where nothing was measured; after, it
    /// ends as Stop Test ends it, keeping the positions measured. Under a plan, the plan stops it, saying why.
    pub(super) fn stand_failed(&mut self, why: String) {
        applog::info(&format!("stand stopped turning the test's watch: {why}"));
        if let Some(s) = self.bench.test.stand.as_mut() {
            s.let_go();
        }
        let plan = self.plan_running();
        let Some(test) = self.bench.test.guided.as_mut() else {
            return;
        };
        test.stand_moving = false;
        if plan {
            test.stand_fault = Some(why);
            return;
        }
        let name = test.kind.name();
        // Listening stopped: the input's own error stays (Hugh 179).
        if why == LISTENING_STOPPED {
            return self.stop_test();
        }
        // Nothing is kept before a position is measured whole; only a test
        // that measured nothing stopped before it began (Hugh 211 on
        // #3357).
        if test.stretches().is_empty() {
            let measured = test.measured_any();
            return self.stopped_before_begun(name, &why, measured);
        }
        self.stop_test();
        self.stand_error(format!(
            "The {name} stopped\n{}",
            reserve_cycle::couldnt_turn(&why)
        ));
    }
}

/// What the person checks before the stand turns the watch, once after
/// the app starts or loses track of the stand (plan #3198 step 3).
const CHECKS: [&str; 3] = [
    "The stand is where the drawing shows it.",
    "The silver tube and the cradle are locked.",
    "The lead from the rotation servo to the tilt servo runs free.",
];

/// What the person keeps true after Yes: nothing senses the two manual
/// joints, and one Yes carries across tests (#3184, Hugh 196).
const HANDS_OFF: &str = "It might not ask again before the app restarts, so keep the silver tube \
     and the cradle locked, even while you change the watch.";

/// The width of the confirm sheet and its drawing.
const CONFIRM_W: f32 = 420.0;

impl TimegrapherApp {
    /// The stand on this bench that waits for the person to say it
    /// matches its drawing: its guided test's, its Power Reserve run's
    /// or its Current Position card's (#3237).
    pub(super) fn asking_stand(&mut self) -> Option<&mut TestStand> {
        if (self.bench.test.stand.as_ref()).is_some_and(TestStand::asking) {
            return self.bench.test.stand.as_mut();
        }
        if self.reserve_test_stand().is_some_and(|s| s.asking()) {
            return self.reserve_test_stand();
        }
        self.card_test_stand().filter(|s| s.asking())
    }

    /// Whether a stand on this bench waits so ([`Self::asking_stand`]):
    /// nothing turns until Yes.
    pub(super) fn stand_asks(&self) -> bool {
        let test = &self.bench.test;
        test.stand.as_ref().is_some_and(TestStand::asking)
            || test
                .card_turn
                .as_ref()
                .is_some_and(card_turn::CardTurn::asking)
            || (test.reserve_stand.as_ref()).is_some_and(reserve_cycle::ReserveStand::asking)
    }

    /// Before a stand turns the watch for the first time since the app
    /// started or last lost track of it, on any bench: the stand drawn
    /// where its servos read, and the person says whether it matches
    /// (plan #3198 step 3). Yes turns it; No stops what was to turn it,
    /// its torque off, and opens Set Up at Match.
    pub(super) fn stand_confirm_dialog(&mut self, ctx: &egui::Context) {
        // It waits only for the card's stand that said No to be let go at
        // its next answer (Vernon 339 on #3237); any other refusal drops
        // it, so Set Up never opens long after (Vernon 333). On a station
        // that listens, it holds the stand while the take goes on (#3348).
        if let Some(i) = self.stands.set_up_again {
            let turning = self.card_turning_words();
            match self.set_up_refused(i) {
                Some(r) if turning.as_deref() == Some(&*r) => {}
                refused => {
                    self.stands.set_up_again = None;
                    if refused.is_none() {
                        self.set_up_stand_at_match(ctx, i);
                    }
                }
            }
        }
        let asking = (0..self.bench_count())
            .find(|&i| self.with_bench(i, |a| a.asking_stand().is_some()) == Some(true));
        if let Some(i) = asking {
            self.with_bench(i, |a| a.stand_confirm_sheet(ctx));
        }
    }

    /// [`Self::stand_confirm_dialog`] for this bench's stand.
    fn stand_confirm_sheet(&mut self, ctx: &egui::Context) {
        let station = self.bench.station;
        let title = self.station_title(station);
        let mark = self.station_mark(station);
        let Some(stand) = self.asking_stand() else {
            return;
        };
        let Some(asking) = stand.asking.as_mut() else {
            return;
        };
        let (pose, drawing) = &mut **asking;
        let pose = Pose {
            rotation_deg: pose.rotation_deg,
            tilt_deg: pose.tilt_deg,
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("stand confirm")).show(ctx, |ui| {
            ui.set_width(CONFIRM_W);
            let q = format!("Does {title}'s stand match its drawing?");
            ui.horizontal_top(|ui| {
                super::stations::mark(ui, mark);
                ui.add(egui::Label::new(RichText::new(q).font(theme::semibold(15.0))).wrap());
            });
            ui.add_space(4.0);
            let d = drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
            d.show(ui, pose, Vec2::new(CONFIRM_W, CONFIRM_W * 0.75))
                .on_hover_text("Drag to turn the view; double-click to turn it back.");
            ui.add_space(4.0);
            for line in CHECKS {
                ui.label(format!("• {line}"));
            }
            ui.add_space(4.0);
            ui.label(HANDS_OFF);
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(theme::Role::Default, "Yes, It Matches", ""),
                    DialogButton::new(theme::Role::Other, "No, Open Set Up", ""),
                ],
            );
        });
        match choice {
            Some(0) => self.stand_matches(),
            Some(_) => {
                stand.confirm(false);
                self.stands.set_up_again = Some(station);
                self.open_settings(Tab::Stations);
            }
            None => {}
        }
    }
}

/// Start the stand's read-back as a measurement starts, and end it as it
/// ends: measured, its note is kept for that step; given up (Restart,
/// Pause), it isn't.
fn follow_reading(stand: &mut TestStand, test: &guided::Test, phase: guided::Phase) {
    let measuring = matches!(phase, guided::Phase::Measuring(_));
    // Measured whole in one go, its start never seen: read all the same.
    if test.reading_back() && stand.reading.is_none() && stand.read_back != Some(test.step) {
        stand.ask(Ask::Start);
        stand.reading = Some(test.step);
    }
    match stand.reading {
        Some(step) if !measuring || step != test.step => {
            let measured = test.stretches().len() > step;
            stand.ask(Ask::End(measured.then_some(step)));
            stand.reading = None;
            stand.read_back = measured.then_some(step);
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

#[cfg(test)]
#[path = "test_turn_tests.rs"]
mod turn_tests;
