//! What a free take's tables (This Take, and Dynamic Poise with no test
//! on the Bench) show in a row's Duration cell before core's table gives
//! the position time: the Settle counting down in the position the watch
//! settles in, Ended in Settle, or Not marked (#2966). The words are
//! core's ([`measure::Wait::Settling`]); the count is the app's one
//! `settle_count`, the cards' own.

use super::*;
use timegrapher_core::measure;

/// A free take's marks beyond core's table: the position the watch
/// settles in while listening, with the seconds left as the cards count
/// them (none stopped, opened or in a guided test); every stretch that
/// ended within its Settle (start, end and position, as
/// `Session::ended_in_settle` gives them); whether the settle isn't
/// counted yet (`uncounted`), the stand turning or held; the Settle,
/// seconds; and the
/// notes a motorised stand kept with the take on readings it flagged
/// (#3053), for under its table; and whether the take is a Positions
/// Test's, opened again, whose table shows as the test's did (#2348).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FreeMarks {
    pub settling: Option<(session::Position, f64)>,
    pub uncounted: bool,
    pub ended: Vec<(f64, f64, session::Position)>,
    pub settle_s: f64,
    pub stand_notes: Vec<StandNote>,
    pub opened_test: bool,
}

impl FreeMarks {
    /// The seconds left in the row named `label` in a `kind` table, while
    /// its position settles.
    pub(crate) fn left_in(&self, kind: Kind, label: &str) -> Option<f64> {
        self.settling
            .filter(|(p, _)| kind.row_label(*p) == label)
            .map(|(_, left)| left)
    }

    /// The hover of a settling row's Duration cell, `left_s` seconds left.
    pub(crate) fn settling_hover(&self, left_s: f64) -> String {
        match self.uncounted {
            true => measure::SETTLE_NOT_COUNTED.into(),
            false => settling_cell(left_s).1,
        }
    }

    /// Where the first stretch of the row named `label` in a `kind` table
    /// was marked and ended, seconds into the take, where it ended within
    /// its Settle.
    pub(crate) fn ended_in(&self, kind: Kind, label: &str) -> Option<(f64, f64)> {
        self.ended
            .iter()
            .find(|e| kind.row_label(e.2) == label)
            .map(|e| (e.0, e.1))
    }

    /// Whether any upright stop, Dynamic Poise's, is settling or ended in
    /// its Settle: its table shows from the first mark.
    pub(crate) fn upright_marked(&self) -> bool {
        let upright = |p: &session::Position| p.top_deg().is_some();
        self.settling.is_some_and(|(p, _)| upright(&p)) || self.ended.iter().any(|e| upright(&e.2))
    }

    /// The widest countdown the Settle gives, so a Duration column is as
    /// wide before the countdown comes as while it runs; none with no
    /// Settle known.
    pub(crate) fn widest(&self) -> Option<String> {
        (self.settle_s > 0.0).then(|| settling_cell(self.settle_s).0)
    }
}

/// A settling row's Duration cell and its hover: core's countdown with
/// `left_s` seconds left, as the cards say it.
pub(crate) fn settling_cell(left_s: f64) -> (String, String) {
    let w = measure::Wait::Settling { left_s };
    (w.title(), w.text())
}

/// The Duration cell of a position with no time marked.
pub(crate) const NOT_MARKED: &str = "Not marked";

/// What a Dynamic Poise row with no reading shows with no test on the
/// Bench, first that holds: settling now, marked under 10 s, ended within
/// its Settle, or not marked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Unread {
    Settling(f64),
    Short(f64),
    /// Where it was marked and ended, and the Settle, seconds.
    EndedInSettle(f64, f64, f64),
    NotMarked,
}

impl Unread {
    /// The stop named `label` (as `Kind::Poise` names it) in a free take
    /// with marks `m`, `short` its time where marked under 10 s.
    pub(crate) fn of(m: &FreeMarks, label: &str, short: Option<f64>) -> Unread {
        match (m.left_in(Kind::Poise, label), short) {
            (Some(left), _) => Unread::Settling(left),
            (None, Some(d)) => Unread::Short(d),
            (None, None) => match m.ended_in(Kind::Poise, label) {
                Some((a, b)) => Unread::EndedInSettle(a, b, m.settle_s),
                None => Unread::NotMarked,
            },
        }
    }

    /// Its Duration cell's words.
    pub(crate) fn duration(self) -> String {
        match self {
            Unread::Settling(left) => settling_cell(left).0,
            Unread::Short(d) => table_duration(d),
            Unread::EndedInSettle(..) => timegrapher_core::take::ended_in_settle_cell(),
            Unread::NotMarked => NOT_MARKED.into(),
        }
    }
}

/// A read row's Duration cell, `w` wide: its time `d`, or while its stop
/// settles again, `left` seconds counted down and its hover (#2966).
pub(super) fn duration_cell(ui: &mut egui::Ui, w: f32, (d, left): (String, Option<(f64, String)>)) {
    let pal = theme::pal(ui);
    match left {
        Some((left, hover)) => {
            let words = settling_cell(left).0;
            right_in(ui, w, words, false, pal.text_secondary).on_hover_text(hover);
        }
        None => {
            right_in(ui, w, d, false, pal.text);
        }
    }
}

/// A free take's Dynamic Poise row with no reading (#2966): its name
/// greyed only where not marked, its Duration cell saying what it has
/// (`u`, of the marks `m`), and "Under 10 s" in Rate where marked under 10 s, as This Take's
/// row says each.
pub(super) fn free_pending_row(
    ui: &mut egui::Ui,
    (label, c): (String, &Cols),
    (u, m): (Unread, &FreeMarks),
) {
    let pal = theme::pal(ui);
    let name_ink = if u == Unread::NotMarked {
        pal.text_tertiary
    } else {
        pal.text
    };
    let name = ui.label(RichText::new(label).color(name_ink));
    if let Unread::EndedInSettle(a, b, settle_s) = u {
        name.on_hover_text(timegrapher_core::take::ended_in_settle_hover(
            a, b, settle_s,
        ));
    }
    let d_ink = match u {
        Unread::Short(_) => pal.text,
        Unread::NotMarked => pal.text_tertiary,
        Unread::Settling(_) | Unread::EndedInSettle(..) => pal.text_secondary,
    };
    let w = c.dur.unwrap_or(c.rate);
    let cell = right_in(ui, w, u.duration(), false, d_ink);
    if let Unread::Settling(left) = u {
        cell.on_hover_text(m.settling_hover(left));
    }
    // Rate, From Average, Amplitude and Beat Error: "Under 10 s" in Rate
    // where marked under 10 s, the rest empty.
    let figures = [c.rate, c.from, c.amp, c.be];
    let empty = match u {
        Unread::Short(_) => {
            under_10_s_cell(ui, (c.rate, c.tight));
            &figures[1..]
        }
        _ => &figures[..],
    };
    for _ in empty {
        ui.label("");
    }
}

/// A Dynamic Poise table of a take's `readings` with no test on the
/// Bench: its upright stops read again (#1619).
pub(crate) fn poise_table(
    ui: &mut egui::Ui,
    readings: &[Reading],
    (short, marks): (&[(String, f64)], Option<&FreeMarks>),
) {
    let t = match marks {
        Some(m) => free_poise_table(readings, (short, m)),
        None => {
            let mut t = table(readings, Kind::Poise);
            t.short = short.to_vec();
            t
        }
    };
    table_grid(ui, ("poise", Kind::Poise), &t, None, None);
}

/// The Dynamic Poise table of a take with no test on the Bench: its
/// upright stops' `readings`, those marked under 10 s (`short`) and the
/// take's `marks` (#2966).
pub(super) fn free_poise_table(
    readings: &[Reading],
    (short, marks): (&[(String, f64)], &FreeMarks),
) -> Table {
    let mut t = table(readings, Kind::Poise);
    t.short = short.to_vec();
    t.free = Some(marks.clone());
    t
}

/// The readings of an opened Positions Test's take, from its table `t`, in
/// the order the test's list has them: Ten's, which has the six in their
/// own.
pub fn opened_readings(t: &FreeTable) -> Vec<Reading> {
    let read = |p: &Position| {
        let mut all = t.six.0.iter().chain(&t.upright.0);
        all.find(|r| r.position == p.core()).cloned()
    };
    List::Ten.order().iter().filter_map(read).collect()
}

/// The list an opened Positions Test's take ran, from the stops marked in
/// it, those that ended in their Settle too.
pub(super) fn opened_order(t: &FreeTable, marks: &FreeMarks) -> &'static [Position] {
    let extra = t.extra.iter().filter_map(|e| Position::from_name(e.1));
    let ended = marks.ended.iter().filter_map(|e| Position::of_core(e.2));
    List::holding(extra.chain(ended)).order()
}

/// A Positions Test table's row for a stop that ended within its Settle,
/// `at` its hover's times and Settle: This Take's words for it, in its
/// Rate cell, as this table has no Duration.
pub(super) fn ended_row(
    ui: &mut egui::Ui,
    (label, c): (String, &Cols),
    (marked_s, ended_s, settle_s): (f64, f64, f64),
) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(label).color(pal.text))
        .on_hover_text(timegrapher_core::take::ended_in_settle_hover(
            marked_s, ended_s, settle_s,
        ));
    let words = timegrapher_core::take::ended_in_settle_cell();
    status_cell(ui, (c.rate, c.tight), words, pal.text_secondary);
    // From Average, Amplitude and Beat Error.
    super::free_grid::empty_figures(ui);
}

/// An opened Positions Test's table, built as the test's own was, from its
/// take read again: step order, From Average, beat errors from the drop
/// greyed, each reading's conditions under it, and why a stop has no
/// reading (#2348, #2835, #2844).
pub(crate) fn opened_test_table(t: &FreeTable, marks: &FreeMarks) -> Table {
    let mut shown = table_in(&opened_readings(t), Kind::Positions, opened_order(t, marks));
    (shown.notes).extend(Kind::Positions.stand_words(&marks.stand_notes));
    let cells = t.rows.iter().map(|r| (&r.0, r.1, &r.2));
    let extra = t.extra.iter().map(|e| (&e.0, e.2, &e.3));
    shown.short = (cells.chain(extra))
        .filter(|r| *r.2 == FreeCell::Short)
        .map(|r| (r.0.clone(), r.1))
        .collect();
    shown.free = Some(marks.clone());
    shown
}

/// An opened Positions Test's heading and [`opened_test_table`].
pub(super) fn opened_test(ui: &mut egui::Ui, t: &FreeTable, marks: &FreeMarks) {
    heading(
        ui,
        &test_title(None),
        "Each position's figures, read again from the take the test saved",
    );
    let shown = opened_test_table(t, marks);
    table_grid(ui, ("positions", Kind::Positions), &shown, None, None);
}

#[cfg(test)]
#[path = "free_marks_tests.rs"]
mod tests;
