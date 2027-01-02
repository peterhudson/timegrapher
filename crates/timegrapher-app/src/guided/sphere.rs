//! The whole-sphere Positions Test (#3064) as a guided test: its two rounds
//! and the third visits they ask for, and its results kept one row a
//! position. Its lists, orders, figures and words are core's
//! ([`timegrapher_core::sphere`]).

use super::*;
use crate::app::position::Names;
use timegrapher_core::sphere::{Rows, SphereSize, SphereTable, Visit, WholeSphere};
use timegrapher_core::stand::note;

/// A whole-sphere test under way.
#[derive(Debug, Clone, Copy)]
pub struct SphereRun {
    pub size: SphereSize,
    /// The rounds have been asked which positions to visit a third time,
    /// which is asked once.
    third_asked: bool,
}

/// A visit read: its position, the middle of its sound in seconds, and its
/// measurement, none where too little was left to read.
type VisitRead<'a> = (session::Position, f64, Option<&'a Measurement>);

impl Test {
    /// A whole-sphere test of `size` positions, its two rounds to come.
    pub fn sphere(size: SphereSize) -> Self {
        Test {
            sphere: Some(SphereRun {
                size,
                third_asked: false,
            }),
            ..Test::of_stops(&size.two_rounds()).unwrap_or_else(Test::new)
        }
    }

    /// Its size, where it is a whole-sphere test.
    pub fn sphere_size(&self) -> Option<SphereSize> {
        self.sphere.map(|s| s.size)
    }

    /// Both rounds of a whole-sphere test read: the positions they ask for
    /// a third time join its stops, once. Whether any did.
    pub fn add_third_visits(&mut self) -> bool {
        let Some(run) = self.sphere.as_mut().filter(|s| !s.third_asked) else {
            return false;
        };
        run.third_asked = true;
        let size = run.size;
        let third = size.third_visits(&self.visits());
        let keys = third.iter().filter_map(Stop::key);
        self.order.extend(keys.filter_map(Position::of_core));
        self.stops = self.order.iter().map(|p| p.core().into()).collect();
        !third.is_empty()
    }

    /// Each visit read so far.
    fn visits(&self) -> Vec<Visit> {
        with_figures(&self.visits_read())
    }

    /// The same, with its measurement: reading i is of stretch i.
    fn visits_read(&self) -> Vec<VisitRead<'_>> {
        (self.readings_so_far().iter().zip(&self.spans))
            .map(|(r, &(_, from, to))| (r.position, (from + to) / 2.0, Some(&r.measurement)))
            .collect()
    }

    /// A whole-sphere test's rows to keep, one a position visited, and its
    /// own figures.
    pub(super) fn sphere_kept(&self, size: SphereSize) -> (Vec<KeptRow>, WholeSphere) {
        let (mut rows, whole) = sphere_rows(size, &self.visits_read());
        for i in 0..self.spans.len() {
            let Some(note) = self.stand_flag(i) else {
                continue;
            };
            let row = rows
                .iter_mut()
                .find(|r| Some(&r.position) == note.position.as_ref());
            if let Some(row) = row {
                row.stand_notes.push(note);
            }
        }
        (rows, whole)
    }

    /// A whole-sphere test's table: its rows in the order visited while it
    /// runs, then as an opened one's.
    pub(crate) fn sphere_table(&self) -> Option<SphereTable> {
        let (positions, whole) = self.sphere_size()?.read(&self.visits());
        let rows = match self.readings {
            Some(_) => Rows::Fastest,
            None => Rows::Visited,
        };
        Some(whole.table(&positions, rows))
    }

    /// The notes under a whole-sphere test's table, each once: what core
    /// found in each visit's sound, why its saved take has no reading of
    /// one, and what its stand flagged.
    pub(crate) fn sphere_notes(&self, names: Names) -> Vec<String> {
        // A visit that gave no rate needs no word once another has, nor one
        // its saved take left out a word but why.
        let rated = |p: session::Position| {
            let of = |r: &Reading| r.position == p && r.measurement.rate_s_per_day.is_some();
            self.readings_so_far().iter().any(of)
        };
        let mut noted = self.readings_so_far().to_vec();
        noted.retain(|r| {
            let blank = self.is_left_out(r.position) && !has_figure(&r.measurement);
            r.measurement.rate_s_per_day.is_some() || !(blank || rated(r.position))
        });
        let estimate = text_report::estimate_note(&noted).map(String::from);
        let conditions = noted.iter().flat_map(|r| {
            text_report::conditions(&r.position.label_in(names), r.bph_set, &r.measurement)
        });
        let left = (self.left_out.iter())
            .filter(|l| self.is_left_out(l.0) && !rated(l.0))
            .map(|(p, why)| text_report::left_out_line(&p.label_in(names), why));
        let stand = (self.stand_notes.iter()).filter_map(|(i, fault)| {
            let p = self.order.get(*i)?;
            Some(fault.words(&p.core().label_in(names)))
        });
        let mut notes: Vec<String> = Vec::new();
        for n in estimate
            .into_iter()
            .chain(conditions)
            .chain(left)
            .chain(stand)
        {
            if !notes.contains(&n) {
                notes.push(n);
            }
        }
        notes
    }
}

/// The visits with a measurement, as core reads them.
fn with_figures(visits: &[VisitRead<'_>]) -> Vec<Visit> {
    let of = |&(p, at_s, m): &VisitRead<'_>| {
        let figures = session::sourced(p, m?);
        Some(Visit { figures, at_s })
    };
    visits.iter().filter_map(of).collect()
}

/// The rows to keep of a whole-sphere test's visits, one a position visited
/// in its list's order, and its own figures: core's, as live.
pub(crate) fn sphere_rows(
    size: SphereSize,
    visits: &[VisitRead<'_>],
) -> (Vec<KeptRow>, WholeSphere) {
    let (figures, whole) = size.read(&with_figures(visits));
    let of = |p: session::Position| visits.iter().filter(move |v| v.0 == p);
    let rows = (size.stops().iter().filter_map(Stop::key))
        .filter(|&p| of(p).next().is_some())
        .map(|p| {
            let mut row = KeptRow {
                position: p.file_code().to_string(),
                ..Default::default()
            };
            let clocks = || {
                of(p)
                    .filter_map(|v| v.2)
                    .filter(|m| m.rate_s_per_day.is_some())
            };
            row.correction = clocks().find_map(|m| m.clock_known);
            row.clock_corrected = clocks()
                .map(|m| m.clock_applied.is_some())
                .reduce(|a, b| a && b);
            if let Some(&(_, rate, amplitude, beat_error, source, ses)) =
                figures.iter().find(|f| f.0 == p)
            {
                (row.rate_s_per_day, row.amplitude_deg) = (rate, amplitude);
                (row.beat_error_ms, row.beat_error_source) = (beat_error, source);
                row.ses = ses;
            }
            row
        })
        .collect();
    (rows, whole)
}

impl FullWind {
    /// The entries of its take's session file, by their `positions` in
    /// order, that each row was read from: one each, in order, but every
    /// visit to its position in a whole-sphere test. None where the file
    /// lists other positions than the test measured.
    pub(crate) fn entries_of(
        &self,
        positions: &[Option<session::Position>],
    ) -> Option<Vec<Vec<usize>>> {
        let rows: Vec<_> = (self.positions.iter())
            .map(|k| session::Position::parse(&k.position))
            .collect();
        if self.sphere.is_none() {
            return (rows == positions).then(|| (0..rows.len()).map(|i| vec![i]).collect());
        }
        let of = |p: &Option<session::Position>| -> Vec<usize> {
            (positions.iter().enumerate())
                .filter(|(_, q)| *q == p)
                .map(|(i, _)| i)
                .collect()
        };
        let entries: Vec<Vec<usize>> = rows.iter().map(of).collect();
        let all = entries.iter().map(Vec::len).sum::<usize>() == positions.len();
        (all && entries.iter().all(|e| !e.is_empty())).then_some(entries)
    }

    /// A kept whole-sphere test's table, from its kept figures.
    pub(crate) fn sphere_table(&self) -> Option<SphereTable> {
        Some(self.sphere?.table(&kept_figures(self), Rows::Fastest))
    }

    /// The notes under a kept whole-sphere test's table: what its stand
    /// flagged, then from its take's own table, once read, that a co-axial's
    /// amplitudes are estimates and why a position has no rate.
    pub(crate) fn sphere_notes(&self, take: Option<&FreeTable>, names: Names) -> Vec<String> {
        let flagged: Vec<StandNote> = (self.positions.iter())
            .flat_map(|k| k.stand_notes.clone())
            .collect();
        let mut notes = note::words(&flagged, |p| p.label_in(names));
        if let Some(t) = take {
            notes.extend(t.estimate_note.map(String::from));
            let empty = kept_figures(self).into_iter().filter(|k| k.1.is_none());
            notes.extend(
                empty.map(|k| text_report::left_out_line(&k.0.label_in(names), &t.why_unread(k.0))),
            );
        }
        notes
    }
}
