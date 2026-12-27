//! The Steadiness and Isochronism panes: their settings, jobs and drawing.

use super::*;
use timegrapher_core::heard_read::HeardRead;
use timegrapher_core::power_reserve::cycle;
use timegrapher_core::steadiness::{IsoShort, IsochronismCurve, PositionIsochronism};
use timegrapher_core::walk::IsochronismWalk;

impl TimegrapherApp {
    /// A Steadiness pane's Rate, Amplitude and Beat Error switches.
    /// The series a steadiness pane shows: its own switches, or for the
    /// two maps their one shared choice, one map at a time.
    pub(super) fn series_shown(&self, view: steady::View) -> [bool; 3] {
        if view.is_map() {
            steady::one_series(
                self.bench
                    .panes_view
                    .steady_series
                    .get(&steady::View::Stft)
                    .copied()
                    .unwrap_or(RATE_ONLY),
            )
        } else {
            self.bench
                .panes_view
                .steady_series
                .get(&view)
                .copied()
                .unwrap_or(RATE_ONLY)
        }
    }

    pub(super) fn steady_settings(&mut self, ui: &mut egui::Ui, pane: Pane) {
        let Some(view) = pane.steady_view() else {
            return;
        };
        if view.is_map() {
            steady::series_choice(
                ui,
                self.bench
                    .panes_view
                    .steady_series
                    .entry(steady::View::Stft)
                    .or_insert(RATE_ONLY),
            );
        } else {
            steady::series_switches(
                ui,
                self.bench
                    .panes_view
                    .steady_series
                    .entry(view)
                    .or_insert(RATE_ONLY),
            );
        }
        let accent = theme::pal(ui).accent;
        if view == steady::View::Periods {
            theme::bar_gap(ui);
            theme::tool_switch(
                ui,
                Icon::Db,
                accent,
                "dB Scale",
                &mut self.bench.panes_view.periods_db,
                "Show the scores in decibels. Off: linear.",
            );
        }
        // Timing changes only how rate is drawn, so it can be used only
        // while rate is.
        if view == steady::View::Fft {
            theme::bar_gap(ui);
            let rate_shown = self.series_shown(view)[0];
            theme::tool_switch_unless(
                ui,
                Icon::Stopwatch,
                accent,
                "Timing",
                &mut self.bench.panes_view.fft_timing,
                "Draw rate as the beat timing's spectrum, in ms, at every period, rather than \
                 the swing it makes in 10 s rate readings, in s/d",
                (!rate_shown).then_some("Turn Rate on to draw it as the beat timing's spectrum."),
            );
        }
        if matches!(view, steady::View::Stft | steady::View::Wavelet) {
            theme::bar_gap(ui);
            let mut db = self.bench.panes_view.maps_db.on(view);
            theme::tool_switch(
                ui,
                Icon::Db,
                accent,
                "dB Scale",
                &mut db,
                "Show the sizes in decibels. Off: linear.",
            );
            self.bench.panes_view.maps_db.set(view, db);
        }
        if matches!(
            view,
            steady::View::Periods | steady::View::Fft | steady::View::Stft | steady::View::Wavelet
        ) {
            let marks = &mut self.bench.panes_view.show_marks;
            let mut wheels = marks.wheels.on(view);
            theme::tool_switch(
                ui,
                Icon::Wheel,
                accent,
                "Wheel Periods",
                &mut wheels,
                timegrapher_core::steady_views::WHEELS_HINT,
            );
            marks.wheels.set(view, wheels);
            // The meshes, a switch of their own (#1764).
            let mut meshes = marks.meshes.on(view);
            theme::tool_switch(
                ui,
                Icon::Mesh,
                accent,
                "Mesh",
                &mut meshes,
                timegrapher_core::steady_views::MESH_HINT,
            );
            marks.meshes.set(view, meshes);
        }
    }

    /// What the panes shown this pass or the last want read (#1830).
    pub(super) fn steady_need(&self, pass: u64) -> steady::Need {
        let shown = |k: usize| self.bench.results.bg.shown_pass[k].is_some_and(|p| p + 1 >= pass);
        if shown(1) {
            steady::Need::Maps
        } else if shown(0) {
            steady::Need::Tests
        } else {
            steady::Need::Isochronism
        }
    }

    /// The seconds of beats heard the answers so far for `need` read:
    /// none when nothing read answers it.
    pub(super) fn steady_upto(&self, need: steady::Need) -> Option<f64> {
        let tests = self.bench.results.steady.as_ref().map(|s| &s.1);
        let tests = tests.filter(|s| need < steady::Need::Maps || s.maps.is_some());
        let alone = self
            .bench
            .results
            .bg
            .isochronism
            .as_ref()
            .map(|i| i.1.heard_s);
        let alone = alone.filter(|_| need == steady::Need::Isochronism);
        tests
            .map(|s| s.heard_s)
            .into_iter()
            .chain(alone)
            .reduce(f64::max)
    }

    /// The isochronism on show: the newer of the whole check's and the one
    /// read alone.
    pub(super) fn isochronism_shown(
        &self,
    ) -> Option<(
        Result<&IsochronismCurve, IsoShort>,
        Option<&IsochronismWalk>,
    )> {
        Some(match self.iso_newest()? {
            Ok(a) => (a.isochronism.as_ref().map_err(|s| *s), a.walk.as_ref()),
            Err(t) => (
                t.report.isochronism.as_ref().map_err(|s| *s),
                t.report.walk.as_ref(),
            ),
        })
    }

    /// Each position's isochronism on show, from the same answer as
    /// [`Self::isochronism_shown`]: only for a run-down turned through
    /// positions on a stand (#3062), while it is on the bench.
    pub(super) fn iso_positions_shown(&self) -> Option<&[PositionIsochronism]> {
        // A plan run's run-down open: its takes' own, joined (#3272).
        if let Some(s) = self.run_down_read() {
            return Some(&s.read.by_position);
        }
        // Only while the bench has such a run: an answer read for one
        // that is gone is not shown.
        self.reserve_visits()?;
        match self.iso_newest()? {
            Ok(a) => a.by_position.as_ref().map(|b| &b.read[..]),
            Err(t) => t.by_position.as_ref().map(|b| &b.read[..]),
        }
    }

    /// The newer answer holding the isochronism: the one read alone, else
    /// the whole check's.
    fn iso_newest(&self) -> Option<Result<&steady::IsochronismAlone, &steady::Steadiness>> {
        let tests = self.bench.results.steady.as_ref().map(|s| &s.1);
        let alone = self.bench.results.bg.isochronism.as_ref().map(|i| &i.1);
        match alone.filter(|a| tests.is_none_or(|t| a.upto_s > t.upto_s)) {
            Some(a) => Some(Ok(a)),
            None => tests.map(Err),
        }
    }

    /// Drop the steadiness answers and the run under way read before the
    /// take's settings, clock, breaks or masks last changed. A new Average
    /// Over puts them aside until the readings at it are read: what the
    /// tests leave out as unheard rests on it (Norm on #2451), so each is
    /// kept where it left out what the new one does, and the tests are not
    /// read again for nothing; else it is dropped (#2980).
    fn drop_stale_steady(&mut self) {
        let rev = self.bench.take.rev;
        let average = self.bench.take.average_s;
        let results = &mut self.bench.results;
        if results.steady_average_s.is_some_and(|a| a != average) && results.steady_parked.is_none()
        {
            results.steady_parked = Some(results::SteadyParked {
                job: results.steady_job.take(),
                tests: results.steady.take(),
                isochronism: results.bg.isochronism.take(),
            });
        }
        results.steady_average_s = Some(average);
        if self.bench.results.steady_parked.is_some() && self.trend_current() {
            self.unpark_steady();
        }
        let results = &mut self.bench.results;
        if results.steady_job.as_ref().is_some_and(|j| j.rev != rev) {
            results.steady_job = None;
        }
        if results.steady.as_ref().is_some_and(|s| s.0 != rev) {
            results.steady = None;
        }
        if results.bg.isochronism.as_ref().is_some_and(|s| s.0 != rev) {
            results.bg.isochronism = None;
        }
    }

    /// Put back each steadiness answer, and the run under way, put aside
    /// on a new Average Over that was read leaving out what the readings
    /// at it do ([`results::HeardKey`]); the rest are dropped (#2980).
    fn unpark_steady(&mut self) {
        let now = Some(self.heard_key());
        let results = &mut self.bench.results;
        let Some(parked) = results.steady_parked.take() else {
            return;
        };
        let heard = &results.steady_heard;
        if heard.job == now {
            results.steady_job = results.steady_job.take().or(parked.job);
        }
        if heard.tests == now {
            results.steady = results.steady.take().or(parked.tests);
        }
        if heard.isochronism == now {
            results.bg.isochronism = results.bg.isochronism.take().or(parked.isochronism);
        }
    }

    /// What the steadiness tests would leave out of the take now that
    /// rests on the Average Over ([`results::HeardKey`]).
    pub(super) fn heard_key(&self) -> results::HeardKey {
        results::HeardKey {
            left_out: self.heard().left_out(),
            heard: self.steady_heard(),
        }
    }

    pub(super) fn update_steady(&mut self, ctx: &egui::Context) {
        self.settle_chance(Some(ctx));
        self.drop_stale_steady();
        if let Some(results::SteadyJob { rev, rx }) = &self.bench.results.steady_job {
            match rx.try_recv() {
                Ok(steady::Answer::Tests(s)) => {
                    self.bench.results.steady = Some((*rev, *s));
                    self.bench.results.steady_job = None;
                    let h = &mut self.bench.results.steady_heard;
                    h.tests = h.job.take();
                }
                Ok(steady::Answer::Isochronism(i)) => {
                    self.bench.results.bg.isochronism = Some((*rev, *i));
                    self.bench.results.steady_job = None;
                    let h = &mut self.bench.results.steady_heard;
                    h.isochronism = h.job.take();
                }
                Err(TryRecvError::Disconnected) => self.bench.results.steady_job = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        // Only the beats heard in the position the watch is in now,
        // joined: 5 minutes of them, not of sound, starts the tests, and
        // only more of them reads them again, so silence or the stand's
        // noise never does (#2451).
        let heard: f64 = self.steady_heard().iter().map(|(a, b)| b - a).sum();
        let clock = self.take_rate_clock().cloned();
        let joined = !self.bench.session.stretches().is_empty();
        let need = self.steady_need(ctx.cumulative_pass_nr());
        // A run-down's visits, read again whenever they change: an answer
        // read before a kept run's results were opened, or before a turn.
        let visits = self.reserve_visits().map(<[_]>::to_vec);
        let read_for = self.iso_newest().map(|n| match n {
            Ok(a) => a.by_position.as_ref().map(|b| &b.visits),
            Err(t) => t.by_position.as_ref().map(|b| &b.visits),
        });
        let moved = read_for.is_some_and(|v| v != visits.as_ref());
        let due = match self.steady_upto(need) {
            None => true,
            Some(_) if moved => true,
            Some(u) if self.running() => heard - u >= steady::RERUN_S,
            Some(u) => heard - u > 1.0,
        };
        // What is heard rests on readings at the Average Over and take
        // now: none starts on readings not yet read again (Vernon on #2477).
        let fresh = self.trend_current();
        if self.bench.results.steady_job.is_none() && fresh && due && heard >= steady::MIN_S {
            if let Some(input) = self.steady_input(visits, clock, joined) {
                let wheels = self.calibre_wheels();
                let meshes = self.calibre_meshes();
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = ctx.clone();
                let stage = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
                self.bench.results.steady_work = (stage.clone(), std::time::Instant::now());
                std::thread::spawn(move || {
                    let mut a = steady::compute_for(need, &input, wheels, &stage);
                    match &mut a {
                        steady::Answer::Tests(s) => {
                            s.meshes = meshes;
                            s.heard_s = heard;
                        }
                        steady::Answer::Isochronism(i) => i.heard_s = heard,
                    }
                    let _ = tx.send(a);
                    ctx.request_repaint();
                });
                self.bench.results.steady_job = Some(results::SteadyJob {
                    rev: self.bench.take.rev,
                    rx,
                });
                self.bench.results.steady_heard.job = Some(self.heard_key());
            }
        }
    }

    /// The runs in the position the watch is in now as the steadiness
    /// tests read them: only where a watch was heard
    /// ([`timegrapher_core::live::heard_spans`]), each unheard stretch a
    /// cut, as a hole in a run is (Norm on #2451), and none heard at
    /// another beat rate than the one held (#3450). Their length is what
    /// "5 minutes of beats" and "Tested over" count, with the wait.
    pub(super) fn heard_runs(&self) -> timegrapher_core::take_context::Stretches<Position> {
        let mut runs = self.current_runs();
        let end = self.heard().end_s;
        let own = timegrapher_core::live::spans_outside(&runs.read, &self.other_rate(), end);
        runs.read = self.heard().within(&own);
        runs.at = vec![self.bench.take.position; runs.read.len()];
        runs
    }

    /// The stretches heard at another beat rate than the one held,
    /// another watch's (core `LiveAnalyzer::other_rate_spans`, #3450).
    pub(super) fn other_rate(&self) -> Vec<(f64, f64)> {
        (self.engine_shown()).map_or_else(Vec::new, |l| l.other_rate_spans())
    }

    /// The stretches left out where no watch is heard at the beat rate
    /// held: those no reading hears one in, the whole take where what is
    /// heard is chance ([`Self::settle_chance`]), and
    /// [`Self::other_rate`].
    pub(super) fn unheard(&self) -> Vec<(f64, f64)> {
        let heard = self.heard();
        let unheard = if self.bench.results.by_chance {
            heard.left_out()
        } else {
            heard.unheard()
        };
        core_session::with_holes(&unheard, &self.other_rate())
    }

    /// What tells which stretches of the take a watch is heard in: its
    /// readings at the Average Over ([`timegrapher_core::heard_read::Heard`]),
    /// none in the noise before the watch ([`Self::settle_lead`]), and none
    /// at all where what they hear is chance ([`Self::settle_chance`]).
    pub(super) fn heard(&self) -> timegrapher_core::heard_read::Heard<'_> {
        let mut heard = self.heard_by_readings();
        if self.bench.results.by_chance {
            heard.trend = &[];
        }
        heard
    }

    /// Settle whether what the readings hear in the position now is no more
    /// than chance gives, as on an empty stand
    /// ([`timegrapher_core::heard_read::Heard::by_chance`], #4294): once by
    /// each pane that reads [`Self::heard`], before it does. What was read
    /// on the other answer is let go, to be read again. The whole reading
    /// it may need is read in the background with `ctx`, or here without.
    /// Until a take's first is in, the last answer stands, and with none
    /// yet nothing counts as heard: an empty stand shows no figure
    /// meanwhile, and a watch heard before keeps what was read of it. The
    /// noise before the watch is settled first ([`Self::settle_lead`]), and
    /// waited for alike where a take is first heard only after its start.
    pub(super) fn settle_chance(&mut self, ctx: Option<&egui::Context>) {
        let runs = self.current_runs();
        let lead_read = self.settle_lead(&runs, ctx);
        let runs = runs.read;
        let heard = self.heard_by_readings();
        let (opens, was) = (self.bench.take.rev.opens, self.bench.results.by_chance);
        let known = self.bench.results.chance_of == Some(opens);
        let from_start = |h: &(f64, f64)| runs.iter().any(|r| r.0.max(0.0) == h.0);
        let mut waits = !lead_read && !known && !heard.trimmed(&runs).iter().all(from_start);
        let chance = waits
            || heard.by_chance(&runs, || {
                let watch = self.watch_in_whole(ctx);
                waits = watch.is_none();
                watch.unwrap_or(known && !was)
            });
        // With nothing heard there is nothing to answer yet.
        let answered = !waits && (known || chance || !heard.within(&runs).is_empty());
        let results = &mut self.bench.results;
        if answered {
            results.chance_of = Some(opens);
        }
        if results.by_chance != chance {
            results.by_chance = chance;
            results.let_go_heard();
        }
    }

    /// Settle which readings are of the noise before the watch in each of
    /// the `runs` and hear none, however many pass for one by chance
    /// ([`timegrapher_core::heard_read::leads`], #4623), as `timegrapher
    /// long` leaves them out. Read in the background with `ctx`, or here
    /// without; the last answer of this take stands while it is read again,
    /// and what was read on another is let go. Whether this take has one.
    fn settle_lead(
        &mut self,
        runs: &timegrapher_core::take_context::Stretches<Position>,
        ctx: Option<&egui::Context>,
    ) -> bool {
        self.unhear_leads();
        let now = self.lead_asked(runs);
        let results = &mut self.bench.results;
        let mut read = None;
        if let Some(done) = results.lead_job.as_ref().map(take_reads::Job::done) {
            let job = results.lead_job.take();
            match done {
                Ok(leads) => read = job.map(|j| (j.key, leads)),
                Err(true) => results.lead_job = job.filter(|j| j.key.run == now.run),
                Err(false) => {}
            }
        }
        let kept = read.as_ref().or(results.leads.as_ref());
        let stands = now.stretch.is_none() || kept.is_some_and(|(k, _)| k.stands(&now));
        if !stands && results.lead_job.is_none() {
            let reader = self.lead_reader(runs);
            match ctx {
                Some(ctx) => {
                    let job = take_reads::Job::start(now.clone(), ctx, reader);
                    self.bench.results.lead_job = Some(job);
                }
                None => read = Some((now.clone(), reader())),
            }
        }
        if let Some(read) = read.filter(|(k, _)| k.opens == now.opens) {
            let was = self.heard_key();
            self.bench.results.leads = Some(read);
            self.bench.results.unled = None;
            self.unhear_leads();
            if self.heard_key() != was {
                self.bench.results.let_go_heard();
            }
        }
        (self.bench.results.leads.as_ref()).is_some_and(|(k, _)| k.opens == now.opens)
    }

    /// What the noise before the watch in `runs` is asked on now.
    fn lead_asked(
        &self,
        runs: &timegrapher_core::take_context::Stretches<Position>,
    ) -> results::LeadAsked {
        let results = &self.bench.results;
        let heard = timegrapher_core::heard_read::Heard {
            trend: &results.trend,
            ..self.heard_by_readings()
        };
        results::LeadAsked {
            opens: self.bench.take.rev.opens,
            run: results.trend_run,
            starts: runs.read.iter().map(|r| r.0).collect(),
            stretch: heard.within(&runs.read).last().copied(),
        }
    }

    /// Reads the noise before the watch in each of the `runs`. A pause in
    /// listening is left out as a mask is: its seconds hold no sound, so none
    /// of the watch is missing there.
    fn lead_reader(
        &self,
        runs: &timegrapher_core::take_context::Stretches<Position>,
    ) -> impl FnOnce() -> Vec<(f64, f64)> + Send + 'static {
        let log = self.engine_shown().and_then(steady::log_of);
        let breaks = log.as_ref().map(|log| self.breaks_read(log));
        let clock = self.take_rate_clock().cloned();
        let masked = (self.engine_shown())
            .map_or_else(Vec::new, |l| core_session::with_holes(l.masked(), l.lost()));
        let masked = core_session::with_holes(&masked, &runs.holes);
        let masked = core_session::with_holes(&masked, &self.other_rate());
        let spans = runs.read.clone();
        move || {
            log.zip(breaks).map_or_else(Vec::new, |(log, breaks)| {
                let clock = clock.as_ref();
                timegrapher_core::heard_read::leads(&log, clock, &breaks, &masked, &spans)
            })
        }
    }

    /// The readings with this take's noise before the watch, as last read,
    /// said to hear none, kept for [`Self::heard`]. Within a run listening
    /// changes only the last ones, so only those are copied again: a day's
    /// are too many to copy at every drawing.
    fn unhear_leads(&mut self) {
        let opens = self.bench.take.rev.opens;
        let results = &mut self.bench.results;
        let leads = (results.leads.as_ref()).filter(|(k, l)| k.opens == opens && !l.is_empty());
        let Some((_, leads)) = leads else {
            results.unled = None;
            return;
        };
        let (run, trend) = (results.trend_run, &results.trend);
        let kept = results.unled.take().filter(|(of, _)| *of == run);
        let mut unled = kept.map_or_else(Vec::new, |(_, unled)| unled);
        let stands = |i: &usize| {
            let mut now = [trend[*i]];
            timegrapher_core::heard_read::unhear(&mut now, leads);
            now[0] == unled[*i]
        };
        let last = (0..trend.len().min(unled.len())).rev().find(stands);
        let same = last.map_or(0, |i| i + 1);
        unled.truncate(same);
        unled.extend_from_slice(&trend[same..]);
        timegrapher_core::heard_read::unhear(&mut unled[same..], leads);
        results.unled = Some((run, unled));
    }

    /// Whether the whole take reads as a watch
    /// ([`timegrapher_core::longrun::whole_reading`]), as last read; none
    /// before the first is in. Read again on a new run of readings, or once
    /// a reading comes that could change it: a take that reads as a watch
    /// still does with more of one heard, and one that doesn't, with more of
    /// none.
    fn watch_in_whole(&self, ctx: Option<&egui::Context>) -> Option<bool> {
        let results = &self.bench.results;
        let heard = results.trend.iter().filter(|p| p.heard).count();
        let now = results::WholeAsked {
            opens: self.bench.take.rev.opens,
            run: results.trend_run,
            heard,
            unheard: results.trend.len() - heard,
        };
        let mut kept = results.watch_in_whole.borrow_mut();
        let mut job = results.watch_job.borrow_mut();
        if let Some(done) = job.as_ref().map(take_reads::Job::done) {
            match (done, job.take()) {
                (Ok(watch), Some(j)) => *kept = Some((j.key, watch)),
                (Err(true), j) => *job = j.filter(|j| j.key.run == now.run),
                _ => {}
            }
        }
        let stands = kept.as_ref().is_some_and(|(k, w)| k.stands(&now, *w));
        if !stands && job.is_none() {
            let log = self.engine_shown().and_then(steady::log_of);
            let breaks = log.as_ref().map(|log| self.breaks_read(log));
            let clock = self.take_rate_clock().cloned();
            let read = move || {
                log.zip(breaks).is_some_and(|(log, breaks)| {
                    timegrapher_core::longrun::whole_reading(&log, clock.as_ref(), &breaks)
                        .watch_heard
                })
            };
            match ctx {
                Some(ctx) => *job = Some(take_reads::Job::start(now.clone(), ctx, read)),
                None => *kept = Some((now.clone(), read())),
            }
        }
        // The last answer of this take stands while it is read again.
        let last = kept.as_ref().filter(|(k, _)| k.opens == now.opens);
        last.map(|(_, watch)| *watch)
    }

    /// The readings at the Average Over, whatever they hear, but in the
    /// noise before the watch ([`Self::settle_lead`]).
    fn heard_by_readings(&self) -> timegrapher_core::heard_read::Heard<'_> {
        let results = &self.bench.results;
        let unled = (results.unled.as_ref()).filter(|(run, _)| *run == results.trend_run);
        timegrapher_core::heard_read::Heard {
            trend: unled.map_or(&results.trend, |(_, trend)| trend),
            average_s: self.charted_average_s(),
            end_s: self
                .bench
                .recording
                .live
                .as_ref()
                .map_or(0.0, |l| l.duration_s()),
        }
    }

    /// What the steadiness tests and the Distributions readings read of
    /// the session, and the cuts they stop at, as `timegrapher series`
    /// reads it (core `heard_read`, Norm on #2480): [`Self::steady_log`],
    /// with each stretch no reading hears a watch in left out and cut at
    /// both ends on the take's own time, as a mask is, so nothing bridges
    /// it, and the position's `runs` each trimmed to its first and last
    /// heard instant before they are joined, an unheard stretch inside one
    /// keeping its time (Norm on #2480).
    pub(super) fn steady_read(
        &self,
        runs: &timegrapher_core::take_context::Stretches<Position>,
        clock: Option<&timegrapher_core::clock::ClockFit>,
    ) -> Option<HeardRead> {
        let log = steady::log_of(self.engine_shown()?)?;
        Some(self.read_cut(log, runs, Some(self.heard()), clock))
    }

    /// What the steadiness tests read of `log`, and the cuts they stop at:
    /// a take with no position marked whole, at its own breaks with the time
    /// each gap held and every other jump, as `timegrapher series` reads it;
    /// else the position's `runs` joined end to end on the take's `clock`
    /// (core `joined::join`), each hole in a run left out and cut at both
    /// ends.
    #[cfg(test)]
    pub(super) fn steady_log(
        &self,
        log: BeatLog,
        runs: &timegrapher_core::take_context::Stretches<Position>,
        clock: Option<&timegrapher_core::clock::ClockFit>,
    ) -> (BeatLog, Vec<timegrapher_core::breaks::Break>) {
        let r = self.read_cut(log, runs, None, clock);
        (r.log, r.breaks)
    }

    /// What a run-down turned through positions is read from (#3062), its
    /// Steadiness tests and each of its positions alike: the whole take on
    /// its own time and `clock`, with what the run leaves out
    /// ([`cycle::left_out`]: before its first Settle ran out, each turn
    /// and its Settle) cut as masks are, and where no watch is heard;
    /// never the position's runs joined, which shift the time (Norm 207).
    fn positions_read(
        &self,
        visits: Vec<timegrapher_core::power_reserve::Visit>,
        clock: Option<timegrapher_core::clock::ClockFit>,
    ) -> Option<steady::Input> {
        let live = self.engine_shown()?;
        let unread = cycle::left_out(&visits, live.duration_s());
        let masked = timegrapher_core::session::with_holes(live.masked(), &unread);
        let log = steady::log_masked(live, &masked)?;
        let opened = self.bench.take.take_breaks.clone().unwrap_or_default();
        let breaks = steady::reading_breaks(opened, &log);
        let r = timegrapher_core::heard_read::heard_read(
            log,
            breaks,
            Vec::new(),
            None::<&timegrapher_core::take_context::Stretches<Position>>,
            Some(self.heard()),
            clock.as_ref(),
        );
        Some(steady::Input {
            log: r.log,
            breaks: r.breaks,
            clock,
            time_out: r.time_out,
            visits: Some(visits),
        })
    }

    /// What the steadiness tests read of `log` (as `steady_log`), read
    /// only where `heard` hears a watch when
    /// given: core's one cut ([`timegrapher_core::heard_read::heard_read`]).
    /// The masks by hand are already out of `log`, cut among its jumps
    /// (`steady::log_of`).
    fn read_cut(
        &self,
        log: BeatLog,
        runs: &timegrapher_core::take_context::Stretches<Position>,
        heard: Option<timegrapher_core::heard_read::Heard>,
        clock: Option<&timegrapher_core::clock::ClockFit>,
    ) -> HeardRead {
        let breaks = self.breaks_read(&log);
        let runs = (!self.bench.session.stretches().is_empty()).then_some(runs);
        timegrapher_core::heard_read::heard_read(log, breaks, Vec::new(), runs, heard, clock)
    }

    /// The breaks `log` is read at: the take's own, with every other jump
    /// in it where no position is marked.
    fn breaks_read(&self, log: &BeatLog) -> Vec<timegrapher_core::breaks::Break> {
        let opened = self.bench.take.take_breaks.clone().unwrap_or_default();
        if self.bench.session.stretches().is_empty() {
            steady::reading_breaks(opened, log)
        } else {
            opened
        }
    }

    /// A Steadiness pane's toolbar: which series, its settings and
    /// Export, "i" pinned by the "?", and in the room left over what the
    /// tests are doing while they run ([`Self::steady_working`]).
    pub(super) fn steady_tools(&mut self, ui: &mut egui::Ui, p: Pane) {
        let view = p.steady_view().unwrap_or_default();
        let (mut info, help_text) = (
            self.bench.panes_view.steady_info.on(view),
            help::steadiness(view),
        );
        let mut pin = |ui: &mut egui::Ui| {
            let accent = theme::pal(ui).accent;
            if theme::icon_toggle(ui, Icon::Info, info, accent)
                .on_hover_text(INFO_HINT)
                .clicked()
            {
                info = !info;
            }
        };
        let spare = theme::pane_toolbar_pinned(ui, p.title(), &help_text, Some(&mut pin), |ui| {
            self.steady_settings(ui, p);
            self.export_button(ui, p);
        });
        self.bench.panes_view.steady_info.set(view, info);
        self.steady_working(ui, spare);
    }

    /// The Isochronism pane's toolbar, with what the tests are doing in
    /// its room left over as on a Steadiness pane's.
    pub(super) fn isochronism_tools(&mut self, ui: &mut egui::Ui) {
        let spare = isochronism::toolbar(ui, Pane::Isochronism.title(), |ui| {
            isochronism::view_choice(ui, &mut self.bench.panes_view.iso_view);
            self.export_button(ui, Pane::Isochronism);
        });
        self.steady_working(ui, spare);
    }

    /// While the steadiness tests run: a spinner, the step they're on and
    /// how long they've taken, right-aligned in `spare`, the room the
    /// pane's toolbar leaves over, so it never moves the plots or folds a
    /// control (Hugh 101 on #2790). Where the words don't fit, the spinner
    /// and the time, else the spinner alone, the words in the hover; never
    /// cut or shrunk. Nothing when the tests aren't running.
    fn steady_working(&self, ui: &mut egui::Ui, spare: egui::Rect) {
        if self.bench.results.steady_job.is_none() {
            return;
        }
        let pal = theme::pal(ui);
        let (stage, since) = &self.bench.results.steady_work;
        let stage = steady::stage_text(stage.load(std::sync::atomic::Ordering::Relaxed));
        let time = length_text(since.elapsed().as_secs_f64());
        let full = format!("{stage}… {time}");
        let font = egui::TextStyle::Small.resolve(ui.style());
        let width = |t: &str| {
            let g = ui.fonts_mut(|f| f.layout_no_wrap(t.to_owned(), font.clone(), pal.text));
            g.size().x + SPINNER + ui.spacing().item_spacing.x
        };
        let words = [full.as_str(), time.as_str()]
            .into_iter()
            .find(|t| width(t) <= spare.width());
        if words.is_none() && spare.width() < SPINNER {
            return;
        }
        let hover = match words {
            Some(t) if t == full => WORKING_HOVER.to_string(),
            _ => format!("{full}\n\n{WORKING_HOVER}"),
        };
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        // A child of its own, given no room in the pane: the plots stay put.
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(spare).layout(layout));
        let r = row.horizontal(|ui| {
            if let Some(t) = words {
                ui.label(RichText::new(t).small().color(pal.text_secondary));
            }
            ui.add(egui::Spinner::new().size(SPINNER).color(pal.text_secondary));
        });
        r.response.on_hover_text(hover);
    }

    pub(super) fn isochronism_pane(&mut self, ui: &mut egui::Ui) {
        self.update_steady(ui.ctx());
        let pal = theme::pal(ui);
        // A plan run's run-down says it is the joined run, and which takes
        // it leaves out (Hugh 199 on #3295).
        for (i, l) in self.run_down_iso_lines().into_iter().flatten().enumerate() {
            let color = if i == 0 { pal.text } else { pal.text_secondary };
            ui.add(egui::Label::new(theme::caption(&l).color(color)).wrap());
        }
        if self.run_down_reading() {
            return;
        }
        if let Some(read) = self.iso_positions_shown() {
            let rows: Vec<_> = read
                .iter()
                .map(|r| isochronism::positions::PositionRow {
                    name: Position::from_name(&r.position).map_or_else(
                        || r.position.clone(),
                        |p| p.name_in(self.position_names).to_string(),
                    ),
                    read: r,
                    walk: r
                        .walk
                        .as_ref()
                        .and_then(timegrapher_core::steady_views::walk_view),
                })
                .collect();
            return isochronism::positions::ui(ui, &rows, self.bench.panes_view.iso_view);
        }
        match self.isochronism_shown() {
            Some((curve, walk)) => {
                let walk = walk.and_then(timegrapher_core::steady_views::walk_view);
                isochronism::ui(ui, curve, walk.as_ref(), self.bench.panes_view.iso_view);
            }
            None if self.bench.results.steady_job.is_some() => {}
            None => {
                ui.label(
                    RichText::new(self.steady_wait())
                        .small()
                        .color(pal.text_secondary),
                );
            }
        }
    }

    /// How long a watch was heard in the position the watch is in now,
    /// seconds: what "5 minutes of beats" counts, for the tests' start
    /// and their wait alike (Vernon on #2449): the length of
    /// [`Self::heard_runs`].
    pub(super) fn heard_in_position(&self) -> f64 {
        self.steady_heard().iter().map(|(a, b)| b - a).sum()
    }

    /// The stretches a watch was heard in that the steadiness tests read:
    /// [`Self::heard_runs`], the position now's runs or, for a run-down
    /// turned through positions, its measured visits whichever position
    /// the card names (Vernon 297, Norm 207 on #3163; Vernon 304 on #3179).
    fn steady_heard(&self) -> Vec<(f64, f64)> {
        self.heard_runs().read
    }

    /// What a steadiness run reads. A run-down turned through positions is
    /// read whole on its own time and `clock` ([`Self::positions_read`]),
    /// tests and positions alike; any other take as the position now's
    /// runs ([`Self::steady_read`]), the `clock` dropped when they are
    /// `joined`, as a joined log is on it.
    pub(super) fn steady_input(
        &self,
        visits: Option<Vec<timegrapher_core::power_reserve::Visit>>,
        clock: Option<timegrapher_core::clock::ClockFit>,
        joined: bool,
    ) -> Option<steady::Input> {
        if let Some(v) = visits {
            return self.positions_read(v, clock);
        }
        let r = self.steady_read(&self.current_runs(), clock.as_ref())?;
        Some(steady::Input {
            log: r.log,
            breaks: r.breaks,
            clock: clock.filter(|_| !joined),
            time_out: r.time_out,
            visits: None,
        })
    }

    /// What the steadiness tests wait for, in the terms of what is being
    /// done: a Positions Test never stays long enough in one position.
    /// "So far" is the beats heard in the position, never the silence or
    /// the stand's noise around them (#2183).
    pub(super) fn steady_wait(&self) -> String {
        if self.bench.test.guided.is_some() {
            return "Needs 5 minutes of beats in one position, longer than a Positions Test \
                    stays in each. Record one position for 5 minutes or more to see it."
                .to_string();
        }
        let heard = self.heard_in_position();
        // A run-down turned through positions counts every position's
        // measured stretches (Hugh 181 on #3163).
        let needs = if self.reserve_visits().is_some() {
            "Needs 5 minutes of beats, counted after each Settle"
        } else {
            "Needs 5 minutes of beats in one position"
        };
        // The cards read a watch the readings at this Average Over don't
        // cover whole yet (Walter on #2449): no count, rather than "none".
        // Nor while the readings are still being read again after a
        // change: their count is at the old footing (Vernon on #2477).
        if !self.trend_current() || (heard <= 0.0 && self.cards_unheard().is_none()) {
            return format!("{needs}.");
        }
        if heard > 0.0 {
            format!("{needs}; {} heard so far.", length_text(heard))
        } else {
            format!("{needs}; none heard so far.")
        }
    }

    pub(super) fn steady_pane(&mut self, ui: &mut egui::Ui, view: steady::View) {
        let pass = Some(ui.ctx().cumulative_pass_nr());
        self.bench.results.bg.shown_pass[0] = pass;
        if matches!(view, steady::View::Stft | steady::View::Wavelet) {
            self.bench.results.bg.shown_pass[1] = pass;
        }
        self.update_steady(ui.ctx());
        let status = self.steady_status();
        steady::draw(
            ui,
            self.bench.results.steady.as_ref().map(|s| &s.1),
            &status,
            view,
            &self.series_shown(view),
            self.steady_opts(view),
        );
    }

    /// The one position the take is read in, its runs joined, when the
    /// take has positions (#1528); `None` when it is read whole: a take
    /// with no moves, or a run-down turned through positions on a stand,
    /// which counts every position's readings on the take's own time
    /// (#3163, #3167). What the Steadiness and Distributions panes name.
    pub(super) fn counted_position(&self) -> Option<Position> {
        (!self.bench.session.stretches().is_empty() && self.reserve_visits().is_none())
            .then_some(self.bench.take.position)
    }

    /// A Steadiness pane's status line: what its answer was tested over,
    /// in beats heard, not sound (#2451); nothing while the first run is
    /// under way; else what the tests wait for.
    pub(super) fn steady_status(&self) -> String {
        let of = self.counted_position().map_or_else(String::new, |p| {
            format!("{} ", p.name_in(self.position_names))
        });
        match self.bench.results.steady.as_ref().map(|s| s.1.heard_s) {
            Some(u) => format!("Tested over {} of {of}beats", length_text(u)),
            None if self.bench.results.steady_job.is_some() => String::new(),
            None => self.steady_wait(),
        }
    }

    /// How a steadiness pane draws `view`. On the take's own clock its
    /// time is the take's span, the strip's; a position's stretches joined
    /// end to end are on a clock of their own, named on the axis (#1256).
    pub(super) fn steady_opts(&self, view: steady::View) -> steady::Opts {
        let joined = self.counted_position();
        steady::Opts {
            periods_db: self.bench.panes_view.periods_db,
            fft_timing: self.bench.panes_view.fft_timing,
            maps_db: self.bench.panes_view.maps_db.on(view),
            wheels: self.bench.panes_view.show_marks.wheels.on(view),
            meshes: self.bench.panes_view.show_marks.meshes.on(view),
            info: self.bench.panes_view.steady_info.on(view),
            take_span: self.take_span().filter(|_| joined.is_none()),
            joined_in: joined.map(|p| p.code()),
        }
    }
}

/// The spinner's size beside what the steadiness tests are doing.
const SPINNER: f32 = 12.0;

/// The hover on what the steadiness tests are doing, under its words.
const WORKING_HOVER: &str = "The tests run in the background over every reading of the \
    session, so a session of many hours takes a while; what is shown meanwhile is the last \
    answer, if there is one.";
