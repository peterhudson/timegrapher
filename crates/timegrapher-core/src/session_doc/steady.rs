//! A take's steadiness, isochronism and cycles, a position at a time, for a
//! report's page: as `timegrapher series` reads a take, from the beats heard
//! in each position, joined ([`crate::heard_read`]).

use super::entries::{open, stream_config, wheels, Ctx};
use crate::heard_read::{heard_read, take_trend, Heard};
use crate::joined::MIN_S;
use crate::longterm::LongConfig;
use crate::power_reserve::{cycle, Visit};
use crate::session::{self, leave_out, Cycle, Manifest, Position, Reading};
use crate::steadiness::{self, Config, IsoRead, SeriesCheck};
use crate::take_context::{Masks, TakeContext};
use crate::{longrun, take};

/// What the tests find in one position, or in a run the stand turned.
#[derive(Debug, Clone)]
pub struct Tested {
    /// None for a run the stand turned: tested whole, every position
    /// together, as the app's panes do.
    pub position: Option<Position>,
    /// Seconds of beats heard.
    pub heard_s: f64,
    /// Why there is nothing, or what was found.
    pub found: Result<Found, Untested>,
}

/// Why a position has no tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Untested {
    /// Under [`MIN_S`] of beats heard.
    Short,
    /// Its recordings can't be read as one, as on two clock logs.
    Apart,
}

#[derive(Debug, Clone)]
pub struct Found {
    /// The rate's, the amplitude's and the beat error's tests.
    pub series: Vec<SeriesCheck>,
    /// The isochronism, of each position in a run the stand turned.
    pub isochronism: Vec<(Option<Position>, IsoRead)>,
    /// The period search's, as `session` lists them.
    pub cycles: Vec<Cycle>,
}

/// The tests of the take `c` in each position of `readings`, in their order,
/// `readings` being some of those it gave.
pub fn tested(c: &Ctx, readings: &[&Reading]) -> Result<Vec<Tested>, String> {
    if let (Some(run), Some(last)) = (take::cycled_run(c.base, c.m)?, c.m.recordings.last()) {
        let m = Manifest {
            recordings: vec![last.clone()],
            ..c.m.clone()
        };
        let visits = run.cycle.map(|cycle| cycle.visits).unwrap_or_default();
        return Ok(vec![read(c, &m, None, &visits)?]);
    }
    let mut positions: Vec<Position> = Vec::new();
    for r in readings {
        if !positions.contains(&r.position) {
            positions.push(r.position);
        }
    }
    let one = |position| {
        // Its entries at the readings' state of wind.
        let own = |e: &&session::RecordingEntry| {
            e.position.as_deref().and_then(Position::parse) == Some(position)
                && (readings.iter()).any(|r| r.position == position && r.wind_h == e.wind_h)
        };
        let m = Manifest {
            recordings: c.m.recordings.iter().filter(own).cloned().collect(),
            ..c.m.clone()
        };
        read(c, &m, Some(position), &[])
    };
    positions.into_iter().map(one).collect()
}

/// The tests of the entries of `m`, in `position`, or of a run's `visits`.
fn read(
    c: &Ctx,
    m: &Manifest,
    position: Option<Position>,
    visits: &[Visit],
) -> Result<Tested, String> {
    let none = |heard_s, why| Tested {
        position,
        heard_s,
        found: Err(why),
    };
    let (stream, _) = stream_config(c)?;
    let analysis = stream.analysis.clone();
    let settings = take::EntrySettings {
        stream,
        card_clock: c.card_clock,
        settle_s: c.o.settle,
    };
    let opened = TakeContext::open_by(c.base, m, settings, Masks::Cut, |e, s| open(e, c, s));
    let (mut ctx, mut log) = match opened {
        Ok(opened) => opened,
        Err(_) => return Ok(none(0.0, Untested::Apart)),
    };
    let stretches = match visits {
        [] => match ctx.spans(m) {
            Ok(stretches) => stretches,
            Err(_) => return Ok(none(0.0, Untested::Short)),
        },
        // On its own time, each turn and its Settle left out, never joined.
        _ => {
            let turns = cycle::left_out(visits, log.duration_s);
            leave_out(&mut log, &mut ctx.breaks, &mut ctx.masked, &turns);
            None
        }
    };
    let clock = ctx.clock.as_ref();
    let cfg = Config::default();
    let average_s = cfg.rate_reading_s;
    let trend = take_trend(&ctx, m, stretches.as_ref(), &log, &analysis, average_s);
    let heard = Heard {
        trend: &trend,
        average_s,
        end_s: log.duration_s,
    };
    let whole = [(0.0, log.duration_s)];
    let spans = stretches.as_ref().map_or(&whole[..], |s| &s.read);
    let in_whole = || longrun::whole_reading(&log, clock, &ctx.breaks).watch_heard;
    let heard_s = match heard.by_chance(spans, in_whole) {
        true => 0.0,
        false => heard.within(spans).iter().map(|(a, b)| b - a).sum(),
    };
    if heard_s < MIN_S {
        return Ok(none(heard_s, Untested::Short));
    }
    let breaks = ctx.breaks.clone();
    let masked = ctx.masked.clone();
    let read = heard_read(log, breaks, masked, stretches.as_ref(), Some(heard), clock);
    let (log, breaks) = (&read.log, &read.breaks);
    let lc = LongConfig {
        wheels: wheels(c, log.bph),
        unread_s: read.unread_s,
        lock_rate: (read.before_join.as_ref()).and_then(crate::analysis::lock_rate_of),
        ..Default::default()
    };
    // Joined, it is on its clock already.
    let on_clock = stretches.is_some();
    let mut long = longrun::read_take(log, clock, breaks, on_clock, analysis.bph, &lc);
    let clock = clock.filter(|_| !on_clock);
    let report = steadiness::check(log, clock, &long, &lc, &cfg);
    // The cycles the Steadiness panes name (#659).
    steadiness::hold_to_family(&mut long, &report);
    let isochronism = match visits {
        [] => vec![(None, report.isochronism)],
        _ => steadiness::isochronism_by_position(log, clock, breaks, visits, &cfg)
            .into_iter()
            .map(|p| (Position::parse(&p.position), p.curve))
            .collect(),
    };
    Ok(Tested {
        position,
        heard_s,
        found: Ok(Found {
            series: report.series,
            isochronism,
            cycles: session::cycles(&long, &lc.wheels),
        }),
    })
}
