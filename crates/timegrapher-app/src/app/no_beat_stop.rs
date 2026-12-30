//! Stop With No Beat (#1934): a take listening to the microphone stops by
//! itself, as Stop would, once no beat has been heard for the minutes set
//! in Settings > General > Listening, so a take left running after the
//! watch stops doesn't record hours of nothing. Never before a first beat.
//! The silence rule is the Power Reserve Test's own
//! ([`power_reserve::Heard::stopped_after`]), its beats read at one held
//! rate as that test reads them ([`power_reserve::TestRate`]). Positions
//! and Power Reserve Tests keep their own rules; a file opened or played
//! through is never stopped.

use super::*;
use timegrapher_core::beats::Beat;
use timegrapher_core::power_reserve::{self, TestRate};

/// The beats heard so far of the take listening, read for the stop.
#[derive(Debug, Clone, Default)]
pub(super) struct Watch {
    /// Picks the one rate the beats are read at, so Auto letting go of
    /// its lock as the watch stops doesn't read the beats afresh at
    /// another (#1394, #2496).
    rate: TestRate,
    /// The rate held.
    bph: Option<u32>,
}

impl Watch {
    /// The sound the beats are heard over ([`TestRate::over`], #4750).
    pub(super) fn over(&mut self, floors: &std::sync::Arc<Vec<f32>>) {
        self.rate.over(floors);
    }

    /// The last beat heard, audio seconds, when `beats` (in time order),
    /// with Auto locked at `lock`, have none for `after_s` of sound
    /// listened to by `now_s`, listening last started again at
    /// `resumed_s` ([`power_reserve::Heard::stopped_after`]);
    /// `None` while listening goes on. Each call reads only the beats
    /// after the last it read ([`power_reserve::Hearing`]).
    pub(super) fn due(
        &mut self,
        beats: &[Beat],
        lock: Option<u32>,
        (now_s, after_s): (f64, f64),
        resumed_s: Option<f64>,
    ) -> Option<f64> {
        let (_, heard) = self.rate.hold(&mut self.bph, lock, beats);
        if heard.stopped_after(now_s, after_s, resumed_s) {
            heard.last_s
        } else {
            None
        }
    }
}

impl TimegrapherApp {
    /// Whether Stop With No Beat watches the take now: switched on, a
    /// take listening to the microphone, and no Power Reserve Test, nor
    /// a Positions, Poise or Complication Test in this take (each keeps
    /// its own rules). A long take's run read as a Power Reserve run
    /// ([`Self::reserve_is_test`] false) is watched.
    pub(super) fn no_beat_applies(&self) -> bool {
        let mic = self
            .bench
            .recording
            .capture
            .as_ref()
            .is_some_and(|c| !c.is_file);
        self.no_beat_stop
            && mic
            && self.bench.session.state() == session::State::Listening
            && !self.reserve_is_test()
            && self.bench.test.guided.is_none()
            && !self.bench.test.positions_take
    }

    /// Follow the take listening and stop it, as Stop does, once no beat
    /// has been heard for the minutes set, saying why in the status bar.
    /// Called from the window's frames and from the listening thread's
    /// ([`Self::pump`]), so a window that isn't drawn still stops.
    pub(super) fn no_beat_follow(&mut self) {
        if !self.no_beat_applies() {
            return;
        }
        let Some(live) = self.bench.recording.live.as_ref() else {
            return;
        };
        let min = power_reserve::no_beat_stop_min(self.no_beat_stop_min);
        let now = live.duration_s();
        self.bench.no_beat.over(live.floors());
        let Some(last) = self.bench.no_beat.due(
            live.beats(),
            live.bph(),
            (now, f64::from(min) * 60.0),
            self.bench.session.resumed_s(),
        ) else {
            return;
        };
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .and_then(|d| power_reserve::ago_words(d.as_secs_f64(), now - last));
        self.stop_listening();
        let said = power_reserve::no_beat_stop_text(since.as_deref(), min);
        self.info_msg(said);
        self.bench.stopped_why = self.message.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beats `step` apart from `from` to `to`, audio seconds.
    fn beats(from: f64, to: f64, step: f64) -> Vec<Beat> {
        let n = ((to - from) / step).round() as i64;
        (0..n)
            .map(|i| Beat {
                index: i,
                time: from + i as f64 * step,
                quality: 1.0,
            })
            .collect()
    }

    /// Read every second of sound from `from` to `to`; the first second
    /// it is due.
    fn due_from(
        w: &mut Watch,
        b: &[Beat],
        lock: Option<u32>,
        from: f64,
        to: f64,
        after: f64,
    ) -> Option<f64> {
        let mut s = from;
        while s <= to {
            if w.due(b, lock, (s, after), None).is_some() {
                return Some(s);
            }
            s += 1.0;
        }
        None
    }

    /// At the 10 min it starts at, beats ending at t stop the take at
    /// t + 600 s, not at t + 599 s; at 60 min, an hour on.
    #[test]
    fn it_stops_ten_minutes_after_the_last_beat() {
        let step = 0.2;
        let b = beats(0.0, 300.0, step);
        let last = 300.0 - step;
        let ten = f64::from(power_reserve::NO_BEAT_STOP_DEFAULT_MIN) * 60.0;
        let mut w = Watch::default();
        assert_eq!(w.due(&b, Some(18_000), (300.0, ten), None), None);
        assert_eq!(
            Watch::default().due(&b, Some(18_000), (last + ten - 1.0, ten), None),
            None
        );
        assert_eq!(
            Watch::default().due(&b, Some(18_000), (last + ten, ten), None),
            Some(last)
        );
        let hour = 3600.0;
        assert_eq!(
            Watch::default().due(&b, Some(18_000), (last + ten, hour), None),
            None
        );
        assert_eq!(
            Watch::default().due(&b, Some(18_000), (last + hour, hour), None),
            Some(last)
        );
        // Read each second as the sound comes, it is due within a second
        // of t + 600 s.
        let at = due_from(&mut Watch::default(), &b, Some(18_000), 300.0, 2000.0, ten).unwrap();
        assert!(at >= last + ten && at < last + ten + 1.0, "{at}");
    }

    /// Beats that keep no time, as a microphone's own clicks give after the
    /// watch stops, are no watch (#4738).
    #[test]
    fn it_stops_though_beats_that_keep_no_time_go_on() {
        let mut b = beats(0.0, 1050.0, 0.2);
        for b in &mut b[1750..] {
            b.time += 0.08 * (((b.index * 37) % 64) as f64 / 64.0 - 0.5);
        }
        let due = |floors: Vec<f32>| {
            let mut w = Watch::default();
            w.over(&floors.into());
            w.due(&b, Some(18_000), (1050.0, 600.0), None)
        };
        let last = due(vec![1.0; 210]);
        assert!(last.is_some_and(|l| (l - 350.0).abs() < 5.0), "{last:?}");
        // Under a fan they may hide the watch (#4750).
        let fan = (0..210).map(|i| if i < 70 { 1.0 } else { 3.0 });
        assert_eq!(due(fan.collect()), None);
    }

    /// 15 min of sound with no beat from the start keeps listening.
    #[test]
    fn it_never_stops_before_a_first_beat() {
        let mut w = Watch::default();
        assert_eq!(due_from(&mut w, &[], None, 0.0, 900.0, 600.0), None);
    }

    /// Auto letting go of its lock as the watch stops doesn't read the
    /// beats afresh at another rate and lose them: the rate held stays.
    #[test]
    fn a_lock_let_go_keeps_the_rate_held() {
        let step = 0.2;
        let b = beats(0.0, 300.0, step);
        let last = 300.0 - step;
        let mut w = Watch::default();
        assert_eq!(w.due(&b, Some(18_000), (300.0, 600.0), None), None);
        let at = due_from(&mut w, &b, None, 303.0, 2000.0, 600.0);
        assert!(at.is_some_and(|a| a >= last + 600.0), "{at:?}");
    }
}
