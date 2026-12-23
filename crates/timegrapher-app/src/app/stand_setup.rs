//! Set Up a motorised stand in three pictures (#3219, Hugh 189's spec),
//! from its station's Stand row: Set Up opens over the whole window, and
//! takes the reference stand through **Which Motor** · **Match** · **Try
//! It**.
//! **Which Motor** moves each servo out and back in turn, again every few
//! seconds until answered, and shows four pictures of the stand moving
//! each way; the person taps the one that moved like the real stand,
//! which gives that servo's role and direction. A stand on the same bus
//! IDs as one set up already copies its motors and starts at Match.
//! **Match** fills the window with the drawing at 6 Down, with hold-to-move
//! handles on it; It Looks Like This keeps both zeros. **Try It** turns
//! the stand to 4:30 down, tilts it and brings it back, the drawing
//! following the stand; Yes keeps the reference limits (Finish), No goes
//! back to Which Motor. **My stand is built differently**, a link on Which
//! Motor, teaches the stand each position instead (variant B,
//! `stand_teach.rs`). A stand set up before that now stands outside its
//! limits is first jogged back between them.
//!
//! The stand's controller is opened by the press of Set Up and held by a
//! thread of Set Up's own until it closes, when the torque goes off where
//! the stand is. Every move, angle and word of fact is core's
//! ([`timegrapher_core::stand::setup`]); this only asks for them and shows
//! what is running. A handle or arrow key held keeps the stand moving
//! until it is let go; Space stops it, and so does the E-STOP (Esc, #3285).

use super::stand_drawing::{Pose, StandDrawing, Swing};
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::session::Position;
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::setup::{
    self, Role, Roles, Saw, SetUp, StandLimits, TaughtRow, ANTICLOCKWISE, CLAMP_AWAY_FROM_YOU,
    CLAMP_TOWARD_YOU, CLOCKWISE, JOG_STEPS_DEG, SHOW_AGAIN, TAP_DEG,
};
use timegrapher_core::stand::turn;

#[path = "stand_checks.rs"]
mod checks;
use checks::{outside_step, try_step};

#[path = "stand_teach.rs"]
mod teach;
use teach::{differently_link, teach_jogs, teach_step, TEACH_STEPS};

#[path = "stand_pictures.rs"]
mod pictures;
#[cfg(test)]
use pictures::turning_words;
use pictures::{layout, match_step, which_motor};

/// What Set Up asks its thread to do.
#[derive(Debug, PartialEq)]
enum Ask {
    /// Which Motor: move this servo out and back.
    Show(u8),
    /// Keep Which Motor's two answers.
    KeepMotors([setup::Answer; 2]),
    Hold {
        role: Role,
        step_deg: f64,
    },
    /// Before Match: a stand whose position is known turns to 6 Down.
    ToDrawing,
    Match,
    /// Try It: move to this pose of [`setup::try_poses`].
    Try(usize),
    Copy(StandId),
    /// Keep the reference limits and come back to rest.
    Finish(PositionNames),
    /// Read whether the stand is still outside its limits.
    Outside,
    /// My stand is built differently: teach it from where it stands.
    BuiltDifferently,
    /// Save Here: keep where the stand stands as this position.
    Teach(Position),
    /// Finish a stand built differently: keep its limits, put each seam
    /// in its gap.
    FinishTaught(PositionNames),
}

/// What the thread answers: the stand opened (its two servos), or the
/// last ask done. Before it opens, whether a stand set up before stands
/// outside its limits and the stands it may copy; after every ask, where
/// the servos are from rest.
enum Answer {
    Opened(Result<[u8; 2], String>),
    Done(Result<(), String>),
    /// Which Motor's move, and the way the servo's counts went.
    Shown(Result<i32, String>),
    /// The stand set up already on the same bus IDs, if any.
    Twin(Option<StandId>),
    /// Whether the stand was taught position by position before: Set Up
    /// opens with My stand is built differently chosen.
    WasTaught(bool),
    Outside(Result<Option<String>, String>),
    Copied(Result<Roles, String>),
    Finished(Result<Vec<String>, String>),
    At(Option<[f64; 2]>),
    /// The positions to teach, each saved or not yet.
    Taught(Vec<TaughtRow>),
}

/// What the thread is doing now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Busy {
    Opening,
    Showing(u8),
    Keeping,
    Jogging,
    /// Turning to 6 Down before Match.
    Turning,
    Matching,
    /// Try It moving to its pose `n`.
    Trying(usize),
    Copying,
    Finishing,
    Looking,
    /// Teaching starts.
    Starting,
    /// Saving where the stand stands as this position.
    Saving(Position),
}

/// Set Up's step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// A stand set up before stands outside its limits: jog it back.
    Outside,
    /// Which Motor, for the servo at this index of the two.
    WhichMotor(usize),
    Match,
    /// Try It: moving to pose `n` of [`setup::try_poses`], or at 3 asking
    /// whether the stand moved the same way.
    TryIt(usize),
    /// A stand built differently: jog to each position and save it.
    Teach,
}

/// The steps as the header names them (Hugh 189 on #3219).
const STEPS: [&str; 3] = ["Which Motor", "Match", "Try It"];

/// What holds a jog: a handle (by role and way) or an arrow key.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Button,
    Key(egui::Key),
}

/// A jog held.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    role: Role,
    sign: f64,
    by: By,
}

/// One stand's Set Up.
pub(crate) struct StandSetup {
    /// The station's name, after Set Up in the header.
    title: String,
    /// The stand as Set Up's messages name it, by its station: "Station
    /// 1's stand is outside its limits." (#3260).
    named: String,
    /// The station's icon and colour, before its name (#3225).
    mark: Option<super::stations::Mark>,
    /// The stand, once Set Up opened it.
    id: Option<StandId>,
    servos: Option<[u8; 2]>,
    step: Step,
    /// The way each servo's counts went in its last Which Motor move.
    ways: [Option<i32>; 2],
    /// The first servo's answer, until the second is picked.
    first: Option<setup::Answer>,
    /// When the last Which Motor move ended: it moves again
    /// [`SHOW_AGAIN`] later.
    shown_at: Option<Instant>,
    /// When the Which Motor move running now started: the pictures swing
    /// with it.
    showing_since: Option<Instant>,
    asks: Sender<Ask>,
    answers: Receiver<Answer>,
    /// Set to stop a held jog.
    stop: Arc<AtomicBool>,
    /// The E-STOP was pressed: Set Up moves the stand by itself no more
    /// (Which Motor's next move, the turn to 6 Down, Try It), only as the
    /// person moves it (Vernon 404 on #3386, #3389). Core's Set Up stops
    /// every move at it.
    e_stopped: Arc<AtomicBool>,
    busy: Option<Busy>,
    fault: Option<String>,
    held: Option<Held>,
    /// The step a tap moves, picked from [`JOG_STEPS_DEG`] and kept while
    /// the app runs (#3308).
    tap_deg: f64,
    drawing: Option<StandDrawing>,
    /// Which Motor's four pictures, in [`Saw::ALL`]'s order.
    tiles: Vec<StandDrawing>,
    /// Both servos' angles from rest after Match, rotation then tilt.
    angles: Option<[f64; 2]>,
    /// The stand set up already on the same bus IDs: its motors are
    /// copied (Hugh 189 on #3219).
    twin: Option<StandId>,
    /// The stand whose motors were copied, once they were.
    copied: Option<StandId>,
    /// Why the stand stands outside its limits, while it does.
    outside: Option<String>,
    /// Once Finish kept the limits, what they miss; or, for a stand built
    /// differently, the positions not taught. Set Up closes then, and the
    /// station card says them under its Stand row (#3310).
    finished: Option<Vec<String>>,
    /// My stand is built differently chosen: Which Motor leads to Teach.
    differently: bool,
    /// Opened because the person said the stand doesn't match its
    /// drawing: it goes straight to Match.
    rematch: bool,
    /// The positions to teach, each saved or not yet.
    taught: Vec<TaughtRow>,
    /// Set by the thread once core's Set Up has changed the stand's
    /// set-up ([`SetUp::changed`]); the thread lets go of it as it ends.
    pub(super) changed: Arc<AtomicBool>,
    /// Set by the thread once core's Set Up has sent a servo a move
    /// ([`SetUp::moved`]).
    pub(super) moved: Arc<AtomicBool>,
}

const CLOSE_HINT: &str = "Stop setting up this stand. What it has kept stays kept.";

/// The thread that holds the stand's controller while Set Up is open.
fn run(
    id: StandId,
    name: String,
    asks: Receiver<Ask>,
    answers: Sender<Answer>,
    (stop, e_stop): (Arc<AtomicBool>, Arc<AtomicBool>),
    (changed, moved): (Arc<AtomicBool>, Arc<AtomicBool>),
    ctx: egui::Context,
) {
    let mut s = match SetUp::open(&id, e_stop) {
        Ok(s) => s,
        Err(e) => {
            let _ = answers.send(Answer::Opened(Err(e)));
            ctx.request_repaint();
            return;
        }
    };
    // Before anything moves: a stand set up before is read, and one in
    // its gap is jogged back first (#3030, After power-off).
    let _ = answers.send(Answer::Outside(s.outside(&name)));
    let _ = answers.send(Answer::Twin(s.twin()));
    let _ = answers.send(Answer::WasTaught(s.is_taught()));
    let _ = answers.send(Answer::Opened(Ok(s.servos())));
    ctx.request_repaint();
    let mut at = s.angles();
    while let Ok(ask) = asks.recv() {
        // The picture moves with the stand through a hold or a Try It
        // move (Walter 211 on #3145).
        let mut seen = |s: &mut SetUp| {
            let now = s.angles();
            if now != at {
                at = now;
                let _ = answers.send(Answer::At(at));
                ctx.request_repaint();
            }
        };
        let answer = match ask {
            Ask::Show(bus_id) => Answer::Shown(s.show(bus_id)),
            Ask::KeepMotors(a) => Answer::Done(s.keep_motors(a)),
            Ask::Hold { role, step_deg } => Answer::Done(s.hold_seen(role, step_deg, &stop, seen)),
            Ask::ToDrawing => Answer::Done(s.turn_to_drawing(Arc::clone(&stop)).map(|_| ())),
            Ask::Match => Answer::Done(s.matched()),
            Ask::Try(n) => {
                let pose = setup::try_poses()[n.min(setup::TRY_MOVES - 1)];
                Answer::Done(s.go_to_seen(pose, &stop, &mut seen))
            }
            Ask::Copy(from) => Answer::Copied(s.copy_from(&from)),
            Ask::Finish(names) => Answer::Finished(s.finish(StandLimits::REFERENCE, names)),
            Ask::Outside => Answer::Outside(s.outside(&name)),
            Ask::BuiltDifferently => Answer::Done(s.built_differently()),
            Ask::Teach(p) => Answer::Done(s.teach(p)),
            Ask::FinishTaught(names) => Answer::Finished(s.finish_taught(names)),
        };
        at = s.angles();
        changed.store(s.changed(), Ordering::Relaxed);
        moved.store(s.moved(), Ordering::Relaxed);
        if answers.send(answer).is_err()
            || answers.send(Answer::At(at)).is_err()
            || answers.send(Answer::Taught(s.taught())).is_err()
        {
            break;
        }
        ctx.request_repaint();
    }
    // Dropping `s` switches the torque off where the stand is.
}

impl StandSetup {
    /// Open stand `id` for the station `title`: the thread opens its
    /// controller now.
    fn open(ctx: &egui::Context, id: StandId, title: String, name: String) -> StandSetup {
        let (mut sheet, asked, answered) = StandSetup::new(title);
        sheet.tap_deg = ctx.data(|d| d.get_temp(tap_id())).unwrap_or(TAP_DEG);
        sheet.id = Some(id.clone());
        sheet.named = name.clone();
        applog::info(&format!(
            "Set Up {} · {}: {}",
            sheet.named,
            sheet.title,
            id.detail()
        ));
        let stops = (Arc::clone(&sheet.stop), Arc::clone(&sheet.e_stopped));
        let ctx = ctx.clone();
        let did = (Arc::clone(&sheet.changed), Arc::clone(&sheet.moved));
        std::thread::Builder::new()
            .name("stand set up".into())
            .spawn(move || run(id, name, asked, answered, stops, did, ctx))
            .ok();
        sheet
    }

    /// Set Up opening, with no thread behind it, in a test.
    #[cfg(test)]
    pub(super) fn opening(title: &str) -> StandSetup {
        StandSetup::new(title.into()).0
    }

    /// Set Up opening, and the thread's ends of its two channels.
    fn new(title: String) -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
        let (asks, asked) = mpsc::channel();
        let (answered, answers) = mpsc::channel();
        let sheet = StandSetup {
            title,
            named: String::new(),
            mark: None,
            id: None,
            servos: None,
            step: Step::WhichMotor(0),
            ways: [None, None],
            first: None,
            shown_at: None,
            showing_since: None,
            asks,
            answers,
            stop: Arc::new(AtomicBool::new(false)),
            e_stopped: Arc::default(),
            busy: Some(Busy::Opening),
            fault: None,
            held: None,
            tap_deg: TAP_DEG,
            drawing: None,
            tiles: Vec::new(),
            angles: None,
            twin: None,
            copied: None,
            outside: None,
            finished: None,
            differently: false,
            rematch: false,
            taught: Vec::new(),
            changed: Arc::new(AtomicBool::new(false)),
            moved: Arc::default(),
        };
        (sheet, asked, answered)
    }

    fn ask(&mut self, ask: Ask, busy: Busy) {
        self.fault = None;
        match self.asks.send(ask) {
            Ok(()) => self.busy = Some(busy),
            Err(_) => self.fault = Some("The stand's controller closed.".into()),
        }
    }

    /// Which Motor for servo `n` of the two: move it out and back.
    fn show(&mut self, n: usize) {
        self.step = Step::WhichMotor(n);
        if let Some(ids) = self.servos {
            self.ask(Ask::Show(ids[n]), Busy::Showing(ids[n]));
            self.showing_since = Some(Instant::now());
        }
    }

    /// Which Motor for servo `n`, moving it unless the E-STOP was pressed:
    /// then it waits for Move It Again.
    fn show_unless_stopped(&mut self, n: usize) {
        match self.e_stopped() {
            true => self.step = Step::WhichMotor(n),
            false => self.show(n),
        }
    }

    /// Move It Again: Which Motor's moves start again for servo `n`, as
    /// the person asked.
    fn move_again(&mut self, n: usize) {
        self.goes_on();
        self.show(n);
    }

    /// Which Motor from the start, as the person asked: both answers
    /// forgotten.
    fn ask_again(&mut self) {
        self.goes_on();
        self.ways = [None, None];
        self.first = None;
        self.copied = None;
        self.show(0);
    }

    /// Take in what the thread answered.
    pub(super) fn poll(&mut self) {
        while let Ok(a) = self.answers.try_recv() {
            let was = self.busy.take();
            match a {
                Answer::Opened(Ok(ids)) => {
                    self.servos = Some(ids);
                    // An outside stand is jogged back before Which Motor
                    // moves; a twin's motors are copied.
                    match (self.step, self.twin.clone()) {
                        (Step::Outside, _) => self.busy = None,
                        // The person said it doesn't match its drawing:
                        // where it is isn't known, so nothing turns.
                        _ if self.rematch => self.step = Step::Match,
                        (_, Some(twin)) if !self.differently => {
                            self.ask(Ask::Copy(twin), Busy::Copying)
                        }
                        _ => self.show_unless_stopped(0),
                    }
                }
                Answer::Twin(twin) => {
                    self.twin = twin;
                    self.busy = was;
                }
                Answer::Outside(Ok(words)) => {
                    if words.is_some() {
                        self.step = Step::Outside;
                    }
                    self.outside = words;
                    if was != Some(Busy::Looking) {
                        self.busy = was;
                    }
                }
                Answer::Outside(Err(e)) | Answer::Finished(Err(e)) => self.refusal(&e),
                Answer::Copied(Err(e)) => {
                    self.refusal(&e);
                    self.show_unless_stopped(0);
                }
                Answer::Copied(Ok(_)) => {
                    self.copied = self.twin.clone();
                    self.on_to_match();
                }
                Answer::Shown(Ok(way)) => {
                    if let Step::WhichMotor(n) = self.step {
                        self.ways[n] = Some(way);
                    }
                    self.shown_at = Some(Instant::now());
                }
                Answer::Shown(Err(e)) => {
                    self.refusal(&e);
                    self.shown_at = None;
                }
                Answer::Finished(Ok(missed)) => self.finished = Some(missed),
                Answer::At(at) => {
                    self.angles = at;
                    self.busy = was;
                }
                Answer::WasTaught(taught) => {
                    self.differently = taught;
                    self.busy = was;
                }
                Answer::Taught(rows) => {
                    self.taught = rows;
                    self.busy = was;
                }
                Answer::Opened(Err(e)) => {
                    self.fault = Some(format!("Couldn't open the stand: {e}."))
                }
                Answer::Done(Err(e)) => self.refused(was, &e),
                Answer::Done(Ok(())) => self.done(was),
            }
        }
    }

    /// Why the last ask was refused, shown under the step.
    fn refusal(&mut self, e: &str) {
        applog::info(&format!("stand set up: {e}"));
        self.fault = Some(format!("{}.", capital(e.trim_end_matches('.'))));
    }

    /// `was` refused: say why. A Try It move refused stops Try It where
    /// it is, so the person can answer No.
    fn refused(&mut self, was: Option<Busy>, e: &str) {
        self.refusal(e);
        if let Some(Busy::Trying(_)) = was {
            self.step = Step::TryIt(setup::TRY_MOVES);
        }
    }

    /// The thread finished `was`: on to what comes next.
    fn done(&mut self, was: Option<Busy>) {
        match was {
            Some(Busy::Keeping) if self.differently => {
                self.ask(Ask::BuiltDifferently, Busy::Starting)
            }
            Some(Busy::Keeping) => self.on_to_match(),
            Some(Busy::Starting) => self.step = Step::Teach,
            // After an E-STOP, Match is kept and Try It waits: It Looks
            // Like This again goes on (#3389).
            Some(Busy::Matching) if self.e_stopped() => {}
            Some(Busy::Matching) => self.try_it(0),
            // Stopped (Space or the E-STOP), it asks at once.
            Some(Busy::Trying(n))
                if n + 1 < setup::TRY_MOVES && !self.stop.load(Ordering::Relaxed) =>
            {
                self.try_it(n + 1)
            }
            Some(Busy::Trying(_)) => self.step = Step::TryIt(setup::TRY_MOVES),
            Some(Busy::Jogging) if self.step == Step::Outside => {
                self.ask(Ask::Outside, Busy::Looking)
            }
            _ => {}
        }
    }

    /// On to Match. A stand whose position the app knows turns to 6 Down
    /// first, the pose Match draws, so a stand a take left elsewhere isn't
    /// kept as its zeros there (Hugh 211 on #3357); It Looks Like This
    /// waits for it. Core says whether it is known
    /// ([`SetUp::turn_to_drawing`]): one that isn't is matched by eye, as
    /// is any after an E-STOP (Vernon 404 on #3386).
    fn on_to_match(&mut self) {
        self.step = Step::Match;
        if self.e_stopped() {
            return;
        }
        self.stop.store(false, Ordering::Relaxed);
        self.ask(Ask::ToDrawing, Busy::Turning);
    }

    /// Try It's move to its pose `n`. It is seen from the front, so the
    /// drawing turns back to its own view (Walter 227 on #3223).
    fn try_it(&mut self, n: usize) {
        self.step = Step::TryIt(n);
        if let Some(d) = &mut self.drawing {
            d.turn_home();
        }
        self.stop.store(false, Ordering::Relaxed);
        self.ask(Ask::Try(n), Busy::Trying(n));
    }

    /// Whether the E-STOP was pressed, and the person has started nothing
    /// since.
    fn e_stopped(&self) -> bool {
        self.e_stopped.load(Ordering::Relaxed)
    }

    /// The person starts a move: the last E-STOP no longer stops it.
    fn goes_on(&self) {
        self.e_stopped.store(false, Ordering::Relaxed);
    }

    /// Yes, the Same Way, or a taught stand's Finish, as the person asked.
    fn finish(&mut self, ask: Ask) {
        self.goes_on();
        self.ask(ask, Busy::Finishing);
    }

    /// The person tapped picture `saw` for servo `n`.
    fn picked(&mut self, n: usize, saw: Saw) {
        let (Some(ids), Some(way)) = (self.servos, self.ways[n]) else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.goes_on();
        let answer = setup::Answer {
            bus_id: ids[n],
            way,
            saw,
        };
        match (n, self.first) {
            (0, _) => {
                self.first = Some(answer);
                self.show(1);
            }
            (_, Some(first)) => self.ask(Ask::KeepMotors([first, answer]), Busy::Keeping),
            _ => self.ask_again(),
        }
    }

    /// The pictures Which Motor offers for servo `n`: all four for the
    /// first; for the second, the two of the role left.
    fn offered(&self, n: usize) -> Vec<Saw> {
        let taken = (n > 0)
            .then_some(self.first)
            .flatten()
            .map(|a| a.saw.role());
        (Saw::ALL.into_iter())
            .filter(|s| Some(s.role()) != taken)
            .collect()
    }

    /// While no picture is picked, the servo moves again
    /// [`SHOW_AGAIN`] after its last move.
    fn show_again(&mut self, now: Instant) {
        let Step::WhichMotor(n) = self.step else {
            return;
        };
        let due = self
            .shown_at
            .is_some_and(|t| now.duration_since(t) >= SHOW_AGAIN);
        if due && self.busy.is_none() && self.fault.is_none() && !self.e_stopped() {
            self.show(n);
        }
    }

    /// Start a jog of `role` the `sign` way, held by `by`.
    fn press(&mut self, role: Role, sign: f64, by: By) {
        if self.busy.is_some() || self.held.is_some() {
            return;
        }
        self.goes_on();
        self.stop.store(false, Ordering::Relaxed);
        let step_deg = sign * self.tap_deg;
        self.ask(Ask::Hold { role, step_deg }, Busy::Jogging);
        self.held = Some(Held { role, sign, by });
    }

    /// Let go of a held jog, or stop one (Space, the E-STOP).
    pub(super) fn let_go(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.held = None;
    }

    /// The E-STOP: what moves stops, and nothing moves by itself after
    /// it, only as the person moves the stand (#3389).
    pub(super) fn e_stop(&mut self) {
        self.e_stopped.store(true, Ordering::Relaxed);
        self.let_go();
    }

    /// A held jog, the turn to 6 Down or a Try It move is running: a click
    /// outside stops it first.
    fn moving(&self) -> bool {
        matches!(
            self.busy,
            Some(Busy::Jogging) | Some(Busy::Turning) | Some(Busy::Trying(_))
        )
    }
}

/// However Set Up goes (Settings closing too), what moves stops: Esc no
/// longer reaches its thread.
impl Drop for StandSetup {
    fn drop(&mut self) {
        self.e_stop();
    }
}

/// `words` with a capital first letter.
fn capital(words: &str) -> String {
    let mut c = words.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// An arrow key's jog: Left and Right turn the rotation, Up and Down the
/// tilt.
fn key_jog(key: egui::Key) -> Option<(Role, f64)> {
    match key {
        egui::Key::ArrowLeft => Some((Role::Rotation, -1.0)),
        egui::Key::ArrowRight => Some((Role::Rotation, 1.0)),
        egui::Key::ArrowUp => Some((Role::Tilt, 1.0)),
        egui::Key::ArrowDown => Some((Role::Tilt, -1.0)),
        _ => None,
    }
}

/// A jog button's words and its hint.
type JogWay = (&'static str, String);

/// A jog row: its role, its name and its two ways, − then +.
type JogRow = (Role, &'static str, [JogWay; 2]);

/// The jog rows: the rotation, then the tilt.
type Jogs = [JogRow; 2];

/// The jog buttons: each role's two ways, in the words of
/// docs/reference/stand-vocabulary.md (section 3): the rotation clockwise
/// or anticlockwise as seen from the front, the tilt's + way the clamp
/// toward you, which at 6 Down turns the dial to face your left and at 3 Down to
/// face up (Norm 166). Positions are named in `names`; each hint gives the
/// arrow key that jogs that way.
fn jogs(names: PositionNames) -> Jogs {
    let zero = setup::rest_name(names);
    let three = Position::H9.short_in(names);
    [
        (
            Role::Rotation,
            "Turn on its dial",
            [
                (
                    ANTICLOCKWISE,
                    "Rotate the watch anticlockwise, as seen from the front (← key)".into(),
                ),
                (
                    CLOCKWISE,
                    "Rotate the watch clockwise, as seen from the front (→ key)".into(),
                ),
            ],
        ),
        (
            Role::Tilt,
            "Tilt the clamp",
            [
                (
                    CLAMP_AWAY_FROM_YOU,
                    format!(
                        "Tilt the watch so the clamp goes away from you (↓ key). At {zero} the \
                         dial turns to face your right; at {three}, to face down."
                    ),
                ),
                (
                    CLAMP_TOWARD_YOU,
                    format!(
                        "Tilt the watch so the clamp comes toward you (↑ key). At {zero} the \
                         dial turns to face your left; at {three}, to face up."
                    ),
                ),
            ],
        ),
    ]
}

impl TimegrapherApp {
    /// Why station `i`'s stand can't be set up now, if it can't: as for a
    /// wiggle, and one Set Up at a time. Not for listening: Set Up holds
    /// the stand while the take goes on (#3348).
    pub(super) fn set_up_refused(&self, i: usize) -> stand_row::Refusal {
        if self.stands.setup.is_some() {
            return Some("Another stand is being set up".into());
        }
        if let Some(why) = self.set_up_hold_refused() {
            return Some(why.into());
        }
        self.stand_move_refused(i)
    }

    /// Open Set Up for station `i`'s stand, unless refused.
    pub(super) fn set_up_stand(&mut self, ctx: &egui::Context, i: usize) {
        if self.set_up_refused(i).is_some() {
            return;
        }
        self.set_up_on(ctx, i, false);
    }

    /// All Clear's Set Up… on a row whose stand isn't known: the one way
    /// to set up a stand the E-STOP holds, so it can be resumed. It stays
    /// held; the sheet reads it back as Set Up closes (Hugh 200 on #3290).
    pub(super) fn set_up_held_stand(&mut self, ctx: &egui::Context, i: usize) {
        // A stand turning back after the last Set Up is no reason to wait:
        // this one stopped as it did, or another's.
        let hold = self.stands.hold.as_ref();
        let free = self.stands.setup.is_none()
            && hold.is_none_or(super::set_up_hold::SetUpHold::turns_back);
        let refused = self.stand_move_refused(i);
        if free && refused.is_none_or(|why| why == stand_row::HELD_FIRST) {
            self.set_up_on(ctx, i, false);
        }
    }

    /// Set Up on station `i`, at Match if `at_match`: while its take goes
    /// on, or a test may hold its stand open, Set Up holds the stand first
    /// (#3348, `set_up_hold.rs`).
    fn set_up_on(&mut self, ctx: &egui::Context, i: usize, at_match: bool) {
        match self.set_up_must_hold(i) {
            true => self.hold_for_set_up(ctx, i, at_match),
            false => self.open_set_up(ctx, i, at_match),
        }
    }

    /// Set Up opens on station `i`'s stand, at Match if `at_match`.
    pub(super) fn open_set_up(&mut self, ctx: &egui::Context, i: usize, at_match: bool) {
        let Some(id) = self.stations[i].stand.clone() else {
            return;
        };
        // Set Up moves the stand: where its last turn read it no longer
        // holds, and it isn't known where until Set Up finishes, or turns
        // back (#3449).
        let motion = self.stand_motion(&id);
        motion.live.clear();
        motion.set_lost(true);
        // A test's own stands: Set Up opens no controller of its own.
        #[cfg(test)]
        if super::stand_turn::tests::OPENER.with(|o| o.borrow().is_some()) {
            let mut s = StandSetup::opening(&self.station_title(i));
            self.stand_motion(&id).set_up_opens(&s.moved);
            (s.id, s.rematch) = (Some(id), at_match);
            // Which Motor moves a servo as soon as Set Up opens.
            s.moved.store(true, Ordering::Relaxed);
            self.stands.setup = Some(s);
            return;
        }
        let motion = self.stand_motion(&id);
        let mut s = StandSetup::open(ctx, id, self.station_title(i), self.stand_called(i));
        motion.set_up_opens(&s.moved);
        s.mark = Some(self.station_mark(i));
        s.rematch = at_match;
        self.stands.set_ups.retain(|f| f.strong_count() > 0);
        self.stands.set_ups.push(Arc::downgrade(&s.changed));
        self.stands.setup = Some(s);
    }

    /// [`Self::set_up_stand`], going straight to Match once open: the
    /// person said the stand doesn't match its drawing (plan #3198 step
    /// 3). Which Motor's answers are kept already.
    pub(super) fn set_up_stand_at_match(&mut self, ctx: &egui::Context, i: usize) {
        if self.set_up_refused(i).is_none() {
            self.set_up_on(ctx, i, true);
        }
    }

    /// Whose motors Set Up copied, named as the user knows it (Hugh 193
    /// on #3234): the station whose stand it is, else the stand's name.
    fn copied_name(&self, id: &StandId) -> String {
        match (0..self.stations.len()).find(|&i| self.stations[i].stand.as_ref() == Some(id)) {
            Some(i) => self.station_title(i),
            None => self.stand_name(id).unwrap_or_else(|| id.detail()),
        }
    }

    /// The name the last look gave stand `id`, if it found it.
    fn stand_name(&self, id: &StandId) -> Option<String> {
        (self.stands.found.iter())
            .flat_map(|f| f.stands.iter())
            .find(|s| s.id == *id)
            .map(|s| s.name.clone())
    }

    /// Stand `id` is set up now, or no longer: its row says so without
    /// another look.
    fn stand_set_up(&mut self, id: &StandId, set_up: bool) {
        let found = self
            .stands
            .found
            .iter_mut()
            .flat_map(|f| f.stands.iter_mut());
        let listed = self.stands.connected.iter_mut().flatten();
        for f in found.chain(listed).filter(|f| f.id == *id) {
            f.set_up = set_up;
        }
        // What an earlier Finish left out is said no longer.
        self.stands.missed.remove(id);
        // The Stand pane reads its pose again from the new Set Up (Norm
        // 248 on #3290).
        self.stands.pane_pose = None;
    }

    /// Set Up, over the whole window, while open.
    pub(super) fn stand_setup_dialog(&mut self, ctx: &egui::Context) {
        let names = self.position_names;
        let copied = match &self.stands.setup {
            Some(s) => (s.copied.as_ref()).map(|c| self.copied_name(c)),
            None => return,
        };
        let Some(s) = &mut self.stands.setup else {
            return;
        };
        s.poll();
        s.show_again(Instant::now());
        // Which Motor's pictures move, and its next move waits on time.
        ctx.request_repaint_after(Duration::from_millis(50));
        let mut close = false;
        let window = ctx.content_rect();
        let inner = window.shrink(theme::inset(window.width()));
        let frame = egui::Frame::popup(&ctx.style()).inner_margin(egui::Margin::same(20));
        let room = inner.size() - frame.total_margin().sum();
        let modal = theme::sheet(egui::Id::new("set up a stand"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_size(room);
                ui.set_max_size(room);
                ui.spacing_mut().item_spacing.y = 8.0;
                close = header(ui, s, room.x);
                ui.add_space(6.0);
                match s.step {
                    Step::Outside => outside_step(ui, s, names),
                    Step::WhichMotor(n) => which_motor(ui, s, n),
                    Step::Match => match_step(ui, s, names, copied.as_deref()),
                    Step::TryIt(n) => try_step(ui, s, n, names),
                    Step::Teach => teach_step(ui, s, names),
                }
                if let Some(f) = &s.fault {
                    let words = RichText::new(f)
                        .size(13.0)
                        .color(theme::pal(ui).text_secondary);
                    ui.add(egui::Label::new(words).wrap());
                }
            });
        // The press on Set Up… lifts Settings to the top on the frame Set
        // Up first shows, so Set Up is kept above it.
        if !egui::Popup::is_any_open(ctx) {
            ctx.move_to_top(modal.response.layer_id);
        }
        // A click outside stops a moving stand first.
        let s = self.stands.setup.as_mut().expect("shown above");
        if modal.should_close() {
            match s.moving() {
                true => s.let_go(),
                false => close = true,
            }
        }
        // Finished, Set Up closes, back where it was opened from: the
        // station card says the stand is set up (#3310).
        let finished = s.finished.take().zip(s.id.clone());
        let taught = s.differently;
        close |= finished.is_some();
        // Closed while teaching, the stand is kept as being taught, so not
        // set up, though it was before (Walter 189); nor is one whose
        // motors were answered otherwise than before (#3657).
        let teaching = s.step == Step::Teach || s.busy == Some(Busy::Starting);
        let left = (s.id.clone()).filter(|id| {
            let undone = || stand_turn::unready(id) == Some(turn::Unready::NotSetUp);
            close && finished.is_none() && (teaching || undone())
        });
        if close {
            s.let_go();
            self.stands.setup = None;
        }
        if let Some((missed, id)) = finished {
            self.stand_set_up(&id, true);
            // A taught stand ends where its limits' middles are.
            if !taught {
                self.card_at_set_up_end(&id);
            }
            if !missed.is_empty() {
                self.stands.missed.insert(id, missed);
            }
        }
        if let Some(id) = left {
            self.stand_set_up(&id, false);
        }
    }
}

/// Below this width the step bar says "Step 2 of 3", and Match puts its
/// words under the drawing.
const NARROW: f32 = theme::SHEET_NARROW;

/// From this window width up, the pictures' side column is wide.
const WIDE: f32 = theme::SHEET_WIDE;

/// The header: Set Up and the station's icon in its colour and name
/// (#3225), the step bar in the middle,
/// Close at the right, `w` wide. True when Close is pressed.
fn header(ui: &mut egui::Ui, s: &StandSetup, w: f32) -> bool {
    let pal = theme::pal(ui);
    let mut pressed = false;
    let row = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(Vec2::new(w, 34.0), row, |ui| {
        ui.label(RichText::new("Set Up").font(theme::semibold(20.0)));
        if let Some(m) = s.mark {
            super::stations::mark(ui, m);
        }
        ui.label(RichText::new(&s.title).size(16.0).color(pal.text));
        let steps: &[&str] = match s.differently {
            true => &TEACH_STEPS,
            false => &STEPS,
        };
        let (at, current) = step_at(s.step);
        let bar = steps_bar(steps, at, current, w < NARROW, pal);
        let rest = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new(rest, 34.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let close = theme::secondary(ui, "Close");
                pressed = ui.add(close).on_hover_text(CLOSE_HINT).clicked();
                let room = ui.available_width();
                ui.allocate_ui_with_layout(
                    Vec2::new(room, 34.0),
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| ui.label(bar),
                );
            },
        );
    });
    pressed
}

/// Where `step` stands in the bar: its index, and whether it is current
/// (none is while an outside stand is jogged back).
fn step_at(step: Step) -> (usize, bool) {
    match step {
        Step::Outside => (0, false),
        Step::WhichMotor(_) => (0, true),
        Step::Match | Step::Teach => (1, true),
        Step::TryIt(_) => (2, true),
    }
}

/// The step bar: `1  Which Motor  2  Match  3  Try It`, done and current
/// in the accent, to come in light grey; `narrow`, "Step 2 of 3".
fn steps_bar(
    steps: &[&str],
    at: usize,
    current: bool,
    narrow: bool,
    pal: &theme::Palette,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let fmt = |c: Color32, strong: bool| egui::TextFormat {
        font_id: match strong {
            true => theme::semibold(14.0),
            false => egui::FontId::proportional(14.0),
        },
        color: c,
        ..Default::default()
    };
    if narrow {
        let n = (at + 1).min(steps.len());
        job.append(
            &format!("Step {n} of {}", steps.len()),
            0.0,
            fmt(pal.accent, true),
        );
        return job;
    }
    for (k, name) in steps.iter().enumerate() {
        let reached = k < at || (k == at && current);
        let c = match reached {
            true => pal.accent,
            false => pal.text_tertiary,
        };
        if k > 0 {
            job.append("      ", 0.0, fmt(c, false));
        }
        job.append(&format!("{}  ", k + 1), 0.0, fmt(c, true));
        job.append(name, 0.0, fmt(c, k == at && current));
    }
    job
}

/// Where the step a tap moves is kept while the app runs.
fn tap_id() -> egui::Id {
    egui::Id::new("set up tap step")
}

/// From this width up a jog pad row's name sits beside its buttons, in
/// this much room, points.
const PAD_BESIDE: f32 = 440.0;
const PAD_NAME_W: f32 = 120.0;
/// A jog pad button's height, points: big enough to hold down.
const PAD_BUTTON_H: f32 = 32.0;

/// The words under the jog pad.
const PAD_KEYS_WORDS: &str =
    "Tap to move a step, hold to keep moving. Keys: ← → turn, ↑ ↓ tilt, Space stops.";

/// The jog pad (#3308): each row of `jogs` with its name above its two
/// buttons, the Step picker, and the keys; the arrow keys of those roles
/// jog too. For Match, Teach and a stand outside its limits.
fn jog_controls(ui: &mut egui::Ui, s: &mut StandSetup, jogs: &[JogRow]) {
    jog_keys(ui, s, jogs);
    let pal = theme::pal(ui);
    // Each row's name beside its buttons where they fit, above them in a
    // narrow column.
    let beside = ui.available_width() >= PAD_BESIDE;
    let name = |ui: &mut egui::Ui, words: &str| {
        let words = RichText::new(words).size(14.0).color(pal.text_secondary);
        match beside {
            true => {
                let left = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(Vec2::new(PAD_NAME_W, PAD_BUTTON_H), left, |ui| {
                    ui.set_min_width(PAD_NAME_W);
                    ui.label(words)
                });
            }
            false => {
                ui.label(words);
            }
        };
    };
    for (role, row, ways) in jogs {
        let role = *role;
        let buttons = |ui: &mut egui::Ui, s: &mut StandSetup| {
            for (k, (words, hint)) in ways.iter().enumerate() {
                let sign = if k == 0 { -1.0 } else { 1.0 };
                let words = RichText::new(*words).size(15.0);
                let button = egui::Button::new(words).min_size(Vec2::new(44.0, PAD_BUTTON_H));
                jog_held(ui, s, role, sign, button, hint);
            }
        };
        match beside {
            true => ui.horizontal(|ui| {
                name(ui, row);
                buttons(ui, s);
            }),
            false => {
                name(ui, row);
                ui.horizontal_wrapped(|ui| buttons(ui, s))
            }
        };
    }
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        name(ui, "Step");
        let words: Vec<(f64, String, String)> = (JOG_STEPS_DEG.iter())
            .map(|d| (*d, format!("{d}°"), format!("A tap moves the stand {d}°")))
            .collect();
        let choices: Vec<(f64, &str, &str)> = (words.iter())
            .map(|(d, w, h)| (*d, w.as_str(), h.as_str()))
            .collect();
        if theme::segmented(ui, &mut s.tap_deg, &choices) {
            let step = s.tap_deg;
            ui.data_mut(|d| d.insert_temp(tap_id(), step));
        }
    });
    let keys = RichText::new(PAD_KEYS_WORDS)
        .size(12.0)
        .color(pal.text_secondary);
    ui.add(egui::Label::new(keys).wrap());
}

/// A jog `button`: pressed, the stand moves a step; held, it keeps moving
/// until let go.
fn jog_held(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    role: Role,
    sign: f64,
    button: egui::Button,
    hint: &str,
) -> egui::Response {
    // Marked while this role and way moves, whether a button or a key
    // holds it; let go here only when the button holds it.
    let marked = s.held.is_some_and(|h| h.role == role && h.sign == sign);
    let holding = s.held.is_some_and(|h| marked && h.by == By::Button);
    let free = s.busy.is_none() || marked;
    // Sensed as a drag too: a press held past egui's longest click
    // (0.8 s) is still down on the button (Walter 183).
    let button = button.selected(marked).sense(egui::Sense::click_and_drag());
    let resp = ui.add_enabled(free, button).on_hover_text(hint);
    let down = resp.is_pointer_button_down_on();
    // A tap whose press and release land in one frame is never down: it
    // still makes its one step.
    let tapped = resp.clicked() && ui.input(|i| i.pointer.any_pressed());
    if (down || tapped) && !holding {
        s.press(role, sign, By::Button);
    }
    if s.held
        .is_some_and(|h| h.by == By::Button && h.role == role && h.sign == sign)
        && !down
    {
        s.let_go();
    }
    resp
}

/// The arrow keys of the roles in `jogs` jog while held; Space stops.
fn jog_keys(ui: &mut egui::Ui, s: &mut StandSetup, jogs: &[JogRow]) {
    let events = ui.input(|i| i.events.clone());
    for e in events {
        let egui::Event::Key {
            key,
            pressed,
            repeat,
            ..
        } = e
        else {
            continue;
        };
        if key == egui::Key::Space && pressed {
            s.let_go();
            continue;
        }
        let Some((role, sign)) = key_jog(key).filter(|(r, _)| jogs.iter().any(|j| j.0 == *r))
        else {
            continue;
        };
        match (pressed, repeat) {
            (true, false) => s.press(role, sign, By::Key(key)),
            (false, _) if s.held.is_some_and(|h| h.by == By::Key(key)) => s.let_go(),
            _ => {}
        }
    }
}

/// The stand drawn at `pose`, `size` points, in `ui`.
fn drawing(ui: &mut egui::Ui, s: &mut StandSetup, pose: setup::Pose, size: Vec2) -> egui::Response {
    let pose = Pose {
        rotation_deg: pose.rotation_deg,
        tilt_deg: pose.tilt_deg,
    };
    let d = s.drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
    d.show(ui, pose, size)
}

#[cfg(test)]
#[path = "stand_setup_tests.rs"]
mod tests;
