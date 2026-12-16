//! Set Up a motorised stand (#3030, S7a, S7b and S8), from its station's
//! Stand row: a sheet with the steps Motors · Match · Check · Reach ·
//! Limits, or Motors · Reach · Teach for a stand built differently.
//! **Motors** moves each servo a few degrees each way in turn and asks
//! what it did, which gives the servos' roles; or **Copy From Another
//! Stand** takes them from a stand set up already. **Match** shows the
//! reference stand drawn at its rest pose (6D) and jogs the real one until
//! it matches; It Matches keeps both zeros. **Check** turns each servo 45°
//! and asks whether it went as the drawing shows. **Reach** jogs the
//! rotation slowly each way until the tilt cable is just taut and keeps
//! how far it went, with its full turns (#3099, Norm 201; `stand_reach.rs`).
//! **Limits** keeps each
//! servo's ends, set by jogging to them or typed, and names any position
//! they miss. **My Stand Is Built Differently**, chosen on Motors, teaches
//! the stand each position, after Reach, instead of Match, Check and
//! Limits (variant B, `stand_teach.rs`). A stand set up before that now stands outside its
//! limits is first jogged back between them.
//!
//! The stand's controller is opened by the press of Set Up and held by a
//! thread of the sheet's own until the sheet closes, when the torque goes
//! off where the stand is. Every move is core's
//! ([`timegrapher_core::stand::setup`]); the sheet only asks for them and
//! shows what is running. A jog button or arrow key held keeps the stand
//! moving at the speed chosen until it is let go; Space or Escape stops it.

use super::stand_drawing::{Pose, StandDrawing};
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::session::Position;
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::setup::{
    self, Copied, Did, Role, Roles, RolesFault, Seen, SetUp, Speed, StandLimits, TaughtRow,
    WindChoice, WindQuestion, ANTICLOCKWISE, CHECKS, CLAMP_AWAY_FROM_YOU, CLAMP_TOWARD_YOU,
    CLOCKWISE, GUARDED_STEPS_DEG, JOG_STEPS_DEG,
};

#[path = "stand_checks.rs"]
mod checks;
use checks::{check_step, finished_lines, finished_step, limits_step, outside_step, Ends};

#[path = "stand_teach.rs"]
mod teach;
use teach::{differently_button, taught_finished_step, teach_jogs, teach_step, TEACH_STEPS};

#[path = "stand_reach.rs"]
mod reach;
use reach::{held_view, reach_step};

/// What the sheet asks its thread to do.
#[derive(Debug, PartialEq)]
enum Ask {
    Show(u8),
    KeepRoles(Roles),
    Hold {
        role: Role,
        step_deg: f64,
        speed: Speed,
    },
    Match,
    /// Check: turn this servo 45° from rest.
    Check(Role),
    /// What the user saw its Check move do.
    Seen(Role, Seen),
    Copy(StandId),
    /// Keep the limits and come back to rest.
    Finish(StandLimits, PositionNames),
    /// Read whether the stand is still outside its limits.
    Outside,
    /// My Stand Is Built Differently: teach it from where it stands.
    BuiltDifferently,
    /// Save Here: keep where the stand stands as this position.
    Teach(Position),
    /// Finish a stand built differently: keep its limits, put each seam
    /// in its gap.
    FinishTaught(PositionNames),
    /// The person answered how the stand's kept cable wind stands.
    ConfirmWind(WindChoice),
    /// The person jogged the stand to 6 down (or where teaching started),
    /// the tilt cable unwound.
    ConfirmZero,
    /// The person jogged the rotation slowly until the tilt cable is just
    /// taut: keep that as its reach that way (#3099).
    Reach,
    /// The sheet comes to the Reach step (true) or leaves it (Norm 201).
    ReachStep(bool),
}

/// What the thread answers: the stand opened (its two servos), or the
/// last ask done. Before it opens, whether a stand set up before stands
/// outside its limits, the stands it may copy and the limits it keeps;
/// after every ask, where the servos are from rest.
enum Answer {
    Opened(Result<[u8; 2], String>),
    Done(Result<(), String>),
    Kept {
        copies: Vec<StandId>,
        limits: Option<StandLimits>,
    },
    /// Whether the stand was taught position by position before: the
    /// sheet opens with My Stand Is Built Differently chosen.
    WasTaught(bool),
    Outside(Result<Option<String>, String>),
    Copied(Result<Copied, String>),
    Finished(Result<Vec<String>, String>),
    At(Option<[f64; 2]>),
    /// The positions to teach, each saved or not yet.
    Taught(Vec<TaughtRow>),
    /// What the person is asked of the kept cable winds, and each one
    /// that isn't known, if any (#3099).
    Winds(Option<WindQuestion>, Option<String>),
    /// The rotation's reach recorded so far, anticlockwise then
    /// clockwise from 6D.
    Reached(Result<[Option<f64>; 2], String>),
    /// Where the software holds the stand, rotation then tilt from 6 down
    /// with their full turns, if it is known or waits for a confirm;
    /// what to do while the rotation is wound a full turn or more; and
    /// whether the rotation's jogs are guarded (Norm 201).
    Held {
        angles: Option<[f64; 2]>,
        wound: Option<String>,
        guarded: bool,
        /// On the Reach step at the edge of the jog, why it goes no
        /// further (Hugh 178).
        edge: Option<String>,
    },
}

/// What the thread is doing now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Busy {
    Opening,
    Showing(u8),
    Keeping,
    Jogging,
    Matching,
    Checking(Role),
    /// Back to rest after the user said what the Check move did.
    Returning(Role, Seen),
    Copying,
    Finishing,
    Looking,
    /// Teaching starts.
    Starting,
    /// Saving where the stand stands as this position.
    Saving(Position),
    Confirming,
    Reaching,
    /// Coming to this step, the Reach step's guard set as it needs.
    Entering(Step),
}

/// The sheet's step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// A stand set up before stands outside its limits: jog it back.
    Outside,
    /// Showing the servo at this index of the two, and asking what it did.
    Motors(usize),
    Match,
    /// Both zeros kept: Check, Reach and Limits come next.
    Matched,
    /// Check's move of the servo at this index of [`CHECKS`].
    Check(usize),
    /// The rotation jogged slowly each way until the tilt cable is just
    /// taut, and its reach kept.
    Reach,
    Limits,
    /// A stand built differently: jog to each position and save it.
    Teach,
    /// The limits kept: set up.
    Finished,
}

/// The steps as the sheet's header names them.
const STEPS: [&str; 5] = ["Motors", "Match", "Check", "Reach", "Limits"];

/// What holds a jog: a button (by role and way) or an arrow key.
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

/// One stand's Set Up sheet.
pub(crate) struct StandSetup {
    title: String,
    /// The stand, once the sheet opened it.
    id: Option<StandId>,
    servos: Option<[u8; 2]>,
    step: Step,
    did: [Option<Did>; 2],
    asks: Sender<Ask>,
    answers: Receiver<Answer>,
    /// Set to stop a held jog.
    stop: Arc<AtomicBool>,
    busy: Option<Busy>,
    fault: Option<String>,
    /// The fault is Motors' move refused, not a jog's (Walter 211 on
    /// #3145): the answers wait for a move that went.
    show_refused: bool,
    jog_step: f64,
    speed: Speed,
    held: Option<Held>,
    drawing: Option<StandDrawing>,
    /// The drawing's size now: as much of the window as the sheet's other
    /// rows leave ([`drawing_fit`]).
    drawing_size: Vec2,
    /// Both servos' angles from rest after Match, rotation then tilt.
    angles: Option<[f64; 2]>,
    /// The limits as typed or set here.
    ends: Ends,
    /// The stands set up already, to copy from.
    copies: Vec<StandId>,
    /// Why the stand stands outside its limits, while it does.
    outside: Option<String>,
    /// What the limits kept miss, once finished; or, for a stand built
    /// differently, the positions not taught.
    missed: Vec<String>,
    /// My Stand Is Built Differently chosen: Motors leads to Teach.
    differently: bool,
    /// The positions to teach, each saved or not yet.
    taught: Vec<TaughtRow>,
    /// What the person is asked to confirm of the kept cable wind, until
    /// they do (#3099).
    confirm: Option<WindQuestion>,
    /// Each kept cable wind that isn't known, and what to do (Walter 205).
    not_known: Option<String>,
    /// The rotation's reach, anticlockwise then clockwise from 6D, as
    /// far as it is recorded (#3099).
    pub(super) reach: [Option<f64>; 2],
    /// Where the software holds the stand, rotation then tilt, with their
    /// full turns: drawn and read back for the person to compare.
    held_at: Option<[f64; 2]>,
    /// What to do while the rotation is wound a full turn or more.
    wound: Option<String>,
    /// The rotation's jogs are guarded: Slow, and steps of at most 1°.
    guarded: bool,
    /// On the Reach step at the edge of the jog, why it goes no further.
    edge: Option<String>,
    /// The held state drawn ([`held_view`]), seen from behind on the right.
    held_drawing: Option<StandDrawing>,
}

/// The sheet's width while it shows no drawing, and the least the drawing
/// takes.
const SETUP_W: f32 = 460.0;
/// The drawing's least height, its widest shape (width over height) and
/// its tallest (height over width).
const DRAWING_MIN_H: f32 = 160.0;
const DRAWING_WIDE: f32 = 1.4;
const DRAWING_TALL: f32 = 0.75;
/// Room kept between the sheet and the window's edges.
const SHEET_ROOM: f32 = 12.0;

/// The drawing's size in a `window`, when the sheet's margins and other
/// rows take `chrome`: as tall as the window lets it be, so the person can
/// match small details (#3216), and as wide as that wants, up to the
/// window's width.
fn drawing_fit(window: Vec2, chrome: Vec2) -> Vec2 {
    let room = window - Vec2::splat(2.0 * SHEET_ROOM) - chrome;
    let tall = room.y.max(DRAWING_MIN_H);
    let w = (tall * DRAWING_WIDE).clamp(SETUP_W, room.x.max(SETUP_W));
    Vec2::new(w, tall.min(w * DRAWING_TALL)).floor()
}

/// The words of the Motors answers, as #3030 gives them.
const DIDS: [(Did, &str); 3] = [
    (Did::Tilted, "Tilted the Watch"),
    (Did::Turned, "Turned It on Its Dial"),
    (Did::Nothing, "Nothing Moved"),
];

const MATCH_WORDS: &str = "Jog the stand until it looks like the drawing: the silver tube \
     upright, the cradle level below it, the crown in the clamp, the dial toward you with 12 at \
     the top, and the tilt cable unwound.";

/// The words once It Matches keeps the zeros; `zero` is 6D as the user
/// names positions.
fn matched_words(zero: &str) -> String {
    format!("{zero} is kept as angle 0 for both servos. Check, Reach and Limits come next.")
}

fn check_hint(zero: &str) -> String {
    format!("Move each servo 45° from {zero} in turn, to see it goes the way the drawing shows")
}

const KEYS_WORDS: &str = "Arrow keys jog too. Space stops.";

const COPY_HINT: &str = "Take which servo does what, and which way each turns, from a stand \
     built the same; its limits fill in Limits. Match and Check still run.";

const CLOSE_HINT: &str = "Stop setting up this stand. What it has kept stays kept.";
const DONE_HINT: &str = "Close Set Up. The stand is set up.";

/// The thread that holds the stand's controller while the sheet is open.
fn run(
    id: StandId,
    (name, names): (String, PositionNames),
    asks: Receiver<Ask>,
    answers: Sender<Answer>,
    stop: Arc<AtomicBool>,
    ctx: egui::Context,
) {
    let mut s = match SetUp::open(&id, names) {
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
    let _ = answers.send(Answer::Kept {
        copies: s.copies(),
        limits: s.kept_limits(),
    });
    let _ = answers.send(Answer::WasTaught(s.is_taught()));
    let _ = answers.send(Answer::Winds(s.wind_question(), s.wind_not_known()));
    let kept = s.kept_reach().map_or([None; 2], |r| r.map(Some));
    let _ = answers.send(Answer::Reached(Ok(kept)));
    let _ = answers.send(Answer::Opened(Ok(s.servos())));
    ctx.request_repaint();
    let _ = answers.send(held(&s));
    let mut at = (s.angles(), s.held_angles());
    loop {
        // Waiting for the person, the stand is read every tick, so a hand
        // turn is followed through every full turn (#3099).
        let ask = match asks.recv_timeout(setup::FOLLOW_EVERY) {
            Ok(ask) => ask,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Err(e) = s.tick() {
                    applog::info(&format!("stand set up: {e}"));
                }
                if (s.angles(), s.held_angles()) != at {
                    at = (s.angles(), s.held_angles());
                    if answers.send(Answer::At(at.0)).is_err() || answers.send(held(&s)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let answer = match ask {
            Ask::Show(bus_id) => Answer::Done(s.show(bus_id)),
            Ask::KeepRoles(r) => Answer::Done(s.keep_roles(r)),
            Ask::Hold {
                role,
                step_deg,
                speed,
            } => {
                // The picture moves with the stand through the hold
                // (Walter 211 on #3145).
                let seen = |s: &SetUp| {
                    if (s.angles(), s.held_angles()) != at {
                        at = (s.angles(), s.held_angles());
                        let _ = answers.send(Answer::At(at.0));
                        let _ = answers.send(held(s));
                        ctx.request_repaint();
                    }
                };
                Answer::Done(s.hold_seen(role, step_deg, speed, &stop, seen))
            }
            Ask::Match => Answer::Done(s.matched()),
            Ask::Check(role) => Answer::Done(s.check(role)),
            Ask::Seen(role, seen) => Answer::Done(s.seen(role, seen)),
            Ask::Copy(from) => Answer::Copied(s.copy_from(&from)),
            Ask::Finish(limits, names) => Answer::Finished(s.finish(limits, names)),
            Ask::Outside => Answer::Outside(s.outside(&name)),
            Ask::BuiltDifferently => Answer::Done(s.built_differently()),
            Ask::Teach(p) => Answer::Done(s.teach(p)),
            Ask::FinishTaught(names) => Answer::Finished(s.finish_taught(names)),
            Ask::ConfirmWind(choice) => Answer::Done(s.confirm_wind_as(&choice)),
            Ask::ConfirmZero => Answer::Done(s.confirm_zero()),
            Ask::Reach => Answer::Reached(s.reach_here()),
            Ask::ReachStep(on) => {
                s.reach_step(on);
                Answer::Done(Ok(()))
            }
        };
        at = (s.angles(), s.held_angles());
        if answers.send(answer).is_err()
            || answers.send(Answer::At(s.angles())).is_err()
            || answers.send(held(&s)).is_err()
            || answers.send(Answer::Taught(s.taught())).is_err()
            || (answers.send(Answer::Winds(s.wind_question(), s.wind_not_known()))).is_err()
        {
            break;
        }
        ctx.request_repaint();
    }
    // Dropping `s` switches the torque off where the stand is.
}

/// Where the software holds the stand, and what goes with it.
fn held(s: &SetUp) -> Answer {
    Answer::Held {
        angles: s.held_angles(),
        wound: s.wound_warning(),
        guarded: s.guarded(Role::Rotation),
        edge: s.reach_edge_words(),
    }
}

/// The words for a Motors answer that gives no roles.
fn roles_fault_words(f: RolesFault) -> String {
    match f {
        RolesFault::NothingMoved(id) => format!(
            "The servo on bus ID {id} didn't move. Check its cable and power, then move them \
             again."
        ),
        RolesFault::Same => "Both servos did the same, but one should tilt the watch and the \
                             other turn it on its dial. Move them again and watch each."
            .into(),
    }
}

impl StandSetup {
    /// Open stand `id`, titled `title`: the thread opens its controller
    /// now.
    fn open(
        ctx: &egui::Context,
        id: StandId,
        title: String,
        (name, names): (String, PositionNames),
    ) -> StandSetup {
        let (mut sheet, asked, answered) = StandSetup::new(title);
        sheet.id = Some(id.clone());
        let (stop, ctx) = (Arc::clone(&sheet.stop), ctx.clone());
        std::thread::Builder::new()
            .name("stand set up".into())
            .spawn(move || run(id, (name, names), asked, answered, stop, ctx))
            .ok();
        sheet
    }

    /// A sheet opening, and the thread's ends of its two channels.
    fn new(title: String) -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
        let (asks, asked) = mpsc::channel();
        let (answered, answers) = mpsc::channel();
        let sheet = StandSetup {
            title,
            id: None,
            servos: None,
            step: Step::Motors(0),
            did: [None, None],
            asks,
            answers,
            stop: Arc::new(AtomicBool::new(false)),
            busy: Some(Busy::Opening),
            fault: None,
            show_refused: false,
            jog_step: JOG_STEPS_DEG[1],
            speed: Speed::Medium,
            held: None,
            drawing: None,
            drawing_size: Vec2::new(SETUP_W, DRAWING_MIN_H),
            angles: None,
            // The reference stand's limits until a stand's own are kept
            // (plan #3198, step 1).
            ends: Ends::from(StandLimits::REFERENCE),
            copies: Vec::new(),
            outside: None,
            missed: Vec::new(),
            differently: false,
            taught: Vec::new(),
            confirm: None,
            not_known: None,
            reach: [None; 2],
            held_at: None,
            wound: None,
            guarded: false,
            edge: None,
            held_drawing: None,
        };
        (sheet, asked, answered)
    }

    fn ask(&mut self, ask: Ask, busy: Busy) {
        self.fault = None;
        self.show_refused = false;
        match self.asks.send(ask) {
            Ok(()) => self.busy = Some(busy),
            Err(_) => self.fault = Some("The stand's controller closed.".into()),
        }
    }

    /// Show servo `n` of the two.
    fn show(&mut self, n: usize) {
        self.step = Step::Motors(n);
        if let Some(ids) = self.servos {
            self.ask(Ask::Show(ids[n]), Busy::Showing(ids[n]));
        }
    }

    /// Take in what the thread answered.
    fn poll(&mut self) {
        while let Ok(a) = self.answers.try_recv() {
            let was = self.busy.take();
            match a {
                Answer::Opened(Ok(ids)) => {
                    self.servos = Some(ids);
                    // An outside stand is jogged back before Motors moves.
                    match self.step {
                        Step::Outside => self.busy = None,
                        _ => self.show(0),
                    }
                }
                Answer::Kept { copies, limits } => {
                    self.copies = copies;
                    if let Some(l) = limits {
                        self.ends = Ends::from(l);
                    }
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
                Answer::Outside(Err(e)) | Answer::Copied(Err(e)) | Answer::Finished(Err(e)) => {
                    self.refusal(&e)
                }
                Answer::Copied(Ok(c)) => {
                    self.ends = Ends::from(c.limits);
                    self.did = [None, None];
                    self.step = Step::Match;
                }
                Answer::Finished(Ok(missed)) => {
                    self.missed = missed;
                    self.step = Step::Finished;
                }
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
                Answer::Winds(question, not_known) => {
                    self.confirm = question;
                    self.not_known = not_known;
                    self.busy = was;
                }
                Answer::Reached(Ok(reach)) => {
                    self.reach = reach;
                    self.busy = if was == Some(Busy::Reaching) {
                        None
                    } else {
                        was
                    };
                    self.fault = None;
                }
                Answer::Reached(Err(e)) => self.refusal(&e),
                Answer::Held {
                    angles,
                    wound,
                    guarded,
                    edge,
                } => {
                    self.held_at = angles;
                    self.wound = wound;
                    self.guarded = guarded;
                    self.edge = edge;
                    self.busy = was;
                }
                Answer::Opened(Err(e)) => {
                    self.fault = Some(format!("Couldn't open the stand: {e}."))
                }
                Answer::Done(Err(e)) => {
                    self.refusal(&e);
                    self.show_refused = matches!(was, Some(Busy::Showing(_)));
                }
                Answer::Done(Ok(())) => self.done(was),
            }
        }
    }

    /// Why the last ask was refused, shown under the step.
    fn refusal(&mut self, e: &str) {
        applog::info(&format!("stand set up: {e}"));
        self.fault = Some(format!("{}.", capital(e.trim_end_matches('.'))));
    }

    /// The thread finished `was`: on to what comes next.
    fn done(&mut self, was: Option<Busy>) {
        match was {
            Some(Busy::Keeping) if self.differently => {
                self.ask(Ask::BuiltDifferently, Busy::Starting)
            }
            Some(Busy::Keeping) => self.step = Step::Match,
            // Built differently, the reach is recorded before teaching.
            Some(Busy::Starting) => self.enter(Step::Reach),
            Some(Busy::Matching) => self.step = Step::Matched,
            Some(Busy::Jogging) if self.step == Step::Outside => {
                self.ask(Ask::Outside, Busy::Looking)
            }
            Some(Busy::Returning(role, seen)) => self.returned(role, seen),
            Some(Busy::Confirming) => self.confirm = None,
            Some(Busy::Entering(step)) => self.step = step,
            _ => {}
        }
    }

    /// Check's move `n` of [`CHECKS`].
    fn check(&mut self, n: usize) {
        self.step = Step::Check(n);
        // Check asks what the move did as seen from the front: the drawing
        // starts from its own view, whatever Match was turned to (Walter
        // 227 on #3223).
        if let Some(d) = &mut self.drawing {
            d.turn_home();
        }
        let role = CHECKS[n];
        self.ask(Ask::Check(role), Busy::Checking(role));
    }

    /// The user said what Check's move of `role` did: back to rest.
    fn seen(&mut self, role: Role, seen: Seen) {
        if self.busy.is_none() {
            self.ask(Ask::Seen(role, seen), Busy::Returning(role, seen));
        }
    }

    /// Back at rest after a Check move: Yes goes on, the other way repeats
    /// the move (its direction flipped), Something Else goes back to
    /// Motors.
    fn returned(&mut self, role: Role, seen: Seen) {
        let n = CHECKS.iter().position(|r| *r == role).unwrap_or(0);
        match seen {
            Seen::Yes if n + 1 < CHECKS.len() => self.check(n + 1),
            Seen::Yes => self.enter(Step::Reach),
            Seen::OtherWay => self.check(n),
            Seen::SomethingElse => {
                self.did = [None, None];
                self.show(0);
            }
        }
    }

    /// Come to `step`: on the Reach step the rotation's jog is guarded and
    /// goes out to its reach; off it, it stays inside (Norm 201).
    fn enter(&mut self, step: Step) {
        self.ask(Ask::ReachStep(step == Step::Reach), Busy::Entering(step));
    }

    /// What the user saw servo `n` do.
    fn answered(&mut self, n: usize, did: Did) {
        if self.refused() {
            return;
        }
        self.did[n] = Some(did);
        let Some(ids) = self.servos else { return };
        if n == 0 {
            self.show(1);
            return;
        }
        let answers = [0, 1].map(|k| (ids[k], self.did[k].unwrap_or(Did::Nothing)));
        match setup::roles(answers) {
            Ok(r) => self.ask(Ask::KeepRoles(r), Busy::Keeping),
            Err(f) => {
                self.did = [None, None];
                self.fault = Some(roles_fault_words(f));
                self.show_refused = true;
            }
        }
    }

    /// Start a jog of `role` the `sign` way, held by `by`.
    fn press(&mut self, role: Role, sign: f64, by: By) {
        if self.busy.is_some() || self.held.is_some() {
            return;
        }
        self.stop.store(false, Ordering::Relaxed);
        if self.guarded {
            guard_jogs(self);
        }
        let step_deg = sign * self.jog_step;
        let speed = self.speed;
        self.ask(
            Ask::Hold {
                role,
                step_deg,
                speed,
            },
            Busy::Jogging,
        );
        self.held = Some(Held { role, sign, by });
    }

    /// Let go of a held jog, or stop one (Space, Escape).
    fn let_go(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.held = None;
    }

    /// Motors' answers gave no roles (or a servo couldn't move): only
    /// Move Them Again goes on, from the first servo.
    fn refused(&self) -> bool {
        self.show_refused && self.did.iter().all(Option::is_none)
    }

    fn moving(&self) -> bool {
        self.busy == Some(Busy::Jogging)
    }
}

/// However the sheet goes (Settings closing too), a held jog stops.
impl Drop for StandSetup {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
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
/// toward you, which at 6D turns the dial to face your left and at 3D to
/// face up (Norm 166). Positions are named in `names`; each hint gives the
/// arrow key that jogs that way.
fn jogs(names: PositionNames) -> Jogs {
    let zero = setup::rest_name(names);
    let three = Position::H9.short_in(names);
    [
        (
            Role::Rotation,
            "Rotation",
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
            "Tilt",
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
    /// wiggle, and one Set Up at a time.
    pub(super) fn set_up_refused(&self, i: usize) -> Option<&'static str> {
        match &self.stands.setup {
            Some(_) => Some("Another stand is being set up"),
            None => self.wiggle_refused(i),
        }
    }

    /// Open Set Up for station `i`'s stand, unless refused.
    pub(super) fn set_up_stand(&mut self, ctx: &egui::Context, i: usize) {
        if self.set_up_refused(i).is_some() {
            return;
        }
        let Some(id) = self.stations[i].stand.clone() else {
            return;
        };
        // A stand a look has named goes by that name; one only kept,
        // named by no look yet, is just "Stand" (#3044 keeps names).
        let named = self.stand_name(&id).unwrap_or_else(|| "Stand".into());
        let title = format!("Set Up {named} · {}", self.station_title(i));
        applog::info(&format!("{title}: {}", id.detail()));
        let names = self.position_names;
        self.stands.setup = Some(StandSetup::open(ctx, id, title, (named, names)));
    }

    /// The name the last look gave stand `id`, if it found it.
    fn stand_name(&self, id: &StandId) -> Option<String> {
        (self.stands.found.iter())
            .flat_map(|f| f.stands.iter())
            .find(|s| s.id == *id)
            .map(|s| s.name.clone())
    }

    /// The stands Copy From Another Stand offers, by name where a look
    /// named them, else by their controller and bus IDs.
    fn copy_names(&self, copies: &[StandId]) -> Vec<(StandId, String)> {
        (copies.iter())
            .map(|c| (c.clone(), self.stand_name(c).unwrap_or_else(|| c.detail())))
            .collect()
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
    }

    /// The Set Up sheet, over Settings, while open.
    pub(super) fn stand_setup_dialog(&mut self, ctx: &egui::Context) {
        let names = self.position_names;
        let copies = match &self.stands.setup {
            Some(s) => self.copy_names(&s.copies),
            None => return,
        };
        let Some(s) = &mut self.stands.setup else {
            return;
        };
        s.poll();
        if s.busy.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let mut close = false;
        let drawn = drawing_shown(s);
        let width = match drawn {
            true => s.drawing_size.x,
            false => SETUP_W,
        };
        let modal = theme::sheet(egui::Id::new("set up a stand")).show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(&s.title).font(theme::semibold(16.0)));
            steps_line(ui, s.step, s.differently);
            ui.add_space(4.0);
            confirm_line(ui, s, names);
            match s.step {
                Step::Outside => outside_step(ui, s, names),
                Step::Motors(n) => motors(ui, s, n, &copies),
                Step::Match => match_step(ui, s, names),
                Step::Matched => matched(ui, s, names),
                Step::Check(n) => check_step(ui, s, n, names),
                Step::Reach => reach_step(ui, s, names),
                Step::Limits => limits_step(ui, s, names),
                Step::Teach => teach_step(ui, s, names),
                Step::Finished if s.differently => taught_finished_step(ui, s),
                Step::Finished => finished_step(ui, s, names),
            }
            if let Some(f) = &s.fault {
                let words = RichText::new(f)
                    .size(12.0)
                    .color(theme::pal(ui).text_secondary);
                ui.add(egui::Label::new(words).wrap());
            }
            ui.add_space(6.0);
            close = setup_buttons(ui, s);
        });
        // The drawing takes what the window has left once the sheet's
        // other rows are in.
        if drawn {
            let chrome = modal.response.rect.size() - s.drawing_size;
            s.drawing_size = drawing_fit(ctx.content_rect().size(), chrome);
        }
        // The press on Set Up… lifts Settings to the top on the frame the
        // sheet first shows, so the sheet is kept above it; but not above
        // its own Copy menu while that is open.
        if !egui::Popup::is_any_open(ctx) {
            ctx.move_to_top(modal.response.layer_id);
        }
        // Escape (or a click outside) stops a moving stand first.
        let s = self.stands.setup.as_mut().expect("shown above");
        if modal.should_close() {
            match s.moving() {
                true => s.let_go(),
                false => close = true,
            }
        }
        let finished = (s.step == Step::Finished).then(|| s.id.clone()).flatten();
        // Closed while teaching, the stand is kept as being taught, so not
        // set up, though it was before (Walter 189).
        let teaching = s.step == Step::Teach
            || s.busy == Some(Busy::Starting)
            || (s.differently
                && (s.step == Step::Reach || matches!(s.busy, Some(Busy::Entering(_)))));
        let left = (close && teaching).then(|| s.id.clone()).flatten();
        if close {
            s.let_go();
            self.stands.setup = None;
        }
        if let Some(id) = finished {
            self.stand_set_up(&id, true);
        }
        if let Some(id) = left {
            self.stand_set_up(&id, false);
        }
    }
}

/// Asked when the sheet opens, while the person hasn't answered (#3099,
/// Norm 192 section 3): the kept cable wind agrees with where the servos
/// read, but another turn is within reach, so the person compares the
/// stand with the held state drawn and read back, and says which it is;
/// or jogs it to 6 down (on a stand built differently, to where teaching
/// started) and says so. While the rotation's cable wind isn't known, its
/// jogs here are guarded (Norm 201): no one turns a servo by hand. In
/// order (Hugh 177 section 4): the held state drawn, its read-back, core's
/// question, the guarded jogs, then the answers.
fn confirm_line(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    if s.confirm.is_none() && s.not_known.is_none() {
        return;
    }
    // The held state, its read-back, then the question just above its
    // answers (Hugh 177 section 4).
    if confirm_drawn(s) {
        held_view(ui, s, names);
    }
    if let Some(words) = s.not_known.clone() {
        ui.add(egui::Label::new(words).wrap());
    }
    let idle = s.busy.is_none() && s.servos.is_some();
    let choices = s.confirm.clone().map_or(Vec::new(), |q| {
        ui.add(egui::Label::new(q.words).wrap());
        q.choices
    });
    if s.guarded && !jogs_shown(s.step) {
        let jogs = match s.differently {
            true => teach_jogs(),
            false => jogs(names),
        };
        jog_controls(ui, s, &jogs[..1]);
    }
    ui.horizontal_wrapped(|ui| {
        // Each answer a button (Walter 205): for the rotation, each turn
        // within its reach.
        for choice in choices {
            if ui
                .add_enabled(idle, theme::secondary(ui, &choice.label))
                .on_hover_text("Go on from this cable wind")
                .clicked()
            {
                s.ask(Ask::ConfirmWind(choice), Busy::Confirming);
            }
        }
        // Hugh 169: a stand built differently goes back to where teaching
        // started, not to 6D.
        let (unwound, place) = match s.differently {
            true => (
                "It's Where Teaching Started, Cable Unwound".to_string(),
                "where teaching started".to_string(),
            ),
            false => {
                let rest = setup::rest_name(names);
                (format!("It's at {rest}, Cable Unwound"), rest)
            }
        };
        if ui
            .add_enabled(idle, theme::secondary(ui, &unwound))
            .on_hover_text(format!(
                "You jogged it back to {place}, with the tilt cable wrapped round nothing"
            ))
            .clicked()
        {
            s.ask(Ask::ConfirmZero, Busy::Confirming);
        }
    });
    ui.add_space(4.0);
}

/// Whether the sheet shows a drawing now, so it is sized to the window:
/// Match's and Check's always; Reach's and the confirm's only while the
/// held state is known, since without it nothing is drawn (Vernon 322 on
/// #3223).
fn drawing_shown(s: &StandSetup) -> bool {
    match s.step {
        Step::Match | Step::Check(_) => true,
        Step::Reach => s.held_at.is_some(),
        _ => confirm_drawn(s),
    }
}

/// The held state is drawn over the question: while it waits for the
/// person's confirm, on a step with no drawing of its own.
fn confirm_drawn(s: &StandSetup) -> bool {
    s.confirm.is_some()
        && s.held_at.is_some()
        && !matches!(s.step, Step::Match | Step::Check(_) | Step::Reach)
}

/// Whether `step` shows the jog controls itself.
fn jogs_shown(step: Step) -> bool {
    matches!(
        step,
        Step::Outside | Step::Match | Step::Reach | Step::Limits | Step::Teach
    )
}

/// The steps across the top, the one shown in the text colour, those
/// done in the secondary, those to come faint. Between Match and Check,
/// and while an outside stand is jogged back, none is current. A stand
/// built `differently` has Motors and Teach.
fn steps_line(ui: &mut egui::Ui, step: Step, differently: bool) {
    let pal = theme::pal(ui);
    let steps: &[&str] = match differently {
        true => &TEACH_STEPS,
        false => &STEPS,
    };
    let (at, current) = match step {
        Step::Outside => (0, false),
        Step::Motors(_) => (0, true),
        Step::Match => (1, true),
        Step::Reach if differently => (1, true),
        Step::Teach => (2, true),
        Step::Matched => (2, false),
        Step::Check(_) => (2, true),
        Step::Reach => (3, true),
        Step::Limits => (4, true),
        Step::Finished => (steps.len(), false),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (k, name) in steps.iter().enumerate() {
            if k > 0 {
                ui.label(RichText::new("·").color(pal.text_tertiary));
            }
            let text = RichText::new(*name).size(12.5);
            let text = match k.cmp(&at) {
                std::cmp::Ordering::Less => text.color(pal.text_secondary),
                std::cmp::Ordering::Equal if current => {
                    text.font(theme::semibold(12.5)).color(pal.text)
                }
                _ => text.color(pal.text_tertiary),
            };
            ui.label(text);
        }
    });
}

/// Motors: servo `n` moving, or what did it do.
fn motors(ui: &mut egui::Ui, s: &mut StandSetup, n: usize, copies: &[(StandId, String)]) {
    let Some(ids) = s.servos else {
        let words = match s.busy {
            Some(Busy::Opening) => "Opening the stand's controller…",
            _ => "The stand's controller didn't open.",
        };
        ui.label(words);
        return;
    };
    let id = ids[n];
    match s.busy {
        Some(Busy::Showing(_)) => {
            ui.label(format!(
                "Servo on bus ID {id} is moving now, a few degrees each way."
            ));
        }
        Some(Busy::Keeping) => {
            ui.label("Keeping which servo does what…");
        }
        _ if s.refused() => {}
        _ => {
            ui.label(format!(
                "Servo on bus ID {id} moved a few degrees each way. What did it do?"
            ));
        }
    }
    let idle = s.busy.is_none();
    let answerable = idle && !s.refused();
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        for (did, words) in DIDS {
            if ui
                .add_enabled(answerable, egui::Button::new(words))
                .clicked()
            {
                pick = Some(did);
            }
        }
    });
    if let Some(did) = pick {
        s.answered(n, did);
    }
    let (again, hint) = match s.refused() {
        true => (
            "Move Them Again",
            "Move both servos again, one at a time, a few degrees each way",
        ),
        false => (
            "Move It Again",
            "Move the servo again, a few degrees each way",
        ),
    };
    if ui
        .add_enabled(idle, theme::secondary(ui, again))
        .on_hover_text(hint)
        .clicked()
    {
        s.show(if s.refused() { 0 } else { n });
    }
    differently_button(ui, s);
    if !s.differently {
        copy_menu(ui, s, copies);
    }
}

/// Copy From Another Stand…, when a stand is set up already: its roles
/// and directions now, its limits for Limits; Match and Check still run.
fn copy_menu(ui: &mut egui::Ui, s: &mut StandSetup, copies: &[(StandId, String)]) {
    if copies.is_empty() {
        return;
    }
    let idle = s.busy.is_none();
    let mut pick = None;
    ui.add_enabled_ui(idle, |ui| {
        ui.menu_button("Copy From Another Stand…", |ui| {
            for (id, name) in copies {
                if ui.button(name).clicked() {
                    pick = Some(id.clone());
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(COPY_HINT);
    });
    if let Some(from) = pick {
        s.ask(Ask::Copy(from), Busy::Copying);
    }
}

/// Match: the drawing, the jog controls and It Matches.
fn match_step(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    let rest_name = setup::rest_name(names);
    let pal = theme::pal(ui);
    let words = RichText::new(MATCH_WORDS)
        .size(12.5)
        .color(pal.text_secondary);
    ui.add(egui::Label::new(words).wrap());
    let rest = setup::rest_pose();
    let pose = Pose {
        rotation_deg: rest.rotation_deg,
        tilt_deg: rest.tilt_deg,
    };
    let drawing = s.drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
    drawing
        .show(ui, pose, s.drawing_size)
        .on_hover_text(format!(
            "The stand at {rest_name}. Drag to turn the view; double-click to turn it back."
        ));
    jog_controls(ui, s, &jogs(names));
    let idle = s.busy.is_none();
    if ui
        .add_enabled(idle, theme::primary(ui, "It Matches"))
        .on_hover_text(format!(
            "Keep where both servos are now as {rest_name}, angle 0 for both servos"
        ))
        .clicked()
    {
        s.ask(Ask::Match, Busy::Matching);
    }
}

/// The jog buttons named by `jogs`, step and speed, and the arrow keys of
/// those roles. While the rotation's jogs are guarded (Norm 201), only the
/// steps up to 1° and Slow are offered.
fn jog_controls(ui: &mut egui::Ui, s: &mut StandSetup, jogs: &[JogRow]) {
    let pal = theme::pal(ui);
    if s.guarded {
        guard_jogs(s);
    }
    jog_keys(ui, s, jogs);
    for (role, name, ways) in jogs {
        let role = *role;
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 20.0], egui::Label::new(*name));
            for (k, (words, hint)) in ways.iter().enumerate() {
                let sign = if k == 0 { -1.0 } else { 1.0 };
                jog_button(ui, s, role, sign, words, hint);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 20.0], egui::Label::new("Step"));
        let offered: &[f64] = match s.guarded {
            true => &GUARDED_STEPS_DEG,
            false => &JOG_STEPS_DEG,
        };
        let steps: Vec<(u32, String)> = (offered.iter())
            .map(|d| ((d * 10.0).round() as u32, format!("{d}°")))
            .collect();
        let mut tenths = (s.jog_step * 10.0).round() as u32;
        let choices: Vec<(u32, &str, &str)> = (steps.iter())
            .map(|(t, w)| (*t, w.as_str(), "How far one press turns the servo"))
            .collect();
        if theme::segmented(ui, &mut tenths, &choices) {
            s.jog_step = f64::from(tenths) / 10.0;
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 20.0], egui::Label::new("Speed"));
        let hint = "How fast a held button or arrow key keeps it moving";
        let all = [
            (Speed::Slow, "Slow", hint),
            (Speed::Medium, "Medium", hint),
            (Speed::Fast, "Fast", hint),
        ];
        // Toward a taut cable, Slow only (Norm 201).
        let offered = match s.guarded {
            true => &all[..1],
            false => &all[..],
        };
        theme::segmented(ui, &mut s.speed, offered);
    });
    let keys = RichText::new(KEYS_WORDS)
        .size(12.0)
        .color(pal.text_secondary);
    ui.label(keys);
}

/// Guarded jogs (Norm 201): a step larger than 1° becomes 1°, and the
/// speed Slow.
fn guard_jogs(s: &mut StandSetup) {
    if !GUARDED_STEPS_DEG.contains(&s.jog_step) {
        s.jog_step = GUARDED_STEPS_DEG[GUARDED_STEPS_DEG.len() - 1];
    }
    s.speed = Speed::Slow;
}

/// A jog button: pressed, the stand moves a step; held, it keeps moving
/// until let go.
fn jog_button(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    role: Role,
    sign: f64,
    words: &str,
    hint: &str,
) {
    // Marked while this role and way moves, whether a button or a key
    // holds it; let go here only when the button holds it.
    let marked = s.held.is_some_and(|h| h.role == role && h.sign == sign);
    let holding = s.held.is_some_and(|h| marked && h.by == By::Button);
    let free = s.busy.is_none() || marked;
    // Sensed as a drag too: a press held past egui's longest click
    // (0.8 s) is still down on the button (Walter 183).
    let button = egui::Button::new(words)
        // At least 32 × 20, so a one-glyph button is a fair target.
        .min_size(Vec2::new(32.0, 20.0))
        .selected(marked)
        .sense(egui::Sense::click_and_drag());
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

/// After It Matches: Check starts on a press, so nothing moves on its own.
fn matched(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    let zero = setup::rest_name(names);
    ui.label(matched_words(&zero));
    let idle = s.busy.is_none();
    if ui
        .add_enabled(idle, theme::primary(ui, "Check"))
        .on_hover_text(check_hint(&zero))
        .clicked()
    {
        s.check(0);
    }
}

/// Close, at the bottom right. True when pressed.
fn setup_buttons(ui: &mut egui::Ui, s: &StandSetup) -> bool {
    let words = match s.step {
        Step::Finished => "Done",
        _ => "Close",
    };
    let w = ui.available_width();
    let row = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(Vec2::new(w, 34.0), row, |ui| {
        let b = match s.step {
            Step::Finished => theme::primary(ui, words),
            _ => theme::secondary(ui, words),
        };
        let hint = match s.step {
            Step::Finished => DONE_HINT,
            _ => CLOSE_HINT,
        };
        ui.add(b).on_hover_text(hint).clicked()
    })
    .inner
}

#[cfg(test)]
#[path = "stand_setup_tests.rs"]
mod tests;
