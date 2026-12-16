//! Set Up, variant A (#3030, S7a and S7b): tell which servo does what
//! (Motors), jog the stand until it matches the drawn rest pose and keep
//! that as both servos' zeros (Match), confirm which way each servo turns
//! (Check), then keep the limits each servo's cables allow (Limits).
//! **Copy From Another Stand** takes the roles and directions of a stand
//! already set up, and its limits for the Limits step; Match and Check
//! still run, because each servo horn sits at its own angle.
//!
//! **Match** is the person's eye confirmation that the stand is at 6D
//! with the tilt cable unwound: where each servo reads is kept as its
//! zero, and each servo is then recentred where it stands, so its
//! encoder's seam lies half a turn from 6D (Norm 216 on #3198). Nothing
//! moves.
//!
//! **The seam is Set Up's bound** (Norm 216 on #3198). After Match, Check
//! and Limits jog freely along each servo's raw counts, whatever limits it
//! kept before, but a step whose way passes the encoder's seam is refused
//! and moves nothing. So no free jog winds on past a turn, and a reading
//! has one angle: its counts from the zero. **Check**, once a servo's
//! direction is seen, centres its seam for the reference limits
//! ([`StandLimits::REFERENCE`]): the rotation's goes to +191.25°, between
//! two poise stops, the tilt's stays at 180°.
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

pub use super::geometry::Role;

/// Set Up's jog steps, degrees (#3030, Jog: 0.1° · 1° · 5° · 15°). The
/// largest is the most a servo not set up may jog at once
/// ([`super::bench::MAX_UNSET_JOG_DEG`]).
pub const JOG_STEPS_DEG: [f64; 4] = [0.1, 1.0, 5.0, 15.0];

// A held jog's steps stay inside the largest step a servo not set up takes.
const _: () = assert!(JOG_STEPS_DEG[3] <= super::bench::MAX_UNSET_JOG_DEG);

/// How long a jog button is held before the stand keeps moving: a press
/// shorter than this makes one step.
pub const HOLD_DELAY: Duration = Duration::from_millis(400);

/// How often a held jog moves on: each tick it jogs the speed's degrees
/// per second times this.
pub const HOLD_TICK: Duration = Duration::from_millis(100);

/// The most a held jog carries into its next tick of what the servo
/// hasn't turned (#3222): a servo that turns nothing tick after tick is
/// never asked for more than its tick and this.
pub const HOLD_OWED_DEG: f64 = 1.0;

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
}

impl SetUp {
    /// Open the controller of stand `id`, wherever it is plugged in now.
    /// Refused when the stands' settings can't be read (they would be
    /// written over) or there is no settings folder.
    pub fn open(id: &StandId) -> Result<SetUp, String> {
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
        Ok(SetUp::on(bench, id.clone(), store))
    }

    fn on(mut bench: Bench, id: StandId, store: PathBuf) -> SetUp {
        bench.reload(&store);
        SetUp {
            bench,
            id,
            store,
            matched: false,
            teaching: false,
        }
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
        self.bench.sway(bus_id).map(|_| ())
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
        mut seen: impl FnMut(&mut SetUp),
    ) -> Result<(), String> {
        let moved = self.jog(role, step_deg)?;
        seen(self);
        let pressed = Instant::now();
        while pressed.elapsed() < HOLD_DELAY {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            std::thread::sleep(STOP_POLL);
        }
        let tick = speed.tick_deg().copysign(step_deg);
        let id = self.bus_id(role)?;
        // What the hold has asked for and the servo hasn't turned yet
        // (#3222): a real servo can stop a count or two short of a small
        // goal, so a tick of 2 counts may turn nothing. The next tick asks
        // for its own tick and that, the carry at most HOLD_OWED_DEG, so
        // every speed keeps its pace (Norm 222).
        let mut owed = 0.0_f64;
        let mut moving = moved;
        while moving && !stop.load(Ordering::Relaxed) {
            let started = Instant::now();
            let ask = tick.abs() + owed;
            let before = self.bench.raw(id)?;
            moving = self.jog(role, ask.copysign(step_deg))?;
            let turned = i32::from(self.bench.raw(id)?) - i32::from(before);
            owed = (ask - check::deg_of_counts(turned.abs())).clamp(0.0, HOLD_OWED_DEG);
            seen(self);
            if let Some(rest) = HOLD_TICK.checked_sub(started.elapsed()) {
                std::thread::sleep(rest);
            }
        }
        Ok(())
    }

    /// Match: the person sees the stand at the rest pose with the tilt
    /// cable unwound, so keep where each servo reads as its zero, then
    /// recentre each where it stands, so its seam lies half a turn from 6D
    /// and Check's moves never meet it (Norm 216 on #3198). Nothing moves.
    /// A servo whose direction isn't checked yet is kept as
    /// [`Direction::Forward`], the way its jogs were labelled. From here
    /// jogs are free inside the seam (see the module's header).
    pub fn matched(&mut self) -> Result<(), String> {
        let s = self.roles_kept()?;
        let rotation = self.bench.raw(s.rotation.bus_id)?;
        let tilt = self.bench.raw(s.tilt.bus_id)?;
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
        self.recentre_both(&s)?;
        self.matched = true;
        self.teaching = false;
        Ok(())
    }

    /// Recentre both servos of stand `s` where they stand: each seam goes
    /// half a turn from here, and each kept zero moves with it. A recentre
    /// whose answer went missing forgets the zero (Felix 38), so the stand
    /// is matched again.
    fn recentre_both(&mut self, s: &StandSettings) -> Result<(), String> {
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
