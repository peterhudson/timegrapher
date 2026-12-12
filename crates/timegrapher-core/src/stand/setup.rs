//! Set Up, variant A (#3030, S7a and S7b): tell which servo does what
//! (Motors), jog the stand until it matches the drawn rest pose and keep
//! that as both servos' zeros (Match), confirm which way each servo turns
//! (Check), then keep the limits each servo's cables allow (Limits).
//! **Copy From Another Stand** takes the roles and directions of a stand
//! already set up, and its limits for the Limits step; Match and Check
//! still run, because each servo horn sits at its own angle.
//!
//! **Following** (#3099, [`super::wind`]). While Set Up is open the
//! controller follows both servos, torque on or off, through every full
//! turn: the sheet calls [`SetUp::tick`] each
//! [`super::controller::ARRIVAL_POLL`] while it waits for the person, so a
//! hand turn is followed too. Every angle Set Up shows or keeps, and the
//! cable wind kept in the store, comes from that, never from where a move
//! ended (Norm 192): from 6D, a hand turn to 370° reads 370°, not 10°.
//!
//! **Match** is the person's eye confirmation that the stand is at 6D with
//! the tilt cable unwound: it sets both cable winds to 0. Where the cable
//! wind is followed and lies nearer a whole turn than 0, Match is refused
//! and the person unwinds the stand first.
//!
//! **After Match**, Check, Reach and Limits jog freely: whatever limits a
//! servo kept before, along its raw counts. A step whose way passes the
//! encoder's seam recentres that servo first; the store's zero moves with
//! it, so no angle moves. A free jog of the rotation stops
//! [`super::wind::REACH_MARGIN_DEG`] inside the reach recorded each way, or
//! before any is recorded, at Check's move and one jog step
//! ([`SetUp::free_reach`]). **Reach** is recorded on the Reach step by
//! powered jogs (Norm 201): the person jogs the rotation slowly each way,
//! its steps guarded ([`SetUp::guarded`]), until the tilt cable is just
//! taut.
//! **Finish** keeps the limits, which must lie inside the reach, puts each
//! servo's seam in the middle of its gap, and brings the stand back to
//! rest.
//!
//! Every move goes through the stand's [`Bench`], so it starts from where
//! the servo is, ends with its torque off, keeps inside the limits of a
//! servo already set up and never passes the encoder's seam. A jog step
//! is signed the way the user sees it: + turns the watch clockwise as you
//! look at the dial (rotation), or the tilt's + way (toward dial up at 3D,
//! the dial turned to face your left at 6D). A servo whose direction Set
//! Up hasn't checked yet is taken as [`Direction::Forward`]; Check (S7b)
//! flips it if the stand went the other way.
//!
//! The store is written when Motors is answered (the roles, or a copy's
//! roles and directions), when the stand matches (the zeros), when Check
//! flips a direction, when a free step recentres a servo, and at Finish
//! (the limits, and the zeros the seam's centring moves).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::bench::{load_store, Bench};
use super::geometry::{ways, Direction, REST};
use super::port;
use super::store::{ServoSettings, StandId, StandSettings, StandStore};
use super::wind::{nearest_turn, turns_off, whole_counts, wind_words, NotKnownWhy, WIND_AGREE_DEG};
use crate::position_names::PositionNames;

pub use super::geometry::Role;

/// Set Up's jog steps, degrees (#3030, Jog: 0.1° · 1° · 5° · 15°). The
/// largest is the most a servo not set up may jog at once
/// ([`super::bench::MAX_UNSET_JOG_DEG`]).
pub const JOG_STEPS_DEG: [f64; 4] = [0.1, 1.0, 5.0, 15.0];

// A guarded step is at least a Slow tick and no more than the 1° jog
// step (Norm 201 on #3099).
const _: () =
    assert!(super::controller::GUARDED_STEP_MAX_DEG >= SLOW_DEG_PER_S * HOLD_TICK.as_secs_f64());
const _: () = assert!(super::controller::GUARDED_STEP_MAX_DEG <= JOG_STEPS_DEG[1]);

/// The jog steps offered where the rotation's jogs are guarded (Norm 201
/// on #3099): those of [`JOG_STEPS_DEG`] no larger than a guarded step.
pub const GUARDED_STEPS_DEG: [f64; 2] = [JOG_STEPS_DEG[0], JOG_STEPS_DEG[1]];
const _: () = assert!(GUARDED_STEPS_DEG[1] <= super::controller::GUARDED_STEP_MAX_DEG);

// A held jog's steps stay inside the largest step a servo not set up takes.
const _: () = assert!(JOG_STEPS_DEG[3] <= super::bench::MAX_UNSET_JOG_DEG);

/// How often the sheet calls [`SetUp::tick`] while it waits for the
/// person, so a hand turn is followed (#3099).
pub const FOLLOW_EVERY: Duration = super::controller::ARRIVAL_POLL;

/// How long a jog button is held before the stand keeps moving: a press
/// shorter than this makes one step.
pub const HOLD_DELAY: Duration = Duration::from_millis(400);

/// How often a held jog moves on: each tick it jogs the speed's degrees
/// per second times this.
pub const HOLD_TICK: Duration = Duration::from_millis(100);

/// How often a held jog looks whether it was let go while it waits.
const STOP_POLL: Duration = Duration::from_millis(10);

/// The jog speeds while a button is held (#3030, Jog: Slow · Medium ·
/// Fast), degrees per second. Each tick of a held jog is a move that
/// waits to arrive and switches the torque off, so on a real stand these
/// are the most it goes; a tick takes longer when the servo does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    Slow,
    Medium,
    Fast,
}

/// Slow, about the smallest step a tick can make visibly.
const SLOW_DEG_PER_S: f64 = 2.0;
const MEDIUM_DEG_PER_S: f64 = 10.0;
/// Fast: under the largest jog step a tick, so a servo not set up keeps
/// to its one-step limit.
const FAST_DEG_PER_S: f64 = 40.0;

// A tick at Fast stays inside the largest step a servo not set up takes.
const _: () = assert!(FAST_DEG_PER_S * HOLD_TICK.as_secs_f64() <= JOG_STEPS_DEG[3]);

impl Speed {
    pub const ALL: [Speed; 3] = [Speed::Slow, Speed::Medium, Speed::Fast];

    /// The most it turns a servo in a second, degrees.
    pub fn deg_per_s(self) -> f64 {
        match self {
            Speed::Slow => SLOW_DEG_PER_S,
            Speed::Medium => MEDIUM_DEG_PER_S,
            Speed::Fast => FAST_DEG_PER_S,
        }
    }

    /// The degrees one tick of a held jog turns.
    pub fn tick_deg(self) -> f64 {
        self.deg_per_s() * HOLD_TICK.as_secs_f64()
    }
}

/// What the user saw a servo do on the Motors step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Did {
    /// "Tilted the Watch": the tilt servo.
    Tilted,
    /// "Turned It on Its Dial": the rotation servo.
    Turned,
    /// "Nothing Moved".
    Nothing,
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

/// Why the Motors answers give no roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolesFault {
    /// The servo on this bus ID didn't move: it isn't connected or powered.
    NothingMoved(u8),
    /// Both servos did the same.
    Same,
}

/// The roles the Motors answers give: one servo tilted the watch and the
/// other turned it on its dial (#3030, Set Up step 1).
pub fn roles(answers: [(u8, Did); 2]) -> Result<Roles, RolesFault> {
    if let Some((id, _)) = answers.iter().find(|(_, d)| *d == Did::Nothing) {
        return Err(RolesFault::NothingMoved(*id));
    }
    match answers {
        [(r, Did::Turned), (t, Did::Tilted)] | [(t, Did::Tilted), (r, Did::Turned)] => Ok(Roles {
            rotation: r,
            tilt: t,
        }),
        _ => Err(RolesFault::Same),
    }
}

/// The pose the Match drawing shows: the rest pose, 6D, as core's
/// positions give it ([`ways`] of [`REST`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub tilt_deg: f64,
    pub rotation_deg: f64,
}

/// The rest pose Match asks the stand to match.
pub fn rest_pose() -> Pose {
    let a = ways(REST)[0];
    Pose {
        tilt_deg: a.tilt_deg,
        rotation_deg: a.rotation_deg,
    }
}

/// Why the jogs wait for the person's confirm when a servo stopped being
/// followed; `rest` is 6 down as the user names positions.
fn not_followed(rest: &str) -> String {
    format!(
        "the stand wasn't followed for a moment, so its cable wind isn't known: jog the rotation \
         back to {rest} the way it came, with the tilt cable wrapped round nothing, then say so"
    )
}

/// What Set Up asks of a kept cable wind as it opens (#3099).
#[derive(Clone, Debug, PartialEq)]
pub struct WindQuestion {
    /// The question, one sentence.
    pub words: String,
    /// The answers, a button each.
    pub choices: Vec<WindChoice>,
}

/// One answer to a [`WindQuestion`].
#[derive(Clone, Debug, PartialEq)]
pub struct WindChoice {
    /// The button's words.
    pub label: String,
    /// The rotation's cable wind it confirms, counts from the zero.
    rotation: Option<i32>,
}

/// A rotation's cable wind of `deg` as a button, its full turns named:
/// "160° Anticlockwise", "370° Clockwise (1 full turn and 10°)".
fn choice_label(deg: f64) -> String {
    let shown = deg.round();
    let way = if shown < 0.0 {
        "Anticlockwise"
    } else {
        "Clockwise"
    };
    let size = shown.abs();
    format!("{size}° {way}{}", super::wind::turns_words(size))
}

/// One stand's Set Up: its controller open, its two servos, and the store
/// it writes. Dropped, its controller switches the torque off on every
/// servo it drove.
pub struct SetUp {
    bench: Bench,
    id: StandId,
    store: PathBuf,
    /// Matched (or teaching started) in this sheet: the jogs are free,
    /// and the angles are the cable winds followed from there.
    matched: bool,
    /// Matched in this sheet until following lapsed: the person's
    /// confirm of where the stand is takes it up again, so the jogs are
    /// free as they were (Walter 211 on #3145).
    lapsed: bool,
    /// My Stand Is Built Differently pressed: positions are taught.
    teaching: bool,
    /// The rotation's reach recorded in this sheet so far, anticlockwise
    /// then clockwise, until both ways are kept.
    reaching: [Option<f64>; 2],
    /// On the Reach step: the rotation jogs slowly out to
    /// [`REACH_JOG_MAX_DEG`] on a side not recorded yet ([`SetUp::reach_step`]).
    reach_step: bool,
    /// How the user names positions, for 6D in Set Up's words (Hour Down
    /// until [`SetUp::open`] is told).
    names: PositionNames,
}

impl SetUp {
    /// Open the controller of stand `id`, wherever it is plugged in now,
    /// its words naming positions in `names`, the user's Position Names.
    /// Refused when the stands' settings can't be read (they would be
    /// written over) or there is no settings folder.
    pub fn open(id: &StandId, names: PositionNames) -> Result<SetUp, String> {
        let infos = port::list().map_err(|e| e.to_string())?;
        let info = (infos.iter())
            .find(|i| i.key == id.controller)
            .ok_or_else(|| format!("{} isn't connected", id.detail()))?;
        let (p, _, unreadable) = load_store();
        if let Some(e) = unreadable {
            return Err(format!("the stands' settings can't be read: {e}"));
        }
        let store = p.ok_or("there is no settings folder")?;
        let bench = Bench::open(Some(&info.port))?;
        let mut s = SetUp::on(bench, id.clone(), store);
        s.names = names;
        Ok(s)
    }

    fn on(mut bench: Bench, id: StandId, store: PathBuf) -> SetUp {
        bench.reload(&store);
        bench.follow_stands();
        let mut s = SetUp {
            bench,
            id,
            store,
            matched: false,
            lapsed: false,
            teaching: false,
            reaching: [None; 2],
            reach_step: false,
            names: PositionNames::HourDown,
        };
        s.follow_both();
        s
    }

    /// Follow both servos from here (the roles aside: both bus IDs).
    fn follow_both(&mut self) {
        let ids = self.id.bus_ids;
        self.bench.ctl_follow(&ids);
    }

    /// While the sheet waits for the person: read both servos, so a hand
    /// turn is followed, and keep any cable wind that moved. The sheet
    /// calls it each [`super::controller::ARRIVAL_POLL`]. While a stand
    /// built differently is taught, its limits widen to hold where it
    /// stands ([`SetUp::widen_here`]).
    pub fn tick(&mut self) -> Result<(), String> {
        self.bench.tick()?;
        if self.teaching && self.matched {
            self.widen_here()?;
        }
        Ok(())
    }

    /// The cable winds followed, counts from each zero, rotation then
    /// tilt: refused before Match, and when either is no longer followed
    /// (then Set Up goes back to Match).
    fn followed_counts(&mut self) -> Result<[i32; 2], String> {
        if !self.matched {
            return Err("match the stand to the drawing first (Match)".into());
        }
        let s = self.roles_kept()?;
        let ids = [s.rotation.bus_id, s.tilt.bus_id];
        for id in ids {
            if self.bench.wind(id).is_none() {
                let _ = self.bench.raw(id);
            }
        }
        match (self.bench.wind(ids[0]), self.bench.wind(ids[1])) {
            (Some(r), Some(t)) => Ok([r, t]),
            _ => {
                self.lapsed = self.matched;
                self.matched = false;
                Err(not_followed(&self.rest()))
            }
        }
    }

    /// The two servos' bus IDs, lower first: Motors moves them in turn.
    pub fn servos(&self) -> [u8; 2] {
        self.id.bus_ids
    }

    /// The stand's settings as kept, if Set Up has kept any.
    fn kept(&self) -> Option<StandSettings> {
        let s = StandStore::load_from(&self.store).ok()?;
        s.get(&self.id).cloned()
    }

    /// The roles kept from an earlier Motors step, if any.
    #[cfg(test)]
    fn kept_roles(&self) -> Option<Roles> {
        self.kept().map(|s| Roles {
            rotation: s.rotation.bus_id,
            tilt: s.tilt.bus_id,
        })
    }

    /// Motors: turn the servo on `bus_id` a few degrees each way in turn
    /// and back, so the user can say what it did.
    pub fn show(&mut self, bus_id: u8) -> Result<(), String> {
        if !self.id.bus_ids.contains(&bus_id) {
            return Err(format!("bus ID {bus_id} isn't one of this stand's servos"));
        }
        let rotation = self.roles_kept().ok().map(|k| k.rotation.bus_id);
        if rotation == Some(bus_id) && self.rotation_not_known() {
            return self.guarded_sway(bus_id);
        }
        self.bench.sway(bus_id).map(|_| ())
    }

    /// Motors' sway of the rotation while its cable wind isn't known
    /// (Walter 211 on #3145, Norm 201 case 5): no planned move, but
    /// guarded steps of [`GUARDED_STEP_MAX_DEG`] out to
    /// [`super::bench::WIGGLE_DEG`] each way and back, each stopped at a
    /// stall. A way that can't start (the seam) is left out, as the sway
    /// leaves it out; refused only if neither way moved.
    fn guarded_sway(&mut self, id: u8) -> Result<(), String> {
        use super::controller::GUARDED_STEP_MAX_DEG as STEP;
        let steps = (super::bench::WIGGLE_DEG / STEP).round() as usize;
        let mut refused = None;
        let mut swayed = false;
        for way in [STEP, -STEP] {
            let mut out = 0;
            for _ in 0..steps {
                match self.bench.guarded_jog(id, way) {
                    Ok(m) if m.any_moved() => out += 1,
                    Ok(_) => break,
                    Err(e) if out == 0 && self.bench.stalled(id).is_none() => {
                        refused = Some(e);
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            for _ in 0..out {
                self.bench.guarded_jog(id, -way)?;
            }
            swayed |= out > 0;
        }
        match (swayed, refused) {
            (false, Some(e)) => Err(e),
            _ => Ok(()),
        }
    }

    /// Keep `roles`. Each servo keeps what Set Up learnt of it before
    /// under its bus ID; positions taught by hand swap their counts with
    /// the roles, so each stays with its servo.
    pub fn keep_roles(&mut self, roles: Roles) -> Result<(), String> {
        let id = self.id.clone();
        let mut ids = [roles.rotation, roles.tilt];
        ids.sort_unstable();
        if ids != id.bus_ids {
            return Err("those aren't this stand's servos".into());
        }
        self.bench.write_store(&self.store, |s| {
            let old = s.get(&id).cloned();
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
                // How far the tilt cable lets the stand turn is the stand's,
                // whichever servo turns it.
                new.reach_deg = o.reach_deg;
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
            s.set(new);
            Ok(())
        })?;
        // The stand matches again before Check and Limits, or is taught
        // again.
        self.matched = false;
        self.lapsed = false;
        self.teaching = false;
        Ok(())
    }

    /// Change this stand's kept settings by `change`, under the store's
    /// lock, and drive the stand by them from here.
    fn keep(&mut self, change: impl FnOnce(&mut StandSettings) + Send) -> Result<(), String> {
        let id = self.id.clone();
        self.bench.write_store(&self.store, |st| {
            let kept = (st.stands.iter_mut())
                .find(|k| k.id() == id)
                .ok_or("the stand's settings went away")?;
            change(kept);
            Ok(())
        })?;
        Ok(())
    }

    /// The kept settings, refused before Motors has kept the roles.
    fn roles_kept(&self) -> Result<StandSettings, String> {
        self.kept()
            .ok_or_else(|| "tell which servo does what first (Motors)".into())
    }

    /// Jog the servo that plays `role` by `step_deg` the way the user sees
    /// it (see the module's header). Whether it moved: a servo at a limit
    /// doesn't.
    pub fn jog(&mut self, role: Role, step_deg: f64) -> Result<bool, String> {
        let guarded = self.guarded(role);
        if guarded {
            super::bench::guarded_size(step_deg)?;
        }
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
        // its counts, which its direction (as checked, or as taken until
        // Check) turns into the user's way.
        let step = match servo.axis(role) {
            Some(axis) => {
                let raw = self.bench.raw(servo.bus_id)?;
                let names = check::jog_names(s.taught_way());
                check::jog_from_gap(&axis, raw, step_deg, names)?;
                step_deg
            }
            None => {
                let d = servo.direction.unwrap_or(Direction::Forward);
                step_deg * f64::from(d.sign())
            }
        };
        let moved = match guarded {
            true => self.bench.guarded_jog(servo.bus_id, step)?,
            false => self.bench.jog(servo.bus_id, step)?,
        };
        Ok(moved.any_moved())
    }

    /// Whether a jog of the servo playing `role` is guarded (Norm 201 on
    /// #3099): the rotation on the Reach step, or while its kept cable
    /// wind isn't known. It steps at most
    /// [`super::controller::GUARDED_STEP_MAX_DEG`], held
    /// at [`Speed::Slow`] only, and stops at a stall.
    pub fn guarded(&self, role: Role) -> bool {
        role == Role::Rotation && (self.reach_step || self.rotation_not_known())
    }

    /// The rotation's cable wind is neither known nor waiting for the
    /// person's confirm: its zero kept but the wind lost, or no zero kept
    /// yet (before the first Match), when nothing of the wind is known
    /// either (Norm 202, #3147).
    fn rotation_not_known(&self) -> bool {
        self.roles_kept()
            .is_ok_and(|s| s.rotation.zero.is_none() || self.wind_lost(&s.rotation))
    }

    /// `servo` has a zero kept, but its cable wind is neither known nor
    /// waiting for the person's confirm: the one rule the guarded jogs and
    /// the not-known words both go by (Vernon 290 on #3145).
    fn wind_lost(&self, servo: &ServoSettings) -> bool {
        let id = servo.bus_id;
        servo.zero.is_some() && self.bench.wind(id).is_none() && self.bench.to_confirm(id).is_none()
    }

    /// A jog button pressed: one step of `step_deg`, then while it is held
    /// past [`HOLD_DELAY`], on at `speed` a tick at a time until `stop` is
    /// set, the servo stops at a limit, or a move is refused (then why).
    pub fn hold(
        &mut self,
        role: Role,
        step_deg: f64,
        speed: Speed,
        stop: &AtomicBool,
    ) -> Result<(), String> {
        self.hold_seen(role, step_deg, speed, stop, |_| {})
    }

    /// [`SetUp::hold`], calling `seen` after each step and each wait, so
    /// the sheet's picture of the held stand moves with it (Walter 211 on
    /// #3145).
    pub fn hold_seen(
        &mut self,
        role: Role,
        step_deg: f64,
        speed: Speed,
        stop: &AtomicBool,
        mut seen: impl FnMut(&SetUp),
    ) -> Result<(), String> {
        // Toward a taut cable only at Slow (Norm 201).
        if self.guarded(role) && speed != Speed::Slow {
            return Err("here a held jog goes at Slow only".into());
        }
        let moved = self.jog(role, step_deg)?;
        seen(self);
        let pressed = Instant::now();
        while pressed.elapsed() < HOLD_DELAY {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            std::thread::sleep(STOP_POLL);
            self.bench.tick()?;
        }
        let tick = speed.tick_deg().copysign(step_deg);
        let mut moving = moved;
        while moving && !stop.load(Ordering::Relaxed) {
            let started = Instant::now();
            moving = self.jog(role, tick)?;
            seen(self);
            if let Some(rest) = HOLD_TICK.checked_sub(started.elapsed()) {
                self.bench.wait(rest);
            }
        }
        Ok(())
    }

    /// Match: the person sees the stand at the rest pose with the tilt
    /// cable unwound, so keep where each servo reads as its zero and both
    /// cable winds as 0. Refused where a servo's cable wind is followed and
    /// lies nearer a whole turn than 0 (Norm 192). A servo whose direction
    /// isn't checked yet is kept as [`Direction::Forward`], the way its
    /// jogs were labelled. From here jogs are free (see the module's
    /// header).
    pub fn matched(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        let rotation = self.bench.raw(s.rotation.bus_id)?;
        let tilt = self.bench.raw(s.tilt.bus_id)?;
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            // A cable wind waiting for the person's confirm is the best
            // knowledge there is: Match takes it like a followed one, so a
            // wound turn isn't forgotten while the question is open
            // (Vernon 276).
            // In words that don't say to unwind it: it may have been
            // unwound by hand already (Hugh 169).
            let id = servo.bus_id;
            let (counts, waits) = match self.bench.wind(id) {
                Some(c) => (Some(c), false),
                None => (self.bench.to_confirm(id), true),
            };
            let Some(deg) = counts.and_then(|c| servo.angle_of(c)) else {
                continue;
            };
            if turns_off(deg) != 0 {
                return Err(if waits {
                    check::waiting_words(role, deg)
                } else {
                    check::wound_words(role, deg, &self.rest())
                });
            }
        }
        self.keep(|kept| {
            for (servo, raw) in [(&mut kept.rotation, rotation), (&mut kept.tilt, tilt)] {
                servo.zero = Some(raw);
                servo.direction.get_or_insert(Direction::Forward);
            }
            // Matched to the drawing, it is the reference design: positions
            // taught for a stand built differently no longer hold.
            kept.taught.clear();
            kept.teaching = false;
        })?;
        self.bench.set_wind_at(s.rotation.bus_id, 0, rotation)?;
        self.bench.set_wind_at(s.tilt.bus_id, 0, tilt)?;
        self.matched = true;
        self.lapsed = false;
        self.teaching = false;
        Ok(())
    }
}

impl SetUp {
    /// What the person is asked of the kept cable winds when the sheet
    /// opens (Norm 192, section 3, case 3): each agrees with its reading,
    /// but another turn is within reach. For the rotation only the tilt
    /// cable shows the turns, so they pick how it is wound from every turn
    /// within reach (Walter 205); a tilt alone, they say whether it looks
    /// like that. In one sentence (Hugh 169). None with nothing to ask.
    pub fn wind_question(&self) -> Option<WindQuestion> {
        let s = self.roles_kept().ok()?;
        let rest = self.angles_from_stand(&s);
        let (rid, tid) = (s.rotation.bus_id, s.tilt.bus_id);
        let tilt = (self.bench.to_confirm(tid))
            .and_then(|c| s.tilt.angle_of(c))
            .map(|d| format!("the tilt at {}", check::tilt_words(d)));
        let rotation = (self.bench.to_confirm(rid)).and_then(|c| s.rotation.angle_of(c));
        let Some(deg) = rotation else {
            return Some(WindQuestion {
                words: format!("Set Up last saw {}. Does the stand look like that?", tilt?),
                choices: vec![WindChoice {
                    label: "It Looks Like That".into(),
                    rotation: None,
                }],
            });
        };
        let and_tilt = tilt.map_or(String::new(), |t| format!(", and {t}"));
        let choices = (self.bench.wind_choices(rid).into_iter())
            .filter_map(|c| {
                let d = s.rotation.angle_of(c)?;
                Some(WindChoice {
                    label: choice_label(d),
                    rotation: Some(c),
                })
            })
            .collect();
        Some(WindQuestion {
            words: format!(
                "Set Up last saw the rotation at {}{and_tilt}. Only the tilt cable shows the full \
                 turns: how is it wound?",
                wind_words(deg, &rest)
            ),
            choices,
        })
    }

    /// Each cable wind that isn't known as the sheet opens, and what to
    /// do (Walter 205): None when each is known or waits for a confirm.
    pub fn wind_not_known(&self) -> Option<String> {
        let s = self.roles_kept().ok()?;
        let rest = self.angles_from_stand(&s);
        let mut lines = Vec::new();
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            if !self.wind_lost(servo) {
                continue;
            }
            let why = servo.kept_wind().err().unwrap_or(NotKnownWhy::LostRead);
            lines.push(match role {
                Role::Rotation => format!(
                    "The tilt cable's wind isn't known ({}). Jog the rotation back to {rest} the \
                     way it came, with the tilt cable wrapped round nothing, then say so.",
                    why.words()
                ),
                Role::Tilt => format!(
                    "The tilt's turns aren't known ({}). Tilt it back the way it came until the \
                     dial faces the front, then say so.",
                    why.words()
                ),
            });
        }
        (!lines.is_empty()).then(|| lines.join(" "))
    }

    /// Where the rotation's angles are from on stand `s`: 6D, or where
    /// teaching started on a stand built differently.
    fn angles_from_stand(&self, s: &StandSettings) -> String {
        match s.taught_way() {
            true => "where teaching started".to_string(),
            false => self.rest(),
        }
    }

    /// 6D as the user names positions.
    fn rest(&self) -> String {
        check::rest_name(self.names)
    }

    /// Where the rotation's angles are from: 6D, or where teaching started.
    fn angles_from(&self) -> String {
        match self.teaching {
            true => "where teaching started".to_string(),
            false => self.rest(),
        }
    }

    /// The person picked `choice` of [`SetUp::wind_question`]: each cable
    /// wind asked about is known from here.
    pub fn confirm_wind_as(&mut self, choice: &WindChoice) -> Result<(), String> {
        let s = self.roles_kept()?;
        if let Some(c) = choice.rotation {
            self.bench.confirm_wind_as(s.rotation.bus_id, c)?;
        }
        self.confirm_wind()
    }

    /// The person confirmed the stand looks as [`SetUp::wind_question`]
    /// first says: each cable wind is known from here.
    pub fn confirm_wind(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        for id in [s.rotation.bus_id, s.tilt.bus_id] {
            if self.bench.to_confirm(id).is_some() {
                self.bench.confirm_wind(id)?;
            }
        }
        self.take_up_match(&s);
        Ok(())
    }

    /// After a confirm: a stand matched in this sheet before following
    /// lapsed is matched again once both cable winds are known.
    fn take_up_match(&mut self, s: &StandSettings) {
        let known = [s.rotation.bus_id, s.tilt.bus_id]
            .iter()
            .all(|&id| self.bench.wind(id).is_some());
        if self.lapsed && known {
            self.matched = true;
            self.lapsed = false;
        }
    }

    /// The person jogged the stand to 6 down (or, on a stand built
    /// differently, to where teaching started), with the tilt cable
    /// wrapped round nothing, and confirms it: each cable wind is 0. Each
    /// reading must lie within [`WIND_AGREE_DEG`] of its zero, give or take
    /// whole turns; if not, the kept zero is stale, and the stand is
    /// matched again instead (Norm 192, section 3).
    pub fn confirm_zero(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        let turn = i32::from(super::geometry::COUNTS_PER_TURN);
        let mut ids = Vec::new();
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            let zero = servo
                .zero
                .ok_or("match the stand to the drawing first (Match)")?;
            let raw = self.bench.raw(servo.bus_id)?;
            let from_zero = (i32::from(raw) - i32::from(zero)).rem_euclid(turn);
            if nearest_turn(from_zero, 0).abs() > whole_counts(WIND_AGREE_DEG) {
                return Err(format!(
                    "the {} doesn't read as it did there: match the stand again (Match)",
                    check::role_words(role).to_lowercase()
                ));
            }
            // No whole turn, but where it reads: up to 5° off its zero
            // is a stand the model draws there, not at 0° (Norm 204).
            ids.push((servo.bus_id, raw, nearest_turn(from_zero, 0)));
        }
        for (id, raw, off) in ids {
            self.bench.set_wind_at(id, off, raw)?;
        }
        self.take_up_match(&s);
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

#[cfg(test)]
#[path = "setup/follow_tests.rs"]
mod follow_tests;

#[cfg(test)]
#[path = "setup/reach_tests.rs"]
mod reach_tests;
