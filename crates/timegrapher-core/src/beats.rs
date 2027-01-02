//! Finding every beat.
//!
//! Two passes. A first pass tracks the loudest point of each beat on the
//! envelope, keeping each side on one sound, and builds a median beat
//! template from it with each side's beats moved onto their drop. The
//! second pass correlates the whole envelope with that template and tracks
//! the correlation peaks, which is far more robust than picking maxima: a
//! beat whose unlock happens to be louder than its drop still lines up with
//! the template as a whole. The second pass is run again with a template
//! rebuilt from its own beats.

use crate::dsp::{argmax, correlate, median_f32, moving_average, parabolic};
use crate::templates::{SIDE_ALONE_DIP, SIDE_DROP_SHARE, SIDE_REACH_S};
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use serde::Serialize;
use std::sync::{Arc, LazyLock, Mutex};

#[path = "beats/averaged.rs"]
mod averaged;
#[path = "beats/slide.rs"]
mod slide;
pub(crate) use slide::Carried;
use slide::{Slide, SLID_QUALITY};
#[path = "beats/sides.rs"]
mod sides;
pub use sides::{
    side_by_timing, side_margin, timing_split, SideCall, SideCheck, SideSounds, MIN_SIDE_BEATS,
    SIDE_BEATS, SIDE_MARGIN_MIN, SIDE_QUALITY, SIDE_SPLIT_MIN_MS, SIDE_STEADY_MS,
};

/// A peak the tracker found: seconds, its match, and where the watch's
/// line had it due, seconds, when it is slid ([`Slide`]).
type Found = (f64, f32, Option<f64>, Option<f64>);
/// A watch's line in samples ([`Slide::line_out`]): a beat of each side,
/// the period, and its scatter.
type Line = ([f64; 2], f64, f64);

/// Standard beat rates in vibrations (beats) per hour.
pub const STANDARD_BPH: [u32; 11] = [
    12000, 14400, 17280, 18000, 19800, 21600, 25200, 28800, 36000, 43200, 72000,
];

/// Auto's reach, s/d, judged once per lock ([`crate::timing::OffStandard`], #2223).
pub const STANDARD_REACH_S_PER_DAY: f64 = 1000.0;
/// The sound Auto guesses from and each lock's reach is judged on, s.
pub const GUESS_SPAN_S: f64 = 10.0;
/// The shortest run of exact zeros in an envelope that [`guess_bph`]
/// leaves out of the sound it guesses over, s. Zeros carry no beat at any
/// length, so the cut is short: 20 ms catches a dropout of 0.05 s in the
/// sound (about 37 ms of zeros in the envelope, whose filters ring into
/// it), and dropouts of 0.2 to 1 s still guessed 72,000 for a 28,800
/// watch with a cut of 1 s (Norm 147 on #2926). It is not
/// [`crate::live::silence_run`], which marks a break between watches.
pub(crate) const GUESS_SILENCE_S: f64 = 0.02;
/// The span [`guess_bph`] takes the sound's level over, s, to take it
/// off before it looks for beats: one beat of the slowest standard rate.
/// A mean over it passes nothing at that beat's frequency (3⅓ Hz) and its
/// whole multiples, and above 3⅓ Hz at most about a fifth of a tone (the
/// first side lobe of sin x / x), so every standard rate's beat, at 3⅓ Hz
/// or above, keeps at least about seven eighths of its fundamental (28,800
/// loses the most, about an eighth; 12,000, 36,000 and 72,000 lose none;
/// where the side lobe is negative the beat is kept larger). The level of a
/// watch set down on the stand rises over its first 0.5 to 2 s; taken
/// off as one mean over the 10 s, that rise outweighed the beats at
/// short lags, and a 28,800 watch at 16 dB guessed 72,000 (#2937).
pub(crate) const GUESS_LEVEL_S: f64 = 3600.0 / STANDARD_BPH[0] as f64;
/// Fractional rate slack for beat and full-oscillation rate inference.
/// Beat error moves alternating intervals, but not their sum.
const GUESS_RATE_SLACK: f64 = 0.004;
/// Search alternating intervals up to 10 ms either side of one beat,
/// covering large beat errors without widening the full-oscillation search.
const GUESS_BEAT_ERROR_S: f64 = 0.010;
/// Retain the established half-best evidence threshold for rate candidates.
const GUESS_SCORE_SHARE: f64 = 0.5;

/// Evidence for both alternating intervals and their full oscillation.
/// Count the central-lag background once and the weaker split peak's
/// excess twice, capped by the full oscillation. Doubling the background
/// too would promote a half-beat lag on a slowly rising sound. One
/// displaced peak alone must not promote a neighbouring standard rate.
fn alternating_score(ac: &[f64], period: f64, fs: f64) -> f64 {
    let centre = (2.0 * period).round() as usize;
    let slack = (2.0 * period * GUESS_RATE_SLACK).ceil() as usize + 1;
    let Some((lag, &full)) = (centre.saturating_sub(slack)..=centre + slack)
        .filter_map(|i| ac.get(i).map(|v| (i, v)))
        .max_by(|a, b| a.1.total_cmp(b.1))
    else {
        return 0.0;
    };
    let centre = lag / 2;
    let pair = (0..=((GUESS_BEAT_ERROR_S * fs) as usize).min(centre))
        .filter_map(|d| Some(ac.get(centre - d)?.min(*ac.get(centre + d)?)))
        .fold(f64::NEG_INFINITY, f64::max);
    (2.0 * pair - ac[centre]).min(full)
}

/// How many beats on from a beat `dt_s` seconds after it, `beat_s` a beat:
/// the nearest whole count, at least one. Peaks are numbered on by it.
/// The count is provisional: across a hole, [`jumps_among_good`] and
/// [`crate::breaks::renumber`] number the beats again from their timing,
/// and that decides (#2229).
pub fn beats_on(dt_s: f64, beat_s: f64) -> i64 {
    (dt_s / beat_s).round().max(1.0) as i64
}

/// Guess the beat rate from the envelope's autocorrelation.
///
/// Score each standard rate against its full oscillation and both
/// alternating intervals. Split intervals carry half the beats each, so
/// their weaker excess above the central lag is doubled and capped by
/// the full oscillation, with the central background counted once.
/// Pick the fastest supported rate only when the other supported rates
/// are its subharmonics; otherwise keep the established single-lag choice.
/// A candidate needs positive evidence and at least half the best score.
///
/// The sound's level is taken off over [`GUESS_LEVEL_S`], not as one
/// mean, so a watch fading in as it is set down guesses its own rate
/// (#2937).
///
/// That is one oscillation's evidence, and noise often outscores a quiet
/// watch in it. So the evidence averaged over many is asked first
/// ([`averaged::guess`]), and this only where that tells no rate.
///
/// The 10 s looked at start where sound does ([`sound_onset`]), and hold
/// no digital silence ([`guess_stretch`]): silence before a watch is
/// placed holds no beat, and a rate with no beat energy behind it (a
/// score of 0 or below) is never picked (#476). With none scoring above
/// 0, as in digital silence, the guess is 28,800 bph.
///
/// The guess is then asked at twice it ([`beats_at_both_sides`]): a watch
/// whose one side is much quieter sounds most like half its rate (#3538).
pub fn guess_bph(env: &[f32], fs: f64) -> u32 {
    let env = guess_stretch(env, fs);
    let bph = sounds_like(env, fs);
    if beats_at_both_sides(env, fs, 2 * bph) {
        2 * bph
    } else {
        bph
    }
}

/// Whether `env`, read at `bph`, a standard rate, holds a watch's beats at
/// Tick and at Tock, each judged alone ([`crate::timing::both_sides_beat`]).
/// Read at twice its rate, a watch leaves only noise at one of them.
fn beats_at_both_sides(env: &[f32], fs: f64, bph: u32) -> bool {
    if !STANDARD_BPH.contains(&bph) {
        return false;
    }
    let read = crate::templates::detect_for_first_seconds(env, fs, bph, Default::default());
    crate::timing::both_sides_beat(&read.beats, bph, env.len() as f64 / fs)
}

/// The standard rate the autocorrelation of `env` tells ([`guess_bph`]).
fn sounds_like(env: &[f32], fs: f64) -> u32 {
    let n = env.len();
    if n == 0 {
        return 28800;
    }
    // Smooth over 2 ms so beat error and jitter don't split the peaks.
    let smooth = crate::dsp::moving_average(&env[..n], (0.002 * fs) as usize);
    let level = crate::dsp::moving_average(&smooth, (GUESS_LEVEL_S * fs) as usize);
    let l = (2 * n).next_power_of_two();
    let (fwd, inv) = guess_plans(l);
    let mut buf = vec![0.0f64; l];
    for ((b, &v), &m) in buf.iter_mut().zip(&smooth).zip(&level) {
        *b = v as f64 - m as f64;
    }
    let mut spec = fwd.make_output_vec();
    fwd.process(&mut buf, &mut spec).expect("fft");
    for c in spec.iter_mut() {
        *c = realfft::num_complex::Complex::new(c.norm_sqr(), 0.0);
    }
    inv.process(&mut spec, &mut buf).expect("ifft");
    if let Some(bph) = averaged::guess(&buf, n, fs) {
        return bph;
    }
    let ac = |lag: f64| -> f64 {
        // Allow a little slack around the nominal lag for a fast or slow
        // watch, and for beat error, which moves the tick-to-toc lag by
        // the beat error either way (Witschi's example fault is 3 ms).
        let c = lag.round() as usize;
        let w = (lag * GUESS_RATE_SLACK + 0.004 * fs).ceil() as usize + 1;
        (c.saturating_sub(w)..=c + w)
            .filter_map(|i| buf.get(i).copied())
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let scores: Vec<(u32, f64)> = STANDARD_BPH
        .iter()
        .filter(|&&b| 3600.0 / b as f64 * fs * 1.1 < n as f64 / 2.0)
        .map(|&b| (b, ac(3600.0 / b as f64 * fs)))
        .collect();
    let best = scores.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    let previous = scores
        .iter()
        .filter(|s| s.1 > 0.0 && s.1 >= GUESS_SCORE_SHARE * best)
        .map(|s| s.0)
        .max()
        .unwrap_or(28800);
    let paired: Vec<(u32, f64)> = scores
        .iter()
        .map(|&(b, _)| (b, alternating_score(&buf, 3600.0 / b as f64 * fs, fs)))
        .collect();
    let best = paired.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    let supported: Vec<u32> = paired
        .iter()
        .filter(|s| s.1 > 0.0 && s.1 >= GUESS_SCORE_SHARE * best)
        .map(|s| s.0)
        .collect();
    match supported.iter().max().copied() {
        Some(b) if supported.iter().all(|s| b % s == 0) => b,
        _ => previous,
    }
}

/// The sound [`guess_bph`] looks at in `env`: up to [`GUESS_SPAN_S`] from
/// where sound starts ([`sound_onset`]) with no digital silence in it, a
/// run of exact zeros [`GUESS_SILENCE_S`] long or longer. Where
/// one falls in the span, the stretch is taken again from its end, and
/// the longest found is kept; the first that fills the span ends the
/// search. A 28,800 watch with 2 s of zeros 3 s in guessed 72,000 over
/// the 10 s with them in, and a file's read kept that rate for its whole
/// first chunk, 47 s (#2830), as live's guess did before #2816.
fn guess_stretch(env: &[f32], fs: f64) -> &[f32] {
    let span = (fs * GUESS_SPAN_S) as usize;
    let from = sound_onset(env, fs).unwrap_or(0);
    let x = &env[from..];
    let run = guess_silence_run(&x[..span.min(x.len())], fs);
    let mut silent = crate::dsp::zero_runs(x, run).peekable();
    let (mut a, mut best) = (0, 0..0);
    while a < x.len() {
        let z = silent.peek().map_or(x.len(), |r| r.start).min(a + span);
        if z - a == span {
            return &x[a..z];
        }
        if z - a > best.len() {
            best = a..z;
        }
        match silent.next() {
            Some(r) => a = r.end,
            None => break,
        }
    }
    &x[best]
}

/// The shortest run of exact zeros [`guess_stretch`] leaves out of `x`,
/// the first span of sound, samples: [`GUESS_SILENCE_S`], or a second
/// ([`crate::live::silence_run`]) where exact zero is the sound's own
/// floor, half or more of it outside its silences of a second or more.
/// Such sound (a noiseless envelope, a gated input) holds zeros between
/// its beats, and a short cut would take each beat apart.
fn guess_silence_run(x: &[f32], fs: f64) -> usize {
    let long = crate::live::silence_run(fs);
    let silent: usize = crate::dsp::zero_runs(x, long).map(|r| r.len()).sum();
    let zeros = x.iter().filter(|&&v| v == 0.0).count() - silent;
    if 2 * zeros >= x.len() - silent {
        long
    } else {
        ((GUESS_SILENCE_S * fs) as usize).max(1)
    }
}

/// The forward and inverse plans of an `l`-point real FFT, made once per
/// length for the whole process: making a plan the size [`guess_bph`]
/// takes costs more than running it, and a plan is the same whichever
/// call made it.
fn guess_plans(l: usize) -> (Arc<dyn RealToComplex<f64>>, Arc<dyn ComplexToReal<f64>>) {
    static PLANNER: LazyLock<Mutex<RealFftPlanner<f64>>> =
        LazyLock::new(|| Mutex::new(RealFftPlanner::new()));
    let mut planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner());
    (planner.plan_fft_forward(l), planner.plan_fft_inverse(l))
}

/// Length of the stretches [`sound_onset`] judges, seconds: longer than
/// the slowest standard rate's beat, so a stretch of a watch holds a beat.
pub(crate) const ONSET_BLOCK_S: f64 = 1.0;

/// How far before the first loud point [`sound_onset`] starts the read,
/// seconds, never before the start of the stretch that point is in. A
/// watch whose sound starts in that much of its stretch reads as it did
/// when the read started at the stretch (Ike 72 on #2881: from 0.05 s, one
/// corpus take's amplitude moved 13 degrees). A quieter lead this long is
/// under one and a half beats at 36,000 bph, so the tracker's first search
/// still holds the watch's first beat.
pub(crate) const ONSET_LEAD_S: f64 = 0.1;

/// Where sound starts in `env`, samples: [`ONSET_LEAD_S`] before the first
/// point that reaches a quarter of the loud level (the 90th percentile of
/// the loudest points of [`ONSET_BLOCK_S`] stretches, by core's one rule,
/// [`crate::dsp::quantile_f32`]), but not before the stretch that point is
/// in, nor before digital silence that opens that stretch ends (#2836).
/// So a noise under that level before a watch is placed is passed over to
/// near the watch's first beat, not only to the start of the stretch it
/// ends in (#2881). A noise that reaches that level starts it.
/// `None` when the envelope is all zero.
pub fn sound_onset(env: &[f32], fs: f64) -> Option<usize> {
    let w = ((ONSET_BLOCK_S * fs) as usize).max(1);
    let tops: Vec<f32> = env
        .chunks(w)
        .map(|c| c.iter().copied().fold(0.0, f32::max))
        .collect();
    let mut sorted = tops.clone();
    sorted.sort_by(f32::total_cmp);
    if sorted.is_empty() {
        return None;
    }
    let loud = crate::dsp::quantile_f32(&sorted, 0.9);
    if loud <= 0.0 {
        return None;
    }
    let first = env.iter().position(|&v| v >= 0.25 * loud)?;
    let block = first / w * w;
    let zeros = env[block..first].iter().take_while(|&&v| v == 0.0).count();
    let lead = (ONSET_LEAD_S * fs) as usize;
    Some(first.saturating_sub(lead).max(block + zeros))
}

/// One detected beat.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Beat {
    /// Beat number from the start, counting any skipped beats.
    pub index: i64,
    /// Time of the beat's reference point (the drop), seconds.
    pub time: f64,
    /// Correlation with the beat template at that point, relative to the
    /// usual beat of the sound about it ([`typical_peak`],
    /// [`grade_quiet_stretches`]); ~1 for a typical beat, near 0 when lost.
    pub quality: f32,
}

impl Beat {
    /// Whether this beat is good enough to time from: quality better than
    /// [`JUMP_QUALITY`]. The one rule for the timing fit, the jump search,
    /// the scatter and the beat-sound snippets alike.
    pub fn is_good(&self) -> bool {
        self.quality > JUMP_QUALITY
    }

    /// Whether the track took this beat as it took a good one: good, or
    /// good but slid off the watch's line ([`slide::SLID_QUALITY`]). What
    /// says noise or watch (the timing scatter its lead and no-watch
    /// verdicts read) reads every beat the track took; the rate fit and
    /// the jump search read only good ones (Norm on #2862).
    pub fn is_tracked(&self) -> bool {
        self.is_good() || self.quality == SLID_QUALITY
    }
}

/// Track one peak per beat in `x`, starting near the strongest peak of the
/// first beat-and-a-half. A simple phase-locked loop follows rate changes.
///
/// With a `gate` (seconds), each beat after the first two is the highest
/// peak within that distance of where the same side's last beat predicts
/// it, so each side stays on one sound even when another sound of the beat
/// is about as loud. The whole search span is used instead when it holds a
/// peak more than twice as high, so a lost track finds the beats again.
///
/// Without a gate, once the track is running, a beat whose best match in
/// the span is too far from where it is due (a knock) is looked for within
/// [`BEAT_WINDOW_S`] of where it is due instead, and taken from there if it
/// matches at least [`BEAT_WINDOW_FLOOR`] of that side's typical beat, so
/// the knock does not cost the beat.
///
/// `level` is the typical beat's match carried from the sound before `x`
/// (as this returns it). With it, a peak far weaker than that does not
/// steer the track, and is dropped where it lies in a run missed, so a
/// stretch that opens on silence, or falls silent, does not take the noise
/// for the beat. Without it, as for a take's first stretch and live
/// listening's short windows, every peak may be a beat.
pub(crate) fn track_peaks(
    x: &[f32],
    fs: f64,
    beat: f64,
    gate: Option<f64>,
    level: Option<f32>,
) -> (Vec<(f64, f32)>, Option<f32>) {
    let (peaks, level, _) = track_slides(x, fs, beat, gate, level, None);
    (peaks.into_iter().map(|(t, v, ..)| (t, v)).collect(), level)
}

/// [`track_peaks`], with where the watch's line had each slid peak due
/// and where it has each peak due, seconds ([`Slide`]); `None` for a
/// peak on the line, or before the line was founded; `carried`, the
/// line an earlier read left ([`Slide::carrying`]).
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn track_slides(
    x: &[f32],
    fs: f64,
    beat: f64,
    gate: Option<f64>,
    level: Option<f32>,
    carried: Option<Line>,
) -> (Vec<Found>, Option<f32>, Option<Line>) {
    let n = x.len();
    let start_span = (beat * fs * 1.5) as usize;
    let Some((mut first, v)) = argmax(x, 0, start_span) else {
        return (Vec::new(), level, None);
    };
    // With one side silent that span can hold noise alone, and a track
    // started on it follows the noise for seconds (#4228): where the beat
    // after it stands twice as high, and so does the same side's next one,
    // as no knock would, the track starts where that beat has the first.
    let per = beat * fs;
    let high = |a: f64, b: f64| argmax(x, a as usize, b as usize).filter(|&(_, w)| w > 2.0 * v);
    if let Some((at, _)) = high(1.5 * per, 2.5 * per) {
        let again = at as f64 + 2.0 * per;
        if high(again - 0.05 * per, again + 0.05 * per).is_some() {
            first = (at as f64 % per) as usize;
        }
    }
    // Found peaks with the number of the beat each one is, and whether
    // later beats may be predicted from it (not from one found by the beat
    // window, which may be a knock's tail where the track was already off).
    // And whether it is weak (below), kept only between beats that are not
    // a run missed apart.
    let mut out: Vec<(f64, f32, i64, bool, bool)> = Vec::new();
    let mut per = beat * fs;
    let mut pred = first as f64;
    let mut k = 0i64;
    let mut misses = 0;
    // Faint peaks in a row each where its beat was due, and, once lost,
    // the last faint peak and how many in a row came a beat apart.
    let mut quiet_run = 0;
    let mut steady: Option<(f64, usize)> = None;
    // A slow average of each side's match, for the beat window's floor.
    let mut typical = [level.unwrap_or(0.0); 2];
    // A slow average of the match halfway between beats, where a watch
    // is silent: the noise. It is measured half a beat after each beat, and
    // once the track is lost half a beat before each span's highest peak,
    // so a loud noise over, the watch is told from the noise now, not from
    // that one (#4787): after a peak of the noise, the watch's first beat
    // back may be. A noise that much louder while lost ([`NEW_NOISE`]) is a
    // new one, taken at once: learnt slowly, a noise that starts in the
    // quiet after the watch stops passed for beats.
    let mut noise: Option<f32> = None;
    // Where the track was carried off the watch ([`Slide`]).
    let mut slide = Slide::carrying(carried);
    let half = 0.3 * beat * fs;
    while pred + half < n as f64 {
        // With a level to judge by, a track lost (a long run missed) looks
        // over a whole beat, so a watch heard again out of step with it is
        // found wherever it is.
        let lost = level.is_some() && misses >= MAX_MISSES;
        let reach = if lost { 0.5 * per } else { half };
        let a = (pred - reach).max(0.0) as usize;
        let b = (pred + reach) as usize;
        let Some((mut i, mut v)) = argmax(x, a, b) else {
            break;
        };
        let mut rescued = false;
        if let Some(g) = gate.filter(|_| out.len() >= 2) {
            let g = g * fs;
            let near = argmax(x, (pred - g).max(0.0) as usize, (pred + g) as usize + 1);
            if let Some((j, w)) = near.filter(|&(_, w)| 2.0 * w >= v) {
                (i, v) = (j, w);
            }
        } else if out.len() >= 4
            && typical[side(k)] > 0.0
            && (i as f64 - pred).abs() >= MAX_OFFSET * per
        {
            // The best match is too far from where the beat is due to be
            // the beat, which would cost a beat. But the beat is where it
            // is due to within a fraction of a millisecond, so a good match
            // there is the beat, hidden by a knock elsewhere in the span.
            // Only then: a window that always took a fair match near the
            // prediction would hold the track on another sound of the beat
            // once a knock had put it there. The best point must be a peak,
            // not the window's edge on the flank of something outside it.
            let g = BEAT_WINDOW_S * fs;
            let (lo, hi) = ((pred - g).max(1.0) as usize, (pred + g) as usize);
            let near = argmax(x, lo, hi + 1).filter(|&(j, w)| {
                j > lo && j < hi && j + 1 < n && w >= BEAT_WINDOW_FLOOR * typical[side(k)]
            });
            if let Some((j, w)) = near {
                (i, v) = (j, w);
                rescued = true;
            }
        }
        let t = parabolic(x, i);
        // Once the correlation track is running, a peak far from where the
        // beat is due is a knock or other noise, not the beat: count the
        // beat as missed rather than let it pull the track off by a beat.
        // After MAX_MISSES in a row the track takes the strongest beat it
        // finds, to recover, if it is a peak: in digital silence the best
        // point is the span's edge, and taking those would count more beats
        // than the silence holds (#782). Pass 1 (with a gate) only feeds a
        // median template, so it takes every peak.
        // A match below a thousandth of the side's typical beat
        // ([`NOTHING`]) is the correlation's rounding error near a beat in
        // digital silence. It is kept like a faint peak but never steers:
        // a track with no level that timed itself from it as the watch fell
        // silent, or took itself up on it before the watch was heard again,
        // stayed off the beats after the silence (#786).
        // With a level to judge by, a peak far weaker than the side's
        // typical beat may be a faint beat or, in a silence, the noise: it
        // is kept, but neither steers the track nor ends a run missed (#609).
        // The watch heard more quietly (turned, the mic touched, a gain
        // control) is told from noise by its timing: a run of weak peaks
        // each where its beat is due, or, once the track is lost, each a
        // beat after the last, is the watch, and steers the track again.
        // A peak lost in the noise is faint whatever the typical
        // beat, so a track that has followed the watch down to the noise
        // does not then steer by the noise. And only a peak counts towards
        // a run: in digital silence the best "match" is the span's first
        // sample, a beat after the last one.
        let clear = noise.is_none_or(|m| v >= CLEAR * m);
        let faint = level.is_some() && (v < TRACK_FLOOR * typical[side(k)] || !clear);
        let peaked = i > 0 && i + 1 < n && x[i - 1] < v && x[i + 1] < v;
        let due_by = |at: f64| clear && peaked && (t - at).abs() < BEAT_WINDOW_S * fs;
        quiet_run = if faint && !lost && due_by(pred) {
            quiet_run + 1
        } else {
            0
        };
        steady = match steady {
            Some((at, run)) if faint && lost && due_by(at + per) => Some((t, run + 1)),
            _ if faint && lost => Some((t, 1)),
            _ => None,
        };
        let regular = quiet_run >= QUIET_RUN || steady.is_some_and(|(_, run)| run >= QUIET_RUN);
        // A match of nothing never steers the correlation track, with a
        // level or without (#786).
        let nothing = gate.is_none() && v < NOTHING * typical[side(k)];
        let weak = faint && !regular || nothing;
        let take = gate.is_some()
            || out.len() < 4
            || (t - pred).abs() < MAX_OFFSET * per
            || misses >= MAX_MISSES && !weak && peaked;
        if take {
            let steers = gate.is_none() && !weak;
            slide.found((t, k), per, BEAT_WINDOW_S * fs, steers, rescued);
        }
        if take && !weak {
            let anchors = out.iter().rev().filter(|o| o.3).take(3);
            // Nothing heard times nothing: in digital silence the gate's
            // pick is its edge, a little early every beat, and timing from
            // those shrank the period beat by beat until the track stood
            // still (#782).
            let heard = v > 0.0;
            let same_side = anchors.clone().find(|o| o.2 == k - 2 && !rescued && heard);
            if let Some(&(t2, ..)) = same_side {
                // Update on the tick-to-tick interval so beat error doesn't pull the loop.
                let meas = (t - t2) / 2.0;
                if (meas - per).abs() < 0.05 * per {
                    // Kept no shorter than PER_MIN of the beat whatever it is
                    // fed, so each beat is looked for later than the last.
                    per = (0.9 * per + 0.1 * meas).max(PER_MIN * beat * fs);
                }
            }
            out.push((t, v, k, !rescued, false));
            misses = 0;
            let ty = &mut typical[side(k)];
            *ty = if *ty > 0.0 { 0.95 * *ty + 0.05 * v } else { v };
        } else {
            if take {
                out.push((t, v, k, false, true));
            }
            misses += 1;
        }
        let held = take && !weak;
        let (w, mid) = (0.01 * fs, t + if held { 0.5 } else { -0.5 } * per);
        if (held || lost) && mid >= w && mid + w < n as f64 {
            let m = rms(&x[(mid - w) as usize..(mid + w) as usize]);
            noise = Some(match noise {
                Some(o) if !lost || m < NEW_NOISE * o => 0.95 * o + 0.05 * m,
                _ => m,
            });
        }
        k += 1;
        // Predict beat k from the same side's last beat once there are
        // three beats, so beat error does not enter the prediction.
        let mut anchors = out.iter().rev().filter(|o| o.3);
        let same_side = anchors.clone().take(3).find(|o| o.2 == k - 2);
        pred = match same_side.filter(|_| out.len() > 2) {
            Some(&(t2, ..)) => t2 + 2.0 * per,
            None => match anchors.next() {
                Some(&(t1, _, k1, ..)) => t1 + (k - k1) as f64 * per,
                None => pred + per,
            },
        };
    }
    let level = (typical[0] > 0.0 && typical[1] > 0.0)
        .then(|| 0.5 * (typical[0] + typical[1]))
        .or(level);
    // Weak peaks across a run missed (MAX_MISSES beats or more between
    // the beats either side) are a silence's noise, not beats.
    let strong: Vec<i64> = out.iter().filter(|o| !o.4).map(|o| o.2).collect();
    let in_silence = |k: i64| {
        let at = strong.partition_point(|&s| s < k);
        let before = at.checked_sub(1).map_or(i64::MIN / 2, |i| strong[i]);
        let after = strong.get(at).copied().unwrap_or(i64::MAX / 2);
        after - before > MAX_MISSES as i64
    };
    let line = slide.line_out();
    let peaks = out
        .into_iter()
        .zip(slide.finish())
        .filter(|(o, _)| !(o.4 && in_silence(o.2)))
        .map(|((t, v, ..), (slid, due))| (t / fs, v, slid.map(|d| d / fs), due.map(|d| d / fs)))
        .collect();
    (peaks, level, line)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// The shortest the tracked beat period may become, as a fraction of the
/// nominal beat. A watch 1 % fast gains 864 s a day, so this allows ten
/// times any watch's error.
const PER_MIN: f64 = 0.9;

/// A match below this share of the side's typical beat is nothing heard:
/// the correlation's rounding error near a beat in digital silence is a
/// hundred-millionth of a beat, a silent stand's match a few percent.
const NOTHING: f32 = 1e-3;

/// How far from where it is due a beat may be found once the track is
/// running, as a fraction of the beat period. Beat-to-beat changes in
/// timing are far smaller; a knock lands anywhere.
const MAX_OFFSET: f64 = 0.1;

fn side(k: i64) -> usize {
    k.rem_euclid(2) as usize
}

/// Half-width of the window around where a beat is due that pass 2
/// searches when a knock outmatches the beat, seconds. Beat-to-beat
/// changes in timing are tenths of a millisecond; professional
/// timegraphers gate to about 2 ms.
pub(crate) const BEAT_WINDOW_S: f64 = 0.002;
/// How well the best match in that window must compare with the typical
/// beat's to be taken as the beat; below it the whole span is searched.
const BEAT_WINDOW_FLOOR: f32 = 0.5;
/// Beats in a row that may be missed before the track takes the strongest
/// beat it finds anywhere, so it can recover from a real jump.
const MAX_MISSES: usize = 16;

/// How strong a peak must be, against its side's typical beat, to steer a
/// track that has a level to judge by; a weaker one is weak. Noise on a
/// silent stand matches the template at a few percent of a beat, and a
/// watch's beats seldom fall below half their typical match, but a faint
/// beat now and then does, so a weak peak is still kept unless it lies in
/// a run missed; and a run of them on time is the watch ([`QUIET_RUN`]).
const TRACK_FLOOR: f32 = 0.25;

/// How far above the noise (the RMS of the match halfway between beats)
/// a peak must stand to be told from it. A watch heard 18 dB down over a
/// quiet stand clears it, and is read; at 20 dB its beats are lost in the
/// noise as often as not, and are left out rather than tracked by the
/// noise's strongest points, which give a rate tens of s/d out. Every
/// beat of the stored takes clears it; at 6 a few on the Dandong do not.
const CLEAR: f32 = 4.0;

/// How many times the noise so far a noise must be, once the track is lost,
/// to be a new one, taken at once (#4787). Measured on 336 made runs of
/// 45 minutes, loud noise over six takes (Norm 268): at 2 a stopped watch
/// was heard running half an hour longer in one; with no limit, a watch
/// 20 dB down over a quiet stand lost four beats in ten.
const NEW_NOISE: f32 = 1.5;

/// Faint peaks in a row, each where its beat is due (or, for a lost
/// track, each a beat after the last), that are the watch heard more
/// quietly rather than noise, which lands anywhere in the span.
const QUIET_RUN: usize = 4;

/// Window around each beat used for templates: from `PRE_S` before the
/// drop to `POST_S` after it. 20 ms before covers the unlock down to
/// about 150 degrees of amplitude at common beat rates.
pub const PRE_S: f64 = 0.020;
pub const POST_S: f64 = 0.008;

/// Timing scatter, as a fraction of the beat period, at or above which no
/// regular beat is found. A watch's beats sit within a millisecond of a
/// straight line (0.7 ms at most in every stored take, 0.6% of the beat);
/// on an empty stand the tracker still finds a "beat" in each window, but
/// anywhere in it, and the scatter is 5% of the beat (8.1 and 8.6 ms in the
/// silence take at 21,600). 2% leaves a factor of three on each side.
/// On a short stretch noise can scatter less: see [`NOISE_DOUBT_FRACTION`].
pub const NO_WATCH_JITTER_FRACTION: f64 = 0.02;

/// Timing scatter, as a fraction of the beat period, from which a stretch
/// under [`NO_WATCH_JITTER_FRACTION`] may still be noise. The beat track
/// steers to where it expects the next beat, so on a short stretch of
/// noise its picks scatter less than across the whole window: 1.2% of the
/// beat at the least over 200 draws of 30 s of stand noise, and 1.8% over
/// 90 s (#675). But a reading is judged on 10 s windows, and one 10 s
/// reading of an empty stand, at 390 s of 20 minutes, scattered 0.78% of a
/// beat at 18,000 bph (ym42_DU_65h_excerpt_emptystand, opened, #1965),
/// under the 0.8% this was first. A watch in the corpus stays under 0.6%, so from 0.6% the
/// sound is asked: none of the corpus's 10 s readings of a watch changed
/// verdict when it moved to 0.6% (#1965). One about to stop can scatter
/// more: up to 1.4% in the last 25 minutes of a recorded take. From here a
/// beat sound that shows no watch can veto
/// ([`crate::measure::no_watch_reason`]).
pub const NOISE_DOUBT_FRACTION: f64 = 0.006;

/// Timing scatter, as a fraction of the beat period, under which a watch
/// is heard at a rate that was only guessed: on Auto, where listening
/// never locked on at it ([`crate::stream::lock_heard_in`]). The guess is
/// the best of many rates, so a short clip of noise can scatter less at
/// it than at a rate asked for. Of 15,200 clips of 11 to 60 s of noise and
/// empty stands, 326 were read as a watch, every one at a guessed rate,
/// and 2 of those scatter under this (Norm 262 on #3894). A watch both
/// quiet and unsteady is lost to it, until its rate is set.
pub const GUESSED_RATE_JITTER_FRACTION: f64 = 0.0035;

/// False when a regular beat was looked for and not found: the median
/// timing scatter in the rate windows (see [`crate::timing::WindowFit`])
/// is at or above [`NO_WATCH_JITTER_FRACTION`] of a beat, or too few beats
/// were found to fit at all. The readers apply it only with 10 s of sound
/// or more; see [`crate::measure::watch_heard`].
pub fn watch_heard(jitter_us: Option<f64>, bph: u32) -> bool {
    timing_scatter_fraction(jitter_us, bph).is_some_and(|f| f < NO_WATCH_JITTER_FRACTION)
}

/// The beats `seconds` of a watch at `bph` hold.
pub fn expected_beats(seconds: f64, bph: u32) -> f64 {
    seconds * bph as f64 / 3600.0
}

/// The timing scatter as a share of the beat period (0 to 1): `jitter_us`
/// over the beat period in microseconds, 3.6e9 / `bph`.
pub fn timing_scatter_fraction(jitter_us: Option<f64>, bph: u32) -> Option<f64> {
    jitter_us.map(|j| j / (3.6e9 / bph.max(1) as f64))
}

/// The words for no regular beat found, from the timing scatter in µs
/// and as a share of the beat (see [`timing_scatter_fraction`]): "No
/// regular beat found (timing scatter 8.6 ms, 5.2% of a beat)". Without a
/// fraction (no supplied rate), only ms; without a scatter (too few
/// beats to fit), just the fact.
pub fn no_regular_beat_text(jitter_us: Option<f64>, fraction: Option<f64>) -> String {
    match (jitter_us, fraction) {
        (Some(j), Some(f)) => format!(
            "No regular beat found (timing scatter {:.1} ms, {:.1}% of a beat)",
            j / 1000.0,
            f * 100.0
        ),
        (Some(j), None) => format!(
            "No regular beat found (timing scatter {:.1} ms)",
            j / 1000.0
        ),
        (None, _) => "No regular beat found (too few beats to time)".to_string(),
    }
}

/// Timing scatter, as a share of the beat, at or above which it is not
/// stated as a figure (Norm on #2117): for beats numbered at the period
/// tried, no residual about their line can reach half a beat, so a
/// scatter that does is a miscount of beats (peaks at two spacings in one
/// window), not timing. A bound from the definition, not a tuned
/// threshold. The verdict and its threshold
/// ([`NO_WATCH_JITTER_FRACTION`]) don't change.
pub const SCATTER_STATED_MAX_FRACTION: f64 = 0.5;

/// Whether a timing scatter of `jitter_us` is stated as a figure: under
/// [`SCATTER_STATED_MAX_FRACTION`] of a beat at the rate set, `bph_set`.
/// On Auto no rate is heard in noise, so the beat is the longest any
/// rate it could have been judged at gives (the slowest of
/// [`STANDARD_BPH`]): a figure is withheld only where it is
/// half a beat or more at every rate.
pub fn scatter_stated(jitter_us: f64, bph_set: Option<u32>) -> bool {
    let slowest = STANDARD_BPH.iter().copied().min().unwrap_or(1);
    timing_scatter_fraction(Some(jitter_us), bph_set.unwrap_or(slowest))
        .is_some_and(|f| f < SCATTER_STATED_MAX_FRACTION)
}

/// No regular beat found, where the timing scatter is not stated
/// ([`scatter_stated`]): the beats found are too scattered to time.
pub const NO_BEAT_KEPT_TEXT: &str =
    "No regular beat found (the beats found are too scattered to time)";

/// Median of the windows around the given beat times (sample by sample),
/// or None when no beat's window fits in the sound ([`median_window`]).
pub fn median_template(env: &[f32], fs: f64, times: &[f64]) -> Option<Vec<f32>> {
    median_window(env, fs, times, PRE_S, POST_S)
}

/// Share of beats dropped from each end, point by point, when averaging
/// beats into the template that amplitude, beat error from the unlock and
/// the tick and tock profiles are measured on. Keeping the middle half
/// ignores stray clicks as a median does but averages away more hiss.
pub const TEMPLATE_TRIM: f64 = 0.25;

/// Trimmed mean (see [`TEMPLATE_TRIM`]) of the windows from `PRE_S` before
/// to `POST_S` after each time, or None when no window fits.
#[cfg(test)]
pub(crate) fn trimmed_template(env: &[f32], fs: f64, times: &[f64]) -> Option<Vec<f32>> {
    trimmed_template_from(env, fs, times, PRE_S)
}

/// `trimmed_template` from `pre_s` before each time.
pub fn trimmed_template_from(env: &[f32], fs: f64, times: &[f64], pre_s: f64) -> Option<Vec<f32>> {
    let windows = windows_at(env, fs, times, pre_s, POST_S);
    column_stat(&windows, |c| crate::dsp::trimmed_mean_f32(c, TEMPLATE_TRIM))
}

/// Median of the windows from `pre_s` before to `post_s` after each time,
/// taken per sample as the upper of the two middle values
/// (as [`crate::dsp::upper_median_f32`]). Windows that run off either end
/// of the envelope are left out, and with none left there is no template:
/// None, not a template of NaN (#1210).
///
/// Not the mean of the two middle values (#839): on the seeded stand noise
/// that would read all four known false watches as `no_watch`, but a brief
/// watch after a stand noise would then read as a watch over the whole
/// file, which `a_watch_heard_briefly_after_the_stand_noise_is_no_watch_live_or_saved`
/// keeps as no watch. That trade-off is #844's to settle.
pub fn median_window(
    env: &[f32],
    fs: f64,
    times: &[f64],
    pre_s: f64,
    post_s: f64,
) -> Option<Vec<f32>> {
    let windows = windows_at(env, fs, times, pre_s, post_s);
    column_stat(&windows, |c| c[c.len() / 2])
}

/// `stat` of the windows' values at each sample, sorted, or None with no
/// windows.
fn column_stat(windows: &[&[f32]], stat: impl Fn(&mut [f32]) -> f32) -> Option<Vec<f32>> {
    let len = windows.first()?.len();
    let mut out = Vec::with_capacity(len);
    crate::dsp::sorted_columns(windows, len, |c| out.push(stat(c)));
    Some(out)
}

/// The stretch of `env` from `pre_s` before to `post_s` after each time,
/// but those that run off either end of it.
fn windows_at<'a>(
    env: &'a [f32],
    fs: f64,
    times: &[f64],
    pre_s: f64,
    post_s: f64,
) -> Vec<&'a [f32]> {
    let pre = (pre_s * fs).round() as usize;
    let post = (post_s * fs).round() as usize;
    let len = pre + post;
    times
        .iter()
        .filter_map(|&t| {
            let c = (t * fs).round() as isize - pre as isize;
            (c >= 0 && c as usize + len <= env.len()).then(|| &env[c as usize..c as usize + len])
        })
        .collect()
}

/// Find every beat in an envelope.
///
/// Pass 1 follows the envelope's maxima to build a template. The loudest
/// sound of a beat can change from beat to beat when two of its sounds are
/// about as loud, and a template built on whichever is loudest is a blend
/// of beats aligned on different sounds; on a watch whose two sides differ
/// in shape, its correlation peaks then land on different sounds from beat
/// to beat. So pass 1 keeps each side on one sound, which can be a different
/// one on each side, and each side's beats are moved onto that side's drop
/// before the template is built.
pub fn detect(env: &[f32], fs: f64, bph: u32) -> (Vec<Beat>, Vec<f32>) {
    let t = crate::templates::detect_for(env, fs, bph, crate::escapement::Escapement::SwissLever);
    (t.beats, t.template.shared)
}

/// [`detect`] with its level, as a lever's take is read.
#[cfg(test)]
fn detect_levelled(env: &[f32], fs: f64, bph: u32) -> (Vec<Beat>, Vec<f32>, Option<f32>) {
    let t = crate::templates::detect_for(env, fs, bph, crate::escapement::Escapement::SwissLever);
    (t.beats, t.template.shared, t.level)
}

/// How far from its last beat pass 1 looks for a side's next one, seconds.
/// Sounds within a beat are further apart than this, and the beat-to-beat
/// change in timing much less.
pub(crate) const PASS1_GATE_S: f64 = 0.001;

/// How high a later sound must stand against a beat's highest to be its
/// drop, the last sound of the beat ([`drop_offset`], [`onto_the_drop`]).
pub(crate) const DROP_SHARE: f32 = 0.6;
/// How far the sound between two must fall, as a share of the lower of
/// them, for them to be two sounds and not one lumpy one.
const DROP_DIP: f32 = 0.5;

/// Where the drop sits on a template, seconds from `origin`: the last
/// sound that reaches [`DROP_SHARE`] of the template's highest peak
/// above the floor and is separated from the sound before it by a dip below
/// [`DROP_DIP`] of the lower of the two. A drop's lumpy tail does not count,
/// since it neither stands that high nor dips that far.
pub(crate) fn drop_offset(template: &[f32], fs: f64, origin: usize) -> Option<f64> {
    drop_picked(template, fs, origin, |t, floor, top| {
        last_loud(t, floor, top, t.len(), DROP_SHARE, DROP_DIP)
    })
}

/// [`drop_offset`] of one side of a co-axial, whose last sound may stand
/// lower ([`SIDE_DROP_SHARE`]). A co-axial's side ends in two sounds, so
/// where the highest is found alone, with no such sound after it or in the
/// [`SIDE_REACH_S`] before it, the sound after it is looked for again with a
/// dip of only [`SIDE_ALONE_DIP`]. A side whose two are found keeps to
/// [`DROP_DIP`]: the 3861's has a third as loud 2.2 ms after them (Norm on
/// #4148).
pub(crate) fn side_drop_offset(template: &[f32], fs: f64, origin: usize) -> Option<f64> {
    drop_picked(template, fs, origin, |t, floor, top| {
        let last = |dip| last_loud(t, floor, top, t.len(), SIDE_DROP_SHARE, dip);
        let from = top.saturating_sub((SIDE_REACH_S * fs) as usize).max(1);
        let mut low = f32::INFINITY;
        let one_before = (from..top).rev().any(|j| {
            low = low.min(t[j]);
            let h = t[j] - floor;
            h >= SIDE_DROP_SHARE * (t[top] - floor)
                && t[j] >= t[j - 1]
                && t[j] > t[j + 1]
                && low - floor <= DROP_DIP * h
        });
        match last(DROP_DIP) {
            drop if drop == top && !one_before => last(SIDE_ALONE_DIP),
            drop => drop,
        }
    })
}

/// Where the sound `pick` takes for the drop sits on a template, seconds
/// from `origin`: it is given the template smoothed, its floor and its
/// highest sample.
fn drop_picked(
    template: &[f32],
    fs: f64,
    origin: usize,
    pick: impl Fn(&[f32], f32, usize) -> usize,
) -> Option<f64> {
    let t = moving_average(template, ((0.0002 * fs) as usize).max(1));
    let quiet = ((0.003 * fs) as usize).min(t.len());
    let mut floor_v = t[..quiet].to_vec();
    let floor = median_f32(&mut floor_v);
    let (top, top_v) = argmax(&t, quiet, t.len())?;
    if top_v - floor <= 0.0 {
        return None;
    }
    let drop = pick(&t, floor, top);
    Some((parabolic(&t, drop) - origin as f64) / fs)
}

/// The last sound of `t` from `top`, before `end`, that reaches
/// `share` of `top`'s height above `floor` and is separated from the
/// sound before it by a dip to `dip` of the lower of the two or less:
/// the drop, where `top` is the beat's highest sound ([`drop_offset`]).
fn last_loud(t: &[f32], floor: f32, top: usize, end: usize, share: f32, dip: f32) -> usize {
    let h_top = t[top] - floor;
    let mut drop = top;
    for j in top + 1..end.min(t.len().saturating_sub(1)) {
        let h = t[j] - floor;
        if h < share * h_top || t[j] < t[j - 1] || t[j] <= t[j + 1] {
            continue;
        }
        let low = t[drop..j].iter().copied().fold(f32::INFINITY, f32::min) - floor;
        if low <= dip * h.min(t[drop] - floor) {
            drop = j;
        }
    }
    drop
}

/// How long the sound must stay quiet ([`GROUP_QUIET`]) between two
/// groups of sounds for them to be two, seconds ([`earlier_drops`]).
const GROUP_GAP_S: f64 = 0.002;
/// Quiet, between two groups of sounds: under this share of the drop's
/// height above the floor ([`earlier_drops`]).
const GROUP_QUIET: f32 = 0.05;
/// The least height of a group of sounds before the drop, as a share of
/// the drop's height above the floor, for its side to lead in reading it
/// as a whole beat ([`earlier_drops`]): the run-down's impulse sounds near stopping stand
/// at 0.07 to 0.15 of the drop (#3197, Norm's ruling).
const EARLIER_GROUP_MIN: f32 = 0.3;

/// The earlier groups of sounds of a beat whose drop was picked at `drop`
/// on the sound `t` over `floor`, looking back from it to sample `lo`,
/// earliest first: each group's own drop, picked as the beat's is
/// ([`last_loud`]), and whether it leads. A group is apart from the sound
/// after it by [`GROUP_GAP_S`] under [`GROUP_QUIET`] of the drop's height,
/// and only groups that `whole_beat` reads as a whole beat are given. One
/// leads where it reaches [`EARLIER_GROUP_MIN`] of the drop; one that
/// doesn't may only follow a side that leads ([`crate::templates`]'s
/// pass 1). On a cased NH35 a sound louder than the drop came about 17 ms
/// after each whole beat, and the drop picked on it read 103° where the
/// beat before it read about 270° (#3197). Pass 1 decides it once for both
/// sides on the template ([`drop_looking_back`]), and every later read
/// carries that decision ([`crate::templates::Template::late`]), so live
/// and a saved read decide alike.
pub(crate) fn earlier_drops(
    t: &[f32],
    floor: f32,
    drop: usize,
    lo: usize,
    fs: f64,
    whole_beat: impl Fn(usize, usize) -> bool,
) -> Vec<(usize, bool)> {
    let h = t[drop] - floor;
    if h <= 0.0 {
        return Vec::new();
    }
    let gap = ((GROUP_GAP_S * fs).round() as usize).max(1);
    let mut groups = Vec::new();
    let (mut start, mut last, mut quiet) = (None, 0, 0);
    for (i, &v) in t.iter().enumerate().take(drop).skip(lo) {
        if v - floor < GROUP_QUIET * h {
            quiet += 1;
            if quiet == gap {
                groups.extend(start.take().map(|s| (s, last + 1)));
            }
        } else {
            quiet = 0;
            start = start.or(Some(i));
            last = i;
        }
    }
    groups
        .into_iter()
        .filter_map(|(a, b)| crate::dsp::argmax(t, a, b).map(|top| (a, top, b)))
        .map(|(a, (top, v), b)| {
            (
                last_loud(t, floor, top, b, DROP_SHARE, DROP_DIP),
                a,
                v - floor >= EARLIER_GROUP_MIN * h,
            )
        })
        .filter(|&(d, a, _)| whole_beat(d, a))
        .map(|(d, _, leads)| (d, leads))
        .collect()
}

/// The earlier groups of sounds of beats at `times` whose drop lies
/// `drop_s` after each, looked for back to where their unlock search
/// reaches ([`crate::amplitude::template_pre_s`] at `osc_period_s`), on
/// the median of their windows ([`earlier_drops`]): how far before
/// `drop_s` each group's drop lies, seconds, earliest first, and whether
/// it leads.
pub(crate) fn drop_looking_back(
    env: &[f32],
    fs: f64,
    times: &[f64],
    drop_s: f64,
    osc_period_s: f64,
) -> Vec<(f64, bool)> {
    let reach_s = crate::amplitude::template_pre_s(osc_period_s);
    let at: Vec<f64> = times.iter().map(|t| t + drop_s).collect();
    let Some(w) = median_window(env, fs, &at, 2.0 * reach_s, POST_S) else {
        return Vec::new();
    };
    let t = moving_average(&w, ((0.0002 * fs) as usize).max(1));
    let quiet = ((0.003 * fs) as usize).min(t.len());
    let floor = median_f32(&mut t[..quiet].to_vec());
    let origin = (2.0 * reach_s * fs).round() as usize;
    let reach = (reach_s * fs).round() as usize;
    let post = (POST_S * fs).round() as usize;
    let Some((drop, _)) = argmax(&t, origin.saturating_sub(1), origin + 2) else {
        return Vec::new();
    };
    let beat = |g: usize, first: usize| {
        let a = g.saturating_sub(reach);
        let share = (t[drop] - floor) / (t[g] - floor);
        let window = &w[a..(g + post).min(w.len())];
        crate::amplitude::reads_as_beat(
            window,
            fs,
            (g - a, first.saturating_sub(a)),
            osc_period_s,
            share,
        )
    };
    let at = parabolic(&t, drop);
    (earlier_drops(&t, floor, drop, drop - reach, fs, beat).into_iter())
        .map(|(d, leads)| ((at - parabolic(&t, d)) / fs, leads))
        .collect()
}

/// The typical peak of a read's `beats` at `beat` seconds each, whose
/// qualities are still their peaks: the median, at least the least positive
/// number. A read on after a lock (`locked`) holds a few beats, so with a
/// quiet side the median is a loud beat's in one read and a quiet one's in
/// the next, and the quiet beats would be good by turns. There it is the
/// lower of the median and the mean of the medians of the two sides (Norm
/// 268 on #4031), where both keep time: the steps between a side's own
/// beats scatter under [`NOISE_DOUBT_FRACTION`] of the beat, and there are
/// enough of them to tell. At twice the watch's rate one side is noise, and
/// it must not lower the mark it is graded by: that lock was held on noise
/// passed as good.
fn typical_peak(beats: &[Beat], beat: f64, locked: bool) -> f32 {
    let median = |mut peaks: Vec<f32>| median_f32(&mut peaks);
    let all = median(beats.iter().map(|b| b.quality).collect());
    let typical = if locked && (0..2).all(|s| keeps_time(beats, s, beat)) {
        let of_side = |s| beats.iter().filter(move |b| side(b.index) == s);
        let [a, b] = [0, 1].map(|s| median(of_side(s).map(|b| b.quality).collect()));
        all.min((a + b) / 2.0)
    } else {
        all
    };
    typical.max(f32::MIN_POSITIVE)
}

/// Whether the beats of side `s` of `beats` keep time at `beat` seconds
/// each: the steps between them scatter under [`NOISE_DOUBT_FRACTION`] of
/// the beat, and there are enough of them to tell.
fn keeps_time(beats: &[Beat], s: usize, beat: f64) -> bool {
    let of_side = beats.iter().filter(|b| side(b.index) == s);
    let of_side: Vec<Beat> = of_side.copied().collect();
    let off = |w: &[Beat]| w[1].time - w[0].time - (w[1].index - w[0].index) as f64 * beat;
    let steps: Vec<f64> = of_side.windows(2).map(off).collect();
    steps.len() >= crate::confidence::MIN_VALUES
        && crate::dsp::robust_sd_from_steps(&steps) < NOISE_DOUBT_FRACTION * beat
}

/// Grade the beats of a quiet stretch by its own typical beat (#2921). A
/// read grades each beat by the typical one of all its sound, so where the
/// watch is turned in it and sounds much quieter after, every beat there
/// was found in its place and was poor, and a position of 20 s had no rate.
/// Where the typical beat of the [`crate::measure::RATE_WINDOW_S`] about a
/// beat (the read's first or last near its ends) is not good, though both
/// sides keep time there ([`keeps_time`]), which noise doesn't, the beat's
/// quality is its share of that one. No beat is graded lower for it.
fn grade_quiet_stretches(beats: &mut [Beat], beat: f64) {
    let n = (crate::measure::RATE_WINDOW_S / beat).round() as usize;
    if beats.len() < n {
        return;
    }
    let quiet = |w: &[Beat]| {
        let typical = typical_peak(w, beat, false);
        let poor = typical > f32::MIN_POSITIVE && typical <= JUMP_QUALITY;
        (poor && (0..2).all(|s| keeps_time(w, s, beat))).then_some(typical)
    };
    let typical: Vec<Option<f32>> = beats.windows(n).map(quiet).collect();
    for (i, b) in beats.iter_mut().enumerate() {
        if let Some(t) = typical[i.saturating_sub(n / 2).min(typical.len() - 1)] {
            b.quality /= t;
        }
    }
}

/// A read's `peaks` (each its time and its height first) as beats, `beat`
/// seconds apart, their quality still their height: each numbered on
/// ([`beats_on`]) from the last good one, over [`JUMP_QUALITY`] of the
/// median height, where that is within [`COUNT_LOOK`] peaks and the peak
/// runs on its count ([`ON_COUNT_BEATS`]), else from the peak before.
/// Counted from peak to peak, a few of noise in the place of a side not
/// heard, each a little late, put the side still heard one beat on
/// (#4228). A peak of noise left with no number of its own is let go.
fn numbered_peaks(peaks: &mut Vec<Found>, beat: f64) -> Vec<Beat> {
    let median = median_f32(&mut peaks.iter().map(|p| p.1).collect::<Vec<f32>>());
    let is_good = |b: &Beat| b.quality > JUMP_QUALITY * median;
    let mut beats: Vec<Beat> = Vec::with_capacity(peaks.len());
    let mut kept = Vec::with_capacity(peaks.len());
    for &p in peaks.iter() {
        let mut new = Beat {
            index: 0,
            time: p.0,
            quality: p.1,
        };
        let good = beats.iter().rev().take(COUNT_LOOK).find(|b| is_good(b));
        let on_count = |from: &&Beat| count_on(p.0, Some(from), beat).1.abs() <= ON_COUNT_BEATS;
        let from = good.filter(on_count).or(beats.last());
        new.index = count_on(p.0, from, beat).0;
        while (beats.last()).is_some_and(|b| is_good(&new) && !is_good(b) && b.index >= new.index) {
            beats.pop();
            kept.pop();
        }
        if beats.last().is_none_or(|b| b.index < new.index) {
            beats.push(new);
            kept.push(p);
        }
    }
    *peaks = kept;
    beats
}

/// Where a read goes on from in its take, for [`detect_carried`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ReadOn {
    /// Where the sound starts in the take, seconds.
    pub off: f64,
    /// How well the typical beat before it matched the template.
    pub level: Option<f32>,
    /// The watch's line from an earlier read ([`Carried`]).
    pub carried: Option<Carried>,
    /// Whether listening reads on, a few beats at a time, with the beat it
    /// has locked on to ([`typical_peak`]).
    pub locked: bool,
    /// Whether a template is cut from the beats found: a quiet stretch's
    /// are then not graded by their own, which would mix its sound into
    /// the one the louder stretch is timed on ([`grade_quiet_stretches`]).
    pub for_template: bool,
}

/// Find every beat by correlating with a given template, on sound that
/// follows sound already tracked, whose typical beat matched the template
/// at `level`: returns the beats and the level to carry on to the sound
/// after. A stretch heard as silence then gives no beats, rather than the
/// noise's peaks (#609). The sound starts `off` seconds into the take, so
/// that each beat is put on its drop on the take's own grid of
/// [`DROP_BLOCK_S`] ([`onto_the_drop`]), the same however the sound is
/// cut into reads; with a co-axial's sides, on the sound its own side's
/// template puts its drop instead ([`crate::templates::onto_own_side`]).
///
/// The watch's line comes `carried` from an earlier read of the take, on
/// the take's clock ([`Carried`]); the line this read leaves is given back
/// for the next. It is read on `templates`: its shared one and a
/// co-axial's sides'.
pub(crate) fn detect_carried(
    env: &[f32],
    fs: f64,
    bph: u32,
    templates: &crate::templates::Template,
    ReadOn {
        off,
        level,
        carried,
        locked,
        for_template,
    }: ReadOn,
) -> (Vec<Beat>, Option<f32>, Option<Carried>) {
    let beat = 3600.0 / bph as f64;
    let template = &templates.shared[..];
    // Pass 2: correlate with the zero-mean template and track its peaks:
    // past a late sound where pass 1 found one, so the beats line up on
    // the drop before it, not on the late sound ([`crate::templates::Template::track`]).
    let zero_mean = |t: &[f32]| {
        let mean = t.iter().sum::<f32>() / t.len().max(1) as f32;
        t.iter().map(|v| v - mean).collect::<Vec<f32>>()
    };
    let corr = correlate(env, &zero_mean(template));
    let track = templates.track.as_deref();
    let tracked = track.map(|t| correlate(env, &zero_mean(t)));
    let pre = PRE_S * fs;
    // A read past a take's start goes on from where the watch was heard.
    // The take's clock against this read's samples of the correlation.
    let clock = off + pre / fs;
    let into = carried.map(|c| {
        (
            c.phase.map(|t| (t - clock) * fs),
            c.period * fs,
            c.scatter * fs,
        )
    });
    let (mut peaks, level, line) = track_slides(
        tracked.as_ref().unwrap_or(&corr),
        fs,
        beat,
        None,
        level,
        into,
    );
    // Each beat the long template found is then timed on the template's
    // own match, its highest peak within half of [`SIDE_SOUND_GAP_S`], as
    // a beat with no late sound is: on its own side's drop (Norm on
    // #3206).
    if tracked.is_some() {
        let half = (SIDE_SOUND_GAP_S * fs / 2.0) as usize;
        for p in &mut peaks {
            let c = (p.0 * fs).round() as usize;
            let best = (c.saturating_sub(half).max(1)..(c + half + 1).min(corr.len() - 1))
                .filter(|&j| corr[j] >= corr[j - 1] && corr[j] > corr[j + 1])
                .max_by(|&x, &y| corr[x].total_cmp(&corr[y]));
            if let Some(j) = best {
                p.0 = parabolic(&corr, j) / fs;
            }
        }
    }
    let line = line.map(|(at, p, sd)| Carried {
        phase: at.map(|t| t / fs + clock),
        period: p / fs,
        scatter: sd / fs,
    });
    let mut beats = numbered_peaks(&mut peaks, beat);
    for b in &mut beats {
        b.time += pre / fs;
    }
    let typical = typical_peak(&beats, beat, locked);
    for b in &mut beats {
        b.quality /= typical;
    }
    keep_sides_on_one_sound(&corr, fs, typical, &mut beats);
    if !for_template {
        grade_quiet_stretches(&mut beats, beat);
    }
    // A slid beat is never good ([`Slide`]), unless keeping its side on
    // one sound moved it back onto the line, where the watch's beat is.
    let slid: Vec<bool> = beats
        .iter()
        .zip(&peaks)
        .map(|(b, p)| {
            p.2.is_some_and(|due| (b.time - pre / fs - due).abs() >= BEAT_WINDOW_S)
        })
        .collect();
    match &templates.sides {
        Some(s) => crate::templates::onto_own_side(env, fs, s, &mut beats, off),
        None => {
            // Where a late sound pass 1 read past lies on a side's sum
            // ([`onto_the_drop`]): left out of where its drop is picked.
            let at = |l: f64| ((PRE_S + l) * fs).round() as usize;
            let late_at: Vec<usize> = templates.late.iter().map(|&l| at(l)).collect();
            onto_the_drop(env, fs, template, &mut beats, off, &late_at)
        }
    }
    // Moving each beat onto its drop moves the watch's beats by about the
    // same, each side. Near where the track was off the line, one moved
    // further from the line than the window was moved onto another sound
    // in the noise, not the watch's drop, and is not good either.
    let from_line: Vec<Option<f64>> = beats
        .iter()
        .zip(&peaks)
        .map(|(b, p)| p.3.map(|due| b.time - pre / fs - due))
        .collect();
    let sides: Vec<usize> = beats.iter().map(|b| side(b.index)).collect();
    for (b, not_watch) in beats
        .iter_mut()
        .zip(off_the_watch(&slid, &from_line, &sides))
    {
        if not_watch && b.is_good() {
            b.quality = SLID_QUALITY;
        }
    }
    (beats, level, line)
}

/// Which beats are not the watch's, of those [`detect_carried`] found:
/// each one `slid` ([`Slide`]), and each one within [`NEAR_SLIDE`] of a
/// slid one that moving onto its drop took further from the watch's line
/// than the window was moved, by [`BEAT_WINDOW_S`] or more: onto another
/// sound in the noise, not the watch's drop. Each side's move is the median
/// of its beats not slid; `from_line` is each beat's time from the line,
/// s, after the move, and `sides` its side.
fn off_the_watch(slid: &[bool], from_line: &[Option<f64>], sides: &[usize]) -> Vec<bool> {
    let moved: [Option<f64>; 2] = [0, 1].map(|s| {
        crate::dsp::median_of(
            (0..slid.len())
                .filter(|&i| sides[i] == s && !slid[i])
                .filter_map(|i| from_line[i]),
        )
    });
    (0..slid.len())
        .map(|i| {
            let near = slid[i.saturating_sub(NEAR_SLIDE)..(i + NEAR_SLIDE + 1).min(slid.len())]
                .contains(&true);
            let strayed = near
                && moved[sides[i]]
                    .zip(from_line[i])
                    .is_some_and(|(m, r)| (r - m).abs() >= BEAT_WINDOW_S);
            slid[i] || strayed
        })
        .collect()
}

/// Beats either side of a slid one ([`Slide`]) where a beat moved onto
/// its drop off the line is not good ([`detect_carried`]): those the
/// track found as it came out of the noise.
const NEAR_SLIDE: usize = 8;

/// The template's drop on its own, from this long before it ...
const DROP_PRE_S: f64 = 0.002;
/// ... to this long after: the drop and its ring, not the sounds before.
const DROP_POST_S: f64 = 0.003;

/// Each beat moved onto its drop, where the whole template matched it on
/// an earlier sound of the beat (#1819). The template is built on the drop
/// ([`drop_offset`]), but as a watch runs down a sound before the drop can
/// grow to match as well, and the beat is then timed on it, a few ms
/// early. The drop alone ([`DROP_PRE_S`], [`DROP_POST_S`]) is matched over
/// the sound. One beat's match is too noisy to tell its drop from an
/// impulse as loud, so the beats of a side are taken together, in blocks
/// of [`DROP_BLOCK_S`] on the take's own clock (the sound starts `off`
/// seconds into the take): a saved read and live, which cut the sound
/// into reads differently, take the same beats together. The matches of a
/// block's beats that are on the side's line there ([`side_line`]) are
/// added up, [`PRE_S`] either side of it, the template's reach before its
/// drop. That sum shows the side's sounds, and [`side_sounds`] picks the
/// drop among them with [`DROP_SHARE`] and [`DROP_DIP`], which
/// [`drop_offset`] also uses on the template, though not in the same way
/// (see [`side_sounds`]), and the
/// side's other sounds: those [`SIDE_SOUND_GAP_S`] or more from the drop,
/// with the sum dipping between them, and not lobes of one lumpy drop. A
/// beat whose own match peaks within [`DROP_SNAP_S`] of one of those other
/// sounds, and nearer it than the drop, takes its match's highest peak within
/// [`DROP_SNAP_S`] of where the sum puts the drop from that sound, and
/// moves by the distance between the two peaks. A
/// beat on its drop, or on no sound of the side (as after a jump), is
/// left as found, and so is a block with fewer than [`DROP_BLOCK_MIN`] of
/// the side's beats, or whose beats on the line stray from it by more than
/// [`DROP_LINE_SCATTER_S`], or whose drop stands under [`DROP_SUM_SNR`]
/// times the sum's median, as noise taken for beats does.
fn onto_the_drop(
    env: &[f32],
    fs: f64,
    template: &[f32],
    beats: &mut [Beat],
    off: f64,
    late_at: &[usize],
) {
    let origin = (PRE_S * fs).round() as usize;
    let a = origin.saturating_sub((DROP_PRE_S * fs).round() as usize);
    let b = (origin + (DROP_POST_S * fs).round() as usize).min(template.len());
    if b <= a + 2 || beats.is_empty() {
        return;
    }
    let mean = template[a..b].iter().sum::<f32>() / (b - a) as f32;
    let zm: Vec<f32> = template[a..b].iter().map(|v| v - mean).collect();
    let corr = correlate(env, &zm);
    let lead = (origin - a) as f64;
    let reach = (PRE_S * fs).round() as usize;
    let span = 2 * reach + 1;
    let half = (SIDE_SOUND_GAP_S * fs / 2.0) as usize;
    // Where the match of a sound at time `t` peaks, if a span lies whole
    // in the match either side of it.
    let at = |t: f64| {
        let c = (t * fs - lead).round();
        (c >= (reach + 1) as f64 && (c as usize) + reach + 1 < corr.len()).then_some(c as usize)
    };
    let snap = (DROP_SNAP_S * fs).round() as usize;
    // The highest peak of the match within `w` of sample `c`.
    let peak_within = |c: usize, w: usize| {
        (c.saturating_sub(w).max(1)..(c + w + 1).min(corr.len() - 1))
            .filter(|&j| corr[j] >= corr[j - 1] && corr[j] > corr[j + 1])
            .max_by(|&x, &y| corr[x].total_cmp(&corr[y]))
    };
    let peak = |c: usize| peak_within(c, half);
    let block = |t: f64| ((t + off) / DROP_BLOCK_S).floor() as i64;
    let mut groups: Vec<((i64, i64), Vec<usize>)> = Vec::new();
    for (j, bt) in beats.iter().enumerate() {
        let key = (block(bt.time), bt.index.rem_euclid(2));
        match groups.iter_mut().rev().take(2).find(|g| g.0 == key) {
            Some(g) => g.1.push(j),
            None => groups.push((key, vec![j])),
        }
    }
    for (_, on) in groups {
        let run: Vec<(i64, f64)> = on
            .iter()
            .map(|&j| (beats[j].index, beats[j].time))
            .collect();
        let Some(line) = side_line(&run) else {
            continue;
        };
        // Only beats on the line are added up, so that beats on another
        // sound, or past a jump, add no sound of their own.
        let mut sum = vec![0f32; span];
        for &(n, t) in &run {
            let (Some(c), Some(l)) = (at(t), at(line(n))) else {
                continue;
            };
            if peak(c).is_some_and(|p| p.abs_diff(l) <= half) {
                let s = l - reach;
                sum.iter_mut()
                    .zip(&corr[s..s + span])
                    .for_each(|(v, c)| *v += c);
            }
        }
        let apart = (SIDE_SOUND_GAP_S * fs).round() as usize;
        let Some((drop, others)) = side_sounds(&sum, half, apart, late_at) else {
            continue;
        };
        // A watch's beats on its line keep to it within a tenth of a ms or
        // so; noise taken for beats doesn't, and is left as found rather
        // than lined up on a sound of its own.
        let mut off_line: Vec<f64> = (run.iter())
            .map(|&(n, t)| (t - line(n)).abs())
            .filter(|&d| d <= SIDE_SOUND_GAP_S / 2.0)
            .collect();
        if run.len() < DROP_BLOCK_MIN
            || off_line.len() < DROP_LINED_MIN
            || crate::dsp::median(&mut off_line) > DROP_LINE_SCATTER_S
        {
            continue;
        }
        // A watch's drop stands far above the rest of the sum; noise
        // taken for beats sums to peaks not much above its own run.
        let mut level: Vec<f64> = sum.iter().map(|v| v.abs() as f64).collect();
        if (sum[drop] as f64) < DROP_SUM_SNR * crate::dsp::median(&mut level) {
            continue;
        }
        for &j in &on {
            let bt = &beats[j];
            let (Some(c), Some(l)) = (at(bt.time), at(line(bt.index))) else {
                continue;
            };
            let Some(own) = peak(c) else {
                continue;
            };
            // The other sound of the side the beat is on, if any: the
            // sound of the sum nearest the beat, when that is not the
            // drop. The drop then lies as far from the beat as on the sum.
            let near = |s: &usize| own.abs_diff(l + s - reach);
            let Some(on) = others
                .iter()
                .filter(|s| near(s) <= snap && near(s) < near(&drop))
                .min_by_key(|s| near(s))
            else {
                continue;
            };
            let Some(to) = (own + drop)
                .checked_sub(*on)
                .and_then(|e| peak_within(e, snap))
            else {
                continue;
            };
            if to != own {
                beats[j].time += (parabolic(&corr, to) - parabolic(&corr, own)) / fs;
            }
        }
    }
}

/// The blocks of the take's clock, seconds, in which a side's beats are
/// taken together to find its drop ([`onto_the_drop`]): the grid of the
/// amplitude windows ([`crate::distribution::STRETCH_S`]), which live and
/// a saved read already share, and short enough for a block to lie whole
/// in one of live's reads.
pub const DROP_BLOCK_S: f64 = crate::distribution::STRETCH_S;

/// How near where its side's sum puts it a beat's own drop must peak,
/// seconds ([`onto_the_drop`]): on the DayDate 36 run-down a drop's match
/// had a lesser peak about 1.9 ms from it, which a reach of half
/// [`SIDE_SOUND_GAP_S`] took for the drop in one read and not another,
/// while a beat's sounds keep their spacing to within a few hundredths of
/// a ms (#1819).
pub(crate) const DROP_SNAP_S: f64 = 0.0005;

/// How far a block's beats on its side's line may lie from it, as their
/// median, for the block to be a watch's, whose beats are moved onto their
/// drop ([`onto_the_drop`]), seconds. A watch's beats keep to their line
/// within a few hundredths of a ms; beats tracked in noise scatter over
/// the whole reach of the line, half of [`SIDE_SOUND_GAP_S`] either side
/// (#1819).
const DROP_LINE_SCATTER_S: f64 = 0.0002;

/// Fewer of a block's beats than this on its side's line, and the block
/// is left as found ([`onto_the_drop`]): how far they stray from it is
/// their median, which needs three.
const DROP_LINED_MIN: usize = 3;

/// How far a block's drop must stand above the median of its side's
/// added-up match, as a ratio, for the block to be a watch's
/// ([`onto_the_drop`]). Measured on 2 s blocks: 30 s of stand noise as
/// `edge_all_silence` makes it reached 7 at the most, the near-tie
/// synthetic at 20% noise 12 at the least, and the DayDate 36 run-down
/// (hour 084) 16.7 at the least (#1819).
const DROP_SUM_SNR: f64 = 10.0;

/// Fewer of a side's beats than this in a block, and they are left as
/// found ([`onto_the_drop`]): a line through two or three beats fits
/// them whatever they are. A block holds 4 or 5 of a side's beats at
/// 14,400 bph, so slower watches are left as found.
const DROP_BLOCK_MIN: usize = 4;

/// A side's line through `run`, its beats' (index, time): the time a beat
/// of each index would have, the median step between the beats on and
/// the median time off it, so that the sound most of the beats are on
/// sets it, and a beat on another sound does not move it.
fn side_line(run: &[(i64, f64)]) -> Option<impl Fn(i64) -> f64> {
    let mut steps: Vec<f64> = (run.windows(2))
        .filter(|w| w[1].0 > w[0].0)
        .map(|w| (w[1].1 - w[0].1) / (w[1].0 - w[0].0) as f64)
        .collect();
    if steps.is_empty() {
        return None;
    }
    let step = crate::dsp::upper_median(&mut steps);
    let n0 = run[0].0;
    let mut off: Vec<f64> = (run.iter())
        .map(|&(n, t)| t - step * (n - n0) as f64)
        .collect();
    let t0 = crate::dsp::upper_median(&mut off);
    Some(move |n: i64| t0 + step * (n - n0) as f64)
}

/// The sounds on `sum`, a side's added-up matches of its drop: its peaks
/// [`DROP_SHARE`] as high as the highest, measured from zero with no
/// floor, leaving out any within `gap` of a higher one. Of these the drop
/// is the last after the highest with the sum between the two falling to
/// [`DROP_DIP`] of that peak's own height, or the highest itself. Unlike
/// [`drop_offset`], each dip is measured from the highest peak, not from
/// the drop picked so far; it is returned with the sounds that
/// are another sound of the beat: at least `apart` from the drop and
/// [`DROP_DIP`] apart from it. Peaks within `gap` of a sample of `late`,
/// where a late sound lies that pass 1 read past to an earlier group
/// ([`crate::templates::Template::late`]), are left out of all of this:
/// where the late sound has stopped nothing is there, so nothing changes.
fn side_sounds(
    sum: &[f32],
    gap: usize,
    apart: usize,
    late: &[usize],
) -> Option<(usize, Vec<usize>)> {
    let peaks: Vec<(usize, f32)> = (1..sum.len() - 1)
        .filter(|&j| sum[j] > 0.0 && sum[j] >= sum[j - 1] && sum[j] > sum[j + 1])
        .filter(|&j| late.iter().all(|&l| j.abs_diff(l) > gap))
        .map(|j| (j, sum[j]))
        .collect();
    let top = *peaks.iter().max_by(|x, y| x.1.total_cmp(&y.1))?;
    let sounds: Vec<(usize, f32)> = (peaks.iter())
        .filter(|p| p.1 >= DROP_SHARE * top.1)
        .filter(|p| !peaks.iter().any(|q| q.1 > p.1 && q.0.abs_diff(p.0) <= gap))
        .copied()
        .collect();
    let dip = |p: &(usize, f32), q: &(usize, f32)| {
        let (a, b) = (p.0.min(q.0), p.0.max(q.0));
        sum[a..=b].iter().copied().fold(f32::INFINITY, f32::min)
    };
    let drop = (sounds.iter().rev())
        .find(|p| p.0 > top.0 && dip(p, &top) <= DROP_DIP * p.1)
        .unwrap_or(&top)
        .0;
    let drop = (drop, sum[drop]);
    // Another sound of the side is one the drop is not part of: as far
    // from it as two sounds of a beat lie apart, and with the sum falling
    // between them as [`DROP_DIP`] asks of two sounds, not a lumpy one.
    let others = (sounds.iter())
        .filter(|p| p.0 != drop.0 && p.0.abs_diff(drop.0) >= apart)
        .filter(|p| dip(p, &drop) <= DROP_DIP * p.1.min(drop.1))
        .map(|p| p.0)
        .collect();
    Some((drop.0, others))
}

/// Same-side beats either way of a beat that set where its side's beats
/// lie, for [`keep_sides_on_one_sound`]: about 10 s at 28,800 bph.
const SIDE_LINE_HALF: usize = 20;
/// Fewer same-side beats than this in a run, and the run is left as found.
const SIDE_LINE_MIN: usize = 9;
/// A gap in the beats found, in beats, that ends a run: the beats may have
/// jumped across it.
const SIDE_RUN_GAP: i64 = 4;
/// How far off its side's line a beat must be to have landed on another
/// sound, seconds. A watch's beats sit within a millisecond of their line
/// (see [`NO_WATCH_JITTER_FRACTION`]); a beat's sounds are a few ms apart.
pub(crate) const SIDE_SOUND_GAP_S: f64 = 0.003;

/// Put each beat back on the sound the rest of its side is on.
///
/// One side of a beat can have two sounds a few ms apart that both match
/// the template well; the track then lands on one on some beats and on the
/// other on the rest, a step of several ms in that side's timing. In a
/// fake-mic take of the Daytona at about 160° the Tock had a sound 6 ms
/// before its drop that outmatched the drop on 16% of beats, which put a
/// 1.9 ms line in the beat timing and swung 10 s rates by ±13 s/d. Within
/// each run of beats without a gap, each side's beats should lie along a
/// line to within tenths of a ms; a beat [`SIDE_SOUND_GAP_S`] or more off
/// the running median of its side's is moved to the best match within
/// [`BEAT_WINDOW_S`] of that line, when there is one at least
/// [`BEAT_WINDOW_FLOOR`] as good as the match it had. Most of a side's beats
/// decide which sound it is timed on, whichever came first.
fn keep_sides_on_one_sound(corr: &[f32], fs: f64, typical: f32, beats: &mut [Beat]) {
    let pre = PRE_S * fs;
    let g = BEAT_WINDOW_S * fs;
    let value = |t: f64| -> Option<f32> {
        let i = (t * fs - pre).round();
        (i >= 0.0 && (i as usize) < corr.len()).then(|| corr[i as usize])
    };
    let mut start = 0;
    while start < beats.len() {
        let mut end = start + 1;
        while end < beats.len() && beats[end].index - beats[end - 1].index <= SIDE_RUN_GAP {
            end += 1;
        }
        for side in 0..2 {
            let at: Vec<usize> = (start..end)
                .filter(|&k| beats[k].index.rem_euclid(2) == side)
                .collect();
            if at.len() < SIDE_LINE_MIN {
                continue;
            }
            let mut steps: Vec<f64> = at
                .windows(2)
                .map(|w| {
                    let (a, b) = (&beats[w[0]], &beats[w[1]]);
                    (b.time - a.time) / (b.index - a.index) as f64
                })
                .collect();
            let period = crate::dsp::median(&mut steps);
            let y: Vec<f64> = at
                .iter()
                .map(|&k| beats[k].time - beats[k].index as f64 * period)
                .collect();
            for (n, &k) in at.iter().enumerate() {
                let (lo, hi) = (
                    n.saturating_sub(SIDE_LINE_HALF),
                    (n + SIDE_LINE_HALF + 1).min(at.len()),
                );
                let mut near = y[lo..hi].to_vec();
                let line = crate::dsp::median(&mut near);
                let off = y[n] - line;
                if off.abs() < SIDE_SOUND_GAP_S {
                    continue;
                }
                let Some(v) = value(beats[k].time) else {
                    continue;
                };
                let due = (beats[k].time - off) * fs - pre;
                let (a, b) = ((due - g).max(1.0) as usize, (due + g) as usize);
                if b + 1 >= corr.len() {
                    continue;
                }
                let found = argmax(corr, a, b + 1)
                    .filter(|&(j, w)| j > a && j < b && w >= BEAT_WINDOW_FLOOR * v);
                if let Some((j, w)) = found {
                    beats[k].time = (parabolic(corr, j) + pre) / fs;
                    beats[k].quality = w / typical;
                }
            }
        }
        start = end;
    }
}

/// A step in the beats' timing of more than this, on both sides, is a
/// jump, seconds. Where listening stopped and started again the step is
/// anywhere up to half a beat (62.5 ms at 28,800), so 4 ms misses about one
/// hole in sixteen; the largest step both sides make together in a stored
/// take with no hole is 2.3 ms (the ETA 2824 in the holder), and the
/// crown-right Yacht-Master's suspend steps 8.5 ms.
pub const JUMP_S: f64 = 0.004;
/// Beats of each side, either side of a step, whose median timing is
/// compared.
const JUMP_SPAN: usize = 5;
/// Beats from before a chunk that [`jumps`] needs to see a jump at its
/// start.
pub const JUMP_CONTEXT: usize = 2 * JUMP_SPAN + 2;

/// Which of a pass's or chunk's `local` beats, at `off` seconds plus their
/// own times, the count runs on from: the first in `from..to` that is a
/// new beat, half a beat or more after the `last` beat kept. The last beat
/// kept, found again a little moved by the next window, is not a new one:
/// numbered on from, it would count that beat twice and call the next a
/// jump (#733). The one choice for a whole file and for live listening.
pub fn anchor_of(
    local: &[Beat],
    off: f64,
    from: f64,
    to: f64,
    last: Option<&Beat>,
    beat: f64,
) -> Option<usize> {
    local.iter().position(|b| {
        let t = b.time + off;
        t >= from && t < to && last.is_none_or(|l| t - l.time >= 0.5 * beat)
    })
}

/// The number of a beat at `t` seconds, counted on from the `last` beat
/// kept, `beat` seconds apart: the whole number of beats since (at least
/// one), and how far the count is off a whole number (0 for a take's
/// first beat, numbered 0). The one count for [`number_on`] and live's
/// beats taken by the timing.
pub fn count_on(t: f64, last: Option<&Beat>, beat: f64) -> (i64, f64) {
    match last {
        Some(last) => {
            let count = (t - last.time) / beat;
            let n = count.round().max(1.0);
            (last.index + n as i64, count - n)
        }
        None => (0, 0.0),
    }
}

/// A pass's or chunk's beats numbered on from the `last` beat kept, `beat`
/// seconds apart: `local[anchor]`, at `anchor_t` seconds, gets the whole
/// number of beats since (at least one), and the rest follow it. The first
/// beat of a take is numbered 0. Also how far the count is off a whole
/// number of beats (0 for a take's first beat), which says whether it is a
/// guess.
pub fn number_on(
    local: &[Beat],
    anchor: usize,
    anchor_t: f64,
    last: Option<&Beat>,
    beat: f64,
) -> (Vec<Beat>, f64) {
    let (anchor_index, off) = count_on(anchor_t, last, beat);
    let shift = anchor_index - local[anchor].index;
    let numbered = local
        .iter()
        .map(|b| Beat {
            index: b.index + shift,
            ..*b
        })
        .collect();
    (numbered, off)
}

/// How many beats [`number_after`] and [`numbered_peaks`] look through for
/// a good one to count from: over more, a watch far off its beat rate runs
/// off the count.
const COUNT_LOOK: usize = 10;

/// How far off a whole number of beats a beat may lie and still run on
/// the count: a quarter of a beat. Further off, the watch's phase moved
/// across a hole, or it isn't read at its own rate: live makes a jump
/// there, and the count isn't made from further back.
pub(crate) const ON_COUNT_BEATS: f64 = 0.25;

/// `local`, a pass's or chunk's beats `off` seconds in, numbered on from
/// those `kept` ([`number_on`]), the count made between good beats
/// ([`Beat::is_good`]): the last one kept and the first from
/// `local[anchor]` on, where both are within [`COUNT_LOOK`]. A peak of
/// noise kept in the place of a side not heard can sit near the middle
/// between two beats, and a count made on it is one off, so the side still
/// heard changed its name (#4228). With no good beat near, or off the count
/// ([`ON_COUNT_BEATS`]), it is made between the last beat kept and the
/// anchor. The one numbering for a whole file and for live listening.
pub fn number_after(
    local: &[Beat],
    off: f64,
    anchor: usize,
    kept: &[Beat],
    beat: f64,
) -> (Vec<Beat>, f64) {
    let last = kept.iter().rev().take(COUNT_LOOK).find(|b| b.is_good());
    let mut good = local[anchor..].iter().take(COUNT_LOOK);
    if let (Some(last), Some(p)) = (last, good.position(Beat::is_good)) {
        let at = anchor + p;
        let (numbered, count_off) = number_on(local, at, local[at].time + off, Some(last), beat);
        if count_off.abs() <= ON_COUNT_BEATS {
            return (numbered, count_off);
        }
    }
    number_on(local, anchor, local[anchor].time + off, kept.last(), beat)
}

/// Positions `p` in `beats` where the timing of both sides steps by more
/// than [`JUMP_S`], and by about the same: where listening stopped and
/// started again, so the watch's phase moved on. Each side's step is the
/// median offset of its next `JUMP_SPAN` beats from where the typical
/// intervals put them, against that of its last five; a stray beat moves
/// neither median. A tracker moving from one sound of a beat to another
/// (a few milliseconds, on one side) is not a jump: the other side stays.
/// `before` are the beats just before `beats[0]` (same time base), so a
/// jump at or just before the first of `beats` is found too: as position
/// 0, when `before` runs too near its end to have seen it.
pub fn jumps(beats: &[Beat], before: &[Beat]) -> Vec<usize> {
    let all: Vec<Beat> = before.iter().chain(beats).copied().collect();
    let n = before.len();
    let mut out: Vec<usize> = jumps_in(&all)
        .into_iter()
        .filter(|&p| p + 2 * JUMP_SPAN >= n)
        .map(|p| p.saturating_sub(n))
        .collect();
    out.dedup();
    out
}

/// A good beat ([`Beat::is_good`]) has a [`Beat::quality`] better than
/// this.
pub const JUMP_QUALITY: f32 = 0.4;

/// [`jumps`] on the good beats alone ([`Beat::is_good`]), the
/// one jump search for a whole file and for live listening alike. Where
/// the sound was lost for a moment (a dropout in the audio), the tracker
/// follows noise for a few seconds until it finds the beats again; those
/// noise beats would hide the step from the beats either side of it, and
/// the count across such a stretch is a guess that swaps Tick and Tock
/// half the time. Positions are in `beats`; `before` may hold noise beats
/// too (see [`good_tail`]).
pub fn jumps_among_good(beats: &[Beat], before: &[Beat]) -> Vec<usize> {
    let at: Vec<usize> = (0..beats.len()).filter(|&k| beats[k].is_good()).collect();
    let found: Vec<Beat> = at.iter().map(|&k| beats[k]).collect();
    let before: Vec<Beat> = before.iter().copied().filter(Beat::is_good).collect();
    jumps(&found, &before).into_iter().map(|p| at[p]).collect()
}

/// The watch's last beat, seconds: the end of the latest run of good beats
/// ([`Beat::is_good`]) as long as a piece the timing fit keeps
/// ([`crate::timing::spans_piece`]), with no pause between them
/// ([`crate::clean::paused`]). Good beats only, so a quiet stand's hiss,
/// whose beats are poor, can't bridge a pause, and a stray good beat in
/// it is a run too short to count. Nor do a run's last good beats after a
/// gap no reading fits across ([`crate::clean::count_unsure`]) end it when
/// they are fewer than [`RETURN_MIN_BEATS`], as a tick of another watch
/// put on is: a reading ending there would hold them alone (#3859).
/// `None` when no run is that long. The one rule for where a stopped
/// take's readings end (Norm on #2081).
pub fn last_watch_beat_s(beats: &[Beat]) -> Option<f64> {
    let mut good = beats.iter().rev().filter(|b| b.is_good());
    let mut end = good.next()?;
    let (mut start, mut count) = (end, 0);
    for b in good {
        count += 1;
        let stray = count < RETURN_MIN_BEATS && crate::clean::count_unsure(b, start);
        if stray || crate::clean::paused(b, start) {
            (end, count) = (b, 0);
        } else if crate::timing::spans_piece(b, end) {
            return Some(end.time);
        }
        start = b;
    }
    crate::timing::spans_piece(start, end).then_some(end.time)
}

/// The fewest good beats in a run, with no pause between them, that ends a
/// stopped take's strip ([`last_strip_beat_s`]): two of each side, so a
/// stray good beat or two in hiss never moves it (Norm on #2869).
pub const RETURN_MIN_BEATS: usize = 4;

/// Where a stopped or opened take's strip ends, seconds: the watch's last
/// beat ([`last_watch_beat_s`], where its readings end) or, if later, the
/// end of the latest run of good beats ([`Beat::is_good`]) with no pause
/// between them ([`crate::clean::paused`]) holding at least
/// [`RETURN_MIN_BEATS`], so a return after a dropout too short for that
/// rule still shows (#2861). The silence after a run-down's last beat
/// holds no such run (#2845). `None` when there is no watch's last beat.
pub fn last_strip_beat_s(beats: &[Beat]) -> Option<f64> {
    let watch = last_watch_beat_s(beats)?;
    let mut good = beats.iter().rev().filter(|b| b.is_good());
    let Some(mut later) = good.next() else {
        return Some(watch);
    };
    let (mut end, mut count) = (later, 1);
    for b in good {
        if count >= RETURN_MIN_BEATS || b.time <= watch {
            break;
        }
        if crate::clean::paused(b, later) {
            (end, count) = (b, 1);
        } else {
            count += 1;
        }
        later = b;
    }
    Some(if count >= RETURN_MIN_BEATS {
        end.time.max(watch)
    } else {
        watch
    })
}

/// How long the watch was heard in `beats`, seconds: the runs of good
/// beats ([`Beat::is_good`]) with no pause between them, each as long as a
/// piece the fit keeps, summed; the runs [`last_watch_beat_s`] counts. At
/// a pause Auto keeps the rate that heard the most of them (#2142).
pub fn watch_heard_s(beats: &[Beat]) -> f64 {
    let mut good = beats.iter().filter(|b| b.is_good());
    let Some(first) = good.next() else {
        return 0.0;
    };
    let (mut start, mut end, mut sum) = (first, first, 0.0);
    let run = |a: &Beat, b: &Beat| {
        if crate::timing::spans_piece(a, b) {
            b.time - a.time
        } else {
            0.0
        }
    };
    for b in good {
        if crate::clean::paused(end, b) {
            sum += run(start, end);
            start = b;
        }
        end = b;
    }
    sum + run(start, end)
}

/// Beats kept so far that the jump search looks back through for the good
/// beats before a jump ([`good_tail`]): about four minutes at 28,800 bph,
/// longer than the tracker follows noise after a dropout. The one reach for
/// a whole file and for live listening alike, so both find the same jumps
/// after a long stretch of noise.
pub const JUMP_LOOK_BACK: usize = 2000;

/// The last `n` good beats of `beats` ([`Beat::is_good`]) with
/// the noise beats among them, looking back at most [`JUMP_LOOK_BACK`]
/// beats: the stretch [`jumps_among_good`] reads.
pub fn good_tail(beats: &[Beat], n: usize) -> &[Beat] {
    let back = &beats[beats.len().saturating_sub(JUMP_LOOK_BACK)..];
    &back[good_tail_start(back, n)..]
}

/// Where in `beats` the last `n` good beats ([`Beat::is_good`])
/// begin, or 0 when there are fewer: the stretch [`jumps_among_good`] reads.
pub fn good_tail_start(beats: &[Beat], n: usize) -> usize {
    beats
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, b)| b.is_good())
        .nth(n.saturating_sub(1))
        .filter(|_| n > 0)
        .map_or(0, |(k, _)| k)
}

fn jumps_in(beats: &[Beat]) -> Vec<usize> {
    // The typical interval after an even beat and after an odd one: they
    // differ by twice the beat error.
    let mut after = [Vec::new(), Vec::new()];
    for p in beats.windows(2) {
        if p[1].index == p[0].index + 1 {
            after[p[0].index.rem_euclid(2) as usize].push(p[1].time - p[0].time);
        }
    }
    if after.iter().any(|v| v.len() < MIN_SIDE_BEATS) {
        return Vec::new();
    }
    let med = |v: &mut Vec<f64>| crate::dsp::upper_median(v);
    let step = [med(&mut after[0]), med(&mut after[1])];
    // Beats that scatter like noise (an empty stand) have no timing to
    // jump from: the median interval's spread must be under a quarter of a
    // jump, where a watch's is a tenth of a millisecond or two.
    let mut spread: Vec<f64> = (0..2)
        .flat_map(|s| after[s].iter().map(move |v| (v - step[s]).abs()))
        .collect();
    if med(&mut spread) > 0.25 * JUMP_S {
        return Vec::new();
    }
    // Where beat `b` is due, counted on from beat `a`.
    let due = |a: &Beat, b: &Beat| -> f64 {
        let n = b.index - a.index;
        let first = a.index.rem_euclid(2) as usize;
        let (n_first, n_other) = ((n + 1) / 2, n / 2);
        a.time + n_first as f64 * step[first] + n_other as f64 * step[1 - first]
    };
    let origin = &beats[0];
    let off: Vec<f64> = beats.iter().map(|b| b.time - due(origin, b)).collect();
    let side = |p: usize| beats[p].index.rem_euclid(2);
    // The median offset of the first `JUMP_SPAN` beats of side `s` from
    // position `p` on (forward) or before it (back), and whether the middle
    // three sit within half a jump of one another: beats scattered wider
    // than that (no watch, or a side moving between two of its sounds) say
    // little, while one stray beat does not stop a jump being seen.
    let spread = |p: usize, s: i64, forward: bool| -> Option<(f64, bool)> {
        let mut v: Vec<f64> = if forward {
            (p..off.len())
                .filter(|&q| side(q) == s)
                .take(JUMP_SPAN)
                .map(|q| off[q])
                .collect()
        } else {
            (0..p)
                .rev()
                .filter(|&q| side(q) == s)
                .take(JUMP_SPAN)
                .map(|q| off[q])
                .collect()
        };
        if v.len() < JUMP_SPAN {
            return None;
        }
        let m = med(&mut v);
        Some((m, v[JUMP_SPAN - 2] - v[1] <= 0.5 * JUMP_S))
    };
    // Both sides' steps at `p`, when both sides have the beats to tell:
    // at most one of the four stretches (each side, before and after) may
    // scatter. Where the watch stumbles, one side can scatter for a while
    // before a step while the other keeps time; its median still shows
    // the step, and the other side must step the same. Noise over both
    // sides (a knock of the stand) scatters two or more, and says nothing.
    let steps = |p: usize| -> Option<(f64, f64)> {
        let mut loose = 0;
        let mut at = |s: i64| -> Option<f64> {
            let (fore, fore_tight) = spread(p, s, true)?;
            let (back, back_tight) = if p == 0 {
                (0.0, true)
            } else {
                spread(p, s, false)?
            };
            loose += usize::from(!fore_tight) + usize::from(!back_tight);
            Some(fore - back)
        };
        let st = (at(0)?, at(1)?);
        (loose <= 1).then_some(st)
    };
    let jumped = |(a, b): (f64, f64)| {
        a.abs() > JUMP_S && b.abs() > JUMP_S && (a - b).abs() <= 0.5 * a.abs().max(b.abs())
    };
    let size = |p: usize| steps(p).map_or(0.0, |(a, b)| 0.5 * (a + b).abs());
    let mut out = Vec::new();
    let mut p = 1;
    while p < off.len() {
        if steps(p).is_some_and(jumped) {
            // The step shows at several positions near it: take the
            // largest, then look on past it.
            let best = (p..(p + 2 * JUMP_SPAN).min(off.len()))
                .filter(|&q| steps(q).is_some_and(jumped))
                .max_by(|&x, &y| size(x).total_cmp(&size(y)))
                .unwrap_or(p);
            // The jump is at the first beat from which the next few all sit
            // nearer the timing after it than the timing before it.
            let lo = best.saturating_sub(2 * JUMP_SPAN).max(1);
            let hi = (best + 2 * JUMP_SPAN).min(off.len() - 1);
            let level = |q: usize, forward: bool| spread(best, side(q), forward).map(|x| x.0);
            let after_it = |q: usize| match (level(q, false), level(q, true)) {
                (Some(back), Some(fore)) => (off[q] - fore).abs() < (off[q] - back).abs(),
                _ => false,
            };
            let best = (lo..=hi)
                .find(|&q| (q..(q + JUMP_SPAN).min(off.len())).all(after_it))
                .unwrap_or(best);
            out.push(best);
            // Put back the whole way, `best + 2 * JUMP_SPAN` is `p` again:
            // go on from the next place, or the search never ends.
            p = (best + 2 * JUMP_SPAN).max(p + 1);
        } else {
            p += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a stretch whose typical beat isn't good is graded by its own, at
    /// a read's start and its end, and up to where it ends: the beats of a
    /// louder one beside it, and of one that is quieter yet good, keep their
    /// grade to the bit (#2921).
    #[test]
    fn only_a_stretch_too_quiet_to_be_good_is_graded_by_its_own() {
        let was = |i: i64| [0.3, 1.0, 1.0, 0.6, 0.6, 0.3][i as usize / 100];
        let beat = |i| Beat {
            index: i,
            time: i as f64 * 0.125,
            quality: was(i),
        };
        let mut beats: Vec<Beat> = (0..600).map(beat).collect();
        grade_quiet_stretches(&mut beats, 0.125);
        for b in &beats {
            let of_own = b.index < 100 || b.index > 500;
            let due = if of_own { 1.0 } else { was(b.index) };
            assert_eq!(b.quality, due, "{}", b.index);
        }
    }

    /// A read's typical peak: the median, and on after a lock the lower of
    /// it and the mean of the two sides' medians, so no beat is graded
    /// lower there; a read of one side only takes its median in both
    /// (Norm 268 on #4031).
    #[test]
    fn a_reads_typical_peak_weighs_its_two_sides_after_a_lock() {
        let typical = |peaks: &[(i64, f32)]| {
            let beat = |&(index, quality): &(i64, f32)| Beat {
                index,
                time: index as f64 / 6.0,
                quality,
            };
            let beats: Vec<Beat> = peaks.iter().map(beat).collect();
            [true, false].map(|locked| typical_peak(&beats, 1.0 / 6.0, locked))
        };
        // Nine beats by turns, `a` first, then `b`.
        let turns = |a: f32, b: f32| -> Vec<(i64, f32)> {
            (0..9)
                .map(|k| (k, if k % 2 == 0 { a } else { b }))
                .collect()
        };
        assert_eq!(typical(&turns(4.0, 1.0)), [2.5, 4.0]);
        assert_eq!(typical(&turns(1.0, 4.0)), [1.0, 1.0]);
        assert_eq!(typical(&[(1, 1.0), (3, 2.0), (5, 4.0)]), [2.0, 2.0]);
        assert_eq!(typical(&turns(0.0, 0.0)), [f32::MIN_POSITIVE; 2]);
        // Too few of a side's beats to tell whether it keeps time.
        assert_eq!(typical(&turns(4.0, 1.0)[..7]), [4.0, 4.0]);
    }

    /// A side that doesn't keep time is noise, as every other beat of a lock
    /// at twice the watch's rate is, and lowers no typical peak: a watch's
    /// quiet side does, at the same height, off the set rate too.
    #[test]
    fn noise_between_the_beats_is_no_quiet_side() {
        // The quiet side up to `off` seconds off its time, at random, with
        // every third of its beats missed, the watch 300 s/d fast.
        let typical = |off: f64| {
            let mut rng = crate::synth::Rng::new(7);
            let beats: Vec<Beat> = (0..36)
                .filter(|k| k % 6 != 5)
                .map(|k| {
                    let quiet = k % 2 == 1;
                    let late = if quiet {
                        off * (2.0 * rng.next_f64() - 1.0)
                    } else {
                        0.0
                    };
                    Beat {
                        index: k as i64,
                        time: k as f64 / 6.0 * (1.0 - 300.0 / 86_400.0) + late,
                        quality: if quiet { 1.0 } else { 3.0 + (k % 4) as f32 },
                    }
                })
                .chain([36, 38].map(|k| Beat {
                    index: k,
                    time: k as f64 / 6.0 * (1.0 - 300.0 / 86_400.0),
                    quality: 4.0,
                }))
                .collect();
            typical_peak(&beats, 1.0 / 6.0, true)
        };
        let heard = typical(0.001);
        let noise = typical(0.03);
        assert!(heard < noise, "{heard} heard, {noise} noise");
    }

    /// The watch's last beat is the end of the latest run of good beats
    /// long enough to keep: stray beats after it, a short run, a gap and a
    /// poor beat don't move it (#2081).
    #[test]
    fn the_watchs_last_beat_ends_the_latest_long_run_of_good_beats() {
        let run = |from: f64, to: f64, step: f64| {
            let n = ((to - from) / step).round() as i64;
            (0..=n).map(move |k| from + k as f64 * step)
        };
        let at = |times: Vec<f64>| -> Vec<Beat> {
            times
                .into_iter()
                .enumerate()
                .map(|(k, time)| Beat {
                    index: k as i64,
                    time,
                    quality: 1.0,
                })
                .collect()
        };
        let watch: Vec<f64> = run(0.0, 30.0, 0.125).collect();
        assert_eq!(last_watch_beat_s(&at(watch.clone())), Some(30.0));
        // Stray beats in the hiss after it, each a run too short to count.
        let mut stray = watch.clone();
        stray.extend([33.0, 37.5, 37.9, 46.97]);
        assert_eq!(last_watch_beat_s(&at(stray)), Some(30.0));
        // A poor beat after the run is not a beat of it.
        let mut poor = at(watch.clone());
        poor.push(Beat {
            index: 999,
            time: 30.125,
            quality: 0.0,
        });
        assert_eq!(last_watch_beat_s(&poor), Some(30.0));
        // A run just under MIN_PIECE_S after a gap doesn't count; the one
        // before it does. Exactly MIN_PIECE_S long does.
        let mut short: Vec<f64> = run(0.0, 20.0, 0.125).collect();
        short.extend(run(23.0, 32.875, 0.125));
        assert_eq!(last_watch_beat_s(&at(short)), Some(20.0));
        let mut long: Vec<f64> = run(0.0, 20.0, 0.125).collect();
        long.extend(run(23.0, 33.0, 0.125));
        assert_eq!(last_watch_beat_s(&at(long)), Some(33.0));
        // A gap of exactly GAP_S keeps the run whole.
        let mut joined: Vec<f64> = run(0.0, 6.0, 0.125).collect();
        joined.extend(run(8.0, 12.0, 0.125));
        assert_eq!(last_watch_beat_s(&at(joined)), Some(12.0));
        // After a gap over COUNT_GAP_S, too short for a pause, fewer than
        // RETURN_MIN_BEATS beats are strays; that many end the run (#3859).
        let after = |gap: f64, beats: usize| {
            let mut times = watch.clone();
            times.extend((0..beats).map(|k| 30.0 + gap + k as f64 * 0.125));
            last_watch_beat_s(&at(times))
        };
        assert_eq!(after(1.0, 1), Some(31.0), "a gap of exactly COUNT_GAP_S");
        assert_eq!(after(1.001, 1), Some(30.0));
        assert_eq!(after(2.0, 3), Some(30.0));
        assert_eq!(after(2.0, 4), Some(32.375));
        // Strays each a gap after the last, and a run left too short.
        let mut strays = watch.clone();
        strays.extend([31.5, 33.0, 34.5]);
        assert_eq!(last_watch_beat_s(&at(strays)), Some(30.0));
        // Each bunch of strays is counted on its own: one, then three.
        let mut bunches = watch.clone();
        bunches.extend([31.5, 33.0, 33.125, 33.25]);
        assert_eq!(last_watch_beat_s(&at(bunches)), Some(30.0));
        let mut left: Vec<f64> = run(0.0, 9.0, 0.125).collect();
        left.push(10.5);
        assert_eq!(last_watch_beat_s(&at(left)), None);
        // No run long enough, or no beats.
        assert_eq!(last_watch_beat_s(&at(run(0.0, 9.0, 0.125).collect())), None);
        assert_eq!(last_watch_beat_s(&[]), None);
    }

    /// A stopped take's strip ends at the watch's last beat, or at a later
    /// run of at least RETURN_MIN_BEATS good beats with no pause: a lone
    /// good beat or three after a pause don't move it, four do (#2861).
    #[test]
    fn the_strips_end_takes_a_return_of_four_good_beats() {
        let beat = |time: f64| Beat {
            index: 0,
            time,
            quality: 1.0,
        };
        let watch: Vec<Beat> = (0..=240).map(|k| beat(f64::from(k) * 0.125)).collect();
        let with = |after: &[f64]| -> Vec<Beat> {
            let mut b = watch.clone();
            b.extend(after.iter().map(|&t| beat(t)));
            b
        };
        assert_eq!(last_strip_beat_s(&watch), Some(30.0));
        assert_eq!(last_strip_beat_s(&with(&[35.0])), Some(30.0));
        assert_eq!(last_strip_beat_s(&with(&[35.0, 35.125, 35.25])), Some(30.0));
        let four = with(&[35.0, 35.125, 35.25, 35.375]);
        assert_eq!(last_strip_beat_s(&four), Some(35.375));
        // A run of four, then a lone stray after a pause: the run's end.
        let mut stray = four.clone();
        stray.push(beat(40.0));
        assert_eq!(last_strip_beat_s(&stray), Some(35.375));
        // A poor beat is not one of the four.
        let mut poor = with(&[35.0, 35.125, 35.25]);
        poor.push(Beat {
            index: 0,
            time: 35.375,
            quality: 0.0,
        });
        assert_eq!(last_strip_beat_s(&poor), Some(30.0));
        assert_eq!(last_strip_beat_s(&[]), None);
    }

    /// Where no beat's window fits in the sound, or there are no beats,
    /// there is no template: None, not a template of NaN, and `detect`
    /// finds no beats with an empty template (#1210).
    #[test]
    fn no_window_that_fits_gives_no_template() {
        let fs = 8000.0;
        let short = vec![0.5f32; ((PRE_S + POST_S) * fs) as usize - 1];
        let at = [PRE_S];
        assert_eq!(median_template(&short, fs, &at), None);
        assert_eq!(median_window(&short, fs, &at, PRE_S, PRE_S), None);
        assert_eq!(trimmed_template(&short, fs, &at), None);
        assert_eq!(trimmed_template_from(&short, fs, &at, PRE_S), None);
        let long = vec![0.5f32; 8000];
        assert_eq!(median_template(&long, fs, &[]), None);
        let one = median_template(&long, fs, &[0.5]).expect("one window fits");
        assert_eq!(one.len(), ((PRE_S + POST_S) * fs).round() as usize);
        assert!(one.iter().all(|v| v.is_finite()));
        for env in [short, vec![0.0f32; 1]] {
            let (beats, template) = detect(&env, fs, 28_800);
            assert!(beats.is_empty() && template.is_empty(), "{}", env.len());
        }
    }

    /// An envelope at `fs` with a beat at each of `bph`'s beats from 50 ms
    /// on, every other one `be_ms` late, each a 5 ms fall from `amp`.
    fn beats_env(fs: f64, secs: f64, rates: &[(u32, f64, f32)]) -> Vec<f32> {
        let mut env = vec![0.0f32; (secs * fs) as usize];
        for &(bph, be_ms, amp) in rates {
            let beat = 3600.0 / f64::from(bph);
            for k in 0.. {
                let late = if k % 2 == 1 { be_ms / 1000.0 } else { 0.0 };
                let i = ((0.05 + k as f64 * beat + late) * fs) as usize;
                if i + 40 >= env.len() {
                    break;
                }
                for d in 0..40 {
                    env[i + d] += amp * (-(d as f32) / 8.0).exp();
                }
            }
        }
        env
    }

    /// A beat error splits the beat into two intervals, a tick to a tock
    /// and back, so the single beat's lag scores low and half the rate's
    /// scores high. The rate is the fastest the split intervals support
    /// when every other they support divides it: a 28,800 watch 3 to 9 ms
    /// out of beat still guesses 28,800, not 14,400 (#1417).
    #[test]
    fn a_watch_out_of_beat_keeps_its_rate() {
        let fs = 8000.0;
        for bph in [17_280, 28_800, 36_000, 43_200, 72_000] {
            for be_ms in [3.0, 6.0, 9.0] {
                let env = beats_env(fs, 12.0, &[(bph, be_ms, 1.0)]);
                assert_eq!(guess_bph(&env, fs), bph, "{bph} bph, {be_ms} ms");
            }
        }
        for bph in [18_000, 19_800, 21_600, 25_200] {
            let env = beats_env(fs, 12.0, &[(bph, 9.0, 1.0)]);
            assert_eq!(guess_bph(&env, fs), bph, "{bph} bph, 9 ms");
        }
    }

    /// Two watches heard at once: no one rate's split intervals hold both,
    /// so the guess is the fastest rate whose own beat lag scores, one of
    /// the two, and never a rate neither beats at. The lag's slack is a
    /// fraction of the lag (#1417): a slack wide enough to take in every
    /// lag would score every rate alike and guess 72,000.
    #[test]
    fn two_watches_at_once_guess_one_of_their_rates() {
        let fs = 8000.0;
        for (a, b, want) in [
            (21_600, 28_800, 28_800),
            (19_800, 28_800, 28_800),
            (21_600, 36_000, 36_000),
            (18_000, 25_200, 25_200),
        ] {
            let env = beats_env(fs, 12.0, &[(a, 0.0, 1.0), (b, 0.0, 1.0)]);
            assert_eq!(guess_bph(&env, fs), want, "{a} and {b}");
        }
    }

    /// Sound with no beat energy at any rate guesses no rate of its own:
    /// every rate scores 0 in digital silence, and the fastest (72,000)
    /// must not win on that (#476).
    #[test]
    fn digital_silence_guesses_the_default_rate() {
        let fs = 48_000.0;
        assert_eq!(guess_bph(&vec![0.0; (12.0 * fs) as usize], fs), 28_800);
        assert_eq!(sound_onset(&vec![0.0; (12.0 * fs) as usize], fs), None);
    }

    /// A digital silence in the 10 s a rate is guessed over, a dropout,
    /// is left out: the stretch after it is guessed over, or the one
    /// before where the sound after is shorter. Over the silence a 28,800
    /// watch guessed 72,000 (#2830), for dropouts of 0.2 s too (Norm 147).
    /// Where no stretch is 10 s long, the longest is taken: zeros from
    /// 0.3 to 11 s leave 0.3 s before and 9 s after (Vernon 187).
    #[test]
    fn a_dropout_in_the_guessed_span_is_left_out() {
        let fs = 48_000.0;
        let at = |t: f64| (t * fs) as usize;
        let e = crate::dsp::EnvelopeConfig::default();
        for bph in [18_000, 21_600, 28_800, 36_000] {
            let c = crate::synth::SynthConfig {
                duration_s: 20.0,
                bph,
                snr_db: 20.0,
                ..Default::default()
            };
            let x = crate::synth::generate(&c, |_| 280.0, |_| 0.0).samples;
            for (a, b) in [
                (3.0, 5.0),
                (1.0, 2.5),
                (8.0, 9.5),
                (6.0, 20.0),
                (3.0, 3.2),
                (3.0, 3.5),
                (0.3, 2.0),
                (0.3, 11.0),
            ] {
                let mut x = x.clone();
                x[at(a)..at(b)].fill(0.0);
                let env = crate::dsp::envelope(&x, fs, &e);
                assert_eq!(guess_bph(&env, fs), bph, "{bph} bph, zeros {a} to {b} s");
            }
        }
    }

    /// A watch set down on the stand fades in: its level, the noise's
    /// with it, rises from silence over its first 0.5 to 2 s. Taken off as
    /// one mean over the 10 s, that rise outweighed the beats at short lags
    /// and every rate here guessed 72,000 at 16 dB (Norm 147 on #2937).
    /// The level is taken off over [`GUESS_LEVEL_S`], so each guesses its
    /// own rate, as it does with no fade; at 12 dB too, where a longer
    /// span did not.
    #[test]
    fn a_watch_fading_in_guesses_its_own_rate() {
        let fs = 48_000.0;
        let e = crate::dsp::EnvelopeConfig::default();
        for bph in [18_000, 21_600, 28_800, 36_000] {
            let c = crate::synth::SynthConfig {
                duration_s: 24.0,
                bph,
                snr_db: 16.0,
                ..Default::default()
            };
            let x = crate::synth::generate(&c, |_| 280.0, |_| 0.0).samples;
            for ramp_s in [0.0, 0.5, 1.0, 2.0] {
                let mut x = x.clone();
                if ramp_s > 0.0 {
                    for (i, v) in x.iter_mut().enumerate() {
                        *v *= (i as f64 / fs / ramp_s).min(1.0) as f32;
                    }
                }
                let env = crate::dsp::envelope(&x, fs, &e);
                assert_eq!(guess_bph(&env, fs), bph, "{bph} bph, {ramp_s} s fade");
            }
        }
        // In a quieter room, 12 dB, a span of 0.5 s in place of one beat
        // of the slowest standard rate guessed 72,000 for these (Vernon
        // 199 on #2960).
        for bph in [14_400, 17_280, 18_000] {
            let c = crate::synth::SynthConfig {
                duration_s: 24.0,
                bph,
                snr_db: 12.0,
                ..Default::default()
            };
            let mut x = crate::synth::generate(&c, |_| 280.0, |_| 0.0).samples;
            for (i, v) in x.iter_mut().enumerate() {
                *v *= (i as f64 / fs / 0.5).min(1.0) as f32;
            }
            let env = crate::dsp::envelope(&x, fs, &e);
            assert_eq!(guess_bph(&env, fs), bph, "{bph} bph, 12 dB, 0.5 s fade");
        }
    }

    /// A low noise before the watch is placed, the first 4 s at 3% of
    /// its level, holds no beat, and the guess looks from where the watch
    /// starts ([`sound_onset`], #476). From the start of the sound it
    /// guessed 72,000 (Vernon 187 on #2926).
    #[test]
    fn the_guess_looks_from_where_the_watch_starts() {
        let fs = 48_000.0;
        let e = crate::dsp::EnvelopeConfig::default();
        for bph in [18_000, 21_600, 28_800] {
            let c = crate::synth::SynthConfig {
                duration_s: 24.0,
                bph,
                snr_db: 20.0,
                ..Default::default()
            };
            let mut x = crate::synth::generate(&c, |_| 280.0, |_| 0.0).samples;
            x[..(4.0 * fs) as usize].iter_mut().for_each(|v| *v *= 0.03);
            let env = crate::dsp::envelope(&x, fs, &e);
            assert_eq!(guess_bph(&env, fs), bph, "{bph} bph");
        }
    }

    /// The loud stretches' level is core's 90th percentile of the 1 s
    /// stretches' peaks ([`crate::dsp::quantile_f32`], #512): one lone
    /// click louder than the rest does not set it, so a steady watch heard
    /// from the start starts there.
    #[test]
    fn a_lone_click_does_not_set_the_onset_level() {
        let fs = 100.0;
        let mut env = vec![0.2_f32; 1000];
        env[950] = 1.0;
        // Peaks: nine of 0.2 and one of 1.0. The 90th percentile is 0.28,
        // and every stretch reaches a quarter of it.
        assert_eq!(sound_onset(&env, fs), Some(0));
        // Quiet before the watch is still passed over.
        env[..300].fill(0.01);
        assert_eq!(sound_onset(&env, fs), Some(300));
    }

    /// Digital silence that ends inside a stretch is passed over to its
    /// last zero, not only to the stretch's start (#2836): the read starts
    /// where the sound does.
    #[test]
    fn the_onset_skips_the_zeros_a_stretch_opens_on() {
        let fs = 100.0;
        let mut env = vec![0.2_f32; 1000];
        env[..250].fill(0.0);
        assert_eq!(sound_onset(&env, fs), Some(250));
        // A low noise, under a quarter of the loud level, before the
        // zeros' end is passed over to [`ONSET_LEAD_S`] (0.1 s, 10
        // samples) before the first loud point (#2881).
        env[200..250].fill(0.01);
        assert_eq!(sound_onset(&env, fs), Some(240));
        // Zeros after a low noise, not from the file's start, are passed
        // over too (Trevor 231's mutant).
        env[..100].fill(0.01);
        env[100..250].fill(0.0);
        assert_eq!(sound_onset(&env, fs), Some(250));
    }

    /// A low noise that ends inside the first loud stretch is passed over
    /// to [`ONSET_LEAD_S`] before the first point that reaches a quarter of
    /// the loud level, not only to the stretch's start (#2881), and never
    /// back into an earlier stretch. A noise as loud as that starts it.
    #[test]
    fn the_onset_is_just_before_the_first_loud_point() {
        let fs = 100.0;
        let mut env = vec![0.04_f32; 1000];
        for k in (240..1000).step_by(12) {
            env[k] = 0.2;
        }
        // The loud level is 0.2 and a quarter of it 0.05: the noise of
        // 0.04 is under it, and the first beat at 240 reaches it. The read
        // starts 0.1 s (10 samples) before.
        assert_eq!(sound_onset(&env, fs), Some(230));
        env[130] = 0.05;
        assert_eq!(sound_onset(&env, fs), Some(120));
        // Not back past the start of the stretch the loud point is in.
        env[130] = 0.04;
        env[105] = 0.05;
        assert_eq!(sound_onset(&env, fs), Some(100));
    }

    /// Beats of a watch with 0.5 ms beat error and 0.1 ms of scatter, with
    /// `shift(k, even)` added to beat `k`'s time.
    fn ticking(n: i64, shift: impl Fn(i64, bool) -> f64) -> Vec<Beat> {
        let mut rng = crate::synth::Rng::new(7);
        (0..n)
            .map(|k| {
                let even = k % 2 == 0;
                let be = if even { 0.0 } else { 0.0005 };
                Beat {
                    index: k,
                    time: 0.05 + k as f64 * 0.125 + be + 1e-4 * rng.normal() + shift(k, even),
                    quality: 1.0,
                }
            })
            .collect()
    }

    #[test]
    fn a_hole_in_the_sound_is_a_jump() {
        // From beat 200 on both sides land 30 ms later.
        let b = ticking(400, |k, _| if k >= 200 { 0.030 } else { 0.0 });
        assert_eq!(jumps(&b, &[]), vec![200]);
        // And seen from the beats before a chunk's first beat, when the
        // jump is at that beat or just before it.
        assert_eq!(jumps(&b[200..], &b[188..200]), vec![0]);
        assert_eq!(jumps(&b[203..], &b[191..203]), vec![0]);
    }

    #[test]
    fn noise_beats_around_a_jump_do_not_hide_it() {
        // From beat 200 on both sides land 30 ms later, and the 24 beats
        // before it are noise the tracker followed: badly matched, anywhere.
        let mut b = ticking(400, |k, _| if k >= 200 { 0.030 } else { 0.0 });
        for (n, x) in b[176..200].iter_mut().enumerate() {
            x.quality = 0.05;
            x.time += 0.04 * rng_normal(n as i64);
        }
        assert!(jumps(&b, &[]).is_empty(), "hidden among all the beats");
        assert_eq!(jumps_among_good(&b, &[]), vec![200]);
        // Seen from a chunk starting at the jump, with the noise before it.
        let from = good_tail_start(&b[..200], JUMP_CONTEXT);
        assert_eq!(from, 200 - 24 - JUMP_CONTEXT);
        assert_eq!(jumps_among_good(&b[200..], &b[from..200]), vec![0]);
    }

    #[test]
    fn a_good_beat_is_better_than_jump_quality() {
        let at = |quality| Beat {
            index: 0,
            time: 0.0,
            quality,
        };
        assert!(!at(JUMP_QUALITY).is_good());
        assert!(at(JUMP_QUALITY + 0.01).is_good());
        assert!(!at(0.0).is_good());
    }

    #[test]
    fn a_jump_after_long_noise_is_seen_by_file_and_live_alike() {
        // From beat 1700 on both sides land 30 ms later, and the 300 beats
        // before it (about 40 s) are noise: longer than one pass of live
        // listening's good beats.
        let mut b = ticking(1800, |k, _| if k >= 1700 { 0.030 } else { 0.0 });
        for (n, x) in b[1400..1700].iter_mut().enumerate() {
            x.quality = 0.05;
            x.time += 0.04 * rng_normal(n as i64);
        }
        // A whole file's chunk starting at the jump, and live listening's
        // pass over its latest beats, reach the same good beats.
        let before = good_tail(&b[..1700], JUMP_CONTEXT);
        assert_eq!(jumps_among_good(&b[1700..], before), vec![0]);
        // (Live, on a pass 40 beats after the jump; the 152 beats it used
        // to reach back hold no good beats from before it.)
        let tail = good_tail(&b[..1740], 4 * MIN_SIDE_BEATS + JUMP_CONTEXT);
        assert!(b[1740 - 152..1700].iter().all(|x| !x.is_good()));
        let at: Vec<f64> = jumps_among_good(tail, &[])
            .into_iter()
            .map(|p| tail[p].time)
            .collect();
        assert_eq!(at, vec![b[1700].time]);
        // Noise longer than the reach leaves no good beats in sight.
        let mut far = ticking(2600, |k, _| if k >= 2500 { 0.030 } else { 0.0 });
        for (n, x) in far[200..2500].iter_mut().enumerate() {
            x.quality = 0.05;
            x.time += 0.04 * rng_normal(n as i64);
        }
        let before = good_tail(&far[..2500], JUMP_CONTEXT);
        assert_eq!(before.len(), JUMP_LOOK_BACK);
        assert!(before.iter().all(|x| !x.is_good()));
    }

    #[test]
    fn a_stray_beat_or_one_side_changing_sound_is_not_a_jump() {
        let stray = ticking(400, |k, _| if k == 200 { 0.030 } else { 0.0 });
        assert!(jumps(&stray, &[]).is_empty());
        // Nor is a stray beat the last before a chunk starts.
        assert!(jumps(&stray[201..], &stray[189..201]).is_empty());
        // One side moves 5 ms onto another of its sounds; the other stays.
        let one_side = ticking(400, |k, even| if k >= 200 && even { -0.005 } else { 0.0 });
        assert!(jumps(&one_side, &[]).is_empty());
        // A step under JUMP_S is not one either.
        let small = ticking(400, |k, _| if k >= 200 { 0.002 } else { 0.0 });
        assert!(jumps(&small, &[]).is_empty());
    }

    #[test]
    fn beats_scattered_like_noise_have_no_jumps() {
        let noise = ticking(400, |k, _| {
            0.008 * rng_normal(k) + if k >= 200 { 0.030 } else { 0.0 }
        });
        assert!(jumps(&noise, &[]).is_empty());
    }

    /// The search ends where a jump found is put as far before the place
    /// it shows from as the search goes on past it: two watches in one
    /// sound, one fading, whose beats these are (number, and time in
    /// 0.1 ms).
    #[test]
    fn the_search_for_jumps_ends() {
        let numbers = [
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13, 14, 15, 16, 17, 18, 19, 20, 22, 23, 24, 25,
            26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 38, 40, 42, 46, 48, 50, 52, 54, 56, 58, 62,
            68, 74, 76, 88, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140, 141, 142, 143, 144,
            145, 146, 147, 148, 149, 150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161,
            162, 163, 164, 165, 166, 167, 168, 169, 170,
        ];
        let times = [
            0, 1439, 2501, 3941, 5001, 6439, 7500, 8937, 10000, 11439, 12502, 15002, 16436, 17501,
            18943, 20003, 21257, 22686, 23756, 25188, 27500, 28756, 30184, 31256, 32685, 33755,
            35182, 36256, 37682, 38755, 40183, 41450, 42682, 43953, 45181, 47683, 50004, 52504,
            57679, 60180, 62680, 65177, 67677, 70177, 72677, 77673, 85005, 92503, 95004, 110005,
            163971, 165223, 166472, 167724, 168972, 170237, 171470, 172723, 173971, 175224, 176471,
            177737, 178969, 180220, 181468, 182723, 183965, 185223, 186468, 187719, 188967, 190221,
            191467, 192720, 193966, 195218, 196466, 197720, 198966, 200219, 201466, 202716, 203965,
            205217, 206463, 207718, 208964, 210216, 211463, 212715,
        ];
        assert_eq!(numbers.len(), times.len());
        let beat = |(&index, &t): (&i64, &u32)| Beat {
            index,
            time: f64::from(t) * 1e-4,
            quality: 1.0,
        };
        let mut beats: Vec<Beat> = numbers.iter().zip(&times).map(beat).collect();
        let last = *beats.last().unwrap();
        beats.extend((1..100).map(|k| Beat {
            index: last.index + k,
            time: last.time + k as f64 * 0.125,
            ..last
        }));
        assert_eq!(jumps(&beats, &[]), vec![40]);
    }

    /// A fixed pseudo-random normal-ish value for beat `k`.
    fn rng_normal(k: i64) -> f64 {
        let mut r = crate::synth::Rng::new(1000 + k as u64);
        r.normal()
    }

    #[test]
    fn a_knock_does_not_move_the_beats() {
        // A beat every 0.125 s for 4 s, and a knock three times as loud
        // 30 ms before beat 20 is due. The beat window keeps beat 20.
        let fs = 8000.0;
        let beat = 0.125;
        let mut x = vec![0.0f32; (4.0 * fs) as usize];
        for k in 0..32 {
            let i = ((0.05 + k as f64 * beat) * fs) as usize;
            x[i - 1] = 0.5;
            x[i] = 1.0;
            x[i + 1] = 0.5;
        }
        let knock = ((0.05 + 20.0 * beat - 0.030) * fs) as usize;
        x[knock] = 3.0;
        let (peaks, _) = track_peaks(&x, fs, beat, None, None);
        assert_eq!(peaks.len(), 32, "beat 20 is found under the knock");
        for (t, _) in &peaks {
            let k = ((t - 0.05) / beat).round();
            assert!(
                (t - 0.05 - k * beat).abs() < 0.001,
                "peak at {t} s is off the beats"
            );
        }
    }

    /// `len_s` of noise peaks a twentieth as high as a beat, at 8 kHz, with
    /// a beat of 1 every 0.125 s for each `(from, beats, phase)`: `beats`
    /// beats from `from` s, `phase` s into each beat.
    fn track_of(len_s: f64, stretches: &[(f64, usize, f64)]) -> Vec<f32> {
        let fs = 8000.0;
        let mut x: Vec<f32> = (0..(len_s * fs) as usize)
            .map(|i| 0.05 * ((i as f32 * 0.37).sin() * (i as f32 * 0.011).cos()).abs())
            .collect();
        for &(from, beats, phase) in stretches {
            for k in 0..beats {
                let i = ((from + phase + k as f64 * 0.125) * fs).round() as usize;
                x[i] = 1.0;
                x[i - 1] = 0.6;
                x[i + 1] = 0.6;
            }
        }
        x
    }

    /// After sound whose level is known, a silence gives no beats, and
    /// the watch heard again in step or out of it is followed on, with no
    /// beat out of place (#609).
    #[test]
    fn a_silence_gives_no_beats_and_the_watch_is_found_again() {
        let beat = 0.125;
        // 10 s of watch, 20 s of silence, 10 s of watch in step.
        let x = track_of(40.0, &[(0.0, 80, 0.05), (30.0, 80, 0.05)]);
        let (peaks, _) = track_peaks(&x, 8000.0, beat, None, Some(1.0));
        // How far `t` is from the nearest beat at `phase` s into a beat.
        let off = |t: f64, phase: f64| {
            let k = ((t - phase) / beat).round();
            (t - phase - k * beat).abs()
        };
        assert!(
            peaks.iter().all(|&(t, _)| !(10.0..30.0).contains(&t)),
            "beats in the silence"
        );
        assert!(
            peaks.iter().all(|&(t, _)| off(t, 0.05) < 0.001),
            "a beat off the watch's"
        );
        assert_eq!(peaks.len(), 160);
        // Heard again out of step by nearly half a beat, it is found within
        // a few seconds.
        let x = track_of(40.0, &[(0.0, 80, 0.05), (30.0, 80, 0.105)]);
        let (peaks, _) = track_peaks(&x, 8000.0, beat, None, Some(1.0));
        let after: Vec<f64> = peaks.iter().map(|p| p.0).filter(|&t| t >= 30.0).collect();
        assert!(
            after.first().is_some_and(|&t| t < 33.0),
            "found at {:?}",
            after.first()
        );
        assert!(
            after.iter().all(|&t| off(t, 0.105) < 0.001),
            "a beat off the watch's"
        );
    }

    /// Half an hour of silence, as in three 600 s parts of a long take
    /// left silent, gives no beats however long the track is lost.
    #[test]
    fn a_long_silence_gives_no_beats() {
        let x = track_of(1900.0, &[(0.0, 400, 0.05), (1850.0, 400, 0.08)]);
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, Some(1.0));
        assert!(
            peaks.iter().all(|&(t, _)| !(50.0..1850.0).contains(&t)),
            "beats in the silence"
        );
        assert_eq!(peaks.len(), 800);
    }

    /// A stretch that opens on silence, after sound whose level is carried
    /// in, gives no beats until the watch is heard.
    #[test]
    fn a_stretch_opening_on_silence_waits_for_the_watch() {
        let x = track_of(20.0, &[(10.0, 80, 0.05)]);
        let (peaks, level) = track_peaks(&x, 8000.0, 0.125, None, Some(1.0));
        assert!(peaks.iter().all(|&(t, _)| t >= 10.0), "{:?}", &peaks[..3]);
        assert_eq!(peaks.len(), 80);
        assert!(level.is_some_and(|l| (l - 1.0).abs() < 0.01), "{level:?}");
        // With no level, as at a take's start, the noise is followed.
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, None);
        assert!(peaks.iter().any(|&(t, _)| t < 10.0));
    }

    /// `n` samples of digital silence at 8 kHz with a peak `h` high, and
    /// 0.6 of that either side, at each `(i, h)`.
    fn clicks(n: usize, at: impl IntoIterator<Item = (usize, f32)>) -> Vec<f32> {
        let mut x = vec![0.0f32; n];
        for (i, h) in at {
            x[i - 1] = 0.6 * h;
            x[i] = h;
            x[i + 1] = 0.6 * h;
        }
        x
    }

    /// Beats `k` of a watch beating every 0.125 s at 8 kHz, 50 ms into each
    /// beat, `h` high.
    fn beats_at(k: impl IntoIterator<Item = usize>, h: f32) -> impl Iterator<Item = (usize, f32)> {
        k.into_iter().map(move |k| (400 + 1000 * k, h))
    }

    /// 10 s of watch, `gap_s` of exact zeros, and 10 s of the same watch in
    /// step, at 8 kHz with a beat every 0.125 s, 50 ms into each beat: the
    /// watch over noise a twentieth as high, as [`track_of`] makes it.
    fn watch_with_digital_silence(gap_s: f64) -> Vec<f32> {
        let resumed = 10.0 + gap_s;
        let mut x = track_of(20.0 + gap_s, &[(0.0, 80, 0.05), (resumed, 80, 0.05)]);
        x[(10.0 * 8000.0) as usize..(resumed * 8000.0) as usize].fill(0.0);
        x
    }

    /// Runs `f` on another thread, failing if it has not finished in a
    /// minute, so a track that stands still fails rather than hangs.
    fn within_a_minute<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(std::time::Duration::from_secs(60))
            .expect("still running after a minute")
    }

    /// Pass 1 over a long digital silence keeps its period near the beat
    /// and moves on, and follows the watch again after it. Its pick in the
    /// silence is the edge of the gate, a little early every beat; timing
    /// from those shrank the period until the track stood still (#782).
    #[test]
    fn pass_1_moves_on_through_a_long_digital_silence() {
        let x = watch_with_digital_silence(400.0);
        let (coarse, _) =
            within_a_minute(move || track_peaks(&x, 8000.0, 0.125, Some(PASS1_GATE_S), None));
        let on_beat = |t: f64| ((t - 0.05) / 0.125 - ((t - 0.05) / 0.125).round()).abs() < 0.01;
        let heard: Vec<f64> = coarse.iter().filter(|c| c.1 > 0.0).map(|c| c.0).collect();
        assert_eq!(heard.len(), 160);
        assert!(heard.iter().all(|&t| on_beat(t)), "a pick off the beat");
        // About one pick a beat: the period stayed the beat's.
        assert!(
            (coarse.len() as f64 / (420.0 / 0.125) - 1.0).abs() < 0.01,
            "{}",
            coarse.len()
        );
    }

    /// The period stays near the beat's even where every pick is heard but
    /// none is a beat: over a flat stretch every point ties, so pass 1's
    /// gate picks its edge a little early every beat, as in digital
    /// silence, but each pick is above zero. Only the period's lower bound
    /// keeps the track moving there (#782).
    #[test]
    fn pass_1_moves_on_through_a_long_flat_stretch() {
        let mut x = watch_with_digital_silence(400.0);
        x[(10.0 * 8000.0) as usize..(410.0 * 8000.0) as usize].fill(0.01);
        let (coarse, _) =
            within_a_minute(move || track_peaks(&x, 8000.0, 0.125, Some(PASS1_GATE_S), None));
        let after = coarse.iter().filter(|c| c.0 >= 410.0 && c.1 >= 0.5).count();
        // At most 1.12 picks a beat over the flat 400 s (3200 beats): the
        // period was kept at no less than 0.9 of the beat.
        let flat = coarse
            .iter()
            .filter(|c| (10.0..410.0).contains(&c.0))
            .count();
        assert!(flat <= 3584, "{flat} picks over the flat stretch");
        assert!(after >= 75, "{after} beats after the flat stretch");
    }

    /// The whole detection over a long digital silence finds the watch
    /// either side of it, on its beats, and nothing in it. With no level
    /// carried in, the track used to take up the correlation's rounding
    /// noise just before the watch came back, then follow the noise most
    /// of half a beat away from the beats (#786).
    #[test]
    fn a_long_digital_silence_is_detected_through() {
        let x = watch_with_digital_silence(400.0);
        let (beats, _) = within_a_minute(move || detect(&x, 8000.0, 28_800));
        let good: Vec<f64> = beats
            .iter()
            .filter(|b| b.is_good())
            .map(|b| b.time)
            .collect();
        let on_beat = |t: f64| ((t - 0.05) / 0.125 - ((t - 0.05) / 0.125).round()).abs() < 0.01;
        assert!(good.iter().all(|&t| on_beat(t)), "a beat off the watch's");
        assert!(
            good.iter().all(|&t| !(10.0..410.0).contains(&t)),
            "a good beat in the silence"
        );
        let after = good.iter().filter(|&&t| t >= 410.0).count();
        assert!(after >= 78, "{after} good beats after the silence");
    }

    /// With no level, a watch heard again far more quietly, and out of
    /// step, is still taken up after a run missed: only a match near
    /// nothing is passed over (#786).
    #[test]
    fn a_quiet_watch_after_a_silence_is_taken_up_with_no_level() {
        // 5 s at full height, 5 s of exact zeros, then 5 s a twentieth as
        // high and 30 ms (a quarter of a beat) later.
        let loud = beats_at(0..40, 1.0);
        let quiet = beats_at(80..120, 0.05).map(|(i, h)| (i + 240, h));
        let x = clicks(15 * 8000, loud.chain(quiet));
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, None);
        let after: Vec<f64> = peaks.iter().map(|p| p.0).filter(|&t| t >= 10.0).collect();
        let on_beat = |t: f64| ((t - 0.08) / 0.125 - ((t - 0.08) / 0.125).round()).abs() < 0.01;
        assert!(after.len() >= 30, "{} beats after the silence", after.len());
        assert!(after.iter().all(|&t| on_beat(t)), "a beat off the watch's");
    }

    /// A watch that falls digitally silent for most of the sound is still
    /// found: pass 1's picks in the silence are maxima of nothing, and a
    /// template built mostly on them was a template of silence, which
    /// matched no beat (#782).
    #[test]
    fn a_template_is_not_built_on_digital_silence() {
        let mut x = track_of(410.0, &[(0.0, 80, 0.05)]);
        x[(10.0 * 8000.0) as usize..].fill(0.0);
        let good = |x: &[f32]| -> Vec<f64> {
            let (beats, _) = detect(x, 8000.0, 28_800);
            beats
                .iter()
                .filter(|b| b.is_good())
                .map(|b| b.time)
                .collect()
        };
        // The same beats as from the watch's 10 s alone.
        let alone = good(&x[..(10.0 * 8000.0) as usize]);
        assert!(alone.len() >= 78, "{} good beats alone", alone.len());
        let with = within_a_minute(move || good(&x));
        assert_eq!(with, alone);
    }

    /// A beat is looked for only where the whole span around where it is
    /// due was heard, so a beat the sound ends on, heard only as its rising
    /// flank, is not found there.
    #[test]
    fn a_beat_the_sound_ends_on_is_not_found() {
        let mut x = clicks(10_400, beats_at(0..10, 1.0));
        x[10_399] = 0.6;
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, None);
        assert_eq!(peaks.len(), 10, "{:?}", peaks.last());
    }

    /// A track lost in a silence looks over one beat around where the next
    /// is due, not two, so the watch heard again out of step is found on
    /// its beat rather than on a knock most of a beat after it.
    #[test]
    fn a_lost_track_finds_the_watch_not_a_knock_a_beat_away() {
        let beat = 0.125;
        // 5 s of watch, 5 s of silence, and the watch again 20 ms out of
        // step, with a knock three times as loud 90 ms after its first beat.
        let mut x = track_of(20.0, &[(0.0, 40, 0.05), (10.0, 80, 0.07)]);
        x[((10.07 + 0.09) * 8000.0) as usize] = 3.0;
        let (peaks, _) = track_peaks(&x, 8000.0, beat, None, Some(1.0));
        let off = |t: f64| {
            let phase = if t < 10.0 { 0.05 } else { 0.07 };
            let k = ((t - phase) / beat).round();
            (t - phase - k * beat).abs()
        };
        assert!(
            peaks.iter().all(|&(t, _)| off(t) < 0.001),
            "a beat off the watch's"
        );
        assert_eq!(peaks.len(), 120);
    }

    /// In a silence, a peak far weaker than the watch's typical beat is
    /// not a beat however loud the watch: the floor is a share of the
    /// watch's beat, not a fixed level.
    #[test]
    fn faint_clicks_in_a_silence_are_not_beats_however_loud_the_watch() {
        // A watch four times as loud as a unit beat, silent from 5 s to
        // 10 s but for a click now and then an eighth as loud as its beats.
        let silence = (0..12).map(|j| (((5.2 + 0.37 * j as f64) * 8000.0) as usize, 0.5));
        let watch = beats_at((0..40).chain(80..120), 4.0);
        let x = clicks(124_000, watch.chain(silence));
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, Some(4.0));
        assert!(
            peaks.iter().all(|&(t, _)| !(5.0..10.0).contains(&t)),
            "beats in the silence"
        );
        assert_eq!(peaks.len(), 80);
    }

    /// A faint swell in a silence is not the watch heard again, though the
    /// lost track finds its highest point a beat after the last on every
    /// span it looks over: only a peak counts towards a run of faint beats,
    /// not a span's edge on a slope. Nor where the sound ends on the swell.
    #[test]
    fn a_faint_swell_in_a_silence_is_not_the_watch() {
        // 5 s of watch; a swell to a fifth of its beat from 6 s, highest
        // at 9 s and gone at 12 s; the watch again from 15 s.
        let mut x = clicks(160_000, beats_at((0..40).chain(120..159), 1.0));
        for (i, v) in x.iter_mut().enumerate().take(96_000).skip(48_000) {
            *v = 0.2 * (1.0 - (i as f32 - 72_000.0).abs() / 24_000.0);
        }
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, Some(1.0));
        assert!(
            peaks.iter().all(|&(t, _)| !(5.0..15.0).contains(&t)),
            "beats in the silence"
        );
        assert_eq!(peaks.len(), 79);
        // The sound ends while the swell rises, on the span the lost track
        // looks over for beat 70.
        let (peaks, _) = track_peaks(&x[..70_800], 8000.0, 0.125, None, Some(1.0));
        assert_eq!(peaks.len(), 40);
    }

    /// The noise is measured halfway between beats, where a watch is
    /// silent, from the first beat on, and followed as it changes: noise in
    /// a silence that stands above the floor set by the watch's beat is
    /// still not a beat, and a watch whose beats sound long is not taken
    /// for noise.
    #[test]
    fn the_noise_is_measured_halfway_between_beats() {
        // `n` samples of noise up to 0.3, a sixth of that before `quiet`,
        // and beats `k` rising to 1 over 300 samples and falling as slowly,
        // each between two samples.
        let track = |n: usize, quiet: usize, k: &mut dyn Iterator<Item = usize>| {
            let mut x: Vec<f32> = (0..n)
                .map(|i| {
                    let v = 0.3 * ((i as f32 * 0.37).sin() * (i as f32 * 0.011).cos()).abs();
                    if i < quiet {
                        v / 6.0
                    } else {
                        v
                    }
                })
                .collect();
            for (c, _) in beats_at(k, 1.0) {
                for d in 0..300 {
                    let v = 1.0 - d as f32 / 300.0;
                    (x[c - d], x[c + 1 + d]) = (v, v);
                }
            }
            x
        };
        // Quieter for the first 0.25 s: 5 s of watch, 5 s of silence and
        // 5.5 s of watch.
        let x = track(128_000, 2000, &mut (0..40).chain(80..124));
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, Some(1.0));
        assert!(
            peaks.iter().all(|&(t, _)| !(5.0..10.0).contains(&t)),
            "beats in the silence"
        );
        assert_eq!(peaks.len(), 84);
        // Only a second of watch before 5 s of silence.
        let x = track(90_000, 0, &mut (0..8).chain(48..88));
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, Some(1.0));
        assert!(
            peaks.iter().all(|&(t, _)| !(1.0..6.0).contains(&t)),
            "beats in the silence"
        );
        assert_eq!(peaks.len(), 48);
    }

    /// The level carried on is the typical beat of both sides, so sound
    /// on which one side does not match at all carries none on.
    #[test]
    fn a_level_is_carried_on_only_from_both_sides() {
        // Beats every 0.125 s on a floor of -1, the sides' alternating.
        let track = |first: f32, second: f32| {
            let mut x = vec![-1.0f32; 16_000];
            for k in 0..15 {
                let (i, h) = (600 + 1000 * k, if k % 2 == 0 { first } else { second });
                (x[i - 1], x[i], x[i + 1]) = (h - 0.5, h, h - 0.5);
            }
            x
        };
        for (first, second) in [(0.0, 1.0), (1.0, 0.0)] {
            let (peaks, level) = track_peaks(&track(first, second), 8000.0, 0.125, None, None);
            assert_eq!(peaks.len(), 15);
            assert_eq!(level, None, "sides {first} and {second}");
        }
        let (_, level) = track_peaks(&track(1.0, 1.0), 8000.0, 0.125, None, None);
        assert!(level.is_some_and(|l| (l - 1.0).abs() < 1e-3), "{level:?}");
    }

    /// Faint peaks near where beats are due are kept between beats less
    /// than a run missed apart, and dropped as a silence's noise across a
    /// run missed.
    #[test]
    fn faint_peaks_are_kept_only_between_beats_less_than_a_run_missed_apart() {
        // 60 beats, `quiet` of them from beat 20 heard only as a click a
        // tenth as loud and 5 ms late.
        let track = |quiet: usize| {
            let faint = (20..20 + quiet).map(|k| (440 + 1000 * k, 0.1));
            let loud = beats_at((0..20).chain(20 + quiet..60), 1.0);
            clicks(60_500, loud.chain(faint))
        };
        let (peaks, _) = track_peaks(&track(MAX_MISSES - 1), 8000.0, 0.125, None, Some(1.0));
        assert_eq!(peaks.len(), 60);
        let (peaks, _) = track_peaks(&track(MAX_MISSES), 8000.0, 0.125, None, Some(1.0));
        assert_eq!(peaks.len(), 60 - MAX_MISSES);
    }

    /// Faint peaks before the watch is first heard are not beats, however
    /// soon it is heard.
    #[test]
    fn faint_peaks_before_the_watch_is_first_heard_are_not_beats() {
        let faint = [(400, 0.1), (1440, 0.1)];
        let x = clicks(12_000, faint.into_iter().chain(beats_at(2..11, 1.0)));
        let (peaks, _) = track_peaks(&x, 8000.0, 0.125, None, Some(1.0));
        assert_eq!(peaks.len(), 9);
        assert!((peaks[0].0 - 0.3).abs() < 1e-6, "{:?}", peaks[0]);
    }

    /// From ten good beats on, the template returned is rebuilt from the
    /// beats the correlation found, which line up more closely than the
    /// maxima it was first built on; with fewer it is left as it was.
    #[test]
    fn ten_good_beats_rebuild_the_template_from_the_beats() {
        // `beats` beats every 0.125 s at 8 kHz, each a ramp down over 5 ms
        // with a notch every 7 samples and a second sound halfway down,
        // the odd ones 0.5 ms late, on noise a twentieth as high.
        let track = |beats: usize| {
            let mut x: Vec<f32> = (0..1000 * beats + 1500)
                .map(|i| 0.05 * ((i as f32 * 0.37).sin() * (i as f32 * 0.011).cos()).abs())
                .collect();
            for k in 0..beats {
                let c = 600 + 1000 * k + if k % 2 == 1 { 4 } else { 0 };
                for d in 0..40 {
                    let notch = if d % 7 == 3 { 0.6 } else { 1.0 };
                    x[c + d] += (1.0 - d as f32 / 40.0) * notch;
                }
                x[c + 20] += 0.7;
            }
            x
        };
        let rebuilt = |beats: usize| {
            let x = track(beats);
            let (found, template, _) = detect_levelled(&x, 8000.0, 28800);
            let good: Vec<f64> = found
                .iter()
                .filter(|b| b.is_good())
                .map(|b| b.time)
                .collect();
            assert_eq!(good.len(), beats);
            median_template(&x, 8000.0, &good) == Some(template)
        };
        assert!(rebuilt(10));
        assert!(!rebuilt(9));
    }

    /// A side whose beats match the template at two sounds 6 ms apart, as
    /// the Tock of a fake-mic Daytona take did, and which the track put on
    /// the earlier sound on two beats of every five: every beat goes back
    /// to the sound the rest of its side is on.
    #[test]
    fn a_side_with_two_sounds_stays_on_one() {
        let fs = 8000.0;
        let beat = 0.125;
        let n = 200i64;
        let pre = PRE_S;
        let due = |k: i64| 0.05 + k as f64 * beat + if k % 2 == 1 { 0.0004 } else { 0.0 };
        let mut corr = vec![0.0f32; ((n as f64 + 1.0) * beat * fs) as usize];
        let mut peak = |t: f64, v: f32| {
            let i = ((t - pre) * fs).round() as usize;
            corr[i - 1] += 0.6 * v;
            corr[i] += v;
            corr[i + 1] += 0.6 * v;
        };
        for k in 0..n {
            peak(due(k), 1.0);
            if k % 2 == 1 {
                peak(due(k) - 0.006, 1.05);
            }
        }
        let wrong = |k: i64| k % 2 == 1 && (k / 2) % 5 < 2;
        let mut beats: Vec<Beat> = (0..n)
            .map(|k| Beat {
                index: k,
                time: due(k) - if wrong(k) { 0.006 } else { 0.0 },
                quality: 1.0,
            })
            .collect();
        keep_sides_on_one_sound(&corr, fs, 1.0, &mut beats);
        for b in &beats {
            assert!(
                (b.time - due(b.index)).abs() < 1e-4,
                "beat {} at {} s, due at {} s",
                b.index,
                b.time,
                due(b.index)
            );
        }
        // A watch's own scatter, under a millisecond, is left as it is.
        let mut beats: Vec<Beat> = (0..n)
            .map(|k| Beat {
                index: k,
                time: due(k) + if k % 7 == 0 { 0.0008 } else { 0.0 },
                quality: 1.0,
            })
            .collect();
        let before = beats.clone();
        keep_sides_on_one_sound(&corr, fs, 1.0, &mut beats);
        assert!(beats.iter().zip(&before).all(|(a, b)| a.time == b.time));
    }

    /// A take with a hole whose Tick and Tock trade sounds 6 s after it
    /// (the sides' sounds can change as a watch is handled). The sides are
    /// told apart by the first good beats after the hole, so the whole
    /// file and live listening read the same beats and keep the beat
    /// error's sign the same; before, the file read up to 160 beats a side
    /// to the chunk's end, mostly after the trade, and swapped the sides
    /// where listening kept them.
    #[test]
    fn a_file_and_live_listening_tell_the_sides_apart_alike() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        use crate::stream::{analyze_samples, StreamConfig};
        use crate::synth::{render_beat, Rng, SynthConfig};
        const HOLE_S: f64 = 30.0;
        const TRADE_S: f64 = HOLE_S + 6.0;
        let louder_unlock = [0.9, 0.25, 1.0];
        let cfg = |traded: bool| {
            let mut c = SynthConfig {
                duration_s: 100.0,
                rate_s_per_day: 10.0,
                beat_error_ms: 0.6,
                odd_gains: Some(louder_unlock),
                ..Default::default()
            };
            if traded {
                let even = c.sounds.map(|s| s.gain);
                for (s, g) in c.sounds.iter_mut().zip(louder_unlock) {
                    s.gain = g;
                }
                c.odd_gains = Some(even);
            }
            c
        };
        let (before, after) = (cfg(false), cfg(true));
        let fs = before.sample_rate as f64;
        let nominal = 3600.0 / before.bph as f64;
        // 0.03 s lost keeps the count's sides; 0.155 s swaps them.
        for lost_s in [0.03, 0.155] {
            let mut x = vec![0.0f64; (before.duration_s * fs) as usize];
            let mut rng = Rng::new(7);
            let (mut t, mut k, mut holed) = (0.05, 0u64, false);
            while t < before.duration_s - 0.05 {
                if t >= HOLE_S && !holed {
                    t += lost_s;
                    holed = true;
                }
                let c = if t >= TRADE_S { &after } else { &before };
                render_beat(c, k, t, 270.0, c.beat_error_ms, &mut rng, |i, v| {
                    if let Some(s) = usize::try_from(i).ok().and_then(|i| x.get_mut(i)) {
                        *s += v;
                    }
                });
                t += crate::synth::period(nominal, before.rate_s_per_day);
                k += 1;
            }
            let noise = 10f64.powf(-before.snr_db / 20.0);
            let samples: Vec<f32> = x
                .iter()
                .map(|&v| ((v + noise * rng.normal()) * 0.5) as f32)
                .collect();

            let file = analyze_samples(&samples, before.sample_rate, &StreamConfig::default());
            let mut live = LiveAnalyzer::new(before.sample_rate, LiveConfig::default());
            for c in samples.chunks(960) {
                live.push(c);
            }
            for (what, beats) in [("file", &file.beats[..]), ("live", live.beats())] {
                let side = |from: f64, to: f64| {
                    let run: Vec<Beat> = beats
                        .iter()
                        .filter(|b| b.time >= from && b.time < to)
                        .copied()
                        .collect();
                    crate::timing::beat_error_ms(&run).expect("beat error")
                };
                let (was, now) = (side(5.0, HOLE_S - 1.0), side(TRADE_S + 5.0, 95.0));
                assert!(
                    was.abs() > 0.4 && (was - now).abs() < 0.1,
                    "{what}, {lost_s} s lost: beat error {was} then {now}"
                );
            }
        }
    }

    /// Sound lost for half a beat and more (a dropout in the audio) puts
    /// the watch's beats half a beat off the count. The tracker then
    /// follows noise for a few seconds before it finds them again, and the
    /// count across that stretch picks the sides by chance. A whole file
    /// finds the jump from the good beats either side, as live listening
    /// does, and its side check keeps the sides. Main only (Norm 263 on #3215).
    #[test]
    fn a_dropout_the_tracker_follows_noise_through_keeps_the_sides_on_main() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        use crate::stream::{analyze_samples, StreamConfig};
        use crate::synth::{render_beat, Rng, SynthConfig};
        const HOLE_S: f64 = 30.0;
        // With the Tock's unlock louder, and with both sides at one gain.
        for louder in [true, false] {
            let c = SynthConfig {
                duration_s: 70.0,
                rate_s_per_day: 10.0,
                beat_error_ms: 0.5,
                odd_gains: louder.then_some([0.9, 0.25, 1.0]),
                ..Default::default()
            };
            let fs = c.sample_rate as f64;
            let nominal = 3600.0 / c.bph as f64;
            for beats_lost in [0.55, 1.5, 3.5] {
                let mut x = vec![0.0f64; (c.duration_s * fs) as usize];
                let mut rng = Rng::new(11);
                let (mut t, mut k, mut holed) = (0.05, 0u64, false);
                while t < c.duration_s - 0.05 {
                    if t >= HOLE_S && !holed {
                        t += beats_lost * nominal;
                        holed = true;
                    }
                    render_beat(&c, k, t, 270.0, c.beat_error_ms, &mut rng, |i, v| {
                        if let Some(s) = usize::try_from(i).ok().and_then(|i| x.get_mut(i)) {
                            *s += v;
                        }
                    });
                    t += crate::synth::period(nominal, c.rate_s_per_day);
                    k += 1;
                }
                let noise = 10f64.powf(-c.snr_db / 20.0);
                let samples: Vec<f32> = x
                    .iter()
                    .map(|&v| ((v + noise * rng.normal()) * 0.5) as f32)
                    .collect();
                let file = analyze_samples(&samples, c.sample_rate, &StreamConfig::default());
                // Live listening finds the jump too, with the same search
                // (where in the noise stretch depends on how the sound
                // arrives).
                let mut live = LiveAnalyzer::new(c.sample_rate, LiveConfig::default());
                for chunk in samples.chunks(960) {
                    live.push(chunk);
                }
                assert!(
                    live.jumps()
                        .iter()
                        .any(|&j| (HOLE_S..HOLE_S + 10.0).contains(&j)),
                    "louder {louder}, {beats_lost} beats lost: live jumps {:?}, file {:?}",
                    live.jumps(),
                    file.jumps
                );
                let side = |from: f64, to: f64| {
                    let run: Vec<Beat> = file
                        .beats
                        .iter()
                        .filter(|b| b.time >= from && b.time < to && b.is_good())
                        .copied()
                        .collect();
                    crate::timing::beat_error_ms(&run).expect("beat error")
                };
                assert!(
                    file.jumps
                        .iter()
                        .any(|&j| (HOLE_S..HOLE_S + 10.0).contains(&j)),
                    "louder {louder}, {beats_lost} beats lost: jumps {:?}",
                    file.jumps
                );
                let (was, now) = (side(5.0, HOLE_S - 1.0), side(HOLE_S + 15.0, 65.0));
                assert!(
                    was.abs() > 0.3 && (was - now).abs() < 0.1,
                    "louder {louder}, {beats_lost} beats lost: beat error {was} then {now} \
                     (jumps {:?})",
                    file.jumps
                );
            }
        }
    }

    /// The last beat kept, found again 10 ms later by the next window, is
    /// not where the count runs on from: the next beat is, a whole beat
    /// on, so the count is not off and no jump is called (#733).
    #[test]
    fn the_last_beat_found_again_is_not_counted_twice() {
        let beat = 0.125;
        let last = Beat {
            index: 100,
            time: 10.0,
            quality: 1.0,
        };
        let local: Vec<Beat> = [9.875, 10.010, 10.125, 10.250]
            .iter()
            .enumerate()
            .map(|(i, &time)| Beat {
                index: i as i64,
                time,
                quality: 1.0,
            })
            .collect();
        let anchor = anchor_of(&local, 0.0, 9.95, 11.0, Some(&last), beat).unwrap();
        assert_eq!(anchor, 2);
        let (numbered, off) = number_on(&local, anchor, local[anchor].time, Some(&last), beat);
        assert!(off.abs() < 1e-9, "{off}");
        assert_eq!(numbered[2].index, 101);
        assert_eq!(numbered[3].index, 102);
        // With no beat kept yet, the first in the stretch is the anchor.
        assert_eq!(anchor_of(&local, 0.0, 9.95, 11.0, None, beat), Some(1));
        // A whole stretch of beats too close to the last: none.
        assert_eq!(
            anchor_of(&local[..2], 0.0, 9.95, 11.0, Some(&last), beat),
            None
        );
    }

    /// A read that opens on the silent side of a watch heard on one side
    /// only, with noise a beat apart between its beats, is tracked on the
    /// watch, not on the noise (#4228).
    #[test]
    fn a_track_opening_on_a_silent_side_starts_on_the_watch() {
        let mut x = vec![0.0f32; 4_000];
        let mut peak = |at: usize, height: f32| {
            for (d, part) in [(-2, 0.3), (-1, 0.7), (0, 1.0), (1, 0.7), (2, 0.3)] {
                x[at.checked_add_signed(d).unwrap()] = height * part;
            }
        };
        // A beat is 100 samples: the side heard comes every 200.
        let ticks: Vec<usize> = (170..3_900).step_by(200).collect();
        ticks.iter().for_each(|&at| peak(at, 1.0));
        (120..3_900).step_by(100).for_each(|at| peak(at, 0.3));
        let (found, _) = track_peaks(&x, 1_000.0, 0.1, None, None);
        for at in ticks {
            assert!(
                found
                    .iter()
                    .any(|f| (1_000.0 * f.0 - at as f64).abs() < 2.0),
                "no beat found at {at}: {found:?}"
            );
        }
    }

    /// A knock in the beat after the first beat and a half doesn't move the
    /// start of a healthy watch's track: it doesn't come again two beats on
    /// (Vernon 418 on #4314).
    #[test]
    fn a_knock_near_a_reads_start_does_not_start_the_track() {
        let mut x = vec![0.0f32; 4_000];
        let mut peak = |at: usize, height: f32| {
            for (d, part) in [(-2, 0.3), (-1, 0.7), (0, 1.0), (1, 0.7), (2, 0.3)] {
                x[at.checked_add_signed(d).unwrap()] = height * part;
            }
        };
        let beats: Vec<usize> = (70..3_900).step_by(100).collect();
        beats.iter().for_each(|&at| peak(at, 1.0));
        // Faint noise halfway between the beats, and the knock there too.
        (20..3_900).step_by(100).for_each(|at| peak(at, 0.3));
        peak(220, 20.0);
        let (found, _) = track_peaks(&x, 1_000.0, 0.1, None, None);
        for at in beats {
            assert!(
                found
                    .iter()
                    .any(|f| (1_000.0 * f.0 - at as f64).abs() < 2.0),
                "no beat found at {at}: {found:?}"
            );
        }
    }

    /// With one side silent, noise found in its place never moves the count
    /// of the side still heard, within a read or from one read to the next
    /// (#4228).
    #[test]
    fn noise_in_a_silent_sides_place_moves_no_count() {
        let numbered = |peaks: &[(f64, f32)]| {
            let mut found: Vec<Found> = peaks.iter().map(|p| (p.0, p.1, None, None)).collect();
            let beats = numbered_peaks(&mut found, 1.0);
            let times: Vec<f64> = found.iter().map(|p| p.0).collect();
            assert_eq!(beats.iter().map(|b| b.time).collect::<Vec<_>>(), times);
            beats
        };
        let good = |beats: &[Beat]| -> Vec<(i64, f64)> {
            let g = beats.iter().filter(|b| b.is_good());
            g.map(|b| (b.index, b.time)).collect()
        };
        // Two peaks of noise between the beats, then one near the next beat.
        let read = numbered(&[
            (0.0, 1.0),
            (0.55, 0.1),
            (1.45, 0.1),
            (2.0, 1.0),
            (3.6, 0.1),
            (4.0, 1.0),
            (6.0, 1.0),
        ]);
        assert_eq!(good(&read), [(0, 0.0), (2, 2.0), (4, 4.0), (6, 6.0)]);
        assert!(read.windows(2).all(|w| w[1].index > w[0].index));
        // Noise ends one read and starts the next: from 7.4 to 8.6 is one
        // beat, which would number the beat at 10 the ninth.
        let mut kept = read;
        kept.push(Beat {
            index: 7,
            time: 7.4,
            quality: 0.1,
        });
        let next = numbered(&[(0.0, 0.1), (1.4, 1.0), (3.4, 1.0), (5.4, 1.0)]);
        let (on, count_off) = number_after(&next, 8.6, 0, &kept, 1.0);
        let at: Vec<i64> = good(&on).iter().map(|g| g.0).collect();
        assert_eq!(at, [10, 12, 14]);
        assert!(count_off.abs() < 1e-9, "{count_off}");
        // With no good beat near, the count is from the last one kept.
        let noise = numbered(&[(0.0, 0.1), (1.0, 0.1)]);
        let weak: Vec<Beat> = noise.iter().map(|b| Beat { quality: 0.1, ..*b }).collect();
        assert_eq!(number_after(&weak, 8.6, 0, &kept, 1.0).0[0].index, 8);
        // Nor is it from a good beat the next one is off the count of: 4.6
        // beats on, that would make it the eleventh.
        let off = number_after(&next, 9.2, 0, &kept, 1.0).0;
        assert_eq!(good(&off)[0].0, 10);
    }

    /// A side's beats for [`onto_the_drop`]: each beat a drop with a
    /// middle sound as loud 5 ms before it, given as `(index, drop time,
    /// on the middle sound)`. Returns the envelope, a template with its
    /// drop at its origin, the beats and the middle beats' indices.
    fn drop_scene(drops: &[(i64, f64, bool)]) -> (Vec<f32>, Vec<f32>, Vec<Beat>, f64) {
        let fs = 20_000.0;
        let pulse = |x: &mut [f32], t: f64| {
            for (i, v) in x.iter_mut().enumerate() {
                let d = (i as f64 / fs - t) / 0.0003;
                *v += (-0.5 * d * d).exp() as f32;
            }
        };
        let mut env = vec![0f32; (2.6 * fs) as usize];
        let mut beats = Vec::new();
        for &(index, t, middle) in drops {
            pulse(&mut env, t);
            pulse(&mut env, t - 0.005);
            let time = if middle { t - 0.005 } else { t };
            beats.push(Beat {
                index,
                time,
                quality: 1.0,
            });
        }
        let mut template = vec![0f32; ((PRE_S + POST_S) * fs).round() as usize];
        pulse(&mut template, PRE_S);
        (env, template, beats, fs)
    }

    /// The side's beats at 28,800 bph: `n` of them from 0.1 s, a quarter
    /// second apart, the one numbered `middle` on its middle sound, each
    /// drop `jitter(k)` seconds off its line.
    fn side_beats(n: i64, middle: i64, jitter: impl Fn(i64) -> f64) -> Vec<(i64, f64, bool)> {
        (0..n)
            .map(|k| (2 * k, 0.1 + 0.25 * k as f64 + jitter(k), k == middle))
            .collect()
    }

    fn moved_by(drops: &[(i64, f64, bool)], off: f64, index: i64) -> f64 {
        let (env, template, mut beats, fs) = drop_scene(drops);
        let was = beats.iter().find(|b| b.index == index).unwrap().time;
        onto_the_drop(&env, fs, &template, &mut beats, off, &[]);
        beats.iter().find(|b| b.index == index).unwrap().time - was
    }

    /// A block of 8 of a side's beats with one on its middle sound puts
    /// that one on its drop, 5 ms later; a block of 3 (2 of them on the
    /// line) is left as found, under [`DROP_BLOCK_MIN`] and
    /// [`DROP_LINED_MIN`] (#1819).
    #[test]
    fn a_block_of_too_few_beats_is_left_as_found() {
        let moved = moved_by(&side_beats(8, 7, |_| 0.0), 0.0, 14);
        assert!((moved - 0.005).abs() < 1e-4, "{moved}");
        let moved = moved_by(&side_beats(3, 2, |_| 0.0), 0.0, 4);
        assert_eq!(moved, 0.0);
    }

    /// A block whose beats on the line stray from it by 0.4 ms, more than
    /// [`DROP_LINE_SCATTER_S`], as noise taken for beats does, is left as
    /// found, its beat on another sound with it (#1819).
    #[test]
    fn a_block_whose_beats_scatter_off_their_line_is_left_as_found() {
        let jitter = |k: i64| [0.0, 0.0, 0.4, 0.4, -0.4, -0.4, 0.0, 0.0][k as usize] * 1e-3;
        let moved = moved_by(&side_beats(8, 7, jitter), 0.0, 14);
        assert_eq!(moved, 0.0);
    }

    /// Blocks are cut on the take's own clock: the sound starting `off`
    /// seconds into the take moves where they fall. With the sound 0.3 s
    /// in, the eighth beat (1.85 s) falls alone in the next block and is
    /// left as found; at the take's start it shares a block of 8 and is
    /// put on its drop (#1819).
    #[test]
    fn blocks_fall_on_the_take_s_own_clock() {
        let drops = side_beats(8, 7, |_| 0.0);
        let moved = moved_by(&drops, 0.0, 14);
        assert!((moved - 0.005).abs() < 1e-4, "{moved}");
        assert_eq!(moved_by(&drops, 0.3, 14), 0.0);
    }
}
