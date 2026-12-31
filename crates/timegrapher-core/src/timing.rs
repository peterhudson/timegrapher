//! Rate and beat error from beat times.
//!
//! Beat `k` is modelled as `t = t0 + k*P + s*e/2`, where `P` is the beat
//! period, `s` is +1 for even beats and -1 for odd ones, and `e` is the
//! beat error. Fitting all three at once gives the rate from tick and toc
//! together while cancelling beat error, as Witschi recommends.

use crate::beats::Beat;
use crate::clock::ClockFit;
use crate::dsp::robust_sd;
use serde::Serialize;

/// Where a paper strip is anchored: a beat number and the time it is
/// drawn at the centre line. The app's strip and `record`'s live strip
/// both use it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub index: i64,
    pub time: f64,
}

impl Anchor {
    /// Centre the strip on the last `n` beats (tick and tock together).
    pub fn centre_on(beats: &[Beat], period_s: f64, n: usize) -> Option<Anchor> {
        let last = beats.last()?;
        let recent = &beats[beats.len().saturating_sub(n)..];
        let t = recent
            .iter()
            .map(|b| b.time - (b.index - last.index) as f64 * period_s)
            .sum::<f64>()
            / recent.len() as f64;
        Some(Anchor {
            index: last.index,
            time: t,
        })
    }

    /// How early the beat came, in ms, against this anchor and a beat
    /// period of `period_s`. Positive means early (the watch gains).
    pub fn lead_ms(&self, b: &Beat, period_s: f64) -> f64 {
        let expected = self.time + (b.index - self.index) as f64 * period_s;
        (expected - b.time) * 1000.0
    }

    /// [`Anchor::centre_on`] on true time, as the readings are measured:
    /// each beat at its true second across `breaks` and on the take's
    /// `clock` ([`on_true_time`]). For [`Anchor::lead_on_true`].
    pub fn centre_on_true(
        beats: &[Beat],
        period_s: f64,
        n: usize,
        breaks: &[crate::breaks::Break],
        clock: Option<&ClockFit>,
    ) -> Option<Anchor> {
        let recent = &beats[beats.len().saturating_sub(n)..];
        let on_true: Vec<Beat> = recent
            .iter()
            .map(|b| on_true_time(b, breaks, clock))
            .collect();
        Anchor::centre_on(&on_true, period_s, n)
    }

    /// [`Anchor::lead_ms`] on true time, against an anchor from
    /// [`Anchor::centre_on_true`]: beat `b` at its true second across
    /// `breaks` and on `clock`. On a corrected take its leads then lie
    /// along the rate the readings give, where on the sound card's
    /// seconds they tilt from it by 0.0864 s/d for each ppm (#643).
    pub fn lead_on_true(
        &self,
        b: &Beat,
        period_s: f64,
        breaks: &[crate::breaks::Break],
        clock: Option<&ClockFit>,
    ) -> f64 {
        self.lead_ms(&on_true_time(b, breaks, clock), period_s)
    }
}

/// Beat `b` at its true second as the readings measure it, across
/// `breaks` and on the take's `clock` ([`crate::clean::true_time`]).
pub fn on_true_time(b: &Beat, breaks: &[crate::breaks::Break], clock: Option<&ClockFit>) -> Beat {
    Beat {
        time: crate::clean::true_time(clock, breaks, b.time),
        ..*b
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct TimingFit {
    /// Daily rate in seconds per day; positive means the watch gains.
    pub rate_s_per_day: f64,
    /// Signed beat error in milliseconds (even beats late is positive);
    /// over a long run, its slices' ([`fit_pieces`]).
    /// None where only one side is heard ([`both_sides_heard`]).
    pub beat_error_ms: Option<f64>,
    /// Fitted beat period, seconds.
    pub period_s: f64,
    /// Robust standard deviation of the residuals, microseconds.
    pub jitter_us: f64,
    pub beats_used: usize,
}

fn side(index: i64) -> f64 {
    if index.rem_euclid(2) == 0 {
        0.5
    } else {
        -0.5
    }
}

/// The fewest good beats a rate's fit is solved over.
const FIT_MIN_BEATS: usize = 6;

/// The seconds the fewest beats a fit is solved over take at `bph`: sound
/// shorter than this gives no fit, however clean its beats.
pub fn fit_min_s(bph: u32) -> f64 {
    FIT_MIN_BEATS as f64 * beat_period_s(None, bph)
}

/// Least-squares fit of `t = a + b*k + c*s` over the selected beats.
fn solve(beats: &[&Beat]) -> Option<[f64; 3]> {
    if beats.len() < FIT_MIN_BEATS {
        return None;
    }
    // Centre k and t for numerical stability.
    let k0 = beats[0].index as f64;
    let t0 = beats[0].time;
    let rows = beats.iter().map(|b| {
        let row = [1.0, b.index as f64 - k0, side(b.index)];
        (row, b.time - t0, 1.0)
    });
    let x = crate::dsp::least_squares(rows, 1e-300)?;
    Some([x[0] + t0 - x[1] * k0, x[1], x[2]])
}

/// Robust fit: beats with low template correlation are left out, then
/// beats more than 5 robust SDs from the fit, and the fit is repeated.
fn fit_coef(beats: &[Beat]) -> Option<([f64; 3], Vec<&Beat>)> {
    fit_coef_of(beats, Beat::is_good)
}

/// [`fit_coef`] over the beats `keep` takes.
fn fit_coef_of(beats: &[Beat], keep: fn(&Beat) -> bool) -> Option<([f64; 3], Vec<&Beat>)> {
    let mut sel: Vec<&Beat> = beats.iter().filter(|b| keep(b)).collect();
    let mut coef = solve(&sel)?;
    for _ in 0..2 {
        let res: Vec<f64> = sel.iter().map(|b| residual(b, &coef)).collect();
        let sd = robust_sd(&res).max(1e-6);
        sel = sel
            .iter()
            .zip(&res)
            .filter(|(_, r)| r.abs() < 5.0 * sd)
            .map(|(b, _)| *b)
            .collect();
        coef = solve(&sel)?;
    }
    Some((coef, sel))
}

/// Whether the fit over `beats` ([`fit`]) keeps each of them: a good beat
/// within its scatter of the line, as a rate is read from. None where
/// there is no fit.
pub(crate) fn fit_keeps(beats: &[Beat]) -> Option<Vec<bool>> {
    let (_, sel) = fit_coef(beats)?;
    let mut kept = sel.into_iter().peekable();
    Some(
        beats
            .iter()
            .map(|b| kept.next_if(|&k| std::ptr::eq(k, b)).is_some())
            .collect(),
    )
}

/// The side (0 for the even beats, 1 for the odd) whose slots alone the
/// beats `beats` (numbered at `bph`) fill over `span_s` seconds, where
/// half of `bph` is a standard rate: a watch at half the rate, heard as
/// at `bph` (#2846: a 21,600 bph watch at 10 to 13 dB fit 43,200 too).
/// Both must hold, on the beats the rate's fit keeps ([`fit_keeps`]):
/// - the share of half the rate's beats that those on the fuller side
///   fill is higher than the share of `bph`'s that all of them fill, by
///   more than 2 standard errors ([`crate::confidence::share_differs`],
///   the one test of which read keeps more), counting the beats at both
///   ends of the span, and no more kept than slots;
/// - the other side's are noise, not a watch's beats: at least as many
///   as a fit is solved over, and scattered about the fit (their robust
///   SD, the timing scatter a verdict judges) by at least
///   [`crate::beats::NOISE_DOUBT_FRACTION`] of a beat, where the timing
///   alone no longer hears a watch. A quieter side of a watch (one
///   side's sound weaker, or turned down by an automatic gain) fills
///   fewer slots too, but its beats sit on the fit; a side with too few
///   beats to judge is not taken for noise.
///
/// None where both sides are filled alike, the other side's beats are a
/// watch's or too few to judge, or there is no fit.
pub(crate) fn one_side_filled(beats: &[Beat], bph: u32, span_s: f64) -> Option<i64> {
    if !bph.is_multiple_of(2) || !crate::beats::STANDARD_BPH.contains(&(bph / 2)) {
        return None;
    }
    let (coef, kept) = fit_coef(beats)?;
    let even = kept.iter().filter(|b| b.index.rem_euclid(2) == 0).count();
    let all = kept.len();
    let slots = |rate: u32| crate::beats::expected_beats(span_s, rate) + 1.0;
    let (n, n_half) = (slots(bph), slots(bph / 2));
    let fuller = even.max(all - even) as f64;
    let half = crate::confidence::share_differs((all as f64).min(n), n, fuller.min(n_half), n_half);
    let side = i64::from(2 * even < all);
    let other: Vec<f64> = (kept.iter())
        .filter(|b| b.index.rem_euclid(2) != side)
        .map(|b| residual(b, &coef))
        .collect();
    let beat = 3600.0 / bph as f64;
    let noise = other.len() >= FIT_MIN_BEATS
        && robust_sd(&other) >= crate::beats::NOISE_DOUBT_FRACTION * beat;
    (half == Some(true) && noise).then_some(side)
}

/// Whether the beats `beats` (numbered at `bph`) over `span_s` seconds are
/// a watch's at each side alone, the mirror of [`one_side_filled`] (Norm
/// 262 on #3538). Each side's beats, those over
/// [`crate::beats::JUMP_QUALITY`] of their own side's median quality,
/// - fill at least half of its slots, and are as many as a fit is solved
///   over; and
/// - scatter about their own median at the fitted period (their robust SD)
///   by less than [`crate::beats::NOISE_DOUBT_FRACTION`] of a beat, so the
///   beat error is no scatter.
///
/// Between the beats of a watch at half of `bph` there is only noise, which
/// lands anywhere, while a quieter side is still on time. So a side is held
/// to its own strength, not to both sides': 12 dB down, every one of its
/// beats fell just short of a good one ([`Beat::is_good`]), and the watch
/// was read at half its rate (Norm 269 on #4051).
pub(crate) fn both_sides_beat(beats: &[Beat], bph: u32, span_s: f64) -> bool {
    let Some((coef, _)) = fit_coef(beats) else {
        return false;
    };
    let half_filled = crate::beats::expected_beats(span_s, bph) / 4.0;
    let most = crate::beats::NOISE_DOUBT_FRACTION * 3600.0 / bph as f64;
    [0, 1].into_iter().all(|side| {
        let own = || beats.iter().filter(move |b| b.index.rem_euclid(2) == side);
        let typical = crate::dsp::median_of(own().map(|b| f64::from(b.quality))).unwrap_or(0.0);
        let least = f64::from(crate::beats::JUMP_QUALITY) * typical;
        let off: Vec<f64> = own()
            .filter(|b| f64::from(b.quality) > least)
            .map(|b| residual(b, &coef))
            .collect();
        off.len() >= FIT_MIN_BEATS && off.len() as f64 >= half_filled && robust_sd(&off) < most
    })
}

/// The beat period to measure shape and profiles with: the fitted one, or
/// the nominal 3600/bph when there is no fit (#807).
pub fn beat_period_s(fit: Option<&TimingFit>, bph: u32) -> f64 {
    fit.map_or(3600.0 / bph as f64, |f| f.period_s)
}

/// The balance's own beat period, s, fitted over the beats `beats` as
/// the rate is, or the nominal 3600/bph before there is a fit. Amplitude,
/// the tick profiles and the BE angle turn times into degrees with it,
/// never with the set rate's period, so a watch off its set rate reads its
/// true amplitude (Norm on #2224, #2228). Across a pause in the good beats
/// the count is provisional until the take is renumbered
/// ([`crate::breaks::renumber`]), so each run between pauses is fitted on
/// its own ([`fit_pieces`]); with no run of [`MIN_PIECE_S`], the longest
/// run alone. A count across a 6 s silence, off the set rate, skewed the
/// period by 1.5% and the amplitude with it (Trevor on #2252).
pub fn own_beat_period_s(beats: &[Beat], bph: u32) -> f64 {
    let good: Vec<Beat> = beats.iter().filter(|b| b.is_good()).copied().collect();
    let cuts: Vec<f64> = crate::clean::beat_pauses(&good).collect();
    if cuts.is_empty() {
        // [`fit`]'s period without its scatter, which nothing here asks for:
        // a quarter of the time on a take of two days (#4308).
        return fit_coef(beats).map_or(3600.0 / bph as f64, |(c, _)| c[1]);
    }
    let longest = || {
        let runs = pieces(beats, &cuts);
        let run = runs
            .into_iter()
            .max_by(|a, b| span(a).total_cmp(&span(b)))?;
        fit(run, bph)
    };
    let fitted = fit_pieces(beats, bph, &cuts).or_else(longest);
    beat_period_s(fitted.as_ref(), bph)
}

/// The time from a stretch's first beat to its last; 0 with none.
fn span(p: &[Beat]) -> f64 {
    match (p.first(), p.last()) {
        (Some(a), Some(b)) => b.time - a.time,
        _ => 0.0,
    }
}

/// The beat period, s, of a watch whose nominal period is `nominal` s and
/// which gains `rate_s_per_day`: the inverse of the rate the fit reads,
/// `(nominal / period - 1) * 86400`. The one rule for it (#640).
pub const fn period_s(nominal: f64, rate_s_per_day: f64) -> f64 {
    nominal / (1.0 + rate_s_per_day / 86_400.0)
}

/// Fit rate and beat error to a run of beats.
pub fn fit(beats: &[Beat], bph: u32) -> Option<TimingFit> {
    let (coef, sel) = fit_coef(beats)?;
    Some(fit_of((beats, &sel), &coef, coef[1], bph))
}

/// A lock's rate, s/d read at `bph` on the card's clock: the fit over
/// its first [`crate::beats::GUESS_SPAN_S`] of beats from the first of
/// `beats` (all of them, if fewer), as the rate was guessed on. The rate
/// [`OffStandard::of`] judges the lock on, once (Norm on #2316). The
/// count does not carry across a jump in `cuts` (sorted), so each run
/// between them is fitted on its own and the rates are weighted by the
/// beats each used.
pub fn lock_rate(beats: &[Beat], bph: u32, cuts: &[f64]) -> Option<f64> {
    let t0 = beats.first()?.time;
    let n = beats.partition_point(|b| b.time < t0 + crate::beats::GUESS_SPAN_S);
    let fits: Vec<TimingFit> = pieces(&beats[..n], cuts)
        .into_iter()
        .filter_map(|p| fit(p, bph))
        .collect();
    let used: usize = fits.iter().map(|f| f.beats_used).sum();
    let sum: f64 = fits
        .iter()
        .map(|f| f.rate_s_per_day * f.beats_used as f64)
        .sum();
    (used > 0).then(|| sum / used as f64)
}

/// The fit `coef` of the run `beats`, over those of them it kept, `sel`,
/// its rate read from `period` s.
fn fit_of((beats, sel): (&[Beat], &[&Beat]), coef: &[f64; 3], period: f64, bph: u32) -> TimingFit {
    let nominal = 3600.0 / bph as f64;
    let res: Vec<f64> = sel.iter().map(|b| residual(b, coef)).collect();
    TimingFit {
        rate_s_per_day: (nominal / period - 1.0) * 86400.0,
        beat_error_ms: both_sides_heard(beats).then_some(coef[2] * 1000.0),
        period_s: period,
        jitter_us: robust_sd(&res) * 1e6,
        beats_used: sel.len(),
    }
}

/// [`fit`] of one rate window whose beats are split in two halves at
/// `middle` s, its rate read from the halves: the beat period is the
/// fitted one plus the mean residual of the later half less the earlier
/// half's, over the beats between their mean indices (#2089, #2090).
///
/// The windows are laid on a grid of fixed step, so a cycle in the
/// timing whose period divides the step (the escape wheel's, 5 s on an
/// ETA 2824) meets every window at one phase. A straight-line fit through
/// a whole number of such cycles still reads a slope from them, the same
/// in every window, which moved a take's 10 s windows 1 to 2 s/d off its
/// whole-take rate. The halves' difference is blind to any cycle that
/// repeats every half window, and of the rates blind to them it has the
/// least variance; on white timing scatter its spread is 2/sqrt(3) of
/// the straight line's. Beat error stays the straight line's; the jitter
/// is the straight line's through every beat the track took, slid ones
/// too ([`Beat::is_tracked`]), as it says noise or watch (Norm on #2862).
/// None when either half has no beat the fit kept.
pub fn window_fit(beats: &[Beat], bph: u32, middle: f64) -> Option<TimingFit> {
    let took = fit_coef_of(beats, Beat::is_tracked);
    let (coef, sel) = fit_coef(beats)?;
    // Sums of index and residual in each half, and its beats.
    let mut sums = [[0.0; 3]; 2];
    for b in &sel {
        let h = &mut sums[usize::from(b.time >= middle)];
        h[0] += b.index as f64;
        h[1] += residual(b, &coef);
        h[2] += 1.0;
    }
    let [early, late] = sums;
    if early[2] == 0.0 || late[2] == 0.0 {
        return None;
    }
    let mean = |h: [f64; 3], k: usize| h[k] / h[2];
    let beats_apart = mean(late, 0) - mean(early, 0);
    let period = coef[1] + (mean(late, 1) - mean(early, 1)) / beats_apart;
    let mut f = fit_of((beats, &sel), &coef, period, bph);
    if let Some((c, took)) = took {
        let res: Vec<f64> = took.iter().map(|b| residual(b, &c)).collect();
        f.jitter_us = robust_sd(&res) * 1e6;
    }
    Some(f)
}

/// Signed beat error alone, ms, for runs too short to need the rate.
pub fn beat_error_ms(beats: &[Beat]) -> Option<f64> {
    fit_coef(beats).map(|(c, _)| c[2] * 1000.0)
}

/// Whether both sides of the watch are heard in `beats`: the side with
/// fewer good beats ([`Beat::is_good`]) has at least two thirds of the
/// other's. A beat error or an amplitude needs both, where a rate does not:
/// with one side silent, noise in its place is numbered as its beats (Norm
/// 268 on #4407). In 28 real takes the weaker side had at least 0.91 of the
/// stronger's in every 20 s.
pub(crate) fn both_sides_heard(beats: &[Beat]) -> bool {
    let mut good = [0usize; 2];
    for b in beats.iter().filter(|b| b.is_good()) {
        good[b.index.rem_euclid(2) as usize] += 1;
    }
    3 * good[0].min(good[1]) >= 2 * good[0].max(good[1])
}

/// [`both_sides_heard`] over the [`MIN_PIECE_S`] about a window of `beats`
/// (sorted by time) from `from_s` to `to_s`: the window's own 2 s hold too
/// few beats to say, as a knock can take four of one side's (#4407).
pub(crate) fn both_sides_heard_about(beats: &[Beat], from_s: f64, to_s: f64) -> bool {
    let about_s = (MIN_PIECE_S - (to_s - from_s)).max(0.0) / 2.0;
    let lo = beats.partition_point(|b| b.time < from_s - about_s);
    let hi = beats.partition_point(|b| b.time < to_s + about_s);
    both_sides_heard(&beats[lo..hi])
}

fn residual(b: &Beat, c: &[f64; 3]) -> f64 {
    b.time - (c[0] + c[1] * b.index as f64 + c[2] * side(b.index))
}

/// Residual of every beat against one fit for the whole recording:
/// how far each beat is from where a constant rate would put it, seconds.
pub fn residuals(beats: &[Beat]) -> Option<Vec<f64>> {
    let (coef, _) = fit_coef(beats)?;
    Some(beats.iter().map(|b| residual(b, &coef)).collect())
}

/// The stretches of `beats` (sorted by time) between `cuts`, times on the
/// beats' own axis.
fn pieces<'a>(beats: &'a [Beat], cuts: &[f64]) -> Vec<&'a [Beat]> {
    let mut out = Vec::new();
    let mut lo = 0;
    for &c in cuts {
        let hi = lo + beats[lo..].partition_point(|b| b.time < c);
        out.push(&beats[lo..hi]);
        lo = hi;
    }
    out.push(&beats[lo..]);
    out
}

/// The shortest stretch between cuts that [`fit_pieces`] and
/// [`residuals_pieces`] read, seconds: the length of the 10 s bins the
/// readings rest on. A shorter stretch is the ragged edge of a mask or a
/// gap and is left out rather than fitted, since a few seconds of beats
/// give a rate several s/d out.
pub const MIN_PIECE_S: f64 = 10.0;

/// Whether a stretch between cuts can be [`MIN_PIECE_S`] long: its first
/// to last beat spans that less two of its own beat periods, as a stretch
/// exactly 10 s long starts and ends up to a beat outside its beats
/// (Norm on #3930).
fn whole(p: &[Beat]) -> bool {
    let (Some(a), Some(b)) = (p.first(), p.last()) else {
        return false;
    };
    let periods = (b.index - a.index) as f64;
    periods > 0.0 && span(p) * (1.0 + 2.0 / periods) >= MIN_PIECE_S - 1e-9
}

/// The share of a stretch's beats, from its first to its last, that must
/// have been found for a rate to count it beside one with as many
/// (Norm 268 on #3824). Where a nearly stopped watch follows the take's own,
/// a few of its beats fall near the first one's places, and a stretch of them
/// reads hundreds of s/d. In the corpus's takes no stretch of one watch has
/// under 0.80 of its beats, its dying watch's last minute; such wrong ones
/// had 0.32 to 0.46.
const MIN_PIECE_FOUND: f64 = 0.5;

/// The stretches between `cuts` a rate is read from: each long enough
/// ([`whole`]), but for those with under [`MIN_PIECE_FOUND`] of their beats
/// found where another has that share.
fn read_pieces<'a>(beats: &'a [Beat], cuts: &[f64]) -> Vec<&'a [Beat]> {
    let found = |p: &&[Beat]| {
        let held = p
            .last()
            .zip(p.first())
            .map_or(0, |(b, a)| b.index - a.index)
            + 1;
        p.len() as f64 >= MIN_PIECE_FOUND * held as f64
    };
    let mut read = pieces(beats, cuts);
    read.retain(|p| whole(p));
    // A fit of a long take takes a while, so only where one may be left out.
    let short = !read.iter().all(found);
    if short && read.iter().any(|p| found(p) && fit_coef(p).is_some()) {
        read.retain(found);
    }
    read
}

/// Whether the beats from `a` to `b` themselves span [`MIN_PIECE_S`], for
/// the watch's last beat (`beats::last_watch_beat_s`). Not [`whole`]'s
/// rule: that asks how long a stretch between two cuts is, this how long
/// the watch was heard beating, which has no cuts to allow for.
pub(crate) fn spans_piece(a: &Beat, b: &Beat) -> bool {
    b.time - a.time >= MIN_PIECE_S - 1e-9
}

/// [`fit`] for a take with breaks: each stretch between `cuts` is fitted on
/// its own, since the phase (and after a long gap the rate) does not carry
/// across a break, and the fits are combined weighted by the beats each
/// used: a beat-weighted mean of the stretches' fits, not the time gained
/// over the time heard (that is [`rate_over_run`]).
/// The beat error is each stretch's own, from [`GAINED_FROM_S`] heard read
/// slice by slice ([`beat_error_by_slice`]), combined as [`signed_across`]
/// says over the stretches that have one. Stretches shorter than [`MIN_PIECE_S`], or with too few
/// of their beats found ([`MIN_PIECE_FOUND`]), are left out. With no cuts
/// this is [`fit`], but for that beat error.
pub fn fit_pieces(beats: &[Beat], bph: u32, cuts: &[f64]) -> Option<TimingFit> {
    let slice = beat_error_slice_s(beats, cuts);
    if cuts.is_empty() {
        let mut f = fit(beats, bph)?;
        if let Some((be, _)) = slice.and_then(|s| beat_error_by_slice(beats, s)) {
            f.beat_error_ms = Some(be);
        }
        return Some(f);
    }
    let read = read_pieces(beats, cuts);
    let (read, fits): (Vec<&[Beat]>, Vec<TimingFit>) = read
        .into_iter()
        .filter_map(|p| Some((p, fit(p, bph)?)))
        .unzip();
    let n: usize = fits.iter().map(|f| f.beats_used).sum();
    if n == 0 {
        return None;
    }
    let mean = |g: &dyn Fn(&TimingFit) -> f64| {
        fits.iter().map(|f| g(f) * f.beats_used as f64).sum::<f64>() / n as f64
    };
    let rate = mean(&|f| f.rate_s_per_day);
    Some(TimingFit {
        rate_s_per_day: rate,
        beat_error_ms: signed_across(
            &read
                .iter()
                .zip(&fits)
                .filter_map(|(p, f)| {
                    let own = || Some((f.beat_error_ms?, f.beats_used as f64));
                    slice.and_then(|s| beat_error_by_slice(p, s)).or_else(own)
                })
                .collect::<Vec<_>>(),
        ),
        period_s: period_s(3600.0 / bph as f64, rate),
        jitter_us: mean(&|f| f.jitter_us),
        beats_used: n,
    })
}

/// The length of the slices the drop's beat error is read in over `beats`
/// cut at `cuts`; none under [`GAINED_FROM_S`] heard, where each stretch's
/// one line gives it (Norm 268 on #4650).
fn beat_error_slice_s(beats: &[Beat], cuts: &[f64]) -> Option<f64> {
    if span(beats) < GAINED_FROM_S {
        return None;
    }
    let heard = read_pieces(beats, cuts).into_iter().map(span).sum::<f64>();
    (heard >= GAINED_FROM_S).then(|| slice_s(span(beats)))
}

/// The drop's beat error over one unbroken stretch, signed, ms, and the
/// beats it used: the mean of its slices' own lines, weighted by the beats
/// each used. About one line through hours of a changing rate the beats lie
/// up to seconds off, and where the sides miss different beats part of that
/// reads as beat error (#4650). The slices are of one length, at least
/// `slice_s`, or the whole of a shorter stretch. Their signs are kept: the
/// beat numbers run through a stretch, so its sides can't change places
/// within it. None where no slice hears both sides.
fn beat_error_by_slice(stretch: &[Beat], slice_s: f64) -> Option<(f64, f64)> {
    let from = stretch.first()?.time;
    let slices = (span(stretch) / slice_s).floor().max(1.0);
    let length = span(stretch) / slices;
    let ends: Vec<f64> = (1..slices as usize)
        .map(|i| from + i as f64 * length)
        .collect();
    let (mut sum, mut used) = (0.0, 0.0);
    for p in pieces(stretch, &ends) {
        let Some((c, sel)) = fit_coef(p).filter(|_| both_sides_heard(p)) else {
            continue;
        };
        sum += c[2] * 1000.0 * sel.len() as f64;
        used += sel.len() as f64;
    }
    (used > 0.0).then(|| (sum / used, used))
}

/// The seconds of beats that [`fit_pieces`] over `beats` rests on: from the
/// first to the last that each stretch's fit keeps, over the stretches it
/// reads (Norm 119 on #2833). None where there is no fit.
fn fitted_span_s(beats: &[Beat], cuts: &[f64]) -> Option<f64> {
    let read = match cuts {
        [] => vec![beats],
        _ => read_pieces(beats, cuts),
    };
    (read.into_iter())
        .filter_map(crate::measure::fit_span::fitted_ends)
        .map(|(a, b)| b - a)
        .reduce(|a, b| a + b)
}

/// The mean time of the good beats [`fit_pieces`] over `beats` reads: when
/// the rate it gives is of, where the rate drifts steadily (#4408).
pub(crate) fn fitted_mean_s(beats: &[Beat], cuts: &[f64]) -> Option<f64> {
    let read = match cuts {
        [] => vec![beats],
        _ => read_pieces(beats, cuts),
    };
    let good = read.into_iter().flatten().filter(|b| b.is_good());
    crate::dsp::mean_of(good.map(|b| b.time))
}

/// Whether [`fit_pieces`] over `beats`, a reading over `over_s` seconds,
/// rests on enough of them to give its figures
/// ([`crate::measure::fit_span::enough_s`]): the one rule every reader of a
/// saved stretch asks, as live asks it of its own fit (#2833).
pub(crate) fn rests_on_enough(beats: &[Beat], cuts: &[f64], over_s: f64) -> bool {
    // Fitted again only where the rule can apply.
    over_s < crate::measure::SHORT_SPAN_S
        || crate::measure::fit_span::enough_s(over_s, fitted_span_s(beats, cuts))
}

/// The rate over a run, s/d: the time the watch gained over the time it
/// was heard, read from the phase at the ends of each whole stretch
/// between `cuts` (Norm on #2093). In a stretch at least two `end_s`
/// long, a [`fit`] over its first and its last `end_s` of beats places its
/// first and last beat on true time, and its gain is their beat count
/// times the nominal period less the time between them; a shorter
/// stretch gives its own fit's rate over its span. The gains and the times
/// heard are summed. The mean of short fits would not do: a slice that
/// holds whole turns of a wheel's timing cycle (10 s, two turns of a 5 s
/// escape wheel) sees it at one phase every time and reads its slope
/// skewed, +1.15 s/d on a 30 min ETA 2824 take. None when no stretch is
/// fitted.
pub fn rate_over_run(beats: &[Beat], bph: u32, cuts: &[f64], end_s: f64) -> Option<f64> {
    let nominal = 3600.0 / bph as f64;
    let (mut gained, mut heard) = (0.0, 0.0);
    for p in read_pieces(beats, cuts) {
        let (first, last) = (p.first()?, p.last()?);
        let at = |run: &[Beat], b: &Beat| -> Option<f64> {
            let (c, _) = fit_coef(run)?;
            Some(c[0] + c[1] * b.index as f64)
        };
        let ends = if span(p) >= 2.0 * end_s {
            let head = &p[..p.partition_point(|b| b.time < first.time + end_s)];
            let tail = &p[p.partition_point(|b| b.time <= last.time - end_s)..];
            at(head, first).zip(at(tail, last))
        } else {
            None
        };
        match ends {
            Some((t0, t1)) if t1 > t0 => {
                gained += (last.index - first.index) as f64 * nominal - (t1 - t0);
                heard += t1 - t0;
            }
            _ => {
                let Some(f) = fit(p, bph) else { continue };
                gained += f.rate_s_per_day / 86_400.0 * span(p);
                heard += span(p);
            }
        }
    }
    (heard > 0.0).then(|| gained / heard * 86_400.0)
}

/// Seconds of beats heard from which a reading's rate is the time gained
/// over the time heard ([`rate_over_run`]). A shorter one keeps its fit:
/// what the ends hear of a wheel's timing cycle counts for too much in it.
/// 35 min, not the 30 min people choose, where the sound card's clock
/// would decide which rule a reading gets (Norm on #3490).
pub const GAINED_FROM_S: f64 = 2100.0;

/// The length of a run's slices, and of the ends [`rate_over_run`] reads
/// it from, for a run of `duration_s`.
pub fn slice_s(duration_s: f64) -> f64 {
    (duration_s / 400.0).clamp(10.0, 600.0).round()
}

/// [`fit_pieces`] with, from [`GAINED_FROM_S`] heard, its rate the time
/// gained over the time heard: one line counts a run's middle most and its
/// ends least, so a rate that starts high and soon settles reads low on it
/// (#2093, #3490).
pub fn fit_run(beats: &[Beat], bph: u32, cuts: &[f64]) -> Option<TimingFit> {
    let mut f = fit_pieces(beats, bph, cuts)?;
    let heard = read_pieces(beats, cuts).into_iter();
    if heard.map(span).sum::<f64>() >= GAINED_FROM_S {
        if let Some(rate) = rate_over_run(beats, bph, cuts, slice_s(span(beats))) {
            f.rate_s_per_day = rate;
            f.period_s = period_s(3600.0 / bph as f64, rate);
        }
    }
    Some(f)
}

/// A signed figure (a beat error) over stretches, each `(value, weight)`:
/// their weighted mean when the stretches agree in sign, else the weighted
/// mean of their sizes, given as positive, so a sign that turns over across
/// a break does not cancel the size the watch has either side.
pub fn signed_across(parts: &[(f64, f64)]) -> Option<f64> {
    let w: f64 = parts.iter().map(|p| p.1).sum();
    if w.is_nan() || w <= 0.0 {
        return None;
    }
    let mixed = parts.iter().any(|p| p.0 > 0.0) && parts.iter().any(|p| p.0 < 0.0);
    let v = |x: f64| if mixed { x.abs() } else { x };
    Some(parts.iter().map(|p| v(p.0) * p.1).sum::<f64>() / w)
}

/// Whether the beat error turns over across `cuts`: the whole stretches
/// that [`fit_pieces`] fits differ in the sign of the beat error it reads
/// in each, so it combines them as sizes. Other beat-error figures over the same beats
/// follow this one decision ([`median_signed`]), so they keep one sign.
pub fn sign_turns(beats: &[Beat], bph: u32, cuts: &[f64]) -> bool {
    let slice = beat_error_slice_s(beats, cuts);
    let be: Vec<f64> = read_pieces(beats, cuts)
        .into_iter()
        .filter_map(|p| match slice.and_then(|s| beat_error_by_slice(p, s)) {
            Some((be, _)) => Some(be),
            None => fit(p, bph)?.beat_error_ms,
        })
        .collect();
    be.iter().any(|&v| v > 0.0) && be.iter().any(|&v| v < 0.0)
}

/// The median of signed figures (a beat error's 2 s windows): of their
/// sizes, given as positive, where the sign turns over ([`sign_turns`]),
/// else of the values.
pub fn median_signed(values: impl Iterator<Item = f64>, turned: bool) -> Option<f64> {
    let mut v: Vec<f64> = values
        .filter(|x| x.is_finite())
        .map(|x| if turned { x.abs() } else { x })
        .collect();
    (!v.is_empty()).then(|| crate::dsp::median(&mut v))
}

/// [`residuals`] for a take with breaks: each stretch against its own fit,
/// and NaN for a stretch shorter than [`MIN_PIECE_S`]. With no cuts this
/// is [`residuals`].
pub fn residuals_pieces(beats: &[Beat], cuts: &[f64]) -> Option<Vec<f64>> {
    if cuts.is_empty() {
        return residuals(beats);
    }
    let mut out = Vec::with_capacity(beats.len());
    for p in pieces(beats, cuts) {
        match whole(p).then(|| residuals(p)).flatten() {
            Some(r) => out.extend(r),
            None => out.extend(vec![f64::NAN; p.len()]),
        }
    }
    out.iter().any(|r| r.is_finite()).then_some(out)
}

/// Rate, beat error and jitter in consecutive windows of `window_s`.
#[derive(Debug, Clone, Serialize)]
pub struct WindowFit {
    pub start_s: f64,
    pub end_s: f64,
    pub fit: TimingFit,
}

/// The beat rate, bph, of a beat period of `period_s` seconds: `3600 / P`.
/// For a Swiss lever, bph and vph are the same number. The one rule for
/// the beat rate heard (Norm on #2223, point 1).
pub fn vph_of_period(period_s: f64) -> f64 {
    3600.0 / period_s
}

/// The beat rate heard, read from a rate and its ± over one stretch on
/// one clock: never a second fit, never snapped to a standard rate, and
/// never rebuilt from a rounded figure (Norm on #2223). JSON carries it
/// unrounded as `bph_measured` and `bph_measured_se` (Max on #2224).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MeasuredRate {
    /// The beat rate heard, bph.
    #[serde(rename = "bph_measured")]
    pub bph: f64,
    /// Its standard error, bph: the rate's, scaled. None when the rate
    /// has no ± (Norm on #2223, point 3).
    #[serde(rename = "bph_measured_se")]
    pub se: Option<f64>,
}

impl MeasuredRate {
    /// The beat rate heard where `rate_s_per_day` (with its ± `rate_se`)
    /// is read against `bph`: `3600 / P`, with `P` the beat period that
    /// rate is the fit's reading of ([`period_s`]), so on the rate's own
    /// clock and stretch. Its ± is `bph × σ_r / 86,400` with `bph` the
    /// rate read against, since the rate heard is `bph × (1 + r / 86,400)`
    /// (Norm on #2223, point 3, and on #2303). None with no rate.
    pub fn of(bph: u32, rate_s_per_day: Option<f64>, rate_se: Option<f64>) -> Option<Self> {
        let rate = rate_s_per_day.filter(|r| r.is_finite())?;
        let heard = vph_of_period(period_s(3600.0 / f64::from(bph), rate));
        Some(MeasuredRate {
            bph: heard,
            se: rate_se
                .filter(|s| s.is_finite() && *s > 0.0)
                .map(|s| f64::from(bph) * s / 86_400.0),
        })
    }

    /// The beat rate heard at its place, whole bph, rounded as
    /// [`crate::figure_text::fixed_text`] writes it (ties to even).
    pub fn whole(&self) -> f64 {
        self.bph.round_ties_even()
    }

    /// How far the beat rate heard is from a rate the user set, whole
    /// bph: the heard rate at its place less the set rate, so a difference
    /// of figures keeps their place (Norm on #2223, point 4). Only against
    /// a set rate: Auto's guess is not a target. The one rule for it, so
    /// the app's heard line and the `set_rate_disagrees` chip give the
    /// same number (Norm 149 on #2223, point 4).
    pub fn offset_from(&self, set: u32) -> f64 {
        self.whole() - f64::from(set)
    }

    /// Writes its keys, as its own JSON gives them, into the JSON object
    /// `doc`: for a document whose reading is not a struct of its own.
    pub fn write_into(&self, doc: &mut serde_json::Value) {
        if let (Some(d), Ok(serde_json::Value::Object(m))) =
            (doc.as_object_mut(), serde_json::to_value(self))
        {
            d.extend(m);
        }
    }

    /// The rate, s/d, that the beat rate heard reads against the beat
    /// rate `bph`: `(bph heard / bph − 1) × 86,400`, from the periods, so
    /// unrounded and never a difference of rates (Norm on #2225).
    pub fn rate_against(&self, bph: u32) -> f64 {
        (self.bph / f64::from(bph) - 1.0) * 86_400.0
    }
}

/// Whether a rate read against a standard rate, s/d, is within
/// [`crate::beats::STANDARD_REACH_S_PER_DAY`] of it, the one rule: 1.16%,
/// under half the narrowest gap between standard rates (17,280 to 18,000
/// is 4.1%), so no rate is in reach of two standards, and wide enough for
/// a badly magnetised watch. The guess's own slack is only where it
/// searches (Norm on #2223, point 5).
pub fn in_standard_reach(rate_s_per_day: f64) -> bool {
    rate_s_per_day.abs() <= crate::beats::STANDARD_REACH_S_PER_DAY
}

/// A standard beat rate beside the beat rate heard, and the rate the
/// watch reads against it, s/d ([`MeasuredRate::rate_against`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct StandardSide {
    pub bph: u32,
    pub rate_s_per_day: f64,
}

/// A watch on Auto heard further than
/// [`crate::beats::STANDARD_REACH_S_PER_DAY`] from the standard rate it
/// was read against (Norm on #2223, point 5): no standard rate is in
/// reach, so no rate in s/d is given. What is given is the beat rate
/// heard, with its ±, and the standard rate on each side of it with the
/// rate the watch reads against each. Auto never picks one of them as
/// the target. The caveat `off_standard_rate`
/// ([`crate::measure::Caveat::OffStandardRate`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, serde::Deserialize)]
pub struct OffStandard {
    /// The beat rate heard, bph ([`MeasuredRate`]).
    pub bph_measured: f64,
    /// Its standard error, bph; null when the rate has no ±, as the
    /// reading's own `bph_measured_se`.
    #[serde(default)]
    pub bph_measured_se: Option<f64>,
    /// The nearest standard rate below the beat rate heard; none below
    /// the slowest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<StandardSide>,
    /// The nearest standard rate above it; none above the fastest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above: Option<StandardSide>,
}

impl OffStandard {
    /// The standard rate the beat rate heard over a lock is nearest, when
    /// it is within [`crate::beats::STANDARD_REACH_S_PER_DAY`] of it (Norm
    /// on #2316): `lock_rate` is the lock's rate in s/d read at `bph`, on
    /// the card's clock, over its first [`crate::beats::GUESS_SPAN_S`] of
    /// beats. A lock on Auto takes this standard even when it is not the
    /// one guessed (17,280 at +990 s/d guessed as 18,000). None when no
    /// standard is within reach.
    pub fn nearest_in_reach(bph: u32, lock_rate: f64) -> Option<u32> {
        let m = MeasuredRate::of(bph, Some(lock_rate).filter(|r| r.is_finite()), None)?;
        crate::beats::STANDARD_BPH
            .iter()
            // The rate read at `bph` is its own, to the bit.
            .map(|&b| {
                (
                    b,
                    if b == bph {
                        lock_rate
                    } else {
                        m.rate_against(b)
                    },
                )
            })
            .filter(|&(_, r)| in_standard_reach(r))
            .min_by(|x, y| x.1.abs().total_cmp(&y.1.abs()))
            .map(|(b, _)| b)
    }

    /// A lock's verdict (Norm on #2223 and #2316): on Auto (no `bph_set`),
    /// the lock read at `bph` is off every standard rate when its
    /// `lock_rate` ([`Self::nearest_in_reach`]) is further than the reach
    /// from every one of [`crate::beats::STANDARD_BPH`], not only from the
    /// rate guessed. Then it gives the lock's own figures. Judged once per
    /// lock: every reading in the lock takes the verdict, however its own
    /// rate moves, so a watch running down keeps its s/d. None with a rate
    /// set, with no rate for the lock yet, or with a standard in reach.
    pub fn of(bph_set: Option<u32>, bph: u32, lock_rate: Option<f64>) -> Option<Self> {
        let rate = lock_rate.filter(|r| r.is_finite() && bph_set.is_none())?;
        let near = Self::nearest_in_reach(bph, rate);
        let o = Self::reading(bph, Some(rate), None);
        let sides = |o: &Self| [o.below, o.above].into_iter().flatten();
        // Off: no side in reach. In reach: the side nearest is (Norm).
        debug_assert!(
            near.is_some()
                || o.as_ref()
                    .is_some_and(|o| sides(o).all(|s| !in_standard_reach(s.rate_s_per_day))),
            "off-standard with a side in reach at {bph} bph, {rate} s/d"
        );
        debug_assert!(
            near.is_none()
                || o.as_ref()
                    .is_some_and(|o| sides(o).any(|s| in_standard_reach(s.rate_s_per_day))),
            "a standard in reach that is no side at {bph} bph, {rate} s/d"
        );
        o.filter(|_| near.is_none())
    }

    /// The figures of one reading in a lock judged off every standard rate
    /// ([`Self::of`]): its own rate `rate_s_per_day` (± `rate_se`), read
    /// against the beat rate `bph`, as the beat rate heard, and the
    /// standard rate on each side with the rate read against each. None
    /// with no rate.
    pub fn reading(bph: u32, rate_s_per_day: Option<f64>, rate_se: Option<f64>) -> Option<Self> {
        let rate = rate_s_per_day.filter(|r| r.is_finite())?;
        let m = MeasuredRate::of(bph, Some(rate), rate_se)?;
        // The rate read at `bph` is its own, to the bit.
        let side = |b: &u32| StandardSide {
            bph: *b,
            rate_s_per_day: if *b == bph { rate } else { m.rate_against(*b) },
        };
        let standard = crate::beats::STANDARD_BPH;
        Some(OffStandard {
            bph_measured: m.bph,
            bph_measured_se: m.se,
            below: standard
                .iter()
                .rev()
                .find(|&&b| f64::from(b) <= m.bph)
                .map(side),
            above: standard.iter().find(|&&b| f64::from(b) > m.bph).map(side),
        })
    }

    /// The beat rate heard, as every reading gives it beside its rate.
    pub fn measured(&self) -> MeasuredRate {
        MeasuredRate {
            bph: self.bph_measured,
            se: self.bph_measured_se,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The beat period of a watch 5 s/d fast, true seconds.
    const PERIOD: f64 = crate::synth::period(0.125, 5.0);

    /// An hour of a watch 5 s/d fast on true time, heard on a card 20 ppm
    /// slow, as audio seconds: with `gap_s` of true time unheard from
    /// audio second `at`.
    fn heard_on_slow_card(at: f64, gap_s: f64) -> Vec<Beat> {
        let k = 1.0 + 20e-6;
        (0..28_800)
            .filter_map(|i| {
                let true_s = i as f64 * PERIOD;
                let audio = if true_s < at * k {
                    true_s / k
                } else if true_s >= at * k + gap_s {
                    (true_s - gap_s) / k
                } else {
                    return None;
                };
                Some(Beat {
                    index: i,
                    time: audio,
                    quality: 1.0,
                })
            })
            .collect()
    }

    /// The spread of the beats' leads on true time, ms.
    fn spread(beats: &[Beat], breaks: &[crate::breaks::Break], clock: &ClockFit) -> f64 {
        let a = Anchor::centre_on_true(beats, PERIOD, 8, breaks, Some(clock)).unwrap();
        let leads = beats
            .iter()
            .map(|b| a.lead_on_true(b, PERIOD, breaks, Some(clock)));
        let (lo, hi) = leads.fold((f64::MAX, f64::MIN), |(lo, hi), l| (lo.min(l), hi.max(l)));
        hi - lo
    }

    #[test]
    fn leads_on_a_corrected_take_lie_along_its_rate() {
        // On the card's seconds the leads tilt by 72 ms over the hour from
        // the rate the readings give; on true time they lie flat.
        let beats = heard_on_slow_card(f64::INFINITY, 0.0);
        let clock = ClockFit::fixed(-20.0, 3_600.0);
        assert!(spread(&beats, &[], &clock) < 1e-3);
        let w = Anchor::centre_on(&beats, PERIOD, 8).unwrap();
        let leads = beats.iter().map(|b| w.lead_ms(b, PERIOD));
        let (lo, hi) = leads.fold((f64::MAX, f64::MIN), |(lo, hi), l| (lo.min(l), hi.max(l)));
        assert!((hi - lo - 72.0).abs() < 0.5, "{}", hi - lo);
        // Without a clock or breaks, true time is the card's.
        let a = Anchor::centre_on_true(&beats, PERIOD, 8, &[], None).unwrap();
        let b = &beats[1_000];
        assert_eq!(a.lead_on_true(b, PERIOD, &[], None), a.lead_ms(b, PERIOD));
    }

    #[test]
    fn each_break_is_counted_once() {
        // A 60 s pause at 1,800 s: listed but not in a fixed clock, its gap
        // comes from the breaks; seen in the clock log too, the clock puts
        // it back and is not given it again.
        let at = 1_800.0;
        let beats = heard_on_slow_card(at, 60.0);
        let listed = vec![crate::breaks::Break {
            audio_s: at,
            gap_s: 60.0,
        }];
        assert!(spread(&beats, &listed, &ClockFit::fixed(-20.0, 3_600.0)) < 1e-3);
        let k = 1.0 + 20e-6;
        let pairs: Vec<(f64, f64)> = (0..=720)
            .map(|i| {
                let a = i as f64 * 5.0;
                (a, 1.79e9 + a * k + if a >= at { 60.0 } else { 0.0 })
            })
            .collect();
        let mut logged = ClockFit::new(&pairs).unwrap();
        let breaks = crate::breaks::on_clock(listed, Some(&mut logged));
        assert_eq!(logged.breaks.len(), 1);
        assert!(spread(&beats, &breaks, &logged) < 1e-3);
    }

    #[test]
    fn a_beat_is_on_the_true_time_the_readings_use() {
        // Two listed breaks, the log seeing only the first: each beat's
        // true second is the one the readings' cuts give it.
        let k = 1.0 + 20e-6;
        let pairs: Vec<(f64, f64)> = (0..=720)
            .map(|i| {
                let a = i as f64 * 5.0;
                (a, 1.79e9 + a * k + if a >= 600.0 { 60.0 } else { 0.0 })
            })
            .collect();
        let mut clock = ClockFit::new(&pairs).unwrap();
        let listed = vec![
            crate::breaks::Break {
                audio_s: 600.0,
                gap_s: 60.0,
            },
            crate::breaks::Break {
                audio_s: 900.0,
                gap_s: 30.0,
            },
        ];
        let breaks = crate::breaks::on_clock(listed, Some(&mut clock));
        let cuts = crate::clean::Cuts::new(Some(&clock), &breaks, &[]);
        for t in [100.0, 700.0, 1_000.0, 3_000.0] {
            let b = Beat {
                index: 0,
                time: t,
                quality: 1.0,
            };
            assert_eq!(
                on_true_time(&b, &breaks, Some(&clock)).time,
                cuts.true_time(t)
            );
        }
    }

    #[test]
    fn signs_that_turn_over_combine_as_sizes() {
        assert_eq!(signed_across(&[(-0.6, 1.0), (0.6, 1.0)]), Some(0.6));
        assert!((signed_across(&[(-0.6, 3.0), (-0.2, 1.0)]).unwrap() + 0.5).abs() < 1e-12);
        assert_eq!(signed_across(&[(0.4, 1.0), (0.0, 1.0)]), Some(0.2));
        assert_eq!(signed_across(&[]), None);
        assert_eq!(
            median_signed([-0.6, -0.5, 0.6].into_iter(), true),
            Some(0.6)
        );
        assert_eq!(
            median_signed([-0.6, -0.5, 0.6].into_iter(), false),
            Some(-0.5)
        );
        assert_eq!(median_signed([f64::NAN].into_iter(), false), None);
        let flip = |mut b: Vec<Beat>, at: f64| {
            b.iter_mut()
                .filter(|x| x.time >= at)
                .for_each(|x| x.index += 1);
            b
        };
        let both = flip(take(5.5, &[(0.0, 12.0), (20.0, 32.0)]), 19.0);
        assert!(sign_turns(&both, 28800, &[19.0]));
        assert!(!sign_turns(&both, 28800, &[]));
        let k = both.partition_point(|b| b.time < 19.0);
        assert!(!sign_turns(&both[..k], 28800, &[19.0]));
        assert!(!sign_turns(
            &take(5.5, &[(0.0, 12.0), (20.0, 32.0)]),
            28800,
            &[19.0]
        ));
        let scrap = flip(take(5.5, &[(0.0, 40.0), (50.0, 52.0)]), 45.0);
        assert!(!sign_turns(&scrap, 28800, &[45.0]));
    }

    /// A steady watch heard either side of a break whose gap is `gap_s`
    /// true seconds, numbered as the live engine numbers them on audio
    /// seconds and then by core across the break: its lead on true time
    /// is the same either side.
    fn lead_across(gap_s: f64) -> (f64, f64, f64) {
        use crate::breaks::{renumber, Break};
        let p = 0.125;
        let at = 200.0;
        // True beat times, the gap's left out of the sound.
        let mut beats: Vec<Beat> = Vec::new();
        for k in 0..((at + gap_s + 200.0) / p) as i64 {
            let t = k as f64 * p + side(k) * 3e-4;
            let audio = if t < at {
                t
            } else if t >= at + gap_s {
                t - gap_s
            } else {
                continue;
            };
            let index = beats
                .last()
                .map_or(0, |l| l.index + crate::beats::beats_on(audio - l.time, p));
            beats.push(Beat {
                index,
                time: audio,
                quality: 1.0,
            });
        }
        let breaks = [Break { audio_s: at, gap_s }];
        renumber(&mut beats, &mut Vec::new(), &breaks, &[], 28800);
        let anchor = Anchor::centre_on_true(&beats[..16], p, 16, &breaks, None).unwrap();
        let mean = |keep: &dyn Fn(&Beat) -> bool, lead: &dyn Fn(&Beat) -> f64| {
            let v: Vec<f64> = beats.iter().filter(|b| keep(b)).map(lead).collect();
            v.iter().sum::<f64>() / v.len() as f64
        };
        let wall = |b: &Beat| anchor.lead_on_true(b, p, &breaks, None);
        let before = mean(&|b| b.time < at, &wall);
        let after = mean(&|b| b.time >= at, &wall);
        // On audio seconds, as the strip read it before.
        let audio = Anchor::centre_on(&beats[..16], p, 16).unwrap();
        let shifts = crate::breaks::index_shifts(&breaks, 28800);
        let old = |b: &Beat| {
            let b = Beat {
                index: b.index - crate::breaks::index_shift_at(&shifts, b.time),
                ..*b
            };
            audio.lead_ms(&b, p)
        };
        let jump = mean(&|b| b.time >= at, &old) - mean(&|b| b.time < at, &old);
        (before, after, jump)
    }

    #[test]
    fn a_steady_watchs_lead_on_true_time_runs_on_through_a_gap() {
        let (before, after, jump) = lead_across(1800.0371);
        assert!((after - before).abs() < 0.01, "{before} then {after}");
        // On audio seconds it moved by the gap's part of a beat.
        assert!(jump.abs() > 30.0, "{jump}");
    }

    #[test]
    fn a_steady_watchs_lead_on_true_time_runs_on_through_a_jump() {
        let (before, after, _) = lead_across(0.0);
        assert!((after - before).abs() < 0.01, "{before} then {after}");
    }

    /// Beats at `rate` s/d with 0.3 ms beat error and a little jitter, on
    /// the stretches given, numbered on one grid.
    fn take(rate: f64, spans: &[(f64, f64)]) -> Vec<Beat> {
        let p = period_s(0.125, rate);
        let mut seed = 7u64;
        let mut noise = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 2e-4
        };
        (0..(spans.last().unwrap().1 / p) as i64)
            .map(|k| Beat {
                index: k,
                time: k as f64 * p + side(k) * 3e-4 + noise(),
                quality: 1.0,
            })
            .filter(|b| spans.iter().any(|&(a, e)| b.time >= a && b.time < e))
            .collect()
    }

    #[test]
    fn a_ragged_piece_does_not_pull_the_rate() {
        // Masks at 60-90 s, 180-182 s and 183.5-190 s leave a 60 s piece
        // and a 1.5 s piece between them at 182-183.5 s.
        let beats = take(
            5.5,
            &[(0.0, 60.0), (90.0, 180.0), (182.0, 183.5), (190.0, 600.0)],
        );
        let cuts = [60.0, 180.0, 183.5 + 1e-3];
        let mut skewed = beats.clone();
        // The short piece's few beats, slewed as after a knock.
        for b in skewed
            .iter_mut()
            .filter(|b| b.time >= 182.0 && b.time < 183.5)
        {
            b.time += (b.time - 182.0) * 2e-4;
        }
        let f = fit_pieces(&skewed, 28800, &cuts).unwrap();
        assert!(
            (f.rate_s_per_day - 5.5).abs() < 0.005,
            "{}",
            f.rate_s_per_day
        );
        let be = f.beat_error_ms.unwrap();
        assert!((be - 0.3).abs() < 0.01, "{be}");
        let r = residuals_pieces(&skewed, &cuts).unwrap();
        let short = skewed
            .iter()
            .zip(&r)
            .filter(|(b, _)| b.time >= 182.0 && b.time < 183.5);
        assert!(short.clone().count() > 6 && short.clone().all(|(_, r)| r.is_nan()));
        assert!(skewed
            .iter()
            .zip(&r)
            .filter(|(b, _)| b.time > 190.0)
            .all(|(_, r)| r.is_finite()));
    }

    /// As a Reverso and then the corpus's dying 28,800 watch read, joined at
    /// one level (Norm 268 on #3824): of the second watch's 40 s, one beat in
    /// three falls near the first one's places, 180 s/d slow of them.
    #[test]
    fn a_stretch_with_under_half_its_beats_counts_only_beside_no_better_one() {
        for own_s in [150.0, 2400.0] {
            let to = own_s + 40.0;
            let mut beats = take(2.86, &[(0.0, own_s), (own_s, to)]);
            beats.retain(|b| b.time < own_s || b.index % 3 == 0);
            for b in beats.iter_mut().filter(|b| b.time >= own_s) {
                b.time += (b.time - own_s) * 180.0 / 86400.0;
            }
            let cuts = [own_s];
            let own = beats.partition_point(|b| b.time < own_s);
            let rate = |beats: &[Beat], cuts: &[f64]| {
                let f = fit_run(beats, 28800, cuts).unwrap();
                f.rate_s_per_day
            };
            let got = rate(&beats, &cuts);
            assert!((got - 2.86).abs() < 0.01, "{own_s} s: {got}");
            assert!(!sign_turns(&beats, 28800, &cuts));
            let span = fitted_span_s(&beats, &cuts).unwrap();
            assert!((span - own_s).abs() < 2.0, "{span}");
            let mut turned = beats.clone();
            for b in &mut turned {
                let late = (b.index % 2 == 0) == (b.time < own_s);
                b.time += if late { 0.0004 } else { 0.0 };
            }
            assert!(!sign_turns(&turned, 28800, &cuts));
            // Alone, such stretches are all there is to read.
            let second = [own_s + 20.0];
            let alone = rate(&beats[own..], &second);
            assert!(alone < -150.0, "{own_s} s: {alone}");
        }
    }

    /// The time a run's rate changes its rule at is counted on the stretches
    /// it is read from: 40 s of a second watch take no take past it.
    #[test]
    fn a_stretch_left_out_is_no_part_of_the_time_heard() {
        let own_s = GAINED_FROM_S - 20.0;
        let mut beats = take(0.0, &[(0.0, own_s + 40.0)]);
        beats.retain(|b| b.time < own_s || b.index % 3 == 0);
        // Its rate changes, so the two rules read it differently.
        for b in &mut beats {
            b.time += 0.05 * (b.time / own_s).powi(3);
        }
        let own = &beats[..beats.partition_point(|b| b.time < own_s)];
        let line = fit(own, 28800).unwrap().rate_s_per_day;
        let gained = rate_over_run(own, 28800, &[], slice_s(own_s)).unwrap();
        assert!((line - gained).abs() > 0.1, "{line} {gained}");
        let got = fit_run(&beats, 28800, &[own_s]).unwrap().rate_s_per_day;
        assert!((got - line).abs() < 1e-9, "{got}, not {line}");
    }

    #[test]
    fn a_short_whole_piece_counts_by_its_beats() {
        // A 12 s piece, its time shortened by 2 s/d so it reads faster than
        // the 400 s piece, is kept and counts by its beats.
        let beats = take(5.5, &[(0.0, 400.0), (420.0, 432.0)]);
        let mut b2 = beats.clone();
        for b in b2.iter_mut().filter(|b| b.time >= 420.0) {
            b.time -= (b.time - 420.0) * 2.0 / 86400.0;
        }
        let f = fit_pieces(&b2, 28800, &[410.0]).unwrap();
        let k = b2.partition_point(|b| b.time < 410.0);
        let (a, c) = (fit(&b2[..k], 28800).unwrap(), fit(&b2[k..], 28800).unwrap());
        let n = (a.beats_used + c.beats_used) as f64;
        let mean =
            (a.rate_s_per_day * a.beats_used as f64 + c.rate_s_per_day * c.beats_used as f64) / n;
        assert!(
            (f.rate_s_per_day - mean).abs() < 1e-9,
            "{} {}",
            f.rate_s_per_day,
            mean
        );
        assert!(
            (f.rate_s_per_day - a.rate_s_per_day).abs() > 0.04,
            "{} {}",
            f.rate_s_per_day,
            a.rate_s_per_day
        );
        assert_eq!(
            fit_pieces(&b2[..10], 28800, &[410.0]).map(|f| f.beats_used),
            None
        );
    }

    /// The beat rate heard is `3600 / P` with `P` the period the rate is
    /// read from, so a balance at 17,570 read against 18,000 hears 17570
    /// and is 430 bph slow, and its ± is the rate's scaled by bph / 86,400
    /// (Norm on #2223, points 1, 3 and 4).
    #[test]
    fn the_beat_rate_heard_is_the_rates_own_period() {
        let p = 3600.0 / 17_570.0;
        let rate = (3600.0 / 18_000.0 / p - 1.0) * 86_400.0;
        let m = MeasuredRate::of(18_000, Some(rate), Some(4.8)).unwrap();
        assert!((m.bph - 17_570.0).abs() < 1e-6, "{}", m.bph);
        assert!((vph_of_period(p) - m.bph).abs() < 1e-6);
        assert_eq!(m.whole(), 17_570.0);
        assert_eq!(m.offset_from(18_000), -430.0);
        let se = m.se.unwrap();
        assert!((se - 18_000.0 * 4.8 / 86_400.0).abs() < 1e-12, "{se}");
        // On its standard rate, a watch 0 s/d reads that rate exactly.
        let on = MeasuredRate::of(28_800, Some(0.0), None).unwrap();
        assert_eq!(
            (on.bph, on.se, on.offset_from(28_800)),
            (28_800.0, None, 0.0)
        );
        // +100 s/d at 28,800 is 33.3 bph fast, 33 at its place; +1 s/d
        // is 0.33 bph, 0 at its place, where the s/d figure reads it.
        let fast = MeasuredRate::of(28_800, Some(100.0), None).unwrap();
        assert!((fast.bph - 28_800.0 * (1.0 + 100.0 / 86_400.0)).abs() < 1e-9);
        assert_eq!(fast.offset_from(28_800), 33.0);
        let near = MeasuredRate::of(28_800, Some(1.0), None).unwrap();
        assert_eq!(near.offset_from(28_800), 0.0);
    }

    /// No rate, no beat rate heard; no ± on the rate (none, zero or not
    /// finite), none on the beat rate heard.
    #[test]
    fn no_rate_hears_no_beat_rate_and_no_pm_gives_none() {
        assert_eq!(MeasuredRate::of(28_800, None, Some(1.0)), None);
        assert_eq!(MeasuredRate::of(28_800, Some(f64::NAN), Some(1.0)), None);
        for se in [None, Some(0.0), Some(f64::INFINITY)] {
            assert_eq!(MeasuredRate::of(28_800, Some(5.0), se).unwrap().se, None);
        }
    }

    /// The whole bph the offset is taken from is the one the text writes,
    /// ties to even as `fixed_text` rounds them.
    #[test]
    fn the_whole_beat_rate_is_the_one_its_text_writes() {
        for bph in [17_569.5, 17_570.5, 17_570.49, 21_600.51, 18_000.0] {
            let m = MeasuredRate { bph, se: None };
            assert_eq!(
                crate::figure_text::fixed_text(bph, 0),
                format!("{}", m.whole()),
                "{bph}"
            );
        }
    }

    /// Its JSON keys are Max's (#2224): `bph_measured`, unrounded, and
    /// `bph_measured_se`, null with no ±; written into a document whole.
    #[test]
    fn the_beat_rate_heard_writes_its_two_keys() {
        let m = MeasuredRate {
            bph: 17_570.25,
            se: None,
        };
        let mut doc = serde_json::json!({ "bph": 18_000 });
        m.write_into(&mut doc);
        assert_eq!(
            doc,
            serde_json::json!({ "bph": 18_000, "bph_measured": 17_570.25, "bph_measured_se": null })
        );
    }

    /// `n` beats at `bph`, numbered from 0 with every `step`-th slot
    /// filled, a few tens of microseconds off the beat.
    fn every(step: i64, n: i64, bph: u32) -> Vec<Beat> {
        let beat = 3600.0 / bph as f64;
        (0..n)
            .map(|i| Beat {
                index: i * step,
                time: (i * step) as f64 * beat + ((i * 7919) % 13) as f64 * 1e-5,
                quality: 1.0,
            })
            .collect()
    }

    /// [`every`] other slot of 43,200's filled by a watch's beats, and a
    /// peak of noise in every third slot between them, up to 4 ms off
    /// the beat either way (the beats up to 0.6 ms), as a 21,600 bph
    /// watch at 12 dB is heard at 43,200 (#2846: a scatter of about
    /// 0.3 ms on the watch's side, 1 to 4.7 ms on the other), the watch's
    /// side being `side`.
    fn twice_the_rate(side: i64) -> Vec<Beat> {
        let beat = 3600.0 / 43_200.0;
        let mut out: Vec<Beat> = (0..120)
            .filter(|i| i % 2 == side || i % 6 == (1 - side) + 2)
            .map(|i| {
                let noise = if i % 2 == side {
                    0.0
                } else {
                    (((i * 7919) % 17) as f64 - 8.0) * 0.5e-3
                };
                Beat {
                    index: i,
                    time: i as f64 * beat + (((i * 31) % 13) as f64 - 6.0) * 1e-4 + noise,
                    quality: 1.0,
                }
            })
            .collect();
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        out
    }

    /// A 21,600 bph watch's beats numbered at 43,200 fill one side's
    /// slots only, with noise between, so they are a watch at half the
    /// rate (#2846); a watch at 43,200, both sides filled, is not, nor
    /// are beats at a rate whose half is no standard rate (25,200).
    #[test]
    fn beats_on_one_side_only_are_a_watch_at_half_the_rate() {
        assert_eq!(one_side_filled(&twice_the_rate(0), 43_200, 10.0), Some(0));
        assert_eq!(one_side_filled(&twice_the_rate(1), 43_200, 10.0), Some(1));
        assert_eq!(one_side_filled(&every(1, 120, 43_200), 43_200, 10.0), None);
        let mut slow = twice_the_rate(0);
        let beat = 3600.0 / 25_200.0 / (3600.0 / 43_200.0);
        for b in &mut slow {
            b.time *= beat;
        }
        assert_eq!(one_side_filled(&slow, 25_200, 10.0 * beat), None);
    }

    /// A watch at 43,200 whose quieter side's beats are found in only a
    /// third of its slots, but on the fit, is not one side (#2846): one
    /// side's sound weaker, or turned down by an automatic gain, is not
    /// noise.
    #[test]
    fn a_quieter_side_on_the_fit_is_not_noise() {
        let beat = 3600.0 / 43_200.0;
        let quieter: Vec<Beat> = (0..120)
            .filter(|i| i % 2 == 0 || i % 6 == 1)
            .map(|i| Beat {
                index: i,
                time: i as f64 * beat + (((i * 31) % 13) as f64 - 6.0) * 1e-4,
                quality: 1.0,
            })
            .collect();
        assert_eq!(one_side_filled(&quieter, 43_200, 10.0), None);
    }

    /// One side filled, and only 4 peaks between, scattered 1 to 1.4 ms
    /// off the beat as noise is (#2846): too few to judge as noise, so
    /// not one side, as the doc says.
    #[test]
    fn too_few_peaks_between_are_not_judged_noise() {
        let beat = 3600.0 / 43_200.0;
        let mut beats = every(2, 60, 43_200);
        for b in &mut beats {
            b.time = b.index as f64 * beat + (((b.index * 31) % 13) as f64 - 6.0) * 1e-4;
        }
        for (i, off) in [(21, 1.0e-3), (51, -1.0e-3), (81, 1.4e-3), (101, -1.4e-3)] {
            beats.push(Beat {
                index: i,
                time: i as f64 * beat + off,
                quality: 1.0,
            });
        }
        beats.sort_by(|a, b| a.time.total_cmp(&b.time));
        assert_eq!(one_side_filled(&beats, 43_200, 10.0), None);
    }

    /// Each side is judged alone, on its own median (#3538): a watch at
    /// 43,200 whose Tocks come 2 ms late has its beats at both sides; a
    /// 21,600 one has noise at one of them, and a side with beats in under
    /// half its slots, or too few for a fit, is not told from noise.
    #[test]
    fn a_watch_has_its_beats_at_both_sides() {
        let late: Vec<Beat> = every(1, 120, 43_200)
            .into_iter()
            .map(|b| Beat {
                time: b.time + 2e-3 * (b.index % 2) as f64,
                ..b
            })
            .collect();
        assert!(both_sides_beat(&late, 43_200, 10.0));
        assert!(!both_sides_beat(&twice_the_rate(0), 43_200, 10.0));
        assert!(!both_sides_beat(&twice_the_rate(1), 43_200, 10.0));
        // Beats in `part` of 60 of one side's slots, on time.
        let quieter = |part: i64| -> Vec<Beat> {
            let keep = |b: &Beat| b.index % 2 == 0 || b.index < 2 * part;
            late.iter().copied().filter(keep).collect()
        };
        assert!(both_sides_beat(&quieter(30), 43_200, 10.0));
        assert!(!both_sides_beat(&quieter(29), 43_200, 10.0));
        assert!(!both_sides_beat(&quieter(5), 43_200, 1.0));
        // One side's beats too weak to be good ones but for a few, though on
        // time and alike: a side is held to its own strength (#4051).
        let mut weak = late.clone();
        for b in weak.iter_mut().filter(|b| b.index % 2 == 1) {
            b.quality = if b.index % 20 == 1 { 0.42 } else { 0.35 };
        }
        assert!(both_sides_beat(&weak, 43_200, 10.0));
    }

    /// Noise that fills every slot between a 21,600 watch's beats is still
    /// no side of a watch at 43,200: it scatters (#3538).
    #[test]
    fn noise_in_every_slot_between_is_no_side() {
        let noisy: Vec<Beat> = every(1, 120, 43_200)
            .into_iter()
            .map(|b| Beat {
                time: b.time + (b.index % 2) as f64 * ((b.index * 7919 % 17) as f64 - 8.0) * 0.5e-3,
                ..b
            })
            .collect();
        assert!(!both_sides_beat(&noisy, 43_200, 10.0));
    }

    /// A whole window's beats, one more than its span's slots as the ends
    /// count, fill both sides alike (#2846): a share of over 1 on the
    /// fuller side once read a 36,000 bph watch at 18,000.
    #[test]
    fn a_whole_window_is_not_one_side() {
        assert_eq!(one_side_filled(&every(1, 101, 36_000), 36_000, 10.0), None);
    }
}
