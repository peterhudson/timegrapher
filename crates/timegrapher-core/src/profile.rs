//! The sound of a tick and of a tock, for drawing and debugging.
//!
//! A profile is one side's median envelope over a stretch of beats, the
//! spread around it, and the marks the engine measured on it: the unlock and
//! drop edges that amplitude and beat error use, and the three sounds the
//! shape module finds. It is built from the same template as
//! [`crate::amplitude`], so the marks are exactly the ones behind the
//! numbers on screen.

use crate::amplitude::{
    edges_guided, later_sound, onset_shares, side_deg, sides_agree, AmplitudeConfig, UnlockWindow,
    SIDES_UNLOCK_AGREE_SHARE,
};
use crate::beats::{Beat, POST_S, TEMPLATE_TRIM};
use crate::dsp::envelope;
use crate::shape::{self, ShapeConfig};
use serde::Serialize;

/// Which beats a profile is built from: `A` is the tick (even beats) and
/// `B` the tock (odd beats). People-facing text says Tick and Tock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    A,
    B,
}

impl Side {
    fn even(self) -> bool {
        self == Side::A
    }
}

/// The facts on each side of a Tick and Tock profile, in [`facts`]' order,
/// as every surface names them (#510). No amplitude: the Amplitude card
/// reads the same moment with its ±, and the profile's own figure from
/// the median sound, with none, was a second copy beside it (Norm, #1068
/// item 6).
pub const FACT_NAMES: [&str; 4] = ["Beats", "Unlock", "Drop", "Unlock to Drop"];

/// A time from the reference point as the Profile words it: "−0.27 ms".
pub fn ms_text(v: f64) -> String {
    crate::figure_text::true_minus(&format!("{v:+.2} ms"))
}

/// One side's facts with their units, in [`FACT_NAMES`]' order: "–" for
/// an edge not found.
pub fn facts_of(beats: usize, unlock_ms: Option<f64>, drop_ms: Option<f64>) -> [String; 4] {
    let ms = |v: Option<f64>| v.map_or("–".to_string(), ms_text);
    [
        beats.to_string(),
        ms(unlock_ms),
        ms(drop_ms),
        match (unlock_ms, drop_ms) {
            (Some(u), Some(d)) => format!("{:.2} ms", d - u),
            _ => "–".to_string(),
        },
    ]
}

/// [`facts_of`] a side.
pub fn facts(p: &TickProfile) -> [String; 4] {
    facts_of(p.beats, p.unlock_ms, p.drop_ms)
}

/// One side's typical sound with the engine's marks. Times are ms from the
/// beat's reference point (near the drop); levels are envelope values.
#[derive(Debug, Clone, Serialize)]
pub struct TickProfile {
    pub side: Side,
    /// Beats that went into the profile.
    pub beats: usize,
    /// Time of the first point and the spacing between points, ms.
    pub t0_ms: f64,
    pub step_ms: f64,
    /// The beats' typical envelope, point by point: the mean of the middle
    /// half of the beats (a 25% trimmed mean, the template amplitude is
    /// measured on; named `median` for compatibility), and the 10th and
    /// 90th percentiles.
    pub median: Vec<f32>,
    pub p10: Vec<f32>,
    pub p90: Vec<f32>,
    /// Noise floor of the median (the first 3 ms).
    pub floor: f32,
    /// Unlock and drop edges and the drop's peak, as amplitude reads them.
    pub unlock_ms: Option<f64>,
    pub drop_ms: Option<f64>,
    pub peak_ms: Option<f64>,
    /// Amplitude from those edges, degrees, when it is plausible.
    pub amplitude_deg: Option<f64>,
    /// Where sounds 1, 2 and 3 cross halfway up their own rise, from the
    /// shape module; sound 2 or 1 is missing when it can't be told apart.
    pub sound1_ms: Option<f64>,
    pub sound2_ms: Option<f64>,
    pub sound3_ms: Option<f64>,
    /// The drop was not apart from the sound before it
    /// ([`crate::amplitude::Edges::not_apart`], #2641): `drop_ms` is on the
    /// drop's own rise, and the profile gives no amplitude at any lift.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drop_not_apart: bool,
}

impl TickProfile {
    /// The profile's amplitude at `lift_deg` from its own unlock and drop
    /// edges, by [`side_deg`], the gate at that lift: None without both
    /// edges, outside the gate, or where the drop was not apart from the
    /// sound before it ([`Self::drop_not_apart`]). The one rule at its first read and at a
    /// later lift (#1539), so a lift change can bring a side back or drop
    /// it, as it does the amplitude windows ([`crate::amplitude::relift`]).
    pub fn amplitude_at(&self, osc_period_s: f64, lift_deg: f64) -> Option<f64> {
        if self.drop_not_apart {
            return None;
        }
        let ms = self.drop_ms? - self.unlock_ms?;
        side_deg(ms / 1000.0, osc_period_s, lift_deg)
    }

    /// This profile with no unlock, so no amplitude at any lift (#3376)
    /// and no sounds 1 and 2, which are found from it (#3379); its curve
    /// and its drop's sound 3 stay.
    fn without_unlock(self) -> Self {
        Self {
            unlock_ms: None,
            amplitude_deg: None,
            sound1_ms: None,
            sound2_ms: None,
            ..self
        }
    }

    /// The profile's amplitude, read at `from_lift`, at `to_lift`: one it
    /// has scaled by the lifts' ratio, as amplitude is in proportion to
    /// the lift, at whatever period it was read; one it lacks read from
    /// its edges at `osc_period_s` ([`Self::amplitude_at`]), both through
    /// the gate at the new lift, as [`crate::amplitude::at_lift`] reads a
    /// window (#2228).
    pub fn at_lift(&self, osc_period_s: f64, from_lift: f64, to_lift: f64) -> Option<f64> {
        match self.amplitude_deg {
            Some(a) => crate::amplitude::in_gate(a * to_lift / from_lift, to_lift),
            None => self.amplitude_at(osc_period_s, to_lift),
        }
    }
}

/// Points of the profile are this far apart, ms (the envelope is already
/// smoothed over 0.2 ms, so nothing is lost).
const STEP_MS: f64 = 0.1;

/// Profiles of both sides from beats in `[from_s, to_s)` of an envelope,
/// cut on the template `w` ([`UnlockWindow::at`] the stretch's amplitude).
/// Beat times and bounds are in the envelope's time base.
#[allow(clippy::too_many_arguments)]
pub fn profiles(
    env: &[f32],
    fs: f64,
    beats: &[Beat],
    osc_period_s: f64,
    from_s: f64,
    to_s: f64,
    cfg: &AmplitudeConfig,
    w: UnlockWindow,
) -> [Option<TickProfile>; 2] {
    let span = (from_s, to_s);
    let snips = [Side::A, Side::B].map(|side| side_snippets(env, fs, beats, side, span, w));
    both_from_snippets(snips, fs, osc_period_s, cfg, ([None; 2], w))
}

/// Profiles of both sides from raw audio and beats found in it. `beats`
/// times are seconds from the start of `x`. A few seconds of beats are
/// guided as [`from_snippets`] says, by `guides`: Tick's and Tock's, on
/// the template `w`.
pub fn profiles_from_audio(
    x: &[f32],
    fs: f64,
    beats: &[Beat],
    osc_period_s: f64,
    cfg: &crate::analysis::AnalysisConfig,
    (guides, w): ([Option<f64>; 2], UnlockWindow),
) -> [Option<TickProfile>; 2] {
    let env = envelope(x, fs, &cfg.envelope);
    let to = x.len() as f64 / fs;
    let snips = [Side::A, Side::B].map(|side| side_snippets(&env, fs, beats, side, (0.0, to), w));
    both_from_snippets(snips, fs, osc_period_s, &cfg.amplitude, (guides, w))
}

/// Both sides' profiles from their beat windows `snips` (Tick's and Tock's),
/// each as [`from_snippets`] makes one, but read together: a faint sound
/// before one side's unlock isn't marked as it ([`onset_shares`], #4527),
/// nor is a side read on another wrong sound ([`sides_alike`]).
pub(crate) fn both_from_snippets(
    snips: [Vec<&[f32]>; 2],
    fs: f64,
    osc_period_s: f64,
    cfg: &AmplitudeConfig,
    (guides, w): ([Option<f64>; 2], UnlockWindow),
) -> [Option<TickProfile>; 2] {
    let [tick, tock] = snips;
    let sides = [
        from_beats(&tick, fs, Side::A, w),
        from_beats(&tock, fs, Side::B, w),
    ];
    sides_alike(mark_both(sides, osc_period_s, cfg, guides), guides, cfg)
}

/// Both sides' profiles of one stretch of sound, with a side read on the
/// wrong sound withheld (Norm 262's ruling on #3395). A Swiss lever's
/// balance crosses the lift at one amplitude each way, so the two sides'
/// unlock-to-drop times are much alike, but a healthy watch's can differ by
/// more than [`SIDES_UNLOCK_AGREE_SHARE`] of their mean (up to 1.3 times,
/// #2486). Its guides (`guides`: where Tick's and Tock's unlock sat, ms from
/// the beat time) differ in the same way. So where the sides lie further
/// apart than that share, the one farther from its guide has no unlock
/// ([`TickProfile::without_unlock`]) only if it lies further than that from
/// its own guide's time too. Without a guide for each side both stay.
pub(crate) fn sides_alike(
    mut sides: [Option<TickProfile>; 2],
    guides: [Option<f64>; 2],
    cfg: &AmplitudeConfig,
) -> [Option<TickProfile>; 2] {
    // The unlock-to-drop time, as read and as the guide has it.
    let read = |k: usize| {
        let p = sides[k].as_ref()?;
        let drop = p.drop_ms?;
        Some((drop - p.unlock_ms?, drop - guides[k]?))
    };
    let (Some(e), Some(o)) = (read(0), read(1)) else {
        return sides;
    };
    let agree = |a: f64, b: f64| sides_agree(a, b, 1.0, SIDES_UNLOCK_AGREE_SHARE);
    let off = |(read, guide): (f64, f64)| (read - guide).abs();
    let (k, far) = if off(o) > off(e) { (1, o) } else { (0, e) };
    if cfg.escapement.is_swiss_lever() && !agree(e.0, o.0) && !agree(far.0, far.1) {
        sides[k] = sides[k].take().map(TickProfile::without_unlock);
    }
    sides
}

/// The windows of one side's good beats in `[from_s, to_s)`.
fn side_snippets<'a>(
    env: &'a [f32],
    fs: f64,
    beats: &[Beat],
    side: Side,
    (from_s, to_s): (f64, f64),
    w: UnlockWindow,
) -> Vec<&'a [f32]> {
    let times: Vec<f64> = beats
        .iter()
        .filter(|b| {
            b.time >= from_s
                && b.time < to_s
                && b.is_tracked()
                && (b.index.rem_euclid(2) == 0) == side.even()
        })
        .map(|b| b.time)
        .collect();
    let len = template_len(fs, w);
    windows(env, fs, &times, w)
        .into_iter()
        .map(|w| &env[w..w + len])
        .collect()
}

/// The fewest beats of a side an averaged profile is made from
/// ([`from_snippets`]); with fewer there is none.
pub const PROFILE_MIN_BEATS: usize = 3;

/// Samples in one beat's window on the template `w`: `w.pre_s` before the
/// beat to `POST_S` after.
pub fn template_len(fs: f64, w: UnlockWindow) -> usize {
    w.origin(fs) + (POST_S * fs).round() as usize
}

/// One beat's envelope window on the template `w`, as [`from_snippets`]
/// takes it, or `None` when it runs off either end of `env`. `t` is the
/// beat time in `env`'s time base.
pub fn snippet(env: &[f32], fs: f64, t: f64, w: UnlockWindow) -> Option<&[f32]> {
    let c = *windows(env, fs, &[t], w).first()?;
    Some(&env[c..c + template_len(fs, w)])
}

/// A profile from beat windows already cut out of the envelope on the
/// template `w` (each [`template_len`] samples, the beat `w.pre_s` in;
/// others are left out), so a live view can keep
/// windows from many passes. On a few seconds of beats a bump of noise
/// before the unlock can pass for sound 1 for a moment; `guide_unlock_ms`,
/// where this side's latest amplitude reading put its unlock (ms from the
/// beat time, [`crate::amplitude::AmplitudeWindow`]), keeps the marks on
/// the sound the reading measured ([`edges_guided`]).
pub fn from_snippets(
    snips: &[&[f32]],
    fs: f64,
    side: Side,
    osc_period_s: f64,
    cfg: &AmplitudeConfig,
    guide_unlock_ms: Option<f64>,
    w: UnlockWindow,
) -> Option<TickProfile> {
    Some(from_beats(snips, fs, side, w)?.marked(osc_period_s, cfg, guide_unlock_ms))
}

/// A side's profile with no marks yet, and the curve they are measured on:
/// sampled at `fs`, the beat at sample `origin`.
struct Unmarked {
    profile: TickProfile,
    curve: Vec<f32>,
    fs: f64,
    origin: usize,
}

impl Unmarked {
    /// The profile with its marks ([`mark`]).
    fn marked(self, osc_period_s: f64, cfg: &AmplitudeConfig, guide: Option<f64>) -> TickProfile {
        let mut p = self.profile;
        let curve = (self.curve.as_slice(), self.fs, self.origin);
        mark(&mut p, curve, osc_period_s, cfg, guide);
        p
    }
}

/// Both sides (Tick, Tock) marked, with a faint sound before one side's
/// unlock told from it by the other side ([`onset_shares`], #4527). Two
/// curves on different time axes are marked each by itself.
fn mark_both(
    sides: [Option<Unmarked>; 2],
    osc_period_s: f64,
    cfg: &AmplitudeConfig,
    guides: [Option<f64>; 2],
) -> [Option<TickProfile>; 2] {
    let shares = match &sides {
        [Some(a), Some(b)] if a.fs == b.fs && a.origin == b.origin => {
            onset_shares([Some(&a.curve), Some(&b.curve)], a.fs, a.origin, cfg)
        }
        _ => [cfg.onset_fraction; 2],
    };
    let mut k = 0;
    sides.map(|side| {
        let cfg = AmplitudeConfig {
            onset_fraction: shares[k],
            ..cfg.clone()
        };
        let guide = guides[k];
        k += 1;
        Some(side?.marked(osc_period_s, &cfg, guide))
    })
}

/// A side's typical sound from its beat windows on the template `w`.
fn from_beats(snips: &[&[f32]], fs: f64, side: Side, w: UnlockWindow) -> Option<Unmarked> {
    let len = template_len(fs, w);
    let snips: Vec<&[f32]> = snips.iter().copied().filter(|w| w.len() == len).collect();
    if snips.len() < PROFILE_MIN_BEATS {
        return None;
    }
    let stride = ((STEP_MS / 1000.0 * fs).round() as usize).max(1);
    // The same trimmed-mean template the amplitude measurement builds, and
    // each step's spread.
    let mut tmpl = Vec::with_capacity(len);
    let (mut median, mut p10, mut p90) = (Vec::new(), Vec::new(), Vec::new());
    crate::dsp::sorted_columns(&snips, len, |c| {
        let mean = crate::dsp::trimmed_mean_f32(c, TEMPLATE_TRIM);
        if tmpl.len() % stride == 0 {
            median.push(mean);
            p10.push(crate::dsp::quantile_f32(c, 0.1));
            p90.push(crate::dsp::quantile_f32(c, 0.9));
        }
        tmpl.push(mean);
    });
    let profile = TickProfile {
        side,
        beats: snips.len(),
        t0_ms: (0.0 - w.origin(fs) as f64) / fs * 1000.0,
        step_ms: stride as f64 / fs * 1000.0,
        median,
        p10,
        p90,
        floor: 0.0,
        unlock_ms: None,
        drop_ms: None,
        peak_ms: None,
        amplitude_deg: None,
        sound1_ms: None,
        sound2_ms: None,
        sound3_ms: None,
        drop_not_apart: false,
    };
    Some(Unmarked {
        profile,
        curve: tmpl,
        fs,
        origin: w.origin(fs),
    })
}

/// Measure a profile's marks on `curve` (sampled at `fs`, the beat at
/// sample `origin`): the unlock and drop edges amplitude reads
/// ([`edges_guided`], from `guide_unlock_ms` when given), the drop's peak, the
/// amplitude when it is plausible, sounds 1 to 3 ([`shape::measure`] on
/// those same edges), and the noise floor (the median of the first 3 ms).
/// A sound 1 later than the guide by the amplitude windows' margin is a
/// later sound ([`later_sound`]), and one whose rise was not seen
/// ([`crate::amplitude::Edges::unlock_seen`], #1704) has no edge: no unlock, so no amplitude, as a window
/// withholds that side (#3376), and no sounds 1 and 2, which are found
/// from it (#3379); the drop's sound 3 stays. The one way every profile
/// is marked.
fn mark(
    p: &mut TickProfile,
    (curve, fs, origin): (&[f32], f64, usize),
    osc_period_s: f64,
    cfg: &AmplitudeConfig,
    guide_unlock_ms: Option<f64>,
) {
    let guide = guide_unlock_ms.map(|ms| origin as f64 + ms / 1000.0 * fs);
    let to_ms = |s: f64| (s - origin as f64) / fs * 1000.0;
    let quiet = ((0.003 * fs) as usize).min(curve.len());
    p.floor = crate::dsp::median_f32(&mut curve[..quiet].to_vec());
    let e = edges_guided(curve, fs, origin, cfg.onset_fraction, guide, cfg.escapement);
    let sh = e.and_then(|e| shape::measure(curve, fs, origin, &ShapeConfig::default(), e));
    let from_unlock = |t: Option<f64>| -> Option<f64> { Some(sh.as_ref()?.unlock_at_ms + t?) };
    let late = |u: f64| guide.is_some_and(|g| later_sound(u / fs, g / fs));
    p.unlock_ms = e
        .filter(|e| e.unlock_seen && !late(e.unlock))
        .map(|e| to_ms(e.unlock));
    p.drop_ms = e.map(|e| to_ms(e.drop));
    p.peak_ms = e.map(|e| to_ms(e.peak as f64));
    p.drop_not_apart = e.is_some_and(|e| e.not_apart);
    p.amplitude_deg = p.amplitude_at(osc_period_s, cfg.lift_deg);
    // Sounds 1 and 2 are found from the unlock, so they go with it (#3379).
    let found = p.unlock_ms.is_some();
    p.sound1_ms = from_unlock(sh.as_ref().and_then(|s| s.t1_ms)).filter(|_| found);
    p.sound2_ms = from_unlock(sh.as_ref().and_then(|s| s.t2_ms)).filter(|_| found);
    p.sound3_ms = from_unlock(sh.as_ref().map(|s| s.t3_ms));
}

/// Start samples of the windows on the template `w` around `times` that
/// fit in `env`, as `median_template` takes them.
fn windows(env: &[f32], fs: f64, times: &[f64], w: UnlockWindow) -> Vec<usize> {
    let pre = w.origin(fs);
    let len = template_len(fs, w);
    times
        .iter()
        .filter_map(|&t| {
            let c = (t * fs).round() as isize - pre as isize;
            (c >= 0 && c as usize + len <= env.len()).then_some(c as usize)
        })
        .collect()
}

/// How long the tick and tock sound is kept every
/// [`crate::analysis_take::PROFILE_EVERY_S`], back from the latest kept;
/// before that, one a minute ([`SOUND_OLD_EVERY_S`]), so a run of days
/// keeps tens of megabytes, not a gigabyte (#483).
pub const SOUND_FULL_S: f64 = 3600.0;
/// How often the sound is kept before the last [`SOUND_FULL_S`].
pub const SOUND_OLD_EVERY_S: f64 = 60.0;

/// Thin `history` (times rising) to one sound a [`SOUND_OLD_EVERY_S`]
/// before the last [`SOUND_FULL_S`], keeping the first. Thinning a whole
/// history once keeps what thinning it after each sound would.
pub fn thin_sound<T>(history: &mut Vec<(f64, T)>) {
    let Some(&(last, _)) = history.last() else {
        return;
    };
    let old = last - SOUND_FULL_S;
    let mut kept: Option<f64> = None;
    history.retain(|(t, _)| {
        let keep = *t >= old || kept.is_none_or(|k| t - k >= SOUND_OLD_EVERY_S - 1e-6);
        if keep {
            kept = Some(*t);
        }
        keep
    });
}

/// The sound `history` kept nearest before `end`, if it is the one shown
/// for that moment: within a step of it, as often as it is kept there.
pub fn kept_sound<T>(history: &[(f64, T)], end: f64) -> Option<&(f64, T)> {
    kept_nearest(history, end).map(|(h, _)| h)
}

/// [`kept_sound`], and whether it comes from before the last
/// [`SOUND_FULL_S`], where the sound is kept once a minute.
fn kept_nearest<T>(history: &[(f64, T)], end: f64) -> Option<(&(f64, T), bool)> {
    let i = history.partition_point(|h| h.0 <= end + 1e-9);
    let h = &history[i.checked_sub(1)?];
    let full_from = history.last().map_or(0.0, |l| l.0 - SOUND_FULL_S);
    let coarse = h.0 < full_from;
    let step = if coarse {
        SOUND_OLD_EVERY_S
    } else {
        crate::analysis_take::PROFILE_EVERY_S
    };
    (end - h.0 <= step + 0.5).then_some((h, coarse))
}

/// What the Tick Tock Profile shows for the moment `end`
/// ([`sound_at`]).
#[derive(Debug, PartialEq)]
pub enum SoundAt<'a, T> {
    /// The sound kept at `at`. Coarse when it comes from before the last
    /// [`SOUND_FULL_S`], kept once a minute, so `at` can be up to a minute
    /// before `end`.
    Kept { at: f64, coarse: bool, sound: &'a T },
    /// The window ending at `end` lies wholly in a masked stretch, or the
    /// window the sound kept for it was made over reaches into one:
    /// culled, never filled from either side.
    Masked,
    /// The beats heard reach to either side of the window, and none fall
    /// in it.
    NoBeats,
    /// No sound was kept for that moment.
    NotKept,
}

/// The sound `history` kept for the window of `window_s` seconds ending at
/// `end`, or why there is none: `end` itself or the whole window masked,
/// or the sound for it
/// made over a window (the `kept_s` seconds before its own time, as it was
/// kept) that reaches into a mask (`masked`, cleaned as
/// [`crate::session::masked_spans`] cleans them); or no beats in the
/// window while `beats` (times rising) reach to either side of it.
pub fn sound_at<'a, T>(
    history: &'a [(f64, T)],
    (end, window_s): (f64, f64),
    masked: &[(f64, f64)],
    beats: &[Beat],
    kept_s: impl Fn(&T) -> f64,
) -> SoundAt<'a, T> {
    let from = end - window_s.max(0.0);
    // The moment itself masked: masked, however little of the window is,
    // so the sound panes agree with the strip's hatching.
    if crate::session::in_mask(masked, end)
        || (window_s > 0.0 && crate::session::masked_within(masked, from, end) >= window_s - 1e-9)
    {
        return SoundAt::Masked;
    }
    if let Some(((at, sound), coarse)) = kept_nearest(history, end) {
        if kept_culled(*at, kept_s(sound), masked) {
            return SoundAt::Masked;
        }
        return SoundAt::Kept {
            at: *at,
            coarse,
            sound,
        };
    }
    let covered = beats.first().is_some_and(|b| b.time <= from)
        && beats.last().is_some_and(|b| b.time >= end);
    let i = beats.partition_point(|b| b.time <= from);
    let none_in = beats.get(i).is_none_or(|b| b.time > end);
    if covered && none_in {
        SoundAt::NoBeats
    } else {
        SoundAt::NotKept
    }
}

/// Whether a sound kept at `at`, made over the `kept_s` seconds before
/// it, is culled by `masked` ([`sound_at`]'s rule): `at` itself masked,
/// or its window reaching into a mask.
pub fn kept_culled(at: f64, kept_s: f64, masked: &[(f64, f64)]) -> bool {
    crate::session::in_mask(masked, at)
        || crate::session::masked_within(masked, at - kept_s.max(0.0), at) > 0.0
}

/// One side of [`ProfileAt::Averaged`]: its curve the beat-weighted
/// average of the stretches' curves ("average of N 2 s profiles", never a
/// median), its band the range of their bands (lowest p10 to highest
/// p90, "range of the 2 s bands"), and its marks measured on that curve as
/// on any profile; `stretches` the N averaged, covering `from_s` to
/// `to_s`. A side counts only the stretches that have it.
#[derive(Debug, Clone)]
pub struct SideAverage {
    pub profile: TickProfile,
    pub stretches: usize,
    /// Stretches in the window cut on another window than the latest
    /// one's ([`crate::amplitude::UnlockWindow`], #1924), so on another
    /// time axis, and left out of this average.
    pub other_window: usize,
    pub from_s: f64,
    pub to_s: f64,
}

/// The Tick Tock Profile over an Average Over window, built from the 2 s
/// stretch profiles a take kept without its sound ([`profile_at`], #979).
#[derive(Debug, Clone)]
pub enum ProfileAt {
    /// Each side over the stretches kept in the window that have it
    /// ([`SideAverage`]), or `None` for a side none of them has.
    Averaged(Box<[Option<SideAverage>; 2]>),
    /// The window's end, or all of it, is masked, or every stretch in it
    /// reaches into a mask or across a break: culled, never filled.
    Masked,
    /// The beats heard reach to either side of the window, and none fall
    /// in it.
    NoBeats,
    /// No stretch was kept in the window.
    NotKept,
}

/// The Tick Tock Profile for the Average Over window of `window_s`
/// seconds ending at `end` (#979, the math guide's method): the stretches
/// kept in it, never shorter than one stretch, by #636's one rule (a
/// stretch's midpoint in the window, [`crate::session::window_in`]), so
/// a window of one stretch always holds one wherever it ends; less those
/// that reach into a mask (`masked`, cleaned as
/// [`crate::session::masked_spans`] cleans them) or across a break, are
/// averaged side by side, weighted by their beats, on the time axis they
/// were kept on (each aligned on its own drop). Stretches whose curves
/// don't share the latest one's axis (cut on another window, #1924) are
/// left out, and counted ([`SideAverage::other_window`]). With none left, why: as
/// [`sound_at`] says it. `osc_period_s` and `cfg` measure the marks, as
/// [`from_snippets`] does.
pub fn profile_at(
    kept: &[crate::analysis_take::StretchProfiles],
    (end, window_s): (f64, f64),
    masked: &[(f64, f64)],
    breaks: &[crate::breaks::Break],
    beats: &[Beat],
    osc_period_s: f64,
    cfg: &AmplitudeConfig,
) -> ProfileAt {
    // The moment itself masked, or the whole window: masked, as `sound_at`
    // says, so the sound panes agree with the strip's hatching.
    let why = sound_at::<()>(&[], (end, window_s), masked, beats, |_| 0.0);
    if matches!(why, SoundAt::Masked) {
        return ProfileAt::Masked;
    }
    let every = crate::analysis_take::PROFILE_EVERY_S;
    let from = end - window_s.max(every);
    let whole = |p: &&crate::analysis_take::StretchProfiles| {
        crate::session::window_span_in(p.end_s - every, p.end_s, from, end)
    };
    let clean = |p: &&crate::analysis_take::StretchProfiles| {
        let start = p.end_s - every;
        !crate::session::in_mask(masked, p.end_s)
            && crate::session::masked_within(masked, start, p.end_s) <= 0.0
            && !crate::breaks::straddles(breaks, start, p.end_s)
    };
    let inside: Vec<_> = kept.iter().filter(whole).collect();
    let used: Vec<_> = inside.iter().copied().filter(clean).collect();
    if !used.is_empty() {
        let sides = [Side::A, Side::B].map(|side| {
            let each: Vec<(f64, &TickProfile)> = used
                .iter()
                .filter_map(|p| Some((p.end_s, p.sides[side as usize].as_ref()?)))
                .collect();
            averaged(&each, side)
        });
        let [(a, tick), (b, tock)] = sides.map(Option::unzip);
        let mut marked = mark_both([tick, tock], osc_period_s, cfg, [None; 2]).into_iter();
        let sides = [a, b].map(|s| {
            let profile = marked.next()??;
            Some(SideAverage { profile, ..s? })
        });
        return ProfileAt::Averaged(Box::new(sides));
    }
    // Stretches there, all culled, are masked; else as `sound_at` says.
    match why {
        _ if !inside.is_empty() => ProfileAt::Masked,
        SoundAt::NoBeats => ProfileAt::NoBeats,
        _ => ProfileAt::NotKept,
    }
}

/// One side's profiles averaged as [`profile_at`] says, its marks still to
/// be measured, or `None` with none to average. Those not on the latest's
/// time axis are left out and counted.
fn averaged(kept: &[(f64, &TickProfile)], side: Side) -> Option<(SideAverage, Unmarked)> {
    let latest = kept.last()?.1;
    let same = |(_, p): &&(f64, &TickProfile)| {
        p.median.len() == latest.median.len()
            && (p.t0_ms - latest.t0_ms).abs() < 1e-9
            && (p.step_ms - latest.step_ms).abs() < 1e-9
    };
    let all = kept.len();
    let kept: Vec<&(f64, &TickProfile)> = kept.iter().filter(same).collect();
    let other_window = all - kept.len();
    let first = kept.first()?.1;
    let every = crate::analysis_take::PROFILE_EVERY_S;
    let from_s = kept.first()?.0 - every;
    let to_s = kept.last()?.0;
    let each: Vec<&TickProfile> = kept.iter().map(|k| k.1).collect();
    let beats: usize = each.iter().map(|p| p.beats).sum();
    let n = first.median.len();
    let weight = |p: &TickProfile| p.beats.max(1) as f32 / beats.max(1) as f32;
    let median: Vec<f32> = (0..n)
        .map(|k| each.iter().map(|p| p.median[k] * weight(p)).sum())
        .collect();
    let p10 = (0..n)
        .map(|k| each.iter().map(|p| p.p10[k]).fold(f32::INFINITY, f32::min))
        .collect();
    let p90 = (0..n)
        .map(|k| {
            each.iter()
                .map(|p| p.p90[k])
                .fold(f32::NEG_INFINITY, f32::max)
        })
        .collect();
    // The marks are measured on the averaged curve at the stride it was
    // kept at, as `from_snippets` measures them on a template.
    let fs = 1000.0 / first.step_ms;
    let origin = (-first.t0_ms / first.step_ms).round().max(0.0) as usize;
    let profile = TickProfile {
        side,
        beats,
        t0_ms: first.t0_ms,
        step_ms: first.step_ms,
        floor: 0.0,
        unlock_ms: None,
        drop_ms: None,
        peak_ms: None,
        amplitude_deg: None,
        sound1_ms: None,
        sound2_ms: None,
        sound3_ms: None,
        drop_not_apart: false,
        median: median.clone(),
        p10,
        p90,
    };
    let unmarked = Unmarked {
        profile: profile.clone(),
        curve: median,
        fs,
        origin,
    };
    let average = SideAverage {
        profile,
        stretches: each.len(),
        other_window,
        from_s,
        to_s,
    };
    Some((average, unmarked))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SHORT: UnlockWindow = UnlockWindow::SHORT;
    use crate::amplitude::{min_amplitude_deg, MAX_AMPLITUDE_DEG};
    use crate::analysis::{analyze, AnalysisConfig};
    use crate::synth::{generate, SynthConfig};

    /// A side whose drop was not apart from a louder sound before it
    /// (#2641): `mark` keeps its edges and sets the flag, and it gives no
    /// amplitude at its lift or any other, while the same drop alone does.
    #[test]
    fn a_profile_whose_drop_is_not_apart_gives_no_amplitude_at_any_lift() {
        let fs = 48_000.0;
        let origin = (0.016 * fs) as usize;
        let curve = |louder: f64| -> Vec<f32> {
            (0..(0.02 * fs) as usize)
                .map(|i| {
                    let ms = (i as f64 - origin as f64) / fs * 1000.0;
                    let unlock = 0.3 * (-((ms + 6.0) / 0.15).powi(2)).exp();
                    let rise = if (-0.6..=0.0).contains(&ms) {
                        1.0 + ms / 0.6
                    } else if ms > 0.0 {
                        (-ms / 0.4).exp()
                    } else {
                        0.0
                    };
                    let before = louder * (-((ms + 0.65) / 0.25).powi(2)).exp();
                    (0.01 + unlock + rise + before) as f32
                })
                .collect()
        };
        let cfg = AmplitudeConfig::default();
        let osc = 0.25;
        let marked = |louder: f64| {
            let mut p = TickProfile {
                side: Side::A,
                beats: 10,
                t0_ms: -16.0,
                step_ms: 0.1,
                median: Vec::new(),
                p10: Vec::new(),
                p90: Vec::new(),
                floor: 0.0,
                unlock_ms: None,
                drop_ms: None,
                peak_ms: None,
                amplitude_deg: None,
                sound1_ms: None,
                sound2_ms: None,
                sound3_ms: None,
                drop_not_apart: false,
            };
            mark(&mut p, (&curve(louder), fs, origin), osc, &cfg, None);
            p
        };
        let alone = marked(0.0);
        assert!(!alone.drop_not_apart);
        assert!(alone.amplitude_deg.is_some(), "{alone:?}");
        let p = marked(1.6);
        assert!(p.drop_not_apart, "{p:?}");
        assert!(p.unlock_ms.is_some() && p.drop_ms.is_some());
        assert_eq!(p.amplitude_deg, None);
        for lift in [40.0, 52.0, 70.0] {
            assert_eq!(p.amplitude_at(osc, lift), None, "{lift}");
            assert_eq!(p.at_lift(osc, cfg.lift_deg, lift), None, "{lift}");
        }
    }

    /// A profile's amplitude at another lift is read again from its own
    /// edges through the gate, not scaled: a lift that takes it over
    /// [`crate::amplitude::MAX_AMPLITUDE_DEG`] drops it, and going back
    /// brings it back exactly (#1539). The floor is one unlock-to-drop
    /// time at every lift, so no lift takes a side under it (#2853).
    #[test]
    fn a_profiles_amplitude_follows_the_gate_at_a_new_lift() {
        let osc = 0.4;
        // The unlock-to-drop time that reads 340° at a 52° lift.
        let dt_s = osc / std::f64::consts::PI * (52.0_f64 / (2.0 * 340.0)).asin();
        let p = TickProfile {
            side: Side::A,
            beats: 10,
            t0_ms: -5.0,
            step_ms: 0.1,
            median: Vec::new(),
            p10: Vec::new(),
            p90: Vec::new(),
            floor: 0.0,
            unlock_ms: Some(1.0),
            drop_ms: Some(1.0 + dt_s * 1000.0),
            peak_ms: None,
            amplitude_deg: None,
            sound1_ms: None,
            sound2_ms: None,
            sound3_ms: None,
            drop_not_apart: false,
        };
        let at = |lift| p.amplitude_at(osc, lift);
        assert!((at(52.0).unwrap() - 340.0).abs() < 1e-9);
        // 340 × 60 / 52 is over the 380° top: a scale would keep it.
        assert_eq!(at(60.0), None);
        assert!((at(45.0).unwrap() - 340.0 * 45.0 / 52.0).abs() < 1e-9);
        let no_edges = TickProfile {
            drop_ms: None,
            ..p.clone()
        };
        assert_eq!(no_edges.amplitude_at(osc, 52.0), None);
    }

    /// A profile's amplitude it has is scaled and gated at the new lift,
    /// not the old (#2853): 90° at 59° reads 79.32° at 52°, over that
    /// lift's 74.3° floor, though under 59°'s 84.3°.
    #[test]
    fn a_profiles_amplitude_is_gated_at_the_new_lift() {
        let p = TickProfile {
            side: Side::A,
            beats: 10,
            t0_ms: -5.0,
            step_ms: 0.1,
            median: Vec::new(),
            p10: Vec::new(),
            p90: Vec::new(),
            floor: 0.0,
            unlock_ms: None,
            drop_ms: None,
            peak_ms: None,
            amplitude_deg: Some(90.0),
            sound1_ms: None,
            sound2_ms: None,
            sound3_ms: None,
            drop_not_apart: false,
        };
        let a = p.at_lift(0.25, 59.0, 52.0).expect("read at 52°");
        assert!((a - 90.0 * 52.0 / 59.0).abs() < 1e-9, "{a}");
        assert_eq!(format!("{a:.2}"), "79.32");
    }

    /// One side's good beats from `from_s` up to but not at `to_s`, each
    /// cut out where [`snippet`] cuts it.
    #[test]
    fn a_sides_snippets_are_its_good_beats_in_the_stretch() {
        let fs = 1000.0;
        let env: Vec<f32> = (0..2000).map(|i| i as f32).collect();
        let beats: Vec<Beat> = (0..11)
            .map(|i| Beat {
                index: i,
                time: 0.5 + 0.1 * i as f64,
                quality: if i == 4 { 0.0 } else { 1.0 },
            })
            .collect();
        let (from, to) = (beats[2].time, beats[7].time);
        let at = |side, idx: &[usize]| {
            let got: Vec<*const f32> = side_snippets(&env, fs, &beats, side, (from, to), SHORT)
                .iter()
                .map(|s| s.as_ptr())
                .collect();
            let want: Vec<*const f32> = idx
                .iter()
                .map(|&i| snippet(&env, fs, beats[i].time, SHORT).unwrap().as_ptr())
                .collect();
            assert_eq!(got, want, "{side:?}");
        };
        // Even beats 2 and 6 (4 is not good); odd 3 and 5 (7 is at the end).
        at(Side::A, &[2, 6]);
        at(Side::B, &[3, 5]);
    }

    #[test]
    fn a_bump_before_sound_1_is_not_the_unlock_when_guided() {
        // Twelve beats whose envelope has a bump of noise 15 ms before the
        // drop, sound 1 at 8 ms and the drop at the beat time.
        let fs = 48_000.0;
        let len = template_len(fs, SHORT);
        let origin = SHORT.origin(fs);
        let pulse = |i: usize, at_ms: f64, h: f32| {
            let d = (i as f64 - origin as f64) / fs * 1000.0 - at_ms;
            h * (-(d / 0.3).powi(2)).exp() as f32
        };
        let snips: Vec<Vec<f32>> = (0..12)
            .map(|k| {
                (0..len)
                    .map(|i| {
                        0.01 + 0.001 * ((i * 7 + k * 13) % 5) as f32
                            + pulse(i, -15.0, 0.2)
                            + pulse(i, -8.0, 0.3)
                            + pulse(i, 0.0, 1.0)
                    })
                    .collect()
            })
            .collect();
        let snips: Vec<&[f32]> = snips.iter().map(Vec::as_slice).collect();
        let cfg = AmplitudeConfig::default();
        let unlock = |guide| {
            from_snippets(&snips, fs, Side::B, 0.25, &cfg, guide, SHORT)
                .and_then(|p| p.unlock_ms)
                .expect("an unlock")
        };
        assert!(unlock(None) < -14.0, "unguided, the bump: {}", unlock(None));
        // Guided by where the reading put the unlock, sound 1.
        let u = unlock(Some(-8.3));
        assert!((-8.8..-7.8).contains(&u), "guided: {u}");
    }

    /// #3379: sound 1 is timed from the profile's own Unlock, the guided
    /// one, never from a bump the unguided edge would take (the beats of
    /// [`a_bump_before_sound_1_is_not_the_unlock_when_guided`]).
    #[test]
    fn a_guided_profiles_sound_1_is_at_its_unlock_not_the_bump() {
        let fs = 48_000.0;
        let len = template_len(fs, SHORT);
        let origin = SHORT.origin(fs);
        let pulse = |i: usize, at_ms: f64, h: f32| {
            let d = (i as f64 - origin as f64) / fs * 1000.0 - at_ms;
            h * (-(d / 0.3).powi(2)).exp() as f32
        };
        let snips: Vec<Vec<f32>> = (0..12)
            .map(|k| {
                (0..len)
                    .map(|i| {
                        0.01 + 0.001 * ((i * 7 + k * 13) % 5) as f32
                            + pulse(i, -15.0, 0.2)
                            + pulse(i, -8.0, 0.3)
                            + pulse(i, 0.0, 1.0)
                    })
                    .collect()
            })
            .collect();
        let snips: Vec<&[f32]> = snips.iter().map(Vec::as_slice).collect();
        let cfg = AmplitudeConfig::default();
        let p =
            from_snippets(&snips, fs, Side::B, 0.25, &cfg, Some(-8.3), SHORT).expect("a profile");
        let (u, s1) = (
            p.unlock_ms.expect("an unlock"),
            p.sound1_ms.expect("sound 1"),
        );
        assert!(
            (u - 0.5..=u + 1.0).contains(&s1),
            "sound 1 {s1}, unlock {u}"
        );
    }

    /// Norm 261 on #3376: the quick-listen guide clip, opened, with the
    /// profile cut as the app cuts it at each strip end ([`profiles_from_audio`]
    /// on the last `profile_s` of beats, by the amplitude windows' guides
    /// and template). Over 45 to 53 s the tick's unlock is too faint on a
    /// few beats to cross, and a later sound, about 3 ms after its guide,
    /// was taken for it: a 5.1 ms Unlock to Drop. As the amplitude windows
    /// do ([`crate::amplitude::later_sound`]), a sound 1 later than the
    /// guide by more than the late margin is not the unlock: that side
    /// has no Unlock, and keeps its drop and its curve.
    #[test]
    fn a_later_sound_is_not_the_profiles_unlock() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
        let audio = crate::audio::load(&clip).expect("the guide clip");
        let fs = audio.sample_rate as f64;
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let live = LiveAnalyzer::from_log(log, LiveConfig::default());
        let bph = live.bph().expect("a rate");
        let period = 7200.0 / bph as f64;
        let late_ms = 2.0;
        let (mut tick_withheld_at_46, mut steps) = (false, 0);
        for k in 0..=32 {
            let end = 45.0 + 0.25 * f64::from(k);
            let from = end - live.config().profile_s;
            let (a0, a1) = (from - 0.05, end + 0.05);
            let beats: Vec<Beat> = (live.beats().iter())
                .filter(|b| b.time >= from && b.time < end)
                .map(|b| Beat {
                    time: b.time - a0,
                    ..*b
                })
                .collect();
            let x = &audio.samples[(a0 * fs) as usize..(a1 * fs) as usize];
            let guides = live.profile_guides_at(end);
            let win = live.profile_window_at(end, period / 2.0);
            let cfg = &live.config().analysis;
            let ps = profiles_from_audio(x, fs, &beats, period, cfg, (guides, win));
            for (p, g) in ps.iter().zip(guides) {
                let (Some(p), Some(g)) = (p, g) else { continue };
                assert!(!p.median.is_empty() && p.drop_ms.is_some(), "{end}");
                if let Some(u) = p.unlock_ms {
                    assert!(
                        u <= g + late_ms,
                        "{end} s {:?}: unlock {u} guide {g}",
                        p.side
                    );
                }
            }
            // The tock's unlock is found at every step.
            let tock = ps[1].as_ref().and_then(|p| p.unlock_ms);
            assert!(tock.is_some(), "{end} s: no tock unlock");
            if k == 4 {
                tick_withheld_at_46 = ps[0].as_ref().is_some_and(|p| p.unlock_ms.is_none());
            }
            steps += 1;
        }
        assert_eq!(steps, 33);
        assert!(
            tick_withheld_at_46,
            "46.0 s: the tick's unlock is a later sound"
        );
    }

    /// #3379 (Walter 291, Norm 261's note on #3378): sounds 1 and 2 are
    /// found from the unlock, so they are timed from the profile's own
    /// Unlock, and go with it. The guide clip, opened, cut as the app cuts
    /// it every 0.25 s from 45 to 53 s: where a side has no Unlock (the
    /// tick at 46.0 s), it has no sound 1 or 2, but keeps its drop's sound
    /// 3; where it has one, sound 1 starts at it.
    #[test]
    fn a_profiles_sounds_go_with_its_unlock() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
        let audio = crate::audio::load(&clip).expect("the guide clip");
        let fs = audio.sample_rate as f64;
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let live = LiveAnalyzer::from_log(log, LiveConfig::default());
        let period = 7200.0 / live.bph().expect("a rate") as f64;
        let (mut withheld, mut found) = (0, 0);
        for k in 0..=32 {
            let end = 45.0 + 0.25 * f64::from(k);
            let from = end - live.config().profile_s;
            let (a0, a1) = (from - 0.05, end + 0.05);
            let beats: Vec<Beat> = (live.beats().iter())
                .filter(|b| b.time >= from && b.time < end)
                .map(|b| Beat {
                    time: b.time - a0,
                    ..*b
                })
                .collect();
            let x = &audio.samples[(a0 * fs) as usize..(a1 * fs) as usize];
            let guides = live.profile_guides_at(end);
            let win = live.profile_window_at(end, period / 2.0);
            let cfg = &live.config().analysis;
            let ps = profiles_from_audio(x, fs, &beats, period, cfg, (guides, win));
            for p in ps.iter().flatten() {
                let marks = [p.unlock_ms, p.sound1_ms, p.sound2_ms, p.sound3_ms];
                let at = format!("{end} s {:?}: unlock, sounds 1-3 {marks:?}", p.side);
                assert!(p.sound3_ms.is_some(), "no drop sound at {at}");
                let Some(u) = p.unlock_ms else {
                    assert!(p.sound1_ms.is_none() && p.sound2_ms.is_none(), "{at}");
                    withheld += 1;
                    if k == 4 {
                        assert_eq!(p.side, Side::A, "the tick is withheld at 46.0 s");
                    }
                    continue;
                };
                // Sound 1 starts at the unlock edge: its halfway crossing
                // lies from 0.5 ms before it to 1 ms after, as the shape
                // module looks for it.
                if let Some(s1) = p.sound1_ms {
                    assert!((u - 0.5..=u + 1.0).contains(&s1), "{at}");
                    found += 1;
                }
            }
        }
        assert!(
            withheld > 0 && found > 0,
            "withheld {withheld}, found {found}"
        );
    }

    /// Norm 261 on #3383: a profile's guide comes only from a window that
    /// read that side's amplitude. In the guide clip, opened, the windows
    /// at 36 to 38 s (tock) and 68 to 70 s (tick) read their unlock on an
    /// early bump at about -13 ms and withheld the side; over the next
    /// 2 s the guide is the neighbours' (about -8.7 ms), and the profile
    /// cut as the app cuts it has an Unlock and a sound 1, but for one
    /// end.
    #[test]
    fn a_guide_comes_only_from_a_window_that_read_the_side() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
        let audio = crate::audio::load(&clip).expect("the guide clip");
        let fs = audio.sample_rate as f64;
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let live = LiveAnalyzer::from_log(log, LiveConfig::default());
        let period = 7200.0 / live.bph().expect("a rate") as f64;
        // (first strip end, side index: 0 tick, 1 tock)
        for (start, k) in [(38.0, 1), (70.0, 0)] {
            for i in 0..8 {
                let end: f64 = start + 0.25 * f64::from(i);
                let guides = live.profile_guides_at(end);
                let g = guides[k].expect("a guide");
                assert!((-9.7..=-7.7).contains(&g), "guide {g} ms at {end} s");
                let from = end - live.config().profile_s;
                let (a0, a1) = (from - 0.05, end + 0.05);
                let beats: Vec<Beat> = (live.beats().iter())
                    .filter(|b| b.time >= from && b.time < end)
                    .map(|b| Beat {
                        time: b.time - a0,
                        ..*b
                    })
                    .collect();
                let x = &audio.samples[(a0 * fs) as usize..(a1 * fs) as usize];
                let win = live.profile_window_at(end, period / 2.0);
                let cfg = &live.config().analysis;
                let ps = profiles_from_audio(x, fs, &beats, period, cfg, (guides, win));
                let side = [Side::A, Side::B][k];
                let p = (ps.iter().flatten())
                    .find(|p| p.side == side)
                    .expect("a profile");
                let at = format!("{end} s {side:?}: unlock {:?}", p.unlock_ms);
                // At 71.0 s the tick's own edge, guided right, still lands
                // on the bump (about -12 ms), so it has none (#3395).
                // Every other end has both.
                let read = (end, k) != (71.0, 0);
                assert_eq!(p.unlock_ms.is_some(), read, "{at}");
                assert_eq!(p.sound1_ms.is_some(), read, "{at}");
            }
        }
    }

    /// Whether both sides of `ps` show an Unlock to Drop, and, where the
    /// two lie further apart than the share, that the one farther from its
    /// guide lies within the share of its guide's (Norm 262 on #3717).
    fn both_show(ps: &[Option<TickProfile>; 2], guides: [Option<f64>; 2], at: &str) -> bool {
        let read = |k: usize| {
            let p = ps[k].as_ref()?;
            let drop = p.drop_ms?;
            Some((drop - p.unlock_ms?, drop - guides[k]?))
        };
        let (Some(e), Some(o)) = (read(0), read(1)) else {
            return false;
        };
        let agree = |(a, b)| sides_agree(a, b, 1.0, SIDES_UNLOCK_AGREE_SHARE);
        let far = [e, o]
            .into_iter()
            .max_by(|a, b| (a.0 - a.1).abs().total_cmp(&(b.0 - b.1).abs()));
        let far = far.expect("two sides");
        assert!(agree((e.0, o.0)) || agree(far), "{e:?} and {o:?} ms {at}");
        true
    }

    /// Norm 262's ruling on #3395: a profile never shows a side whose
    /// Unlock to Drop is off both the other side's and its own guide's. The
    /// guide clip, opened, cut as the app cuts it every 0.25 s from 45 to
    /// 79.75 s. At 71.0 s the tick's edge lands on a bump 3.6 ms before its
    /// guide: it has no Unlock, and with it no sounds 1 and 2 and no
    /// amplitude at any lift, but keeps its Drop; the tock keeps all. At
    /// 53.75 s it is the tock's guide that is off, and both stay.
    #[test]
    fn a_profiles_sides_unlock_alike_or_one_has_no_unlock() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
        let audio = crate::audio::load(&clip).expect("the guide clip");
        let fs = audio.sample_rate as f64;
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let live = LiveAnalyzer::from_log(log, LiveConfig::default());
        let period = 7200.0 / live.bph().expect("a rate") as f64;
        let mut both = 0;
        for k in 0..140 {
            let end = 45.0 + 0.25 * f64::from(k);
            let from = end - live.config().profile_s;
            let (a0, a1) = (from - 0.05, end + 0.05);
            let beats: Vec<Beat> = (live.beats().iter())
                .filter(|b| b.time >= from && b.time < end)
                .map(|b| Beat {
                    time: b.time - a0,
                    ..*b
                })
                .collect();
            let x = &audio.samples[(a0 * fs) as usize..(a1 * fs) as usize];
            let guides = live.profile_guides_at(end);
            let win = live.profile_window_at(end, period / 2.0);
            let cfg = &live.config().analysis;
            let ps = profiles_from_audio(x, fs, &beats, period, cfg, (guides, win));
            let [Some(a), Some(b)] = &ps else {
                panic!("a side with no profile at {end} s");
            };
            both += usize::from(both_show(&ps, guides, &format!("at {end} s")));
            if end == 53.75 {
                assert!(a.unlock_ms.is_some() && b.unlock_ms.is_some());
            }
            if end == 71.0 {
                let marks = [a.unlock_ms, a.sound1_ms, a.sound2_ms, a.amplitude_deg];
                assert_eq!(marks, [None; 4], "the tick");
                assert_eq!(a.at_lift(period, cfg.amplitude.lift_deg, 60.0), None);
                assert!(a.drop_ms.is_some() && a.sound3_ms.is_some(), "its drop");
                let u = b.unlock_ms.expect("the tock's unlock");
                assert!((-9.3..=-8.8).contains(&u), "{u}");
                assert!(b.sound1_ms.is_some() && b.amplitude_deg.is_some());
            }
        }
        // Nor is it withheld far and wide: most ends keep both.
        assert!(both >= 100, "{both} of 140 with both");
    }

    /// Nor does the profile heard live, the same clip fed as the app feeds
    /// it (Vernon 412 on #3717).
    #[test]
    fn a_live_profiles_sides_unlock_alike_too() {
        use crate::live::{LiveAnalyzer, LiveConfig};
        let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
        let audio = crate::audio::load(&clip).expect("the guide clip");
        let mut live = LiveAnalyzer::new(audio.sample_rate, LiveConfig::default());
        let mut both = 0;
        for (n, block) in (audio.samples.chunks(audio.sample_rate as usize / 10)).enumerate() {
            live.push(block);
            let guides = live.profile_guides_at(f64::INFINITY);
            let at = format!("after block {n}");
            both += usize::from(both_show(live.tick_profiles(), guides, &at));
        }
        assert!(both >= 400, "{both} reads with both");
    }

    /// Which side goes, and when neither does ([`sides_alike`]): the one
    /// farther from its own guide, whichever that is; none where the two
    /// lie within the share, or that one within it of its guide's, where a side has no guide to be judged by,
    /// or on a co-axial, whose sides end on different events.
    #[test]
    fn the_side_farther_from_its_guide_has_no_unlock() {
        let side = |side: Side, unlock: f64| TickProfile {
            side,
            beats: 10,
            t0_ms: -20.0,
            step_ms: 0.1,
            median: Vec::new(),
            p10: Vec::new(),
            p90: Vec::new(),
            floor: 0.0,
            unlock_ms: Some(unlock),
            drop_ms: Some(-0.6),
            peak_ms: None,
            amplitude_deg: Some(250.0),
            sound1_ms: Some(unlock),
            sound2_ms: Some(-6.0),
            sound3_ms: Some(0.0),
            drop_not_apart: false,
        };
        let lever = AmplitudeConfig::default();
        let coaxial = AmplitudeConfig {
            escapement: crate::escapement::Escapement::CoAxial,
            ..lever
        };
        let kept = |unlocks: [f64; 2], guides: [Option<f64>; 2], cfg: &AmplitudeConfig| {
            let sides = [
                Some(side(Side::A, unlocks[0])),
                Some(side(Side::B, unlocks[1])),
            ];
            sides_alike(sides, guides, cfg).map(|p| {
                let p = p.expect("a profile");
                assert_eq!(p.unlock_ms.is_some(), p.amplitude_deg.is_some());
                assert_eq!(p.unlock_ms.is_some(), p.sound1_ms.is_some());
                assert_eq!(p.unlock_ms.is_some(), p.sound2_ms.is_some());
                assert!(p.drop_ms.is_some() && p.sound3_ms.is_some());
                p.unlock_ms.is_some()
            })
        };
        let guides = [Some(-8.4), Some(-8.8)];
        assert_eq!(kept([-12.0, -9.1], guides, &lever), [false, true]);
        assert_eq!(kept([-8.5, -12.0], guides, &lever), [true, false]);
        // The shorter one, when it is the one off its guide.
        assert_eq!(kept([-8.5, -6.5], guides, &lever), [true, false]);
        assert_eq!(kept([-8.5, -9.1], guides, &lever), [true, true]);
        // A healthy watch whose sides differ, as its guides do.
        let unequal = [Some(-9.9), Some(-8.1)];
        assert_eq!(kept([-10.0, -8.0], unequal, &lever), [true, true]);
        for no in [[None, None], [Some(-8.4), None], [None, Some(-8.8)]] {
            assert_eq!(kept([-12.0, -9.1], no, &lever), [true, true]);
        }
        assert_eq!(kept([-12.0, -9.1], guides, &coaxial), [true, true]);
    }

    /// A profile's amplitude passes the gate a window's side does
    /// ([`side_deg`]): read at a lift that puts the beat outside the
    /// gate at that lift, it is withheld, though its edges stay.
    #[test]
    fn a_profiles_amplitude_outside_the_gate_is_withheld() {
        let fs = 48_000.0;
        let len = template_len(fs, SHORT);
        let origin = SHORT.origin(fs);
        let pulse = |i: usize, at_ms: f64, h: f32| {
            let d = (i as f64 - origin as f64) / fs * 1000.0 - at_ms;
            h * (-(d / 0.3).powi(2)).exp() as f32
        };
        let snips: Vec<Vec<f32>> = (0..12)
            .map(|k| {
                (0..len)
                    .map(|i| {
                        0.01 + 0.001 * ((i * 7 + k * 13) % 5) as f32
                            + pulse(i, -8.0, 0.3)
                            + pulse(i, 0.0, 1.0)
                    })
                    .collect()
            })
            .collect();
        let snips: Vec<&[f32]> = snips.iter().map(Vec::as_slice).collect();
        let osc = 0.25;
        let at = |lift_deg: f64| {
            let cfg = AmplitudeConfig {
                lift_deg,
                ..AmplitudeConfig::default()
            };
            let p = from_snippets(&snips, fs, Side::B, osc, &cfg, Some(-8.3), SHORT)
                .expect("a profile");
            let t = (p.drop_ms.expect("a drop") - p.unlock_ms.expect("an unlock")) / 1000.0;
            (
                p.amplitude_deg,
                crate::amplitude::amplitude_deg(t, osc, lift_deg),
            )
        };
        let (kept, raw) = at(52.0);
        assert!(
            (min_amplitude_deg(52.0)..=MAX_AMPLITUDE_DEG).contains(&raw),
            "{raw}"
        );
        assert!(
            (kept.expect("in the gate") - raw).abs() < 1e-6,
            "{kept:?} {raw}"
        );
        // About 259° at 52°: over 380° at 80° and 200°. No lift takes it
        // under the floor, one unlock-to-drop time at every lift (#2853).
        for lift in [80.0, 200.0] {
            let (kept, raw) = at(lift);
            assert!(
                !(min_amplitude_deg(lift)..=MAX_AMPLITUDE_DEG).contains(&raw),
                "{lift}: {raw}"
            );
            assert_eq!(kept, None, "{lift}° lift reads {raw}°");
        }
    }

    #[test]
    fn profile_marks_match_the_amplitude_reading() {
        let sc = SynthConfig {
            duration_s: 12.0,
            ..SynthConfig::default()
        };
        let audio = generate(&sc, |_| 280.0, |_| 0.0);
        let fs = audio.sample_rate as f64;
        let cfg = AnalysisConfig::default();
        let a = analyze(&audio, &cfg);
        let beat = 3600.0 / a.summary.bph as f64;
        let [pa, pb] = profiles_from_audio(
            &audio.samples,
            fs,
            &a.beats,
            2.0 * beat,
            &cfg,
            ([None, None], SHORT),
        );
        for p in [pa.unwrap(), pb.unwrap()] {
            assert!(p.beats > 20, "{} beats", p.beats);
            assert_eq!(p.median.len(), p.p10.len());
            assert!((p.t0_ms + SHORT.pre_s * 1000.0).abs() < 1e-9);
            let (u, d) = (p.unlock_ms.unwrap(), p.drop_ms.unwrap());
            assert!(u < d && d.abs() < 1.5, "unlock {u} drop {d}");
            let amp = p.amplitude_deg.unwrap();
            assert!((amp - 280.0).abs() < 10.0, "amplitude {amp}");
            assert!(p.p10.iter().zip(&p.p90).all(|(a, b)| a <= b));
            assert!(p.sound3_ms.is_some());
        }
    }

    /// Twenty seconds of a synthetic watch at 280°, kept as an
    /// analysis-only take keeps it: both sides' profiles every 2 s.
    fn kept_stretches() -> (Vec<crate::analysis_take::StretchProfiles>, Vec<Beat>, f64) {
        kept_stretches_on(|_, _| SHORT)
    }

    /// As [`kept_stretches`], each stretch cut on the window `w` gives for
    /// its end and the oscillation period.
    fn kept_stretches_on(
        w: impl Fn(f64, f64) -> UnlockWindow,
    ) -> (Vec<crate::analysis_take::StretchProfiles>, Vec<Beat>, f64) {
        let sc = SynthConfig {
            duration_s: 20.0,
            ..SynthConfig::default()
        };
        let audio = generate(&sc, |_| 280.0, |_| 0.0);
        let fs = audio.sample_rate as f64;
        let cfg = AnalysisConfig::default();
        let a = analyze(&audio, &cfg);
        let osc = 2.0 * 3600.0 / a.summary.bph as f64;
        let env = envelope(&audio.samples, fs, &cfg.envelope);
        let kept = (1..=10)
            .map(|k| {
                let end_s = 2.0 * k as f64;
                crate::analysis_take::StretchProfiles {
                    end_s,
                    signal: None,
                    sides: profiles(
                        &env,
                        fs,
                        &a.beats,
                        osc,
                        end_s - 2.0,
                        end_s,
                        &cfg.amplitude,
                        w(end_s, osc),
                    ),
                }
            })
            .collect();
        (kept, a.beats, osc)
    }

    /// Stretches cut on two windows (#1924) are never averaged together:
    /// the window averages those on the latest stretch's window, on its
    /// time axis, and counts the others it leaves out.
    #[test]
    fn a_window_averages_the_latest_window_s_stretches_and_counts_the_rest() {
        let (kept, beats, osc) = kept_stretches_on(|end_s, osc| match end_s > 16.0 {
            true => UnlockWindow::long(osc),
            false => SHORT,
        });
        let cfg = AmplitudeConfig::default();
        let ProfileAt::Averaged(sides) =
            profile_at(&kept, (20.0, 10.0), &[], &[], &beats, osc, &cfg)
        else {
            panic!("no profile");
        };
        let t0 = |k: usize, i: usize| kept[k].sides[i].as_ref().unwrap().t0_ms;
        for (i, a) in sides.iter().enumerate() {
            let a = a.as_ref().expect("both sides");
            assert!(t0(9, i) < t0(0, i) - 1.0, "the long window starts earlier");
            assert_eq!((a.stretches, a.other_window), (2, 3));
            assert_eq!((a.from_s, a.to_s), (16.0, 20.0));
            assert!((a.profile.t0_ms - t0(9, i)).abs() < 1e-9);
        }
    }

    /// The Average Over window from kept 2 s profiles (#979): the
    /// stretches in it averaged by their beats, the band the range of
    /// theirs, the marks measured on the average; stretches in a mask or
    /// across a break culled, never filled.
    #[test]
    fn a_window_of_kept_profiles_averages_the_stretches_in_it() {
        let (kept, beats, osc) = kept_stretches();
        let cfg = AmplitudeConfig::default();
        let at = |window: (f64, f64), masked: &[(f64, f64)], breaks: &[crate::breaks::Break]| {
            profile_at(&kept, window, masked, breaks, &beats, osc, &cfg)
        };
        let ProfileAt::Averaged(sides) = at((20.0, 10.0), &[], &[]) else {
            panic!("no profile");
        };
        let used = &kept[5..];
        for (i, a) in sides.iter().enumerate() {
            let a = a.as_ref().expect("both sides");
            assert_eq!((a.stretches, a.from_s, a.to_s), (5, 10.0, 20.0));
            let p = &a.profile;
            let each: Vec<&TickProfile> =
                used.iter().map(|s| s.sides[i].as_ref().unwrap()).collect();
            assert_eq!(p.beats, each.iter().map(|e| e.beats).sum::<usize>());
            let k = p.median.len() / 2;
            let weighted = |f: &dyn Fn(&TickProfile) -> f64| {
                each.iter().map(|e| f(e) * e.beats as f64).sum::<f64>() / p.beats as f64
            };
            let want = weighted(&|e| e.median[k] as f64) as f32;
            assert!((p.median[k] - want).abs() < 1e-5 * want.abs().max(1.0));
            let lo = each.iter().map(|e| e.p10[k]).fold(f32::INFINITY, f32::min);
            let hi = each
                .iter()
                .map(|e| e.p90[k])
                .fold(f32::NEG_INFINITY, f32::max);
            assert_eq!((p.p10[k], p.p90[k]), (lo, hi));
            // The marks on the average read what the stretches read.
            let amp = p.amplitude_deg.expect("an amplitude");
            let theirs = weighted(&|e| e.amplitude_deg.unwrap());
            assert!(
                (amp - theirs).abs() < 2.0,
                "amplitude {amp}, theirs {theirs}"
            );
            let (u, d) = (p.unlock_ms.unwrap(), p.drop_ms.unwrap());
            let theirs = weighted(&|e| e.drop_ms.unwrap());
            assert!((d - theirs).abs() < 0.2, "drop {d}, theirs {theirs}");
            assert!(u < d && p.sound3_ms.is_some());
        }
        let count = |r: ProfileAt| match r {
            ProfileAt::Averaged(sides) => sides.map(|s| s.map_or(0, |s| s.stretches)),
            other => panic!("{other:?}"),
        };
        // A stretch with no tock counts for the tick alone.
        let mut no_tock = kept.clone();
        no_tock[7].sides[1] = None;
        let one_side = profile_at(&no_tock, (20.0, 10.0), &[], &[], &beats, osc, &cfg);
        assert_eq!(count(one_side), [5, 4]);
        // Shorter than a stretch: the one stretch ending there.
        assert_eq!(count(at((20.0, 0.5), &[], &[])), [1, 1]);
        // Off the 2 s grid, a stretch belongs where its midpoint is (#636,
        // Walter): one in 2 s, five in 10 s, wherever the window ends.
        assert_eq!(count(at((19.3, 2.0), &[], &[])), [1, 1]);
        assert_eq!(count(at((19.3, 10.0), &[], &[])), [5, 5]);
        let ProfileAt::Averaged(sides) = at((19.3, 2.0), &[], &[]) else {
            panic!("no profile");
        };
        let s = sides[0].as_ref().unwrap();
        assert_eq!((s.from_s, s.to_s), (18.0, 20.0));
        // That one stretch masked: masked.
        assert!(matches!(
            at((19.3, 2.0), &[(19.5, 19.8)], &[]),
            ProfileAt::Masked
        ));
        // A mask in 13 to 13.5 s and a break at 15.5 s cull 12-14 and 14-16.
        let brk = crate::breaks::Break {
            audio_s: 15.5,
            gap_s: 1.0,
        };
        assert_eq!(count(at((20.0, 10.0), &[(13.0, 13.5)], &[brk])), [3, 3]);
        // All of it culled: masked; nothing kept there: not kept.
        assert!(matches!(
            at((20.0, 4.0), &[(16.5, 17.0), (18.5, 19.0)], &[]),
            ProfileAt::Masked
        ));
        assert!(matches!(
            at((20.0, 10.0), &[(19.0, 20.5)], &[]),
            ProfileAt::Masked
        ));
        assert!(matches!(at((60.0, 10.0), &[], &[]), ProfileAt::NotKept));
        // No beats heard in 10 to 14 s, with beats either side: no beats.
        let quiet: Vec<Beat> = beats
            .iter()
            .filter(|b| !(10.0..14.0).contains(&b.time))
            .cloned()
            .collect();
        let none = profile_at(&[], (14.0, 4.0), &[], &[], &quiet, osc, &cfg);
        assert!(matches!(none, ProfileAt::NoBeats), "{none:?}");
    }

    #[test]
    fn a_whole_history_thinned_once_keeps_what_thinning_as_it_grew_keeps() {
        // 80 h of sound every 2 s, as an analysis-only take keeps it.
        let all: Vec<(f64, ())> = (0..=144_000).map(|k| (2.0 * k as f64, ())).collect();
        let mut grown = Vec::new();
        for &e in &all {
            grown.push(e);
            thin_sound(&mut grown);
        }
        let mut once = all.clone();
        thin_sound(&mut once);
        assert!(once.len() < 7_000, "{}", once.len());
        let times = |h: &[(f64, ())]| h.iter().map(|e| e.0).collect::<Vec<_>>();
        assert_eq!(times(&once), times(&grown));
    }

    /// The profile for a moment is the sound kept for it, coarse before the
    /// last hour; or why there is none: masked (the window, or the sound
    /// kept for it), no beats where the beats heard reach, or not kept.
    #[test]
    fn the_sound_at_a_moment_is_kept_masked_beatless_or_not_kept() {
        let mut h: Vec<(f64, u32)> = (0..=3000).map(|k| (2.0 * k as f64, k)).collect();
        thin_sound(&mut h);
        let beat = |t: f64| Beat {
            index: (t * 8.0) as i64,
            time: t,
            quality: 1.0,
        };
        // Beats from 0 s to 6000 s, with none from 2000 s to 2100 s.
        let beats: Vec<Beat> = (0..48_000)
            .map(|k| k as f64 / 8.0)
            .filter(|t| !(2000.0..2100.0).contains(t))
            .map(beat)
            .collect();
        let kept = |at: f64, coarse: bool| SoundAt::Kept {
            at,
            coarse,
            sound: &h.iter().find(|e| e.0 == at).unwrap().1,
        };
        // Each sound kept over the 10 s before its time.
        fn at<'a>(
            h: &'a [(f64, u32)],
            end: f64,
            masked: &[(f64, f64)],
            beats: &[Beat],
        ) -> SoundAt<'a, u32> {
            sound_at(h, (end, 10.0), masked, beats, |_| 10.0)
        }
        assert_eq!(at(&h, 5999.0, &[], &beats), kept(5998.0, false));
        // Before the last hour the sound is kept once a minute.
        assert_eq!(at(&h, 1290.0, &[], &beats), kept(1260.0, true));
        // A window wholly masked, the sound kept for it in a mask, or made
        // over a window that reaches into one (6 s of 5094 to 5104 here).
        let masked = [(5000.0, 5100.0)];
        assert_eq!(at(&h, 5050.0, &masked, &beats), SoundAt::Masked);
        assert_eq!(at(&h, 5101.0, &masked, &beats), SoundAt::Masked);
        assert_eq!(at(&h, 5104.0, &masked, &beats), SoundAt::Masked);
        // The moment itself just inside a mask, its window mostly before
        // it and a sound kept from before the mask nearest: masked.
        let early: Vec<(f64, u32)> = h.iter().filter(|e| e.0 < 5000.0).copied().collect();
        assert_eq!(at(&early, 5000.5, &masked, &beats), SoundAt::Masked);
        // A mask that today's window reaches into but the 10 s the sound
        // was kept over doesn't: clear.
        let partly = sound_at(&h, (5112.0, 20.0), &masked, &beats, |_| 10.0);
        assert_eq!(partly, kept(5112.0, false));
        // Kept over a shorter window then (Average Over 2 s): what it was
        // made over decides, not today's window.
        let short = sound_at(&h, (5104.0, 10.0), &masked, &beats, |_| 2.0);
        assert_eq!(short, kept(5104.0, false));
        // Nothing kept: no beats in the window where the beats reach, else not kept.
        let gappy: Vec<(f64, u32)> = h.iter().filter(|e| e.0 < 2000.0).copied().collect();
        assert_eq!(at(&gappy, 2080.0, &[], &beats), SoundAt::NoBeats);
        assert_eq!(at(&gappy, 2200.0, &[], &beats), SoundAt::NotKept);
        assert_eq!(at(&h, 9000.0, &[], &beats), SoundAt::NotKept);
        assert_eq!(at(&h, -5.0, &[], &[]), SoundAt::NotKept);
    }
}
