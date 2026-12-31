//! `session` on a take the stand turned through positions (#3440): a
//! reading for each position. Core splits the run and reads it
//! ([`take::measure_cycled`]); here its readings are only put together.

use super::entries::{shape_read, shape_wanted, stream_config, Ctx, Entries, LeftOut};
use super::{position_of, Said};
use crate::session::{Reading, RecordingEntry};
use crate::{power_reserve, take};

/// The entry `e` of a cycled `run`, read a position at a time (core
/// [`take::measure_cycled`]): a reading for each position over all its
/// visits, and the positions with too little to read. No search for
/// repeating changes: the gaps between its visits repeat as the stand
/// turned. The entry's reference is of its own position alone.
pub(super) fn read(
    e: &RecordingEntry,
    run: &power_reserve::Results,
    c: &Ctx,
) -> Result<Entries, String> {
    let own = position_of(e)?;
    let (cfg, _) = stream_config(c)?;
    if !c.quiet {
        (c.say)(Said::Reading {
            file: &e.file,
            position: own,
        });
    }
    let settings = take::EntrySettings {
        stream: cfg.clone(),
        card_clock: c.card_clock,
        settle_s: None,
    };
    let read = take::measure_cycled(
        c.base,
        c.m,
        e,
        run,
        &settings,
        |f| c.usb.read(f),
        |first| take::correction_for(c.m, first, None, None),
    )?;
    let mut readings = Vec::new();
    for p in read.positions {
        let shape = if !shape_wanted(c, &p.measurement) {
            None
        } else if read.kept {
            p.shape_kept
        } else if let Some((from, len)) = p.shape_at {
            shape_read(c, &read.files, &read.log, (from, len))?
        } else {
            None
        };
        readings.push(Reading {
            bph_set: cfg.analysis.bph,
            bph_set_from: cfg.analysis.bph_from,
            run: Some(p.run),
            complication: None,
            temperature: crate::temperature::of_entry(c.base, &e.file),
            label: e.file.clone(),
            position: p.position,
            wind_h: None,
            date: e.date.clone(),
            notes: e.notes.clone(),
            duration_s: p.duration_s,
            bph: read.log.bph,
            measurement: p.measurement,
            cycles: Vec::new(),
            shape,
            reference: e.reference.clone().filter(|_| p.position == own),
        });
    }
    let left = (read.left_out.iter()).map(|l| left_out(e, l)).collect();
    // It holds no long run in one position, so it isn't read whole again
    // for one, which would find none: its entries name several.
    Ok((readings, left, None, 0.0))
}

/// A position of a cycled run left out, over its last visit.
fn left_out(e: &RecordingEntry, l: &take::CycledLeft) -> LeftOut {
    LeftOut {
        file: e.file.clone(),
        position: Some(l.position),
        start_s: l.start_s,
        end_s: Some(l.end_s),
        // As its readings: a run's visits give none.
        wind_h: None,
        why: l.why.to_string(),
    }
}
