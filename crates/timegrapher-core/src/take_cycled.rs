//! A take the stand turned through positions while it was read (a cycled
//! Power Reserve run, a plan's Cycle step), read a position at a time: its
//! session file names the first position, after the one the stand turned
//! the watch from if any, and the turns are the visits in its
//! `power-reserve.json` (#3440, ruled by Norm 263).

use super::*;
use crate::power_reserve::{self, cycle, Results, Visit};
use crate::session::{Position, ShapeSummary, POSITION_MIN_S};

/// The cycled run a reading of one of its positions is over. Averaged over
/// the run, the reading is of no one state of wind, so it carries this in
/// place of the hours after winding.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct RunRead {
    /// Hours after full wind at the run's start, 0 at full wind; `None`
    /// where the wind was not given.
    pub from_wind_h: Option<f64>,
    /// The run's length in true hours, from its first beat to its last.
    pub length_h: f64,
    /// The visits to the position that were read.
    pub visits: usize,
    /// The middle of the time measured in the position, true hours from
    /// the run's start, each visit weighted by its measured seconds;
    /// `None` where no beat was heard in any.
    pub middle_h: Option<f64>,
    /// What stands where a state of wind would, in words
    /// ([`crate::reading_text::run_words`]).
    pub text: String,
}

/// What every surface says beside a cycled run's readings (Norm 263 on
/// #3440).
pub const RUN_NOTE: &str = "The positions were read at different stages of the run, so the \
     differences between them can include some of the watch running down.";

/// The note for `readings`, given where a cycled run was read in more than
/// one position, and for no other take: a plan's step held in one position
/// keeps a cycle too (#3525), with no differences to speak of.
pub fn run_note(readings: &[session::Reading]) -> Option<&'static str> {
    run_note_over(readings.iter().filter(|r| r.run.is_some()).count())
}

/// [`run_note`] for a run read in this many positions.
pub fn run_note_over(positions: usize) -> Option<&'static str> {
    (positions > 1).then_some(RUN_NOTE)
}

/// One position of a cycled run, read.
#[derive(Debug, Clone)]
pub struct CycledPosition {
    pub position: Position,
    /// Seconds read, over its visits, less what is masked.
    pub duration_s: f64,
    pub measurement: Measurement,
    pub run: RunRead,
    /// Where its beat shape is measured, start and length: by
    /// [`analysis_take::shape_stretch`]'s rule inside one of its own
    /// measured stretches, never across a turn.
    pub shape_at: Option<(f64, f64)>,
    /// The shape kept with a take kept as its analysis alone, where it was
    /// measured inside this position's visits.
    pub shape_kept: Option<ShapeSummary>,
}

/// A position of a cycled run with too little measured to read, or whose
/// every visit was left out ([`Visit::left_out`]), and the stretch of the
/// last visit that says so.
#[derive(Debug, Clone, PartialEq)]
pub struct CycledLeft {
    pub position: Position,
    pub start_s: f64,
    pub end_s: f64,
    pub why: NoReading,
}

/// A cycled run read a position at a time.
pub struct CycledRead {
    pub files: Vec<PathBuf>,
    /// Whether the take was kept as its analysis alone.
    pub kept: bool,
    pub log: BeatLog,
    /// The positions read and those left out, each in the order first
    /// visited.
    pub positions: Vec<CycledPosition>,
    pub left_out: Vec<CycledLeft>,
}

/// The run of the take in `base` whose positions `session` reads apart:
/// where its session file `m` is as the app writes such a take's
/// ([`run_entry`]), and its `power-reserve.json` keeps the visits of a
/// cycle. Entries with any other times are read as they are written.
pub fn cycled_run(base: &Path, m: &Manifest) -> Result<Option<Results>, String> {
    if last_to_the_end(m).is_none() {
        return Ok(None);
    }
    let run = power_reserve::read_in(base)?;
    Ok(run.filter(|r| run_entry(m, r).is_some()))
}

/// How far an entry's times may lie from the visits' and still be theirs,
/// seconds: the session file rounds its own (Norm 263 on #3440).
const SAME_TIME_S: f64 = 0.1;

/// The entry of `m` the cycled `run` is read as, its last, where `m` is as
/// the app writes it: one entry that reads the whole take, or, where the
/// stand turned the watch to the first position after the take began, the
/// position it left (or several, moved by hand while the stand turned),
/// then the first visit's from its Settle on. The first visit is the one,
/// left out or not, as the app names its position when the stand arrives.
fn run_entry<'a>(m: &'a Manifest, run: &Results) -> Option<&'a RecordingEntry> {
    let first = visits_of(run)?.first()?;
    let (e, before) = last_to_the_end(m)?;
    let Some(start_s) = e.start_s else {
        return Some(e);
    };
    let position = e.position.as_deref().and_then(Position::parse)?;
    let ended = |b: &RecordingEntry| b.end_s.is_some_and(|t| t <= first.from_s + SAME_TIME_S);
    (Position::parse(&first.position) == Some(position)
        && start_s >= first.from_s - SAME_TIME_S
        && start_s <= first.measure_from_s + SAME_TIME_S
        && before.iter().all(ended))
    .then_some(e)
}

/// The last entry of `m` and those before it, where it could be a cycled
/// run's: every entry names the whole folder and is given no measuring
/// time and no Settle ([`entry_times`]; the app writes `settle_s = 0`,
/// which skips nothing), and the last reads to the end, from the start
/// where it is the only one.
fn last_to_the_end(m: &Manifest) -> Option<(&RecordingEntry, &[RecordingEntry])> {
    let plain = |e: &RecordingEntry| {
        let (settle_s, measure_s) = entry_times(e, m);
        names_whole_folder(&e.file) && measure_s.is_none() && settle_s.is_none_or(|s| s == 0.0)
    };
    let (e, before) = m.recordings.split_last()?;
    (m.recordings.iter().all(plain)
        && e.end_s.is_none()
        && e.start_s.is_none() == before.is_empty())
    .then_some((e, before))
}

/// The entries of `m` before the run's own: the positions the watch
/// was in while the stand hadn't yet turned it to the first. They are not
/// the run's, so none is read (Norm 263 on #3440).
/// Each is given from where the one before it ended, the first from the
/// take's start, and not from its own `start_s`: the app saves that as the
/// end of its Settle, or as its end where nothing of it was settled.
fn before_run(m: &Manifest) -> impl Iterator<Item = CycledLeft> + '_ {
    let before = m.recordings.split_last().map_or(&[][..], |(_, b)| b);
    let ends = |e: &RecordingEntry| e.end_s.unwrap_or(0.0);
    before.iter().enumerate().filter_map(move |(i, e)| {
        Some(CycledLeft {
            position: Position::parse(e.position.as_deref()?)?,
            start_s: i.checked_sub(1).map_or(0.0, |j| ends(&before[j])),
            end_s: ends(e),
            why: NoReading::BeforeRun,
        })
    })
}

/// The positions the take `m` in `base` was a test of, read or not: a
/// Positions Test's ([`library::positions_test_list`]), or those a cycled
/// run was set to go round, several of them. `None` for any other take,
/// and for recordings listed by hand (#3727).
///
/// [`library::positions_test_list`]: crate::library::positions_test_list
pub fn test_positions(base: &Path, m: &Manifest) -> Result<Option<Vec<Position>>, String> {
    if let Some(list) = crate::library::positions_test_list(base)? {
        return Ok(Some(list));
    }
    let run = cycled_run(base, m)?;
    let cycle = run.and_then(|r| r.cycle).filter(|c| c.several().is_some());
    Ok(cycle.map(|c| {
        let mut list: Vec<Position> = Vec::new();
        for p in c.positions.iter().filter_map(|p| Position::parse(p)) {
            if !list.contains(&p) {
                list.push(p);
            }
        }
        list
    }))
}

/// The visits of a cycled `run`, `None` for a run in one position.
fn visits_of(run: &Results) -> Option<&[Visit]> {
    let visits = &run.cycle.as_ref()?.visits[..];
    (!visits.is_empty()).then_some(visits)
}

/// The positions with anything measured of the take whose session file is
/// `m` and whose Power Reserve results are `run`, in the order first
/// visited, where its positions are read apart ([`cycled_run`]) and the
/// stand turned it to more than one; `None` for any other take, such as
/// a run held in one position (#3525), which keeps its one reading. A position that only ever got its Settle is not
/// one of the take's (#1980). From the visits alone, up to the last beat:
/// the sound isn't read (Norm 263 on #3593).
pub(crate) fn positions_measured(m: &Manifest, run: &Results) -> Option<Vec<String>> {
    run_entry(m, run)?;
    let visits = visits_of(run)?;
    if visits.iter().all(|v| v.position == visits[0].position) {
        return None;
    }
    let mut over: Vec<String> = Vec::new();
    for v in visits {
        let measured = !cycle::measured(std::slice::from_ref(v), run.last_beat_s).is_empty();
        if measured && !over.contains(&v.position) {
            over.push(v.position.clone());
        }
    }
    Some(over)
}

/// The take `m` in `base`, a cycled `run` ([`cycled_run`]) whose own entry,
/// the last, is `e`, opened once as [`measure_entry`] opens it and read a
/// position at a time ([`read_cycled`]). `usb` and `correction` are as
/// [`measure_entry`] takes them.
pub fn measure_cycled(
    base: &Path,
    m: &Manifest,
    e: &RecordingEntry,
    run: &Results,
    s: &EntrySettings,
    usb: impl FnOnce(&[PathBuf]) -> Result<Option<UsbClock>, String>,
    correction: impl FnOnce(&Path) -> Result<Option<(f64, String)>, String>,
) -> Result<CycledRead, String> {
    // Every entry's masks: the visits lie over the whole take.
    let e = &RecordingEntry {
        masked: (m.recordings.iter())
            .flat_map(|e| e.masked.iter().copied())
            .collect(),
        ..e.clone()
    };
    let opened = open_entry(base, m, e, s, usb, correction, |_, _| {})?;
    let mut read = read_cycled(opened, e, run, s);
    read.left_out.splice(0..0, before_run(m));
    Ok(read)
}

/// The cycled `run` of `opened`, its take's entry `e`, read a position
/// at a time: each over all its visits' measured stretches together
/// ([`cycle::measured_in`]), as the app's This Take table reads it
/// ([`session::position_rows`]), and with the doubts and the clock
/// every entry's reading names ([`measure_opened`]). A rate that differs
/// between a take's entries ([`rate_heard_instead`]) is not looked for: a
/// cycled run has one entry.
pub fn read_cycled(
    mut opened: OpenedEntry,
    e: &RecordingEntry,
    run: &Results,
    s: &EntrySettings,
) -> CycledRead {
    let visits = run.cycle.as_ref().map_or(&[][..], |c| &c.visits);
    let end_s = opened.log.duration_s;
    let stretches = cycle::measured_in(visits, end_s);
    let mut over: Vec<Position> = Vec::new();
    for p in visits.iter().filter_map(|v| Position::parse(&v.position)) {
        if !over.contains(&p) {
            over.push(p);
        }
    }
    let rows_of = |o: &OpenedEntry| {
        let take = (&o.log, o.clock.as_ref(), &o.breaks[..], &o.masked[..]);
        session::position_rows(&over, take, &[], &stretches, POSITION_MIN_S)
    };
    let mut rows = rows_of(&opened);
    // On Auto, read at the standard rate in reach, as an entry is.
    let heard = |r: &session::PositionRow| r.measurement.as_ref().is_some_and(|m| m.watch_heard);
    if opened.bph_set.is_none() && rows.iter().any(heard) {
        let guessed = opened.log.bph;
        opened.log.take_nearest_standard();
        if opened.log.bph != guessed {
            rows = rows_of(&opened);
        }
    }
    session::judge_rows_lock(&mut rows, opened.bph_set, &opened.log);
    let (mut positions, mut left_out) = (Vec::new(), Vec::new());
    for r in rows {
        let position = r.position;
        let own: Vec<&Visit> = (visits.iter())
            .filter(|v| Position::parse(&v.position) == Some(position))
            .collect();
        let Some(mut measurement) = r.measurement else {
            left_out.extend(left(position, r.duration_s, &own, end_s));
            continue;
        };
        measurement.take_doubts(s.stream.analysis.lift_known, opened.unlisted);
        clock_said(
            &mut measurement,
            opened.clock_ppm,
            &opened.clock_source,
            (opened.usb_not_used).map(|c| c.not_used(opened.clock.as_ref())),
        );
        measurement.clock_applied = opened.clock_applied;
        measurement.clock_known = opened.clock_known;
        measurement.recorded_on.clone_from(&opened.recorded_on);
        measurement.read_from.clone_from(&opened.read_from);
        let spans: Vec<(f64, f64)> = (stretches.iter())
            .filter(|t| t.0 == position)
            .map(|t| (t.1, t.2))
            .collect();
        positions.push(CycledPosition {
            position,
            duration_s: r.duration_s,
            measurement,
            run: run_read(run, &own, e.wind_h.filter(|h| h.is_finite()), &opened),
            shape_at: shape_in(&spans, &opened.masked),
            shape_kept: opened
                .kept
                .as_ref()
                .and_then(|k| kept_in(k.shape_of(0)?, &spans)),
        });
    }
    CycledRead {
        kept: opened.kept.is_some(),
        files: opened.files,
        log: opened.log,
        positions,
        left_out,
    }
}

/// Why the `position` of the visits `own` has no reading, `measured_s`
/// being all that was measured in it: by the visits that count, and only
/// where none does, why they were left out.
fn left(position: Position, measured_s: f64, own: &[&Visit], end_s: f64) -> Option<CycledLeft> {
    let counts = own.iter().rfind(|v| v.counts());
    let last = counts.or(own.last())?;
    Some(CycledLeft {
        position,
        start_s: last.from_s,
        end_s: last.to_s.unwrap_or(end_s).min(end_s),
        why: if let Some(why) = last.left_out {
            NoReading::Slipped(why)
        } else if measured_s > 0.0 {
            NoReading::Short {
                measured_s,
                length_s: last.to_s.unwrap_or(end_s).min(end_s) - last.from_s,
            }
        } else {
            NoReading::Nothing
        },
    })
}

/// The run as a reading over the visits `own` names it. Only what was
/// measured between the run's first beat and its last counts: the silence
/// after a watch stopped is in no visit read.
fn run_read(run: &Results, own: &[&Visit], from_wind_h: Option<f64>, o: &OpenedEntry) -> RunRead {
    let hours = |t: f64| crate::clean::true_time(o.clock.as_ref(), &o.breaks, t) / 3600.0;
    let from_h = hours(run.first_beat_s);
    let (mut visits, mut read_s, mut sum) = (0, 0.0, 0.0);
    for v in own {
        let spans = cycle::measured(std::slice::from_ref(*v), run.last_beat_s);
        let clear = (spans.iter())
            .flat_map(|&(a, b)| analysis_take::clear_of(&o.masked, a.max(run.first_beat_s), b));
        let before = read_s;
        for (a, b) in clear {
            // Cut where listening paused: nothing was measured in the pause,
            // so it counts wherever it fell, not half on each side.
            let mut at = a;
            let inside = o.breaks.iter().map(|k| k.audio_s);
            for to in inside.filter(|&t| a < t && t < b).chain([b]) {
                read_s += to - at;
                sum += (to - at) * (hours(0.5 * (at + to)) - from_h);
                at = to;
            }
        }
        visits += usize::from(read_s > before);
    }
    RunRead {
        from_wind_h,
        length_h: run.run_s / 3600.0,
        visits,
        middle_h: (read_s > 0.0).then(|| sum / read_s),
        text: crate::reading_text::run_words(run.run_s, from_wind_h),
    }
}

/// Where a shape is measured in one of `spans`: the longest clear stretch
/// ([`analysis_take::shape_stretch`]), of equals the first.
fn shape_in(spans: &[(f64, f64)], masked: &[(f64, f64)]) -> Option<(f64, f64)> {
    (spans.iter().rev())
        .filter_map(|&(a, b)| analysis_take::shape_stretch(masked, a, b))
        .max_by(|x, y| x.1.total_cmp(&y.1))
}

/// The take's one kept shape `s`, where all it was measured on lies in one of
/// `spans`.
fn kept_in(s: &analysis_take::StoredShape, spans: &[(f64, f64)]) -> Option<ShapeSummary> {
    (spans.iter().any(|&(a, b)| a <= s.from_s && s.to_s <= b)).then(|| s.summary_from())
}

#[cfg(test)]
#[path = "take_cycled_tests.rs"]
mod tests;
