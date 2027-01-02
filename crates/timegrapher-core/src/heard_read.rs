//! What a take's steadiness tests and distributions read of it: only the
//! stretches a watch is heard in (Norm on #2480). A stretch no reading
//! hears a watch in is the stand, not the watch (#2183: silence is not
//! beats), so each is a cut: left out and cut at both ends on the take's
//! own time, before any join, as a mask is (#2451). One set-up for the
//! readings the heard flags come from ([`reading_engine`]) and one cut
//! ([`heard_read`]), which the app's Steadiness, Isochronism and
//! Distributions panes, `timegrapher series` and `timegrapher long` all
//! read through, so they read the same beats.

use crate::analysis::AnalysisConfig;
use crate::breaks::Break;
use crate::clean;
use crate::clock::ClockFit;
use crate::joined::{join_parts, Part, JOIN_S};
use crate::live::{LiveAnalyzer, LiveConfig, TrendReading};
use crate::session::Manifest;
use crate::stream::BeatLog;
use crate::take_context::{Stretches, TakeContext};

/// Where a take's readings are cut and what they leave out, in take
/// seconds, for [`reading_engine`]: its breaks, its changes of position
/// and the settling before each, and its masks by hand.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cuts<'a> {
    pub breaks: &'a [Break],
    pub changes: &'a [f64],
    pub settles: &'a [(f64, f64)],
    pub masked: &'a [(f64, f64)],
}

/// The engine a take's readings over time are read on, from its beat
/// `log` on `cfg`: no reading fits across one of the take's breaks, a move
/// or a settling's end ([`crate::take::reading_cuts`]), each settling is
/// left out as a mask is, so no reading falls where the watch was just
/// handled (#1233), and the rates are on `clock`. The one set-up of an
/// opened take's readings: the app's, `analyze --trend`'s and `series`'s
/// heard flags all come from it.
pub fn reading_engine(
    log: BeatLog,
    cfg: LiveConfig,
    cuts: Cuts,
    clock: Option<&ClockFit>,
) -> LiveAnalyzer {
    let mut live = LiveAnalyzer::from_log(log, cfg);
    live.set_breaks(crate::take::reading_cuts(
        cuts.breaks,
        cuts.changes,
        cuts.settles,
    ));
    live.set_masked_and_holes(cuts.masked, cuts.settles);
    live.set_rate_clock(clock);
    live
}

/// The readings over time of `log`, each averaged over `average_s`, as
/// the app's opened take and `analyze --trend` read them: the one set-up
/// ([`reading_engine`]) on every beat of the take, its rates on `clock`
/// where it corrects.
pub fn trend_of(
    log: &BeatLog,
    analysis: &AnalysisConfig,
    cuts: Cuts,
    clock: Option<&ClockFit>,
    average_s: f64,
) -> Vec<TrendReading> {
    let cfg = LiveConfig {
        analysis: analysis.clone(),
        max_beats: usize::MAX,
        ..Default::default()
    };
    let clock = clock.filter(|c| c.corrects());
    reading_engine(log.clone(), cfg, cuts, clock).trend(average_s)
}

/// A take's readings over `average_s`, read heard only: as the app's
/// opened take reads them, cut at its breaks, moves and settlings, with
/// its masks ([`trend_of`]), less what passes for a watch in the noise before
/// it in each of its `runs`, or in the whole take with none ([`unhear_lead`]).
pub fn take_trend(
    ctx: &TakeContext,
    m: &Manifest,
    runs: Option<&Stretches>,
    log: &BeatLog,
    analysis: &AnalysisConfig,
    average_s: f64,
) -> Vec<TrendReading> {
    let (moves, settles) = ctx.positions(m);
    let changes: Vec<f64> = moves.iter().map(|s| s.0).collect();
    let cuts = Cuts {
        breaks: &ctx.breaks,
        changes: &changes,
        settles: &settles,
        masked: &ctx.masked,
    };
    let clock = ctx.clock.as_ref();
    let mut trend = trend_of(log, analysis, cuts, clock, average_s);
    let whole = [(0.0, log.duration_s)];
    let (spans, holes) = runs.map_or((&whole[..], &[][..]), |s| (&s.read, &s.holes));
    let out = crate::session::with_holes(&ctx.masked, holes);
    unhear_lead(&mut trend, log, clock, &ctx.breaks, &out, spans);
    trend
}

/// How many readings end to end must hear a watch to be more than chance:
/// among a long take's many readings of noise, one can pass (Norm on #4248).
const MORE_THAN_CHANCE: f64 = 3.0;

/// What tells which of a take's stretches a watch is heard in: its
/// readings over time, each averaged over `average_s` (the Average Over;
/// `series --reading`), and where the take ends, seconds.
#[derive(Debug, Clone, Copy)]
pub struct Heard<'a> {
    pub trend: &'a [TrendReading],
    pub average_s: f64,
    pub end_s: f64,
}

impl Heard<'_> {
    /// The stretches of the take no reading hears a watch in, in time
    /// order ([`crate::live::unheard_spans`]), the opening stretch before
    /// the first reading that hears one included; none with no reading at
    /// all, while nothing is known either way.
    pub fn unheard(&self) -> Vec<(f64, f64)> {
        crate::live::unheard_spans(self.trend, self.average_s, self.end_s)
    }

    /// What [`heard_read`] leaves out: [`Self::unheard`], or with no
    /// reading at all the whole take, since none of it is known to hold a
    /// watch (#2183: silence is not beats), as [`Self::within`] reads it.
    pub fn left_out(&self) -> Vec<(f64, f64)> {
        if self.trend.is_empty() && self.end_s > 0.0 {
            return vec![(0.0, self.end_s)];
        }
        self.unheard()
    }

    /// The parts of the stretches `spans` a watch was heard in
    /// ([`crate::live::heard_spans`]): none with no reading at all.
    pub fn within(&self, spans: &[(f64, f64)]) -> Vec<(f64, f64)> {
        crate::live::heard_spans(self.trend, self.average_s, spans, self.end_s)
    }

    /// Whether what is heard in `spans` is no more than chance gives (Norm
    /// on #4248): each part heard is under [`MORE_THAN_CHANCE`] readings
    /// long, in a take whose own whole reading finds no watch
    /// (`watch_in_whole`, [`crate::longrun::whole_reading`]'s, asked for
    /// only then). Not where nothing is heard at all.
    pub fn by_chance(&self, spans: &[(f64, f64)], watch_in_whole: impl FnOnce() -> bool) -> bool {
        let least_s = MORE_THAN_CHANCE * self.average_s;
        let heard = self.within(spans);
        !heard.is_empty() && heard.iter().all(|&(a, b)| b - a < least_s) && !watch_in_whole()
    }

    /// Each of the runs `runs` from its first heard instant to its last
    /// ([`Self::within`]), a run with none heard dropped: what a take in
    /// positions joins (Norm on #2480). An unheard stretch inside a run
    /// stays in it, left out as a mask is, so the run keeps its time and
    /// each break in it the gap it held; only position changes are joined.
    pub fn trimmed(&self, runs: &[(f64, f64)]) -> Vec<(f64, f64)> {
        runs.iter()
            .filter_map(|&run| {
                let heard = self.within(&[run]);
                Some((heard.first()?.0, heard.last()?.1))
            })
            .collect()
    }
}

/// The noise before the watch in each of the runs `spans` of the take
/// `log`: from the run's start to the watch's, as every whole reading has
/// it ([`crate::session::lead_s`]); none for a run that opens on its watch,
/// or where no watch's start is found. `masked` is all the take leaves out.
pub fn leads(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[Break],
    masked: &[(f64, f64)],
    spans: &[(f64, f64)],
) -> Vec<(f64, f64)> {
    let others = crate::other_rate::spans(&log.other_rates);
    let cut = crate::session::with_holes(masked, &others);
    let lead = |&(from_s, to_s): &(f64, f64)| {
        let watch_s = crate::session::lead_s(log, clock, breaks, &cut, from_s, to_s)?;
        Some((from_s, watch_s))
    };
    spans.iter().filter_map(lead).collect()
}

/// The readings `trend`, with those in the noise before a run's watch
/// (`leads`, [`leads`]) that pass for one by chance said to hear none
/// (#4523): every one that ends before the watch starts, however many do
/// (Norm 263 on #4618).
pub fn unhear(trend: &mut [TrendReading], leads: &[(f64, f64)]) {
    for &(from_s, watch_s) in leads {
        for r in trend.iter_mut().filter(|r| r.t > from_s && r.t <= watch_s) {
            r.heard = false;
        }
    }
}

/// [`unhear`] of the readings `trend` of the take `log`, for its [`leads`].
pub fn unhear_lead(
    trend: &mut [TrendReading],
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[Break],
    masked: &[(f64, f64)],
    spans: &[(f64, f64)],
) {
    unhear(trend, &leads(log, clock, breaks, masked, spans));
}

/// A take as its steadiness tests and distributions read it
/// ([`heard_read`]).
#[derive(Debug, Clone)]
pub struct HeardRead {
    /// The beats read: a take read whole on its own time, or in
    /// positions the runs, each trimmed to its heard instants, joined on the
    /// take's clock.
    pub log: BeatLog,
    /// The cuts the readings stop at.
    pub breaks: Vec<Break>,
    /// The cuts on the take's own time, before any join: `breaks` for a
    /// take read whole.
    pub on_take: Vec<Break>,
    /// Every stretch left out on the take's time, start and end: masked by
    /// hand, a hole in a run, or heard no watch in.
    pub masked: Vec<(f64, f64)>,
    /// The stretches no reading hears a watch in, which `masked` holds.
    pub unheard: Vec<(f64, f64)>,
    /// The runs read, each from its first heard instant to its last
    /// ([`Heard::trimmed`]), when the take is read in positions.
    pub runs: Option<Vec<(f64, f64)>>,
    /// From where on the time read, and the seconds to add from there on to
    /// be true seconds from the take's first sound: each run's in a take
    /// read in positions; for one read whole, none or a gap listed before
    /// its first sound. What [`crate::steadiness::Config::time_out`] counts.
    pub time_out: Vec<(f64, f64)>,
    /// Seconds of the log's time not read: what `masked` leaves out inside
    /// it, the pauses the clock shows, and the short gaps the runs are
    /// joined with. A pause it doesn't show is a gap in `breaks`.
    pub unread_s: f64,
    /// The take's beats read, from before the join put them on `clock`, for
    /// whoever judges the lock ([`crate::analysis::lock_rate_of`]) on the
    /// sound card's own; none for a take read whole, whose `log` is on it
    /// still (#4012). Finding that rate here would go through every beat for
    /// the app's panes too, which never ask for it (#4284).
    pub before_join: Option<BeatLog>,
}

/// A take's beat `log`, cut at `breaks` with its masks by hand `masked`
/// already out of it, as its steadiness tests and distributions read it:
/// every stretch `heard` hears no watch in left out with the holes of
/// its runs (`stretches`, when it is read in positions), each cut at both
/// ends on the take's own time as a mask is ([`crate::session::leave_out`]);
/// then, read in positions, the runs, each trimmed to its first and last
/// heard instant, joined end to end on `clock` ([`crate::joined::join`]):
/// an unheard stretch inside a run keeps its time and its breaks' gaps.
/// A take with every reading heard reads exactly as with no cut, and as
/// with no `heard` at all, which is how `bundle` reads a take, and `long`
/// one no watch is heard in: its holes alone left out.
pub fn heard_read<P>(
    mut log: BeatLog,
    mut breaks: Vec<Break>,
    mut masked: Vec<(f64, f64)>,
    stretches: Option<&Stretches<P>>,
    heard: Option<Heard>,
    clock: Option<&ClockFit>,
) -> HeardRead {
    let unheard = heard.map_or_else(Vec::new, |h| h.left_out());
    let holes = stretches.map_or(&[][..], |s| &s.holes[..]);
    let cut = if unheard.is_empty() {
        holes.to_vec()
    } else {
        crate::session::with_holes(holes, &unheard)
    };
    crate::session::leave_out(&mut log, &mut breaks, &mut masked, &cut);
    let Some(s) = stretches else {
        return HeardRead {
            unread_s: crate::session::masked_within(&masked, 0.0, log.duration_s),
            time_out: time_out(&[((0.0, 0.0), 0.0)], (clock, &breaks), (clock, &breaks)),
            log,
            on_take: breaks.clone(),
            breaks,
            masked,
            unheard,
            runs: None,
            before_join: None,
        };
    };
    let runs = heard.map_or_else(|| s.read.clone(), |h| h.trimmed(&s.read));
    let part = Part {
        log: &log,
        spans: &runs,
        breaks: &breaks,
        clock,
    };
    let joined = join_parts(std::slice::from_ref(&part)).expect("one part");
    let landed: Vec<_> = runs
        .iter()
        .zip(&joined.spans[0])
        .filter_map(|(r, at)| Some((*r, at.as_ref()?.0)))
        .collect();
    // A pause the clock shows is time on it already, with no gap left in
    // the joined breaks to take off; one it doesn't show keeps its gap.
    let shown = clock.map_or(&[][..], |c| &c.breaks[..]);
    let within: f64 = landed
        .iter()
        .map(|&((a, b), _)| {
            let paused = shown.iter().filter(|p| p.audio_s > a && p.audio_s < b);
            crate::session::masked_within(&masked, a, b) + paused.map(|p| p.gap_s).sum::<f64>()
        })
        .sum();
    HeardRead {
        time_out: time_out(&landed, (clock, &breaks), (None, &joined.breaks)),
        unread_s: within + JOIN_S * landed.len().saturating_sub(1) as f64,
        log: joined.log,
        breaks: joined.breaks,
        on_take: breaks,
        masked,
        unheard,
        runs: Some(runs),
        before_join: Some(log),
    }
}

/// [`HeardRead::time_out`] of the runs `landed`, each with where it starts
/// in the log read, the take and the log each on its clock with its breaks.
fn time_out(
    landed: &[((f64, f64), f64)],
    take: (Option<&ClockFit>, &[Break]),
    read: (Option<&ClockFit>, &[Break]),
) -> Vec<(f64, f64)> {
    let take = clean::Cuts::new(take.0, take.1, &[]);
    let read = clean::Cuts::new(read.0, read.1, &[]);
    let mut out: Vec<(f64, f64)> = landed
        .iter()
        .map(|((from, _), at)| (*from, read.true_time(*at)))
        .map(|(from, at)| (at, take.true_time(from) - take.true_time(0.0) - at))
        .collect();
    // Time read that is the take's own wants nothing added.
    if out.iter().all(|o| o.1.abs() < 1e-9) {
        out.clear();
    }
    out
}

#[cfg(test)]
#[path = "heard_read_tests.rs"]
mod tests;
