//! Where the file read's tracker was carried off the watch (Norm 117 on
//! #2720): [`Slide`].

use super::{side, JUMP_QUALITY};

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
/// noise. Once the line is founded, a beat within the whole window is on
/// it.
const FOUND_WINDOW: f64 = 0.25;

/// Beats found off a line being founded that end it: noise between the
/// watch's beats, or a beat taken off the line, leaves a gap, and so does a
/// beat missed or one the beat window rescued; this many off the line
/// before [`FOUND_ON`] on it say it was not the watch's.
const STRAY: usize = 5;

/// The beats on the watch's line its fit is taken over, both sides.
const LINE_BEATS: usize = 128;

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
}

impl Slide {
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
        self.at.push((t, k));
        let due = self.line.as_ref().and_then(|l| due(l, k));
        let on_line = due.map(|d| (t - d).abs() < window);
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
            let on: Vec<_> = self.on.iter().copied().collect();
            self.line = Some(fit(&on, self.line.map_or(per, |l| l.1)));
            self.run.clear();
            self.stray = 0;
            return;
        }
        self.found_line(i, per, window);
    }

    /// Each beat found: where the line had it due (sample) if it is slid,
    /// and where the line has it due. With `walked`, a read that goes on
    /// from where the watch was already heard, the beats the track walked
    /// to its first line through are slid too; at a take's start they may
    /// be a lead of noise, which is left to read as noise. A beat off the
    /// line alone, between beats on it, is no slide: a clear watch's beat
    /// timed now and then on another of its sounds is that, which keeping
    /// a side on one sound answers ([`super::detect_after_at`]).
    pub(super) fn finish(self, walked: bool) -> Vec<(Option<f64>, Option<f64>)> {
        let walk = self.walk.into_iter().map(move |w| w.filter(|_| walked));
        let marks: Vec<Option<f64>> = self
            .marks
            .into_iter()
            .zip(walk)
            .map(|(m, w)| m.or(w))
            .collect();
        let slid = |j: Option<usize>| j.and_then(|j| marks.get(j)).is_some_and(Option::is_some);
        let runs: Vec<Option<f64>> = (0..marks.len())
            .map(|i| marks[i].filter(|_| slid(i.checked_sub(1)) || slid(Some(i + 1))))
            .collect();
        runs.into_iter().zip(self.dues).collect()
    }

    /// Beat `i` off the watch's line, or with none yet, taken towards a
    /// line being founded.
    fn found_line(&mut self, i: usize, per: f64, window: f64) {
        let (t, k) = self.at[i];
        // Beats more than the span back leave the run.
        let first = self.run.iter().position(|&j| k - self.at[j].1 < FOUND_SPAN);
        self.run.drain(..first.unwrap_or(self.run.len()));
        let run: Vec<_> = self.run.iter().map(|&j| self.at[j]).collect();
        let fits = due(&fit(&run, per), k).is_none_or(|d| (t - d).abs() < FOUND_WINDOW * window);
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
        let off = |&(t, k): &(f64, i64)| due(&line, k).filter(|d| (t - d).abs() >= window);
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

/// The highest [`super::Beat::quality`] a slid beat ([`Slide`]) is given, so it is
/// never good: a beat the track walked through the noise to is not timed
/// from, however well it matched.
pub(super) const SLID_QUALITY: f32 = JUMP_QUALITY;
