//! A results table's column widths, measured from what its cells say,
//! so every figure ends at its heading's right edge and no cell runs into
//! the next one (Hugh 119 on #2085: a figure with its ± is wider than the
//! tight Dynamic Poise table's fixed column). Never a smaller font and
//! never "…": a column takes the width its cells need.

use super::*;

/// How wide `text` is in a table cell's type. Cells are body text; a
/// strong cell differs only in colour.
pub(crate) fn cell_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    })
}

/// A figure column's width: `base`, widened to its heading (with `head_extra`
/// for a swatch beside it) and to its widest cell, rounded up to a whole
/// point.
pub(crate) fn column_w(
    ui: &egui::Ui,
    (base, head, head_extra): (f32, &str, f32),
    cells: impl IntoIterator<Item = String>,
) -> f32 {
    let head = head_w(ui, head) + head_extra;
    cells
        .into_iter()
        .map(|c| cell_w(ui, &c))
        .fold(base.max(head), f32::max)
        .ceil()
}

/// The widths of a Positions Test or Dynamic Poise table's columns and
/// the gap between them; `tight` for the Dynamic Poise table squeezed
/// beside its picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cols {
    pub label: f32,
    /// None where the table has no Duration column.
    pub dur: Option<f32>,
    pub rate: f32,
    pub from: f32,
    pub amp: f32,
    pub be: f32,
    pub gap: f32,
    pub tight: bool,
}

impl Cols {
    /// The narrowest column's width: the grid's least, so no column is
    /// drawn wider than its cells and headings need.
    pub(crate) fn narrowest(&self) -> f32 {
        [self.label, self.rate, self.from, self.amp, self.be]
            .into_iter()
            .chain(self.dur)
            .fold(f32::INFINITY, f32::min)
    }

    /// The table's whole width: its columns and the gaps between them.
    pub(crate) fn width(&self) -> f32 {
        let figures = [self.rate, self.from, self.amp, self.be];
        let n = figures.len() + usize::from(self.dur.is_some());
        self.label + self.dur.unwrap_or(0.0) + figures.iter().sum::<f32>() + self.gap * n as f32
    }
}

/// A read row's cells as the table writes them: Duration, Rate (with its
/// ±), From Average, Amplitude and Beat Error (with theirs).
pub(super) fn row_cells(t: &Table, i: usize) -> Option<[String; 5]> {
    let (_, rate, from_mean, amp, be) = t.rows.get(i)?;
    let pm = t.pms.get(i).copied().unwrap_or_default();
    let d = t.durations.get(i).copied().unwrap_or_default();
    Some([
        table_duration(d),
        with_pm(*rate, pm.rate, RATE, true),
        signed(*from_mean, RATE),
        with_pm(*amp, pm.amplitude, AMPLITUDE, false),
        with_pm(*be, pm.beat_error, BEAT_ERROR, false),
    ])
}

/// The Average row's Rate, Amplitude and Beat Error cells.
pub(super) fn mean_cells(t: &Table) -> [String; 3] {
    [
        signed(t.mean_rate, RATE),
        plain(t.mean_amplitude, AMPLITUDE),
        plain(t.mean_beat_error, BEAT_ERROR),
    ]
}

/// The Largest Difference row's Rate, Amplitude and Beat Error cells.
pub(super) fn largest_cells(t: &Table) -> [String; 3] {
    [
        plain(t.largest_difference, RATE),
        plain(t.largest_amplitude, AMPLITUDE),
        plain(t.beat_error_difference, BEAT_ERROR),
    ]
}

/// The row being measured's figures so far: Rate, Amplitude and Beat
/// Error, with no ± until the row finishes.
pub(super) fn live_cells(live: Option<&FreeCell>) -> Option<[String; 3]> {
    match live? {
        FreeCell::Read(rate, amp, be) => Some([
            signed(*rate, RATE),
            plain(*amp, AMPLITUDE),
            plain(*be, BEAT_ERROR),
        ]),
        _ => None,
    }
}

/// The columns of table `t` of `kind`, with the figures so far of the
/// row being measured (`live`), at full widths or `tight`.
pub(super) fn cols(
    ui: &egui::Ui,
    (t, kind): (&Table, Kind),
    live: Option<&FreeCell>,
    tight: bool,
) -> Cols {
    let poise = kind == Kind::Poise;
    let (fw, gap) = if poise && tight {
        (TIGHT_FIGURE_W, TIGHT_GAP)
    } else {
        (FIGURE_W, GAP)
    };
    let rows: Vec<[String; 5]> = (0..t.rows.len()).filter_map(|i| row_cells(t, i)).collect();
    let averaged = session::has_mean(t.rows.iter().map(|r| r.1));
    let mean = averaged.then(|| mean_cells(t));
    let largest = (averaged && !poise).then(|| largest_cells(t));
    let tail: Vec<[String; 3]> = mean
        .into_iter()
        .chain(largest)
        .chain(live_cells(live))
        .collect();
    let figure = |head: &str, row_i: usize, tail_i: usize| {
        let cells = rows.iter().map(|r| r[row_i].clone());
        let more = tail.iter().map(|r| r[tail_i].clone());
        column_w(ui, (fw, head, 0.0), cells.chain(more))
    };
    let dur = (poise && (!t.durations.is_empty() || t.free.is_some())).then(|| {
        let shorts = t.short.iter().map(|s| table_duration(s.1));
        column_w(
            ui,
            (fw, "Duration", 0.0),
            rows.iter()
                .map(|r| r[0].clone())
                .chain(shorts)
                .chain(free_duration_cells(t)),
        )
    });
    let names = crate::app::position::names(ui.ctx());
    let labels = t
        .rows
        .iter()
        .map(|r| kind.shown_row(&r.0, names))
        .chain(
            kind.order()
                .iter()
                .map(|p| kind.shown_label(p.core(), names)),
        )
        .chain([AVERAGE.to_string(), "Largest Difference".to_string()]);
    let label = labels
        .map(|l| cell_w(ui, &l))
        .fold(LABEL_W, f32::max)
        .ceil();
    let from = column_w(
        ui,
        (fw, "From Average", 0.0),
        rows.iter().map(|r| r[2].clone()),
    );
    Cols {
        label,
        dur,
        rate: figure("Rate", 1, 0),
        from,
        amp: figure("Amplitude", 3, 1),
        be: figure("Beat Error", 4, 2),
        gap,
        tight: poise && tight,
    }
}

/// A free take's Dynamic Poise table's other Duration words: each stop
/// with no reading's, and the widest countdown its Settle gives, so the
/// column never jumps as the countdown comes (#2966). None for a test's
/// table.
fn free_duration_cells(t: &Table) -> Vec<String> {
    let Some(m) = t.free.as_ref() else {
        return Vec::new();
    };
    let unread = Kind::Poise
        .order()
        .iter()
        .map(|p| Kind::Poise.row_label(p.core()))
        .filter(|label| !t.rows.iter().any(|r| r.0 == *label))
        .map(|label| {
            let short = t.short.iter().find(|s| s.0 == label).map(|s| s.1);
            Unread::of(m, &label, short).duration()
        });
    unread.chain(m.widest()).collect()
}

/// The Dynamic Poise table's widths for `readings`, at full widths then
/// tight, widest first: what the pane tries beside its picture before it
/// puts the table under it. Each is the pane's set width, or the table's
/// measured one where its cells need more (Hugh 119 on #2085).
pub(crate) fn poise_table_ws(
    ui: &egui::Ui,
    readings: &[Reading],
    live: Option<&FreeCell>,
    free: Option<(&[(String, f64)], &FreeMarks)>,
) -> Vec<f32> {
    let t = match free {
        Some(f) => free_poise_table(readings, f),
        None => table(readings, Kind::Poise),
    };
    [(false, POISE_TABLE_W), (true, TIGHT_TABLE_W)]
        .map(|(tight, set)| cols(ui, (&t, Kind::Poise), live, tight).width().max(set))
        .to_vec()
}

#[cfg(test)]
#[path = "table_cols_tests.rs"]
mod tests;
