//! Following the cable wind (#3099, math ruling Norm 192): how far each
//! servo has turned from its zero, through every full turn, which a
//! single reading can't tell (the encoder reads one turn, 0 to 4095). For
//! the rotation servo that is how far the tilt cable is wound round it
//! (docs/reference/stand-vocabulary.md, section 5a): state that is kept,
//! never guessed.
//!
//! **Following.** The controller reads every servo it follows each
//! [`ARRIVAL_POLL`], torque on or off, and a [`Follower`] unwraps the
//! counts: the step from the last good read is taken to the nearest turn,
//! in integer counts, and kept only if it is no more than the fastest the
//! output turns ([`TURN_MAX_DEG_PER_S`]) could go since that read, plus
//! the read-back tolerance. A read that implies more is dropped as a bad
//! reply and never becomes a turn. A servo without a good read for longer
//! than [`FOLLOW_GAP_MAX`] is no longer followed: its counts start again
//! from nothing known ([`Follower::epoch`] moves on), and only the re-check
//! ([`recheck`]) or the person's eye ties them to the zero again.
//!
//! **Driven.** While a servo drives to a goal with its torque on, position
//! mode takes it along its counts from where it was to the goal without
//! passing the encoder's seam (a move that would is refused before it
//! starts), and no hand can turn it. A read on that way is taken as it
//! lies ([`Follower::driven`]); any other read goes through the rule
//! above.
//!
//! **The re-check** ([`recheck`]) ties a reading to the cable wind kept
//! in the store when a process opens the port, or after following was
//! lost: the count equal to the reading give or take whole turns that
//! lies nearest the kept one (or inside the move that was under way). It
//! is known with nothing to ask only when every other turn lies beyond
//! the recorded reach; otherwise the person confirms what they see.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::controller::ARRIVAL_POLL;
use super::geometry::{counts_of, COUNTS_PER_TURN};
use super::port::REPLY_TIMEOUT;
use super::turn::READBACK_DEG;

/// The fastest the output of a servo is taken to turn, by hand or driven,
/// degrees per second (Norm 192 on #3099). Back-driving through the
/// gearbox can't go much past the servo's unloaded speed (about 270°/s on
/// the STS3215's spec sheet), so this leaves a margin of about 2.8×.
pub(crate) const TURN_MAX_DEG_PER_S: f64 = 750.0;

/// The longest time without a good read that still counts as followed
/// (Norm 192): one lost reply ([`REPLY_TIMEOUT`]) and a retry fit inside
/// it.
pub(crate) const FOLLOW_GAP_MAX: Duration = Duration::from_millis(160);

/// What a lapse in following is, in the user's words, for every message
/// that says one happened (Hugh 185 on #3176: one fact, one place).
pub(crate) const NOT_FOLLOWED: &str = "the stand wasn't followed for a moment";

// The farthest a servo can turn unseen stays 60° under the half turn
// where the nearest turn becomes ambiguous.
const _: () = assert!(TURN_MAX_DEG_PER_S * FOLLOW_GAP_MAX.as_millis() as f64 / 1000.0 <= 120.0);
// One lost reply and the next read fit inside the gap.
const _: () =
    assert!(REPLY_TIMEOUT.as_millis() + ARRIVAL_POLL.as_millis() < FOLLOW_GAP_MAX.as_millis());

/// How far the followed cable wind may move from the value last written
/// before it is written again, degrees (Norm 192).
pub(crate) const WIND_WRITE_DEG: f64 = 15.0;

/// How far a reading may lie from the kept cable wind and still agree,
/// past [`WIND_WRITE_DEG`], degrees (Norm 192): sag and backlash with the
/// torque off. Provisional: set from the sag log of the next bench session
/// (Norm 186, #3080) and never tuned after.
pub(crate) const WIND_AGREE_DEG: f64 = 5.0;
/// The longest wall-clock gap over which a cable wind known as the last
/// process let the port go is carried to the next open with nothing asked
/// (Norm 204 on #3143): a chain of CLI commands, or an app test after one,
/// counts as one session. Set by ruling, never tuned.
pub(crate) const CARRY_GAP_MAX: Duration = Duration::from_secs(300);

/// How far inside the recorded reach each rotation limit, and each free
/// jog, must stay, degrees (Norm 192).
pub(crate) const REACH_MARGIN_DEG: f64 = 10.0;

/// How far past the recorded reach a turn must lie to count as out of
/// reach on the re-check, degrees (Norm 192).
pub(crate) const REACH_SLOP_DEG: f64 = 10.0;

/// Counts in one turn, as a signed count.
const TURN: i32 = COUNTS_PER_TURN as i32;

/// Counts a whole number of `deg`, rounded.
pub(crate) fn whole_counts(deg: f64) -> i32 {
    counts_of(deg).round() as i32
}

/// Degrees in `counts` counts.
pub(crate) fn deg_in(counts: i64) -> f64 {
    counts as f64 * 360.0 / f64::from(COUNTS_PER_TURN)
}

/// The step from raw count `last` to raw count `raw`, taken to the nearest
/// turn, in integer counts: −2048 to 2047.
pub(crate) fn nearest_step(raw: u16, last: u16) -> i32 {
    (i32::from(raw) - i32::from(last) + TURN / 2).rem_euclid(TURN) - TURN / 2
}

/// The most counts a read `dt` after the last good one may lie from it:
/// [`TURN_MAX_DEG_PER_S`] for that long, and the read-back tolerance.
pub(crate) fn most_counts(dt: Duration) -> f64 {
    counts_of(TURN_MAX_DEG_PER_S * dt.as_secs_f64() + READBACK_DEG)
}

/// What one read did to a [`Follower`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Read {
    /// Kept: the counts moved by this much.
    Followed(i32),
    /// Dropped as a bad reply: it implied a turn faster than any.
    Dropped,
    /// It came after a gap longer than [`FOLLOW_GAP_MAX`]: following
    /// starts again from this read, a new epoch, nothing known.
    Restarted,
}

/// When a read was taken: by the steady clock, and by the wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// Steady time since the controller opened.
    pub(crate) mono: Duration,
    /// Wall-clock time since the Unix epoch.
    pub(crate) wall: Duration,
}

/// A steady time with the wall clock moving with it (tests).
impl From<Duration> for Stamp {
    fn from(t: Duration) -> Self {
        Stamp { mono: t, wall: t }
    }
}

/// One servo followed: its counts through every turn since following
/// started (its epoch), from an origin of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Follower {
    last_raw: u16,
    /// Keep following from the last good sample after a bad one, but
    /// do not use the rejected sample as the start of a move or reading.
    dropped: bool,
    last_good: Duration,
    /// The wall-clock time of the last good read.
    last_wall: Duration,
    counts: i64,
    epoch: u32,
    /// Lost on purpose ([`Follower::lose`]): the next read starts again.
    lost: bool,
}

impl Follower {
    /// Start following at raw count `raw`, read at `t`.
    pub(crate) fn start(raw: u16, t: impl Into<Stamp>) -> Self {
        let t = t.into();
        Follower {
            last_raw: raw,
            dropped: false,
            last_good: t.mono,
            last_wall: t.wall,
            counts: i64::from(raw),
            epoch: 0,
            lost: false,
        }
    }

    /// Did the most recent sample fail the speed bound?
    pub(super) fn dropped(&self) -> bool {
        self.dropped
    }

    /// Which run of following this is: it moves on whenever following was
    /// lost, so counts from an earlier epoch say nothing of these.
    pub(crate) fn epoch(&self) -> u32 {
        self.epoch
    }

    /// The counts followed, in this epoch.
    pub(crate) fn counts(&self) -> i64 {
        self.counts
    }

    /// Whether the last good read is more than [`FOLLOW_GAP_MAX`] before
    /// `t` by either clock, or the wall clock went back: the servo isn't
    /// followed now. The wall clock counts time the computer slept, which
    /// the steady one may not (Felix 50 on #3118).
    pub(crate) fn lapsed(&self, t: impl Into<Stamp>) -> bool {
        let t = t.into();
        self.lost
            || t.mono.saturating_sub(self.last_good) > FOLLOW_GAP_MAX
            || t.wall < self.last_wall
            || t.wall - self.last_wall > FOLLOW_GAP_MAX
    }

    /// Follow from raw count `raw` at `t`, a reading the caller took and
    /// knows the stand by (a confirm, Match, the re-check): unless this
    /// follower stands on that reading now, it starts again there. A read
    /// too fast to follow (dropped) leaves it on the one before, which the
    /// stand no longer reads (#3157).
    pub(crate) fn stand_on(&mut self, raw: u16, t: impl Into<Stamp>) {
        let t = t.into();
        if self.lapsed(t) || self.last_raw != raw {
            self.restart(raw, t);
        }
        self.dropped = false;
    }

    fn restart(&mut self, raw: u16, t: Stamp) -> Read {
        *self = Follower {
            epoch: self.epoch.wrapping_add(1),
            ..Follower::start(raw, t)
        };
        Read::Restarted
    }

    fn keep(&mut self, step: i32, raw: u16, t: Stamp) -> Read {
        self.counts += i64::from(step);
        self.last_raw = raw;
        self.dropped = false;
        self.last_good = t.mono;
        self.last_wall = t.wall;
        Read::Followed(step)
    }

    /// A read of raw count `raw` at `t` (the rule in the module's header).
    pub(crate) fn read(&mut self, raw: u16, t: impl Into<Stamp>) -> Read {
        let t = t.into();
        if self.lapsed(t) {
            return self.restart(raw, t);
        }
        let step = nearest_step(raw, self.last_raw);
        if f64::from(step.abs()) > most_counts(t.mono.saturating_sub(self.last_good)) {
            self.dropped = true;
            return Read::Dropped;
        }
        self.keep(step, raw, t)
    }

    /// A read of raw count `raw` at `t` while the servo drives, torque on,
    /// along its counts from `from` to `goal`: one on that way is taken as
    /// it lies, any other by [`Follower::read`].
    pub(crate) fn driven(&mut self, raw: u16, t: impl Into<Stamp>, from: u16, goal: u16) -> Read {
        let t = t.into();
        if self.lapsed(t) {
            return self.restart(raw, t);
        }
        // The read rule first: a step the speed bound allows is the nearest
        // one, so a back-drive across the seam counts as the few degrees it
        // is, never as most of a turn the other way (Norm 195). Only a step
        // too fast for any servo, which the simulated servo's arrival at
        // once makes, is taken as the move's own way.
        let ruled = self.read(raw, t);
        let on_way = (from.min(goal)..=from.max(goal)).contains(&raw)
            && (from.min(goal)..=from.max(goal)).contains(&self.last_raw);
        match ruled {
            Read::Dropped if on_way => self.keep(i32::from(raw) - i32::from(self.last_raw), raw, t),
            r => r,
        }
    }

    /// The servo was recentred: every count it reads moved by `shift`.
    /// The counts followed don't move.
    pub(crate) fn shift(&mut self, shift: i32) {
        self.last_raw = (i32::from(self.last_raw) + shift).rem_euclid(TURN) as u16;
    }

    /// Following is lost now (a recentre whose answer never came, a hand
    /// the controller can't account for): the next read starts again.
    pub(crate) fn lose(&mut self) {
        self.lost = true;
    }
}

/// Whether the kept cable wind is known (Norm 192, section 3). "Kept"
/// means it was followed up to the last write. A live process alone
/// follows; nothing is ever kept as "followed".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WindState {
    Kept,
    NotKnown,
}

/// Why a cable wind isn't known, kept with it and shown to the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotKnownWhy {
    /// The stand moved, or may have, while nothing followed it.
    UnfollowedMove,
    /// Reads were lost for longer than [`FOLLOW_GAP_MAX`].
    LostRead,
    /// A reading didn't agree with the kept cable wind.
    Disagrees,
    /// No cable wind was ever set: Match (or teaching) sets it.
    NeverSet,
}

impl NotKnownWhy {
    /// Why, in words.
    pub fn words(self) -> &'static str {
        match self {
            NotKnownWhy::UnfollowedMove => "the stand moved while nothing followed it",
            NotKnownWhy::LostRead => "the servos weren't read for a moment",
            NotKnownWhy::Disagrees => "where the servos read doesn't agree with what was kept",
            NotKnownWhy::NeverSet => "it was never set",
        }
    }
}

/// What the re-check makes of a reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Recheck {
    /// Known with nothing to ask: these counts from the zero.
    Known(i32),
    /// Agrees, but another turn is within reach: the person confirms that
    /// the cable looks wound as these counts say.
    Confirm(i32),
    /// Not known: nothing moves until the person unwinds the stand to 6D
    /// by eye and confirms.
    NotKnown(NotKnownWhy),
}

/// The cable wind kept for one servo, as the re-check needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Kept {
    /// Counts from the zero.
    pub(crate) counts: i32,
    /// The move under way when it was kept: start and goal counts.
    pub(crate) moving: Option<[i32; 2]>,
}

/// The counts from the zero equal to `from_zero` (a reading's counts from
/// the zero, any turn) give or take whole turns that lie nearest `near`.
pub(crate) fn nearest_turn(from_zero: i32, near: i32) -> i32 {
    near + (from_zero - near + TURN / 2).rem_euclid(TURN) - TURN / 2
}

/// The re-check (Norm 192, section 3) of a servo reading `from_zero`
/// counts from its zero (any turn), with `kept` the cable wind kept for it
/// (None when not known, with why) and `reach`, the angles it can reach
/// each way from 6D (less one way, more the other, degrees as positive
/// numbers), if recorded. `sign` turns counts into the user's angle.
pub(crate) fn recheck(
    from_zero: i32,
    kept: Result<Kept, NotKnownWhy>,
    reach: Option<[f64; 2]>,
    sign: i32,
) -> Recheck {
    let kept = match kept {
        Ok(k) => k,
        Err(why) => return Recheck::NotKnown(why),
    };
    let c = match kept.moving {
        Some([start, goal]) => {
            let tol = whole_counts(WIND_AGREE_DEG);
            let (low, high) = (start.min(goal) - tol, start.max(goal) + tol);
            let c = nearest_turn(from_zero, (low + high) / 2);
            if !(low..=high).contains(&c) {
                return Recheck::NotKnown(NotKnownWhy::Disagrees);
            }
            c
        }
        None => {
            let c = nearest_turn(from_zero, kept.counts);
            if f64::from((c - kept.counts).abs()) > counts_of(WIND_WRITE_DEG + WIND_AGREE_DEG) {
                return Recheck::NotKnown(NotKnownWhy::Disagrees);
            }
            c
        }
    };
    let out_of_reach = |counts: i32| beyond_reach(counts, reach, sign);
    match out_of_reach(c - TURN) && out_of_reach(c + TURN) {
        true => Recheck::Known(c),
        false => Recheck::Confirm(c),
    }
}

/// Whether a cable wind of `counts` lies beyond `reach` and its slop:
/// no hand can turn the stand there. Never, with no reach recorded.
fn beyond_reach(counts: i32, reach: Option<[f64; 2]>, sign: i32) -> bool {
    reach.is_some_and(|[less, more]| {
        let deg = deg_in(i64::from(sign * counts));
        deg < -(less + REACH_SLOP_DEG) || deg > more + REACH_SLOP_DEG
    })
}

/// The cable winds a reading `c` counts from the zero may be, for the
/// person to pick from (Walter 205 on #3118): `c` first, then each other
/// turn within `reach`, nearest first; with no reach recorded, one turn
/// each way.
pub(crate) fn candidates(c: i32, reach: Option<[f64; 2]>, sign: i32) -> Vec<i32> {
    let most = if reach.is_some() { 2 } else { 1 };
    let mut out = vec![c];
    for k in 1..=most {
        for other in [c - k * TURN, c + k * TURN] {
            if !beyond_reach(other, reach, sign) {
                out.push(other);
            }
        }
    }
    out
}

/// The whole turns a cable wind of `deg` (the user's angle) is nearer
/// than 0: Match keeps 6D as a cable wind of 0, so it is refused unless
/// this is 0 (Norm 192, section 3).
pub(crate) fn turns_off(deg: f64) -> i32 {
    (deg / 360.0).round() as i32
}

/// A rotation's cable wind in words, as seen from the front (#3099, Hugh
/// 169): "90° anticlockwise from 6D, as seen from the front", or past a
/// turn "370° clockwise from 6D, as seen from the front (1 full turn and
/// 10°)". `rest` is 6D as the user names positions.
pub fn wind_words(deg: f64, rest: &str) -> String {
    // Rounded first, to the degree (#1576): the way and the turns come
    // from what is shown (Norm 195).
    let shown = deg.round();
    let size = shown.abs();
    if size == 0.0 {
        return format!("0° from {rest}");
    }
    let way = if shown < 0.0 {
        "anticlockwise"
    } else {
        "clockwise"
    };
    format!(
        "{size}° {way} from {rest}, as seen from the front{}",
        turns_words(size)
    )
}

/// The full turns in `deg` (either way), in brackets after a space: " (1
/// full turn and 10°)", " (2 full turns)"; empty under a turn.
pub fn turns_words(deg: f64) -> String {
    let size = deg.abs().round();
    let turns = (size / 360.0).floor();
    let past = size - 360.0 * turns;
    let s = if turns == 1.0 { "" } else { "s" };
    if turns == 0.0 {
        String::new()
    } else if past == 0.0 {
        format!(" ({turns} full turn{s})")
    } else {
        format!(" ({turns} full turn{s} and {past}°)")
    }
}

#[cfg(test)]
#[path = "wind_tests.rs"]
mod tests;
