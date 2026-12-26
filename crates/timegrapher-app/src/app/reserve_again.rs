//! An ended Power Reserve Test's run read again where what it was read on
//! is changed after it ended: a lift angle or a mask on its beats, a beat
//! rate or an escapement once the take just stopped is read again at it, so
//! its table agrees with the cards (#4058). A save writes what the table
//! says then. So is one whose take is on another clock once stopped than it
//! was heard on (#4534). Of an opened take only the hours are read again, for
//! a lift angle or a mask, or where the take was moved to a watch with another
//! lift angle or escapement (#4289) or saved with other masks since (#4342),
//! or its hours were read with no clock known (#4534), and nothing is written.

use super::*;
use crate::reserve::ReadOn;

impl TimegrapherApp {
    /// What the pane's run would be read on now.
    pub(super) fn reserve_reads_on(&self) -> ReadOn {
        let take = &self.bench.take;
        ReadOn {
            lift_deg: take.lift_deg,
            bph: take.bph,
            // The engine's, which follows a pick on the next frame.
            escapement: (self.bench.recording.live.as_ref())
                .map(|l| l.config().analysis.amplitude.escapement)
                .unwrap_or_default(),
            masked: take.masked.clone(),
            clock_ppm: match self.reserve_heard_clock() {
                Some(heard) => Some(heard).filter(|f| f.corrects()).map(|f| f.ppm),
                None => self.take_rate_ppm(),
            },
        }
    }

    /// Whether an ended run's hours go on the clock of the take's cards: an
    /// opened take's, or one just stopped once its own clock is read, from
    /// the whole take or, over an hour long, from its clock log alone.
    /// Listening on, they stay on the clock they were read on.
    pub(super) fn reserve_on_cards_clock(&self) -> bool {
        self.bench.take.take_breaks.is_some()
            || self.stopped_take().is_some()
            || self.stopped_clock_read()
    }

    /// Whether the pane's ended run was read on something else than now, or
    /// its hours were left out on opening ([`reserve::Test::hours_due`]),
    /// and there are beats to read it from: a take being read again at
    /// another beat rate has none yet.
    pub(super) fn reserve_outdated(&self) -> bool {
        let t = (self.bench.test.reserve.as_ref())
            .filter(|t| !t.running() && self.reserve_is_test())
            .and_then(|t| Some((t.hours_due, t.read_on.as_ref()?)));
        let live = self.bench.recording.live.as_ref();
        let other = |on: &ReadOn| {
            let mut now = self.reserve_reads_on();
            if !self.reserve_on_cards_clock() {
                now.clock_ppm = on.clock_ppm;
            }
            *on != now
        };
        t.is_some_and(|(due, on)| due || other(on)) && live.is_some_and(|l| !l.beats().is_empty())
    }

    /// Whether the run waits for the take just stopped to be read again at
    /// the beat rate set since (#4087).
    pub(super) fn run_waits(&self) -> bool {
        let read_on = (self.bench.test.reserve.as_ref())
            .filter(|t| !t.running() && self.bench.session.recorder.is_some())
            .and_then(|t| t.read_on.as_ref());
        read_on.is_some_and(|on| on.bph != self.bench.take.bph)
            && (self.stop_read_to_come() || self.reserve_outdated())
    }

    /// Whether the take on show, saved at that beat rate, lacks its run
    /// until then, and the user hasn't said not to wait.
    pub(super) fn saved_run_waits(&self) -> bool {
        let saved = self.bench.session.saved_settings();
        saved.is_some_and(|s| s.bph == self.bench.take.bph)
            && !self.bench.keeping.no_wait
            && self.run_waits()
    }

    /// A quit that can't ask (on macOS, Cmd+Q) waits for that run here. One
    /// whose folder is being moved isn't waited for.
    pub(super) fn wait_for_run(&mut self) {
        while self.saved_run_waits() && !self.stop_read_held() {
            std::thread::sleep(Duration::from_millis(20));
            self.poll_stop_read();
            self.reserve_follows();
        }
    }

    /// Before the ended run is read again: an opened one is taken to be read
    /// on the settings its take opened with, but for the lift angle, the
    /// escapement and the masks it says it was read at (#4289, #4342) and a
    /// clock its hours say wasn't known (#4534), and one heard here at another
    /// beat rate is another run, its first and last beat found again.
    pub(super) fn reserve_follows(&mut self) {
        let now = self.reserve_reads_on();
        let opened = self.bench.recording.live.is_some() && self.bench.recording.batch.is_none();
        if let Some(t) = self.bench.test.reserve.as_mut() {
            if !t.running() && t.read_on.is_none() && opened {
                let mut on = now.clone();
                let other = t.results.as_ref().and_then(|r| {
                    let at = r.read_at.as_ref()?;
                    (!r.reads_same(at, &on.read_at())).then(|| at.clone())
                });
                if let Some(at) = other {
                    (on.lift_deg, on.escapement) = (at.lift_deg, at.escapement);
                    on.masked = at.masked;
                }
                if t.results.as_ref().is_some_and(|r| r.on_card_clock()) {
                    on.clock_ppm = None;
                }
                t.kept_on = Some(on.clone());
                t.read_on = Some(on);
            }
        }
        if !self.reserve_outdated() || self.bench.session.recorder.is_none() {
            return;
        }
        let (Some(t), Some(live)) = (
            self.bench.test.reserve.as_mut(),
            self.bench.recording.live.as_ref(),
        ) else {
            return;
        };
        if t.read_on.as_ref().is_some_and(|on| on.bph != now.bph) {
            let bph = live.bph();
            t.read_at(live.beats(), bph, live.lost());
            self.read_reserve();
            if let Some(t) = self.bench.test.reserve.as_mut() {
                t.new_run = true;
            }
            self.reserve_read_again();
        }
    }

    /// The run on show follows what it rests on at once, for a save.
    pub(super) fn reserve_read_now(&mut self) {
        self.reserve_follows();
        if let Some(r) = self.old_hours_reader().and_then(|read| read()) {
            self.old_hours_read(r);
        }
    }

    /// The run was read again: written into the take that is saved with
    /// what it was read on, and over the run so far beside the sound. Any
    /// other change waits for a save, as the take's settings do; a run
    /// found at a beat rate already saved doesn't wait for one.
    pub(super) fn reserve_read_again(&mut self) {
        if self.bench.session.recorder.is_none() {
            return;
        }
        self.keep_cycle_results();
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.owed = true;
        }
        self.reserve_write_owed();
    }

    /// Write a run read again into its take: at once, or as the save being
    /// written ends, which took the run before (Vernon 412 on #4069).
    pub(super) fn reserve_write_owed(&mut self) {
        if !self.bench.test.reserve.as_ref().is_some_and(|t| t.owed) {
            return;
        }
        let Some(take) = self.bench.session.saved_to().map(Path::to_path_buf) else {
            return;
        };
        if (self.bench.keeping.saving.as_ref()).is_some_and(|s| s.dest == take) {
            return;
        }
        if !self.metadata_unsaved() {
            self.write_reserve_into(take);
        } else if let Some(r) = self.run_as_saved() {
            self.write_run_into(take, r);
        }
    }

    /// A run found at the beat rate its take was saved with, its hours read
    /// on the other settings it was saved with too, whatever has been
    /// changed since (Felix 88 on #4114).
    fn run_as_saved(&self) -> Option<power_reserve::Results> {
        let t = (self.bench.test.reserve.as_ref()).filter(|t| t.new_run)?;
        let saved = self.bench.session.saved_settings()?;
        let mut live = self.bench.recording.live.clone()?;
        if saved.bph != t.read_on.as_ref()?.bph {
            return None;
        }
        live.set_lift(saved.lift_deg);
        live.set_masked(&saved.masked);
        let (log, fit, breaks) = self.reserve_inputs_of(&live)?;
        let mut r = t.results.clone()?;
        r.read_hours(&power_reserve::Sound {
            log: &log,
            clock: fit.as_ref(),
            breaks: &breaks,
            masked: &saved.masked,
        });
        Some(r)
    }
}
