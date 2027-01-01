//! Auto's rate at a pause is the watch's (#2112, #2114). A watch lifted
//! off the stand leaves a quiet stand: after 5 s of it Auto lets its
//! rate go ([`LiveAnalyzer::quiet_pass`]), and the stand's own noise (a USB hum, say) can be
//! locked on to at a rate of its own. Every reading of the take is then
//! read at that rate, or at none, though no watch beat at it. So at a
//! pause the rate, and the template it was heard with, go back to the
//! rate heard as a watch longest ([`beats::watch_heard_s`]; Norm on
//! #2142), so noise heard after the watch takes its place only by being
//! heard as a watch for longer.
//! Listening again goes on from there, as from any lock.

use super::*;

/// How long passes must name one rate alone, seconds, before listening on
/// Auto locks on at it by uneven beats, where the timing last heard a watch
/// at another ([`LiveAnalyzer::may_lock`], Norm on #3846). Over 72 made-up
/// uneven watches, wrong locks fall from 152 with no wait to 9 with 6 s.
const OTHER_RATE_NAMED_S: f64 = 6.0;

/// The share of a guessed rate's beats a pass must find for its guess to
/// count against the rate the passes before it named
/// ([`LiveAnalyzer::may_lock`], Norm on #3912). Over a made-up limping
/// 18,000 watch, stray guesses found 4 to 8 of 22 or 24 beats, and guesses
/// of its own rate 17 to 20 of 20.
const STRAY_GUESS_SHARE: f64 = 0.4;

/// One lock Auto found: from when its beats count, its rate, the
/// template it heard them with, and how the Tick and Tock stood before
/// it.
#[derive(Debug, Clone)]
struct Lock {
    from_s: f64,
    bph: u32,
    template: crate::templates::Template,
    /// With a rate set, the rate guessed from the sound it locked on in,
    /// read without the set rate ([`beats::guess_bph`]): what
    /// [`crate::set_rate::disagrees_with`] judges the set rate against.
    guessed: Option<u32>,
    /// From when `guessed` is known to be one side's of the watch alone
    /// ([`crate::set_rate::from_one_side`]), seconds: from there on it is
    /// not held against the rate set.
    one_sides_from: Option<f64>,
    /// The pieces of the lock's beats judged for it.
    pieces_judged: u32,
    /// The Tick and Tock check, profiles and the snippets they are cut
    /// from, as they stood when the lock was found: put back when the
    /// lock is let go with every lock after it.
    before: Box<Sided>,
    /// Whether the template built again from its first chunk was refused
    /// ([`Locks::keep_template`]).
    kept_template: bool,
}

/// How the Tick and Tock, and the silence, stood at a moment ([`Lock::before`]).
#[derive(Debug, Clone)]
struct Sided {
    sides: beats::SideCheck,
    profiles: [Option<TickProfile>; 2],
    snippets: VecDeque<(f64, bool, UnlockWindow, Vec<f32>)>,
    /// Where the latest digital silence ended, seconds.
    silence_to: Option<f64>,
}

/// Auto's locks so far, oldest first.
#[derive(Debug, Clone, Default)]
pub(super) struct Locks(Vec<Lock>);

impl Locks {
    /// How many locks there have been.
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    /// The rate the latest lock's beats are numbered at, though it has been
    /// let go since.
    pub(super) fn held_bph(&self) -> Option<u32> {
        self.0.last().map(|l| l.bph)
    }

    /// Forget the locks after the first `n`: a lock whose beats were not
    /// taken after all.
    pub(super) fn truncate(&mut self, n: usize) {
        self.0.truncate(n);
    }

    /// The latest lock keeps the template it was found with, the one built
    /// again being worse (#1500): its readings say so.
    pub(super) fn keep_template(&mut self) {
        if let Some(l) = self.0.last_mut() {
            l.kept_template = true;
        }
    }
}

impl LiveAnalyzer {
    /// Auto has just locked on: its beats from `from_s` on are read at
    /// this rate, with this template. With a rate set, the rate the
    /// pass's envelope `env` sounds like is guessed too, once per lock.
    /// Locks follow one another: one is noted from no earlier than the
    /// last began, which the spans between them ([`Self::spans_where`])
    /// take for granted. A lock by the timing judges the 10 s before its
    /// pass and could start before a lock found and let go inside them:
    /// a watch with 2 s of zeros 3 s in, at 16 dB, was locked at 3.25 s
    /// and by the timing from 0.25 s, and the span between them ran
    /// backwards (#2926).
    pub(super) fn note_lock(&mut self, from_s: f64, env: &[f32]) {
        let from_s = self.locks.0.last().map_or(from_s, |l| from_s.max(l.from_s));
        if let (Some(bph), Some(template)) = (self.bph, &self.template) {
            let guessed = self
                .cfg
                .analysis
                .bph
                .map(|_| beats::guess_bph(env, self.fs));
            self.locks.0.push(Lock {
                from_s,
                bph,
                template: template.clone(),
                guessed,
                one_sides_from: None,
                pieces_judged: 0,
                before: self.sided_now(),
                kept_template: false,
            });
        }
    }

    /// The stretches heard at one beat rate, in time order: each from where
    /// it starts to where the next does, seconds, with its rate (Norm on
    /// #3450). A lock at another rate starts one; a lock found again at the
    /// same rate runs on in its own. The first reaches back without end and
    /// the last on without end, so every time lies in one. None with no lock
    /// of this engine's.
    fn rate_stretches(&self) -> Vec<(f64, f64, u32)> {
        let mut out: Vec<(f64, f64, u32)> = Vec::new();
        for l in &self.locks.0 {
            match out.last_mut() {
                Some(last) if last.2 == l.bph => {}
                Some(last) => {
                    last.1 = l.from_s;
                    out.push((l.from_s, f64::INFINITY, l.bph));
                }
                None => out.push((f64::NEG_INFINITY, f64::INFINITY, l.bph)),
            }
        }
        out
    }

    /// The stretch at one beat rate ([`Self::rate_stretches`]) that holds
    /// `t`, start and end: all time with no lock of this engine's.
    pub(super) fn rate_stretch_at(&self, t: f64) -> (f64, f64) {
        (self.rate_stretches().iter().rev())
            .find(|s| s.0 <= t)
            .map_or((f64::NEG_INFINITY, f64::INFINITY), |s| (s.0, s.1))
    }

    /// Where the stretch at the rate held now starts, seconds.
    pub(super) fn rate_since(&self) -> f64 {
        self.rate_stretch_at(f64::INFINITY).0
    }

    /// The beat rate of the lock a reading ending at `t` is read at: the
    /// one that holds then ([`Self::rate_stretches`]). None with no lock of
    /// this engine's.
    pub(super) fn lock_bph_at(&self, t: f64) -> Option<u32> {
        (self.rate_stretches().iter().rev())
            .find(|s| s.0 <= t)
            .map(|s| s.2)
    }

    /// Where the beat rate heard changed, each a cut no reading, fit or
    /// window reaches across (Norm on #3450).
    pub(super) fn rate_cuts(&self) -> impl Iterator<Item = Break> {
        let cut = |s: (f64, f64, u32)| Break {
            audio_s: s.0,
            gap_s: 0.0,
        };
        self.rate_stretches().into_iter().skip(1).map(cut)
    }

    /// Where the sound of the watch heard at `t` starts, a cut in the
    /// sound where another one was read before it at another rate: where
    /// its stretch at one beat rate does, or at the end of a digital
    /// silence since the other watch's last beat, all the sound after it
    /// being the new watch's before its lock too (#2801). Its 10 s verdict
    /// is counted from there. None in the first stretch.
    pub(super) fn other_watch_to(&self, t: f64) -> Option<Break> {
        let (from, _) = self.rate_stretch_at(t);
        let lock = self.locks.0.iter().find(|l| l.from_s == from)?;
        let before = &self.beats[..self.beats.partition_point(|b| b.time < from)];
        let silence_to = (lock.before.silence_to)
            .filter(|&s| beats::last_watch_beat_s(before).is_some_and(|b| b < s));
        Some(Break {
            audio_s: silence_to.map_or(from, |s| s.min(from)),
            gap_s: 0.0,
        })
    }

    /// The stretches heard at another beat rate than the latest lock's,
    /// start and end in seconds: another watch's, which whatever reads all
    /// that is heard at one rate leaves out as a mask is (Norm on #3450).
    /// An opened take's log names its own ([`Self::log_other_rates`]).
    pub fn other_rate_spans(&self) -> Vec<(f64, f64)> {
        let held = self.rate_stretches().last().map(|s| s.2);
        held.map_or_else(Vec::new, |bph| self.spans_not_at(bph))
    }

    /// The stretches heard at another beat rate than `bph`, start and end
    /// in seconds: their beats are numbered at that rate, so a reading at
    /// `bph` across one is thousands of s/d off (#4081).
    pub fn spans_not_at(&self, bph: u32) -> Vec<(f64, f64)> {
        (self.rate_stretches().into_iter())
            .filter(|s| s.2 != bph)
            .map(|(a, b, _)| (a.max(0.0), b.min(self.duration_s())))
            .collect()
    }

    /// The amplitude windows kept, read again at a lift angle changed from
    /// `old` ([`amplitude::relift`]): each stretch at one beat rate at its
    /// own watch's period, a swing being two beats of it (#2228, #3450).
    /// Returns that swing, seconds, of the watch heard now, the last
    /// stretch's: fitted over its every beat, so not fitted again (#3572).
    pub(super) fn relift_windows(&mut self, old: f64, lift_deg: f64) -> Option<f64> {
        let mut stretches = self.rate_stretches();
        if stretches.is_empty() {
            let all = |b| (f64::NEG_INFINITY, f64::INFINITY, b);
            stretches.extend(self.numbered_bph().map(all));
        }
        let escapement = self.cfg.analysis.amplitude.escapement;
        let mut last = None;
        for (from, to, bph) in stretches {
            let a = self.beats.partition_point(|b| b.time < from);
            let z = self.beats.partition_point(|b| b.time < to);
            let osc_period_s = 2.0 * crate::timing::own_beat_period_s(&self.beats[a..z], bph);
            let wins = self.windows_in((from, to));
            amplitude::relift(&mut self.amp[wins], osc_period_s, old, lift_deg, escapement);
            last = Some(osc_period_s);
        }
        last
    }

    /// The amplitude windows of the stretch at one beat rate `from` to `to`
    /// ([`Self::rate_stretch_at`]): one over its start is its own, never the
    /// stretch's before it.
    pub(super) fn windows_in(&self, (from, to): (f64, f64)) -> std::ops::Range<usize> {
        let a = self.amp.partition_point(|w| w.end_s <= from);
        let z = self.amp.partition_point(|w| w.end_s <= to);
        a..z
    }

    /// The lock that holds at `t` (the latest found by then) and its rate
    /// ([`crate::timing::lock_rate`]): on its first
    /// [`beats::GUESS_SPAN_S`] of beats, or on all of them up to `t` while
    /// it has fewer. None for beats in no lock of this engine's.
    fn lock_and_rate_at(&self, t: f64) -> Option<(&Lock, Option<f64>)> {
        let locks = &self.locks.0;
        let i = locks.iter().rposition(|l| l.from_s <= t)?;
        let lock = &locks[i];
        let to = locks.get(i + 1).map_or(t, |n| n.from_s.min(t));
        let beats = &self.beats[self.beats_from_to(lock.from_s, to)];
        let rate = crate::timing::lock_rate(beats, lock.bph, &self.lock_cuts(beats));
        Some((lock, rate))
    }

    /// Where a lock's rate ([`crate::timing::lock_rate`]) over `beats` is
    /// cut: live's breaks and every pause in its first
    /// [`beats::GUESS_SPAN_S`] of beats, the span the rate reads, by the one
    /// rule a saved read's lock is cut by ([`crate::analysis::lock_cuts`];
    /// Norm on #2405, #2802).
    fn lock_cuts(&self, beats: &[Beat]) -> Vec<f64> {
        let t0 = beats.first().map_or(0.0, |b| b.time);
        let span = &beats[..beats.partition_point(|b| b.time < t0 + beats::GUESS_SPAN_S)];
        crate::analysis::lock_cuts(&self.breaks, span)
    }

    /// The beat rate heard that the rate set disagrees with at `t`
    /// ([`crate::set_rate::disagrees_with`], Norm on #2326), as a take's
    /// reading judges it: judged once per lock, on its rate
    /// ([`Self::lock_and_rate_at`]) and the rate guessed when it locked
    /// on, so a watch running down keeps one verdict; only where the
    /// set rate is judged ([`crate::set_rate::judged`] on the reading's
    /// `no_watch` reason, none where a watch is heard) and the take's verdict no
    /// longer waits at `t` ([`measure::awaiting_verdict`] on the sound
    /// heard, as [`Self::verdict_at`] reads it). Under (b) the beat rate
    /// heard of the reading, its rate `reading_rate` on the reading's clock
    /// read against the set rate, is named: the number the reading's
    /// [`crate::timing::MeasuredRate`] gives (Norm 149 on #2941). None on Auto and for an imported beat log's
    /// beats, which no lock of this engine's holds.
    pub(super) fn set_rate_heard(
        &self,
        t: f64,
        no_watch: Option<measure::NoWatchReason>,
        reading_rate: Option<f64>,
    ) -> Option<u32> {
        let set = self.cfg.analysis.bph?;
        let (lock, rate) = self.lock_and_rate_at(t)?;
        // The verdict is the lock's; the rate it names is the reading's,
        // on its clock, so the chip and the heard line under the Rate
        // figure give one number however the rate moves (Norm 149 on
        // #2941, as `off_standard_rate` keeps it, Hugh 24 on #2316).
        let measured = crate::timing::MeasuredRate::of(set, reading_rate, None).map(|m| m.bph);
        let awaiting = measure::awaiting_verdict(self.heard_cuts(t).heard_s(t));
        let verdict = (
            crate::set_rate::judged(no_watch.is_none(), no_watch),
            awaiting,
        );
        let guessed = (lock.guessed).filter(|_| lock.one_sides_from.is_none_or(|from| t < from));
        let heard = |every_place| {
            crate::set_rate::disagrees_with(
                Some(set),
                verdict,
                every_place,
                guessed,
                rate,
                measured,
            )
        };
        // Whether the beats fall on every place is asked only where the
        // answer turns on it, as each of a redraw's readings comes here
        // (#3494).
        let skips = heard(false);
        if no_watch == Some(measure::NoWatchReason::SkipsPlaces) || heard(true) == skips {
            return skips;
        }
        // The lock's beats so far, where the reading's own stretch can be
        // too short to say whether they fall on every place: kept count of
        // as they settle, not gone through again for every reading (#3553).
        let run = self.beats_from_to(lock.from_s, t);
        // A watch at another rate can fill them all too, over a long lock
        // or at 3/2 of the rate (#4335, #4345): its latest beats tell.
        let latest_s = lock.from_s.max(t - measure::skipped_places::LATEST_S);
        let latest = &self.beats[self.beats_from_to(latest_s, t)];
        heard(
            self.places.holds(&self.beats, run)
                && !measure::skipped_places::another_rates(latest, latest_s, set),
        )
    }

    /// The beats from `from_s` to `to`, by place in the list.
    fn beats_from_to(&self, from_s: f64, to: f64) -> std::ops::Range<usize> {
        let a = self.beats.partition_point(|b| b.time < from_s);
        a..self.beats.partition_point(|b| b.time <= to).max(a)
    }

    /// Counts the places the latest lock's beats fall at, those settled
    /// since the last pass ([`measure::skipped_places::RunningPlaces`]).
    pub(super) fn count_places(&mut self) {
        if let Some(lock) = self.locks.0.last() {
            let run = self.beats_from_to(lock.from_s, f64::INFINITY);
            self.places.count(&self.beats, run);
        }
    }

    /// Asks, until it is so, whether the rate guessed at the latest lock was
    /// one side's alone ([`crate::set_rate::from_one_side`]), of the beats
    /// since the last pass.
    pub(super) fn judge_guess(&mut self) {
        let set = self.cfg.analysis.bph;
        let (Some(lock), Some(last)) = (self.locks.0.last_mut(), self.beats.last()) else {
            return;
        };
        if lock.one_sides_from.is_none() {
            let (rates, beats) = ((set, lock.bph), (&self.beats[..], lock.from_s));
            let judged = &mut lock.pieces_judged;
            lock.one_sides_from =
                crate::set_rate::from_one_side(lock.guessed, rates, beats, judged)
                    .then_some(last.time);
        }
    }

    /// Whether the last [`measure::SHORT_SPAN_S`] before `to` is a watch at
    /// another rate than Auto's lock, `bph`: knocks as a watch is put back
    /// were in the lock's own guess, and every beat it finds can be good
    /// (#3763). The timing hears no watch at `bph`, and hears one at the
    /// rate the sound held (`buf`) guesses ([`held_guess`]), its beats
    /// filled ([`LOCK_GOOD_SHARE`]) and near a standard rate; all of it since
    /// the lock, so one goes at most once in that span, and clear of breaks,
    /// masks and silence. Asked once in each [`measure::RATE_WINDOW_STEP_S`].
    /// A rate set is never let go (Norm on #3763).
    pub(super) fn heard_at_another_rate(&mut self, buf: &[f32], bph: u32, to: f64) -> bool {
        let since = to - measure::SHORT_SPAN_S;
        let locked_from = self.locks.0.last().map_or(0.0, |l| l.from_s);
        let clear_from = locked_from.max(self.silence_to.unwrap_or(0.0));
        let auto = self.found_bph && self.cfg.analysis.bph.is_none();
        if !auto || clear_from > since || to < self.other_rate_due {
            return false;
        }
        self.other_rate_due = to + measure::RATE_WINDOW_STEP_S;
        if self.timing_hears_at(bph, to) {
            return false;
        }
        let guess = self.guess_held(buf, to);
        // The locked rate or a whole fraction of it is the same watch, one
        // side of it gone quiet, say, not another: no beats to find.
        if bph.is_multiple_of(guess) {
            return false;
        }
        // The beats found at the rate guessed, not the lock's numbered
        // again, from a little before, while the filters settle.
        let first = (((since - 0.25) * self.fs).max(0.0) as u64).max(self.buf0);
        let Some(x) = buf.get((first - self.buf0) as usize..) else {
            return false;
        };
        let a = &self.cfg.analysis;
        let env = envelope(x, self.fs, &a.envelope);
        let escapement = a.amplitude.escapement;
        let d = crate::templates::detect_for_first_seconds(&env, self.fs, guess, escapement);
        let off = first as f64 / self.fs;
        let peaks: Vec<Beat> = (d.beats.into_iter())
            .map(|b| Beat {
                time: b.time + off,
                ..b
            })
            .filter(|b| b.time >= since && b.time < to)
            .collect();
        // A few knocks can fall in time at a rate: a watch fills its beats.
        let good = peaks.iter().filter(|b| b.is_good()).count();
        let slots = beats::expected_beats(measure::SHORT_SPAN_S, guess).floor();
        // And they beat within reach of a standard rate, not the lock's (a
        // 17,280 watch can be guessed as 18,000) or a fraction of it: with
        // knocks beside it, two in three beats of a 28,800 watch fitted
        // 19,800, some 2,600 s/d slow.
        let near = crate::timing::lock_rate(&peaks, guess, &[])
            .and_then(|r| crate::timing::OffStandard::nearest_in_reach(guess, r));
        good as f64 >= LOCK_GOOD_SHARE * slots
            && by_timing::timing_hears_peaks(&peaks, guess, to, &self.pass_cuts(to))
            && near.is_some_and(|n| !bph.is_multiple_of(n))
    }

    /// Whether a pass with no lock may lock on at `bph`, guessed from its
    /// `window_s` of sound with `beats` found in it. Once the timing has
    /// heard a watch in this listen, 4 s of loud, uneven sound can name
    /// any rate (#3846), so another rate than that watch's waits: until its
    /// beats are even, filled as a lock's are ([`LOCK_GOOD_SHARE`]) and
    /// scattering less than noise can ([`beats::NOISE_DOUBT_FRACTION`]), and
    /// not every other beat of the same watch; or until passes have named it
    /// alone for [`OTHER_RATE_NAMED_S`]. The earlier rate only asks for
    /// more; it is never named by itself (Norm on #3846). While one rate is
    /// so named, a pass that guesses another, the earlier one too, and finds
    /// under [`STRAY_GUESS_SHARE`] of its beats is passed over (#3912).
    /// One stray guess over it becomes the rate named, and then passes that
    /// find fewer beats than that can't end its turn.
    pub(super) fn may_lock(&mut self, bph: u32, beats: &[Beat], window_s: f64) -> bool {
        let auto = self.cfg.analysis.bph.is_none();
        let good = beats.iter().filter(|b| b.is_good()).count() as f64;
        let slots = beats::expected_beats(window_s, bph).floor();
        let another_named = self.guessed_since.is_some_and(|g| g.0 != bph);
        if auto && another_named && good < STRAY_GUESS_SHARE * slots {
            return false;
        }
        let Some(last) = self.last_heard.filter(|&h| auto && h != bph) else {
            self.guessed_since = None;
            return true;
        };
        let before = self.guessed_since.filter(|g| g.0 == bph);
        let passes = before.map_or(1, |g| g.1 + 1);
        self.guessed_since = Some((bph, passes));
        if f64::from(passes) * self.cfg.update_s >= OTHER_RATE_NAMED_S {
            return true;
        }
        // A whole fraction of it finds every other beat of the same watch,
        // even and filled.
        if last.is_multiple_of(bph) {
            return false;
        }
        let fit = crate::timing::window_fit(beats, bph, window_s / 2.0);
        good >= LOCK_GOOD_SHARE * slots
            && beats::timing_scatter_fraction(fit.map(|f| f.jitter_us), bph)
                .is_some_and(|f| f < beats::NOISE_DOUBT_FRACTION)
    }

    /// Whether the lock that holds at `t` (the latest found by then) is
    /// off every standard rate on Auto ([`crate::timing::OffStandard::of`],
    /// Norm on #2223 and #2316): judged once, on its first
    /// [`beats::GUESS_SPAN_S`] of beats ([`crate::timing::lock_rate`]), or
    /// on all of them up to `t` while it has fewer, so every reading in
    /// the lock takes one verdict however its own rate moves. A lock
    /// found again after a silence or a doubted lock is judged afresh.
    pub(super) fn lock_off_standard(&self, t: f64) -> bool {
        let Some((lock, rate)) = self.lock_and_rate_at(t) else {
            // An imported beat log's beats, in no lock of this engine's:
            // the log's own verdict, on Auto (#2327). Its rate needs no
            // check: only a start again reads at another, and that clears
            // the beats, so nothing is read in the log's lock after it.
            return self.cfg.analysis.bph.is_none() && self.log_off_standard;
        };
        crate::timing::OffStandard::of(self.cfg.analysis.bph, lock.bph, rate).is_some()
    }

    /// On Auto, the lock held takes the standard rate nearest the beat
    /// rate heard over its first [`beats::GUESS_SPAN_S`]
    /// ([`crate::timing::lock_rate`]) when that is in reach and is not the
    /// rate guessed (Norm on #2316), as a read of the same sound as a file
    /// takes it ([`crate::stream::BeatLog::take_nearest_standard`]): only
    /// the rate its beats are read against moves, so 17,280 at +990 s/d,
    /// guessed as 18,000, reads as the same sound set to 17,280.
    pub(super) fn take_nearest_standard(&mut self) {
        let (Some(bph), true, None) = (self.bph, self.found_bph, self.cfg.analysis.bph) else {
            return;
        };
        let Some(from_s) = (self.locks.0.last())
            .filter(|l| l.bph == bph)
            .map(|l| l.from_s)
        else {
            return;
        };
        let a = self.beats.partition_point(|b| b.time < from_s);
        let beats = &self.beats[a..];
        let rate = crate::timing::lock_rate(beats, bph, &self.lock_cuts(beats));
        let near = rate.and_then(|r| crate::timing::OffStandard::nearest_in_reach(bph, r));
        if let (Some(n), Some(lock)) = (near.filter(|&n| n != bph), self.locks.0.last_mut()) {
            lock.bph = n;
            self.bph = Some(n);
            self.logged_bph = Some(n);
        }
    }

    /// The Tick and Tock as they stand now.
    fn sided_now(&self) -> Box<Sided> {
        Box::new(Sided {
            sides: self.sides.clone(),
            profiles: self.profiles.clone(),
            snippets: self.snippets.clone(),
            silence_to: self.silence_to,
        })
    }

    /// The template of the latest lock built again from the first chunk
    /// (#1327): the lock goes on with it.
    pub(super) fn relock_template(&mut self, template: &crate::templates::Template) {
        if let Some(l) = self.locks.0.last_mut() {
            l.template = template.clone();
        }
    }

    /// Whether the lock that holds at `t` kept the template it was found
    /// with ([`Locks::keep_template`]).
    pub(super) fn kept_template_at(&self, t: f64) -> bool {
        let locks = &self.locks.0;
        let at = locks.partition_point(|l| l.from_s <= t).max(1);
        locks.get(at - 1).is_some_and(|l| l.kept_template)
    }

    /// As before the latest lock, still locked on, to read its sound again:
    /// from `since` seconds, or from where the lock's beats count where
    /// others stand before it. Where it starts reading, seconds.
    pub(super) fn back_to_before_lock(&mut self, since: f64) -> f64 {
        let locks = std::mem::take(&mut self.locks);
        let rate = (self.bph, self.found_bph, self.logged_bph);
        let from = |l: &Lock| self.beats.partition_point(|b| b.time < l.from_s);
        let earlier = locks.0.last().map_or(0, from);
        let from_s = match locks.0.last() {
            Some(lock) if earlier > 0 => {
                // Its beats count from inside the sound gathered.
                debug_assert!(since <= lock.from_s, "{since} {}", lock.from_s);
                self.beats.truncate(earlier);
                self.places = Default::default();
                self.let_go_from(lock.from_s, &lock.before);
                lock.from_s
            }
            _ => {
                self.restart();
                since
            }
        };
        self.locks = locks;
        (self.bph, self.found_bph, self.logged_bph) = rate;
        self.settled_to = from_s;
        from_s
    }

    /// What was read from `from_s` seconds on let go, besides the beats and
    /// what is listed by its break: the Tick and Tock as they stood
    /// `before`, and the sound after it listened to after a quiet.
    fn let_go_from(&mut self, from_s: f64, before: &Sided) {
        self.clipped.retain(|&t| t < from_s);
        self.amp.retain(|w| w.end_s <= from_s);
        self.sample.retain(|x| x.0 < from_s);
        self.sound_answers.back_to(from_s);
        self.by_timing.retain(|s| s.0 < from_s);
        self.taken_late.retain(|s| s.0 < from_s);
        self.candidates.retain(|c| c.time < from_s);
        let b = before.clone();
        (self.sides, self.profiles, self.snippets) = (b.sides, b.profiles, b.snippets);
        self.silence_to = b.silence_to;
        self.next_amp_s = None;
        (self.quiet_passes, self.lost_passes) = (1, 0);
        self.doubt = None;
        self.held_guess = HeldGuess::default();
        self.other_rate_due = 0.0;
    }

    /// What was made from beats numbered at another rate from `from_s`
    /// seconds on let go, where a lock hears that sound afresh, the beats
    /// themselves already gone; and a cut there, as no reading counts across
    /// two numberings (Norm on #3994).
    pub(super) fn afresh_from(&mut self, from_s: f64) {
        self.clipped.retain(|&t| t < from_s);
        self.amp.retain(|w| w.end_s <= from_s);
        self.sample.retain(|x| x.0 < from_s);
        self.snippets.retain(|x| x.0 < from_s);
        self.sound_answers.back_to(from_s);
        for spans in [&mut self.by_timing, &mut self.taken_late] {
            spans.retain(|s| s.0 < from_s);
            for s in spans {
                s.1 = s.1.min(from_s);
            }
        }
        self.beats_gen = fresh_gen();
        self.past_gen = fresh_gen();
        self.places = Default::default();
        self.next_amp_s = None;
        self.jump_at(from_s, false);
    }

    /// At a pause, with Auto: the watch is the rate heard as a watch the
    /// longest ([`beats::watch_heard_s`], summed over every lock at that
    /// rate, since a watch put back after a quiet is locked on to again
    /// at its own rate); a later rate takes its place only by being heard
    /// longer. Length is all that tells a watch from noise heard as one,
    /// so a second watch heard for less than the first (120 s, then 40 s)
    /// is read as the first, and its beats are let go. The locks at other
    /// rates after the rate's first are let go with what they read, and
    /// when the lock held now is not at that rate (or none is held), the
    /// rate's latest lock is put back.
    pub(super) fn back_to_watchs_lock(&mut self) {
        if self.cfg.analysis.bph.is_some() {
            return;
        }
        let Some((bph, others)) = self.watchs_rate() else {
            return;
        };
        // Kept once two were heard: the other's lock is let go below.
        if others || self.heard_longest.is_some() {
            self.heard_longest = Some(bph);
        }
        // Whether the lock held now, the latest, is at the watch's rate.
        let held = self.bph == Some(bph) && self.locks.0.last().is_some_and(|l| l.bph == bph);
        // From the rate's first lock on: what came before it stands.
        let first = self
            .locks
            .0
            .iter()
            .find(|l| l.bph == bph)
            .map_or(0.0, |l| l.from_s);
        let others = self.spans_where(|l| l.bph != bph && l.from_s >= first);
        // The other-rate locks after the watch's last, let go with every
        // lock after them: the Tick and Tock stand as before the first.
        let tail = self
            .locks
            .0
            .iter()
            .rposition(|l| l.bph == bph)
            .map(|i| i + 1);
        let before = tail
            .and_then(|i| self.locks.0.get(i))
            .map(|l| l.before.clone());
        self.let_go_within(&others);
        self.locks.0.retain(|l| l.bph == bph || l.from_s < first);
        // The lock held is the watch's already (a watch put back after a
        // lure): it stays as it is, with only the others let go.
        if held {
            return;
        }
        let Some(template) = self.locks.0.last().map(|l| l.template.clone()) else {
            return;
        };
        self.forget_rebuild();
        // The template put back stands: what follows is not this lock's
        // first chunk.
        self.rebuild.done = true;
        self.template = Some(template);
        self.bph = Some(bph);
        self.found_bph = true;
        self.logged_bph = self.bph;
        self.doubt = None;
        if let Some(b) = before {
            (self.sides, self.profiles, self.snippets) = (b.sides, b.profiles, b.snippets);
        }
    }

    /// The stretches, start and end in seconds, that the locks `which`
    /// picks read: each from its start to the next lock's.
    fn spans_where(&self, which: impl Fn(&Lock) -> bool) -> Vec<(f64, f64)> {
        let locks = &self.locks.0;
        (locks.iter().enumerate())
            .filter(|(_, l)| which(l))
            .map(|(i, l)| {
                (
                    l.from_s,
                    locks.get(i + 1).map_or(f64::INFINITY, |n| n.from_s),
                )
            })
            .collect()
    }

    /// What the locks let go read in `spans`, let go with them: their
    /// beats were numbered at a rate that isn't the watch's, and their
    /// amplitude windows cut on a template that isn't its. Nothing is put
    /// in their place; those stretches read as no watch. Only the
    /// analysis: the sound kept is untouched.
    fn let_go_within(&mut self, spans: &[(f64, f64)]) {
        let out = |t: f64| spans.iter().any(|&(a, b)| a <= t && t < b);
        let n = self.beats.len();
        self.beats.retain(|b| !out(b.time));
        if self.beats.len() < n {
            self.beats_gen = fresh_gen();
            self.past_gen = fresh_gen();
            self.places = Default::default();
        }
        self.clipped.retain(|&t| !out(t));
        self.amp.retain(|w| !out(w.start_s));
        self.sample.retain(|x| !out(x.0));
        for &(a, b) in spans {
            self.sound_answers.let_go(a, b);
        }
        self.snippets.retain(|x| !out(x.0));
    }

    /// The rate heard as a watch the longest over all its locks, the
    /// first heard on a tie; none when no lock heard a run as long as a
    /// piece. And whether another rate was heard as one too.
    fn watchs_rate(&self) -> Option<(u32, bool)> {
        let mut heard: Vec<(u32, f64)> = Vec::new();
        for (l, (from, to)) in self.locks.0.iter().zip(self.spans_where(|_| true)) {
            let lo = self.beats.partition_point(|b| b.time < from);
            let hi = self.beats.partition_point(|b| b.time < to);
            let s = beats::watch_heard_s(&self.beats[lo..hi]);
            match heard.iter_mut().find(|h| h.0 == l.bph) {
                Some(h) => h.1 += s,
                None => heard.push((l.bph, s)),
            }
        }
        let mut best: Option<(u32, f64)> = None;
        for &(bph, s) in &heard {
            if s > 0.0 && best.is_none_or(|(_, b)| s > b) {
                best = Some((bph, s));
            }
        }
        let others = heard.iter().filter(|h| h.1 > 0.0).count() > 1;
        best.map(|(bph, _)| (bph, others))
    }

    /// On Auto, once a stop has settled it ([`LiveAnalyzer::settle`]), the
    /// rate heard as a watch the longest where watches at two rates or
    /// more were heard: what the take's file keeps to be read at (Norm on
    /// #3450). None where one was heard, whose take reads as it always has.
    pub fn rate_heard_longest(&self) -> Option<u32> {
        self.heard_longest
    }

    /// Auto's locks forgotten, with the beats.
    pub(super) fn forget_locks(&mut self) {
        self.locks = Locks::default();
        self.heard_longest = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An analyzer with Auto, and for each part a lock at its start at its
    /// rate (its template that rate, as a number) with good beats at that
    /// rate up to its end; the latest lock held.
    fn locked(parts: &[(f64, f64, u32)]) -> LiveAnalyzer {
        let mut l = LiveAnalyzer::new(48_000, LiveConfig::default());
        for &(from, to, bph) in parts {
            let step = 3600.0 / f64::from(bph);
            let mut k = 0;
            while from + k as f64 * step <= to {
                l.beats.push(Beat {
                    index: k,
                    time: from + k as f64 * step,
                    quality: 1.0,
                });
                k += 1;
            }
            l.locks.0.push(Lock {
                from_s: from,
                bph,
                template: vec![bph as f32].into(),
                guessed: None,
                one_sides_from: None,
                pieces_judged: 0,
                before: l.sided_now(),
                kept_template: false,
            });
            (l.bph, l.template) = (Some(bph), Some(vec![bph as f32].into()));
        }
        l.found_bph = true;
        l
    }

    fn rates(l: &LiveAnalyzer) -> Vec<u32> {
        l.locks.0.iter().map(|l| l.bph).collect()
    }

    /// A 21,600 watch at 14 dB heard for 24 s and its lock then let go, its
    /// beats numbered as a lock at `numbered` counts them.
    fn quiet_watch_numbered_at(numbered: u32) -> LiveAnalyzer {
        let cfg = crate::synth::SynthConfig {
            bph: 21_600,
            duration_s: 24.0,
            snr_db: 14.0,
            ..Default::default()
        };
        let sound = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let mut l = LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default());
        for c in sound.chunks(4800) {
            l.push(c);
        }
        assert_eq!(rates(&l), [21_600]);
        for b in &mut l.beats {
            b.index = b.index * i64::from(numbered) / 21_600;
        }
        l.locks.0[0].bph = numbered;
        l.let_go_of_lock();
        l
    }

    /// The timing's lock on [`quiet_watch_numbered_at`], at `bph`.
    fn locked_by_timing(l: &mut LiveAnalyzer, bph: u32) {
        let (buf, to) = (l.buf.clone(), l.settled_to);
        l.lock_by_timing(&buf, bph, to);
    }

    /// Sound read again from a lock on lets go the clipped marks made from
    /// there, and no earlier one.
    #[test]
    fn clipped_marks_before_a_lock_read_again_stand() {
        let mut l = locked(&[(0.0, 20.0, 28_800)]);
        l.clipped = vec![5.0, 9.0, 10.0, 15.0];
        let before = l.sided_now();
        l.let_go_from(10.0, &before);
        assert_eq!(l.clipped, [5.0, 9.0]);
    }

    /// Beats settled at twice or half the rate past where the timing's lock
    /// begins are heard afresh at its own (#3994): left with their numbers,
    /// they put the lock off every standard rate for as long as it was held.
    #[test]
    fn a_lock_at_another_rate_numbers_its_own_beats() {
        for numbered in [43_200, 10_800] {
            let mut l = quiet_watch_numbered_at(numbered);
            let before = l.beats.clone();
            locked_by_timing(&mut l, 21_600);
            assert_eq!(rates(&l), [numbered, 21_600]);
            let from = l.locks.0[1].from_s;
            let a = l.beats.partition_point(|b| b.time < from);
            assert!(a < before.len(), "settled past {from} s");
            let same = |x: &[Beat], y: &[Beat]| {
                (x.iter().zip(y)).all(|(x, y)| (x.index, x.time) == (y.index, y.time))
            };
            assert!(same(&l.beats[..a], &before[..a]), "those before stand");
            assert!(l.beats.len() - a > 50, "{} beats", l.beats.len() - a);
            let on_count = |w: &[Beat]| {
                let n = ((w[1].time - w[0].time) * 6.0).round() as i64;
                w[1].index - w[0].index == n
            };
            assert!(l.beats[a..].windows(2).all(on_count));
            assert!(l.breaks.contains(&from), "{from} {:?}", l.breaks);
            assert!(l.amp.iter().all(|w| w.end_s <= from || w.start_s >= from));
            // Each window once, those from there on read again.
            assert!(l.amp.iter().any(|w| w.start_s >= from));
            assert!(l.amp.windows(2).all(|w| w[0].end_s <= w[1].start_s));
            assert!(!l.lock_off_standard(l.settled_to));
            let rate = l.reading_at(l.settled_to, 10.0).rate_s_per_day;
            assert!(rate.is_none_or(|r| r.abs() < 0.5), "{rate:?}");
        }
    }

    /// A lock found again at the same rate keeps every beat as it was.
    #[test]
    fn a_lock_found_again_at_its_rate_keeps_its_beats() {
        let mut l = quiet_watch_numbered_at(21_600);
        let (before, breaks) = (l.beats.clone(), l.breaks.clone());
        locked_by_timing(&mut l, 21_600);
        assert_eq!(rates(&l), [21_600, 21_600]);
        assert!(l.beats.len() >= before.len());
        for (x, y) in l.beats.iter().zip(&before) {
            assert_eq!((x.index, x.time), (y.index, y.time));
        }
        assert_eq!(l.breaks, breaks);
    }

    /// A try at a rate the timing doesn't hear the watch at takes no beats,
    /// and leaves all that was heard.
    #[test]
    fn a_lock_that_takes_no_beats_leaves_those_heard() {
        let mut l = quiet_watch_numbered_at(21_600);
        let was = l.clone();
        locked_by_timing(&mut l, 28_800);
        assert_eq!(rates(&l), [21_600]);
        assert!(l.template.is_none());
        assert_eq!(l.beats.len(), was.beats.len());
        for (x, y) in l.beats.iter().zip(&was.beats) {
            assert_eq!((x.index, x.time), (y.index, y.time));
        }
        assert_eq!(l.breaks, was.breaks);
        assert_eq!(l.amp.len(), was.amp.len());
        assert_eq!(l.snippets.len(), was.snippets.len());
        assert_eq!(l.sound_answers(), was.sound_answers());
    }

    /// How long a watch was heard: runs split at a pause, each as long as
    /// a piece, summed; a run shorter than a piece counts for nothing.
    #[test]
    fn watch_heard_s_sums_the_runs_between_pauses() {
        let run = |from: f64, n: i64| {
            (0..n).map(move |k| Beat {
                index: k,
                time: from + k as f64 * 0.125,
                quality: 1.0,
            })
        };
        // 0 to 15 s, a 3 s pause, 18 to 30 s: 27 s, not the 30 s across.
        let two: Vec<Beat> = run(0.0, 121).chain(run(18.0, 97)).collect();
        assert_eq!(beats::watch_heard_s(&two), 27.0);
        // A 5 s run after a pause counts for nothing.
        let short: Vec<Beat> = run(0.0, 121).chain(run(18.0, 41)).collect();
        assert_eq!(beats::watch_heard_s(&short), 15.0);
        assert_eq!(beats::watch_heard_s(&[]), 0.0);
    }

    /// Two rates heard as a watch for the same time: the earlier one is
    /// the watch's, and the later one, though held, is let go.
    #[test]
    fn on_a_tie_the_rate_heard_first_is_the_watchs() {
        let mut l = locked(&[(0.0, 20.0, 28_800), (30.0, 50.0, 14_400)]);
        l.back_to_watchs_lock();
        assert_eq!(l.bph, Some(28_800));
        assert_eq!(l.template, Some(vec![28_800.0].into()));
        assert_eq!(rates(&l), [28_800]);
        assert!(l.beats.iter().all(|b| b.time <= 20.0));
    }

    /// No lock heard a run as long as a piece: nothing is put back, and a
    /// rate let go stays let go.
    #[test]
    fn with_no_watch_heard_nothing_is_put_back() {
        let mut l = locked(&[(0.0, 5.0, 28_800)]);
        (l.bph, l.template) = (None, None);
        l.back_to_watchs_lock();
        assert_eq!((l.bph, l.template.clone()), (None, None));
    }

    /// What came before the watch's rate's first lock stands; what the
    /// other-rate locks after it read goes, with the locks themselves:
    /// beats, clipped beats, and the beats' generation moves on.
    #[test]
    fn only_other_rate_locks_after_the_watchs_first_are_let_go() {
        let mut l = locked(&[
            (0.0, 20.0, 14_400),
            (30.0, 70.0, 28_800),
            (80.0, 90.0, 14_400),
        ]);
        l.clipped = vec![10.0, 50.0, 85.0];
        let generation = l.beats_gen;
        l.back_to_watchs_lock();
        assert_eq!(l.bph, Some(28_800));
        assert_eq!(rates(&l), [14_400, 28_800]);
        assert_eq!(l.clipped, [10.0, 50.0]);
        assert_ne!(l.beats_gen, generation);
        let before = l.beats.iter().filter(|b| b.time <= 20.0).count();
        assert_eq!(before, 81, "the first lock's beats stand");
        assert!(l.beats.iter().all(|b| b.time < 80.0));
    }

    /// What was answered of the sound another rate's locks read goes with
    /// its beats, and the watch's answers stand (#3528).
    #[test]
    fn the_answers_of_another_rates_locks_are_let_go() {
        use crate::sound_answers::{Answer, SoundAnswers, ANSWER_EVERY_S};
        let mut l = locked(&[
            (0.0, 20.0, 14_400),
            (30.0, 70.0, 28_800),
            (80.0, 90.0, 14_400),
        ]);
        l.sound_answers = SoundAnswers::from_answers(vec![Answer::Watch; 181]);
        l.back_to_watchs_lock();
        let at = |t: f64| l.sound_answers()[(t / ANSWER_EVERY_S) as usize];
        assert_eq!((at(79.5), at(85.0)), (Answer::Watch, Answer::NotKnown));
    }

    /// The locks after the watch's last let go: the Tick and Tock check,
    /// profiles and snippets stand as they did when the first of them was
    /// found, the watch's end, not as the lure left them.
    #[test]
    fn the_tick_and_tock_stand_as_at_the_watchs_end() {
        let mut l = locked(&[(0.0, 40.0, 28_800), (50.0, 55.0, 72_000)]);
        let snip = (39.9, true, UnlockWindow::SHORT, vec![1.0_f32]);
        l.locks.0[1].before.snippets = VecDeque::from([snip.clone()]);
        l.snippets = VecDeque::from([(54.0, false, UnlockWindow::SHORT, vec![2.0_f32])]);
        // As the lure left them: a profile of its own, and its jump's
        // sides still to be checked.
        let (watch, _) = relock_tests::heard_parts(&[(Some(28_800), 40.0)]);
        l.profiles = watch.profiles.clone();
        assert!(l.profiles[0].is_some());
        l.locks.0[1].before.sides = watch.sides.clone();
        l.sides = watch.sides.clone();
        l.sides.jump(50.0);
        assert_eq!(l.sides.pending_since(), Some(50.0));
        l.back_to_watchs_lock();
        assert_eq!(l.bph, Some(28_800));
        assert_eq!(l.snippets, VecDeque::from([snip]));
        assert!(
            l.profiles.iter().all(Option::is_none),
            "the lure's profiles"
        );
        assert_eq!(l.sides.pending_since(), None, "the lure's jump");
    }

    /// The lock held is the watch's: it stays as it is, its template with
    /// it, though the lock noted another.
    #[test]
    fn the_watchs_lock_held_stays_as_it_is() {
        let mut l = locked(&[(0.0, 40.0, 28_800)]);
        l.template = Some(vec![7.0].into());
        l.back_to_watchs_lock();
        assert_eq!(l.template, Some(vec![7.0].into()));
    }

    /// A lock's rate is judged on no fit that crosses a pause in its beats
    /// (#2802): 4 s of a 28,800 bph watch on its standard rate, a pause
    /// of 3 s, and 3 s more counted on 100 ms late (a stop the count
    /// carried across). Fitted straight across, the step reads as a rate
    /// off every standard; each run on its own is on it.
    #[test]
    fn a_locks_rate_is_not_fitted_across_a_pause() {
        let mut l = locked(&[(0.0, 4.0, 28_800)]);
        let step = 0.125;
        let n = l.beats.len() as i64;
        for k in 0..24 {
            let index = n + 24 + k;
            l.beats.push(Beat {
                index,
                time: index as f64 * step + 0.1,
                quality: 1.0,
            });
        }
        assert!(!l.lock_off_standard(9.9));
        let (_, rate) = l.lock_and_rate_at(9.9).expect("a lock");
        assert!(rate.is_some_and(|r| r.abs() < 1.0), "{rate:?}");
        // The same beats fitted across the pause, as live's lock was
        // judged with only its breaks cut.
        let across = crate::timing::lock_rate(&l.beats, 28_800, &l.breaks);
        let off = crate::timing::OffStandard::of(None, 28_800, across);
        assert!(off.is_some(), "{across:?}");
    }

    /// A template built again from the first chunk (#1327) is the lock's
    /// from then on: put back after a lure, the watch is read with it.
    #[test]
    fn the_template_built_again_is_the_locks() {
        let w = Some(28_800);
        let (l, _) = relock_tests::heard_parts(&[(w, 80.0)]);
        assert!(l.template_switch_s().is_some(), "taken over");
        assert_eq!(l.locks.0.last().map(|k| &k.template), l.template.as_ref());
    }

    /// After a lure heard long enough to tell its sides apart is let go,
    /// the amplitude windows and the Tick and Tock profiles are the
    /// watch's, as if the lure was never heard.
    #[test]
    fn after_a_lure_the_windows_and_profiles_are_the_watchs() {
        let w = Some(28_800);
        let (watch, _) = relock_tests::heard_parts(&[(w, 40.0)]);
        let (l, rates) = relock_tests::heard_parts(&[(w, 40.0), (None, 8.0), (Some(72_000), 20.0)]);
        assert!(rates.contains(&Some(72_000)), "{rates:?}");
        assert!(
            l.amp.iter().all(|a| a.start_s < 48.0),
            "a window of the lure kept"
        );
        let points = |l: &LiveAnalyzer| {
            l.profiles
                .each_ref()
                .map(|p| p.as_ref().map(|p| p.median.len()))
        };
        assert_eq!(points(&l), points(&watch));
        assert!(points(&l)[0].is_some());
    }

    /// A 28,800 watch heard for 30 s at 28,800 set, the rate its lock
    /// guessed put at `guessed`.
    fn heard_at_a_set_rate(guessed: Option<u32>) -> LiveAnalyzer {
        let sound = crate::synth::generate(
            &crate::synth::SynthConfig {
                duration_s: 30.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(28_800);
        let mut l = LiveAnalyzer::new(sound.sample_rate, cfg);
        l.push(&sound.samples);
        assert!(l.reading(10.0).rate_s_per_day.is_some());
        l.locks.0.last_mut().unwrap().guessed = guessed;
        l
    }

    /// The lock's beats at 28,800 go on to `to_s`, those kept whose number
    /// `keeps` says so, as if heard all along.
    fn go_on(l: &mut LiveAnalyzer, to_s: f64, keeps: impl Fn(i64) -> bool) {
        let mut b = *l.beats.last().unwrap();
        while b.time + 0.125 < to_s {
            b.index += 1;
            b.time += 0.125;
            if keeps(b.index) {
                l.beats.push(b);
            }
        }
        l.beats_gen = fresh_gen();
        l.count_places();
    }

    /// The places a 21,600 watch's beats fall at on the 28,800 grid.
    fn of_21_600(i: i64) -> bool {
        i % 4 != 0
    }

    /// The beat rate a reading over the last 10 s before `t` names.
    fn named_at(l: &LiveAnalyzer, t: f64) -> Option<u32> {
        l.reading_at(t, 10.0).caveats.iter().find_map(|c| match c {
            measure::Caveat::SetRateDisagrees { heard } => Some(*heard),
            _ => None,
        })
    }

    /// With the beat rate set, as a calibre sets it, a reading costs no
    /// more a day into the take than an hour in: whether the rate guessed
    /// at the lock was the one set or was wrong, and where every fourth
    /// place was empty until the last minutes, so the places' medians are
    /// asked for too (#3494, #3553).
    #[test]
    fn a_reading_at_a_set_rate_costs_no_more_a_day_in() {
        for (guessed, skips) in [(28_800, false), (21_600, false), (21_600, true)] {
            let mut l = heard_at_a_set_rate(Some(guessed));
            let mut heard_to = |hours: f64| {
                let t = hours * 3600.0;
                if skips {
                    go_on(&mut l, t - 250.0, of_21_600);
                }
                go_on(&mut l, t, |_| true);
                (l.clone(), t)
            };
            let takes = [heard_to(1.0), heard_to(24.0)];
            // The two in turn, so a slow moment of the computer's falls on
            // both (#4792).
            let mut quickest = [std::time::Duration::MAX; 2];
            for _ in 0..25 {
                for ((l, t), quickest) in takes.iter().zip(&mut quickest) {
                    let start = std::time::Instant::now();
                    assert!(l.reading_at(*t, 10.0).rate_s_per_day.is_some());
                    *quickest = start.elapsed().min(*quickest);
                }
            }
            let [hour, day] = quickest;
            assert!(
                day < hour * 4,
                "guessed {guessed}, skips {skips}: an hour in {hour:?}, a day in {day:?}"
            );
        }
    }

    /// Whether the count kept answers as going through every beat of the
    /// lock does ([`measure::skipped_places::holds_every_place`]), at the
    /// newest beat and at readings back in the take; and that answer. Once
    /// a pass has counted, it holds what a count from nothing does.
    fn kept_as_gone_through(l: &LiveAnalyzer, what: &str) -> bool {
        let end = l.beats.last().map_or(0.0, |b| b.time);
        let from_s = l.locks.0.last().map_or(0.0, |k| k.from_s);
        let at = |t: f64| {
            let run = l.beats_from_to(from_s, t);
            let is = measure::skipped_places::holds_every_place(&l.beats[run.clone()], from_s);
            assert_eq!(l.places.holds(&l.beats, run), is, "{what}, at {t} s");
            is
        };
        for back in [0.7, 5.0, 0.2 * end, 0.6 * end] {
            at(end - back);
        }
        let mut counted = l.clone();
        counted.count_places();
        let mut afresh = l.clone();
        afresh.places = Default::default();
        afresh.count_places();
        assert_eq!(counted.places, afresh.places, "{what}");
        at(end)
    }

    /// The count of a lock's places is kept through a listen as going
    /// through its beats gives it, from several starts: a watch at the
    /// rate set and one at another, silences between, and only the newest
    /// beats kept. On Auto a second watch's lock starts the count again
    /// (#3553).
    #[test]
    fn the_places_counted_are_the_locks_all_along() {
        let sound = |bph, seed| {
            let cfg = crate::synth::SynthConfig {
                bph,
                duration_s: 70.0,
                snr_db: 14.0,
                seed,
                ..Default::default()
            };
            crate::synth::generate(&cfg, |_| 280.0, |_| 0.0)
        };
        let (a, b) = (sound(21_600, 3), sound(28_800, 4));
        let quiet = vec![0.0; 12 * a.sample_rate as usize];
        let heard = [&a.samples[..], &quiet, &b.samples, &quiet, &a.samples].concat();
        let (mut yes, mut no, mut locks, mut passes) = (0, 0, 0, 0);
        for (set, start_s) in [
            (Some(28_800), 0.0),
            (Some(28_800), 0.7),
            (Some(28_800), 1.9),
            (None, 0.0),
            (None, 1.3),
        ] {
            let mut cfg = LiveConfig::default();
            cfg.analysis.bph = set;
            cfg.max_beats = 400;
            let mut l = LiveAnalyzer::new(a.sample_rate, cfg);
            let from = (start_s * f64::from(a.sample_rate)) as usize;
            for (i, x) in heard[from..].chunks(a.sample_rate as usize).enumerate() {
                l.push(x);
                if kept_as_gone_through(&l, &format!("{set:?} from {start_s} s, {i} s in")) {
                    yes += 1;
                } else {
                    no += 1;
                }
                locks = locks.max(l.locks.0.len());
                // Each pass has counted its own beats.
                let mut counted = l.clone();
                counted.count_places();
                passes += usize::from(counted.places == l.places);
            }
        }
        assert!(yes > 20 && no > 20 && locks > 1, "{yes} {no} {locks}");
        assert!(passes * 10 > (yes + no) * 9, "{passes} of {}", yes + no);
    }

    /// Beats already counted that change or go are counted again: numbered
    /// one further after a jump, let go from the middle, and moved in time
    /// across the lock's start and a reading's (Norm 262 on #3553).
    #[test]
    fn the_places_counted_follow_beats_that_change() {
        let long = || {
            let mut l = heard_at_a_set_rate(Some(21_600));
            go_on(&mut l, 300.0, of_21_600);
            assert!(!kept_as_gone_through(&l, "as heard"));
            l
        };
        // Beats of a watch at every place, let go but for the first 30 s.
        let mut l = long();
        l.let_go_within(&[(30.0, 298.0)]);
        assert!(kept_as_gone_through(&l, "let go"));
        l.count_places();
        assert!(kept_as_gone_through(&l, "let go, and counted"));
        // A few let go, the rest of those counted staying.
        let mut l = long();
        l.let_go_within(&[(100.0, 104.1)]);
        kept_as_gone_through(&l, "a few let go");
        // Started again, nothing is counted.
        let mut l = long();
        l.start_again();
        assert_eq!(l.places, Default::default());
        // Read again from its lock on, the beats since let go.
        let mut l = long();
        l.locks.0.last_mut().unwrap().from_s = 150.0;
        l.back_to_before_lock(0.0);
        assert_eq!(l.places, Default::default());
        // One further from a jump on, as `settle_sides` numbers them.
        let mut l = long();
        l.number_one_further_from(150.0);
        kept_as_gone_through(&l, "one further");
        l.count_places();
        kept_as_gone_through(&l, "one further, and counted");
        // Each block timed again, 3 ms on.
        let mut l = long();
        let first = l.beats[0].time;
        l.locks.0.last_mut().unwrap().from_s = first + 0.001;
        l.count_places();
        let again: Vec<Beat> = (l.beats.iter())
            .map(|b| Beat {
                time: b.time - 0.003,
                ..*b
            })
            .collect();
        l.redrop_heard_blocks(&again, 0.0);
        kept_as_gone_through(&l, "timed again");
    }

    /// A watch at the rate set names no other rate however long the take,
    /// though its lock guessed 21,600; one that beats at 21,600 is named
    /// all along (#3553).
    #[test]
    fn a_long_take_names_the_rate_a_short_one_does() {
        let mut right = heard_at_a_set_rate(Some(21_600));
        let mut wrong = heard_at_a_set_rate(Some(21_600));
        wrong.beats.retain(|b| of_21_600(b.index));
        wrong.places = Default::default();
        for t in [60.0, 3600.0, 86_400.0] {
            go_on(&mut right, t, |_| true);
            go_on(&mut wrong, t, of_21_600);
            assert_eq!(named_at(&right, t), None, "{t} s");
            assert_eq!(named_at(&wrong, t), Some(21_600), "{t} s");
        }
    }

    /// A lock on a 17,280 watch 990 s/d fast guessed as 18,000, as its first
    /// seconds in noise can be: the lock, the rate in use and the rate its beats
    /// are logged at all become 17,280.
    #[test]
    fn a_lock_takes_the_nearest_standard_rate() {
        let cfg = crate::synth::SynthConfig {
            bph: 17_280,
            rate_s_per_day: 990.0,
            duration_s: 20.0,
            ..Default::default()
        };
        let mut l = LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default());
        l.push(&crate::synth::generate(&cfg, |_| 280.0, |_| 0.0).samples);
        l.locks.0.last_mut().expect("a lock").bph = 18_000;
        (l.bph, l.logged_bph) = (Some(18_000), Some(18_000));
        l.take_nearest_standard();
        let now = (l.lock_bph_at(l.duration_s()), l.bph, l.logged_bph);
        assert_eq!(now, (Some(17_280), Some(17_280), Some(17_280)));
    }
}
