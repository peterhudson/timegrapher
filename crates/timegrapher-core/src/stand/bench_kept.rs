//! The cable wind each servo of a bench's stands has turned through,
//! followed and kept (#3099, Norm 192 sections 1 and 3): the controller
//! follows every servo of a stand with a zero while the bench is open, and
//! the bench keeps what it follows in the store: on each change of more
//! than [`WIND_WRITE_DEG`], around each planned move, and when it closes.
//!
//! When the bench opens, each servo's reading is re-checked against the
//! cable wind kept for it ([`recheck`]). Known, it is followed from there;
//! agreeing but with another turn within reach, it waits for the person to
//! confirm what they see ([`Bench::confirm_wind`]); not known, it stays so
//! until Set Up's Match (an eye confirmation of 6D) sets it again.

use super::*;
use crate::position_names::PositionNames;
use crate::stand::setup;
use crate::stand::store::ServoSettings;
use crate::stand::wind::{
    candidates, nearest_turn, recheck, whole_counts, wind_words, Kept, NotKnownWhy, Recheck,
    CARRY_GAP_MAX, WIND_AGREE_DEG, WIND_WRITE_DEG,
};

/// One servo's cable wind, followed: its follower's epoch, the followed
/// counts at its zero, and the counts from the zero last kept.
#[derive(Clone, Copy, Debug)]
pub(super) struct Wound {
    id: u8,
    epoch: u32,
    base: i64,
    written: Option<i32>,
}

/// The counts from a servo's zero its reading `raw` gives, any turn.
fn from_zero(raw: u16, zero: u16) -> i32 {
    (i32::from(raw) - i32::from(zero)).rem_euclid(i32::from(geometry::COUNTS_PER_TURN))
}

/// The tilt's counts from its zero for a reading `raw` (`from_zero` from
/// its zero, any turn), never asked about (Norm 192's follow-up ruling on
/// #3099, option c: a tilt winds no cable round a part). Set up, the one
/// angle inside its limits ([`Axis::reading`]); before that, or reading in
/// the gap, the turn nearest the counts kept (0 if none).
fn tilt_placed(from_zero: i32, raw: u16, axis: Option<&Axis>, servo: &ServoSettings) -> i32 {
    let sign = servo.direction.map_or(1, |d| d.sign());
    let near = match axis.map(|a| a.reading(raw)) {
        Some(Reading::Inside { deg }) => sign * geometry::counts_of(deg).round() as i32,
        _ => servo.wind_counts.unwrap_or(0),
    };
    nearest_turn(from_zero, near)
}

impl Bench {
    /// The servos of this controller's stands that have a zero, with
    /// their settings and the stand's reach for the rotation.
    fn zeroed(&self) -> Vec<(ServoSettings, Option<[f64; 2]>)> {
        (self.stands.iter())
            .flat_map(|s| [(s.rotation.clone(), s.reach_deg), (s.tilt.clone(), None)])
            .filter(|(sv, _)| sv.zero.is_some())
            .collect()
    }

    /// Follow every servo with a zero, and re-check each one not followed
    /// yet against its kept cable wind (see the module's header). A servo
    /// that doesn't answer is left as it is.
    pub(crate) fn follow_stands(&mut self) {
        let servos = self.zeroed();
        let ids: Vec<u8> = servos.iter().map(|(s, _)| s.bus_id).collect();
        self.ctl.follow(&ids);
        for (servo, reach) in servos {
            if self.wind(servo.bus_id).is_none() {
                let _ = self.recheck_one(&servo, reach);
            }
        }
    }

    /// Re-check one servo's reading against its kept cable wind (Norm 192,
    /// section 3): as the bench opens, and after a gap in following (Norm
    /// 195). A servo that doesn't answer is left as it is when the bench
    /// opens; after a gap it isn't known.
    fn recheck_one(
        &mut self,
        servo: &ServoSettings,
        reach: Option<[f64; 2]>,
    ) -> Result<(), String> {
        let id = servo.bus_id;
        let Some(zero) = servo.zero else {
            return Ok(());
        };
        let raw = self.ctl.read(id).map_err(control)?;
        let sign = servo.direction.map_or(1, |d| d.sign());
        let kept = servo.kept_wind();
        self.confirms.retain(|c| c.id != id);
        if let (Some(Role::Tilt), axis) = self.axis(id) {
            let c = tilt_placed(from_zero(raw, zero), raw, axis.as_ref(), servo);
            return self.set_wind_at(id, c, raw);
        }
        if let Some(c) = self.carried(servo, raw, zero) {
            return self.set_wind_at(id, c, raw);
        }
        // A release not carried is used up: the next carry needs a release
        // of its own (Norm 204 on #3143).
        if servo.released_raw.is_some() || servo.released_at.is_some() {
            self.keep_servo(id, ServoSettings::forget_release)?;
        }
        match recheck(from_zero(raw, zero), kept, reach, sign) {
            Recheck::Known(c) => self.set_wind_at(id, c, raw),
            Recheck::Confirm(c) => {
                // Followed while it waits, so a move of the sheet's own
                // (the Motors wiggle) carries it along (Walter 205); from
                // the reading the re-check took (#3157).
                let (epoch, now) = self.ctl.stand_on(id, raw);
                self.confirms.push(Wound {
                    id,
                    epoch,
                    base: now - i64::from(c),
                    written: None,
                });
                Ok(())
            }
            Recheck::NotKnown(why) if kept.is_ok() || kept.err() != Some(why) => {
                self.keep_servo(id, |s| s.lose_wind(why))
            }
            Recheck::NotKnown(_) => Ok(()),
        }
    }

    /// The carry (Norm 204 on #3143, narrowing Norm 192's case 3): the
    /// counts from the zero of `servo`, reading `raw` now, when the last
    /// process let the port go with its cable wind kept and no move under
    /// way, the reading lies within [`WIND_AGREE_DEG`] of the raw count it
    /// read then, and the wall clock is 0 to [`CARRY_GAP_MAX`] after. None
    /// otherwise: the re-check asks as Norm 192 ruled.
    fn carried(&self, servo: &ServoSettings, raw: u16, zero: u16) -> Option<i32> {
        let Ok(Kept {
            counts,
            moving: None,
        }) = servo.kept_wind()
        else {
            return None;
        };
        let (was, at) = (servo.released_raw?, servo.released_at?);
        let turn = i32::from(geometry::COUNTS_PER_TURN);
        let off = (i32::from(raw) - i32::from(was) + turn / 2).rem_euclid(turn) - turn / 2;
        let gap = self.ctl.wall_now().as_secs_f64() - at;
        let carries = off.abs() <= whole_counts(WIND_AGREE_DEG)
            && (0.0..=CARRY_GAP_MAX.as_secs_f64()).contains(&gap);
        carries.then(|| nearest_turn(from_zero(raw, zero), counts))
    }

    /// The port is let go: each rotation whose cable wind is followed, with
    /// no move kept under way, keeps the raw count it reads and the wall
    /// clock, for the next open to carry its wind on ([`Self::carried`]).
    fn keep_released(&mut self) -> Result<(), String> {
        let at = self.ctl.wall_now().as_secs_f64();
        let turn = i64::from(geometry::COUNTS_PER_TURN);
        for w in self.wound.clone() {
            let rotation = matches!(self.servo(w.id), Some((Role::Rotation, s))
                if s.rotation.moving.is_none());
            let raw = (self.ctl.followed(w.id)).map(|(_, c)| c.rem_euclid(turn) as u16);
            if let (true, Some(_), Some(raw)) = (rotation, self.wind(w.id), raw) {
                self.keep_servo(w.id, move |s| {
                    s.released_raw = Some(raw);
                    s.released_at = Some(at);
                })?;
            }
        }
        Ok(())
    }

    /// After a gap in following the servo on `id`: [`Bench::recheck_one`],
    /// and not known if it can't be read.
    fn recheck_after_gap(&mut self, id: u8) -> Result<(), String> {
        let found = self.zeroed().into_iter().find(|(s, _)| s.bus_id == id);
        let Some((servo, reach)) = found else {
            return Ok(());
        };
        if self.recheck_one(&servo, reach).is_err() {
            self.keep_servo(id, |s| s.lose_wind(NotKnownWhy::LostRead))?;
        }
        Ok(())
    }

    /// The servo on `id`'s cable wind, counts from its zero, while it is
    /// followed from a known cable wind.
    pub(crate) fn wind(&self, id: u8) -> Option<i32> {
        self.followed_from(&self.wound, id)
    }

    /// Bind a guarded move to this zero, including complete turns.
    pub(in crate::stand) fn tracking(
        &self,
        id: u8,
        axis: &Axis,
    ) -> Option<super::super::controller::Tracking> {
        if !self.guarded {
            return None;
        }
        self.wind(id)?;
        let w = self.wound.iter().find(|w| w.id == id)?;
        Some(super::super::controller::Tracking {
            rotation: id,
            epoch: w.epoch,
            base: w.base,
            axis: *axis,
            returning_from: None,
        })
    }

    /// A guarded move of the stand with rotation `id` was refused before
    /// its rotation turned, its following lapsed (Norm 209 on #3176):
    /// nothing turned it, so its way kept before the move is cleared, and
    /// the lapse is re-checked against the kept cable wind as any lapse
    /// is. Not an unfollowed move.
    pub(super) fn unfollowed_refused(&mut self, id: u8) -> Result<(), String> {
        self.keep_servo(id, |s| {
            if let (Some(c), Some(_)) = (s.wind_counts, s.moving) {
                s.keep_wind(c, None);
            }
        })?;
        self.wound.retain(|w| w.id != id);
        self.recheck_after_gap(id)
    }

    /// The counts from its zero of the servo on `id` among `of`, while it
    /// is followed in the same epoch.
    fn followed_from(&self, of: &[Wound], id: u8) -> Option<i32> {
        let w = of.iter().find(|w| w.id == id)?;
        let (epoch, counts) = self.ctl.followed(id)?;
        (epoch == w.epoch).then(|| (counts - w.base) as i32)
    }

    /// The cable wind the re-check found agreeing with the kept one, but
    /// with another turn within reach: it waits for the person's confirm,
    /// followed meanwhile.
    pub(crate) fn to_confirm(&self, id: u8) -> Option<i32> {
        self.followed_from(&self.confirms, id)
    }

    /// The cable winds the person may confirm for the servo on `id` (Walter
    /// 205): the one nearest what was kept first, then each other turn
    /// within the rotation's reach.
    pub(crate) fn wind_choices(&self, id: u8) -> Vec<i32> {
        let Some(c) = self.to_confirm(id) else {
            return Vec::new();
        };
        let reach = self.zeroed().into_iter().find(|(s, _)| s.bus_id == id);
        let sign = reach
            .as_ref()
            .and_then(|(s, _)| s.direction)
            .map_or(1, |d| d.sign());
        candidates(c, reach.and_then(|(_, r)| r), sign)
    }

    /// The person says the servo on `id` stands at `counts` from its zero,
    /// one of [`Bench::wind_choices`]: it is known from here.
    pub(crate) fn confirm_wind_as(&mut self, id: u8, counts: i32) -> Result<(), String> {
        if !self.wind_choices(id).contains(&counts) {
            return Err("that cable wind isn't one to confirm".into());
        }
        self.set_wind(id, counts)
    }

    /// The person confirmed that the servo on `id` looks as its kept cable
    /// wind says ([`Bench::to_confirm`]): it is known from here.
    pub(crate) fn confirm_wind(&mut self, id: u8) -> Result<(), String> {
        let c = self
            .to_confirm(id)
            .ok_or("there is no cable wind to confirm")?;
        self.set_wind(id, c)
    }

    /// The servo on `id` stands at `counts` from its zero, known (Match,
    /// teaching's start, a confirm or the re-check): follow it from here,
    /// and keep it.
    pub(crate) fn set_wind(&mut self, id: u8, counts: i32) -> Result<(), String> {
        self.ctl.follow(&[id]);
        if self.ctl.followed(id).is_none() {
            self.ctl.read(id).map_err(control)?;
        }
        let (epoch, now) = (self.ctl.followed(id))
            .ok_or_else(|| format!("servo on bus ID {id} isn't answering"))?;
        self.wind_from(id, epoch, now - i64::from(counts))
    }

    /// The servo on `id` stands at `counts` from its zero where it read raw
    /// count `raw` just now (Match, teaching's start, the confirm at 6
    /// down, the re-check): follow it from that reading, and keep it. Not
    /// from the follower's last kept reading, which a read too fast to
    /// follow leaves behind the stand (#3157).
    pub(crate) fn set_wind_at(&mut self, id: u8, counts: i32, raw: u16) -> Result<(), String> {
        let (epoch, now) = self.ctl.stand_on(id, raw);
        self.wind_from(id, epoch, now - i64::from(counts))
    }

    /// Follow the servo on `id` from `base` in `epoch`, its cable wind
    /// known, and keep it.
    fn wind_from(&mut self, id: u8, epoch: u32, base: i64) -> Result<(), String> {
        self.confirms.retain(|c| c.id != id);
        self.wound.retain(|w| w.id != id);
        self.wound.push(Wound {
            id,
            epoch,
            base,
            written: None,
        });
        self.keep_winds(true)
    }

    /// Change the kept settings of the servo on `id` by `change`, in the
    /// store and here. Nothing is kept without a store.
    pub(crate) fn keep_servo(
        &mut self,
        id: u8,
        change: impl Fn(&mut ServoSettings) + Send,
    ) -> Result<(), String> {
        self.update_kept(move |s| {
            if let Some(servo) = s.servo_mut(id) {
                change(servo);
            }
        })
    }

    /// Read every servo followed, and keep any cable wind that moved:
    /// Set Up calls this each [`super::controller::ARRIVAL_POLL`] while
    /// the stand waits for the person.
    pub(crate) fn tick(&mut self) -> Result<(), String> {
        self.ctl.follow_now();
        self.keep_winds(false)
    }

    /// Keep each cable wind followed that moved more than
    /// [`WIND_WRITE_DEG`] since it was last kept (any change with `all`),
    /// and keep as not known each one whose following lapsed.
    pub(crate) fn keep_winds(&mut self, all: bool) -> Result<(), String> {
        let step = f64::from(geometry::counts_of(WIND_WRITE_DEG).round() as i32);
        let wound = self.wound.clone();
        for w in wound {
            match self.wind(w.id) {
                Some(c) => {
                    let moved = w.written.is_none_or(|was| {
                        let d = f64::from((c - was).abs());
                        d > step || (all && d > 0.0)
                    });
                    if moved {
                        self.keep_servo(w.id, |s| s.keep_wind(c, None))?;
                        if let Some(k) = self.wound.iter_mut().find(|k| k.id == w.id) {
                            k.written = Some(c);
                        }
                    }
                }
                None => {
                    self.wound.retain(|k| k.id != w.id);
                    self.recheck_after_gap(w.id)?;
                }
            }
        }
        let waiting: Vec<u8> = self.confirms.iter().map(|c| c.id).collect();
        for id in waiting {
            if self.to_confirm(id).is_none() {
                self.confirms.retain(|c| c.id != id);
                self.recheck_after_gap(id)?;
            }
        }
        Ok(())
    }

    /// Before a planned move of the servo on `id` by `travel_counts`: keep
    /// its start and goal ([`ServoSettings::moving`]) if its cable wind is
    /// known; if it isn't, the move leaves the kept cable wind not known.
    pub(in crate::stand) fn before_move(
        &mut self,
        id: u8,
        travel_counts: i32,
    ) -> Result<(), String> {
        self.before_move_as(id, travel_counts, false).map(|_| ())
    }

    /// [`Bench::before_move`]; with `need_wind`, a guarded rotation's
    /// way (Norm 209, Norm 213 on #3176): false, with nothing kept, when
    /// its cable wind isn't followed now, so the move is refused, never
    /// lost as an unfollowed move. The check and the refusal are one step.
    pub(in crate::stand) fn before_move_as(
        &mut self,
        id: u8,
        travel_counts: i32,
        need_wind: bool,
    ) -> Result<bool, String> {
        if travel_counts == 0 || self.servo(id).is_none() {
            return Ok(true);
        }
        match self.wind(id) {
            Some(c) => self.keep_servo(id, |s| {
                s.keep_wind(c, Some([c, c + travel_counts]));
            })?,
            None if need_wind => return Ok(false),
            // Waiting for the person's confirm, it is followed: the kept
            // cable wind stands until they answer (Walter 205).
            None if self.to_confirm(id).is_some() => {}
            None => {
                let known = self.servo(id).is_some_and(|(role, st)| {
                    let sv = match role {
                        Role::Rotation => &st.rotation,
                        Role::Tilt => &st.tilt,
                    };
                    sv.kept_wind().is_ok()
                });
                self.confirms.retain(|c| c.id != id);
                if known {
                    self.keep_servo(id, |s| s.lose_wind(NotKnownWhy::UnfollowedMove))?;
                }
            }
        }
        Ok(true)
    }

    /// After a planned move of the servo on `id`: keep where it ended,
    /// which clears the move kept before it.
    pub(super) fn after_move(&mut self, id: u8) -> Result<(), String> {
        if let Some(c) = self.wind(id) {
            self.keep_servo(id, |s| s.keep_wind(c, None))?;
            if let Some(k) = self.wound.iter_mut().find(|k| k.id == id) {
                k.written = Some(c);
            }
        }
        self.keep_winds(false)
    }

    /// The servo on `id` can't be followed through what just happened (a
    /// recentre whose answer never came): its cable wind isn't known.
    pub(super) fn wind_lost(&mut self, id: u8) {
        self.ctl.lose(id);
        self.wound.retain(|w| w.id != id);
    }
}

impl Drop for Bench {
    /// The port is let go: each cable wind followed is kept as it is, and
    /// a rotation's known one marked to carry ([`Bench::keep_released`]).
    fn drop(&mut self) {
        if self.keep_winds(true).is_ok() {
            let _ = self.keep_released();
        }
    }
}

/// A stand's rotation cable wind as `timegrapher stand wind` and `stand
/// read` show it (#3099).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct WindRow {
    /// The rotation servo's bus ID.
    bus_id: u8,
    /// `known`, `to_confirm` (it agrees with what was kept, but another
    /// turn is within reach) or `not_known`.
    state: &'static str,
    /// The cable wind, degrees from 6D through every full turn, clockwise
    /// as seen from the front positive: known, or as last seen when to
    /// confirm; null when not known.
    angle_deg: Option<f64>,
    /// Why it isn't known; null otherwise.
    why: Option<&'static str>,
    /// What it may be, to confirm one (`stand wind --confirm`), degrees:
    /// empty unless to confirm.
    choices_deg: Vec<f64>,
}

impl WindRow {
    /// Whether moves may go ahead (Norm 192's follow-up ruling: on the
    /// rotation's cable wind alone).
    pub(crate) fn known(&self) -> bool {
        self.state == "known"
    }
}

impl fmt::Display for WindRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rest = setup::rest_words(PositionNames::HourDown);
        let at = |d: f64| wind_words(d, &rest);
        write!(f, "Rotation (bus ID {}): ", self.bus_id)?;
        match (self.state, self.angle_deg) {
            ("known", Some(d)) => write!(f, "the tilt cable's wind is {}", at(d)),
            ("to_confirm", Some(d)) => {
                let others: Vec<String> = (self.choices_deg.iter().skip(1))
                    .map(|c| format!("{c:.0}"))
                    .collect();
                write!(
                    f,
                    "last seen at {}; another turn is within reach. Say how the tilt cable is \
                     wound with --confirm {d:.0}, or one of {}",
                    at(d),
                    others.join(", ")
                )
            }
            _ => write!(
                f,
                "the tilt cable's wind isn't known ({}). Jog the rotation back to {rest} the way \
                 it came, at most {GUARDED_STEP_MAX_DEG}° a step (`timegrapher stand jog --id {} \
                 -1`, or 1 the other way), with the tilt cable wrapped round nothing, then run \
                 this again with --at-6-down.",
                self.why.unwrap_or("it was never set"),
                self.bus_id
            ),
        }
    }
}

/// The stands' cable winds on one controller, and what was confirmed.
#[derive(Debug, Serialize)]
pub struct Winds {
    controller: String,
    /// `seen` or `at_6_down` when this command confirmed it; null otherwise.
    confirmed: Option<&'static str>,
    servos: Vec<WindRow>,
}

impl fmt::Display for Winds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.controller)?;
        if self.servos.is_empty() {
            write!(f, "\nNo stand on it has been matched yet (Set Up).")?;
        }
        for s in &self.servos {
            write!(f, "\n{s}")?;
        }
        Ok(())
    }
}

/// What `timegrapher stand wind` confirms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindConfirm {
    /// Show it, confirming nothing.
    Show,
    /// The person sees the tilt cable wound as this cable wind, degrees
    /// (one of [`WindRow`]'s choices, to the degree).
    Seen(f64),
    /// The rotation was jogged back to 6 down under power (Norm 201), the
    /// tilt cable wrapped round nothing: both cable winds are 0.
    AtRest,
}

/// Why [`Bench::confirm_zero`] kept nothing.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ConfirmZero {
    /// This servo doesn't read within [`WIND_AGREE_DEG`] of its zero, or
    /// has none: its kept zero is stale, and the stand is matched again.
    Off(Role),
    /// A servo couldn't be read, or the store written: its own words, not
    /// a stale zero (Norm 204 on #3143).
    Failed(String),
}

/// The words of [`Bench::wind_refusal`] once the cable wind isn't known,
/// for one answered by a command: jog back to `rest`, and say so `how`.
pub(crate) fn say_so<'a>(rest: &'a str, how: &'a str) -> impl FnOnce(&str) -> String + 'a {
    move |why| {
        format!(
            "the tilt cable's wind isn't known ({why}). Jog the rotation back to {rest} the way \
             it came, with the tilt cable wrapped round nothing, and say so {how} first"
        )
    }
}

impl Bench {
    /// The rotation's cable wind of the stand whose servo is on `id`, as
    /// [`WindRow`] shows it; None when that servo isn't in a stand with
    /// its zeros.
    pub(crate) fn wind_row(&self, id: u8) -> Option<WindRow> {
        let (_, stand) = self.servo(id)?;
        let servo = &stand.rotation;
        servo.zero?;
        let rid = servo.bus_id;
        let angle = |c: i32| servo.angle_of(c);
        let row = |state, angle_deg, why, choices_deg| WindRow {
            bus_id: rid,
            state,
            angle_deg,
            why,
            choices_deg,
        };
        Some(match (self.wind(rid), self.to_confirm(rid)) {
            (Some(c), _) => row("known", angle(c), None, Vec::new()),
            (None, Some(c)) => {
                let choices = (self.wind_choices(rid).into_iter())
                    .filter_map(angle)
                    .map(f64::round)
                    .collect();
                row("to_confirm", angle(c), None, choices)
            }
            (None, None) => {
                let why = servo.kept_wind().err().unwrap_or(NotKnownWhy::LostRead);
                row("not_known", None, Some(why.words()), Vec::new())
            }
        })
    }

    /// Refused while the rotation's cable wind of the stand whose servo is
    /// on `id` isn't known (Norm 192, and its follow-up: moves wait on the
    /// rotation alone), in words that say what to do: `how` is where the
    /// person answers ("in Set Up"), and `not_known` the words, from core's
    /// why, once the cable wind isn't known at all ([`say_so`] for the CLI).
    /// A servo in no matched stand moves.
    pub(crate) fn wind_refusal(
        &self,
        id: u8,
        rest: &str,
        how: &str,
        not_known: impl FnOnce(&str) -> String,
    ) -> Result<(), String> {
        let Some(row) = self.wind_row(id).filter(|r| !r.known()) else {
            return Ok(());
        };
        Err(match row.angle_deg {
            Some(d) => format!(
                "the stand was last seen at {}, and another turn is within its reach: say how \
                 the tilt cable is wound {how} first",
                wind_words(d, rest)
            ),
            None => not_known(row.why.unwrap_or("it was never set")),
        })
    }

    /// `timegrapher stand wind`: each matched stand's rotation cable wind
    /// (or the one with a servo on `id`), confirming it as `how` says.
    pub fn winds(&mut self, how: WindConfirm, id: Option<u8>) -> Result<Winds, String> {
        self.need_store()?;
        let stands: Vec<StandSettings> = (self.stands.iter())
            .filter(|s| s.rotation.zero.is_some())
            .filter(|s| id.is_none_or(|i| s.rotation.bus_id == i || s.tilt.bus_id == i))
            .cloned()
            .collect();
        let confirmed = match how {
            WindConfirm::Show => None,
            _ => {
                let [s] = stands.as_slice() else {
                    return Err(match stands.len() {
                        0 => "no stand on this controller has been matched (Set Up)".into(),
                        _ => "several stands are matched: say which with --id".into(),
                    });
                };
                self.confirm_as(s, how)?;
                Some(match how {
                    WindConfirm::AtRest => "at_6_down",
                    _ => "seen",
                })
            }
        };
        Ok(Winds {
            controller: self.info.port.clone(),
            confirmed,
            servos: (stands.iter())
                .filter_map(|s| self.wind_row(s.rotation.bus_id))
                .collect(),
        })
    }

    fn confirm_as(&mut self, s: &StandSettings, how: WindConfirm) -> Result<(), String> {
        let rid = s.rotation.bus_id;
        match how {
            WindConfirm::Show => Ok(()),
            WindConfirm::Seen(deg) => {
                let pick = (self.wind_choices(rid).into_iter()).find(|c| {
                    s.rotation
                        .angle_of(*c)
                        .is_some_and(|a| (a - deg).abs() < 0.5)
                });
                let c = pick.ok_or_else(|| match self.to_confirm(rid) {
                    Some(_) => format!("{deg}° isn't one of the cable winds to confirm"),
                    None => "there is no cable wind to confirm".to_string(),
                })?;
                self.set_wind(rid, c)
            }
            WindConfirm::AtRest => self.confirm_zero(s).map_err(|e| match e {
                ConfirmZero::Off(role) => format!(
                    "the {} servo doesn't read as it did at {}: match the stand again in Set Up",
                    role_name(role),
                    setup::rest_words(PositionNames::HourDown)
                ),
                ConfirmZero::Failed(why) => why,
            }),
        }
    }

    /// The person jogged the head to 6D (or where teaching started), the
    /// tilt cable wrapped round nothing: each cable wind of stand `s` is
    /// where it reads from its zero. Each reading must lie within
    /// [`WIND_AGREE_DEG`] of its zero, give or take whole turns; if not, the
    /// kept zero is stale (Norm 192, section 3), and the servo that doesn't
    /// is given. Up to that off its zero is a stand drawn there, not at 0°
    /// (Norm 204). Set Up's It's at 6D and `timegrapher stand wind --at-6-down`.
    pub(crate) fn confirm_zero(&mut self, s: &StandSettings) -> Result<(), ConfirmZero> {
        let turn = i32::from(geometry::COUNTS_PER_TURN);
        let mut found = Vec::new();
        for (role, servo) in [(Role::Rotation, &s.rotation), (Role::Tilt, &s.tilt)] {
            let zero = servo.zero.ok_or(ConfirmZero::Off(role))?;
            let raw = self.read_one(servo.bus_id).map_err(ConfirmZero::Failed)?;
            let off = nearest_turn((i32::from(raw) - i32::from(zero)).rem_euclid(turn), 0);
            if off.abs() > whole_counts(WIND_AGREE_DEG) {
                return Err(ConfirmZero::Off(role));
            }
            found.push((servo.bus_id, raw, off));
        }
        for (id, raw, off) in found {
            self.set_wind_at(id, off, raw)
                .map_err(ConfirmZero::Failed)?;
        }
        Ok(())
    }
}
