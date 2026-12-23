//! Set Up in three pictures (#3219, Hugh 189's spec): **Which Motor**
//! turns each servo out and back in turn and the person taps the picture
//! that moved the same way, which gives its role and its direction;
//! **Match** jogs the stand until it matches the drawn rest pose and keeps
//! that as both servos' zeros; **Try It** turns the stand to 4:30 down,
//! tilts it and brings it back, and Yes keeps the reference limits
//! (Finish). A stand on the same bus IDs as one already set up copies
//! that stand's roles and directions (its twin); Match and Try It still
//! run, because each servo horn sits at its own angle.
//!
//! **Match** is the person's eye confirmation that the stand is at 6 Down
//! with its lead unwound: where each servo reads is kept as its zero, and
//! each servo's seam is then centred for the reference limits, so it lies
//! in their gap (Norm 216 on #3198), and each is brought back to where
//! it was matched.
//!
//! **The seam is Set Up's bound** (Norm 216 on #3198). After Match, jogs
//! go freely along each servo's raw counts, whatever limits it kept
//! before, but a step whose way passes the encoder's seam is refused and
//! moves nothing. So no free jog winds on past a turn, and a reading has
//! one angle: its counts from the zero. **Finish** keeps the limits,
//! which must lie inside the reach, puts each servo's seam in the middle
//! of its gap, and brings the stand back to rest.
//!
//! Every move goes through the stand's [`Bench`], so it starts from where
//! the servo is, ends with its torque off, keeps inside the limits of a
//! servo already set up and never passes the encoder's seam. A jog step
//! is signed the way the user sees it: + turns the watch clockwise as you
//! look at the dial (rotation), or the tilt's + way (toward dial up at 3 Down,
//! the dial turned to face your left at 6 Down). A servo whose direction Set
//! Up hasn't been given yet is taken as [`Direction::Forward`].
//!
//! The store is written when Which Motor is answered (the roles and
//! directions, or a copy's), when the stand matches (the zeros, and the
//! seams' centring), when a free step recentres a servo, and at Finish
//! (the limits, and the zeros the seam's centring moves).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::bench::{load_store, Bench, Target};
use super::geometry::{ways, Direction, REST};
use super::port;
use super::store::{ServoSettings, StandId, StandSettings, StandStore};

pub use super::geometry::Role;

/// The steps a tap of a jog button or an arrow key can turn a servo,
/// degrees, for the person to pick from, CNC style (#3308).
pub const JOG_STEPS_DEG: [f64; 3] = [0.1, 1.0, 10.0];

/// The step a tap turns until the person picks another, degrees (Hugh
/// 189 on #3219: "A tap nudges 1°").
pub const TAP_DEG: f64 = JOG_STEPS_DEG[1];

/// How fast a held jog handle or arrow key keeps the stand moving,
/// degrees per second (Hugh 189 on #3219: one speed, no Speed row; Norm
/// 227 kept it). Each tick of a held jog is a move that waits to arrive
/// and switches the torque off, so on a real stand this is the most it
/// goes; a tick takes longer when the servo does.
pub const HOLD_DEG_PER_S: f64 = 10.0;

/// How long after a Which Motor move the servo moves again, while the
/// person hasn't picked a picture (Hugh 189 on #3219: "every few
/// seconds").
pub const SHOW_AGAIN: Duration = Duration::from_secs(3);

/// How long a jog button is held before the stand keeps moving: a press
/// shorter than this makes one step.
pub const HOLD_DELAY: Duration = Duration::from_millis(400);

/// How often a held jog moves on: each tick it jogs [`HOLD_DEG_PER_S`]
/// per second times this.
pub const HOLD_TICK: Duration = Duration::from_millis(100);

/// The most a held jog carries into its next tick of what the servo
/// hasn't turned (#3222): a servo that turns nothing tick after tick is
/// never asked for more than its tick and this.
pub const HOLD_OWED_DEG: f64 = 1.0;

/// Half of one encoder count, degrees: the most below zero a tap's or a
/// held tick's carry goes, so the overshoot rounding to the count makes is
/// paid back, and no ask turns negative (Norm 253 on #3319).
pub const HALF_COUNT_DEG: f64 =
    super::geometry::DEG_PER_TURN / super::geometry::COUNTS_PER_TURN as f64 / 2.0;

/// How often a held jog looks whether it was let go while it waits.
const STOP_POLL: Duration = Duration::from_millis(10);

/// The degrees one tick of a held jog turns.
pub const HOLD_TICK_DEG: f64 = HOLD_DEG_PER_S * HOLD_TICK.as_secs_f64();

// Every tap step and a held tick, each with the most it carries, stay
// inside the most a servo not set up may jog at once; the steps go
// smallest first.
const _: () = assert!(JOG_STEPS_DEG[0] < JOG_STEPS_DEG[1] && JOG_STEPS_DEG[1] < JOG_STEPS_DEG[2]);
const _: () = assert!(JOG_STEPS_DEG[2] + HOLD_OWED_DEG <= super::bench::MAX_UNSET_JOG_DEG);
// The smallest step, after the most a carry goes below zero, still asks
// for a whole count: no tap or tick asks for none.
const _: () = assert!(super::geometry::counts_of(JOG_STEPS_DEG[0]) - 0.5 >= 0.5);
const _: () = assert!(HOLD_TICK_DEG <= super::bench::MAX_UNSET_JOG_DEG);

/// What a Which Motor picture shows the servo that just moved do, as
/// seen from the front (#3219): the person taps the one that looks like
/// the real stand, which gives the servo's role and its direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saw {
    Clockwise,
    Anticlockwise,
    ClampToward,
    ClampAway,
}

/// How far a Which Motor picture swings out from 6 Down, degrees: more than
/// the real move's 5° (`WIGGLE_DEG`), so a small picture shows which way
/// it goes.
pub const PICTURE_SWING_DEG: f64 = 20.0;

impl Saw {
    /// The pictures in the order Which Motor shows them.
    pub const ALL: [Saw; 4] = [
        Saw::Clockwise,
        Saw::Anticlockwise,
        Saw::ClampToward,
        Saw::ClampAway,
    ];

    /// The role of a servo that did this.
    pub fn role(self) -> Role {
        match self {
            Saw::Clockwise | Saw::Anticlockwise => Role::Rotation,
            Saw::ClampToward | Saw::ClampAway => Role::Tilt,
        }
    }

    /// The jogs' sign of this way: + is clockwise, or the clamp toward
    /// you (see the module's header).
    fn sign(self) -> i32 {
        match self {
            Saw::Clockwise | Saw::ClampToward => 1,
            Saw::Anticlockwise | Saw::ClampAway => -1,
        }
    }

    /// The picture's caption (Hugh 189 on #3219).
    pub fn words(self) -> &'static str {
        match self {
            Saw::Clockwise => "Turned clockwise",
            Saw::Anticlockwise => "Turned anticlockwise",
            Saw::ClampToward => "Clamp came toward you",
            Saw::ClampAway => "Clamp went away from you",
        }
    }

    /// The pose the picture swings out to from 6 Down, and back.
    pub fn pose(self) -> Pose {
        rest_pose().swung(self.role(), f64::from(self.sign()) * PICTURE_SWING_DEG)
    }
}

/// One Which Motor answer: the servo that moved, the way its raw counts
/// went ([`SetUp::show`]), and the picture the person tapped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Answer {
    pub bus_id: u8,
    pub way: i32,
    pub saw: Saw,
}

impl Answer {
    /// The direction the answer gives the servo: rising counts went the
    /// way the picture shows, or the other.
    fn direction(self) -> Direction {
        match self.way.signum() == self.saw.sign() {
            true => Direction::Forward,
            false => Direction::Reversed,
        }
    }
}

/// Which bus ID plays which role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Roles {
    pub rotation: u8,
    pub tilt: u8,
}

impl Roles {
    /// The bus ID of the servo that plays `role`.
    pub fn of(self, role: Role) -> u8 {
        match role {
            Role::Rotation => self.rotation,
            Role::Tilt => self.tilt,
        }
    }
}

/// The two roles, in the order Set Up names them: the rotation, then the
/// tilt.
pub const ROLES: [Role; 2] = [Role::Rotation, Role::Tilt];

/// The pose the Match drawing shows: the rest pose, 6 Down, as core's
/// positions give it ([`ways`] of [`REST`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub tilt_deg: f64,
    pub rotation_deg: f64,
}

impl Pose {
    /// This pose with `role`'s servo `deg` further its + way: a Which
    /// Motor picture's swing, and Try It's turn and tilt.
    pub(crate) fn swung(self, role: Role, deg: f64) -> Pose {
        match role {
            Role::Rotation => Pose {
                rotation_deg: self.rotation_deg + deg,
                ..self
            },
            Role::Tilt => Pose {
                tilt_deg: self.tilt_deg + deg,
                ..self
            },
        }
    }
}

/// Where Finish leaves the stand: the rest pose, 6 Down.
pub const FINISHED_AT: crate::session::Position = REST;

/// The rest pose Match asks the stand to match.
pub fn rest_pose() -> Pose {
    let a = ways(REST)[0];
    Pose {
        tilt_deg: a.tilt_deg,
        rotation_deg: a.rotation_deg,
    }
}

/// One stand's Set Up: its controller open, its two servos, and the store
/// it writes. Dropped, its controller switches the torque off on every
/// servo it drove.
pub struct SetUp {
    bench: Bench,
    id: StandId,
    store: PathBuf,
    /// Matched (or teaching started) in this sheet: the jogs are free,
    /// inside the seam.
    matched: bool,
    /// My Stand Is Built Differently pressed: positions are taught.
    teaching: bool,
    /// The servo Which Motor last turned and the count its wiggles aim
    /// back at ([`Bench::nudge`], #3256).
    shown_home: Option<(u8, u16)>,
    /// What the last tap asked for and the servo hasn't turned yet: the
    /// next tap carries it only the same way and size, on the same servo,
    /// still where that tap left it as the controller takes it
    /// ([`super::controller::untouched`]); Which Motor's and Match's keeps
    /// clear it (Norm 253 on #3308 and #3319, Vernon 373 on #3319).
    tap_owed: Option<TapOwed>,
    /// This Set Up kept something: Which Motor's roles or directions,
    /// Match's zeros, a taught position or limits ([`SetUp::changed`]).
    changed: bool,
    /// [`SetUp::turn_to_drawing`] turned the stand to 6 Down by its kept
    /// zeros, and nothing has moved it since: Match then keeps those
    /// zeros rather than the turn's arrival error (Norm 258 on #3386).
    /// Any jog, tap, Which Motor move or keep, Try It move or recentre
    /// clears it.
    at_drawing: bool,
    /// The E-STOP ([`SetUp::stop_on`]).
    e_stop: Arc<AtomicBool>,
}

/// The last tap: its role, its signed step, its servo's bus ID and the
/// count that servo read after it, and what it didn't turn, degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TapOwed {
    role: Role,
    step_deg: f64,
    at: (u8, u16),
    deg: f64,
}

impl SetUp {
    /// Open the controller of stand `id`, wherever it is plugged in now.
    /// Refused when the stands' settings can't be read (they would be
    /// written over) or there is no settings folder. Every move it makes
    /// stops at `e_stop` ([`SetUp::stop_on`]).
    pub fn open(id: &StandId, e_stop: Arc<AtomicBool>) -> Result<SetUp, String> {
        let infos = port::list().map_err(|e| e.to_string())?;
        let info = (infos.iter())
            .find(|i| i.has(&id.controller))
            .ok_or_else(|| format!("{} isn't connected", id.detail()))?;
        let (p, _, unreadable) = load_store();
        if let Some(e) = unreadable {
            return Err(format!("the stands' settings can't be read: {e}"));
        }
        let store = p.ok_or("there is no settings folder")?;
        let mut bench = Bench::open(Some(&info.port))?;
        (bench.controller().let_go(&id.bus_ids)).map_err(|e| e.to_string())?;
        let mut s = SetUp::on(bench, id.clone(), store);
        s.stop_on(e_stop);
        Ok(s)
    }

    fn on(mut bench: Bench, id: StandId, store: PathBuf) -> SetUp {
        bench.reload(&store);
        SetUp {
            bench,
            id,
            store,
            matched: false,
            teaching: false,
            shown_home: None,
            tap_owed: None,
            changed: false,
            at_drawing: false,
            e_stop: Arc::default(),
        }
    }

    /// From now on every move Set Up makes stops where the servo is, its
    /// torque off, once `e_stop` is set, and none starts while it is.
    fn stop_on(&mut self, e_stop: Arc<AtomicBool>) {
        self.bench.controller().stop_on(Some(Arc::clone(&e_stop)));
        self.e_stop = e_stop;
    }

    /// Whether the E-STOP is on.
    fn stopped(&self) -> bool {
        self.e_stop.load(Ordering::Relaxed)
    }

    /// Whether this Set Up changed the stand's set-up: Which Motor's
    /// roles or directions (or a twin's), Match's zeros, a taught position
    /// or limits kept differ from what was kept before, by plain equality
    /// under the store's lock; Match's zero is compared as the raw count
    /// it keeps, before the seam is centred. One that only looked or
    /// jogged, or kept the same again, changed nothing; nor does a
    /// recentre, which moves a servo's seam and not where any position
    /// is. A test held part way through Set Up measures its position
    /// again where this is true (Norm 258 on #3351).
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// Whether this Set Up sent a servo any move: Which Motor's, a jog,
    /// Match's or Try It's. One that sent none left the watch where it was
    /// (Hugh 211 on #3625).
    pub fn moved(&mut self) -> bool {
        self.bench.controller().moved()
    }

    /// Both servos' counts from their zeros now, rotation then tilt, each
    /// from one reading ([`ServoSettings::counts_from_zero`]): refused before
    /// Match.
    fn counts_now(&mut self) -> Result<[i32; 2], String> {
        Ok([
            self.read_from_zero(Role::Rotation)?,
            self.read_from_zero(Role::Tilt)?,
        ])
    }

    /// The two servos' bus IDs, lower first: Which Motor moves them in
    /// turn.
    pub fn servos(&self) -> [u8; 2] {
        self.id.bus_ids
    }

    /// The stand's settings as kept, if Set Up has kept any.
    fn kept(&self) -> Option<StandSettings> {
        let s = StandStore::load_from(&self.store).ok()?;
        s.get(&self.id).cloned()
    }

    /// The roles kept from an earlier Which Motor, if any.
    #[cfg(test)]
    fn kept_roles(&self) -> Option<Roles> {
        self.kept().map(|s| Roles {
            rotation: s.rotation.bus_id,
            tilt: s.tilt.bus_id,
        })
    }

    /// Which Motor: turn the servo on `bus_id` a few degrees out and back
    /// one way ([`Bench::nudge`]), so the person can say what it did;
    /// each time it shows the same servo, back to where it first started.
    /// Gives the way its raw counts went, for the [`Answer`].
    pub fn show(&mut self, bus_id: u8) -> Result<i32, String> {
        if !self.id.bus_ids.contains(&bus_id) {
            return Err(format!("bus ID {bus_id} isn't one of this stand's servos"));
        }
        self.at_drawing = false;
        let home = (self.shown_home).filter(|h| h.0 == bus_id).map(|h| h.1);
        let (moved, way) = self.bench.nudge(bus_id, home)?;
        self.shown_home = moved.wiggle_start.map(|h| (bus_id, h));
        Ok(way)
    }

    /// Keep Which Motor's two answers: each servo's role and direction.
    /// Refused when both answers name the same role.
    pub fn keep_motors(&mut self, answers: [Answer; 2]) -> Result<(), String> {
        self.tap_owed = None;
        let [a, b] = answers;
        let (r, t) = match (a.saw.role(), b.saw.role()) {
            (Role::Rotation, Role::Tilt) => (a, b),
            (Role::Tilt, Role::Rotation) => (b, a),
            _ => return Err("one servo turns the watch on its dial and the other tilts it".into()),
        };
        self.keep_roles(Roles {
            rotation: r.bus_id,
            tilt: t.bus_id,
        })?;
        self.keep(|kept| {
            kept.rotation.set_direction(Some(r.direction()));
            kept.tilt.set_direction(Some(t.direction()));
        })
    }

    /// Keep `roles`. Each servo keeps what Set Up learnt of it before
    /// under its bus ID; positions taught by hand swap their counts with
    /// the roles, so each stays with its servo.
    pub fn keep_roles(&mut self, roles: Roles) -> Result<(), String> {
        // The roles are given again: no tap's carry goes on (Norm 253).
        self.tap_owed = None;
        self.at_drawing = false;
        let id = self.id.clone();
        let mut ids = [roles.rotation, roles.tilt];
        ids.sort_unstable();
        if ids != id.bus_ids {
            return Err("those aren't this stand's servos".into());
        }
        let changed = self.bench.write_store(&self.store, |s| {
            let old = s.get(&id).cloned();
            let before = old.clone();
            let servo = |bus_id: u8| {
                (old.iter())
                    .flat_map(|o| [&o.rotation, &o.tilt])
                    .find(|sv| sv.bus_id == bus_id)
                    .cloned()
                    .unwrap_or_else(|| ServoSettings::new(bus_id))
            };
            let mut new = StandSettings::new(id.controller.clone(), roles.rotation, roles.tilt);
            new.rotation = servo(roles.rotation);
            new.tilt = servo(roles.tilt);
            if let Some(o) = old {
                let swapped = o.rotation.bus_id != roles.rotation;
                new.taught = o.taught;
                new.teaching = o.teaching;
                if swapped {
                    for t in &mut new.taught {
                        if let Some(c) = &mut t.counts {
                            c.swap(0, 1);
                        }
                    }
                    // A direction and limits are in the role's frame, so
                    // they don't carry to the other role; the zero and the
                    // taught counts are where the servo is, and do
                    // (Vernon 241 on #3047).
                    for servo in [&mut new.rotation, &mut new.tilt] {
                        servo.direction = None;
                        servo.limits_deg = None;
                    }
                }
            }
            let changed = before.as_ref() != Some(&new);
            s.set(new);
            Ok(changed)
        })?;
        self.changed |= changed;
        // The stand matches again before Try It, or is taught
        // again.
        self.matched = false;
        self.teaching = false;
        Ok(())
    }

    /// Change this stand's kept settings by `change`, under the store's
    /// lock, and drive the stand by them from here.
    fn keep(&mut self, change: impl FnOnce(&mut StandSettings) + Send) -> Result<(), String> {
        let id = self.id.clone();
        let changed = self.bench.write_store(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            let before = kept.clone();
            change(kept);
            Ok(*kept != before)
        })?;
        self.changed |= changed;
        Ok(())
    }

    /// The kept settings, refused before Which Motor has kept the roles.
    fn roles_kept(&self) -> Result<StandSettings, String> {
        self.kept()
            .ok_or_else(|| "tell which motor does what first (Which Motor)".into())
    }

    /// Jog the servo that plays `role` by `step_deg` the way the user sees
    /// it (see the module's header). Whether it moved: a servo at a limit
    /// doesn't.
    pub fn jog(&mut self, role: Role, step_deg: f64) -> Result<bool, String> {
        self.at_drawing = false;
        if self.matched {
            if self.teaching {
                self.widen(role, step_deg)?;
            }
            return self.free_jog(role, step_deg);
        }
        let s = self.roles_kept()?;
        let servo = match role {
            Role::Rotation => &s.rotation,
            Role::Tilt => &s.tilt,
        };
        // A servo set up jogs in the stand's frame; one not set up along
        // its counts, which its direction (as Which Motor gave it, or
        // Forward until then) turns into the user's way.
        let step = match servo.axis(role) {
            Some(axis) => {
                let raw = self.bench.raw(servo.bus_id)?;
                let names = check::jog_names(s.taught_way());
                check::jog_from_gap(&axis, raw, step_deg, names)?;
                step_deg
            }
            None => {
                let d = servo.direction.unwrap_or(Direction::Forward);
                let step = step_deg * f64::from(d.sign());
                let present = self.bench.raw(servo.bus_id)?;
                let counts = super::geometry::counts_of(step).round() as i32;
                if super::geometry::raw_move(present, counts).crosses_seam {
                    return Err(check::seam_stop_words(role, step_deg, s.taught_way()));
                }
                step
            }
        };
        Ok(self.bench.jog(servo.bus_id, step)?.any_moved())
    }

    /// A jog button pressed: one step of `step_deg`, then while it is held
    /// past [`HOLD_DELAY`], on [`HOLD_TICK_DEG`] a tick at a time until `stop` is
    /// set, the servo stops at a limit, or a move is refused (then why).
    pub fn hold(&mut self, role: Role, step_deg: f64, stop: &AtomicBool) -> Result<(), String> {
        self.hold_seen(role, step_deg, stop, |_| {})
    }

    /// [`SetUp::hold`], calling `seen` after each step and each wait, so
    /// the sheet's picture of the held stand moves with it (Walter 211 on
    /// #3145).
    pub fn hold_seen(
        &mut self,
        role: Role,
        step_deg: f64,
        stop: &AtomicBool,
        mut seen: impl FnMut(&mut SetUp),
    ) -> Result<(), String> {
        // A tap carries what the last tap the same way and size didn't
        // turn, at most HOLD_OWED_DEG, as a held tick does (Norm 253 on
        // #3319).
        // Only on the same servo, still where that tap left it give or
        // take a settle: any other move starts the carry again.
        let last = self.tap_owed.take();
        let id = self.bus_id(role)?;
        let here = (id, self.bench.raw(id)?);
        let owed = match last {
            Some(t)
                if t.role == role
                    && t.step_deg == step_deg
                    && t.at.0 == here.0
                    && super::controller::untouched(here.1, t.at.1) =>
            {
                t.deg
            }
            _ => 0.0,
        };
        let (moved, deg) = self.jog_owed(role, step_deg, owed, HOLD_OWED_DEG)?;
        self.tap_owed = Some(TapOwed {
            role,
            step_deg,
            at: (id, self.bench.raw(id)?),
            deg,
        });
        seen(self);
        let pressed = Instant::now();
        while pressed.elapsed() < HOLD_DELAY {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            std::thread::sleep(STOP_POLL);
        }
        // What the hold has asked for and the servo hasn't turned yet
        // (#3222): a real servo can stop a count or two short of a small
        // goal, so a tick of 2 counts may turn nothing. The next tick asks
        // for its own tick and that, the carry at most HOLD_OWED_DEG, so
        // the hold keeps its pace (Norm 222).
        let mut owed = 0.0_f64;
        let mut moving = moved;
        let tick = HOLD_TICK_DEG.copysign(step_deg);
        while moving && !stop.load(Ordering::Relaxed) {
            // A hold is no tap: the next tap carries nothing.
            self.tap_owed = None;
            let started = Instant::now();
            (moving, owed) = self.jog_owed(role, tick, owed, HOLD_OWED_DEG)?;
            seen(self);
            if let Some(rest) = HOLD_TICK.checked_sub(started.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        Ok(())
    }

    /// Jog `role` by `step_deg` and `owed` more the same way: whether it
    /// moved, and what of that the servo hasn't turned, at most `cap`, and
    /// below zero by at most [`HALF_COUNT_DEG`] when rounding to the count
    /// overshot (Norm 222 on #3221, Norm 253 on #3308 and #3319). A tap and a held tick both
    /// jog through this.
    fn jog_owed(
        &mut self,
        role: Role,
        step_deg: f64,
        owed: f64,
        cap: f64,
    ) -> Result<(bool, f64), String> {
        let id = self.bus_id(role)?;
        let ask = step_deg.abs() + owed;
        let before = self.bench.raw(id)?;
        let moved = self.jog(role, ask.copysign(step_deg))?;
        let turned = i32::from(self.bench.raw(id)?) - i32::from(before);
        Ok((
            moved,
            (ask - check::deg_of_counts(turned.abs())).clamp(-HALF_COUNT_DEG, cap),
        ))
    }

    /// Match: the person sees the stand at the rest pose with its lead
    /// unwound, so keep where each servo reads as its zero, then centre
    /// each servo's seam for the reference limits
    /// ([`StandLimits::REFERENCE`], Norm 216 on #3198): the rotation's at
    /// +191.25°, between two poise stops, the tilt's at 180°, and bring
    /// each back to where it was matched. A servo whose direction Which Motor hasn't given is kept as
    /// [`Direction::Forward`], the way its jogs were labelled. From here
    /// jogs are free inside the seam (see the module's header).
    pub fn matched(&mut self) -> Result<(), String> {
        // Match moves both servos to new zeros: no tap's carry goes on
        // (Norm 253 on #3319).
        self.tap_owed = None;
        // The person looked at the stand and its lead (#3659).
        self.bench.controller().forget_known(&self.id.bus_ids);
        let s = self.roles_kept()?;
        let rotation = self.bench.raw(s.rotation.bus_id)?;
        let tilt = self.bench.raw(s.tilt.bus_id)?;
        // Turned to the drawing by its kept zeros and not moved since: the
        // person says it matches, so those zeros stay, not where the turn
        // happened to arrive (Norm 258 on #3386).
        let keep_zeros = std::mem::take(&mut self.at_drawing);
        self.keep(|kept| {
            for (servo, raw) in [(&mut kept.rotation, rotation), (&mut kept.tilt, tilt)] {
                if !keep_zeros {
                    servo.zero = Some(raw);
                }
                servo.direction.get_or_insert(Direction::Forward);
            }
            // Matched to the drawing, it is the reference design: positions
            // taught for a stand built differently no longer hold.
            kept.taught.clear();
            kept.teaching = false;
        })?;
        self.matched = true;
        self.teaching = false;
        for role in ROLES {
            let id = self.bus_id(role)?;
            let centred = (self.bench).centre_within(id, StandLimits::REFERENCE.of(role));
            // Centring may leave the servo off where it was matched: back
            // to 6 Down, its zero.
            if let Err(e) = centred.and_then(|()| self.back(role)) {
                // A zero forgotten on the way leaves nothing to count
                // from: Set Up goes back to Match.
                self.matched = false;
                // Stopped, the zeros still hold: Match pressed again, with
                // nothing moved since, brings the stand back to them. Not
                // when an answer went missing too, which forgets a zero.
                let zeros = |k: StandSettings| k.rotation.zero.and(k.tilt.zero).is_some();
                self.at_drawing = self.stopped() && self.kept().is_some_and(zeros);
                return Err(e);
            }
        }
        Ok(())
    }

    /// Before Match (Hugh 211 on #3357): a stand whose position the app
    /// knows turns to 6 Down, the pose Match draws, by the move a test's
    /// turn and the Current Position card make ([`Bench::move_to`]), so
    /// Match keeps zeros that are the drawing's pose and not wherever a
    /// take left the stand. Known: matched to the reference design,
    /// confirmed since the app last lost track of it
    /// ([`super::turn::Turner::confirmed`]), and nothing kept in this Set
    /// Up since. Set `stop` and it stops part way, torque off. Whether it
    /// turned: a stand whose position isn't known isn't turned, and is
    /// matched by eye as before. A turn that fails loses the app's track
    /// of the stand, so it asks again before its next turn. Turned, Match
    /// pressed before anything moves it keeps the kept zeros.
    pub fn turn_to_drawing(&mut self, stop: Arc<AtomicBool>) -> Result<bool, String> {
        let kept = self.kept().filter(|k| k.stand().is_some());
        let known = !self.changed && super::turn::confirmed(&self.id);
        let Some(kept) = kept.filter(|_| known) else {
            return Ok(false);
        };
        self.tap_owed = None;
        let rest = REST.code();
        self.bench.controller().stop_on(Some(stop));
        let turned = (self.bench).move_to(Target::Position(rest), Some(kept.rotation.bus_id));
        let e_stop = Some(Arc::clone(&self.e_stop));
        self.bench.controller().stop_on(e_stop);
        if turned.is_err() {
            super::turn::forget(&self.id);
        }
        turned?;
        self.at_drawing = true;
        Ok(true)
    }

    /// Recentre both servos of stand `s` where they stand: each seam goes
    /// half a turn from here, and each kept zero moves with it. A recentre
    /// whose answer went missing forgets the zero (Felix 38), so the stand
    /// is matched again.
    fn recentre_both(&mut self, s: &StandSettings) -> Result<(), String> {
        self.at_drawing = false;
        for id in [s.rotation.bus_id, s.tilt.bus_id] {
            self.bench.recentre(id)?;
        }
        Ok(())
    }
}

mod check;
pub use check::*;
mod teach;
pub use teach::*;

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
