//! When a plan's Cycle step ends (#3272): its [`Until`], and the rules
//! that read the watch's whole visits to decide it (Norm 242 on #3272,
//! issuecomment-7816763401).
//!
//! **One reading rule.** The verticals rule, the fall from full wind,
//! Steady and the Dynamic Poise skip all read whole visits ([`Read`]),
//! and read them the same way: a mean is taken per position first, each
//! position giving its latest `m = ⌈3/k⌉` whole visits when `k` positions
//! are read ([`MIN_VISITS_READ`]), then across positions, so a position
//! offset is never read as a change. A one-position Cycle never turns:
//! its visits are the `each_s` stretches of its one long visit
//! ([`spans`]). A rule is decided only when a visit closes, in
//! [`super::next`]; no surface compares a reading with a number.

use serde::{Deserialize, Serialize};

use super::EACH_POSITION_S;
use crate::breaks::Break;
use crate::escapement::Escapement;
use crate::power_reserve::{cycle, Heard, Pause, Visit, LIMIT_S, STOP_AFTER_S};
use crate::session::Position;
use crate::stream::BeatLog;

/// The verticals' mean amplitude at or under which a Dynamic Poise may
/// start, degrees: the default of [`Until::VerticalsAtOrUnder`] (Norm 242
/// on #3272, ruling 1). The poise factor 2·J1(θ)/θ is 0.129 here, about
/// the size it has at 300° with the sign flipped, and a mean of 190°
/// leaves 12° to 13° below the band round 219.5° in which the heavy spot
/// is withheld.
pub const POISE_START_DEG: f64 = 190.0;

/// The verticals' mean amplitude under which a Dynamic Poise step that
/// falls due is skipped, degrees (Norm 242 on #3272, ruling 1): below it
/// the reserve left is short and falling fast, and 8 stops take about
/// 11 min at the default 20 s settle and 60 s each, plus the turns. At
/// 150° exactly it runs.
pub const POISE_SKIP_UNDER_DEG: f64 = 150.0;

/// How many whole visits a mean reads at least: with `k` positions each
/// gives its latest ⌈3/k⌉ (Norm 242 on #3272, rule 0).
pub const MIN_VISITS_READ: usize = 3;

/// Hours after the wind within which a position's first visits must
/// begin to be its full-wind reference for [`Until::FallenBy`] (Norm 242
/// on #3272, ruling 2): later, it is no longer a full-wind figure.
pub const FULL_WIND_REF_H: f64 = 2.0;

/// The shortest half of [`Until::Steady`]'s two windows, seconds: whole
/// cycles spanning at least this, compared with as many cycles just
/// before them (Norm 242 on #3272, ruling 3).
pub const STEADY_HALF_S: f64 = 1800.0;

/// The amplitude drift, degrees per hour, at or under which the watch is
/// Steady (Norm 242 on #3272, ruling 3): the horology note's "under 5°
/// over 30 min".
pub const STEADY_AMPLITUDE_DEG_PER_H: f64 = 10.0;

/// The rate drift, s/d per hour, at or under which the watch is Steady
/// (Norm 242 on #3272, ruling 3): what 10°/h gives through a typical
/// isochronism of 0.05 to 0.2 s/d per degree.
pub const STEADY_RATE_PER_H: f64 = 2.0;

/// The fall from full wind a new [`Until::FallenBy`] is set to, degrees
/// (Hugh 199 on #3272, issuecomment-7816769788). Not a math constant: a
/// watch that starts near 260° reaches about 190° at this drop, the zone
/// the verticals rule aims for. The user changes it.
pub const FALLEN_BY_DEFAULT_DEG: f64 = 70.0;

/// When a Cycle step ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Until {
    /// After `h` hours.
    ForH { h: f64 },
    /// `h` hours after the run's wind (at once, if that has passed).
    HoursAfterWind { h: f64 },
    /// When the mean amplitude of the Cycle's verticals (of all its
    /// positions, where it has no vertical) is at or under `deg`.
    VerticalsAtOrUnder { deg: f64 },
    /// When amplitude has fallen `deg` below its full-wind figure.
    FallenBy { deg: f64 },
    /// When amplitude and rate have stopped drifting.
    Steady,
    /// When Continue is pressed: the plan waits here, showing the
    /// step's note, while the Cycle keeps cycling.
    Continue,
    /// When the watch stops, by the Power Reserve Test's own rule
    /// ([`crate::power_reserve::STOP_AFTER_S`]).
    Stops,
}

impl Until {
    /// The number the Until takes, hours or degrees; none for those that
    /// take none.
    pub fn value(self) -> Option<f64> {
        match self {
            Until::ForH { h } | Until::HoursAfterWind { h } => Some(h),
            Until::VerticalsAtOrUnder { deg } | Until::FallenBy { deg } => Some(deg),
            Until::Steady | Until::Continue | Until::Stops => None,
        }
    }

    /// Each kind of Until, in the order its menu offers them, with the
    /// value a kind picked anew starts at (Hugh 199 on #3272).
    pub const KINDS: [Until; 7] = [
        Until::ForH { h: 1.0 },
        Until::HoursAfterWind {
            h: super::DUE_AFTER_WIND_H,
        },
        Until::VerticalsAtOrUnder {
            deg: POISE_START_DEG,
        },
        Until::FallenBy {
            deg: FALLEN_BY_DEFAULT_DEG,
        },
        Until::Steady,
        Until::Stops,
        Until::Continue,
    ];

    /// Whether `other` is the same kind of Until, whatever its value.
    pub fn same_kind(self, other: Until) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
    }

    /// The Until with its number `v` (hours or degrees); one that takes
    /// none as it is.
    pub fn with_value(self, v: f64) -> Until {
        match self {
            Until::ForH { .. } => Until::ForH { h: v },
            Until::HoursAfterWind { .. } => Until::HoursAfterWind { h: v },
            Until::VerticalsAtOrUnder { .. } => Until::VerticalsAtOrUnder { deg: v },
            Until::FallenBy { .. } => Until::FallenBy { deg: v },
            other => other,
        }
    }

    /// The numbers a card's Until field takes; none for an Until with no
    /// number. A step runs [`LIMIT_S`] at most (#3632), counted from its
    /// own start, so hours after the wind can be more.
    pub fn value_range(self) -> Option<std::ops::RangeInclusive<f64>> {
        match self {
            Until::ForH { .. } => Some(0.1..=LIMIT_S / 3600.0),
            Until::HoursAfterWind { .. } => Some(0.1..=1000.0),
            Until::VerticalsAtOrUnder { .. } | Until::FallenBy { .. } => Some(1.0..=360.0),
            Until::Steady | Until::Stops | Until::Continue => None,
        }
    }

    pub(super) fn check(self) -> Result<(), String> {
        match self.value() {
            Some(v) if !(v.is_finite() && v > 0.0) => {
                Err(format!("until {v}: a number over 0 is needed"))
            }
            _ => Ok(()),
        }
    }
}

/// One visit's figures, as a rule reads them: step `step`'s visit (or,
/// in a one-position Cycle, `each_s` stretch) in `position`, measured
/// from `from_unix` to `to_unix` (after its Settle), its amplitude and
/// its rate at the run's test rate. `whole` when its Each Position ran to
/// the end with the watch heard throughout ([`spans`]); a visit cut by a
/// pause, a lost turn or Stop Plan isn't, and restarts Steady.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Read {
    pub step: usize,
    #[serde(deserialize_with = "position_code")]
    pub position: Position,
    /// When the visit began, before its Settle: the instant a full-wind
    /// reference is timed by, as the editor's [`super::needs_reference`]
    /// times it (Norm 244 on #3281).
    pub visit_unix: f64,
    pub from_unix: f64,
    pub to_unix: f64,
    pub amplitude_deg: Option<f64>,
    pub rate_s_per_day: Option<f64>,
    pub whole: bool,
}

/// A [`Read`]'s position as a paused run's file keeps it, by its code.
fn position_code<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Position, D::Error> {
    let code = String::deserialize(d)?;
    Position::parse(&code)
        .ok_or_else(|| serde::de::Error::custom(format!("\"{code}\" is not a position")))
}

/// One stretch of a cycled take a [`Read`] is made of: the visit's
/// position, its measured span in audio seconds, and whether it is whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub position: String,
    /// When its visit began, before the Settle ([`Read::visit_unix`]); a
    /// one-position stretch after the first begins where it is read.
    pub visit_s: f64,
    pub from_s: f64,
    pub to_s: f64,
    pub whole: bool,
}

/// How far under its `each_s` a visit may be measured and still be whole,
/// seconds: its parts' times, moved onto the saved sound's, may not add up
/// to the last bit (Norm 263 on #3408).
const WHOLE_SLACK_S: f64 = 0.001;

/// The stretches a cycle through `positions` positions reads, from its
/// `visits` heard to audio second `end_s` with the run's `pauses`: each
/// closed visit's measured span, whole when what was measured of it
/// ([`cycle::measured`]) comes to its `each_s` and no pause fell in it.
/// With one position, each visit's whole `each_s` stretches, from its
/// Settle and again from the settle after each hold, whole when no pause
/// fell in them, and what the E-STOP held a stretch of its own that isn't
/// (Norm 263 on #3408), as far as the stand was last read in place
/// (`end_s`, [`cycle::Cycle::read_to`]). A visit still open isn't read. One
/// left out is never whole, so the means pass over it and Steady starts
/// again after it (Norm 262 on #3415).
pub fn spans(
    visits: &[Visit],
    positions: usize,
    each_s: f64,
    pauses: &[Pause],
    end_s: f64,
) -> Vec<Span> {
    let heard = Heard {
        pauses: pauses.to_vec(),
        ..Heard::default()
    };
    heard.spans(visits, positions, each_s, end_s)
}

impl Heard {
    /// Whether a plan's Cycle, its run begun at `began_s` (its stand in the
    /// first position), stops its plan at `now_s` as no beat was heard in
    /// it: none in [`STOP_AFTER_S`] of sound listened to, as after a last
    /// beat, or, its time `over`, in [`EACH_POSITION_S`]: one over as it
    /// begins hardly listened (Norm 268 on #4687). Never once a beat was
    /// heard: [`Heard::stopped`] decides from there. A Power Reserve Test
    /// started by hand waits on.
    pub fn unheard(&self, now_s: f64, began_s: f64, over: bool) -> bool {
        let least_s = if over { EACH_POSITION_S } else { STOP_AFTER_S };
        self.last_s.is_none() && self.listened_s(began_s, now_s) >= least_s
    }

    /// [`spans`] of a run whose beats these are, still being heard: sound
    /// lost ([`Heard::lost`]) isn't measured. A stretch of one position
    /// that lost any isn't whole; a visit the stand turns from is kept that
    /// much longer instead (Norm 262 on #3729).
    pub fn spans(&self, visits: &[Visit], positions: usize, each_s: f64, end_s: f64) -> Vec<Span> {
        let span = |v: &Visit, a: f64, b: f64, whole: bool| Span {
            position: v.position.clone(),
            visit_s: if a > v.measure_from_s { a } else { v.from_s },
            from_s: a,
            to_s: b,
            whole: whole && !self.broken(a, b),
        };
        let mut out = Vec::new();
        for v in visits {
            let mut at = v.measure_from_s;
            match v.to_s {
                Some(b) if !v.counts() => out.push(span(v, at.min(b), b, false)),
                None if !v.counts() => {}
                to if positions == 1 && each_s > 0.0 => {
                    let end = to.unwrap_or(end_s);
                    // Past the last hold, the part to the end.
                    for &(a, b) in v.held.iter().chain([&(end, f64::INFINITY)]) {
                        let n = ((a.min(end) - at) / each_s).floor().max(0.0) as usize;
                        let ends = |j: usize| at + j as f64 * each_s;
                        out.extend((0..n).map(|j| {
                            let (a, b) = (ends(j), ends(j + 1));
                            span(v, a, b, self.listened_s(a, b) >= b - a)
                        }));
                        // Not read until its settle is over.
                        if a >= end || b > end {
                            break;
                        }
                        if b > at {
                            out.push(span(v, ends(n), b, false));
                            at = b;
                        }
                    }
                }
                Some(b) if b > at => {
                    let parts = cycle::measured(std::slice::from_ref(v), b);
                    let s: f64 = parts.iter().map(|&(a, b)| self.listened_s(a, b)).sum();
                    out.push(span(v, at, b, s >= each_s - WHOLE_SLACK_S));
                }
                _ => {}
            }
        }
        out
    }
}

/// A visit's amplitude and rate, none where it can't be read.
pub type Figures = (Option<f64>, Option<f64>);

/// A span's amplitude and rate, from the take's beats read at the run's
/// test rate (`log`), as `timegrapher session` measures a stretch
/// ([`crate::session::measure_masked`]): the one figure of a visit that
/// every rule reads. On no clock fit, so a fit that moves as the take
/// goes on changes none already read: a clock's error is the same in
/// both of Steady's windows, and no other rule reads the rate (Norm 263
/// on #3407). The breaks and masks that start after the span are left
/// out: they can't reach it, but any cut at all turns the last bit of
/// the rate ([`crate::timing::fit_pieces`]).
fn figures(log: &BeatLog, from: &ReadFrom, span: &Span) -> Figures {
    let end_s = span.to_s;
    let breaks = &from.breaks[..from.breaks.partition_point(|b| b.audio_s < end_s)];
    let masked = &from.masked[..from.masked.partition_point(|m| m.0 < end_s)];
    let m = crate::session::measure_masked(log, None, breaks, masked, span.from_s, end_s);
    (m.amplitude_deg, m.rate_s_per_day)
}

/// What a Cycle's visits are read from now, besides the beats: the
/// breaks and masks in time order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadFrom {
    /// Which reading of the beats heard so far
    /// ([`crate::live::LiveAnalyzer::past_gen`]).
    pub past_gen: u64,
    /// Which two of them read the beats before a time alike
    /// ([`crate::live::LiveAnalyzer::past_since`]).
    pub past_since: (u64, u64, f64),
    /// The beat rate the beats are read at.
    pub bph: u32,
    pub lift_deg: f64,
    pub escapement: Escapement,
    pub breaks: Vec<Break>,
    pub masked: Vec<(f64, f64)>,
}

impl ReadFrom {
    /// The time from which figures read from `self` may differ from those
    /// read from `other`: where the beats read again start, 0 for another
    /// beat rate, lift angle or escapement, or where the first break or
    /// mask that isn't in both starts, the earliest; none when the two are
    /// the same.
    fn differs_from_s(&self, other: &ReadFrom) -> Option<f64> {
        fn first<T: PartialEq>(a: &[T], b: &[T], start: fn(&T) -> f64) -> Option<f64> {
            let same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
            (a[same..].iter().chain(&b[same..]))
                .map(start)
                .min_by(f64::total_cmp)
        }
        let watch = |r: &ReadFrom| (r.bph, r.lift_deg, r.escapement);
        if watch(self) != watch(other) {
            return Some(0.0);
        }
        let beats = (self.past_gen != other.past_gen).then(|| {
            let (was, now, from_s) = self.past_since;
            let known = (was, now) == (other.past_gen, self.past_gen);
            if known {
                from_s
            } else {
                0.0
            }
        });
        let breaks = first(&self.breaks, &other.breaks, |b| b.audio_s);
        let masks = first(&self.masked, &other.masked, |m| m.0);
        (beats.into_iter().chain(breaks).chain(masks)).min_by(f64::total_cmp)
    }
}

/// The figures of a Cycle's closed visits, each measured as it closes and
/// kept (#3407), so a visit that ends costs a measurement or a few,
/// however long the run.
#[derive(Clone, Debug, Default)]
pub struct Kept {
    from: ReadFrom,
    visits: Vec<(Span, Figures)>,
    /// The amplitudes each of `visits` was measured from.
    sides: Vec<Vec<[Option<f64>; 2]>>,
}

/// Each side's amplitude in the windows of `log` that reach into `span`.
fn sides_in<'a>(log: &'a BeatLog, span: &Span) -> impl Iterator<Item = [Option<f64>; 2]> + 'a {
    let w = &log.amplitude_windows;
    let from = w.partition_point(|w| w.end_s <= span.from_s);
    let to = w.partition_point(|w| w.start_s < span.to_s).max(from);
    w[from..to].iter().map(|w| [w.even_deg, w.odd_deg])
}

impl Kept {
    /// The visits measured, oldest first.
    pub fn visits(&self) -> &[(Span, Figures)] {
        &self.visits
    }

    /// Measures those of the closed `spans` not measured yet whose beats
    /// are final (up to `final_s`), and again those a change in what they
    /// are read `from` reaches: all of them for the beat rate,
    /// lift angle or escapement, else those ending after the beats read
    /// again, or the mask or break that changed, start (Norm 263 on #3407). With one to measure it
    /// reads `log`, the whole take's, and measures again too each visit
    /// kept whose amplitude windows have changed. Listening judges a
    /// window against the sound up to about 80 s after it (its chunk
    /// closing, its neighbours; Norm 263 on #3600), and a co-axial's
    /// against the take so far, at any later time
    /// ([`crate::amplitude::screen_unlock_beat_error`]). How many were
    /// measured.
    pub fn read(
        &mut self,
        spans: &[Span],
        final_s: f64,
        from: ReadFrom,
        log: impl FnOnce() -> Option<BeatLog>,
    ) -> usize {
        let changed_s = from.differs_from_s(&self.from).unwrap_or(f64::INFINITY);
        let keep = (self.visits.iter().zip(spans))
            .take_while(|((v, _), s)| v == *s && v.to_s <= changed_s)
            .count();
        let new = spans[keep..].iter().take_while(|s| s.to_s <= final_s);
        let log = match new.clone().next() {
            Some(_) => match log() {
                Some(log) => Some(log),
                None => return 0,
            },
            None => None,
        };
        self.visits.truncate(keep);
        self.sides.truncate(keep);
        let mut n = 0;
        if let Some(log) = log {
            for ((span, f), sides) in self.visits.iter_mut().zip(&mut self.sides) {
                if !sides_in(&log, span).eq(sides.iter().copied()) {
                    *f = figures(&log, &from, span);
                    *sides = sides_in(&log, span).collect();
                    n += 1;
                }
            }
            for s in new {
                self.visits.push((s.clone(), figures(&log, &from, s)));
                self.sides.push(sides_in(&log, s).collect());
                n += 1;
            }
        }
        self.from = from;
        n
    }
}

/// How many of each position's latest whole visits a mean over `k`
/// positions reads: ⌈[`MIN_VISITS_READ`] / k⌉.
pub fn visits_each(k: usize) -> usize {
    MIN_VISITS_READ.div_ceil(k.max(1))
}

fn mean(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

/// `positions` once each, in their order.
pub(super) fn distinct(positions: &[Position]) -> Vec<Position> {
    let mut out: Vec<Position> = Vec::new();
    for p in positions {
        if !out.contains(p) {
            out.push(*p);
        }
    }
    out
}

/// The positions the verticals rule reads: a Cycle's verticals, or all
/// its positions where it has none.
pub fn verticals_of(positions: &[Position]) -> Vec<Position> {
    let all = distinct(positions);
    let v: Vec<Position> = all.iter().copied().filter(|p| p.is_vertical()).collect();
    if v.is_empty() {
        all
    } else {
        v
    }
}

/// Whether the verticals rule reads a Cycle's verticals: false for one
/// position, or none vertical, whose rule reads "until it is under…"
/// (Hugh 199 on #3272).
pub fn reads_verticals(positions: &[Position]) -> bool {
    distinct(positions).len() > 1 && positions.iter().any(|p| p.is_vertical())
}

/// Position `p`'s latest `m` whole visits in `reads` (oldest first)
/// whose `fig` is known, newest first.
fn latest(reads: &[Read], p: Position, m: usize, fig: fn(&Read) -> Option<f64>) -> Vec<f64> {
    reads
        .iter()
        .rev()
        .filter(|r| r.whole && r.position == p)
        .filter_map(fig)
        .take(m)
        .collect()
}

/// The first of `positions` that step `step` visited whole and read no
/// amplitude in, in any of its visits: what an Until that needs every
/// position's waits for (#4689).
pub(super) fn no_amplitude_in(
    positions: &[Position],
    step: usize,
    reads: &[Read],
) -> Option<Position> {
    let own = |p| (reads.iter()).filter(move |r| r.step == step && r.whole && r.position == p);
    let faint =
        |&p: &Position| own(p).next().is_some() && own(p).all(|r| r.amplitude_deg.is_none());
    positions.iter().copied().find(faint)
}

fn amplitude(r: &Read) -> Option<f64> {
    r.amplitude_deg
}

fn rate(r: &Read) -> Option<f64> {
    r.rate_s_per_day
}

/// The mean amplitude of `positions` over `reads`, by rule 0: each
/// position's latest ⌈3/k⌉ whole visits, then across positions. None
/// until every position has them.
pub fn mean_amplitude(positions: &[Position], reads: &[Read]) -> Option<f64> {
    let ps = distinct(positions);
    let m = visits_each(ps.len());
    let means: Option<Vec<f64>> = ps
        .iter()
        .map(|&p| {
            let v = latest(reads, p, m, amplitude);
            (v.len() == m).then(|| mean(&v)).flatten()
        })
        .collect();
    mean(&means?)
}

/// The verticals' mean amplitude when a Dynamic Poise step falls due,
/// from the whole vertical visits of the latest step that read any (an
/// earlier step's, read hours before, never stands in), by rule 0 over
/// that step's verticals with as many as each has, up to ⌈3/k⌉; none
/// before any vertical was read. The step is skipped when this is under
/// [`POISE_SKIP_UNDER_DEG`] (Norm 242 on #3272, ruling 1; Norm 244 on
/// #3281).
pub fn poise_mean(reads: &[Read]) -> Option<f64> {
    let vertical = |r: &&Read| r.whole && r.amplitude_deg.is_some() && r.position.is_vertical();
    let step = reads.iter().rev().find(vertical)?.step;
    let own: Vec<Read> = reads.iter().copied().filter(|r| r.step == step).collect();
    let seen: Vec<Position> = own.iter().filter(vertical).map(|r| r.position).collect();
    let ps = distinct(&seen);
    let m = visits_each(ps.len());
    let means: Vec<f64> = ps
        .iter()
        .filter_map(|&p| mean(&latest(&own, p, m, amplitude)))
        .collect();
    mean(&means)
}

/// Whether a Dynamic Poise step falling due with these `reads` is
/// skipped: the verticals' mean ([`poise_mean`]) when it is under
/// [`POISE_SKIP_UNDER_DEG`].
pub fn poise_skip(reads: &[Read]) -> Option<f64> {
    poise_mean(reads).filter(|&m| m < POISE_SKIP_UNDER_DEG)
}

/// How far a Cycle's positions have fallen from full wind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fall {
    /// Fallen this far, degrees: the mean over positions of each one's
    /// full-wind reference less its latest visits.
    By(f64),
    /// Not yet read: a reference or the latest visits still to come.
    NotYet,
    /// This position has no full-wind reference: it wasn't read within
    /// [`FULL_WIND_REF_H`] of the wind.
    NoReference(Position),
}

/// How far `positions` have fallen from full wind, for a run wound at
/// `wound_unix`, at `now_unix` (Norm 242 on #3272, ruling 2). A
/// position's reference is the mean of its first ⌈3/k⌉ whole visits
/// after the wind, from any step, counting only those whose visit
/// ([`Read::visit_unix`]) began within
/// [`FULL_WIND_REF_H`] of it (Norm 244 on #3281): fewer while that time
/// lasts is not yet read; after it, the visits there are, at least one.
/// Now is its latest ⌈3/k⌉. Never a reference made from a later visit.
pub fn fall(positions: &[Position], reads: &[Read], wound_unix: f64, now_unix: f64) -> Fall {
    let ps = distinct(positions);
    let m = visits_each(ps.len());
    let limit = wound_unix + FULL_WIND_REF_H * 3600.0;
    let mut sum = 0.0;
    let mut not_yet = false;
    for &p in &ps {
        let reference: Vec<f64> = reads
            .iter()
            .filter(|r| r.whole && r.position == p)
            .filter(|r| r.visit_unix >= wound_unix && r.visit_unix <= limit)
            .filter_map(amplitude)
            .take(m)
            .collect();
        let open = now_unix <= limit;
        if reference.is_empty() && !open {
            return Fall::NoReference(p);
        }
        let now = latest(reads, p, m, amplitude);
        let settled = reference.len() == m || (!reference.is_empty() && !open);
        match (settled, now.len() == m) {
            (true, true) => sum += mean(&reference).unwrap_or(0.0) - mean(&now).unwrap_or(0.0),
            _ => not_yet = true,
        }
    }
    if not_yet || ps.is_empty() {
        Fall::NotYet
    } else {
        Fall::By(sum / ps.len() as f64)
    }
}

/// Where a Cycle stands against [`Until::Steady`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Steadiness {
    /// Not enough whole cycles yet for two windows: `read_s` seconds of
    /// whole visits since the start, or since the visit that wasn't whole
    /// at `restarted_unix`.
    Short {
        read_s: f64,
        restarted_unix: Option<f64>,
    },
    /// The drift between the two windows, degrees and s/d per hour.
    Drift {
        amplitude_per_h: f64,
        rate_per_h: f64,
    },
}

impl Steadiness {
    /// Whether the watch is Steady: both drifts within their limits.
    pub fn steady(self) -> bool {
        match self {
            Steadiness::Short { .. } => false,
            Steadiness::Drift {
                amplitude_per_h,
                rate_per_h,
            } => {
                amplitude_per_h.abs() <= STEADY_AMPLITUDE_DEG_PER_H
                    && rate_per_h.abs() <= STEADY_RATE_PER_H
            }
        }
    }
}

/// A window's per-position mean of `fig` over every whole visit in it,
/// then across positions; none if a position has none.
fn window_mean(w: &[Read], fig: fn(&Read) -> Option<f64>) -> Option<f64> {
    let ps = distinct(&w.iter().map(|r| r.position).collect::<Vec<_>>());
    let means: Option<Vec<f64>> = ps
        .iter()
        .map(|&p| {
            mean(
                &w.iter()
                    .filter(|r| r.position == p)
                    .filter_map(fig)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    mean(&means?)
}

fn centre(w: &[Read]) -> f64 {
    (w[0].from_unix + w[w.len() - 1].to_unix) / 2.0
}

/// Where a Cycle of `k` visits a round stands against Steady, from its
/// own visits `reads` (oldest first; Norm 242 on #3272, ruling 3). The
/// latest whole cycles that span at least [`STEADY_HALF_S`] are compared
/// with as many whole cycles just before them; a visit that isn't whole
/// starts the windows over from the next.
pub fn steadiness(k: usize, reads: &[Read]) -> Steadiness {
    let k = k.max(1);
    let start = reads.iter().rposition(|r| !r.whole).map_or(0, |i| i + 1);
    let restarted_unix = start.checked_sub(1).map(|i| reads[i].from_unix);
    let seq = &reads[start..];
    let short = Steadiness::Short {
        read_s: seq
            .first()
            .map_or(0.0, |f| seq[seq.len() - 1].to_unix - f.from_unix),
        restarted_unix,
    };
    let cycles = seq.len() / k;
    let tail = |n: usize| &seq[seq.len() - n * k..];
    let Some(n) = (1..=cycles).find(|&n| {
        let w = tail(n);
        w[w.len() - 1].to_unix - w[0].from_unix >= STEADY_HALF_S
    }) else {
        return short;
    };
    if 2 * n > cycles {
        return short;
    }
    let both = tail(2 * n);
    let (a, b) = both.split_at(n * k);
    let dt_h = (centre(b) - centre(a)) / 3600.0;
    let drift =
        |fig: fn(&Read) -> Option<f64>| Some((window_mean(b, fig)? - window_mean(a, fig)?) / dt_h);
    match (drift(amplitude), drift(rate)) {
        (Some(amplitude_per_h), Some(rate_per_h)) if dt_h > 0.0 => Steadiness::Drift {
            amplitude_per_h,
            rate_per_h,
        },
        _ => short,
    }
}

/// Where a Cycle stands against an Until its visits decide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Judged {
    /// The Until is met: the step ends.
    Met,
    /// The verticals' (or the positions') mean amplitude now; none
    /// before every position has its visits.
    Mean(Option<f64>),
    /// How far it has fallen from full wind.
    Fallen(Fall),
    /// Where it stands against Steady.
    Steady(Steadiness),
}

/// Step `step`, a Cycle through `positions` ending `until`, judged from
/// the run's `reads` (oldest first) for a run wound at `wound_unix`, at
/// `now_unix`; none for an Until its visits don't decide.
pub fn judge(
    until: Until,
    positions: &[Position],
    step: usize,
    reads: &[Read],
    wound_unix: f64,
    now_unix: f64,
) -> Option<Judged> {
    let own: Vec<Read> = reads.iter().copied().filter(|r| r.step == step).collect();
    let met = |yes: bool, j: Judged| if yes { Judged::Met } else { j };
    match until {
        Until::VerticalsAtOrUnder { deg } => {
            let m = mean_amplitude(&verticals_of(positions), &own);
            Some(met(m.is_some_and(|m| m <= deg), Judged::Mean(m)))
        }
        Until::FallenBy { deg } => {
            let f = fall(positions, reads, wound_unix, now_unix);
            Some(met(matches!(f, Fall::By(x) if x >= deg), Judged::Fallen(f)))
        }
        Until::Steady => {
            // One round's visits: a position listed twice counts twice.
            let s = steadiness(positions.len(), &own);
            Some(met(s.steady(), Judged::Steady(s)))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "until_tests.rs"]
mod tests;
