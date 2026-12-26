//! Whether a watch is heard: the cuts in the sound a verdict looks back
//! to, the peaks it judges, the reading at a time and the verdict it
//! rests on, and where a watch heard after a pause is arriving from
//! (moved from `live.rs`, #2825).

use super::*;

/// How long after a reading its beats may still settle, seconds: on real
/// takes its rate was the same to the bit from 5 s on, not from 3 s.
const SETTLES_S: f64 = 5.0;

impl LiveAnalyzer {
    /// The cuts in the sound itself, for what is heard at `t` seconds:
    /// every break that is not a jump in the beats, every masked stretch,
    /// and where the watch read then starts after another one at another
    /// rate ([`Self::other_watch_to`]). The watch verdict looks back to
    /// the latest of them.
    pub(super) fn heard_cuts(&self, t: f64) -> Cuts<'static> {
        self.cuts_and(None, t)
    }

    /// The cuts a pass judges the timing between at `t` seconds:
    /// [`Self::heard_cuts`], and where sound was last lost
    /// ([`Self::skip`]). A beat lost there with no time counted steps the
    /// beats, and judged across the step the watch was heard and lost by
    /// turns, each time a jump (#3500). The readings and the verdict go on
    /// across it as before.
    pub(super) fn pass_cuts(&self, t: f64) -> Cuts<'static> {
        self.cuts_and(self.skipped_at, t)
    }

    fn cuts_and(&self, skipped_at: Option<f64>, t: f64) -> Cuts<'static> {
        let breaks: Vec<Break> = self
            .given_breaks()
            .chain(skipped_at)
            .map(|audio_s| Break {
                audio_s,
                gap_s: 0.0,
            })
            .chain(self.other_watch_to(t))
            .collect();
        Cuts::new(None, &breaks, &self.masked)
    }

    /// The breaks that are not jumps in the beats, oldest first. The jumps
    /// are in time order, so each is looked up by halving: every reading
    /// asks, and going through them all for each break cost more with
    /// every jump.
    pub(super) fn given_breaks(&self) -> impl Iterator<Item = f64> + '_ {
        let jump = |b: &f64| {
            let found = self.intrinsic_breaks.binary_search_by(|j| j.total_cmp(b));
            found.is_ok()
        };
        self.breaks.iter().copied().filter(move |b| !jump(b))
    }

    /// The peaks heard from `from_s` to `to_s`: the settled beats, and
    /// the candidates where no regular beat was being logged, in time
    /// order and counted on as one run, as a saved reading's beat log
    /// holds them. With no candidates there, the settled beats as they
    /// are. Noise heard between two runs of the watch's beats is a hole
    /// in them, as a saved log holds it (its peaks there are no good
    /// beats, so no window reads them): the watch either side is read
    /// with its beats missing, not judged by the noise's scatter (Norm on
    /// #2240). Noise before the first beat, or after the latest by `to_s`,
    /// is heard as it is (#679, #680).
    pub(super) fn heard_peaks(&self, from_s: f64, to_s: f64, bph: u32) -> Vec<Beat> {
        let beats = &self.beats[crate::session::stretch_beats(&self.beats, from_s, to_s)];
        // The beats heard by `to_s`: a reading of the past reads it as it
        // was heard then.
        let heard = &self.beats[..self.beats.partition_point(|b| b.time < to_s)];
        let between = match (heard.first(), heard.last()) {
            (Some(a), Some(b)) => a.time..b.time,
            _ => 0.0..0.0,
        };
        let mut peaks: Vec<Beat> = self
            .candidates
            .iter()
            .filter(|c| c.time >= from_s && c.time < to_s && !between.contains(&c.time))
            .copied()
            .collect();
        if peaks.is_empty() {
            return beats.to_vec();
        }
        peaks.extend_from_slice(beats);
        peaks.sort_by(|a, b| a.time.total_cmp(&b.time));
        number_peaks(&mut peaks, bph);
        peaks
    }

    /// Readings over the `average_s` seconds before `end_s`, at the beat
    /// rate of the lock that holds then ([`Self::lock_bph_at`]), whatever
    /// is locked on to later (Norm on #3450).
    /// On Auto, in a lock off every standard rate, it gives no rate in
    /// s/d ([`LiveReading::read_off_standard`], #2223).
    pub fn reading_at(&self, end_s: f64, average_s: f64) -> LiveReading {
        self.reading_to(end_s, end_s, average_s)
    }

    /// [`Self::reading_at`], a read as a file's figures taken to
    /// `read_end_s` ([`Self::reading_as_file`]).
    pub(super) fn reading_to(&self, end_s: f64, read_end_s: f64, average_s: f64) -> LiveReading {
        let mut r = (self.reading_as_file(end_s, read_end_s, average_s)).unwrap_or_else(|| {
            let own = self.own_reading_at(end_s, average_s);
            let held_back =
                self.timing_kept_across_break(end_s - average_s, end_s) || self.taken_after(end_s);
            // One side alone has no figures to hold back, nor any to come.
            let why = measure::no_watch_reason_in(&own.caveats);
            if held_back && why != Some(NoWatchReason::EverySecondBeat) {
                as_file::without_figures(own)
            } else {
                own
            }
        });
        if self.lock_off_standard(end_s) {
            r.read_off_standard();
        }
        // Inside an opened take's other watch no beat is read at the
        // take's rate: that watch's rate is named, never "no regular beat"
        // (Norm on #3450).
        let other = |o: &&crate::other_rate::OtherRate| o.from_s <= end_s && end_s <= o.to_s;
        if let Some(o) = self.log_other_rates.iter().find(other) {
            (r.watch_heard, r.listening) = (false, None);
            (r.caveats).retain(|c| !matches!(c, Caveat::NoWatch { .. }));
            measure::add(&mut r.caveats, (*o).into());
        }
        r
    }

    /// What the figures of [`Self::reading_at`] rest on, as a number that
    /// stays while they do: over the reading and the look back its verdict
    /// is judged from, every beat and the one before, every candidate, the
    /// breaks, the sides told apart, the lock, the beats whose sound is
    /// kept, and the amplitude windows, which a later one may have judged
    /// again; the last minute's too where some figure may be read over it
    /// ([`super::figures::LiveFigures`]); and the masks, cut to the stretch.
    /// None within [`SETTLES_S`] of the newest sound, and while the figures
    /// are a read as a file's, which each read moves. A setting and the
    /// clock are not in it, nor is any "±", which borrows its noise from the
    /// hour around.
    pub fn rests_on(&self, end_s: f64, average_s: f64) -> Option<u64> {
        use std::hash::{Hash, Hasher};
        if self.read_as_a_file() || self.duration_s() - end_s < SETTLES_S {
            return None;
        }
        let from = end_s - measure::amplitude_span_s(average_s).unwrap_or(average_s);
        let from = crate::session::scatter_look_back(from, end_s, 0.0);
        let within = |t: f64| t >= from && t <= end_s;
        let mut on = std::hash::DefaultHasher::new();
        let run = crate::session::stretch_beats(&self.beats, from, end_s);
        let candidates = self.candidates.iter().filter(|c| within(c.time));
        for b in self.beats[run.start.saturating_sub(1)..run.end]
            .iter()
            .chain(candidates)
        {
            (b.index, b.time.to_bits(), b.quality.to_bits()).hash(&mut on);
        }
        for b in self.breaks.iter().filter(|b| within(**b)) {
            b.to_bits().hash(&mut on);
        }
        // Cut, so one still growing past the stretch leaves it standing.
        for m in self.masked.iter().filter(|m| m.0 < end_s && m.1 > from) {
            (m.0.max(from).to_bits(), m.1.min(end_s).to_bits()).hash(&mut on);
        }
        for s in self.sample.items().iter().filter(|s| within(s.0)) {
            (s.0.to_bits(), s.1).hash(&mut on);
        }
        for w in self.amp_within(from, end_s) {
            [w.even_deg, w.odd_deg, w.beat_error_unlock_ms]
                .map(|v| v.map(f64::to_bits))
                .hash(&mut on);
        }
        if let Some(minute) = self.minute_asked(end_s, average_s) {
            minute.from_s.to_bits().hash(&mut on);
            for w in &minute.wins {
                [w.even_deg, w.odd_deg, w.beat_error_unlock_ms]
                    .map(|v| v.map(f64::to_bits))
                    .hash(&mut on);
            }
        }
        let lock = (self.numbered_bph(), self.lock_off_standard(end_s));
        (lock, self.sides_known_at(end_s), self.taken_after(end_s)).hash(&mut on);
        Some(on.finish())
    }

    /// The last minute's windows, where a figure of the reading over
    /// `average_s` may be read over them: fewer than 60% of the windows its
    /// time can hold gave one. Judged on that time alone, never on its cuts,
    /// so a reading found in all its windows costs only their count.
    fn minute_asked(&self, end_s: f64, average_s: f64) -> Option<super::figures::WindowsHeld<'_>> {
        let span_s = measure::amplitude_span_s(average_s).unwrap_or(average_s);
        let own = self.amp_within(end_s - span_s, end_s);
        let both = |w: &&AmplitudeWindow| w.mean().is_some() && w.beat_error_unlock_ms.is_some();
        let coverage = crate::confidence::Coverage {
            windows_used: own.iter().filter(both).count(),
            windows_in_span: (span_s / crate::session::window_part_s(&self.amp)).ceil() as usize,
        };
        coverage.is_thin().then(|| self.minute_held(end_s))
    }

    /// The windows of the last minute up to `end_s`, cut where a reading is:
    /// never across a break, a mask or a pause.
    fn minute_held(&self, end_s: f64) -> super::figures::WindowsHeld<'_> {
        let a = self.stretch_at(end_s - measure::FEW_WINDOWS_SPAN_S, end_s);
        self.windows_held(&a.holes, a.from, end_s)
    }

    /// Where a stopped take's reading over `average_s` ends, and the
    /// reading there, where Average Over does not hold the whole take: at
    /// the watch's last beat ([`crate::beats::last_watch_beat_s`], Norm on
    /// #2081), so a quiet stand's hiss after the watch is lifted, and the
    /// clicks of handling it, move nothing. The good beats after that beat
    /// are split at their pauses ([`crate::clean::paused`]); where one of
    /// those runs, the latest first, is a watch put back, heard on its own
    /// by the test a run not yet judged on a whole window takes
    /// ([`Self::run_heard_alone`]), the reading ends at its last beat
    /// instead, so handling clicks after a return don't hide it (Vernon 177).
    /// Shorter than a piece the fit keeps, that run is no regular beat, too
    /// short ([`NoWatchReason::TooShort`]), at every Average Over: never the
    /// run before the pause (Norm 136's ruling on #2330).
    /// So for the last beats of the watch's own run after a gap no reading
    /// fits across ([`crate::clean::count_unsure`]), fewer than a piece,
    /// where they give no rate and a piece came before the gap (Norm 263
    /// on #3859): a watch heard on its own there is too short; else, a
    /// few ticks of another watch, the reading ends before the gap, or
    /// before the one before it, a piece back at most: heard that long and
    /// not read, it is the watch itself. Where none of them gives a rate or
    /// is a watch on its own, it stays at the last beat, whose reasons say
    /// why (another beat rate heard, say). None where no run of beats is
    /// long enough for a piece. Kept until the analyzer changes, as
    /// [`Self::reading`] is: a window asks for it at least nine times a
    /// frame, and each walks every beat (#4274).
    pub fn stopped_reading_at(&self, average_s: f64) -> Option<(f64, LiveReading)> {
        let key = average_s.to_bits();
        let (of, r) = (self.newest.stopped).get_or_init(|| (key, self.read_stopped(average_s)));
        if *of == key {
            // Every test that reads twice looks for a change that kept it.
            #[cfg(test)]
            assert_eq!(
                format!("{r:?}"),
                format!("{:?}", self.read_stopped(average_s)),
                "a stale stopped reading"
            );
            return r.clone();
        }
        self.read_stopped(average_s)
    }

    /// [`Self::stopped_reading_at`], worked out.
    pub(super) fn read_stopped(&self, average_s: f64) -> Option<(f64, LiveReading)> {
        let mut at = crate::beats::last_watch_beat_s(&self.beats)?;
        let after = (self.beats.iter()).filter(|b| b.is_good() && b.time > at);
        let good: Vec<Beat> = after.copied().collect();
        let runs = good.chunk_by(|x, y| !crate::clean::paused(x, y));
        for run in runs.rev() {
            if self.back_alone(run) {
                let back = run[run.len() - 1].time;
                return Some((back, too_short(self.reading_at(back, average_s))));
            }
        }
        let end = (at, self.reading_at(at, average_s));
        let mut read = end.1.clone();
        while read.rate_s_per_day.is_none() {
            let Some((tail, before)) = self.after_last_gap(at) else {
                return Some(end);
            };
            if self.back_alone(&tail) {
                return Some((at, too_short(read)));
            }
            if end.0 - before > crate::timing::MIN_PIECE_S {
                return Some(end);
            }
            at = before;
            read = self.reading_at(at, average_s);
        }
        Some((at, read))
    }

    /// The good beats up to `at` after the last gap no reading fits across
    /// in the piece before it, and the watch's last beat before that gap:
    /// none where there is no such gap, or no piece of beats before it.
    fn after_last_gap(&self, at: f64) -> Option<(Vec<Beat>, f64)> {
        let end = self.beats.partition_point(|b| b.time <= at);
        let mut tail: Vec<Beat> = Vec::new();
        for (k, b) in self.beats[..end].iter().enumerate().rev() {
            if !b.is_good() {
                continue;
            }
            if let (Some(first), Some(last)) = (tail.last(), tail.first()) {
                if crate::timing::spans_piece(first, last) {
                    return None;
                }
                if crate::clean::count_unsure(b, first) {
                    tail.reverse();
                    let before = crate::beats::last_watch_beat_s(&self.beats[..=k])?;
                    return Some((tail, before));
                }
            }
            tail.push(*b);
        }
        None
    }

    /// Whether the good beats `run` of a stopped take are a watch heard on
    /// its own ([`Self::run_heard_alone`]).
    fn back_alone(&self, run: &[Beat]) -> bool {
        let ([first, .., last], Some(bph)) = (run, self.numbered_bph()) else {
            return false;
        };
        let (start, back) = (first.time, last.time);
        let fit = crate::timing::fit(run, bph);
        let holes = self.stretch_at(start, back).holes;
        self.run_heard_alone(fit.as_ref(), bph, (start, back), &holes)
    }

    /// A reading's drop beat error, `fit`'s, as the take's escapement gives
    /// it ([`crate::escapement::Escapement::drop_beat_error`]), adding to
    /// `caveats` the one an amplitude carries on a co-axial, where an
    /// `amplitude` is shown (#2313).
    fn drop_for(
        &self,
        fit: Option<crate::timing::TimingFit>,
        amplitude: Option<f64>,
        caveats: &mut Vec<Caveat>,
    ) -> Option<f64> {
        let escapement = self.cfg.analysis.amplitude.escapement;
        if let Some(caveat) = escapement.amplitude_caveat(amplitude.is_some()) {
            measure::add(caveats, caveat);
        }
        escapement.drop_beat_error(fit.map(|f| f.beat_error_ms))
    }

    /// Adds to `caveats` the one a reading's beat error from `source`
    /// carries, with the unlock as `figures` found it, as the take's
    /// escapement gives it
    /// ([`crate::escapement::Escapement::beat_error_caveat`]).
    fn say_beat_error(
        &self,
        caveats: &mut Vec<Caveat>,
        source: Option<crate::session::BeatErrorSource>,
        figures: &crate::session::WindowFigures,
        shown: bool,
    ) {
        let escapement = self.cfg.analysis.amplitude.escapement;
        if let Some(caveat) = escapement.beat_error_caveat(source, figures.drop_why(), shown) {
            measure::add(caveats, caveat);
        }
    }

    /// [`Self::reading_at`] from this analyzer's own beats.
    pub(super) fn own_reading_at(&self, end_s: f64, average_s: f64) -> LiveReading {
        self.own_reading(end_s, average_s, true)
    }

    /// [`Self::own_reading_at`], with a long reading on too short a fit
    /// withheld where `fit_span` ([`measure::fit_span::enough`]). A read as
    /// a file asks without it: its figures are the read's, which asks it of
    /// its own beats, never live's own (#2731).
    pub(super) fn own_reading(&self, end_s: f64, average_s: f64, fit_span: bool) -> LiveReading {
        let window_from = end_s - average_s;
        let masked_s = crate::session::masked_within(&self.by_hand, window_from, end_s);
        let st = self.stretch_at(window_from, end_s);
        let (from, span_s) = (st.from, st.span_s);
        let holes = &st.holes;
        let bph = self.numbered_bph_at(end_s);
        let (fit, read_from) = self.figures_over(&st, bph, end_s, average_s);
        let figures = read_from.figures;
        let (run_from, rate_windows) = self.run_rate_windows(&st, bph, end_s);
        // The take's windows the ±s borrow their noise from (#1470): the
        // run's own rate windows when they hold enough.
        let take_rate = (!crate::session::rate_noise_enough(&rate_windows))
            .then(|| self.take_rate_windows(&st, bph, run_from, &rate_windows));
        let take_rate = take_rate.as_deref().unwrap_or(&rate_windows);
        let take_amp = self.take_amplitude_windows(&st, end_s);
        let (amplitude_se, unlock_se) = read_from.pms(&take_amp);
        let mut verdict = self.verdict_at(holes, bph, window_from, end_s, st.listened_s);
        let (watch_heard, finding_beat, fit_waiting) =
            self.heard_sides(&mut verdict, &fit, (end_s, average_s), &st, fit_span);
        let listening = self.listening_at(watch_heard && verdict.awaiting, end_s);
        let read = watch_heard && listening.is_none();
        let heard = |v: Option<f64>| v.filter(|_| read);
        // Figures that name a side wait until the sides are told apart.
        let sides_known = self.sides_known_at(end_s);
        let sided = |v: Option<f64>| heard(v).filter(|_| sides_known);
        let clipped_fraction = st.clipped_fraction();
        let take = measure::TakeWindows {
            rate: take_rate,
            amplitude: &take_amp,
        };
        // The rate the fit reads, on the clock the reading is shown on:
        // the figure, and the beat rate heard a set rate is said to
        // disagree with (Norm 149 on #2941).
        let rate = fit.map(|f| self.on_shown_clock(f.rate_s_per_day, from, end_s));
        let assessment = self.assess_at(
            &st,
            (&rate_windows, &read_from.own.wins, take),
            bph,
            verdict.no_watch,
            (end_s, average_s, rate),
        );
        let mut caveats = assessment.caveats;
        let of = read_from.amplitude();
        crate::session::say_no_amplitude_why_floored(
            &mut caveats,
            &of.wins,
            &figures,
            of.cells,
            read,
        );
        say_why_withheld(&mut caveats, watch_heard, finding_beat, fit_waiting);
        let beat_error_ms = sided(self.drop_for(fit, heard(figures.amplitude_deg), &mut caveats));
        let beat_error_unlock_ms = sided(figures.beat_error_unlock_ms);
        let beat_error_source =
            crate::session::chosen_beat_error(beat_error_unlock_ms, beat_error_ms)
                .map(|(_, source)| source);
        // Said only with beats read: a reading with none, as just after
        // the beat rate is set anew, waits for beats (Walter on #2319).
        let shown = read && sides_known && !no_beat(bph, fit.map_or(0, |f| f.beats_used));
        self.say_beat_error(&mut caveats, beat_error_source, &figures, shown);
        self.window_caveats(&mut caveats, masked_s, end_s);
        let whole = holes.whole(&self.beats, window_from, end_s, GAP_S);
        LiveReading {
            bph_set: self.cfg.analysis.bph,
            time_s: end_s,
            // Never a guess: only a rate heard or set, or the rate of a
            // watch this reading's verdict hears (Norm on #2548).
            bph: (self.lock_bph_at(end_s).or(self.bph).or(self.logged_bph)).or(self
                .guessed_bph
                .filter(|_| watch_heard && listening.is_none())),
            rate_s_per_day: heard(rate),
            beat_error_ms,
            beat_error_unlock_ms,
            beat_error_source,
            amplitude_deg: heard(figures.amplitude_deg),
            amplitude_error_deg: heard(figures.amplitude_deg.and(amplitude_se.ok())),
            amplitude_no_pm: amplitude_se.err().filter(|_| watch_heard),
            amplitude_even_deg: sided(figures.amplitude_even_deg),
            amplitude_odd_deg: sided(figures.amplitude_odd_deg),
            jitter_us: verdict.jitter_us,
            timing_scatter_fraction: verdict.timing_scatter_fraction,
            beats_used: fit.map_or(0, |f| f.beats_used),
            span_s,
            whole,
            snr: self.snr,
            clipped_beats: st.clipped_beats,
            clipped_fraction,
            watch_heard,
            finding_beat,
            fit_waiting,
            rate_error_s_per_day: heard(assessment.confidence.and_then(|c| c.rate.se)),
            rate_no_pm: assessment.confidence.and_then(|c| c.rate.no_pm),
            rate_noise_values: crate::confidence::rate_value_count(take_rate.len())
                .min(crate::confidence::MIN_NOISE_VALUES),
            rate_own_values: crate::confidence::rate_value_count(rate_windows.len()),
            amplitude_values: of.wins.iter().filter(|w| w.mean().is_some()).count(),
            amplitude_noise_values: take_amp
                .iter()
                .filter(|w| w.mean().is_some())
                .count()
                .min(crate::confidence::MIN_NOISE_VALUES),
            beat_error_unlock_error_ms: beat_error_unlock_ms.and(unlock_se.ok()),
            amplitude_over_s: figures.amplitude_deg.and(read_from.amplitude_over_s(end_s)),
            amplitude_not_found: read_from.amplitude_not_found(end_s).filter(|_| read),
            unlock_over_s: beat_error_unlock_ms.and(read_from.unlock_over_s(end_s)),
            caveats,
            listening,
            whole_take: false,
            no_run: false,
            unfitted: listening.is_some()
                && fit.is_none()
                && self.beats[st.lo..st.hi].iter().any(Beat::is_good),
        }
    }

    /// The fit of the reading over `st`, and its window figures: each from
    /// the reading's own windows, or from the last minute's where too few
    /// of its own gave it ([`super::figures::LiveFigures::of`]).
    fn figures_over(
        &self,
        st: &Stretch,
        bph: Option<u32>,
        end_s: f64,
        average_s: f64,
    ) -> (
        Option<crate::timing::TimingFit>,
        super::figures::LiveFigures<'_>,
    ) {
        let (own, amp_beats) = self.amplitude_stretch(st, end_s, average_s);
        // Fitted as every reading of a stretch is (#512). The latest run
        // holds no cut (`stretch_at` starts it after the latest one), so
        // it is fitted whole and its beat error's sign does not turn.
        let crate::session::StretchFits { fit, figures, .. } =
            crate::session::stretch_fits(&self.beats[st.lo..st.hi], bph, &[], &own.wins);
        let figures = match amp_beats {
            Some(r) => crate::session::stretch_fits(&self.beats[r], bph, &[], &own.wins).figures,
            None => figures,
        };
        let figures = super::figures::LiveFigures::of(figures, own, || self.minute_held(end_s));
        (fit, figures)
    }

    /// `rate`, a fit's over beats from `from` to `end_s`, on the clock the
    /// reading is shown on: corrected where a clock is kept.
    fn on_shown_clock(&self, rate: f64, from: f64, end_s: f64) -> f64 {
        self.rate_clock
            .as_ref()
            .map_or(rate, |c| c.correct_rate(rate, from, end_s))
    }

    /// The amplitude windows a reading ending at `end_s` over
    /// `average_s` is read from, with the beats they go with where those
    /// differ from the run's `st`. The amplitude, and the beat error from
    /// the unlock, which come from the same windows, are read over at
    /// least SHORT_SPAN_S: a shorter average holds a window or so, and a
    /// window that missed a side blanked the reading (Norm, #1951). The
    /// rate and the beat error from the drop keep the average chosen. No
    /// window reaches back across the latest cut: the amplitude windows'
    /// grid starts again at each cut, and `stretch_windows` keeps only
    /// windows clear of every hole, so a jump in a recording read whole
    /// falls between two.
    fn amplitude_stretch(
        &self,
        st: &Stretch,
        end_s: f64,
        average_s: f64,
    ) -> (
        super::figures::WindowsHeld<'_>,
        Option<std::ops::Range<usize>>,
    ) {
        let longer =
            measure::amplitude_span_s(average_s).map(|s| self.stretch_at(end_s - s, end_s));
        // The longer stretch's own holes: a gap before the average's
        // start but within the 10 s is not in `st`'s.
        let (from, holes) = longer
            .as_ref()
            .map_or((st.from, &st.holes), |a| (a.from, &a.holes));
        let held = self.windows_held(holes, from, end_s);
        (held, longer.map(|a| a.lo..a.hi))
    }

    /// The amplitude windows of the stretch from `from` to `end_s`, clear of
    /// `holes`, and the 2 s cells they are counted against.
    fn windows_held(&self, holes: &Cuts, from: f64, end_s: f64) -> super::figures::WindowsHeld<'_> {
        let part = crate::session::window_part_s(&self.amp);
        super::figures::WindowsHeld {
            wins: crate::session::stretch_windows(holes, self.amp_within(from, end_s), from, end_s),
            cells: crate::session::window_cells(holes, self.duration_s(), part, from, end_s),
            from_s: from.max(0.0),
        }
    }

    /// The amplitude windows whose midpoint lies from `from_s` up to but
    /// not at `to_s`, found by halving: the only ones
    /// [`crate::session::window_in`] can take for that stretch. `amp` is
    /// kept in order of midpoint: listening adds each pass's windows after
    /// the last, and [`Self::from_log`] sorts a log's. Filtering every
    /// window of a 65 h take for each of a trend's 4,000 readings held
    /// the window for seconds after a mask (#978).
    pub(super) fn amp_within(&self, from_s: f64, to_s: f64) -> &[AmplitudeWindow] {
        let lo = self.amp.partition_point(|w| amp_mid(w) < from_s);
        let hi = self.amp.partition_point(|w| amp_mid(w) < to_s);
        &self.amp[lo..hi.max(lo)]
    }

    /// The stretch read at `end_s` over the averaging time from
    /// `window_from`.
    pub(super) fn stretch_at(&self, window_from: f64, end_s: f64) -> Stretch {
        // Breaks and masked stretches cut the readings: they start again
        // at the latest one's end, and inside a masked one there is nothing
        // to read. So does a pause between beats (clean::GAP_S).
        let holes = self.cuts();
        // The sound heard over the averaging time, since the start or the
        // latest break.
        let since = holes.stretch_from(end_s).max(0.0);
        let listened_s = (end_s - window_from.max(since).max(0.0)).max(0.0);
        // Only the latest unbroken run of beats.
        let cut = holes.run_cut(&self.beats, window_from, end_s);
        let from = window_from.max(cut);
        // The stretch's beats and windows as a saved reading takes them.
        let std::ops::Range { start: lo, end: hi } =
            crate::session::stretch_beats(&self.beats, from, end_s);
        let span_s = if lo < hi {
            end_s - self.beats[lo].time.max(from)
        } else {
            0.0
        };
        let clipped_beats = self.clipped.partition_point(|&t| t < end_s)
            - self
                .clipped
                .partition_point(|&t| t < self.beats.get(lo).map_or(end_s, |b| b.time.min(end_s)));
        Stretch {
            holes,
            listened_s,
            from,
            lo,
            hi,
            span_s,
            clipped_beats,
        }
    }

    /// A reading's caveats of its window: the seconds masked by hand in
    /// it, and the rebuild's, where it kept its lock template.
    fn window_caveats(&self, caveats: &mut Vec<Caveat>, masked_s: f64, end_s: f64) {
        if masked_s > 0.0 {
            measure::add(caveats, Caveat::Masked { seconds: masked_s });
        }
        self.add_rebuild_caveat(end_s, caveats);
    }

    /// Whether one side of the watch alone is heard over the look back of a
    /// reading ending at `end_s`, since the latest break
    /// ([`measure::one_side::heard`]).
    fn one_side_heard(&self, bph: Option<u32>, end_s: f64) -> bool {
        let heard_since = self.heard_cuts(end_s).look_back_from(end_s);
        let from_s = heard_since.max(end_s - SCATTER_LOOKBACK_S);
        let beats = &self.beats[..self.beats.partition_point(|b| b.time <= end_s)];
        bph.is_some_and(|b| measure::one_side::heard(beats, from_s, b))
    }

    /// [`Self::heard_fitted`], unless one side of the watch alone is heard,
    /// by `verdict` or, with no figures or none yet, by
    /// [`Self::one_side_heard`]: it brings none however long the wait, so
    /// `verdict` is that and nothing is waited for (#4355). A watch at
    /// another rate than the one set gives such beats too, as one at half
    /// of it does: where that rate is named already, beside a beat being
    /// found or places skipped, it stays (Norm 263 on #4413).
    fn heard_sides(
        &self,
        verdict: &mut Verdict,
        fit: &Option<crate::timing::TimingFit>,
        (end_s, average_s): (f64, f64),
        st: &Stretch,
        fit_span: bool,
    ) -> (bool, bool, bool) {
        use NoWatchReason::{EverySecondBeat, SkipsPlaces};
        let said = self.heard_fitted(verdict, fit.as_ref(), (end_s, average_s), st, fit_span);
        let no_figures = said.1 || fit.is_none();
        let one_side = verdict.no_watch == Some(EverySecondBeat)
            || (no_figures
                && verdict.no_watch != Some(SkipsPlaces)
                && self.one_side_heard(self.numbered_bph_at(end_s), end_s)
                && (self.set_rate_heard(end_s, Some(SkipsPlaces), None)).is_none());
        if !one_side {
            return said;
        }
        verdict.no_watch = Some(EverySecondBeat);
        (false, false, false)
    }

    /// [`Self::heard_or_found`], where `fit_span`, with a long reading on a
    /// second or two of the beats of `st` withheld: as short a fit as a 2 s
    /// reading, it gives no figures (Norm 119 on #2731). Its fitted beats
    /// arriving, the beat is being found; lost early in the window, no
    /// watch is heard over it. A reading still waiting for its verdict is
    /// not asked: it waits. The third is [`LiveReading::fit_waiting`].
    /// Good beats arriving with no fit yet, as just after a mask or a
    /// dropout, are a beat being found as well, at every Average Over:
    /// never no beats heard over them (Norm 260 on #3363), unless the
    /// figures are a read as a file's.
    fn heard_fitted(
        &self,
        verdict: &Verdict,
        fit: Option<&crate::timing::TimingFit>,
        (end_s, average_s): (f64, f64),
        st: &Stretch,
        fit_span: bool,
    ) -> (bool, bool, bool) {
        let (bph, at) = (self.numbered_bph_at(end_s), (end_s, average_s));
        let (heard, found) = self.heard_or_found(verdict, fit, bph, at, &st.holes);
        let beats = &self.beats[st.lo..st.hi];
        // Arriving: its good beats run on to the reading's end, within
        // the gap that cuts a run; a watch's last beats leaving the
        // window are no beat heard (Norm 261 on #3369).
        let arriving = (beats.iter().rev().find(|b| b.is_good()))
            .is_some_and(|b| end_s - b.time <= crate::clean::COUNT_GAP_S);
        // Read as a file (no `fit_span`), the figures are the read's, not
        // this fit's.
        if fit_span && heard && !verdict.awaiting && fit.is_none() && arriving {
            return (false, true, true);
        }
        // Refitted only where the rule can apply: a long reading heard.
        if !(fit_span && heard && !verdict.awaiting && average_s >= measure::SHORT_SPAN_S) {
            return (heard, found, false);
        }
        let ends = measure::fit_span::fitted_ends(beats);
        if measure::fit_span::enough(average_s, ends) {
            return (heard, found, false);
        }
        (
            false,
            found || measure::fit_span::arriving(ends, end_s),
            true,
        )
    }

    /// Whether a watch is heard by `verdict`, and where not, whether the
    /// run fitted as `fit` is a beat being found ([`Self::young_regular_run`]).
    /// One arriving after a pause is not heard until it is read (#2257).
    fn heard_or_found(
        &self,
        verdict: &Verdict,
        fit: Option<&crate::timing::TimingFit>,
        bph: Option<u32>,
        at: (f64, f64),
        holes: &Cuts,
    ) -> (bool, bool) {
        let Some(pause) = verdict.arriving else {
            let heard =
                verdict.no_watch.is_none() && self.run_since_jump_heard(fit, bph, at.0, holes);
            return (heard, !heard && self.young_regular_run(fit, bph, at, holes));
        };
        // Arriving: found while its run since the pause is regular, or too
        // short yet to fit, by the test the stopped read's reason uses.
        let lo = self.beats.partition_point(|b| b.time < pause);
        let hi = self.beats.partition_point(|b| b.time <= at.0);
        let good: Vec<Beat> = self.beats[lo..hi]
            .iter()
            .filter(|b| b.is_good())
            .copied()
            .collect();
        let found = bph.is_some_and(|b| {
            let run = crate::timing::fit(&good, b);
            run.is_none() || measure::regular_run(run.as_ref(), b)
        });
        (false, found)
    }

    /// Whether the run a reading ending at `end_s` is fitted as `fit` is
    /// heard where it began at a jump in the beats too recent to hold a
    /// whole scatter window of its own (#2720). The verdict looks back past
    /// a jump to the windows before it ([`Self::verdict_since`]), so on its
    /// own it would hear the watch of before the jump in a run of noise
    /// after it, and a rate off by hundreds of s/d would be read from that
    /// noise. Such a run is heard only where it is regular itself, by the
    /// rule every reader uses ([`measure::regular_run`]). A run that holds
    /// a whole window is judged by its windows, as before, and so is one
    /// with too few beats to fit, which gives no figures anyway.
    fn run_since_jump_heard(
        &self,
        fit: Option<&crate::timing::TimingFit>,
        bph: Option<u32>,
        end_s: f64,
        holes: &Cuts,
    ) -> bool {
        let since = holes.stretch_from(end_s);
        let at_jump = self.intrinsic_breaks.contains(&since);
        let judged = || {
            crate::session::holds_scatter_window(
                holes,
                since,
                end_s,
                measure::RATE_WINDOW_S,
                measure::RATE_WINDOW_STEP_S,
            )
        };
        // No fit, no figures: the verdict stands as it was.
        let regular = || fit.is_none() || bph.is_some_and(|b| measure::regular_run(fit, b));
        !at_jump || judged() || regular()
    }

    /// Whether the run a reading ending at `end_s` is fitted on is heard
    /// on its own and began within [`FINDING_S`]: after a pause in the
    /// beats, or after the take's start, inside that time (#2008).
    fn young_regular_run(
        &self,
        fit: Option<&crate::timing::TimingFit>,
        bph: Option<u32>,
        (end_s, average_s): (f64, f64),
        holes: &Cuts,
    ) -> bool {
        let (Some(fit), Some(b)) = (fit, bph) else {
            return false;
        };
        let look_from = end_s - finding_s(average_s);
        let cut = holes.run_cut(&self.beats, look_from, end_s).max(look_from);
        let first = self.beats.partition_point(|x| x.time < cut);
        let Some(start) = self.beats.get(first).map(|x| x.time) else {
            return false;
        };
        let began_after_quiet = look_from <= 0.0 || start - look_from > GAP_S;
        // Heard on its own by the rule every reader uses: its scatter, and
        // from the doubt line up its beats' sound, which can veto (Norm:
        // stand noise scatters under 2% often, #675). Not yet judged on a
        // whole window, it says a beat is heard only where its sound says
        // a watch, not merely where nothing says otherwise (#2014).
        began_after_quiet && self.run_heard_alone(Some(fit), b, (start, end_s), holes)
    }

    /// Whether the run of beats from `start_s` to `end_s`, fitted as `fit`
    /// at `bph`, is a watch heard on its own: a [`measure::regular_run`]
    /// whose own verdict finds no watch missing, judged on a whole window
    /// or, where none fits yet, by its beats' averaged sound showing a
    /// watch (Norm: stand noise scatters under 2% often, #675; #2014). The
    /// one test of a run not yet judged on a whole window: live's Finding
    /// the Beat ([`Self::young_regular_run`]) and a stopped card's return
    /// ([`Self::stopped_reading_at`], Norm 136 on #2330).
    fn run_heard_alone(
        &self,
        fit: Option<&crate::timing::TimingFit>,
        bph: u32,
        (start_s, end_s): (f64, f64),
        holes: &Cuts,
    ) -> bool {
        if !measure::regular_run(fit, bph) {
            return false;
        }
        let v = self.verdict_since(holes, Some(bph), (start_s, end_s), end_s - start_s, start_s);
        v.no_watch.is_none() && (v.assessed || v.beat_sound == Some(true))
    }

    /// Whether a watch is heard at `end_s`, and the beats' scatter it is
    /// judged from.
    fn verdict_at(
        &self,
        holes: &Cuts,
        bph: Option<u32>,
        window_from: f64,
        end_s: f64,
        listened_s: f64,
    ) -> Verdict {
        let heard_since = self.heard_cuts(end_s).look_back_from(end_s).max(0.0);
        self.verdict_since(holes, bph, (window_from, end_s), listened_s, heard_since)
    }

    /// [`Self::verdict_at`] over the sound heard since `heard_since`.
    fn verdict_since(
        &self,
        holes: &Cuts,
        bph: Option<u32>,
        (window_from, end_s): (f64, f64),
        listened_s: f64,
        heard_since: f64,
    ) -> Verdict {
        // Beats scattered like noise are no regular beat: no readings, as
        // `analyze` gives none. Under 10 s of sound it is not assessed.
        // The scatter is a saved reading's, from the 10 s windows over all
        // the sound heard since the latest break (a mask is skipped by the
        // windows, not a cut, #2029), not the latest
        // run's alone: a short regular run at the end of noise is no watch
        // (#679, #680). A jump in the beats is no break in the sound, so
        // the windows skip it but still look back past it. The sound heard
        // before a regular beat was found counts by its peaks (the
        // candidates), as a saved reading logs them. It looks back at
        // least SCATTER_LOOKBACK_S, so a 10 s average holds a whole window,
        // from the tiling point at or before that (#636), as session's
        // windows lie on the same tiling: so the sound before a jump in
        // the beats gets its own whole window.
        // Within that of a break, before a window can be whole, regularity
        // is not assessed; past it, no whole window is noise.
        let scatter_from = crate::session::scatter_look_back(window_from, end_s, heard_since);
        let scatter = bph.map_or_else(Vec::new, |b| {
            crate::session::scatter_windows(
                holes,
                &self.heard_peaks(scatter_from, end_s, b),
                b,
                scatter_from,
                end_s,
                crate::session::window_part_s(&self.amp),
            )
        });
        let jitter_us = crate::session::scatter_jitter_us(&scatter);
        // Judged over the sound its scatter is read from, its look back,
        // not the reading's own span: whether a watch is heard does not
        // depend on how it is averaged. A 2 s average of an empty stand
        // scattering 4% of a beat over its look back was not judged, so
        // its strip drew the noise as a watch (#1965).
        let judged_s = judged_s(!scatter.is_empty(), end_s, scatter_from, heard_since, holes);
        // Its look back always holds a whole window past a cut's first
        // SCATTER_LOOKBACK_S, before which `judged_s` is 0 (#1688).
        let assessed = measure::regularity_assessed(judged_s, true);
        let timing_scatter_fraction =
            bph.and_then(|b| crate::beats::timing_scatter_fraction(jitter_us, b));
        // Where the timing can't say, the beats' averaged sound, from the
        // take's sample of beat sound, says whether a watch is heard: over
        // the beats the scatter is read from, as a saved reading judges
        // its stretch's ([`BeatLog::beat_sound`]), not the latest run's.
        let sound_beats = crate::session::stretch_beats(&self.beats, scatter_from, end_s);
        let beat_sound = match (bph, &self.beats[sound_beats]) {
            (Some(b), [first, .., last]) if measure::beat_sound_needed(jitter_us, b, assessed) => {
                let answered = crate::sound_answers::verdict(
                    self.sound_answers.answers(),
                    (scatter_from, end_s),
                    &[heard_since],
                    &self.masked,
                );
                let snips: Vec<(f64, bool, &[f32])> = self
                    .sample
                    .items()
                    .iter()
                    .filter(|s| s.0 >= first.time && s.0 <= last.time)
                    .filter(|s| !crate::session::in_mask(&self.masked, s.0))
                    .map(|s| (s.0, s.1, s.2.as_slice()))
                    .collect();
                answered.or_else(|| {
                    measure::stretch_beat_sound(
                        &snips,
                        first.time,
                        last.time,
                        self.fs,
                        b,
                        &self.cfg.analysis.amplitude,
                    )
                })
            }
            _ => None,
        };
        let reason = match bph {
            // Its runs from the latest break, counted from its look back:
            // a run the look back cuts is no short run (Norm on #2311).
            Some(b) => match measure::no_watch_reason_of(
                jitter_us,
                (b, self.only_guessed_at(end_s)),
                (assessed, beat_sound),
                (
                    &self.beats[crate::session::stretch_beats(&self.beats, heard_since, end_s)],
                    scatter_from,
                ),
            ) {
                // A regular run since a pause, with the watch heard just
                // before it, is the watch still heard (Norm 261 on #3371).
                Some(NoWatchReason::TooShort)
                    if self.heard_before_pause(holes, b, end_s, heard_since) =>
                {
                    None
                }
                r => r,
            },
            // No beat rate found: judged on the sound it would have been
            // judged over, its look back too, as a 10 s average is (#1965).
            None => {
                let back_s = end_s
                    - scatter_from
                    - crate::session::masked_within(&self.masked, scatter_from, end_s);
                measure::regularity_assessed(listened_s.max(back_s), true)
                    .then_some(NoWatchReason::Scatter)
            }
        };
        let (no_watch, awaiting) =
            measure::verdict_heard(self.heard_cuts(end_s).heard_s(end_s), reason);
        Verdict {
            jitter_us,
            timing_scatter_fraction,
            arriving: self.arriving(&scatter, heard_since, end_s),
            no_watch,
            awaiting,
            assessed,
            beat_sound,
        }
    }

    /// Whether the watch was heard just before the run of good beats a
    /// reading ending at `end_s` is in began after a pause: a whole scatter
    /// window since `heard_since` (the latest heard break) heard it and
    /// ended within [`SCATTER_LOOKBACK_S`] before the run's first good beat,
    /// a pause shorter than the look back. It is asked only where no window
    /// fits over the run and the run is regular ([`NoWatchReason::TooShort`]),
    /// so the run keeps the watch heard while it stays unbroken and
    /// regular, until its own windows judge it: whether it is heard does
    /// not turn on whether the beats before the pause are still in the
    /// reading's look back. Its figures wait for 4 s of fitted beats
    /// ([`measure::fit_span`]), as after a mask (Norm 261 on #3371, as
    /// amended). A run that isn't regular is never asked: it is noise, as
    /// after a jump (#2720).
    fn heard_before_pause(&self, holes: &Cuts, bph: u32, end_s: f64, heard_since: f64) -> bool {
        let beats = &self.beats[crate::session::stretch_beats(&self.beats, heard_since, end_s)];
        let good: Vec<Beat> = beats.iter().filter(|b| b.is_good()).copied().collect();
        let Some(pause) = crate::clean::beat_pauses(&good).next_back() else {
            return false;
        };
        let Some(run) = good.iter().find(|b| b.time >= pause).map(|b| b.time) else {
            return false;
        };
        // The windows starting from here end within the look back of it.
        let from = (run - SCATTER_LOOKBACK_S - measure::RATE_WINDOW_S).max(heard_since);
        let windows = crate::session::scatter_windows(
            holes,
            &self.heard_peaks(from, run, bph),
            bph,
            from,
            run,
            crate::session::window_part_s(&self.amp),
        );
        crate::beats::watch_heard(crate::session::scatter_jitter_us(&windows), bph)
    }

    /// Where the watch heard by `end_s` is arriving from, after a pause of
    /// [`ARRIVING_PAUSE_S`] or more in its good beats since `heard_since`:
    /// the first beat after it, where no `scatter` window has fitted over
    /// the beats after the pause, and the pause ended under
    /// [`SCATTER_LOOKBACK_S`] ago. A saved read's verdict rests on the
    /// windows it fits, and none fits across a pause, so the run after one
    /// is read once a window fits over it; until then it adds nothing to
    /// the figures, however long the sound before the pause (Norm on
    /// #2257). A jump in the beats, with a shorter pause or none, is not
    /// one (#1170).
    fn arriving(
        &self,
        scatter: &[crate::timing::WindowFit],
        heard_since: f64,
        end_s: f64,
    ) -> Option<f64> {
        let lo = self.beats.partition_point(|b| b.time < heard_since);
        let hi = self.beats.partition_point(|b| b.time <= end_s);
        // Walked back from the end, only as far as a pause ending within
        // the look back: the work is the look back's, not the take's.
        let since = end_s - SCATTER_LOOKBACK_S;
        let mut good = self.beats[lo..hi].iter().rev().filter(|b| b.is_good());
        let mut later = good.next()?;
        let pause = loop {
            if later.time <= since {
                return None;
            }
            let b = good.next()?;
            // A pause a mask lies in is the mask's, not the watch's (#2257).
            if later.time - b.time >= ARRIVING_PAUSE_S
                && crate::session::masked_within(&self.masked, b.time, later.time) == 0.0
            {
                break later.time;
            }
            later = b;
        };
        // A window fitted over the beats after the pause: none spans it.
        (!scatter.iter().any(|w| w.end_s > pause)).then_some(pause)
    }
}

/// Takes the verdict of no watch out of the `caveats` of a reading that is
/// finding the beat: that is a wait, never beside a verdict on the same
/// sound (Norm 261, #3380). Two reasons are no such verdict, and are said:
/// beats that came regularly in a run too short to read (Norm 261 on
/// #3371), and places skipped at a set rate beside the rate the watch is
/// heard at, which they are the reason for (Norm 142 on #2904).
pub(super) fn drop_no_watch_verdict(caveats: &mut Vec<Caveat>) {
    let other_rate = (caveats.iter()).any(|c| matches!(c, Caveat::SetRateDisagrees { .. }));
    caveats.retain(|c| match c {
        Caveat::NoWatch { reason } => {
            reason.beats_were_regular() || (other_rate && *reason == NoWatchReason::SkipsPlaces)
        }
        _ => true,
    });
}

/// Puts right why a reading with no watch heard gives no figures: none
/// said where the beat is being found ([`drop_no_watch_verdict`]).
/// Withheld by the fit-span rule with no beat being found, its watch was
/// lost early in its window: no watch heard over it, with
/// [`NoWatchReason::StopsEarly`] (Norm 261 on #3375).
fn say_why_withheld(
    caveats: &mut Vec<Caveat>,
    watch_heard: bool,
    finding_beat: bool,
    fit_waiting: bool,
) {
    if finding_beat {
        drop_no_watch_verdict(caveats);
    } else if fit_waiting && !watch_heard {
        let reason = NoWatchReason::StopsEarly;
        measure::add(caveats, Caveat::NoWatch { reason });
    }
}

/// `r`, a stopped card's reading at a return shorter than a piece the fit
/// keeps: no figures, and no regular beat, too short (#2257's reason),
/// never Finding the Beat or Listening, as the stopped take can't wait for
/// more (Norm 136 on #2330).
fn too_short(r: LiveReading) -> LiveReading {
    let mut r = LiveReading {
        finding_beat: false,
        fit_waiting: false,
        listening: None,
        ..as_file::without_figures(r)
    };
    measure::say_no_watch(&mut r.caveats, NoWatchReason::TooShort);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stopped card's return too short to read says that alone, whatever
    /// reason it had before, and keeps its other caveats.
    #[test]
    fn a_return_too_short_gives_that_reason_alone() {
        let mut r = LiveAnalyzer::new(48_000, LiveConfig::default()).reading(10.0);
        let other = Caveat::SetRateDisagrees { heard: 21_600 };
        let said = |reason| Caveat::NoWatch { reason };
        r.caveats = vec![said(NoWatchReason::SkipsPlaces), other];
        let mut got = too_short(r).caveats;
        got.sort_by_key(|c| *c == other);
        assert_eq!(got, [said(NoWatchReason::TooShort), other]);
    }
}
