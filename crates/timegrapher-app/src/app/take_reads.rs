//! The readings of a whole take that rest on its masks, clock and
//! settings: the whole take beside the cards, the Positions Test table
//! and the charts' run of readings. Each is read at once where a caller
//! needs it now, and in the background for the window, so that a mask
//! on a take of many hours never holds the window while they are read
//! again (#978).

use super::*;
use timegrapher_core::power_reserve::cycle;

#[path = "stop_read.rs"]
mod stop_read;

/// How often the Positions Test table is read again while listening.
const FREE_TABLE_STEP_S: f64 = 1.0;

/// A reading under way in the background, and what it is read from.
pub(super) struct Job<K, T> {
    pub(super) key: K,
    pub(super) asked: std::time::Instant,
    rx: std::sync::mpsc::Receiver<T>,
    /// Held while the reading is wanted: one let go before its turn is
    /// never read.
    _wanted: std::sync::Arc<()>,
}

/// A reading for the background thread.
type Task = Box<dyn FnOnce() + Send>;

/// The one thread the take's readings are read on, one after another,
/// in the order asked for: the charts first. One thread, not one each,
/// leaves the other cores to the window's drawing (#978).
fn reader() -> Option<&'static std::sync::mpsc::Sender<Task>> {
    static READER: std::sync::OnceLock<Option<std::sync::mpsc::Sender<Task>>> =
        std::sync::OnceLock::new();
    READER
        .get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel::<Task>();
            let spawned = std::thread::Builder::new()
                .name("take readings".into())
                .spawn(move || {
                    for task in rx {
                        // A reading that panics loses its answer, not the
                        // thread.
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task));
                    }
                });
            spawned.ok().map(|_| tx)
        })
        .as_ref()
}

impl<K, T: Send + 'static> Job<K, T> {
    /// Read `read` on the background thread, after those asked for
    /// before; the window is drawn again when it is done.
    pub(super) fn start(
        key: K,
        ctx: &egui::Context,
        read: impl FnOnce() -> T + Send + 'static,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let wanted = std::sync::Arc::new(());
        let still = std::sync::Arc::downgrade(&wanted);
        let task: Task = Box::new(move || {
            if still.strong_count() > 0 {
                let _ = tx.send(read());
                ctx.request_repaint();
            }
        });
        // With no thread to read on, it is read on one of its own.
        let unsent = match reader() {
            Some(r) => r.send(task).err().map(|e| e.0),
            None => Some(task),
        };
        if let Some(task) = unsent {
            std::thread::spawn(task);
        }
        Job {
            key,
            asked: std::time::Instant::now(),
            rx,
            _wanted: wanted,
        }
    }

    /// What it read, once it is done; `Err(true)` while it runs, and
    /// `Err(false)` when it ended with nothing.
    pub(super) fn done(&self) -> Result<T, bool> {
        match self.rx.try_recv() {
            Ok(t) => Ok(t),
            Err(TryRecvError::Empty) => Err(true),
            Err(TryRecvError::Disconnected) => Err(false),
        }
    }
}

/// The readings of a take on show being read in the background.
#[derive(Default)]
pub(super) struct Background {
    /// The charts' run of readings.
    /// The charts' run, and how much sound it was read on.
    pub(super) trend: Option<Job<TrendKey, (Vec<TrendPoint>, f64)>>,
    /// A long take's run for the Power reserve pane, once it is wanted:
    /// `Some(None)` until its reading starts (#1014).
    pub(super) reserve: Option<Option<Job<Revision, Option<reserve::Test>>>>,
    /// While listening, a long take's run so far being read, and what it
    /// is read from.
    pub(super) reserve_live: Option<Job<Revision, Option<reserve::Test>>>,
    /// The take's second the run so far was last asked for at.
    pub(super) reserve_live_s: f64,
    /// What the run on show from a long take was read from, so it is
    /// read again when the take, its masks or its settings change after
    /// it came (#1644).
    pub(super) reserve_of: Option<Revision>,
    /// An opened old run's hours being read again (#3430).
    pub(super) old_hours: Option<Job<Revision, Option<power_reserve::Results>>>,
    /// The window's last pass that drew a Steadiness pane, and an STFT or
    /// Wavelet one: the tests, and their maps, are read only while one is
    /// shown; an Isochronism pane alone reads the isochronism alone (#1830).
    pub(super) shown_pass: [Option<u64>; 2],
    /// The isochronism read alone, and what the readings rested on then.
    pub(super) isochronism: Option<(Revision, steady::IsochronismAlone)>,
    /// A finished guided test being read again from its saved take (#1958).
    pub(super) test_read: Option<super::test_read::TestRead>,
    /// An opened test's results being read again (#3696).
    pub(super) results_again: Option<super::results_again::ResultsAgain>,
    /// Those on show were read again on Auto, so at no rate set (#4225).
    pub(super) results_on_auto: bool,
    /// Those on show are the test's own, as its file has them, not read
    /// again from the sound there is now (#4336).
    pub(super) results_as_kept: bool,
    /// The test marks a take opened with, as they went on show: the marks
    /// on show are the take's while they are these (#1957).
    pub(super) opened_marks: Option<super::test_read::OpenedMarks>,
    /// The take just stopped, read as opening its saved take reads it
    /// (#2151).
    pub(super) stop_read: Option<stop_read::StopRead>,
}

/// A Positions Test table being read in the background, and what from.
pub(super) type FreeJob = Job<FreeKey, (Option<guided::FreeTable>, core_session::KeptFits)>;

/// The whole take in one position, and the seconds it covers: the
/// stretch its reading read, less what that left out (core's
/// `Measurement::measured_s`), so a lead of stand noise the reading
/// leaves out is not counted in "over {span}" (#2177).
#[derive(Clone)]
pub(super) struct WholeTake {
    pub(super) m: timegrapher_core::session::Measurement,
    pub(super) span: f64,
}

/// A reading of the whole take, ready to run here or on a thread of its
/// own.
type WholeRead = Box<dyn FnOnce() -> Option<WholeTake> + Send>;

/// Listening for the beat rate a take was heard at, ready to run likewise.
type OtherRateListen = Box<dyn FnOnce() -> Option<u32> + Send>;

impl TimegrapherApp {
    /// The take in the position the watch is in now, once it is stopped:
    /// its settled stretches, at whatever length session reads, read as
    /// `timegrapher session` reads a recording (core
    /// `session::measure_masked`), the time between them masked, and the
    /// seconds they cover. A take opened from disk is read to its end, as
    /// session reads it; one just listened to, to its last reading with a
    /// watch heard. Read here and now when it is not kept, as the tests
    /// read it; the window reads it with [`Self::whole_take_shown`].
    #[cfg(test)]
    pub(super) fn whole_take(&self) -> Option<WholeTake> {
        if let Err(key) = self.whole_read()? {
            let w = self.whole_reader(&key)();
            *self.bench.results.whole_take.borrow_mut() = Some((key, w));
        }
        if let Some((key, listen)) = self.other_rate_wanted() {
            *self.bench.results.other_rate.borrow_mut() = Some((key, listen()));
        }
        self.whole_read()?.ok()?
    }

    /// [`Self::whole_take`] for the window: when it is not kept, read in
    /// the background and none until it comes.
    pub(super) fn whole_take_shown(&self, ctx: &egui::Context) -> Option<WholeTake> {
        // A take just listened to is read to its last reading with a
        // watch heard: once the charts are read on what is masked now.
        let opened = self.bench.take.take_breaks.is_some() || self.stopped_take().is_some();
        if !opened && !self.trend_current() {
            return None;
        }
        let key = match self.whole_read()? {
            Ok(w) => {
                self.listen_for_other_rate(ctx);
                return w;
            }
            Err(key) => key,
        };
        let mut job = self.bench.results.whole_job.borrow_mut();
        if job.as_ref().is_none_or(|j| j.key != key) {
            let read = self.whole_reader(&key);
            *job = Some(Job::start(key, ctx, read));
            return None;
        }
        let done = job.as_ref().map(Job::done)?;
        match done {
            Ok(w) => {
                let key = job.take().map(|j| j.key)?;
                *self.bench.results.whole_take.borrow_mut() = Some((key, w.clone()));
                w
            }
            Err(true) => None,
            Err(false) => {
                *job = None;
                None
            }
        }
    }

    /// Where an opened take's readings end once stopped: at the take's
    /// end, as `session` and the take's Watches row read it, not at its
    /// last beat (#2073), or before it where its session file stops reading
    /// its last position (#2975). The one rule for the whole take and the cards;
    /// none for a take not opened.
    pub(super) fn opened_end_s(&self) -> Option<f64> {
        if let Some(s) = self.stopped_take() {
            return Some(s.live.duration_s());
        }
        let live = self.bench.recording.live.as_ref()?;
        self.bench.take.take_breaks.is_some().then(|| {
            let read = self.bench.session.read_end(self.bench.take.position);
            live.duration_s().min(read)
        })
    }

    /// A stopped take's reading over `average` seconds (Norm on #2081):
    /// an opened take's at its end ([`Self::opened_end_s`]) as its whole
    /// reading gives it, where Average Over holds that whole stretch (core's
    /// `LiveReading::at_whole_end`, #2075); else, opened or just stopped, at
    /// the watch's last beat, never at a later point whose look-back still
    /// hears the watch over a quiet stand's hiss, or at a short return
    /// after it that is still finding the beat (core's
    /// `LiveAnalyzer::stopped_reading_at`, #2081, #2330); with no run of
    /// beats long enough for that, at its end, so both say one thing (#3698,
    /// Norm 262 on #3795). One still finding the beat
    /// there reads as the saved read of its own span (core's
    /// `LiveReading::read_as_saved`, Norm on #2311).
    pub(super) fn stopped_reading(&self, live: &LiveAnalyzer, average: f64) -> LiveReading {
        // Just stopped: the take as its saved take opens (#2151).
        let stopped = self.stopped_take();
        let live = stopped.map_or(live, |s| &s.live);
        if let (Some(end), Some(Ok(Some(w)))) = (self.opened_end_s(), self.whole_read()) {
            if LiveReading::may_be_whole(&w.m, end, average) {
                let r = live.reading_at(end, average).at_whole_end(&w.m, average);
                if r.whole_take {
                    return r;
                }
            }
        }
        let (at, r) = live.stopped_reading_at(average).unwrap_or_else(|| {
            let end = live.duration_s();
            (end, live.reading_at(end, average))
        });
        // Never in the sound after an opened take stops being read.
        let (at, r) = match self.opened_end_s() {
            Some(end) if at > end => (end, live.reading_at(end, average)),
            _ => (at, r),
        };
        self.found_as_saved(r, at, average)
    }

    /// A stopped take's reading `r` at `at`, the saved sound's time: still
    /// finding the beat, a wait the stopped take can't end, as the saved
    /// read of its own span gives it (Norm on #2311); else as it is.
    /// Under 10 s heard there are no figures to read, and that read fits
    /// no beat, so it keeps the beats it heard: "Under 10 s Heard" from
    /// the first beat after a break, never "No Beats Heard" over beats
    /// (Walter 274, Hugh 210 on #3332).
    pub(super) fn found_as_saved(&self, r: LiveReading, at: f64, average: f64) -> LiveReading {
        let r = heard_under_ten(r);
        match r.finding_beat.then(|| self.own_span_read(at - average, at)) {
            Some(Some(own)) => r.read_as_saved(&own, average),
            _ => r,
        }
    }

    /// What the whole reading on show is of, in words, as a take's row
    /// names it (`watches::whole_named`): the position on show where the
    /// take reads more than one, as its row counts them (a stretch that is
    /// the watch being handled is not one, #1980).
    pub(super) fn whole_named(&self) -> String {
        let read = self
            .bench
            .session
            .positions_read(self.bench.take.position)
            .len();
        crate::watches::whole_named(
            Some(self.bench.take.position.core()),
            read,
            self.position_names,
        )
    }

    /// The whole take as kept (`Ok`), or what it is to be read from
    /// (`Err`); none while listening or with nothing to read.
    pub(super) fn whole_read(&self) -> Option<Result<Option<WholeTake>, WholeKey>> {
        let key = self.whole_key()?;
        if let Some((k, w)) = self.bench.results.whole_take.borrow().as_ref() {
            if *k == key {
                let mut w = w.clone();
                if let Some(w) = w.as_mut() {
                    if let Some(heard) = self.other_rate_heard(&key, w) {
                        let c = Caveat::SetRateDisagrees { heard };
                        timegrapher_core::measure::add(&mut w.m.caveats, c);
                    }
                }
                return Some(Ok(w));
            }
        }
        Some(Err(key))
    }

    /// A cycled run's turns and settlings, in the time its whole take is
    /// read in: the sound's own for one just stopped.
    fn whole_turns(&self) -> Vec<(f64, f64)> {
        match self.stopped_take() {
            Some(_) => self.cycle_settles_kept(),
            None => self.cycle_settles(f64::MAX),
        }
    }

    /// What the whole take is read from (see [`Self::whole_read`]): none
    /// for a run whose results can't be read, several positions in one
    /// (Norm 268).
    fn whole_key(&self) -> Option<WholeKey> {
        if self.running() || self.bench.test.reserve_unread {
            return None;
        }
        let stopped = self.stopped_take();
        let live = self.engine_read()?;
        let end = self
            .opened_end_s()
            .unwrap_or_else(|| self.last_heard_s().min(live.duration_s()));
        // The stopped take read as saved is in the saved sound's time.
        let in_take = |t: f64| match stopped {
            Some(_) => self.bench.session.audio_of(t).unwrap_or(t),
            None => t,
        };
        let within = |spans: Vec<(f64, f64)>| -> Vec<(f64, f64)> {
            (spans.into_iter())
                .map(|(a, b)| (in_take(a), in_take(b)))
                .map(|(a, b)| (a.max(0.0), b.min(end)))
                .filter(|(a, b)| a < b)
                .collect()
        };
        let every = stretches_in(&self.bench.session, self.bench.take.position);
        let mut read = within(every.iter().map(|s| (s.1, s.2)).collect());
        read.sort_by(|a, b| a.0.total_cmp(&b.0));
        let key = WholeKey {
            beats: live.beats().len(),
            // A cycled run is one stretch, its turns and settlings inside
            // it: read as the stretches between them, as a watch moved by
            // hand is. Only cut there, a first position too short for two
            // clean windows was left out as noise before the watch (#3969).
            spans: timegrapher_core::live::spans_outside(
                &within(self.current_spans()),
                &self.whole_turns(),
                end,
            ),
            read,
            masked: stopped.map_or_else(|| self.bench.take.masked.clone(), |s| s.masked().to_vec()),
            rev: self.bench.take.rev,
            stopped: stopped.is_some(),
        };
        Some(key)
    }

    /// What the beat rate heard is listened for in, for the whole reading
    /// `w` of `key`: where it hears no watch at a rate set, unless core says
    /// not to ask (`take::no_other_rate_asked`). None where no sound is kept.
    fn other_rate_key(&self, key: &WholeKey, w: &WholeTake) -> Option<OtherRateKey> {
        if w.m.watch_heard || timegrapher_core::take::no_other_rate_asked(&w.m) {
            return None;
        }
        let (files, live) = match (self.stopped_take(), &self.bench.session.recorder) {
            (Some(s), Some(r)) => (r.segment_paths(), Some(&s.live)),
            _ => (self.opened_files(), self.bench.recording.live.as_ref()),
        };
        let a = &live?.config().analysis;
        Some(OtherRateKey {
            files: Some(files).filter(|f| !f.is_empty())?,
            spans: key.spans.clone(),
            masked: key.masked.clone(),
            bph: a.bph?,
            usb_whine: a.usb_whine,
        })
    }

    /// The beat rate the take was heard at instead of the one set, once
    /// listened for ([`Self::other_rate_wanted`]).
    fn other_rate_heard(&self, key: &WholeKey, w: &WholeTake) -> Option<u32> {
        let want = self.other_rate_key(key, w)?;
        let kept = self.bench.results.other_rate.borrow();
        kept.as_ref().filter(|(k, _)| *k == want)?.1
    }

    /// The beat rate heard still to be listened for in the take on show,
    /// where its whole reading hears no watch at the one set: by the rule
    /// the command line reads the take with (core's
    /// `take::heard_at_other_rate`, #3566), a few seconds' work.
    pub(super) fn other_rate_wanted(&self) -> Option<(OtherRateKey, OtherRateListen)> {
        let whole = self.bench.results.whole_take.borrow();
        let (key, w) = whole
            .as_ref()
            .filter(|(k, _)| Some(k) == self.whole_key().as_ref())?;
        let want = self.other_rate_key(key, w.as_ref()?)?;
        if (self.bench.results.other_rate.borrow().as_ref()).is_some_and(|(k, _)| *k == want) {
            return None;
        }
        let k = want.clone();
        Some((want, Box::new(move || listen_for_rate(k))))
    }

    /// Listen for it in the background, for the window, and take in what
    /// was heard.
    fn listen_for_other_rate(&self, ctx: &egui::Context) {
        let mut job = self.bench.results.other_rate_job.borrow_mut();
        let Some((key, listen)) = self.other_rate_wanted() else {
            *job = None;
            return;
        };
        match job.as_ref().filter(|j| j.key == key).map(Job::done) {
            Some(Err(true)) => {}
            Some(done) => {
                *job = None;
                *self.bench.results.other_rate.borrow_mut() = Some((key, done.ok().flatten()));
            }
            None => *job = Some(Job::start(key, ctx, listen)),
        }
    }

    /// The saved read of the whole take's stretches from `from` to `to` s,
    /// read here and kept: a stopped card's own span, while live still
    /// finds the beat there (core's `LiveReading::read_as_saved`).
    pub(super) fn own_span_read(
        &self,
        from: f64,
        to: f64,
    ) -> Option<timegrapher_core::session::Measurement> {
        let mut key = self.whole_key()?;
        key.spans = (key.spans.iter())
            .map(|&(a, b)| (a.max(from), b.min(to)))
            .filter(|(a, b)| a < b)
            .collect();
        let kept = self.bench.results.own_span.borrow();
        if let Some((_, w)) = kept.as_ref().filter(|(k, _)| *k == key) {
            return w.as_ref().map(|w| w.m.clone());
        }
        drop(kept);
        let w = self.whole_reader(&key)();
        let m = w.as_ref().map(|w| w.m.clone());
        *self.bench.results.own_span.borrow_mut() = Some((key, w));
        m
    }

    /// The reading of the whole take over the stretches of `key` (see
    /// [`Self::whole_read`]), with what it reads copied in, ready to run
    /// here or in the background. As its row in the take's table, it
    /// borrows its noise from every position's stretches, and keeps the
    /// cut at its start where another position came before.
    fn whole_reader(&self, key: &WholeKey) -> WholeRead {
        let (spans, every) = (key.spans.clone(), key.read.clone());
        // Its own stretches, and the others before and after them: what is
        // between its own is left out whole.
        let mut cut = spans.clone();
        if let (Some(&(from, _)), Some(&(_, to))) = (spans.first(), spans.last()) {
            cut.extend(every.iter().filter(|s| s.1 <= from || s.0 >= to));
        }
        let turns = self.whole_turns();
        let heard =
            |live: &LiveAnalyzer, masked: &[(f64, f64)]| log_over(live, masked, &turns, cut);
        let ppm = self.bench.recording.clock.as_ref().map(|c| c.ppm);
        let lift_known = self.lift_known();
        let bph_set = (self.stopped_take().map(|s| &s.live))
            .or(self.bench.recording.live.as_ref())
            .and_then(|l| l.config().analysis.bph);
        // Just stopped: the take as its saved take opens (#2151).
        let (opened, log, masks, take_clock, take_breaks, unlisted) = match self.stopped_take() {
            Some(s) => (
                true,
                heard(&s.live, s.masked()),
                s.masked().to_vec(),
                s.clock.clone(),
                Some(s.breaks.clone()),
                s.unlisted,
            ),
            None => (
                self.bench.take.take_breaks.is_some(),
                (self.bench.recording.live.as_ref())
                    .and_then(|l| heard(l, &self.bench.take.masked)),
                self.bench.take.masked.clone(),
                self.bench.take.take_clock.clone(),
                self.bench.take.take_breaks.clone(),
                self.bench.take.take_unlisted,
            ),
        };
        let recordings = self.bench.take.recordings.clone();
        let read = move || {
            spans.first()?;
            let log = log?;
            let clock = reading_clock(take_clock.as_ref(), opened, ppm, log.duration_s);
            let breaks = steady::reading_breaks(take_breaks.unwrap_or_default(), &log);
            // The time between the stretches, another position or its
            // settling, is left out as a mask is (core's rule).
            let own = timegrapher_core::session::in_own_recordings(
                &recordings,
                &spans,
                &breaks,
                &masks,
                &every,
            );
            let mut m = timegrapher_core::session::measure_together(
                &log,
                clock.as_ref(),
                &own.breaks,
                &own.masked,
                (&spans, &own.read),
            )?;
            m.take_doubts(lift_known, unlisted);
            // On Auto, a lock off every standard rate gives no rate in s/d,
            // as a saved take's reading and `analyze` give none (#2327).
            m.judge_lock(bph_set, &log);
            let span = m.measured_s();
            Some(WholeTake { m, span })
        };
        Box::new(read)
    }

    /// The Positions Test table of the take on show or under way, when no
    /// guided test is: each position's settled stretches read by core
    /// `session::take_tables`. While listening it is read afresh every
    /// second, in the background, the last table showing until the next is
    /// ready; a take on show is read at once, as the tests read it. The
    /// window reads it with [`Self::free_table_shown`].
    #[cfg(test)]
    pub(super) fn free_table(&self, ctx: &egui::Context) -> Option<guided::FreeTable> {
        if let Some(kind) = self.opened_unmeasured() {
            return (kind == guided::Kind::Positions).then(guided::FreeTable::default);
        }
        let t = self.table_of(ctx, self.free_stretches(), false)?;
        Some(self.with_ended_in_settle(t))
    }

    /// [`Self::free_table`] for the window: a take on show's is read in
    /// the background when it is not kept, and none until it comes.
    pub(super) fn free_table_shown(&self, ctx: &egui::Context) -> Option<guided::FreeTable> {
        if let Some(kind) = self.opened_unmeasured() {
            return (kind == guided::Kind::Positions).then(guided::FreeTable::default);
        }
        let t = self.table_of(ctx, self.free_stretches(), true)?;
        Some(self.with_ended_in_settle(t))
    }

    /// The take's stretches that ended within their Settle
    /// ([`crate::session::Session::ended_in_settle`]): while listening,
    /// those the watch was moved on from; once stopped, also one the take
    /// stopped in, at the end of its sound.
    pub(super) fn ended_in_settle(&self) -> Vec<(f64, f64, Position)> {
        self.bench
            .session
            .ended_in_settle(self.bench.take.position, self.stopped_at())
    }

    /// Once stopped, the end of the take's sound.
    fn stopped_at(&self) -> Option<f64> {
        (!self.running()).then(|| {
            let sound = self
                .bench
                .recording
                .live
                .as_ref()
                .map_or(0.0, |l| l.duration_s());
            self.latest_s().max(sound)
        })
    }

    /// [`Self::ended_in_settle`] for the tables: of a run turned through
    /// positions on a stand, its visits' (core [`cycle::ended_in_settle`]),
    /// as its session names only the first position.
    fn rows_ended_in_settle(&self) -> Vec<(f64, f64, core_session::Position)> {
        match self.reserve_visits() {
            Some(visits) => cycle::ended_in_settle(visits, self.stopped_at())
                .into_iter()
                .map(|(p, a, b)| (a, b, p))
                .collect(),
            None => (self.ended_in_settle().into_iter())
                .map(|(a, b, p)| (a, b, p.core()))
                .collect(),
        }
    }

    /// `t` with each position marked whose every stretch ended within its
    /// Settle saying so ([`guided::mark_ended_in_settle`], Hugh 102 on
    /// #2159).
    fn with_ended_in_settle(&self, mut t: guided::FreeTable) -> guided::FreeTable {
        let ended: Vec<(f64, f64, String)> = self
            .rows_ended_in_settle()
            .into_iter()
            .map(|(a, b, p)| (a, b, guided::position_label(p)))
            .collect();
        guided::mark_ended_in_settle(&mut t, &ended, self.settle_shown());
        t
    }

    /// The positions of the take's table `t` marked with no reading, and
    /// core's reason for each.
    pub(super) fn marked_unread(&self, t: &guided::FreeTable) -> guided::WhyUnread {
        let (stretches, _) = self.as_read(self.free_stretches()).unwrap_or_default();
        let marked = stretches.into_iter().map(|s| (s.0, None));
        let settled = Some(timegrapher_core::take::ENDED_IN_SETTLE.to_string());
        let ended = (self.rows_ended_in_settle().into_iter()).map(|e| (e.2, settled.clone()));
        let mut out = guided::WhyUnread::new();
        for (p, why) in marked.chain(ended) {
            if !t.reads(p) && !out.iter().any(|l| l.0 == p) {
                out.push((p, why.unwrap_or_else(|| t.why_unread(p))));
            }
        }
        out
    }

    /// The take's marks beyond the table `t` on show, for This Take and
    /// the Dynamic Poise table with no test on the Bench (#2966): the
    /// position settling now with the seconds left, the stretches that
    /// ended within their Settle, and the Settle.
    pub(super) fn free_marks(&self, t: &guided::FreeTable) -> guided::FreeMarks {
        guided::FreeMarks {
            settling: self.row_settle(t),
            uncounted: self.settle_uncounted(),
            ended: self.rows_ended_in_settle(),
            settle_s: self.settle_shown(),
            stand_notes: self.bench.take.stand_notes.clone(),
            opened_test: self.opened_test(),
        }
    }

    /// Whether a settle isn't counted down yet: the stand is held by the
    /// E-STOP, or the card's still turns the watch.
    fn settle_uncounted(&self) -> bool {
        let test = &self.bench.test;
        test.e_stop_from.is_some() || test.card_turn.is_some()
    }

    /// The position the watch settles in while listening with no guided
    /// test, and the seconds left as the cards count them
    /// ([`Self::settle_count`]). Over, it says the settle's last second
    /// while the position has no time in the table `t` on show and `t` was
    /// read no later than the settle's end, so the row never says "Not
    /// marked" while the next table is read (#2966). None stopped or
    /// opened, and in a guided test, whose rows say their own phase.
    fn row_settle(&self, t: &guided::FreeTable) -> Option<(core_session::Position, f64)> {
        if !self.running() || self.bench.test.guided.is_some() {
            return None;
        }
        let p = self.shown_position().core();
        let visits = self.reserve_visits();
        // While a stand turns a run's watch, or after a turn that failed,
        // it is in no position: no row settles (#3484).
        let open = |v: &[timegrapher_core::power_reserve::Visit]| {
            v.last().is_some_and(|v| v.to_s.is_none())
        };
        if visits.is_some_and(|v| !open(v)) || self.cycle_turning().is_some() {
            return None;
        }
        // A visit the E-STOP holds stands as the press left it (Walter 294).
        let held = visits.and(self.bench.test.e_stop_from);
        if let Some(left) = self.settle_count().filter(|_| held.is_none()) {
            // Held, or the stand turning, the whole Settle is to come: no
            // count that starts again and again (#3460).
            let whole = self
                .settle_uncounted()
                .then(|| self.bench.session.settle_len());
            return Some((p, whole.unwrap_or(left)));
        }
        let (from, to) = match visits {
            // The visit the stand holds the watch in now.
            Some(visits) => {
                let v = visits.last().filter(|v| v.to_s.is_none())?;
                let left = v.measure_from_s - held.unwrap_or(self.heard_s());
                if left > 0.0 {
                    return Some((p, left));
                }
                (v.from_s, v.measure_from_s)
            }
            None => *self.bench.session.settles().last()?,
        };
        // The settle was of this stretch: no move since it began.
        let ours = self
            .bench
            .session
            .stretches()
            .last()
            .is_none_or(|s| s.0 <= from);
        let read_to = self
            .bench
            .results
            .free_table
            .borrow()
            .as_ref()
            .map(|(k, _)| k.beats as f64 * FREE_TABLE_STEP_S)?;
        let label = guided::position_label(p);
        let timed = t
            .rows
            .iter()
            .map(|r| (&r.0, r.1))
            .chain(t.extra.iter().map(|e| (&e.0, e.2)))
            .any(|(l, d)| *l == label && d > 0.0);
        (ours && read_to <= to && !timed).then_some((p, 1.0))
    }

    /// Whether a Positions Test table of the take on show is being read
    /// in the background.
    pub(super) fn free_table_reading(&self) -> bool {
        !self.running() && self.bench.results.free_job.borrow().is_some()
    }

    /// Each position's settled stretches: a run's turned through positions
    /// on a stand from its visits, as its session names only the first.
    pub(super) fn free_stretches(&self) -> Vec<(core_session::Position, f64, f64)> {
        if let Some(visits) = self.reserve_stretches() {
            return visits;
        }
        stretches_in(&self.bench.session, self.bench.take.position)
    }

    /// The guided test's figures for the position being measured, so far:
    /// its measuring up to now read as [`Self::free_table`] reads a
    /// position, every second. None until it has 10 s.
    pub(super) fn guided_live(&self, ctx: &egui::Context) -> Option<guided::FreeCell> {
        let t = self.bench.test.guided.as_ref()?;
        let now = self.bench.recording.live.as_ref()?.duration_s();
        let &(from, to) = t.measured(now).get(t.stretches().len())?;
        let p = core_session::Position::parse(t.position().code())?;
        let table = self.table_of(ctx, vec![(p, from, to)], false)?;
        let label = guided::position_label(p);
        let row = table.rows.into_iter().find(|r| r.0 == label)?;
        matches!(row.2, guided::FreeCell::Read(..)).then_some(row.2)
    }

    /// The take's own stretches (position, settled start and end) as its
    /// table reads them, in turn, and what is masked: for the Dynamic
    /// Poise dial's rest (core `poise_picture::rest_top_deg_heard`).
    pub(super) fn heard_as_read(&self) -> TakeSpans {
        let mut heard = self.free_stretches();
        heard.sort_by(|a, b| a.1.total_cmp(&b.1));
        self.as_read(heard).unwrap_or_default()
    }

    /// Where the take's table reads to: while listening, the last whole
    /// step; a take on show, the end of its sound, as `timegrapher
    /// session` reads its last position.
    fn read_end(&self, live: &LiveAnalyzer) -> f64 {
        let latest = self.latest_s();
        if self.running() {
            (latest / FREE_TABLE_STEP_S).floor() * FREE_TABLE_STEP_S
        } else {
            latest.max(live.duration_s())
        }
    }

    /// `stretches` cut where the table reads to, and the take's masked
    /// spans, what the E-STOP holds now and the time in a position not known
    /// yet among them, as the engine masks them ([`Self::mask_engine`]);
    /// none with no take.
    fn as_read(&self, stretches: Vec<(core_session::Position, f64, f64)>) -> Option<TakeSpans> {
        self.as_read_with(stretches, &self.bench.take.masked)
    }

    /// How long each stretch of the take on show was read as its session
    /// file has it, with no change since that isn't saved: what `rows`,
    /// results read from the file, were measured over (#4390). A stretch
    /// whose row has no figures is left out.
    pub(super) fn lengths_as_saved(&self, rows: &[guided::KeptRow]) -> Option<Vec<f64>> {
        let take = &self.bench.take;
        let (shown, under, ends) = take.opened_positions.clone()?;
        let mut saved = crate::session::Session::default();
        let now = super::take_io::load_positions(
            &mut saved,
            &shown.0,
            &shown.1,
            (under, ends),
            self.read_end(self.bench.recording.live.as_ref()?),
            take.position,
        );
        let (read, masked) =
            self.as_read_with(stretches_in(&saved, now), take.opened_masks.as_ref()?)?;
        // A position's stretches and its rows are both in the take's order.
        let row = |i: usize| {
            let p = read[i].0;
            let before = read[..i].iter().filter(|s| s.0 == p).count();
            let own = |r: &&guided::KeptRow| core_session::Position::parse(&r.position) == Some(p);
            rows.iter().filter(own).nth(before)
        };
        let lengths = (read.iter().enumerate())
            .filter(|&(i, _)| row(i).is_none_or(guided::KeptRow::has_figures))
            .map(|(_, s)| core_session::settled_s(&masked, s.1, s.2));
        Some(lengths.collect())
    }

    /// [`Self::as_read`] with `by_hand` masked by hand.
    fn as_read_with(
        &self,
        stretches: Vec<(core_session::Position, f64, f64)>,
        by_hand: &[(f64, f64)],
    ) -> Option<TakeSpans> {
        let live = self.bench.recording.live.as_ref()?;
        let end = self.read_end(live);
        let masked = core_session::masked_spans(
            &by_hand
                .iter()
                .copied()
                .chain(self.e_stop_masked())
                .chain(
                    self.not_known_open()
                        .map(|a| (a, end))
                        .filter(|s| s.0 < s.1),
                )
                .map(|(a, b)| [a, b])
                .collect::<Vec<_>>(),
        );
        // And those heard at another beat rate, another watch's (#3450),
        // and with no sound, so its seconds are those heard (#3735).
        let masked = core_session::with_holes(&masked, &self.other_rate());
        let masked = core_session::with_holes(&masked, live.lost());
        Some((clipped(stretches, end), masked))
    }

    /// A Positions Test table of `stretches` (position, start, end), each
    /// cut at the take's end so far: read afresh every second, in the
    /// background, while listening; for a take on show at once, or in the
    /// background with none until it comes when `later`.
    fn table_of(
        &self,
        ctx: &egui::Context,
        stretches: Vec<(core_session::Position, f64, f64)>,
        later: bool,
    ) -> Option<guided::FreeTable> {
        // Just stopped: the take's own beats and clock, as its file opens.
        let live = self.engine_shown()?;
        let running = self.running();
        let end = self.read_end(live);
        let (stretches, masked) = self.as_read(stretches)?;
        let beats = if running {
            (end / FREE_TABLE_STEP_S) as usize
        } else {
            live.beats().len()
        };
        let key = FreeKey {
            beats,
            stretches: stretches.clone(),
            masked: masked.clone(),
            rev: self.bench.take.rev,
        };
        let mut job = self.bench.results.free_job.borrow_mut();
        // A table being read on what the readings rested on before is let
        // go; so is one of a take on show read from anything else.
        if job
            .as_ref()
            .is_some_and(|j| j.key.rev != self.bench.take.rev || !running && j.key != key)
        {
            *job = None;
        }
        if let Some(done) = job.as_ref().map(Job::done) {
            match done {
                Ok((t, fits)) => {
                    let key = job.take().map(|j| j.key)?;
                    *self.bench.results.free_fits.borrow_mut() = fits;
                    *self.bench.results.free_table.borrow_mut() = Some((key, t));
                }
                Err(running) => {
                    if !running {
                        *job = None;
                    }
                }
            }
        }
        if let Some((k, t)) = self.bench.results.free_table.borrow().as_ref() {
            if *k == key || running && job.is_some() {
                return t.clone();
            }
        }
        if !running && job.is_some() {
            return None;
        }
        let (take_clock, opened, ppm) = (
            self.clock_shown().clone(),
            self.bench.take.take_breaks.clone(),
            self.bench.recording.clock.as_ref().map(|c| c.ppm),
        );
        let bph_set = live.config().analysis.bph;
        // Not for a cycled run, one entry, as `session` reads it (#3440).
        let ask = !running && self.reserve_visits().is_none();
        let folder = self.take_on_show().filter(|_| ask);
        let stream = timegrapher_core::stream::StreamConfig {
            analysis: live.config().analysis.clone(),
            ..Default::default()
        };
        let spans = stretches.iter().map(|s| (s.1, s.2)).collect();
        let log = log_over(live, &masked, &[], spans);
        let recordings = self.bench.take.recordings.clone();
        // Let go with a table no longer wanted, and all fitted afresh then.
        let fits = self.bench.results.free_fits.take();
        let read = move |log: BeatLog| {
            let clock = reading_clock(take_clock.as_ref(), opened.is_some(), ppm, log.duration_s);
            let breaks = steady::reading_breaks(opened.unwrap_or_default(), &log);
            let take = (&log, clock.as_ref(), &breaks[..], &masked[..]);
            let mut t = read_table_again(take, &recordings, &stretches, bph_set, &fits);
            if let Some(files) = folder.and_then(|f| timegrapher_core::take::sound_files(&[f]).ok())
            {
                name_rates_heard(&mut t, (&files, &stream), &masked, &stretches);
            }
            (Some(t), fits)
        };
        let shown = self
            .bench
            .results
            .free_table
            .borrow()
            .as_ref()
            .map(|(_, t)| t.clone());
        match (running, shown, log) {
            // Listening, with a table on show: read the next one in the
            // background and keep this one until it comes.
            (true, Some(shown), Some(log)) => {
                *job = Some(Job::start(key, ctx, move || read(log)));
                shown
            }
            // A take on show, for the window: none until it comes.
            (false, _, Some(log)) if later => {
                *job = Some(Job::start(key, ctx, move || read(log)));
                None
            }
            (_, _, log) => {
                let (t, fits) = log.map(read).unwrap_or_default();
                *self.bench.results.free_fits.borrow_mut() = fits;
                *self.bench.results.free_table.borrow_mut() = Some((key, t.clone()));
                t
            }
        }
    }

    /// For the window: the charts' run of readings read again when what
    /// it rests on changed, in the background, the run on show kept until
    /// the new one comes. While listening too: read here, a long take's
    /// 4,000 readings held the window and the listening (1.6 s at 4 h,
    /// #1825). The readings heard after the sound it was read on are on
    /// the new footing already and are kept after it. In a take's first
    /// minute each read as a file reads the whole of it afresh, so the run
    /// is read again on each: points of one read beside another's drew the
    /// lines jagged (Walter on #3718).
    pub(super) fn refresh_trend_shown(&mut self, ctx: &egui::Context) {
        let key = self.trend_now();
        let Some(live) = &self.bench.recording.live else {
            self.bench.results.bg.trend = None;
            self.refresh_trend();
            return;
        };
        let read_to = live.read_as_file_to();
        let reading = |j: &Job<_, _>| j.key == key;
        if self.bench.results.trend_key == key
            && self.bench.results.trend_read_to == read_to
            && !self.bench.results.bg.trend.as_ref().is_some_and(reading)
        {
            self.bench.results.bg.trend = None;
            return;
        }
        if self
            .bench
            .results
            .bg
            .trend
            .as_ref()
            .is_some_and(|j| j.key != key)
        {
            self.bench.results.bg.trend = None;
        }
        let Some(job) = &self.bench.results.bg.trend else {
            // The read alone, not the sound kept for the next one.
            let live = (self.engine_read()).map(|l| l.figures().unwrap_or(l).clone());
            let average_s = self.bench.take.average_s;
            self.bench.results.trend_read_to = read_to;
            self.bench.results.bg.trend = Some(Job::start(key, ctx, move || {
                live.map_or_else(
                    || (Vec::new(), 0.0),
                    |l| (l.trend(average_s), l.duration_s()),
                )
            }));
            return;
        };
        match job.done() {
            Ok((mut points, read_to)) => {
                self.bench.results.bg.trend = None;
                let first = self.bench.results.trend.is_empty();
                if self.running() {
                    let heard_since = self.bench.results.trend.iter().filter(|p| p.t > read_to);
                    points.extend(heard_since.copied());
                }
                self.put_trend(points);
                if first {
                    self.refit_opened();
                }
            }
            Err(true) => {}
            Err(false) => self.bench.results.bg.trend = None,
        }
    }

    /// How long the charts have been behind a change made by hand (a mask,
    /// a position, the lift angle, Average Over), their old curves on show
    /// until the new run is read. None for a clock measured while
    /// listening, the run read again at a stop, or before the first run (Hugh 211 on #3535).
    pub(super) fn charts_behind(&self) -> Option<std::time::Duration> {
        let job = self.bench.results.bg.trend.as_ref()?;
        let mut shown = self.bench.results.trend_key;
        (shown.rev.clock, shown.rev.opens) = (job.key.rev.clock, job.key.rev.opens);
        (shown != job.key && !self.bench.results.trend.is_empty()).then(|| job.asked.elapsed())
    }

    /// The Average Over the charts' run on show was read at: the one set,
    /// but while a new run is being read.
    pub(super) fn charted_average_s(&self) -> f64 {
        f64::from_bits(self.bench.results.trend_key.average)
    }

    /// The charts' run, read again from the engine just settled (#2210,
    /// Norm's ruling): each point pushed while listening carries the end of
    /// the newest finished read as a file, which a feed that caught up, or
    /// the queued sound fed at a pause, leaves far behind the sound heard.
    /// A run being read on the engine before it settled goes too: it would
    /// keep those points.
    pub(super) fn read_run_again(&mut self) {
        if self.bench.recording.live.is_some() {
            self.bench.results.bg.trend = None;
            self.bench.results.trend_key = self.bench.results.trend_key.unread();
        }
    }

    /// The readings a frame of the window reads in the background: the
    /// charts' run, then a long take's run for the Power reserve pane.
    pub(super) fn take_reads_shown(&mut self, ctx: &egui::Context) {
        self.refresh_trend_shown(ctx);
        self.long_reserve_shown(ctx);
        self.old_hours_shown(ctx);
    }

    /// The hours of a run kept before they were read over whole rounds,
    /// read again in the background once its take has opened and shown,
    /// never written into the take (#3430); and those of an ended test,
    /// where what they were read on has changed since (#4058).
    pub(super) fn old_hours_shown(&mut self, ctx: &egui::Context) {
        self.reserve_follows();
        let key = self.bench.take.rev;
        let Some(read) = self.old_hours_reader() else {
            self.bench.results.bg.old_hours = None;
            return;
        };
        match (self.bench.results.bg.old_hours.as_ref())
            .filter(|j| j.key == key)
            .map(Job::done)
        {
            Some(Ok(Some(r))) => self.old_hours_read(r),
            // Still being read, or it can't be: left out.
            Some(Ok(None) | Err(_)) => {}
            None => self.bench.results.bg.old_hours = Some(Job::start(key, ctx, read)),
        }
    }

    /// Show the run `r`, its hours read again, with room for its charts.
    pub(super) fn old_hours_read(&mut self, r: power_reserve::Results) {
        let h = reserve::run_h(&r.hours, false, self.bench.panes_view.reserve_series);
        let (outdated, read_on) = (self.reserve_outdated(), self.reserve_reads_on());
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.results = Some(r);
            t.read_on = Some(read_on);
            t.hours_due = false;
        }
        if outdated {
            self.reserve_read_again();
        }
        grow_row(
            &mut self.bench.panes_view.panes.tiles,
            Pane::PowerReserve,
            h,
        );
    }

    /// [`Self::reserve_from_long_take`] for the window, read in the
    /// background once a take has opened, so a take of many hours doesn't
    /// hold the window as it lands (#1014). It is read again if what it
    /// rests on changes before it comes, and again if it changes after
    /// (#1644), and let go when the pane gets a test of its own. While listening, the run so far is read once a
    /// minute ([`Self::long_reserve_listening`]), and once more where
    /// listening stops.
    fn long_reserve_shown(&mut self, ctx: &egui::Context) {
        if self.reserve_is_test() {
            self.bench.results.bg.reserve = None;
            self.bench.results.bg.reserve_live = None;
            self.bench.results.bg.reserve_of = None;
            return;
        }
        if self.running() {
            self.long_reserve_listening(ctx);
            return;
        }
        self.bench.results.bg.reserve_live = None;
        let key = self.bench.take.rev;
        if self.bench.results.bg.reserve.is_none()
            && self.bench.results.bg.reserve_of.is_some_and(|of| of != key)
        {
            self.bench.results.bg.reserve = Some(None);
        }
        let Some(wanted) = &self.bench.results.bg.reserve else {
            return;
        };
        match wanted.as_ref().filter(|j| j.key == key).map(Job::done) {
            Some(Ok(t)) => {
                self.bench.test.reserve = t;
                self.bench.results.bg.reserve = None;
                self.bench.results.bg.reserve_of = Some(key);
            }
            Some(Err(true)) => {}
            Some(Err(false)) => self.bench.results.bg.reserve = None,
            None => {
                self.bench.results.bg.reserve = self
                    .long_take_reader()
                    .map(|read| Some(Job::start(key, ctx, read)));
            }
        }
    }

    /// While listening, a take of [`power_reserve::LONG_TAKE_S`] or more
    /// that isn't a test fills the Power reserve pane as an opened one
    /// does, as the Positions Test pane fills while listening: its run so
    /// far, read in the background once a minute while the pane is shown,
    /// the last reading kept until the next comes and its settled hours
    /// not measured again ([`power_reserve::from_long_take_so_far`]). A take
    /// that goes into a second position leaves the pane as before a test.
    /// Where listening stops, it is read once more
    /// ([`Self::long_reserve_shown`]).
    fn long_reserve_listening(&mut self, ctx: &egui::Context) {
        self.bench.results.bg.reserve = Some(None);
        if let Some(job) = &self.bench.results.bg.reserve_live {
            match job.done() {
                Ok(t) => {
                    let first = self.bench.test.reserve.is_none() && t.is_some();
                    self.bench.results.bg.reserve_of = Some(job.key);
                    self.bench.test.reserve = t;
                    self.bench.results.bg.reserve_live = None;
                    // The pane, shown before its run was read, makes room.
                    if first {
                        self.grow_reserve_row();
                    }
                }
                Err(true) => return,
                Err(false) => self.bench.results.bg.reserve_live = None,
            }
        }
        if !pane_visible(&self.bench.panes_view.panes.tiles, Pane::PowerReserve) {
            return;
        }
        let now = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        if now < power_reserve::LONG_TAKE_S
            || (0.0..power_reserve::READ_AGAIN_S)
                .contains(&(now - self.bench.results.bg.reserve_live_s))
        {
            return;
        }
        self.bench.results.bg.reserve_live_s = now;
        // Read as a run so far: the take hasn't ended.
        self.bench.results.bg.reserve_live = self.long_take_reader().map(|read| {
            Job::start(self.bench.take.rev, ctx, move || {
                read().map(|mut t| {
                    t.results = t.results.map(power_reserve::Results::still_listening);
                    t.ending = t.results.as_ref().map(|r| r.ending);
                    t
                })
            })
        });
    }

    /// Whether a long take's run is being read for the first time while
    /// listening, or since what it rests on changed, with none to show.
    pub(super) fn first_reading_of_run(&self) -> bool {
        let bg = &self.bench.results.bg;
        bg.reserve_live.is_some()
            && self.bench.test.reserve.is_none()
            && bg.reserve_of != Some(self.bench.take.rev)
    }
}

/// Each position's settled stretches in `session`, the watch in `now`,
/// in the table's order: the six, then the upright stops between them,
/// for the Dynamic Poise pane (#1619). What the This Take table reads,
/// and Compare With reads of a take picked there (#1851).
pub(super) fn stretches_in(
    session: &crate::session::Session,
    now: Position,
) -> Vec<(core_session::Position, f64, f64)> {
    // Every other upright stop: the 45° ones.
    let between = Position::TEN.iter().filter(|p| !guided::ORDER.contains(p));
    guided::ORDER
        .iter()
        .chain(between)
        .map(|&p| (p, p.core()))
        .flat_map(|(p, sp)| {
            session
                .settled_spans(now, p)
                .into_iter()
                .map(move |(a, b)| (sp, a, b))
        })
        .collect()
}

/// A take's stretches (position, start, end, seconds) and its masked
/// spans.
pub(super) type TakeSpans = (Vec<(core_session::Position, f64, f64)>, Vec<(f64, f64)>);

/// `stretches`, each cut at the take's start and at `end`; one with
/// nothing left is left out.
pub(super) fn clipped(
    stretches: Vec<(core_session::Position, f64, f64)>,
    end: f64,
) -> Vec<(core_session::Position, f64, f64)> {
    stretches
        .into_iter()
        .map(|(p, a, b)| (p, a.max(0.0), b.min(end)))
        .filter(|s| s.1 < s.2)
        .collect()
}

/// Name in an opened take's table `t` the rate a position with no regular
/// beat was heard at instead, from the sound of each visit that is read,
/// as `session` names it (core `take::name_rate_heard`, #2844).
fn name_rates_heard(
    t: &mut guided::FreeTable,
    sound: (&[PathBuf], &timegrapher_core::stream::StreamConfig),
    masked: &[(f64, f64)],
    stretches: &[(core_session::Position, f64, f64)],
) {
    if stretches.len() < 2 {
        return;
    }
    for r in t.six.0.iter_mut().chain(&mut t.upright.0) {
        let mut own: Vec<(f64, f64)> = (stretches.iter())
            .filter(|s| s.0 == r.position)
            .map(|s| (s.1, s.2))
            .filter(|&(a, b)| {
                let held = core_session::settled_s(masked, a, b);
                core_session::holds_reading(held, core_session::POSITION_MIN_S)
            })
            .collect();
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        timegrapher_core::take::name_rate_heard(&mut r.measurement, r.bph, sound, &own, masked);
    }
}

/// The log a take's positions are read from, over the stretches `spans`:
/// `live`'s with the stretches `masked` by hand left out and its settlings
/// kept, as `session` reads a recording. With a settling culled, a lone
/// stop had too little sound round it to read its ± from (#3775). `turns`,
/// a cycled run's turns and settlings read over as one stretch, are left
/// out too, their cuts kept. The cuts
/// the app adds (a settling's end, a move, a mask's ends) at the reading's
/// or a mask's edges change nothing it reads, and session has none there
/// (#682).
pub(super) fn log_over(
    live: &LiveAnalyzer,
    masked: &[(f64, f64)],
    turns: &[(f64, f64)],
    mut spans: Vec<(f64, f64)>,
) -> Option<BeatLog> {
    let mut log = steady::log_masked(live, &core_session::with_holes(masked, turns))?;
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    log.jumps
        .retain(|&j| !timegrapher_core::take_context::cut_at_edge(j, &spans, masked));
    Some(log)
}

/// The Positions Test table of `log` over `stretches`, on `clock`, cut
/// at `breaks`, with `masked` left out: core's table of the six and of
/// the upright stops, at the beat rate set (`bph_set`), with no rate in
/// s/d where Auto's lock is off every standard rate. The one reading
/// of a take's positions, for its This Take table and for Compare With
/// reading another take (#1851), so the two agree to the bit.
pub(super) fn read_table(
    take: core_session::TakeRead<'_>,
    recordings: &[core_session::Recording],
    stretches: &[(core_session::Position, f64, f64)],
    bph_set: Option<u32>,
) -> guided::FreeTable {
    read_table_again(take, recordings, stretches, bph_set, &Default::default())
}

/// [`read_table`], fitting only the sound new since `fits` were kept, as
/// while listening it is read every second (#4759).
fn read_table_again(
    take: core_session::TakeRead<'_>,
    recordings: &[core_session::Recording],
    stretches: &[(core_session::Position, f64, f64)],
    bph_set: Option<u32>,
    fits: &core_session::KeptFits,
) -> guided::FreeTable {
    let log = take.0;
    let min_s = core_session::POSITION_MIN_S;
    let (mut t, mut upright) = core_session::take_tables(take, recordings, stretches, min_s, fits);
    // On Auto, a lock off every standard rate gives no position a rate in
    // s/d, as `session` reads each (#2253).
    t.judge_lock(bph_set, log);
    core_session::judge_rows_lock(&mut upright, bph_set, log);
    guided::free_table(
        &t,
        guided::take_readings(&guided::card_rows(&t), log.bph, bph_set),
        (guided::take_readings(&upright, log.bph, bph_set), &upright),
    )
}

/// The beat rate heard in what `k` names, by core's rule
/// (`take::heard_at_other_rate`).
pub(super) fn listen_for_rate(k: OtherRateKey) -> Option<u32> {
    let mut stream = timegrapher_core::stream::StreamConfig::default();
    stream.analysis.bph = Some(k.bph);
    stream.analysis.usb_whine = k.usb_whine;
    let span = (k.spans.first()?.0, k.spans.last()?.1);
    // The time between its stretches is left out as a mask is.
    let mut out = k.masked;
    out.extend(k.spans.windows(2).map(|s| (s[0].1, s[1].0)));
    timegrapher_core::take::heard_at_other_rate(&k.files, span, &out, &stream)
}

/// A stopped take's reading `r`, still finding the beat under 10 s heard:
/// "Under 10 s Heard", with the beats it heard, never a wait. Else as it
/// is (Walter 274, Hugh 210 on #3332).
pub(super) fn heard_under_ten(r: LiveReading) -> LiveReading {
    match r.finding_beat && r.listening.is_some() {
        true => LiveReading {
            finding_beat: false,
            ..r
        },
        false => r,
    }
}
