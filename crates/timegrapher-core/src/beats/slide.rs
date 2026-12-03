//! Where the file read's tracker was carried off the watch (Norm 117 on
//! #2720): [`Slide`].

use super::{side, JUMP_QUALITY, NO_WATCH_JITTER_FRACTION};

/// Beats found on one straight line, each within [`FOUND_WINDOW`] of it,
/// and all within [`FOUND_SPAN`] beats, that found the watch's line
/// ([`Slide`]). Beat-to-beat changes in a watch's timing are tenths of a
/// millisecond, so a watch heard clearly lies on its line beat after beat;
/// noise, which lands anywhere within [`super::MAX_OFFSET`] (about one in
/// twenty-five of its beats within half a millisecond of a line), does not
/// put this many on one line so close together. Ten in sixteen founded a
/// line on no white stand noise in ten draws of five minutes, while a
/// watch heard at 9 dB under the noise founded its own within seconds.
const FOUND_ON: usize = 10;

/// The beats a line being founded may span ([`FOUND_ON`]).
const FOUND_SPAN: i64 = 16;

/// How near its line, as a share of [`super::BEAT_WINDOW_S`], a beat
/// founding it lies: half a millisecond, which a watch's timing keeps
/// within and noise's seldom does. A wider window founded lines on stand
/// noise. It widens only from the scatter of a line the take already had,
/// never past the beat window ([`Slide::found_window`]). Once the
/// line is founded, a beat within the hold window is on it
/// ([`Slide::hold_window`]).
const FOUND_WINDOW: f64 = 0.25;

/// Beats found off a line being founded that end it: noise between the
/// watch's beats, or a beat taken off the line, leaves a gap, and so does a
/// beat missed or one the beat window rescued; this many off the line
/// before [`FOUND_ON`] on it say it was not the watch's.
const STRAY: usize = 5;

/// The beats on the watch's line its fit, and its scatter, are taken over,
/// both sides: 4 s at 28,800 (Norm 129 on #2862). A real watch's rate
/// always changes, and a straight line's lag on a bending rate grows as the
/// square of its span, so a long line leaves a drifting watch's own beats
/// off it and reads the lag as scatter: at 128 beats a clean watch drifting
/// 1.4 ms over 8 s had beats within 1 ms of its local line slid. At a
/// quarter of that span the lag falls to about a sixteenth. 32 beats still
/// lie on one line, so one beat, or a few, cannot drag it, and a walk's
/// random steps do not line up the way a rate change does.
const LINE_BEATS: usize = 32;

/// A straight line through beats, a period shared by both sides and each
/// side's own start, so beat error does not bend it: (each side's beat 0,
/// sample; the period, samples). A side with no beat has no start.
type Line = ([Option<f64>; 2], f64);

/// The line fitted through beats (sample, beat number): the period from
/// each side's beats about their own mean, or `per` where they cannot give
/// one.
fn fit(beats: &[(f64, i64)], per: f64) -> Line {
    let mut sum = [(0.0, 0.0, 0usize); 2];
    for &(t, k) in beats {
        let s = &mut sum[side(k)];
        (s.0, s.1, s.2) = (s.0 + t, s.1 + k as f64, s.2 + 1);
    }
    let mean = sum.map(|(t, k, n)| (n > 0).then(|| (t / n as f64, k / n as f64)));
    let (mut num, mut den) = (0.0, 0.0);
    for &(t, k) in beats {
        if let Some((tm, km)) = mean[side(k)] {
            num += (k as f64 - km) * (t - tm);
            den += (k as f64 - km).powi(2);
        }
    }
    let p = if den > 0.0 { num / den } else { per };
    (mean.map(|m| m.map(|(tm, km)| tm - km * p)), p)
}

/// Where a line has beat `k` due (sample), if it has a start for its side.
fn due((at, p): &Line, k: i64) -> Option<f64> {
    at[side(k)].map(|a| a + k as f64 * p)
}

/// Where the track was carried off the watch (Norm 117 and 129 on #2720).
/// Each beat found steers the track, and a beat taken anywhere within
/// [`super::MAX_OFFSET`] of where it was due moves the next prediction with
/// it. So a run of noise peaks, each a few milliseconds off, can walk the
/// track through the noise until it finds the watch again a whole beat
/// away, and a fit takes the walk as rate. The watch is judged by its own
/// line, not by where the track had it due: once [`FOUND_ON`] beats lie on
/// one straight line, each within [`super::BEAT_WINDOW_S`] of it, with
/// fewer than [`STRAY`] beats between them off it, that is the watch's line.
/// Its fit is taken over the last [`LINE_BEATS`] beats on it, so it follows
/// the watch's rate but not a walk: each step of a walk leaves the line
/// where it was. A beat found further than the window from the line is
/// slid: it is not the watch, and is never good ([`super::Beat::is_good`]).
/// A beat back on the line is the watch again, as after a knock; and while
/// the track is off the line, a new line founded is the watch's line from
/// there, with the beats just before it that lie on it. A slid beat that
/// keeping its side on one sound moves back onto the line is the watch's
/// beat ([`super::detect_after_at`]). The steering itself is left as it is,
/// so noise still scatters as noise and a watch off rate is still followed.
/// Where the track comes out of a slide off the count it was on, the good
/// beats either side step by that much, and the jump search
/// ([`super::jumps_among_good`]) finds the jump there.
#[derive(Default)]
pub(super) struct Slide {
    /// The watch's line, and the beats on it it is fitted over (sample,
    /// beat number).
    line: Option<Line>,
    on: std::collections::VecDeque<(f64, i64)>,
    /// Whether the track is off the line.
    sliding: bool,
    /// A line being founded: where in `marks` its beats are, and how many
    /// beats off it have come since it began.
    run: Vec<usize>,
    stray: usize,
    /// For each beat found, where the line had it due (sample) if it is
    /// slid, and where it is (sample, beat number).
    pub(super) marks: Vec<Option<f64>>,
    at: Vec<(f64, i64)>,
    /// For each beat found, where the watch's line has it due (sample),
    /// slid or not, once there is a line.
    pub(super) dues: Vec<Option<f64>>,
    /// For each beat before the first line, where that line has it due
    /// (sample) if the track walked to the watch through it.
    walk: Vec<Option<f64>>,
    /// The watch's line an earlier read of the take found, brought into
    /// this one (samples here: where a beat of each side lies, and the
    /// period), until it is anchored to this read's beats or this read
    /// founds its own ([`Carried`]).
    carried: Option<([f64; 2], f64, f64)>,
    /// For each beat found, whether it steered the track and the beat
    /// window did not rescue it: the beats a carried line is anchored by.
    steered: Vec<bool>,
}

/// The watch's line as one read of a take leaves it, carried into the
/// next read of the same or the following sound (Norm 129 on #2862): the
/// time of a beat of each side, seconds on the reads' shared clock, the
/// period, and the line's scatter ([`Slide::scatter`]; 0 when it has too
/// few beats to give one), seconds. The next read's templates may time the beats at
/// another point of their sound, so the line is anchored to that read's
/// own beats, each side apart ([`ANCHOR_ON`]), before it judges any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Carried {
    pub(crate) phase: [f64; 2],
    pub(crate) period: f64,
    pub(crate) scatter: f64,
}

impl Carried {
    /// The same line on a clock `dt` seconds behind.
    pub(crate) fn shifted(self, dt: f64) -> Self {
        Carried {
            phase: self.phase.map(|p| p + dt),
            ..self
        }
    }
}

/// Beats of one side, within [`FOUND_SPAN`] beats, that lie within
/// [`FOUND_WINDOW`] of one offset from a carried line ([`Carried`]) and
/// anchor that side of it to this read. A side's beats are a watch's
/// when they keep one offset from the line its earlier read found;
/// noise lands anywhere within [`super::MAX_OFFSET`] of it.
const ANCHOR_ON: usize = 4;

impl Slide {
    /// A slide with the line `carried` from an earlier read, in samples
    /// of this read ([`Carried`]).
    pub(super) fn carrying(carried: Option<([f64; 2], f64, f64)>) -> Self {
        Slide {
            carried,
            ..Slide::default()
        }
    }

    /// The watch's line as this read leaves it, both sides, in samples
    /// (a beat of each side, the period, and its scatter).
    pub(super) fn line_out(&self) -> Option<([f64; 2], f64, f64)> {
        let (at, p) = self.line?;
        Some(([at[0]?, at[1]? + p], p, self.scatter().unwrap_or(0.0)))
    }

    /// The scatter of the watch's line, samples (Norm 129 on #2862): the
    /// robust SD ([`crate::dsp::robust_sd`]) of the
    /// residuals of its beats, those on it alone, over its last
    /// [`LINE_BEATS`]. Slid beats never enter it. None before the line
    /// holds [`FOUND_ON`] beats.
    fn scatter(&self) -> Option<f64> {
        let line = self.line?;
        if self.on.len() < FOUND_ON {
            return None;
        }
        let r: Vec<f64> = self
            .on
            .iter()
            .filter_map(|&(t, k)| Some(t - due(&line, k)?))
            .collect();
        Some(crate::dsp::robust_sd(&r)).filter(|sd| sd.is_finite())
    }

    /// How far off the watch's line, samples, a beat is still on it: the
    /// beat window, or 3 times the line's scatter where that is wider, the
    /// scatter taken from the beats before this one. A dying watch
    /// scatters 0.5 to 1.8 ms, which a 2 ms window cannot hold. The
    /// scatter is capped at the no-watch limit
    /// ([`NO_WATCH_JITTER_FRACTION`] of the period): a line that scatters
    /// more is not a watch's (Norm 129 on #2862).
    fn hold_window(&self, window: f64) -> f64 {
        match (self.scatter(), self.line) {
            (Some(sd), Some((_, p))) => window.max(3.0 * sd.min(NO_WATCH_JITTER_FRACTION * p)),
            _ => window,
        }
    }

    /// How near a line being founded, samples, a beat founding it lies:
    /// [`FOUND_WINDOW`] of the beat window with no line before, so stand
    /// noise and a lead of noise are judged as ever; widened to 3 times
    /// the scatter of the line this take already had (carried from the
    /// read before, or held in this one), as holding takes a watch's beats
    /// in, never past the beat window itself (Norm 129 on #2862). One
    /// scatter founded a dying watch's line after its 4 ms steps about
    /// half the times it tried.
    fn found_window(&self, window: f64) -> f64 {
        let base = FOUND_WINDOW * window;
        let had = self
            .scatter()
            .or_else(|| self.carried.map(|c| c.2).filter(|&s| s > 0.0));
        had.map_or(base, |s| (3.0 * s).max(base).min(window))
    }

    /// Side `s` of the carried line anchored to this read's beats, as of
    /// beat `i`: the start of that side (sample of its beat 0), where
    /// [`ANCHOR_ON`] of its steering beats within [`FOUND_SPAN`] keep one
    /// offset from a side of the carried line.
    fn anchored(&self, i: usize, s: usize, window: f64) -> Option<f64> {
        let (phase, p, _) = self.carried?;
        let near_on = self.found_window(window);
        let k = self.at[i].1;
        let near: Vec<(f64, i64)> = (0..=i)
            .rev()
            .take_while(|&j| k - self.at[j].1 < FOUND_SPAN)
            .filter(|&j| self.steered[j] && side(self.at[j].1) == s)
            .map(|j| self.at[j])
            .collect();
        let reach = super::MAX_OFFSET * p;
        let mut best: Option<(usize, f64)> = None;
        for ph in phase {
            let r: Vec<f64> = near
                .iter()
                .map(|&(t, _)| (t - ph + p).rem_euclid(2.0 * p) - p)
                .collect();
            for &c in r.iter().filter(|c| c.abs() < reach) {
                let by: Vec<usize> = (0..r.len())
                    .filter(|&j| (r[j] - c).abs() < near_on)
                    .collect();
                if by.len() >= ANCHOR_ON && best.is_none_or(|(n, _)| by.len() > n) {
                    let start = by
                        .iter()
                        .map(|&j| near[j].0 - near[j].1 as f64 * p)
                        .sum::<f64>()
                        / by.len() as f64;
                    best = Some((by.len(), start));
                }
            }
        }
        best.map(|(_, start)| start)
    }

    /// Anchors side `s` of the carried line at `start` (sample of its beat
    /// 0): the beats of that side found so far are judged by it, but a
    /// beat a whole number of beats off it is the watch off its count, for
    /// the jump search.
    fn anchor(&mut self, s: usize, start: f64, window: f64) {
        let p = self.carried.map_or(0.0, |c| c.1);
        let hold = self.hold_window(window);
        let mut line = self.line.unwrap_or(([None, None], p));
        line.0[s] = Some(start);
        for j in 0..self.at.len() {
            let (t, k) = self.at[j];
            if side(k) != s {
                continue;
            }
            let d = start + k as f64 * p;
            let r = (t - d) / p;
            let whole = (r - r.round()).abs() * p < window;
            self.dues[j] = Some(d);
            self.marks[j] = ((t - d).abs() >= hold && !whole).then_some(d);
        }
        self.line = Some(line);
    }

    /// The next beat found, beat `k` at sample `t` with the track's beat
    /// period `per`: whether it `steers` the track (a faint peak kept
    /// between beats does not), and whether the beat window `rescued` it,
    /// when it is where the track had it due, which says nothing of the
    /// watch. `window` is [`super::BEAT_WINDOW_S`], samples.
    pub(super) fn found(
        &mut self,
        (t, k): (f64, i64),
        per: f64,
        window: f64,
        steers: bool,
        rescued: bool,
    ) {
        let i = self.at.len();
        let hold = self.hold_window(window);
        self.at.push((t, k));
        let due = self.line.as_ref().and_then(|l| due(l, k));
        let on_line = due.map(|d| (t - d).abs() < hold);
        if steers {
            match on_line {
                Some(true) => self.sliding = false,
                Some(false) => self.sliding = true,
                None => {}
            }
        }
        self.marks.push(due.filter(|_| self.sliding));
        self.dues.push(due);
        self.walk.push(None);
        self.steered.push(steers && !rescued);
        if !steers || rescued {
            return;
        }
        if on_line == Some(true) {
            // The line follows the beats on it alone, so neither a knock's
            // pull on the track's period nor a walk's steps move it.
            self.on.push_back((t, k));
            if self.on.len() > LINE_BEATS {
                self.on.pop_front();
            }
            // A carried line keeps its own period until its beats here
            // are as many as found one.
            if self.on.len() >= FOUND_ON {
                let on: Vec<_> = self.on.iter().copied().collect();
                let old = self.line;
                let (at, p) = fit(&on, old.map_or(per, |l| l.1));
                let at = [0, 1].map(|s| at[s].or(old.and_then(|l| l.0[s])));
                self.line = Some((at, p));
            }
            self.run.clear();
            self.stray = 0;
            return;
        }
        self.found_line(i, per, window, hold);
    }

    /// Each beat found: where the line had it due (sample) if it is slid,
    /// and where the line has it due. The beats the track walked to its
    /// first line through are slid too, at a take's start as later: a
    /// lead of noise still reads as noise, since what says noise or watch
    /// reads every beat the track took ([`super::Beat::is_tracked`], Norm
    /// 129 on #2862). A beat off the
    /// line alone, between beats on it, is no slide: a clear watch's beat
    /// timed now and then on another of its sounds is that, which keeping
    /// a side on one sound answers ([`super::detect_after_at`]).
    pub(super) fn finish(self) -> Vec<(Option<f64>, Option<f64>)> {
        let marks: Vec<Option<f64>> = self
            .marks
            .into_iter()
            .zip(self.walk)
            .map(|(m, w)| m.or(w))
            .collect();
        let slid = |j: Option<usize>| j.and_then(|j| marks.get(j)).is_some_and(Option::is_some);
        let runs: Vec<Option<f64>> = (0..marks.len())
            .map(|i| marks[i].filter(|_| slid(i.checked_sub(1)) || slid(Some(i + 1))))
            .collect();
        runs.into_iter().zip(self.dues).collect()
    }

    /// Beat `i` off the watch's line, or with none yet, taken towards a
    /// line being founded; `hold`, the hold window it was judged by.
    fn found_line(&mut self, i: usize, per: f64, window: f64, hold: f64) {
        let (t, k) = self.at[i];
        let s = side(k);
        if self.line.is_none_or(|l| l.0[s].is_none()) {
            if let Some(start) = self.anchored(i, s, window) {
                self.anchor(s, start, window);
                self.sliding = self.marks[i].is_some();
                return;
            }
        }
        // Beats more than the span back leave the run.
        let first = self.run.iter().position(|&j| k - self.at[j].1 < FOUND_SPAN);
        self.run.drain(..first.unwrap_or(self.run.len()));
        let run: Vec<_> = self.run.iter().map(|&j| self.at[j]).collect();
        let near_on = self.found_window(window);
        let fits = due(&fit(&run, per), k).is_none_or(|d| (t - d).abs() < near_on);
        if fits {
            self.run.push(i);
        } else {
            self.stray += 1;
            if self.stray >= STRAY {
                (self.run, self.stray) = (vec![i], 0);
            }
        }
        if self.run.len() < FOUND_ON {
            return;
        }
        let run: Vec<_> = self.run.iter().map(|&j| self.at[j]).collect();
        let line = fit(&run, per);
        let off = |&(t, k): &(f64, i64)| due(&line, k).filter(|d| (t - d).abs() >= hold);
        // The beats since the line began are judged by it, and those just
        // before it that lie on it are the watch too, as where it came out
        // of a jump.
        let from = self.run[0];
        for j in from..self.at.len() {
            self.marks[j] = off(&self.at[j]);
            self.dues[j] = due(&line, self.at[j].1);
        }
        let back = self.at[..from]
            .iter()
            .rev()
            .take_while(|b| off(b).is_none())
            .count();
        self.marks[from - back..from].fill(None);
        let reach = if self.line.is_none() { 0 } else { from - back };
        for j in reach..from {
            self.dues[j] = due(&line, self.at[j].1);
        }
        // With no line before, the beats before it that lie off it by
        // other than whole beats are the track in the noise, as it walked
        // to the watch; those a whole number of beats off it are the watch
        // off its count, for the jump search ([`Slide::finish`]).
        if self.line.is_none() {
            for j in 0..from - back {
                self.walk[j] = off(&self.at[j]).filter(|d| {
                    let r = (self.at[j].0 - d) / line.1;
                    (r - r.round()).abs() * line.1 >= window
                });
            }
        }
        self.sliding = self.marks[i].is_some();
        let keep = run.len().saturating_sub(LINE_BEATS);
        self.on = run[keep..].iter().copied().collect();
        self.line = Some(line);
        self.run.clear();
        self.stray = 0;
    }
}

/// The [`super::Beat::quality`] a slid beat ([`Slide`]) that matched well
/// is given, so it is never good: a beat the track walked through the
/// noise to is not timed from, however well it matched. It lies just
/// under [`JUMP_QUALITY`], a value no match gives, so the witnesses of
/// noise or watch still read it as a beat the track took
/// ([`super::Beat::is_tracked`], Norm on #2862).
pub(crate) const SLID_QUALITY: f32 = f32::from_bits(JUMP_QUALITY.to_bits() - 1);

#[cfg(test)]
mod tests {
    use super::*;

    /// A watch steady at first, then scattering 1.5 ms from beat to beat as
    /// the YM42 did dying (Norm 129 on #2862): the hold window takes in 3
    /// times its line's scatter, and so does the founding window once it
    /// is lost, but founding never reaches past the beat window. On the
    /// noise after such a watch stops, a founding window of 3 times its
    /// scatter, uncapped, would take in a third of the noise's beats
    /// around any line (4 ms of the 12.5 ms either side).
    #[test]
    fn a_scattering_watch_widens_founding_only_to_the_beat_window() {
        let fs = 48_000.0;
        let (per, window) = (0.125 * fs, super::super::BEAT_WINDOW_S * fs);
        let mut slide = Slide::default();
        assert_eq!(
            slide.found_window(window),
            FOUND_WINDOW * window,
            "no line yet"
        );
        let mut normal = normals(2862);
        for k in 0..240 {
            let sd = if k < 40 { 0.0001 } else { 0.0015 } * fs;
            slide.found(
                (k as f64 * per + sd * normal(), k),
                per,
                window,
                true,
                false,
            );
        }
        let sd = slide.scatter().expect("a line with its scatter");
        assert!(
            3.0 * sd > window,
            "the watch scatters past a third of the beat window: {sd}"
        );
        assert!(
            slide.hold_window(window) > window,
            "holding takes its scatter in"
        );
        assert_eq!(
            slide.found_window(window),
            window,
            "founding stops at the beat window"
        );
    }

    /// A steady generator of normal draws (xorshift, Box-Muller).
    fn normals(mut s: u64) -> impl FnMut() -> f64 {
        move || {
            let mut u = [0.0; 2];
            for v in &mut u {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                *v = ((s >> 11) as f64 + 0.5) / (1u64 << 53) as f64;
            }
            (-2.0 * u[0].ln()).sqrt() * (std::f64::consts::TAU * u[1]).cos()
        }
    }

    /// A clean watch, scattering 0.3 ms, whose rate bends smoothly (Vernon
    /// 181 on #2862): steady, then its timing bends by 4 ms over the next
    /// 64 beats (8 s), a rate change of 86 s/d, then steady at its new
    /// rate. No beat within 1 ms of where the watch has it is slid: a line
    /// fitted over [`LINE_BEATS`] follows the bend. Fitted over 128 beats,
    /// as the YM42's 2 h take showed over 104 to 112 s, the line lags the
    /// bend and slides the watch's own beats where it ends.
    #[test]
    fn a_clean_watch_whose_rate_bends_keeps_its_beats() {
        let fs = 48_000.0;
        let (per, window) = (0.125 * fs, super::super::BEAT_WINDOW_S * fs);
        let bend = 0.004 * fs;
        let mut normal = normals(2862);
        let mut slide = Slide::default();
        let mut near = Vec::new();
        for k in 0..600i64 {
            let j = (k - 200).clamp(0, 64) as f64;
            let past = (k - 264).max(0) as f64;
            let watch = k as f64 * per + bend * (j / 64.0).powi(2) + 2.0 * bend / 64.0 * past;
            let t = watch + 0.0003 * fs * normal();
            near.push((t - watch).abs() < 0.001 * fs);
            slide.found((t, k), per, window, true, false);
        }
        let slid: Vec<usize> = slide
            .finish()
            .iter()
            .enumerate()
            .filter_map(|(k, (m, _))| m.filter(|_| near[k]).map(|_| k))
            .collect();
        assert!(slid.is_empty(), "the watch's own beats slid: {slid:?}");
    }

    /// A line scattering past the no-watch limit ([`NO_WATCH_JITTER_FRACTION`]
    /// of the period) holds 3 times that limit, not 3 times its scatter
    /// (Norm 129 on #2862).
    #[test]
    fn a_line_scattering_past_the_no_watch_limit_holds_only_to_it() {
        let fs = 48_000.0;
        let (per, window) = (0.125 * fs, super::super::BEAT_WINDOW_S * fs);
        let mut normal = normals(129);
        let mut slide = Slide {
            line: Some(([Some(0.0), Some(0.0)], per)),
            ..Slide::default()
        };
        slide.on = (0..LINE_BEATS as i64)
            .map(|k| (k as f64 * per + 0.010 * fs * normal(), k))
            .collect();
        let cap = NO_WATCH_JITTER_FRACTION * per;
        let sd = slide.scatter().expect("a line with its scatter");
        assert!(sd > cap, "the line scatters past the limit: {sd} vs {cap}");
        assert!(
            (slide.hold_window(window) - 3.0 * cap).abs() < 1e-9,
            "{} vs {}",
            slide.hold_window(window),
            3.0 * cap
        );
    }

    /// [`FOUND_ON`] - 1 beats on a line, then `off` beats off it, then one
    /// more on it: with [`STRAY`] off it, the run is ended and no line is
    /// founded; with one fewer, the line is founded.
    #[test]
    fn as_many_strays_as_stray_end_a_line_being_founded() {
        let fs = 48_000.0;
        let (per, window) = (0.125 * fs, super::super::BEAT_WINDOW_S * fs);
        let founds = |off: usize| {
            let mut slide = Slide::default();
            let mut k = 0i64;
            let mut beat = |slide: &mut Slide, d: f64| {
                slide.found((k as f64 * per + d, k), per, window, true, false);
                k += 1;
            };
            for _ in 1..FOUND_ON {
                beat(&mut slide, 0.0);
            }
            for _ in 0..off {
                beat(&mut slide, 0.005 * fs);
            }
            beat(&mut slide, 0.0);
            slide.line.is_some()
        };
        assert!(!founds(STRAY), "{STRAY} strays end the run");
        assert!(founds(STRAY - 1), "{} strays do not", STRAY - 1);
    }

    /// A beat off the watch's line alone, between beats on it, is no
    /// slide: a clear watch's beat timed now and then on another of its
    /// sounds is that. Two off it together are (Vernon 181 on #2862).
    #[test]
    fn a_lone_beat_off_the_line_is_no_slide_and_two_together_are() {
        let fs = 48_000.0;
        let (per, window) = (0.125 * fs, super::super::BEAT_WINDOW_S * fs);
        let mut slide = Slide::default();
        let off = |k: i64| matches!(k, 60 | 90 | 91);
        for k in 0..120i64 {
            let d = if off(k) { 0.003 * fs } else { 0.0 };
            slide.found((k as f64 * per + d, k), per, window, true, false);
        }
        let slid: Vec<usize> = slide
            .finish()
            .iter()
            .enumerate()
            .filter_map(|(k, (m, _))| m.map(|_| k))
            .collect();
        assert_eq!(slid, [90, 91]);
    }

    /// Near a slide, a beat that moving onto its drop took 2 ms or more
    /// further from the line than its side's beats moved went onto another
    /// sound in the noise, and is not the watch's; the same beat with no
    /// slide within [`super::super::NEAR_SLIDE`] beats is left as it is
    /// (Vernon 181 on #2862).
    #[test]
    fn a_beat_moved_off_the_line_near_a_slide_is_not_the_watch() {
        let n = 60;
        let mut slid = vec![false; n];
        slid[20] = true;
        let near = 20 + super::super::NEAR_SLIDE;
        let far = near + 1 + super::super::NEAR_SLIDE;
        let from_line: Vec<Option<f64>> = (0..n)
            .map(|i| {
                Some(if i == near || i == far {
                    0.0035
                } else {
                    0.0005
                })
            })
            .collect();
        let sides: Vec<usize> = (0..n).map(|i| i % 2).collect();
        let off = super::super::off_the_watch(&slid, &from_line, &sides);
        let which: Vec<usize> = (0..n).filter(|&i| off[i]).collect();
        assert_eq!(which, [20, near]);
    }

    /// A line carried into a read is anchored to that read's own beats,
    /// each side, only where [`ANCHOR_ON`] of them keep one offset from it,
    /// never on noise, whose beats land anywhere about it; the watch's
    /// beats, timed 3 ms later in their sound by this read's template,
    /// anchor it there (Vernon 181 on #2862).
    #[test]
    fn a_carried_line_anchors_on_the_watch_not_on_noise() {
        let fs = 48_000.0;
        let (per, window) = (0.125 * fs, super::super::BEAT_WINDOW_S * fs);
        let mut normal = normals(181);
        let mut slide = Slide::carrying(Some(([0.0, per], per, 0.0)));
        for k in 0..40i64 {
            let d = (0.004 * normal()).clamp(-0.012, 0.012) * fs;
            slide.found((k as f64 * per + d, k), per, window, true, false);
        }
        assert!(slide.line.is_none(), "anchored on noise: {:?}", slide.line);
        for k in 40..60i64 {
            slide.found((k as f64 * per + 0.003 * fs, k), per, window, true, false);
        }
        let (at, p) = slide.line.expect("anchored on the watch");
        assert!((p / per - 1.0).abs() < 1e-9, "{p}");
        for start in at {
            let start = start.expect("each side anchored") / fs;
            assert!((start - 0.003).abs() < 1e-4, "{start}");
        }
    }
}
