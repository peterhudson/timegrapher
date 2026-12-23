//! Naming the sides of the beat across a jump.

use super::Beat;
use crate::dsp::median_f32;

/// The sound of each side of the beat over a stretch: the median envelope
/// around the even-numbered beats and around the odd-numbered ones, each
/// scaled to a peak of 1. Tick and Tock seldom sound the same, so after a
/// jump in the beats (listening paused, the computer suspended) the sides
/// are told apart by their sound rather than by counting.
#[derive(Debug, Clone, PartialEq)]
pub struct SideSounds {
    pub even: Vec<f32>,
    pub odd: Vec<f32>,
}

/// Beats on each side a stretch needs before its sides are compared: a
/// side check reads the first this many good beats of each side after a
/// jump, and with fewer before it the count stands. A take's sides are
/// named once this many steady beats of each side are heard
/// ([`SideCheck`], #3041).
pub const MIN_SIDE_BEATS: usize = 16;
/// Good beats of each side a side check reads before a jump: at most the
/// last this many. Naming a take's sides waits for [`MIN_SIDE_BEATS`],
/// not this many (#3041).
pub const SIDE_BEATS: usize = 2 * MIN_SIDE_BEATS;
/// A beat whose sound a side check reads is better than this
/// ([`Beat::quality`]).
pub const SIDE_QUALITY: f32 = 0.5;
/// A beat whose sound a side check reads comes this near, ms, the typical
/// interval from the beat two before it (of its own side, so the beat
/// error doesn't enter, whichever side is which). Where the watch stumbles
/// the tracker can follow other sounds for a minute or two, beats that
/// pass for good ones but come at the wrong times; the sides read there
/// would be neither Tick nor Tock.
pub const SIDE_STEADY_MS: f64 = 1.0;
/// Intervals the typical one is the median of.
const SIDE_STEPS: usize = 32;

/// How a jump's stretch compares with the side sounds before it: the
/// correlation of each side with the same side before, less its correlation
/// with the other side, summed over both sides. Positive when the sides kept
/// their names, negative when they swapped. Over 20 s of every stored take
/// it is 0.03 or more (0.03 to 0.42); the stretch after the suspend in the
/// crown-right Yacht-Master take reads -0.15.
pub fn side_margin(before: &SideSounds, after: &SideSounds) -> f64 {
    let r = |a: &[f32], b: &[f32]| pearson(a, b);
    (r(&after.even, &before.even) + r(&after.odd, &before.odd))
        - (r(&after.even, &before.odd) + r(&after.odd, &before.even))
}

/// Below this margin in size the sides of a stretch are not told apart.
pub const SIDE_MARGIN_MIN: f64 = 0.02;

impl SideSounds {
    /// The median of each side's beat windows (each cut as
    /// [`crate::profile::snippet`] cuts it), scaled to a peak of 1, or
    /// `None` when either side has fewer than [`MIN_SIDE_BEATS`].
    pub fn of<'a>(
        even: impl IntoIterator<Item = &'a [f32]>,
        odd: impl IntoIterator<Item = &'a [f32]>,
    ) -> Option<SideSounds> {
        fn side<'a>(v: impl IntoIterator<Item = &'a [f32]>) -> Option<Vec<f32>> {
            let v: Vec<&[f32]> = v.into_iter().collect();
            let len = v.iter().map(|s| s.len()).min()?;
            if v.len() < MIN_SIDE_BEATS || len == 0 {
                return None;
            }
            let mut w: Vec<f32> = (0..len)
                .map(|i| median_f32(&mut v.iter().map(|s| s[i]).collect::<Vec<_>>()))
                .collect();
            let top = w.iter().copied().fold(0.0f32, f32::max);
            if top <= 0.0 {
                return None;
            }
            w.iter_mut().for_each(|x| *x /= top);
            Some(w)
        }
        Some(SideSounds {
            even: side(even)?,
            odd: side(odd)?,
        })
    }
}

/// What a side check found at a jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideCall {
    /// The sides after the jump sound as they did before: the count kept
    /// them.
    Kept,
    /// They sound the other way round: every beat from the jump on is
    /// numbered one further, which swaps them back.
    Swapped,
    /// Too alike to tell, by their sound and by the beat error's sign:
    /// the count stands.
    Unsure,
}

/// A good beat's window, by the beat's time.
type SideSnip = (f64, Vec<f32>);

/// Below this size, ms, a side check does not read the sides from the
/// sign of the beat error. Over [`MIN_SIDE_BEATS`] beats of each side the
/// split scatters by 0.024 to 0.127 ms on real takes (Norm's ruling on
/// #3041, seven corpus takes restarted every 2 s): on the Swiss lever
/// takes no start named the sides the wrong way at this size; on the
/// co-axial 3861 take 6 of 270 did, 5 of them where the split itself
/// turns over for a while.
pub const SIDE_SPLIT_MIN_MS: f64 = 0.1;

/// Half the difference between the interval from an even beat to the odd
/// beat after it and that from an odd beat to the even beat after it, ms,
/// from each side's beat times: the beat error's sign and size near the
/// drop, which turns over when the sides swap. Only next beats count (a
/// gap under one and a half times the typical one). `None` with fewer than
/// half [`MIN_SIDE_BEATS`] intervals each way.
pub fn timing_split(even: &[f64], odd: &[f64]) -> Option<f64> {
    let mut all: Vec<(f64, usize)> = even
        .iter()
        .map(|&t| (t, 0))
        .chain(odd.iter().map(|&t| (t, 1)))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps: Vec<f64> = all
        .windows(2)
        .filter(|p| p[0].1 != p[1].1)
        .map(|p| p[1].0 - p[0].0)
        .collect();
    if gaps.is_empty() {
        return None;
    }
    let typical = crate::dsp::median(&mut gaps);
    let mut after = [Vec::new(), Vec::new()];
    for p in all.windows(2) {
        let d = p[1].0 - p[0].0;
        if p[0].1 != p[1].1 && d < 1.5 * typical {
            after[p[0].1].push(d);
        }
    }
    if after.iter().any(|v| v.len() < MIN_SIDE_BEATS / 2) {
        return None;
    }
    let [mut a, mut b] = after;
    Some(500.0 * (crate::dsp::median(&mut a) - crate::dsp::median(&mut b)))
}

/// The sides after a jump told apart by the sign of the beat error
/// ([`timing_split`]) before and after it: kept when it is the same,
/// swapped when it turned over, unsure when it is under
/// [`SIDE_SPLIT_MIN_MS`] either side, or changed size by more than half.
/// Each is the beat times of the even side, then the odd.
pub fn side_by_timing(before: &[Vec<f64>; 2], after: &[Vec<f64>; 2]) -> SideCall {
    let (Some(b), Some(a)) = (
        timing_split(&before[0], &before[1]),
        timing_split(&after[0], &after[1]),
    ) else {
        return SideCall::Unsure;
    };
    if b.abs() < SIDE_SPLIT_MIN_MS
        || a.abs() < SIDE_SPLIT_MIN_MS
        || (a.abs() - b.abs()).abs() > 0.5 * a.abs().max(b.abs())
    {
        return SideCall::Unsure;
    }
    if a.signum() == b.signum() {
        SideCall::Kept
    } else {
        SideCall::Swapped
    }
}

/// The one check of Tick and Tock across a jump, for a whole file and for
/// live listening alike.
///
/// Counting beats names the sides only while the beats run on without a
/// jump. Where listening stopped and started again (a pause, the computer
/// suspended, a join between two takes, the watch handled for a new
/// position) the count across the hole is a guess, and half the time it
/// swaps the sides. Tick and Tock seldom sound the same, so the first
/// [`MIN_SIDE_BEATS`] good beats of each side after the jump are compared
/// with the last [`SIDE_BEATS`] before it ([`side_margin`]). Where they
/// sound too alike to tell, the sign of the beat error before and after
/// tells them ([`side_by_timing`]), when it is large enough to have one.
/// Those are the same beats however the sound arrives, a file in chunks or
/// listening in passes, so the answer is the same too.
///
/// Feed it each good beat in time order ([`SideCheck::beat`]) and each
/// jump ([`SideCheck::jump`], which may come after beats past it were
/// fed), and ask [`SideCheck::settle`] after feeding beats. On
/// [`SideCall::Swapped`] the caller numbers its beats from the jump on one
/// further.
#[derive(Debug, Clone, Default)]
pub struct SideCheck {
    /// The last good beats of each side (even, odd) whose sides are known,
    /// newest last.
    kept: [std::collections::VecDeque<SideSnip>; 2],
    /// A jump whose sides are still to be checked: its time, and each
    /// side's good beats since.
    pending: Option<(f64, [Vec<SideSnip>; 2])>,
    /// Stretches, start and end in seconds, whose sides were never told
    /// apart: between two jumps too close for a check.
    unsided: Vec<(f64, f64)>,
    /// The jumps whose sides were told apart by their sound, seconds.
    sided: Vec<f64>,
    /// The last two good beats' times and numbers, newest last.
    last: [Option<(f64, i64)>; 2],
    /// The latest intervals, seconds, to good beats from the good beat
    /// two before.
    steps: std::collections::VecDeque<f64>,
    /// Whether the take's sides are named by the beat error's sign
    /// ([`SideCheck::beat`]).
    named: bool,
    /// The sides were just named the other way round: [`SideCheck::settle`]
    /// owes the caller a swap of every beat.
    swap_owed: bool,
    /// Every beat the track took ([`Beat::is_tracked`]) since the oldest
    /// one kept, before the sides are named: whether the kept beats are a
    /// watch's is judged on them, as a reading judges it.
    tracked: std::collections::VecDeque<Beat>,
}

impl SideCheck {
    /// The check for beats to come after a recording read whole, whose
    /// sides are named: `heard`, its sample of beat sound (each beat's
    /// time, whether it is even, and its window), oldest first.
    pub fn named_by(heard: &[(f64, bool, Vec<f32>)]) -> Self {
        let last = |even: bool| {
            let side = heard.iter().filter(|h| h.1 == even);
            let skip = side.clone().count().saturating_sub(SIDE_BEATS);
            side.skip(skip).map(|h| (h.0, h.2.clone())).collect()
        };
        SideCheck {
            kept: [last(true), last(false)],
            named: true,
            ..Default::default()
        }
    }

    /// A beat at `t` seconds, numbered `index`, of quality `quality`, with
    /// its window as [`crate::profile::snippet`] cuts it. Beats no better
    /// than [`SIDE_QUALITY`] are passed over, and so are beats not
    /// [`SIDE_STEADY_MS`] near the typical interval from the beat two
    /// before.
    pub fn beat(&mut self, t: f64, index: i64, quality: f32, window: &[f32]) {
        let b = Beat {
            index,
            time: t,
            quality,
        };
        if !self.named && b.is_tracked() {
            self.tracked.push_back(b);
            let from = self.kept_from().unwrap_or(t);
            while self.tracked.front().is_some_and(|b| b.time < from) {
                self.tracked.pop_front();
            }
        }
        if quality <= SIDE_QUALITY {
            return;
        }
        let side = index.rem_euclid(2) as usize;
        let two_before = self.last[0];
        self.last = [self.last[1], Some((t, index))];
        let Some(step) = two_before.and_then(|(lt, li)| (index == li + 2).then_some(t - lt)) else {
            return;
        };
        let steps = &mut self.steps;
        steps.push_back(step);
        if steps.len() > SIDE_STEPS {
            steps.pop_front();
        }
        if steps.len() < MIN_SIDE_BEATS {
            return;
        }
        let typical = crate::dsp::median(&mut steps.iter().copied().collect::<Vec<f64>>());
        if (step - typical).abs() * 1000.0 > SIDE_STEADY_MS {
            return;
        }
        let snip = (t, window.to_vec());
        match &mut self.pending {
            Some((_, got)) => got[side].push(snip),
            None => {
                let kept = &mut self.kept[side];
                kept.push_back(snip);
                if kept.len() > SIDE_BEATS {
                    kept.pop_front();
                }
                self.name_sides();
            }
        }
    }

    /// Each take starts positive: once [`MIN_SIDE_BEATS`] steady beats of
    /// each side are kept and their beat error ([`timing_split`]) has a
    /// sign ([`SIDE_SPLIT_MIN_MS`] or more), the side that comes late is
    /// named Tick, once. Counting names the take's first beat Tick, so this
    /// is the first stretch with a clear sign, within the first 10 s from
    /// 18,000 bph up (about 12.5 s at 14,400). Waiting for [`SIDE_BEATS`]
    /// left a read of a take's first 10 to 20 s with Tick by count, which
    /// a fast feed's early read showed (#3041). Only kept beats heard as a
    /// watch name them ([`Self::kept_are_a_watch`]), never a low noise
    /// before it (#3045). Named the other way round,
    /// every beat so far is numbered one further. Near no beat error the
    /// count stands.
    fn name_sides(&mut self) {
        if self.named || self.kept.iter().any(|k| k.len() < MIN_SIDE_BEATS) {
            return;
        }
        if !self.kept_are_a_watch() {
            return;
        }
        let times = self
            .kept
            .each_ref()
            .map(|k| k.iter().map(|x| x.0).collect::<Vec<f64>>());
        let Some(split) = timing_split(&times[0], &times[1]) else {
            return;
        };
        if split.abs() < SIDE_SPLIT_MIN_MS {
            return;
        }
        self.named = true;
        self.tracked.clear();
        // A positive split is the even-to-odd half-beat longer: Tock comes
        // late, a negative beat error.
        if split > 0.0 {
            self.kept.swap(0, 1);
            for (_, index) in self.last.iter_mut().flatten() {
                *index += 1;
            }
            self.swap_owed = true;
        }
    }

    /// The time of the oldest beat kept on either side, if any.
    fn kept_from(&self) -> Option<f64> {
        (self.kept.iter())
            .filter_map(|k| k.front().map(|x| x.0))
            .reduce(f64::min)
    }

    /// Whether the beats the track took over the kept beats' stretch are
    /// a watch's, by the one no-watch rule a reading uses
    /// ([`crate::beats::watch_heard`]): their timing scatter under
    /// [`crate::beats::NO_WATCH_JITTER_FRACTION`] of a beat, the beat
    /// period being half the typical step. Steady beats the track takes in
    /// a low noise before the watch can fill the kept count; named on
    /// them, the watch's sign would be a coin toss (Norm on #3045).
    fn kept_are_a_watch(&self) -> bool {
        let from = self.kept_from().unwrap_or(f64::INFINITY);
        let typical = crate::dsp::median(&mut self.steps.iter().copied().collect::<Vec<f64>>());
        let bph = crate::timing::vph_of_period(0.5 * typical).round() as u32;
        let beats: Vec<Beat> = self
            .tracked
            .iter()
            .filter(|b| b.time >= from)
            .copied()
            .collect();
        let jitter = crate::timing::fit(&beats, bph).map(|f| f.jitter_us);
        crate::beats::watch_heard(jitter, bph)
    }

    /// A jump at `t` seconds: the sides from there are checked once enough
    /// good beats of each are heard. A check still owed from an earlier
    /// jump moves here, and the stretch between the two is never told
    /// apart: that stretch is returned. Without [`MIN_SIDE_BEATS`] good
    /// beats a side before, the count stands.
    pub fn jump(&mut self, t: f64) -> Option<(f64, f64)> {
        match self.pending.take() {
            Some((t0, got)) if t0 < t => {
                self.unsided.push((t0, t));
                let got = got.map(|g| g.into_iter().filter(|s| s.0 >= t).collect());
                self.pending = Some((t, got));
                Some((t0, t))
            }
            Some((t0, got)) => {
                // Found after a later jump: the sound before is cut back to
                // this one, and the stretch between can't be told apart.
                self.unsided.push((t, t0));
                self.kept.iter_mut().for_each(|s| s.retain(|x| x.0 < t));
                let known = self.kept.iter().all(|s| s.len() >= MIN_SIDE_BEATS);
                self.pending = known.then_some((t0, got));
                Some((t, t0))
            }
            None => {
                let known = self
                    .kept
                    .iter()
                    .all(|s| s.iter().filter(|x| x.0 < t).count() >= MIN_SIDE_BEATS);
                if known {
                    let got = self.kept.each_mut().map(|s| {
                        let k = s.partition_point(|x| x.0 < t);
                        s.split_off(k).into()
                    });
                    self.pending = Some((t, got));
                }
                None
            }
        }
    }

    /// The jump whose sides are still to be checked, seconds, if any: a
    /// swap may still come at it ([`SideCheck::settle`]).
    pub fn pending_since(&self) -> Option<f64> {
        self.pending.as_ref().map(|p| p.0)
    }

    /// Once the beats after a pending jump have [`MIN_SIDE_BEATS`] good
    /// beats of each side, compare the first of them with the sides' sound
    /// before: the jump's time and what was found. On [`SideCall::Swapped`]
    /// the beats fed since are taken as numbered one further, as the caller
    /// now numbers them. When the take's sides were just named the other
    /// way round ([`SideCheck::beat`]), the time is minus infinity: every
    /// beat is numbered one further.
    pub fn settle(&mut self) -> Option<(f64, SideCall)> {
        if std::mem::take(&mut self.swap_owed) {
            return Some((f64::NEG_INFINITY, SideCall::Swapped));
        }
        if self
            .pending
            .as_ref()
            .is_none_or(|(_, got)| got.iter().any(|g| g.len() < MIN_SIDE_BEATS))
        {
            return None;
        }
        let (t, mut got) = self.pending.take()?;
        let [even, odd] = &self.kept;
        let was = SideSounds::of(
            even.iter().map(|s| s.1.as_slice()),
            odd.iter().map(|s| s.1.as_slice()),
        );
        fn first(g: &[SideSnip]) -> Vec<&[f32]> {
            g.iter()
                .take(MIN_SIDE_BEATS)
                .map(|s| s.1.as_slice())
                .collect()
        }
        let now = SideSounds::of(first(&got[0]), first(&got[1]));
        let by_sound = match (&was, &now) {
            (Some(b), Some(a)) => match side_margin(b, a) {
                m if m <= -SIDE_MARGIN_MIN => SideCall::Swapped,
                m if m >= SIDE_MARGIN_MIN => SideCall::Kept,
                _ => SideCall::Unsure,
            },
            _ => SideCall::Unsure,
        };
        // Sides that sound alike are told apart by their timing, when the
        // beat error is large enough to have a sign on both sides of the
        // jump.
        let call = match by_sound {
            SideCall::Unsure => {
                let times = |s: &[SideSnip]| s.iter().map(|x| x.0).collect::<Vec<f64>>();
                let after: [Vec<f64>; 2] = [
                    times(&got[0][..MIN_SIDE_BEATS]),
                    times(&got[1][..MIN_SIDE_BEATS]),
                ];
                let before = self
                    .kept
                    .each_ref()
                    .map(|k| k.iter().map(|x| x.0).collect());
                side_by_timing(&before, &after)
            }
            call => call,
        };
        if call != SideCall::Unsure {
            self.sided.push(t);
        }
        if call == SideCall::Swapped {
            got.swap(0, 1);
        }
        self.kept = got.map(|g| {
            let skip = g.len().saturating_sub(SIDE_BEATS);
            g.into_iter().skip(skip).collect()
        });
        Some((t, call))
    }

    /// The jump whose sides are still to be checked, seconds.
    pub fn pending(&self) -> Option<f64> {
        self.pending.as_ref().map(|p| p.0)
    }

    /// Whether Tick and Tock are told apart at `t` seconds: false from a
    /// pending jump on, and in a stretch never told apart.
    pub fn known_at(&self, t: f64) -> bool {
        !self.pending().is_some_and(|p| p <= t)
            && !self.unsided.iter().any(|&(a, b)| a <= t && t < b)
    }

    /// The jumps whose sides were told apart by their sound, seconds.
    pub fn sided(&self) -> &[f64] {
        &self.sided
    }
}

fn pearson(a: &[f32], b: &[f32]) -> f64 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let ma = a[..n].iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let mb = b[..n].iter().map(|&v| v as f64).sum::<f64>() / n as f64;
    let (mut s, mut sa, mut sb) = (0.0, 0.0, 0.0);
    for (x, y) in a[..n].iter().zip(&b[..n]) {
        let (x, y) = (*x as f64 - ma, *y as f64 - mb);
        s += x * y;
        sa += x * x;
        sb += y * y;
    }
    if sa <= 0.0 || sb <= 0.0 {
        0.0
    } else {
        s / (sa * sb).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The side sounds of `beats`, from their windows in `env`.
    fn side_sounds(env: &[f32], fs: f64, beats: &[Beat]) -> Option<SideSounds> {
        let side = |even: bool| -> Vec<&[f32]> {
            beats
                .iter()
                .filter(|b| (b.index.rem_euclid(2) == 0) == even)
                .filter_map(|b| {
                    crate::profile::snippet(env, fs, b.time, crate::amplitude::UnlockWindow::SHORT)
                })
                .collect()
        };
        SideSounds::of(side(true), side(false))
    }

    #[test]
    fn side_sounds_tell_the_sides_apart() {
        // Two sides of different shape: the Tick's peak sits earlier.
        let fs = 8000.0;
        let mut env = vec![0.0f32; (20.0 * fs) as usize];
        let mut beats = Vec::new();
        for k in 0..150i64 {
            let t = 0.05 + k as f64 * 0.125;
            let lead = if k % 2 == 0 { 0.006 } else { 0.002 };
            for (dt, v) in [(-lead, 0.6f32), (0.0, 1.0)] {
                let i = ((t + dt) * fs) as usize;
                env[i] = v;
                env[i + 1] = 0.5 * v;
            }
            beats.push(Beat {
                index: k,
                time: t,
                quality: 1.0,
            });
        }
        let before = side_sounds(&env, fs, &beats[..60]).expect("sounds");
        let same = side_sounds(&env, fs, &beats[60..]).expect("sounds");
        assert!(side_margin(&before, &same) > SIDE_MARGIN_MIN);
        // Numbered one further, the sides swap and the margin turns.
        let swapped: Vec<Beat> = beats[60..]
            .iter()
            .map(|b| Beat {
                index: b.index + 1,
                ..*b
            })
            .collect();
        let other = side_sounds(&env, fs, &swapped).expect("sounds");
        assert!(side_margin(&before, &other) < -SIDE_MARGIN_MIN);
    }

    /// The beat a take's sides are named at (#3041): steady beats at
    /// 28,800 bph whose even-to-odd half-beat is 0.5 ms longer, so the
    /// sides are named the other way round once they are. The steadiness
    /// check keeps beats from the 18th on (beat 17, after 16 steps), so
    /// the 16th kept beat of each side is beat 48: the swap is owed there
    /// and not one beat before. Named at 12 a side it would come at 40.
    #[test]
    fn the_sides_are_named_at_min_side_beats_steady_beats_a_side() {
        let mut check = SideCheck::default();
        let named_at = (0..80i64).find(|&k| {
            let t = k as f64 * 0.125 + if k % 2 == 1 { 0.0005 } else { 0.0 };
            check.beat(t, k, 1.0, &[1.0, 0.5]);
            matches!(check.settle(), Some((_, SideCall::Swapped)))
        });
        assert_eq!(named_at, Some(17 + 2 * MIN_SIDE_BEATS as i64 - 1));
    }
}
