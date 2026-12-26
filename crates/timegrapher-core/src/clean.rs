//! Which beats, stretches and bins a reading may use: the one place the
//! cuts in a take are decided.
//!
//! A take is cut wherever its beats on either side can't be read as one
//! run: a pause in listening and the gap it leaves in true time, a jump in
//! the beats, a stretch masked by hand, and a step in the clock log that no
//! listed pause explains. [`Cuts`] holds every one of them as a hole on
//! true time and answers, for every reading:
//!
//! - which beats count ([`Cuts::beats`]): those outside every mask, on true
//!   time;
//! - where the whole stretches are ([`Cuts::piece_cuts`]), each fitted on
//!   its own and combined by [`crate::timing::fit_pieces`];
//! - whether a bin is whole ([`Cuts::whole`], [`Cuts::bins`]): it reaches
//!   into no hole, even at its edge, and each of its parts holds a beat;
//! - which amplitude windows count ([`Cuts::amplitude_windows`]).
//!
//! The rule: no reading combines beats from both sides of a cut, and a bin
//! that only partly overlaps one is left out, never filled in from what is
//! left.

use crate::amplitude::AmplitudeWindow;
use crate::beats::Beat;
use crate::breaks::{Break, JUMP_MATCH_S};
use crate::clock::ClockFit;
use crate::timing::{TimingFit, WindowFit};
use serde::Serialize;

/// Seconds a bin or a hole's edge may be off by and still count as
/// meeting it rather than reaching across.
pub const EDGE_S: f64 = 1e-6;

/// Seconds with no beat that cut the beats like a hole: a reading never
/// fits across a longer pause between two beats, since the watch may have
/// been moved or handled, and beats may have been counted wrongly across
/// it. It is also the part of a bin that must hold a beat for the bin to
/// be whole ([`Cuts::whole`]).
pub const GAP_S: f64 = 2.0;

/// Cuts just before beats that follow a pause, on the beats' time axis.
/// Live's latest run and saved fits share this strict gap rule.
pub(crate) fn beat_pauses(beats: &[Beat]) -> impl DoubleEndedIterator<Item = f64> + '_ {
    beats
        .windows(2)
        .filter_map(|w| paused(&w[0], &w[1]).then_some(w[1].time - EDGE_S))
}

/// Seconds with no good beat ([`Beat::is_good`]) past which a fit does not
/// count beats across: from the last good beat before to the first after.
/// Beats are numbered on across such a stretch by the nearest whole count
/// ([`crate::beats::beats_on`]), so where listening stopped for part of a
/// beat the count carries a phase step, and a step under
/// [`crate::beats::JUMP_S`] is found by no jump search: one fit straight
/// across reads it as rate (#2739, a 1.5 s dropout read +2.0 s/d for
/// +10.0). One second is eight beats at 28,800 bph and five at 18,000. On
/// the corpus's referenced and smoke takes under 600 MB no fit moves with
/// it; a half-second rule moved two referenced files (one by 0.7 s/d)
/// across a few missed beats with no step. A stop of under about 0.9 s at
/// 28,800 is still read across (a 0.5 s stop read +9.85 s/d for +10.0).
pub const COUNT_GAP_S: f64 = 1.0;

/// Cuts just before the good beats that follow more than [`COUNT_GAP_S`]
/// with no good beat, on the beats' time axis: the fit's own beats, so
/// poor beats the tracker found in the noise of a dropout do not bridge it.
fn count_gaps(beats: &[Beat]) -> Vec<f64> {
    let good: Vec<&Beat> = beats.iter().filter(|b| b.is_good()).collect();
    good.windows(2)
        .filter(|w| count_unsure(w[0], w[1]))
        .map(|w| w[1].time - EDGE_S)
        .collect()
}

/// The `windows` whose rate is a figure: those with no count gap between
/// two of their `beats` (on true time, sorted), across which a step would
/// read as rate, as no fit counts across one (#3936). What is said or
/// drawn of the 10 s rates, and the noise of the rate's ±, read these;
/// whether a watch is heard is judged on every window
/// ([`crate::session::scatter_jitter_us`]), since at a wrong beat rate set
/// most have a gap and the watch is still there.
pub(crate) fn counted(mut windows: Vec<WindowFit>, beats: &[Beat]) -> Vec<WindowFit> {
    windows.retain(|w| {
        let lo = beats.partition_point(|b| b.time < w.start_s);
        let hi = beats.partition_point(|b| b.time < w.end_s);
        count_gaps(&beats[lo..hi]).is_empty()
    });
    windows
}

/// Whether good beat `b` comes so long after good beat `a` that the count
/// across is a guess: more than [`COUNT_GAP_S`]. The one rule for
/// [`count_gaps`] and the watch's last beat (`beats::last_watch_beat_s`).
pub(crate) fn count_unsure(a: &Beat, b: &Beat) -> bool {
    b.time - a.time > COUNT_GAP_S
}

/// Whether beat `b` follows beat `a` after a pause: more than [`GAP_S`]
/// between them. The one gap rule for [`beat_pauses`] and the watch's
/// last beat (`beats::last_watch_beat_s`).
pub(crate) fn paused(a: &Beat, b: &Beat) -> bool {
    b.time - a.time > GAP_S
}

/// What cut the take at a hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleKind {
    /// A pause in listening: from the last sound before it to the first
    /// after it. A break with no known length (a jump in the beats, a new
    /// position) is a hole of no width.
    Gap,
    /// A stretch masked by hand.
    Mask,
    /// A step in the clock log that no listed break explains.
    ClockStep,
}

/// One hole in a take, on true time.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Hole {
    pub start_s: f64,
    pub end_s: f64,
    pub kind: HoleKind,
}

/// One bin of [`Cuts::bins`], on true time, and whether it is whole.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bin {
    pub start_s: f64,
    pub end_s: f64,
    pub whole: bool,
    /// Beats in the bin, from its start up to its end.
    pub beats: usize,
}

/// True seconds from the start of the take for audio second `t`, as the
/// readings are measured: the clock fit's map, with the gaps in. Where
/// the clock log witnesses a pause ([`ClockFit::witnesses`]) its map holds
/// the gap the log shows, so a listed pause it saw no gap at adds nothing
/// (#646). Each of `breaks`' gaps the clock does not witness (with no
/// clock log, all of them) is added after it (a negative gap counts as
/// none).
pub fn true_time(clock: Option<&ClockFit>, breaks: &[Break], t: f64) -> f64 {
    let gaps = breaks.iter().filter(|b| b.audio_s <= t);
    clock.map_or(t, |c| c.map(t)) + gaps.map(|b| unwitnessed(clock, b)).sum::<f64>()
}

/// The gap at `b` that true time adds itself: none where the clock
/// witnesses the pause.
fn unwitnessed(clock: Option<&ClockFit>, b: &Break) -> f64 {
    match clock.is_some_and(|c| c.witnesses(b.audio_s)) {
        true => 0.0,
        false => b.gap_s.max(0.0),
    }
}

/// Every cut in a take, and the answers that follow from them.
#[derive(Debug, Clone)]
pub struct Cuts<'a> {
    clock: Option<&'a ClockFit>,
    /// The breaks, sorted, with a negative gap taken as none.
    breaks: Vec<Break>,
    /// For each break, the gaps true time adds up to it, its own in: a
    /// reading asks for true time at every break, and adding them up afresh
    /// for each made one of a take with 5,000 breaks take 30 ms.
    gaps: Vec<f64>,
    /// Masked stretches, audio seconds, cleaned.
    masked: Vec<(f64, f64)>,
    /// On true time, sorted by start.
    holes: Vec<Hole>,
}

impl<'a> Cuts<'a> {
    /// A take with no cuts.
    pub fn none() -> Cuts<'static> {
        Cuts {
            clock: None,
            breaks: Vec::new(),
            gaps: Vec::new(),
            masked: Vec::new(),
            holes: Vec::new(),
        }
    }

    /// The cuts of a take: its clock fit (if it has a clock log), its
    /// breaks (listed pauses, jumps in the beats, new positions; see
    /// [`crate::breaks`]) and its masked stretches (audio seconds, any
    /// order). A break with a negative gap (the recorder stamped the first
    /// sound after a pause before the last one before it) has none, since
    /// true time does not run back. With a clock fit, so does a listed
    /// pause its log does not show ([`ClockFit::keeps_gap`]): the log is the
    /// better witness (#646).
    pub fn new(clock: Option<&'a ClockFit>, breaks: &[Break], masked: &[(f64, f64)]) -> Self {
        let finite: Vec<Break> = breaks
            .iter()
            .filter(|b| b.audio_s.is_finite())
            .copied()
            .collect();
        let mut breaks = crate::breaks::as_kept(&finite, clock);
        breaks.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
        let pairs: Vec<[f64; 2]> = masked.iter().map(|&(a, b)| [a, b]).collect();
        let masked = crate::session::masked_spans(&pairs);
        let gaps = breaks
            .iter()
            .scan(0.0, |sum, b| {
                *sum += unwitnessed(clock, b);
                Some(*sum)
            })
            .collect();
        let mut cuts = Cuts {
            clock,
            breaks,
            gaps,
            masked,
            holes: Vec::new(),
        };
        cuts.holes = cuts.find_holes();
        cuts
    }

    fn find_holes(&self) -> Vec<Hole> {
        let clock_breaks = self.clock.map_or(&[][..], |c| &c.breaks[..]);
        let mut holes: Vec<Hole> = self
            .breaks
            .iter()
            .map(|b| {
                if b.gap_s <= 0.0 {
                    let p = self.true_time(b.audio_s);
                    return (p, p);
                }
                // From the last sound before the pause to the first after
                // it. A clock fit whose break was not moved to the listed
                // one ([`ClockFit::place_breaks`]) puts it at the log's
                // first line after the resume, so the sound between the two
                // lies in the gap.
                let start = self.true_time(b.audio_s - EDGE_S);
                let resume = clock_breaks
                    .iter()
                    .map(|c| c.audio_s)
                    .find(|&c| c >= b.audio_s && c - b.audio_s <= JUMP_MATCH_S)
                    .unwrap_or(b.audio_s);
                (start, self.true_time(resume).max(start))
            })
            .map(|(start_s, end_s)| Hole {
                start_s,
                end_s,
                kind: HoleKind::Gap,
            })
            .collect();
        holes.extend(
            clock_breaks
                .iter()
                // Explained: a listed break at the same second, or one
                // whose gap runs to it (above).
                .filter(|c| {
                    !self.breaks.iter().any(|b| {
                        (b.audio_s - c.audio_s).abs() < 1e-9
                            || (b.gap_s > 0.0
                                && c.audio_s >= b.audio_s
                                && c.audio_s - b.audio_s <= JUMP_MATCH_S)
                    })
                })
                .map(|c| Hole {
                    start_s: self.true_time(c.audio_s - EDGE_S),
                    end_s: self.true_time(c.audio_s),
                    kind: HoleKind::ClockStep,
                }),
        );
        holes.extend(self.masked.iter().map(|&(a, b)| Hole {
            start_s: self.true_time(a),
            end_s: self.true_time(b),
            kind: HoleKind::Mask,
        }));
        holes.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
        holes
    }

    /// True seconds from the start of the take for audio second `t`
    /// ([`true_time`]).
    pub fn true_time(&self, t: f64) -> f64 {
        let passed = self.breaks.partition_point(|b| b.audio_s <= t);
        let gaps = passed.checked_sub(1).map_or(0.0, |i| self.gaps[i]);
        self.clock.map_or(t, |c| c.map(t)) + gaps
    }

    /// The mean true time of the sound from `from` to `to` (audio seconds):
    /// each gap inside it counts for the share of the sound after it (Norm
    /// 262 on #4391).
    pub fn mean_time(&self, from: f64, to: f64) -> f64 {
        let clock_breaks = self.clock.map_or(&[][..], |c| &c.breaks[..]);
        let mut ends: Vec<f64> = (self.breaks.iter().chain(clock_breaks))
            .map(|b| b.audio_s)
            .filter(|&t| from < t && t < to)
            .collect();
        if ends.is_empty() {
            return self.true_time((from + to) / 2.0);
        }
        ends.extend([from, to]);
        ends.sort_by(f64::total_cmp);
        let parts = ends.windows(2).map(|w| (w[1] - w[0], (w[0] + w[1]) / 2.0));
        parts.map(|(s, mid)| s * self.true_time(mid)).sum::<f64>() / (to - from)
    }

    /// The first audio second in `from..=to` at which [`Self::true_time`]
    /// reaches `true_s` (`to` when it never does): the inverse of true
    /// time, found by halving, to a microsecond. True time never runs
    /// back, so a point inside a break's gap falls on the break.
    pub fn audio_time(&self, true_s: f64, from: f64, to: f64) -> f64 {
        if self.true_time(to) < true_s {
            return to;
        }
        let (mut lo, mut hi) = (from, to);
        while hi - lo > 1e-6 {
            let mid = 0.5 * (lo + hi);
            if self.true_time(mid) >= true_s {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        hi
    }

    /// The breaks, sorted, a negative gap taken as none.
    pub fn breaks(&self) -> &[Break] {
        &self.breaks
    }

    /// The masked stretches, audio seconds, cleaned and joined.
    pub fn masked(&self) -> &[(f64, f64)] {
        &self.masked
    }

    /// Every hole, on true time, sorted by start.
    pub fn holes(&self) -> &[Hole] {
        &self.holes
    }

    /// Where the whole stretch holding `end` (true time) starts: the end
    /// of the latest hole begun by `end`, or `end` itself inside one.
    /// Minus infinity with no hole by then. A mask that begins at `end`
    /// holds none of the sound before it, so the stretch up to there is
    /// read (#3970).
    pub fn stretch_from(&self, end: f64) -> f64 {
        self.latest_hole_end(end, |h| h.kind != HoleKind::Mask || h.start_s < end)
    }

    /// The end of the latest hole begun by `end` that `keep` keeps, or
    /// `end` itself inside one; minus infinity with none.
    fn latest_hole_end(&self, end: f64, keep: impl Fn(&Hole) -> bool) -> f64 {
        self.holes
            .iter()
            .filter(|h| keep(h) && h.start_s <= end)
            .map(|h| h.end_s.min(end))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Where the watch verdict's scatter looks back to from `end` (true
    /// time): the end of the latest hole begun by `end` that is not a
    /// mask, or `end` itself inside one; minus infinity with none. A mask
    /// is a hole the windows skip, not a cut in the sound: the watch runs
    /// on through it (Norm on #2029). Live and saved readings both look
    /// back from it.
    pub fn look_back_from(&self, end: f64) -> f64 {
        self.latest_hole_end(end, |h| h.kind != HoleKind::Mask)
    }

    /// Where the sound heard by `end` (true time) is counted from: the
    /// start (0), or the end of the latest hole before it that is not a
    /// mask. A mask removes bad sound but does not move the watch, so it
    /// does not restart the count (Norm on #2017).
    ///
    /// It differs from [`look_back_from`](Self::look_back_from) only
    /// inside a pause. There `look_back_from` gives `end` itself, so the
    /// verdict's look-back holds nothing and judges nothing yet, as
    /// `stretch_from` always has. This gives the start of the sound before
    /// the pause, so the seconds heard up to the pause still count toward
    /// the 10 s: a reading scrolled into a pause keeps the sound it heard
    /// ([`heard_s`](Self::heard_s)). Outside pauses the two agree, and 0
    /// here is minus infinity there.
    pub fn heard_from(&self, end: f64) -> f64 {
        let sound_end = self.sound_end(end);
        self.holes
            .iter()
            .filter(|h| h.kind != HoleKind::Mask && h.end_s <= sound_end)
            .map(|h| h.end_s)
            .fold(0.0, f64::max)
    }

    /// The seconds of sound heard by `end` (true time) since
    /// [`heard_from`](Self::heard_from), its masked seconds left out
    /// ([`crate::measure::awaiting_verdict`]). Inside a pause, the sound
    /// heard up to where it began.
    pub fn heard_s(&self, end: f64) -> f64 {
        let (from, sound_end) = (self.heard_from(end), self.sound_end(end));
        let masked: f64 = self
            .holes
            .iter()
            .filter(|h| h.kind == HoleKind::Mask)
            .map(|h| (h.end_s.min(sound_end) - h.start_s.max(from)).max(0.0))
            .sum();
        (sound_end - from - masked).max(0.0)
    }

    /// `end`, or the start of the pause (a hole that is not a mask) that
    /// holds it.
    fn sound_end(&self, end: f64) -> f64 {
        self.holes
            .iter()
            .filter(|h| h.kind != HoleKind::Mask && h.start_s <= end && end < h.end_s)
            .map(|h| h.start_s)
            .fold(end, f64::min)
    }

    /// The latest cut a reading over `beats` (true time, sorted) from
    /// `from` to `end` may not reach back across: the start of the whole
    /// stretch holding `end` ([`stretch_from`](Self::stretch_from)), or
    /// just before the first beat after the latest pause of more than
    /// [`GAP_S`] between two of its beats or of more than [`COUNT_GAP_S`]
    /// between two of its good beats (the cuts [`Self::fit_cuts`] makes),
    /// whichever is later. Minus infinity with neither.
    pub fn run_cut(&self, beats: &[Beat], from: f64, end: f64) -> f64 {
        let lo = beats.partition_point(|b| b.time < from);
        let hi = beats.partition_point(|b| b.time <= end);
        let run = beats.get(lo..hi).unwrap_or(&[]);
        let pause = beat_pauses(run)
            .chain(count_gaps(run))
            .fold(f64::NEG_INFINITY, f64::max);
        pause.max(self.stretch_from(end))
    }

    /// Whether audio second `t` falls in a masked stretch, ends included.
    pub fn is_masked(&self, t: f64) -> bool {
        // Cleaned: in order and joined, so the first to end at or after
        // `t` is the only one that can hold it.
        let at = self.masked.partition_point(|m| m.1 < t);
        self.masked.get(at).is_some_and(|m| m.0 <= t)
    }

    /// The beats a reading may use: those outside every masked stretch,
    /// their times moved onto true time.
    pub fn beats(&self, beats: &[Beat]) -> Vec<Beat> {
        beats
            .iter()
            .filter(|b| !self.is_masked(b.time))
            .map(|b| Beat {
                time: self.true_time(b.time),
                ..*b
            })
            .collect()
    }

    /// Where the whole stretches are cut, on true time, for
    /// [`crate::timing::fit_pieces`], [`crate::timing::sign_turns`] and
    /// [`crate::timing::residuals_pieces`]: each stretch ends where a
    /// hole starts and the next starts where it ends, so beats inside a
    /// hole belong to neither. A hole of no width is one cut.
    pub fn piece_cuts(&self) -> Vec<f64> {
        let mut cuts: Vec<f64> = self
            .holes
            .iter()
            .flat_map(|h| {
                if h.end_s > h.start_s + 2.0 * EDGE_S {
                    vec![h.start_s - EDGE_S, h.end_s - EDGE_S]
                } else {
                    vec![h.start_s - EDGE_S]
                }
            })
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts
    }

    /// Cuts for a reading of `beats` on true time: the listed holes,
    /// every pause of more than [`GAP_S`] between beats, and every stretch
    /// of more than [`COUNT_GAP_S`] with no good beat, which the count
    /// does not cross (#2739). As in [`Self::run_cut`], the first beat
    /// after a pause belongs to the new stretch (#638).
    pub fn fit_cuts(&self, beats: &[Beat]) -> Vec<f64> {
        let mut cuts = self.piece_cuts();
        cuts.extend(beat_pauses(beats));
        cuts.extend(count_gaps(beats));
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts
    }

    /// Whether a stretch from `start` to `end` on true time reaches into,
    /// or across, no hole. Meeting a hole's edge is not reaching into it.
    pub fn clear(&self, start: f64, end: f64) -> bool {
        !self
            .holes
            .iter()
            .any(|h| start < h.end_s - EDGE_S && end > h.start_s + EDGE_S)
    }

    /// Whether a bin from `start` to `end` on true time is whole: it is
    /// [`clear`](Self::clear) of every hole, and each of its stretches of
    /// about `part` seconds holds one of `beats` (on true time, sorted), so
    /// a dropout that no break lists leaves it out too.
    pub fn whole(&self, beats: &[Beat], start: f64, end: f64, part: f64) -> bool {
        self.clear(start, end) && covered(beats, start, end, part)
    }

    /// `n` bins of `len` seconds on true time, laid end to end from `t0`,
    /// each marked whole or not as [`whole`](Self::whole) says. A bin
    /// that is not whole is left out of a reading, never filled in.
    pub fn bins(&self, beats: &[Beat], t0: f64, len: f64, n: usize, part: f64) -> Vec<Bin> {
        (0..n)
            .map(|i| {
                let start_s = t0 + i as f64 * len;
                let end_s = start_s + len;
                let lo = beats.partition_point(|b| b.time < start_s);
                let hi = beats.partition_point(|b| b.time < end_s);
                Bin {
                    start_s,
                    end_s,
                    whole: self.whole(beats, start_s, end_s, part),
                    beats: hi - lo,
                }
            })
            .collect()
    }

    /// Fits over whole bins of `len` seconds, one every `step` seconds on
    /// the take's one tiling ([`nominal_windows`]), laid from the
    /// stretch's start `from` up to `to` (true time): the first from the
    /// tiling point at or after `from`, as a window snaps forward from its
    /// stretch's start, not from the stretch's first beat (#636). The
    /// tiling points before the one at or before the first beat hold no
    /// beat and are skipped. A
    /// bin is fitted on the beats from its start up to its end when it is
    /// [`whole`](Self::whole) with parts of `part` seconds, so none spans
    /// a hole or a dropout, and none needs a beat at or past its end, and
    /// when each part holds a good beat ([`Beat::is_good`]) too: the fit
    /// times from good beats only, so a window whose good beats sit in a
    /// few seconds of it would read the scatter of those seconds alone
    /// (#1432). Its rate is read from its two halves
    /// ([`crate::timing::window_fit`]), so a cycle that meets every bin of
    /// the tiling at one phase does not move them all (#2089). `beats` on
    /// true time, sorted.
    #[allow(clippy::too_many_arguments)]
    pub fn windows(
        &self,
        beats: &[Beat],
        bph: u32,
        from: f64,
        to: f64,
        len: f64,
        step: f64,
        part: f64,
    ) -> Vec<WindowFit> {
        self.windows_by(beats, (from, to), (len, step, part), |beats, s| {
            crate::timing::window_fit(beats, bph, s + len / 2.0)
        })
    }

    /// [`Self::windows`] from `from` to `to`, each window's fit given by
    /// `fit` from its beats and its start.
    pub(crate) fn windows_by(
        &self,
        beats: &[Beat],
        (from, to): (f64, f64),
        (len, step, part): (f64, f64, f64),
        fit: impl Fn(&[Beat], f64) -> Option<TimingFit>,
    ) -> Vec<WindowFit> {
        let mut out = Vec::new();
        let Some(first) = beats.get(beats.partition_point(|x| x.time < from)) else {
            return out;
        };
        let took: Vec<Beat> = beats.iter().filter(|b| b.is_tracked()).copied().collect();
        for (s, _) in nominal_windows(lay_from(first.time, from, step), to, len, step) {
            if self.whole(beats, s, s + len, part) && covered(&took, s, s + len, part) {
                let lo = beats.partition_point(|x| x.time < s);
                let hi = beats.partition_point(|x| x.time < s + len);
                if let Some(fit) = fit(&beats[lo..hi], s) {
                    out.push(WindowFit {
                        start_s: s,
                        end_s: s + len,
                        fit,
                    });
                }
            }
        }
        out
    }

    /// The cell of `cell` seconds of the take's one tiling on true time
    /// (cells laid from its first sample, #636) that the window `w`
    /// belongs to: the one its middle lies in, half-open, as
    /// [`Self::window_in`] takes a window into a stretch.
    pub fn cell_of(&self, w: &AmplitudeWindow, cell: f64) -> i64 {
        (self.window_middle(w) / cell).floor() as i64
    }

    /// A window's middle on true time: where it sits for every rule that
    /// places a window by time (#636).
    pub fn window_middle(&self, w: &AmplitudeWindow) -> f64 {
        (self.true_time(w.start_s) + self.true_time(w.end_s)) / 2.0
    }

    /// Whether the window `w` belongs to the stretch from `from_s` to
    /// `to_s` on true time: [`crate::session::window_in`]'s test, its
    /// middle from `from_s` up to but not at `to_s`, read on true time
    /// rather than the windows' own clock (#636).
    pub fn window_in(&self, w: &AmplitudeWindow, from_s: f64, to_s: f64) -> bool {
        crate::session::window_span_in(
            self.true_time(w.start_s),
            self.true_time(w.end_s),
            from_s,
            to_s,
        )
    }

    /// The amplitude windows a reading may use: those whose span on true
    /// time is [`clear`](Self::clear) of every hole.
    pub fn amplitude_windows<'w>(
        &self,
        windows: &'w [AmplitudeWindow],
    ) -> Vec<&'w AmplitudeWindow> {
        windows
            .iter()
            .filter(|w| self.clear(self.true_time(w.start_s), self.true_time(w.end_s)))
            .collect()
    }
}

/// Where [`Cuts::windows`] lays its windows of `step` seconds from, in a
/// stretch from `from` whose first beat is at `first`: the tiling point
/// at or before that beat, never before `from` ([`nominal_windows`]
/// then snaps it forward onto the tiling), as a window snaps forward
/// from its stretch's start, not from its first beat (#636).
pub fn lay_from(first: f64, from: f64, step: f64) -> f64 {
    if step > 0.0 && step.is_finite() {
        ((first / step).floor() * step).max(from)
    } else {
        first
    }
}

/// The cuts masked stretches make (audio seconds), for a reading that
/// takes its cuts as breaks: a break of no width at each end, sorted. The
/// stretches' beats are left out as well ([`crate::session::mask_log`]),
/// so no reading reaches across one or takes in a ragged edge beside one.
pub fn mask_breaks(masked: &[(f64, f64)]) -> Vec<Break> {
    let mut out: Vec<Break> = masked
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .map(|audio_s| Break {
            audio_s,
            gap_s: 0.0,
        })
        .collect();
    out.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
    out.dedup_by(|a, b| a.audio_s == b.audio_s);
    out
}

/// Whether every stretch of about `part` seconds from `start` to `end`
/// holds a beat (`beats` sorted by time): the span is split into as many
/// equal parts as `part` fits, at least one.
pub fn covered(beats: &[Beat], start: f64, end: f64, part: f64) -> bool {
    let k = ((end - start) / part).round().max(1.0) as usize;
    let len = (end - start) / k as f64;
    (0..k).all(|j| {
        let a = start + j as f64 * len;
        let i = beats.partition_point(|b| b.time < a);
        beats.get(i).is_some_and(|b| b.time < a + len)
    })
}

/// How far past a tiling point, as a share of a step, a time can be and
/// still count as on it ([`on_tiling`]): float error only.
pub const TILING_TOLERANCE: f64 = 1e-9;

/// The first time at or after `t` that is a whole number of `step`s from
/// the take's first sample (true time 0): where the one tiling (#636)
/// starts a window. Never before `t`, so a window snapped onto it never
/// reaches back into settling or a cut; but a `t` on a tiling point
/// whose float error puts it a hair past (`30.000000000004` after a clock
/// map) stays on that point, within [`TILING_TOLERANCE`] of a step,
/// rather than losing a whole step.
pub fn on_tiling(t: f64, step: f64) -> f64 {
    if step > 0.0 && step.is_finite() && t.is_finite() {
        (t / step - TILING_TOLERANCE).ceil() * step
    } else {
        t
    }
}

/// The nominal grid shared by window fits and their coverage denominator:
/// windows of `len` seconds, one every `step`, each starting on a whole
/// number of steps from the take's first sample (true time 0, #636), the
/// first at or after `from`, the last ending by `to`. So a 10 s reading
/// is five 2 s cells of the one tiling, and readings from any surface
/// line up. A missing fit does not remove its nominal window from this
/// grid.
pub fn nominal_windows(
    from: f64,
    to: f64,
    len: f64,
    step: f64,
) -> impl Iterator<Item = (f64, f64)> {
    let mut start = on_tiling(from, step);
    std::iter::from_fn(move || {
        if !start.is_finite()
            || !to.is_finite()
            || len <= 0.0
            || step <= 0.0
            || !len.is_finite()
            || !step.is_finite()
            || start + len > to + 1e-9
        {
            return None;
        }
        let span = (start, start + len);
        start += step;
        Some(span)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(start_s: f64, end_s: f64) -> AmplitudeWindow {
        AmplitudeWindow {
            start_s,
            end_s,
            even_deg: Some(280.0),
            odd_deg: Some(280.0),
            beat_error_ms: None,
            beat_error_unlock_ms: None,
            even_unlock_ms: None,
            odd_unlock_ms: None,
            even_drop_ms: None,
            odd_drop_ms: None,
            extra: None,
            sound_1: [f32::NAN; 2],
        }
    }

    fn brk(audio_s: f64, gap_s: f64) -> Break {
        Break { audio_s, gap_s }
    }

    /// True time from the sums [`Cuts`] keeps is the one added up afresh,
    /// to the bit, before, at and after each break, whatever the clock
    /// witnesses.
    #[test]
    fn the_gaps_kept_give_true_time_to_the_bit() {
        let breaks: Vec<Break> = (0..200)
            .map(|i| brk(7.3 * f64::from(200 - i), 0.1 * f64::from(i % 5) - 0.1))
            .collect();
        let mut paused: Vec<(f64, f64)> = (0..2000).map(|i| (f64::from(i), f64::from(i))).collect();
        for p in &mut paused[731..] {
            p.1 += 0.3;
        }
        let clock = ClockFit::new(&paused).unwrap();
        for clock in [None, Some(&clock)] {
            let cuts = Cuts::new(clock, &breaks, &[]);
            for b in cuts.breaks() {
                for t in [b.audio_s - 1e-6, b.audio_s, b.audio_s + 3.0] {
                    let afresh = true_time(clock, cuts.breaks(), t);
                    assert_eq!(cuts.true_time(t).to_bits(), afresh.to_bits(), "{t}");
                }
            }
        }
    }

    /// A stretch's mean time counts a step inside it for the sound after
    /// it, listed as a break or known to the clock log alone (#4391).
    #[test]
    fn a_mean_time_counts_a_step_only_the_clock_log_knows() {
        let pairs: Vec<(f64, f64)> = (0..300)
            .map(f64::from)
            .map(|t| (t, if t < 40.0 { t } else { t + 240.0 }))
            .collect();
        let clock = ClockFit::new(&pairs).unwrap();
        let listed = [brk(40.0, 240.0)];
        for cuts in [
            Cuts::new(Some(&clock), &[], &[]),
            Cuts::new(None, &listed, &[]),
        ] {
            // 30 s, and 240 s for the last 20 of its 60 s.
            let mean = cuts.mean_time(0.0, 60.0);
            assert!((mean - 110.0).abs() < 1.0, "{mean}");
            let before = cuts.mean_time(0.0, 30.0);
            assert!((before - 15.0).abs() < 0.1, "{before}");
        }
    }

    /// Ten times the breaks take about ten times as long to cut at, not a
    /// hundred: every reading of a long take builds its cuts again.
    #[test]
    fn cuts_cost_no_more_a_break_in_a_take_with_many() {
        let time = |n: u32| {
            let breaks: Vec<Break> = (0..n).map(|i| brk(f64::from(i), 0.0)).collect();
            let since = std::time::Instant::now();
            std::hint::black_box(Cuts::new(None, &breaks, &[]));
            since.elapsed().as_secs_f64()
        };
        // The least of many, in turn: a busy machine slows some of each.
        let (mut few, mut many) = (f64::INFINITY, f64::INFINITY);
        for _ in 0..25 {
            few = few.min(time(2_000));
            many = many.min(time(20_000));
        }
        let ratio = many / few;
        assert!(
            ratio < 40.0,
            "ten times the breaks took {ratio:.0} times as long"
        );
    }

    /// A window belongs to a stretch on true time by its middle, half-open,
    /// as `session::window_in` reads it on the windows' own clock (#636):
    /// after a 30 s pause at 100 s, the window from 100 to 102 s of audio
    /// sits at 131 s on true time.
    #[test]
    fn a_window_belongs_where_its_middle_lies_on_true_time() {
        let cuts = Cuts::new(None, &[brk(100.0, 30.0)], &[]);
        let before = window(10.0, 12.0);
        assert_eq!(cuts.window_middle(&before), 11.0);
        assert!(cuts.window_in(&before, 11.0, 12.0));
        assert!(!cuts.window_in(&before, 0.0, 11.0));
        assert!(crate::session::window_in(&before, 11.0, 12.0));
        let after = window(100.0, 102.0);
        assert_eq!(cuts.window_middle(&after), 131.0);
        assert!(cuts.window_in(&after, 130.0, 140.0));
        assert!(!cuts.window_in(&after, 100.0, 130.0));
        // On the windows' own clock it would sit in the pause's place.
        assert!(crate::session::window_in(&after, 100.0, 102.0));
    }

    /// Beats every 0.2 s from 0 to `to` audio seconds.
    fn beats_to(to: f64) -> Vec<Beat> {
        (0..)
            .map(|i| Beat {
                index: i,
                time: i as f64 * 0.2,
                quality: 1.0,
            })
            .take_while(|b| b.time < to)
            .collect()
    }

    /// A clock log every 10 s with a 30 s pause after 305 s of audio and
    /// no line at the pause, so the clock fit's break is at 305.1 s.
    fn paused_clock() -> ClockFit {
        let k = 1.0 + 20e-6;
        let mut pairs: Vec<(f64, f64)> = (0..=30)
            .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0 * k))
            .collect();
        pairs.extend((0..30).map(|i| {
            let t = 305.1 + i as f64 * 10.0;
            (t, 1.79e9 + t * k + 30.0)
        }));
        ClockFit::new(&pairs).unwrap()
    }

    #[test]
    fn gaps_are_from_the_last_sound_to_the_first_after() {
        let held = |breaks: &[Break]| -> Vec<(f64, f64)> {
            Cuts::new(None, breaks, &[])
                .holes()
                .iter()
                .map(|h| (h.start_s, h.end_s))
                .collect()
        };
        assert!(held(&[]).is_empty());
        // A jump, or a gap under 0 s, is a point.
        assert_eq!(held(&[brk(100.0, 0.0)]), [(100.0, 100.0)]);
        assert_eq!(held(&[brk(100.0, -0.2)]), [(100.0, 100.0)]);
        // A pause runs from just before its audio second to 30 s later on
        // true time, and moves the jump after it on by its gap.
        let h = held(&[brk(100.0, 30.0), brk(400.0, 0.0)]);
        assert_eq!(h.len(), 2);
        assert!(
            (h[0].0 - (100.0 - EDGE_S)).abs() < 1e-9 && h[0].1 == 130.0,
            "{h:?}"
        );
        assert_eq!(h[1], (430.0, 430.0));
        let cuts = Cuts::new(None, &[brk(100.0, 30.0)], &[]);
        assert_eq!(cuts.true_time(99.0), 99.0);
        assert_eq!(cuts.true_time(100.0), 130.0);
        assert!(cuts.clear(90.0, 100.0 - EDGE_S) && cuts.clear(130.0, 140.0));
        assert!(!cuts.clear(95.0, 105.0) && !cuts.clear(125.0, 135.0));
        // With a clock fit whose break sits at the log's first line after
        // the resume (305.1 s), the gap runs from the last sound before the
        // listed pause to there; moved to the listed break, to the resume.
        let clock = paused_clock();
        let listed = [brk(305.0, 30.0)];
        let cuts = Cuts::new(Some(&clock), &listed, &[]);
        assert_eq!(cuts.holes().len(), 1, "{:?}", cuts.holes());
        let h = cuts.holes()[0];
        assert!(
            (h.start_s - clock.map(305.0 - EDGE_S)).abs() < 1e-9,
            "{h:?}"
        );
        assert!((h.end_s - clock.map(305.1)).abs() < 1e-9, "{h:?}");
        assert!((h.end_s - h.start_s - 30.1).abs() < 0.01, "{h:?}");
        assert!(!cuts.clear(clock.map(305.05), clock.map(305.05) + 10.0));
        let mut placed = clock.clone();
        placed.place_breaks(&listed);
        let cuts = Cuts::new(Some(&placed), &listed, &[]);
        let h = cuts.holes()[0];
        assert!((h.end_s - placed.map(305.0)).abs() < 1e-9, "{h:?}");
        assert!(cuts.true_time(305.05) > h.end_s);
    }

    #[test]
    fn covered_needs_a_beat_in_every_part() {
        // Beats every 0.2 s with none from 52 s to 55 s.
        let beats: Vec<Beat> = beats_to(100.0)
            .into_iter()
            .filter(|b| !(52.0..55.0).contains(&b.time))
            .collect();
        assert!(covered(&beats, 40.0, 50.0, 2.0));
        assert!(!covered(&beats, 50.0, 60.0, 2.0));
        // Parts of 5 s each hold a beat; the hole is under one part.
        assert!(covered(&beats, 50.0, 60.0, 5.0));
        // A span not a whole number of parts is split into equal ones:
        // 11 s at about 2 s: six parts of 1.83 s, the second empty.
        assert!(!covered(&beats, 51.0, 62.0, 2.0));
        // Past the last beat, or with no beats, nothing is covered.
        assert!(!covered(&beats, 95.0, 105.0, 2.0));
        assert!(!covered(&[], 0.0, 10.0, 2.0));
        // A beat on a part's start counts; one on its end is the next's.
        let two = [
            Beat {
                index: 0,
                time: 0.0,
                quality: 1.0,
            },
            Beat {
                index: 1,
                time: 2.0,
                quality: 1.0,
            },
        ];
        assert!(covered(&two, 0.0, 4.0, 2.0));
        assert!(!covered(&two, -2.0, 2.0, 2.0));
    }

    #[test]
    fn a_reading_starts_after_the_latest_cut() {
        // A jump at 30 s, a mask from 60 to 70 s, and no beats from 82 to
        // 85 s.
        let cuts = Cuts::new(None, &[brk(30.0, 0.0)], &[(60.0, 70.0)]);
        let beats: Vec<Beat> = beats_to(100.0)
            .into_iter()
            .filter(|b| !(82.0..85.0).contains(&b.time))
            .collect();
        assert_eq!(cuts.stretch_from(20.0), f64::NEG_INFINITY);
        assert_eq!(cuts.stretch_from(40.0), 30.0);
        // Inside a mask, at the reading's own time: nothing to read.
        assert_eq!(cuts.stretch_from(65.0), 65.0);
        // Up to where a mask begins, the sound before it is read (#3970);
        // up to a break, nothing is, as before.
        assert_eq!(cuts.stretch_from(60.0), 30.0);
        assert_eq!(cuts.stretch_from(30.0), 30.0);
        assert_eq!(cuts.stretch_from(75.0), 70.0);
        assert_eq!(cuts.run_cut(&beats, 10.0, 20.0), f64::NEG_INFINITY);
        assert_eq!(cuts.run_cut(&beats, 25.0, 40.0), 30.0);
        // The pause is a cut once the reading takes in both its sides.
        assert_eq!(cuts.run_cut(&beats, 75.0, 81.0), 70.0);
        let at = cuts.run_cut(&beats, 75.0, 90.0);
        assert!((at - (85.0 - EDGE_S)).abs() < 1e-9, "{at}");
        // A pause of 1.8 s is no pause, but 1.8 s with no good beat is a
        // cut in the count (#2739): before the first good beat after it.
        let even: Vec<Beat> = beats_to(100.0)
            .into_iter()
            .filter(|b| !(82.1..83.7).contains(&b.time))
            .collect();
        let at = cuts.run_cut(&even, 75.0, 90.0);
        assert!((at - (83.8 - EDGE_S)).abs() < 1e-9, "{at}");
        let poor: Vec<Beat> = beats_to(100.0)
            .into_iter()
            .map(|b| Beat {
                quality: if (82.1..83.7).contains(&b.time) {
                    0.1
                } else {
                    1.0
                },
                ..b
            })
            .collect();
        assert!((cuts.run_cut(&poor, 75.0, 90.0) - at).abs() < 1e-9);
        // 0.6 s with no good beat (two beats missed) is no cut.
        let short: Vec<Beat> = beats_to(100.0)
            .into_iter()
            .filter(|b| !(82.1..82.5).contains(&b.time))
            .collect();
        assert_eq!(cuts.run_cut(&short, 75.0, 90.0), 70.0);
        // A masked stretch cuts at both ends, as a break of no width.
        let m = mask_breaks(&[(60.0, 70.0), (20.0, 25.0), (25.0, 26.0)]);
        let at: Vec<f64> = m.iter().map(|b| b.audio_s).collect();
        assert_eq!(at, [20.0, 25.0, 26.0, 60.0, 70.0]);
        assert!(m.iter().all(|b| b.gap_s == 0.0));
    }

    #[test]
    fn no_bin_reaches_into_a_hole() {
        // A 30 s pause after 100 s, a jump at 200 s, and a mask from 250 s
        // to 262 s: no 10 s bin on true time that reaches into any of them
        // is whole, nor one that holds beats from both sides.
        let breaks = [brk(100.0, 30.0), brk(200.0, 0.0)];
        let masked = [(250.0, 262.0)];
        let cuts = Cuts::new(None, &breaks, &masked);
        let beats = cuts.beats(&beats_to(400.0));
        let kinds: Vec<HoleKind> = cuts.holes().iter().map(|h| h.kind).collect();
        assert_eq!(kinds, [HoleKind::Gap, HoleKind::Gap, HoleKind::Mask]);
        let bins = cuts.bins(&beats, 0.0, 10.0, 44, 2.0);
        let whole: Vec<f64> = bins.iter().filter(|b| b.whole).map(|b| b.start_s).collect();
        // The pause is 100 to 130 s on true time, the jump at 230 s and
        // the mask 280 to 292 s.
        for b in bins.iter().filter(|b| b.whole) {
            for (a, z) in [(100.0, 130.0), (230.0, 230.0), (280.0, 292.0)] {
                assert!(
                    b.end_s <= a + EDGE_S || b.start_s >= z - EDGE_S,
                    "{b:?} reaches into {a}..{z}"
                );
            }
        }
        // A bin ending at a hole, or starting where one ends, is whole.
        assert!(whole.contains(&90.0) && whole.contains(&130.0));
        assert!(whole.contains(&220.0) && whole.contains(&230.0));
        // A bin ending where the mask starts is whole; those holding its
        // inside or its end are not.
        assert!(whole.contains(&270.0));
        assert!(!whole.contains(&280.0) && !whole.contains(&290.0));
        assert!(whole.contains(&300.0));
        // Past the last beat (430 s on true time) nothing is whole.
        assert!(whole.contains(&420.0) && !whole.contains(&430.0));
    }

    #[test]
    fn a_dropout_no_break_lists_leaves_its_bins_out() {
        // 3 s with no beats at 52 s: the bin holding it is not whole, its
        // neighbours are, and nothing is filled in.
        let cuts = Cuts::none();
        let beats: Vec<Beat> = beats_to(100.0)
            .into_iter()
            .filter(|b| !(52.0..55.0).contains(&b.time))
            .collect();
        let bins = cuts.bins(&beats, 0.0, 10.0, 10, 2.0);
        let out: Vec<f64> = bins
            .iter()
            .filter(|b| !b.whole)
            .map(|b| b.start_s)
            .collect();
        assert_eq!(out, [50.0]);
        assert_eq!(bins[0].beats, 50);
        assert_eq!(bins[5].beats, 35);
        // The same bins an hour long are cut by the same rule.
        let hour: Vec<Beat> = (0..)
            .map(|i| Beat {
                index: i,
                time: i as f64 * 0.2,
                quality: 1.0,
            })
            .take_while(|b| b.time < 3.0 * 3600.0)
            .filter(|b| !(5000.0..5003.0).contains(&b.time))
            .collect();
        let hours = cuts.bins(&hour, 0.0, 3600.0, 3, 2.0);
        assert_eq!(
            hours.iter().map(|b| b.whole).collect::<Vec<_>>(),
            [true, false, true]
        );
    }

    #[test]
    fn masked_beats_and_windows_are_left_out() {
        let cuts = Cuts::new(None, &[brk(100.0, 30.0)], &[(40.0, 50.0), (45.0, 60.0)]);
        // Overlapping masks are joined.
        assert_eq!(cuts.masked(), [(40.0, 60.0)]);
        let beats = cuts.beats(&beats_to(200.0));
        assert!(beats.iter().all(|b| !(40.0..=60.0).contains(&b.time)));
        // After the pause, beats are on true time.
        assert!(beats.iter().any(|b| (b.time - 130.0).abs() < 1e-9));
        let windows: Vec<AmplitudeWindow> = (0..100)
            .map(|i| window(i as f64 * 2.0, i as f64 * 2.0 + 2.0))
            .collect();
        let kept: Vec<f64> = cuts
            .amplitude_windows(&windows)
            .iter()
            .map(|w| w.start_s)
            .collect();
        assert!(kept.contains(&38.0) && kept.contains(&60.0) && kept.contains(&96.0));
        assert!(!kept.iter().any(|&s| (40.0..60.0).contains(&s)));
        // A window over the pause's audio second straddles it.
        let over = window(99.0, 101.0);
        assert_eq!(cuts.amplitude_windows(std::slice::from_ref(&over)).len(), 0);
    }

    #[test]
    fn whole_stretches_are_cut_at_both_ends_of_each_hole() {
        let cuts = Cuts::new(
            None,
            &[brk(100.0, 30.0), brk(200.0, 0.0)],
            &[(250.0, 262.0)],
        );
        let c = cuts.piece_cuts();
        // The pause from the last sound before it (just under 100 s) to
        // 130 s on true time; the jump at 230 s; the mask 280 to 292 s.
        let want = [100.0 - EDGE_S, 130.0, 230.0, 280.0, 292.0].map(|t| t - EDGE_S);
        assert_eq!(c.len(), want.len(), "{c:?}");
        assert!(
            c.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9),
            "{c:?}"
        );
    }

    #[test]
    fn a_listed_pause_the_clock_log_did_not_see_adds_no_time() {
        // A log with no step, a line every 10 s, and a 30 s pause listed at
        // 300 s: the log is the better witness, so the time after it is
        // the log's, and the pause is a break of no width (#646).
        let k = 1.0 + 20e-6;
        let pairs: Vec<(f64, f64)> = (0..=60)
            .map(|i| (i as f64 * 10.0, 1.79e9 + i as f64 * 10.0 * k))
            .collect();
        let log = ClockFit::new(&pairs).unwrap();
        assert!(log.witnesses(300.0) && log.breaks.is_empty());
        let listed = [Break {
            audio_s: 300.0,
            gap_s: 30.0,
        }];
        let cuts = Cuts::new(Some(&log), &listed, &[]);
        assert!((cuts.true_time(400.0) - log.map(400.0)).abs() < 1e-9);
        assert_eq!(cuts.breaks()[0].gap_s, 0.0);
        assert_eq!(log.unseen(&listed), 1);
        // A correction alone has no log to see it: the listed gap counts.
        let fixed = ClockFit::fixed(20.0, 600.0);
        assert!(!fixed.witnesses(300.0));
        let cuts = Cuts::new(Some(&fixed), &listed, &[]);
        assert!((cuts.true_time(400.0) - fixed.map(400.0) - 30.0).abs() < 1e-9);
        assert_eq!(fixed.unseen(&listed), 0);
        // A log that saw one pause and not another keeps only the one it
        // saw.
        let mut paused = paused_clock();
        let both = [
            Break {
                audio_s: 305.0,
                gap_s: 30.0,
            },
            Break {
                audio_s: 500.0,
                gap_s: 20.0,
            },
        ];
        paused.place_breaks(&both);
        assert_eq!(paused.unseen(&both), 1);
        let cuts = Cuts::new(Some(&paused), &both, &[]);
        assert!((cuts.true_time(550.0) - paused.map(550.0)).abs() < 1e-9);
        assert!((cuts.true_time(550.0) - cuts.true_time(250.0) - 330.0).abs() < 0.01);
        let gaps: Vec<f64> = cuts.breaks().iter().map(|b| b.gap_s).collect();
        assert_eq!(gaps, [30.0, 0.0]);
    }

    #[test]
    fn a_listed_pause_outside_the_clock_log_keeps_its_gap() {
        // A log that ended at 200 s, or started at 400 s, has no witness to
        // a pause at 300 s: its listed 30 s counts, as with no log (#646).
        let k = 1.0 + 20e-6;
        let line = |a: f64| (a, 1.79e9 + a * k);
        let listed = [Break {
            audio_s: 300.0,
            gap_s: 30.0,
        }];
        for (name, pairs) in [
            (
                "ended",
                (0..=20).map(|i| line(i as f64 * 10.0)).collect::<Vec<_>>(),
            ),
            (
                "started",
                (40..=60).map(|i| line(i as f64 * 10.0)).collect(),
            ),
        ] {
            let log = ClockFit::new(&pairs).unwrap();
            assert!(!log.witnesses(300.0), "{name}");
            assert!(
                log.witnesses(if name == "ended" { 100.0 } else { 500.0 }),
                "{name}"
            );
            assert_eq!(log.unseen(&listed), 0, "{name}");
            let cuts = Cuts::new(Some(&log), &listed, &[]);
            assert!(
                (cuts.true_time(350.0) - log.map(350.0) - 30.0).abs() < 1e-9,
                "{name}"
            );
            assert!(
                (cuts.true_time(250.0) - log.map(250.0)).abs() < 1e-9,
                "{name}"
            );
            assert_eq!(cuts.breaks()[0].gap_s, 30.0, "{name}");
        }
    }

    #[test]
    fn a_clock_step_no_break_lists_is_a_hole() {
        let clock = paused_clock();
        let cuts = Cuts::new(Some(&clock), &[], &[]);
        assert_eq!(cuts.holes().len(), 1);
        let h = cuts.holes()[0];
        assert_eq!(h.kind, HoleKind::ClockStep);
        assert!(!cuts.clear(h.start_s - 5.0, h.end_s + 5.0));
        assert!(cuts.clear(h.end_s, h.end_s + 10.0));
    }

    /// A start on a tiling point, carrying float error just past it, stays
    /// on that point and keeps its window (Norm, #1250); a start truly past
    /// a point goes on to the next one, never back.
    #[test]
    fn a_start_on_the_tiling_keeps_its_point_through_float_error() {
        assert_eq!(on_tiling(30.000000000004, 5.0), 30.0);
        assert_eq!(on_tiling(30.0, 5.0), 30.0);
        assert_eq!(on_tiling(29.99, 5.0), 30.0);
        assert_eq!(on_tiling(30.0001, 5.0), 35.0);
        assert_eq!(on_tiling(0.0, 2.0), 0.0);
        let w: Vec<_> = nominal_windows(30.000000000004, 50.0, 10.0, 5.0).collect();
        assert_eq!(w.first(), Some(&(30.0, 40.0)));
        assert_eq!(w.len(), 3);
    }

    /// A stretch starting at 12.3 s, just after a cut, whose first beat
    /// lies past it: the tiling point before that beat (10 s) is before
    /// the stretch's start, so the first window starts on the next one,
    /// never before the stretch (#636), though beats before it would cover
    /// a window from 10 s.
    #[test]
    fn no_window_starts_before_its_stretch() {
        let beats: Vec<Beat> = (0..480)
            .map(|i| Beat {
                index: i,
                time: i as f64 * 0.125,
                quality: 1.0,
            })
            .collect();
        let w = Cuts::none().windows(&beats, 28800, 12.3, 60.0, 10.0, 5.0, 2.0);
        assert_eq!(w.first().map(|w| w.start_s), Some(15.0));
        assert_eq!(lay_from(12.375, 12.3, 5.0), 12.3);
        assert_eq!(lay_from(12.375, 0.0, 5.0), 10.0);
    }

    /// A window is fitted only when every 2 s part holds a good beat
    /// (#1432): with beats all through it but good ones only in its first
    /// 5 s, as on seed 101's noise lead at 45 s, it is left out rather
    /// than read on those 5 s; a good beat each second is enough.
    #[test]
    fn a_window_needs_a_good_beat_in_every_part() {
        let poor = crate::beats::JUMP_QUALITY;
        let beats = |good: &dyn Fn(f64) -> bool| -> Vec<Beat> {
            (0..50)
                .map(|i| {
                    let time = i as f64 * 0.2;
                    let quality = if good(time) { 1.0 } else { poor };
                    Beat {
                        index: i,
                        time,
                        quality,
                    }
                })
                .collect()
        };
        let fit = |b: &[Beat]| Cuts::none().windows(b, 18000, 0.0, 10.0, 10.0, 5.0, 2.0);
        assert!(fit(&beats(&|t| t < 5.0)).is_empty());
        assert!(fit(&beats(&|t| t < 8.0)).is_empty());
        let w = fit(&beats(&|t| (t * 5.0).round() as i64 % 5 == 0));
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].fit.beats_used, 10);
        assert_eq!(fit(&beats(&|_| true)).len(), 1);
    }

    #[test]
    fn windows_lie_inside_each_stretch_and_need_no_beat_past_their_end() {
        // Beats every 0.125 s for exactly 10 s: one whole 10 s window,
        // though no beat falls at or after its end.
        let beats: Vec<Beat> = (0..80)
            .map(|i| Beat {
                index: i,
                time: i as f64 * 0.125,
                quality: 1.0,
            })
            .collect();
        let w = Cuts::none().windows(&beats, 28800, 0.0, 10.0, 10.0, 5.0, 2.0);
        assert_eq!(w.len(), 1);
        assert_eq!(
            (w[0].start_s, w[0].end_s, w[0].fit.beats_used),
            (0.0, 10.0, 80)
        );
        // A pause after 100 s and a mask: the windows keep one grid from
        // the first beat, none reaches into a hole, and a window over a
        // dropout no break lists is left out.
        let cuts = Cuts::new(None, &[brk(100.0, 30.0)], &[(150.0, 160.0)]);
        let beats: Vec<Beat> = cuts
            .beats(&beats_to(300.0))
            .into_iter()
            .filter(|b| !(250.0..253.0).contains(&b.time))
            .collect();
        let w = cuts.windows(&beats, 18000, 0.0, 330.0, 10.0, 5.0, 2.0);
        let starts: Vec<f64> = w.iter().map(|w| w.start_s).collect();
        let want: Vec<f64> = (0..65)
            .map(|i| i as f64 * 5.0)
            .filter(|&s| cuts.clear(s, s + 10.0) && !(241.0..253.0).contains(&s))
            .collect();
        assert_eq!(starts, want);
        assert!(starts.contains(&90.0) && starts.contains(&130.0) && starts.contains(&320.0));
        assert!(!starts.contains(&95.0) && !starts.contains(&175.0) && !starts.contains(&185.0));
    }

    /// 30 min of a watch 5 s/d fast at 28,800 bph whose timing swings
    /// 0.33 ms peak to peak with the escape wheel's 5 s turn, as on the
    /// corpus's ETA 2824 (#2089), with `scatter_s` of white timing scatter
    /// from `seed`, the wheel at phase `phase` of its turn at 0 s and
    /// `swing_s` half its peak to peak.
    fn wheel_beats(phase: f64, swing_s: f64, scatter_s: f64, seed: u64) -> Vec<Beat> {
        let period = crate::timing::period_s(0.125, 5.0);
        let mut rng = crate::synth::Rng::new(seed);
        (0..14_400)
            .map(|i| {
                let t = i as f64 * period;
                let turn = std::f64::consts::TAU * (t / 5.0 + phase);
                Beat {
                    index: i,
                    time: t + swing_s * turn.sin() + scatter_s * rng.normal(),
                    quality: 1.0,
                }
            })
            .collect()
    }

    /// The median of the 10 s windows' rates on the take's tiling.
    fn window_median(beats: &[Beat]) -> f64 {
        let to = beats.last().unwrap().time;
        let mut r: Vec<f64> = Cuts::none()
            .windows(beats, 28800, 0.0, to, 10.0, 5.0, 2.0)
            .iter()
            .map(|w| w.fit.rate_s_per_day)
            .collect();
        crate::dsp::median(&mut r)
    }

    /// The tiling steps 5 s, so the escape wheel's 5 s turn meets every
    /// window at one phase: a straight line through each read the turn's
    /// slope, the same in every window, and moved the windows' median
    /// over a s/d off the watch's rate by where the turn started (#2089,
    /// #2090). Read from their halves, every phase of the turn gives the
    /// watch's 5 s/d.
    #[test]
    fn a_wheel_turn_locked_to_the_tiling_leaves_the_window_rates_alone() {
        for k in 0..8 {
            let phase = k as f64 / 8.0;
            let m = window_median(&wheel_beats(phase, 0.000_165, 0.0, 1));
            assert!((m - 5.0).abs() < 0.05, "phase {phase}: median {m} s/d");
        }
    }

    /// On white timing scatter alone the halves' rates centre on the
    /// watch's and spread about 2/sqrt(3) as wide as a straight line's,
    /// the cost of being blind to the wheel: seeded, 20 µs of scatter.
    #[test]
    fn halves_rates_on_white_scatter_centre_on_the_rate() {
        let mut halves = Vec::new();
        let mut line = Vec::new();
        for seed in 1..=4 {
            let beats = wheel_beats(0.0, 0.0, 20e-6, seed);
            for w in Cuts::none().windows(&beats, 28800, 0.0, 1790.0, 10.0, 10.0, 2.0) {
                halves.push(w.fit.rate_s_per_day);
                let lo = beats.partition_point(|b| b.time < w.start_s);
                let hi = beats.partition_point(|b| b.time < w.end_s);
                line.push(
                    crate::timing::fit(&beats[lo..hi], 28800)
                        .unwrap()
                        .rate_s_per_day,
                );
            }
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let sd = |v: &[f64]| {
            let m = mean(v);
            (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() - 1) as f64).sqrt()
        };
        let se = sd(&halves) / (halves.len() as f64).sqrt();
        assert!(
            (mean(&halves) - 5.0).abs() < 3.0 * se,
            "mean {}",
            mean(&halves)
        );
        let ratio = sd(&halves) / sd(&line);
        assert!((ratio - 2.0 / 3f64.sqrt()).abs() < 0.08, "ratio {ratio}");
    }
}
