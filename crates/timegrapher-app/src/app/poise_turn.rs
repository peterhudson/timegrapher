//! The Dynamic Poise dial's turn (#1993, Hugh's spec): while an upright
//! stop is measured, the whole case turns so that stop's hour is at the
//! top, as the watch is seen in the stand with the dial facing you. The
//! angle is core's [`Position::top_deg`]; this only eases the picture to
//! it, the short way round, and holds it.
//!
//! [`Position::top_deg`]: timegrapher_core::session::Position::top_deg

use eframe::egui;

/// How long the dial takes to turn to a new stop, seconds: core's.
pub(super) const TURN_S: f64 = timegrapher_core::poise_picture::DIAL_TURN_S;

/// The dial's turn: the take it follows, the stop it last turned to, and
/// the turn under way, as the hour at the top in degrees clockwise from
/// 12H, unwrapped so a turn always goes the short way round.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct DialTurn {
    /// The take on the Bench it follows (Hugh 136): a new one forgets
    /// the stop seen, so its first stop always turns the dial.
    take: u64,
    /// The hour at the top of the upright stop last followed; the dial
    /// turns again only when it changes.
    seen: Option<f64>,
    /// The hour at the top the turn starts from and ends at, and when it
    /// started, seconds on the window's clock.
    from: f64,
    to: f64,
    since: f64,
}

impl DialTurn {
    /// Follow `take`'s upright stop being measured or last read, `top`
    /// as core's hour at the top ([`Position::top_deg`]), at time `now`.
    /// A new stop starts a turn to it; the same one, or none (lying
    /// flat), leaves the dial where it is. A new take with none read
    /// turns it to 12H at the top.
    ///
    /// [`Position::top_deg`]: timegrapher_core::session::Position::top_deg
    pub(super) fn follow(&mut self, take: u64, top: Option<f64>, now: f64) {
        if take != self.take {
            self.take = take;
            self.seen = None;
            if top.is_none() {
                self.turn_to(0.0, now);
            }
        }
        let Some(deg) = top else {
            return;
        };
        if self.seen == Some(deg) {
            return;
        }
        self.seen = Some(deg);
        self.turn_to(deg, now);
    }

    /// Turn to 12H at the top, from the Dial's menu; the dial turns
    /// again once the stop changes.
    pub(super) fn turn_to_twelve(&mut self, now: f64) {
        self.turn_to(0.0, now);
    }

    /// Start a turn to `deg` at the top from where the dial is drawn at
    /// `now`, the short way round.
    fn turn_to(&mut self, deg: f64, now: f64) {
        let here = self.top(now);
        let ahead = (deg - here + 180.0).rem_euclid(360.0) - 180.0;
        *self = Self {
            from: here,
            to: here + ahead,
            since: now,
            ..*self
        };
    }

    /// The hour at the top as drawn at `now`, degrees from 12H, eased
    /// over [`TURN_S`].
    pub(super) fn top(&self, now: f64) -> f64 {
        if !self.turning(now) {
            return self.to;
        }
        let t = ((now - self.since) / TURN_S).clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        self.from + (self.to - self.from) * eased
    }

    /// Whether a turn is still under way at `now`.
    pub(super) fn turning(&self, now: f64) -> bool {
        now < self.since + TURN_S && self.from != self.to
    }

    /// Where the dial is kept between frames.
    fn id() -> egui::Id {
        egui::Id::new("poise dial turn")
    }

    /// The dial's turn as kept in `ctx`.
    pub(super) fn get(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(Self::id())).unwrap_or_default()
    }

    /// Keep `self` in `ctx` for the next frame.
    pub(super) fn put(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(Self::id(), self));
    }
}

#[cfg(test)]
mod tests {
    use super::super::Stop;
    use super::*;

    /// Each upright stop turns the dial to its own core angle at the top,
    /// once the turn is over (#1993).
    #[test]
    fn each_stop_turns_the_dial_to_its_core_angle() {
        let mut turn = DialTurn::default();
        let mut now = 0.0;
        for stop in Stop::UPRIGHT {
            turn.follow(0, stop.top_deg(), now);
            now += TURN_S;
            let want = stop.top_deg().expect("upright");
            let got = turn.top(now).rem_euclid(360.0);
            assert!((got - want).abs() < 1e-9, "{stop:?}: {got} not {want}");
            assert!(!turn.turning(now), "{stop:?}");
        }
    }

    /// A turn goes the short way round: 10H30 to 1H30 crosses 12H, 90°,
    /// never back the long way, 270°.
    #[test]
    fn a_turn_goes_the_short_way_round() {
        let mut turn = DialTurn::default();
        turn.follow(0, Stop::H10h30.top_deg(), 0.0);
        turn.follow(0, Stop::H1h30.top_deg(), 1.0);
        let start = turn.top(1.0);
        let end = turn.top(1.0 + TURN_S);
        assert!((end - start - 90.0).abs() < 1e-9, "{start} to {end}");
        // Halfway through, it sits on 12H.
        let mid = turn.top(1.0 + TURN_S / 2.0).rem_euclid(360.0);
        assert!(mid.min(360.0 - mid) < 1e-9, "{mid}");
    }

    /// It eases over about 300 ms: under way part-way, still at the end.
    #[test]
    fn a_turn_eases_over_its_time_and_then_holds() {
        let mut turn = DialTurn::default();
        turn.follow(0, Stop::H9.top_deg(), 2.0);
        let part = turn.top(2.0 + TURN_S / 4.0);
        // 9H is 270° round, so the short way is back 90° from 12H.
        assert!(part < 0.0 && part > -90.0, "{part}");
        assert!(turn.turning(2.0 + TURN_S / 4.0));
        assert!((turn.top(2.0 + TURN_S) + 90.0).abs() < 1e-9);
        assert!((turn.top(60.0) + 90.0).abs() < 1e-9);
        assert!(!turn.turning(2.0 + TURN_S));
        // Eased, not even: from 12H to 3H, a quarter of the way through
        // the time, smoothstep's 0.15625 of the way round (Vernon 214).
        let mut turn = DialTurn::default();
        turn.follow(0, Stop::H3.top_deg(), 0.0);
        assert!((turn.top(TURN_S / 4.0) - 90.0 * 0.15625).abs() < 1e-9);
    }

    /// The same stop again, or a flat one, never turns the dial: it turns
    /// only when the stop changes, and lying flat it stays at the stop
    /// last read.
    #[test]
    fn the_dial_turns_only_when_the_stop_changes() {
        let mut turn = DialTurn::default();
        turn.follow(0, Stop::H3.top_deg(), 0.0);
        let held = turn;
        turn.follow(0, Stop::H3.top_deg(), 5.0);
        assert_eq!(turn, held);
        turn.follow(0, Stop::CH.top_deg(), 6.0);
        turn.follow(0, None, 7.0);
        assert_eq!(turn, held);
        assert!((turn.top(8.0) - 90.0).abs() < 1e-9);
    }

    /// With nothing read, 12H is at the top; Turn to 12H at the Top brings
    /// it back there, and the next stop turns the dial again.
    #[test]
    fn twelve_is_at_the_top_till_a_stop_and_after_the_reset() {
        let mut turn = DialTurn::default();
        assert_eq!(turn.top(0.0), 0.0);
        turn.follow(0, Stop::H6.top_deg(), 0.0);
        turn.turn_to_twelve(1.0);
        assert!(turn.top(1.0 + TURN_S).rem_euclid(360.0) < 1e-9);
        // The same stop still measured doesn't undo the reset.
        turn.follow(0, Stop::H6.top_deg(), 2.0);
        assert!(turn.top(2.0 + TURN_S).rem_euclid(360.0) < 1e-9);
        turn.follow(0, Stop::H4h30.top_deg(), 3.0);
        assert!((turn.top(3.0 + TURN_S).rem_euclid(360.0) - 135.0).abs() < 1e-9);
    }

    /// A turn that starts while one is under way starts from where the
    /// dial is drawn, so the dial never jumps.
    #[test]
    fn a_new_turn_starts_from_where_the_dial_is() {
        let mut turn = DialTurn::default();
        turn.follow(0, Stop::H3.top_deg(), 0.0);
        let at = turn.top(TURN_S / 2.0);
        turn.follow(0, Stop::H4h30.top_deg(), TURN_S / 2.0);
        assert!((turn.top(TURN_S / 2.0) - at).abs() < 1e-9);
    }

    /// The turn follows the take on the Bench (Hugh 136): a new take with
    /// no upright stop read turns back to 12H at the top, and after Turn
    /// to 12H at the Top a new take at the same stop turns again.
    #[test]
    fn a_new_take_forgets_the_stop_seen() {
        let mut turn = DialTurn::default();
        turn.follow(1, Stop::H9.top_deg(), 0.0);
        assert!((turn.top(TURN_S) + 90.0).abs() < 1e-9);
        turn.follow(2, None, 1.0);
        assert!(turn.top(1.0 + TURN_S).rem_euclid(360.0) < 1e-9);
        turn.follow(3, Stop::H9.top_deg(), 2.0);
        turn.turn_to_twelve(3.0);
        turn.follow(4, Stop::H9.top_deg(), 4.0);
        assert!((turn.top(4.0 + TURN_S).rem_euclid(360.0) - 270.0).abs() < 1e-9);
    }
}
