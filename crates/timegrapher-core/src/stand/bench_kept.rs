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
use crate::stand::store::ServoSettings;
use crate::stand::wind::{candidates, nearest_turn, recheck, NotKnownWhy, Recheck, WIND_WRITE_DEG};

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
            return self.set_wind(id, c);
        }
        match recheck(from_zero(raw, zero), kept, reach, sign) {
            Recheck::Known(c) => self.set_wind(id, c),
            Recheck::Confirm(c) => {
                // Followed while it waits, so a move of the sheet's own
                // (the Motors wiggle) carries it along (Walter 205).
                if let Some((epoch, now)) = self.ctl.followed(id) {
                    self.confirms.push(Wound {
                        id,
                        epoch,
                        base: now - i64::from(c),
                        written: None,
                    });
                }
                Ok(())
            }
            Recheck::NotKnown(why) if kept.is_ok() || kept.err() != Some(why) => {
                self.keep_servo(id, |s| s.lose_wind(why))
            }
            Recheck::NotKnown(_) => Ok(()),
        }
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
        self.confirms.retain(|c| c.id != id);
        self.wound.retain(|w| w.id != id);
        self.wound.push(Wound {
            id,
            epoch,
            base: now - i64::from(counts),
            written: None,
        });
        self.keep_winds(true)
    }

    /// Change the kept settings of the servo on `id` by `change`, in the
    /// store and here. Nothing is kept without a store.
    pub(crate) fn keep_servo(
        &mut self,
        id: u8,
        change: impl Fn(&mut ServoSettings),
    ) -> Result<(), String> {
        self.update_kept(|s| {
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
    pub(super) fn before_move(&mut self, id: u8, travel_counts: i32) -> Result<(), String> {
        if travel_counts == 0 || self.servo(id).is_none() {
            return Ok(());
        }
        match self.wind(id) {
            Some(c) => self.keep_servo(id, |s| {
                s.keep_wind(c, Some([c, c + travel_counts]));
            }),
            // Waiting for the person's confirm, it is followed: the kept
            // cable wind stands until they answer (Walter 205).
            None if self.to_confirm(id).is_some() => Ok(()),
            None => {
                let known = self.servo(id).is_some_and(|(role, st)| {
                    let sv = match role {
                        Role::Rotation => &st.rotation,
                        Role::Tilt => &st.tilt,
                    };
                    sv.kept_wind().is_ok()
                });
                self.confirms.retain(|c| c.id != id);
                match known {
                    true => self.keep_servo(id, |s| s.lose_wind(NotKnownWhy::UnfollowedMove)),
                    false => Ok(()),
                }
            }
        }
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
    /// The port is let go: each cable wind followed is kept as it is.
    fn drop(&mut self) {
        let _ = self.keep_winds(true);
    }
}
