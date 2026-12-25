//! A watch heard by its beat timing under the signal figure (Norm 72's
//! path (b) on #2584): the one test of a stretch's timing, the rate a
//! quiet pass reads its peaks at, and the lock it makes (#2696).

use super::*;

impl LiveAnalyzer {
    /// A pass's new beats `new` (times from `off`), heard by the timing
    /// alone: counted on by the time from the last settled beat
    /// ([`number_peaks`]), and, where the timing hears the watch over the
    /// last [`measure::SHORT_SPAN_S`] to `to` with them in, among the
    /// peaks a reading's verdict takes ([`Self::heard_peaks`]), which of
    /// them the rate's fit over those peaks keeps
    /// ([`crate::timing::fit_keeps`]). None where the timing does not hear
    /// it.
    pub(super) fn counted_by_timing(
        &self,
        new: &mut [Beat],
        off: f64,
        to: f64,
        bph: u32,
    ) -> Option<Vec<bool>> {
        let mut chain: Vec<Beat> = self.beats.last().copied().into_iter().collect();
        chain.extend(new.iter().map(|b| Beat {
            time: b.time + off,
            ..*b
        }));
        number_peaks(&mut chain, bph);
        let first = usize::from(self.beats.last().is_some());
        for (b, c) in new.iter_mut().zip(&chain[first..]) {
            b.index = c.index;
        }
        let holes = self.pass_cuts(to);
        let since = (to - measure::SHORT_SPAN_S).max(holes.look_back_from(to));
        let mut peaks = self.heard_peaks(since, to, bph);
        // The peaks before the new beats, settled or not: those a quiet
        // pass kept where the new beats now are are not counted twice, and
        // beats settled past where a lock by the timing starts are kept.
        let beat = 3600.0 / bph as f64;
        let cut = chain
            .get(first)
            .map_or(self.settled_to, |b| b.time - SAME_BEAT_BEATS * beat);
        let settled = peaks.partition_point(|p| p.time < cut);
        peaks.truncate(settled);
        let new_from = peaks.len();
        peaks.extend(chain[first..].iter().filter(|b| b.time < to));
        number_peaks(&mut peaks, bph);
        if !timing_hears_peaks(&peaks, bph, to, &holes) {
            return None;
        }
        let keeps = crate::timing::fit_keeps(&peaks).unwrap_or_default();
        let kept = |i: usize| keeps.get(new_from + i).copied().unwrap_or(true);
        Some((0..new.len()).map(kept).collect())
    }

    /// Lock on at `bph` where the timing heard a watch by the pass ending
    /// at `to` (Norm 72 on #2584, ruling 2): the template and the beats
    /// found again over the sound the timing judged, from its look back,
    /// and settled from there as a lock's are, so the beats count from
    /// where they were judged. `buf` is the sound held, from `buf0`.
    pub(super) fn lock_by_timing(&mut self, buf: &[f32], bph: u32, to: f64) {
        let fs = self.fs;
        let since = self.pass_cuts(to).look_back_from(to).max(0.0);
        let judged_from = (to - measure::SHORT_SPAN_S).max(since);
        // From a little before it, while the filters settle, as a pass
        // skips its window's start.
        let first = (((judged_from - 0.25) * fs).floor().max(0.0) as u64).max(self.buf0);
        let Some(x) = buf.get((first - self.buf0) as usize..) else {
            return;
        };
        let off = first as f64 / fs;
        let a = &self.cfg.analysis;
        let env = envelope(x, fs, &a.envelope);
        let d = crate::templates::detect_for_first_seconds(&env, fs, bph, a.amplitude.escapement);
        if d.beats.len() < crate::stream::LOCK_BEATS {
            return;
        }
        self.template = Some(d.template);
        self.bph = Some(bph);
        self.found_bph = a.bph.is_none();
        self.logged_bph = Some(bph);
        let mut from = judged_from.max(off + 0.25);
        let locks = self.locks.len();
        let numbered_at = self.locks.held().filter(|&(_, b)| b != bph);
        if let Some((since, _)) = numbered_at {
            from = from.max(since);
        }
        let kept = self.beats.partition_point(|b| b.time < from);
        // Beats settled past where it starts are kept where they were
        // numbered at its rate. At another rate their numbers mean nothing
        // to it, so it hears that sound afresh (#3994).
        let aside = match numbered_at {
            Some(_) => self.beats.split_off(kept),
            None => Vec::new(),
        };
        let afresh = !aside.is_empty();
        self.note_lock(from, &env);
        self.gather_rebuild_from(first);
        self.settled_to = from;
        // The peaks it judged are the watch's beats now, not candidates
        // besides them: a verdict counts each once.
        self.candidates.retain(|c| c.time < from);
        let beat = 3600.0 / bph as f64;
        let ran_on = self
            .beats
            .last()
            .is_some_and(|b| b.time >= from - FILLED_GAP_BEATS * beat);
        let taken = self.take_pass(
            x,
            &env,
            &d.beats,
            (off, None),
            (from, to),
            (bph, true, afresh),
        );
        if !taken || (afresh && self.beats.len() == kept) {
            // No beats were taken at it: no lock.
            self.beats.extend(aside);
            self.locks.truncate(locks);
            self.let_go_of_lock();
            self.settled_to = to;
            return;
        }
        // Heard after sound in which no watch was heard, the beats start
        // here: no reading reaches back across where they start, as none
        // reaches across a break (Norm 88 on #2696). Not where beats
        // already settled run on into them; one the count made within a
        // second of it is that break.
        if from > since + 0.25 && !ran_on {
            self.jump_at(from, true);
        }
        self.taken_late.push((from, to));
    }
}

/// The step of [`measure::RATE_WINDOW_STEP_S`] a pass ending at `to`
/// seconds lies in: a quiet pass's rate is guessed over the held sound
/// once in each ([`held_guess`]), as the verdict's windows move on by one
/// step.
pub(crate) fn timing_step(to: f64) -> i64 {
    (to / measure::RATE_WINDOW_STEP_S).floor() as i64
}

/// The rate a quiet pass on Auto reads its peaks at, guessed over the held
/// sound ([`held_guess`]) at the first pass in each [`timing_step`] and
/// kept for the rest of that step: live's quiet passes and a file's read
/// on live's passes (`stream::LockWatch`) both keep it here.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HeldGuess(pub(super) Option<(i64, u32)>);

impl HeldGuess {
    /// The rate for a pass ending at `to` seconds: the step's, or `guess`
    /// asked once where the step is new.
    pub(crate) fn at(&mut self, to: f64, guess: impl FnOnce() -> u32) -> u32 {
        let step = timing_step(to);
        if let Some((s, g)) = self.0 {
            if s == step {
                return g;
            }
        }
        let g = guess();
        self.0 = Some((step, g));
        g
    }
}

/// The span a pass whose window starts `off` seconds in and ends at `end`
/// settles, at `bph`, after the last pass settled to `settled_to`: from a
/// quarter second into the window (the filters settling) or where the
/// last pass ended, to `(0.6 * beat).max(0.25)` before the end (beats near
/// the end may not be complete yet; they settle on a later pass). Live's
/// pass and a file's read on live's passes (`stream::LockWatch`) both take
/// their beats over it.
pub(crate) fn pass_span(settled_to: f64, off: f64, end: f64, bph: u32) -> (f64, f64) {
    let beat = 3600.0 / bph.max(1) as f64;
    (settled_to.max(off + 0.25), end - (0.6 * beat).max(0.25))
}

/// The rate guessed ([`beats::guess_bph`]) over the last
/// [`measure::SHORT_SPAN_S`] of sound `buf`, held from sample `buf0`,
/// since `since_s` seconds: what a quiet pass on Auto reads its peaks at
/// ([`LiveAnalyzer::quiet_peaks`]), and a file's read on live's passes
/// too. Only the sound after its latest digital silence
/// ([`silence_end`], told by the sound before the 10 s), and before one
/// it ends in ([`sound_before_silence`]): 10 s with the silence in it
/// guessed 72,000 for a 28,800 watch (#2816).
pub(crate) fn held_guess(buf: &[f32], buf0: u64, since_s: f64, fs: f64, a: &AnalysisConfig) -> u32 {
    let n = ((measure::SHORT_SPAN_S * fs).ceil() as usize).min(buf.len());
    let since = ((since_s * fs).ceil().max(0.0) as u64).saturating_sub(buf0) as usize;
    let lo = (buf.len() - n).max(since.min(buf.len()));
    let lead = &buf[lo.saturating_sub(silence_run(fs))..];
    let x = &buf[lo + silence_end(lead, buf.len() - lo, fs)..];
    let x = &x[..sound_before_silence(x, fs)];
    beats::guess_bph(&envelope(x, fs, &a.envelope), fs)
}

/// Number `peaks`, oldest first, on from the first at `bph`: each the
/// beats after the one before ([`beats::beats_on`]), as the peaks a
/// verdict judges are counted ([`LiveAnalyzer::heard_peaks`]).
pub(crate) fn number_peaks(peaks: &mut [Beat], bph: u32) {
    let beat = 3600.0 / bph.max(1) as f64;
    for i in 1..peaks.len() {
        peaks[i].index =
            peaks[i - 1].index + beats::beats_on(peaks[i].time - peaks[i - 1].time, beat);
    }
}

/// Path (b) of the one test of a watch heard (Norm 72 on #2584): whether
/// `peaks` (numbered at `bph`) over the last [`measure::SHORT_SPAN_S`]
/// before `to` seconds hear a watch by their timing at `bph`
/// ([`timing_heard_rate`] names `bph`). Live's passes under the signal
/// figure ask it, and a file's read on live's pass grid asks it of the
/// same peaks.
pub(crate) fn timing_hears_peaks(peaks: &[Beat], bph: u32, to: f64, holes: &Cuts) -> bool {
    timing_heard_rate(peaks, bph, to, holes) == Some(bph)
}

/// The rate the timing of `peaks` (numbered at `bph`) over the last
/// [`measure::SHORT_SPAN_S`] before `to` seconds hears a watch at
/// ([`timing_hears_window`]): `bph`, or half of it where that is a
/// standard rate and the peaks the rate's fit keeps fill one side's
/// slots only, the other side's peaks noise, not a quieter side's beats
/// ([`crate::timing::one_side_filled`], #2846). The fuller side's peaks,
/// numbered at half the rate, are then judged again at it, and the
/// timing hears the watch there or nowhere. A 21,600 bph watch at 10 to 13 dB fits
/// 43,200 too, every other slot empty, and was locked there. None where
/// the timing hears no watch.
pub(crate) fn timing_heard_rate(peaks: &[Beat], bph: u32, to: f64, holes: &Cuts) -> Option<u32> {
    let window = timing_window(peaks, to);
    if !timing_hears_window(window, bph, to, holes) {
        return None;
    }
    let Some(side) = crate::timing::one_side_filled(window, bph, measure::SHORT_SPAN_S) else {
        return Some(bph);
    };
    // The fuller side's peaks, numbered at half the rate.
    let at_half: Vec<Beat> = window
        .iter()
        .filter(|b| b.index.rem_euclid(2) == side)
        .map(|b| Beat {
            index: b.index.div_euclid(2),
            ..*b
        })
        .collect();
    timing_hears_window(&at_half, bph / 2, to, holes).then_some(bph / 2)
}

/// The peaks of `peaks` (oldest first) in the last
/// [`measure::SHORT_SPAN_S`] before `to` seconds.
fn timing_window(peaks: &[Beat], to: f64) -> &[Beat] {
    let lo = peaks.partition_point(|b| b.time < to - measure::SHORT_SPAN_S);
    let hi = peaks.partition_point(|b| b.time < to);
    &peaks[lo..hi]
}

/// Whether the peaks of one window ending at `to` seconds
/// ([`timing_window`]), numbered at `bph`, hear a watch by their timing,
/// judged as a reading judges a window's beats: the window clear of
/// `holes` and whole (a good peak in each of its parts,
/// [`crate::clean::Cuts::whole`]), so regularity is assessed
/// ([`measure::regularity_assessed`]), its timing scatter that of
/// [`crate::timing::window_fit`], and [`timing_hears`] with the beats'
/// sound unasked, so only a scatter under
/// [`crate::beats::NOISE_DOUBT_FRACTION`] hears it. One window ending at
/// the pass, so a watch that stops or is lost in noise is not heard by
/// the sound before it.
fn timing_hears_window(peaks: &[Beat], bph: u32, to: f64, holes: &Cuts) -> bool {
    let from = to - measure::SHORT_SPAN_S;
    let good: Vec<Beat> = peaks.iter().filter(|b| b.is_good()).copied().collect();
    let part = crate::session::window_part_s(&[]);
    let whole = holes.whole(&good, from, to, part);
    let fit = crate::timing::window_fit(peaks, bph, (from + to) / 2.0).filter(|_| whole);
    let assessed = measure::regularity_assessed(to - from, whole);
    timing_hears(fit.map(|f| f.jitter_us), bph, assessed, None)
}

/// Whether a stretch's timing hears a watch whatever its signal figure
/// (Norm 72 on #2584): its regularity `assessed` and
/// [`measure::no_watch_reason`] finding none, without asking the beats'
/// sound where the scatter is under [`crate::beats::NOISE_DOUBT_FRACTION`]
/// ([`measure::beat_sound_needed`] false), and in the doubt band only
/// where the sound was asked and shows a watch (`beat_sound`
/// `Some(true)`). The verdict's own two functions, no threshold of its
/// own.
fn timing_hears(
    jitter_us: Option<f64>,
    bph: u32,
    assessed: bool,
    beat_sound: Option<bool>,
) -> bool {
    assessed
        && measure::no_watch_reason(jitter_us, bph, assessed, beat_sound).is_none()
        && (!measure::beat_sound_needed(jitter_us, bph, assessed) || beat_sound == Some(true))
}
