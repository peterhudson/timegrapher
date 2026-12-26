//! The This Take table of a free take: the six positions with their
//! Average and Largest Difference, then any 45° stops read (#1941); the
//! lines under it are [`super::fact_lines`] (#2917).

use super::*;

/// The free take's table: Position, Duration, Rate, Amplitude and Beat
/// Error, each reading in its own colour, then the mean and the largest
/// difference once two positions have readings, then the 45° stops.
#[cfg(test)]
pub(super) fn free_grid(ui: &mut egui::Ui, t: &FreeTable) {
    free_grid_marked(ui, t, &FreeMarks::default());
}

/// [`free_grid`] with the take's marks `m`: the position settling now
/// counts down in its Duration cell, and a 45° stop settling is listed
/// from its mark (#2966).
pub(super) fn free_grid_marked(ui: &mut egui::Ui, t: &FreeTable, m: &FreeMarks) {
    let pal = theme::pal(ui);
    let (mut tops, mut extra_tops) = (Vec::new(), Vec::new());
    let extra = extra_rows(t, m);
    let ws = free_cols(ui, t, &extra, m);
    let grid = egui::Grid::new("free-positions")
        .num_columns(5)
        .spacing(Vec2::new(GAP, 5.0))
        .min_col_width(LABEL_W.min(FIGURE_W))
        .with_row_color(crate::position_lanes::row_colours(
            ui,
            washed_row(ui, t, &extra),
        ))
        .show(ui, |ui| {
            position_head(ui);
            for (w, (h, unit, hint)) in ws.into_iter().zip([
                (
                    "Duration",
                    "",
                    "Time marked in the position, less its settling and masked time",
                ),
                ("Rate", "s/d", "Seconds a day gained (+) or lost (−)"),
                (
                    "Amplitude",
                    "°",
                    "The balance's swing, from the lift angle set",
                ),
                ("Beat Error", "ms", BEAT_ERROR_HEAD_HINT),
            ]) {
                column_head_swatch(ui, w, h, unit, hint, be_swatch(ui, h));
            }
            ui.end_row();
            for (label, duration, cell, pm) in &t.rows {
                tops.push(ui.cursor().top());
                let left = settle_in(m, label);
                free_row(ui, (label, *duration, cell, *pm), (&ws, None, left));
            }
            tops.push(ui.cursor().top());
            if t.read >= 2 {
                free_means(ui, t, &ws);
            }
            // The 45° stops after the six's Average and Largest
            // Difference, set apart by a rule: in neither (Hugh on #1964).
            for (label, _, duration, cell, pm) in &extra {
                extra_tops.push(ui.cursor().top());
                let left = settle_in(m, label);
                free_row(
                    ui,
                    (label, *duration, cell, *pm),
                    (&ws, Some(FORTY_FIVE_HINT), left),
                );
            }
            extra_tops.push(ui.cursor().top());
        });
    let x = grid.response.rect.x_range();
    let six: Vec<_> = card_order().into_iter().map(|p| p.common()).collect();
    crate::position_lanes::table_rows(ui, (x, 5.0), &six, &tops);
    if !extra.is_empty() {
        let codes: Vec<_> = extra.iter().map(|e| e.1).collect();
        crate::position_lanes::table_rows(ui, (x, 5.0), &codes, &extra_tops);
        ui.painter().hline(
            x,
            extra_tops[0] - 2.5,
            egui::Stroke::new(1.0_f32, pal.text_tertiary),
        );
    }
    crate::position_lanes::note_table_w(ui, grid.response.rect.width());
}

/// The grid row of the position being worked on now (Hugh 129 on #2967):
/// after the header, one of the six in the card's order, or a 45° stop
/// after the six's Average and Largest Difference where those show,
/// among the `extra` rows the grid lists, a stop settling from its mark
/// too (#2966).
fn washed_row(ui: &egui::Ui, t: &FreeTable, extra: &[ExtraRow]) -> Option<usize> {
    let now = crate::position_lanes::now(ui.ctx())?;
    let six = card_order().into_iter().take(t.rows.len());
    if let Some(i) = six.into_iter().position(|p| p == now) {
        return Some(1 + i);
    }
    let means = means_cells(t).len();
    let j = extra.iter().position(|e| e.1 == now.common())?;
    Some(1 + t.rows.len() + means + j)
}

/// The free take's table from core's, in the Current Position card's
/// order, with its `six` positions and the take's `upright` stops as
/// readings.
pub fn free_table(
    t: &session::PositionsTable,
    six: TakeReadings,
    (upright, upright_rows): (TakeReadings, &[session::PositionRow]),
) -> FreeTable {
    let rows: Vec<(String, f64, FreeCell, FigureSes)> = card_rows(t)
        .into_iter()
        .map(|r| {
            (
                position_label(r.position),
                r.duration_s,
                cell_of(&r),
                pms_of(&r),
            )
        })
        .collect();
    let read = rows
        .iter()
        .filter(|r| matches!(r.2, FreeCell::Read(..)))
        .count();
    let six_of = card_order();
    let marked = |r: &&session::PositionRow| cell_of(r) != FreeCell::NotMarked;
    // The 45° stops in hour order, as their lanes (Hugh on #1964).
    let extra = session::Position::HALF_HOURS
        .iter()
        .filter_map(|p| upright_rows.iter().find(|r| r.position == *p))
        .filter(|r| !six_of.contains(&r.position))
        .filter(marked)
        .map(|r| {
            let (l, d) = (position_label(r.position), r.duration_s);
            (l, r.position.common(), d, cell_of(r), pms_of(r))
        })
        .collect();
    // Over the rows shown, the 45° stops' among them.
    let shown = (t.rows.iter()).chain(upright_rows.iter().filter(marked));
    let caveats = shown.filter_map(|r| r.measurement.as_ref());
    let estimate_note =
        timegrapher_core::measure::coaxial_estimate_note(caveats.flat_map(|m| &m.caveats));
    let short = upright_rows
        .iter()
        .filter(marked)
        .filter(|r| r.measurement.is_none())
        .map(|r| (Kind::Poise.row_label(r.position), r.duration_s))
        .collect();
    FreeTable {
        rows,
        extra,
        mean: [
            t.indices.x,
            t.indices.amplitude_mean,
            t.indices.beat_error_mean,
        ],
        largest: [
            t.indices.d_rate,
            t.indices.d_amplitude,
            t.indices.d_beat_error,
        ],
        read,
        six,
        upright,
        short,
        beat_error_max: t.indices.beat_error_max_sentence(Default::default()),
        dvh: [t.indices.dvh_rate, t.indices.dvh_amplitude],
        beat_error_note: t.indices.beat_error_note(position_label),
        estimate_note,
    }
}

/// A 45° stop's row: its label, code, duration, cell and ±s.
type ExtraRow = (String, &'static str, f64, FreeCell, FigureSes);

/// The 45° stops This Take lists: those core's table read or marked, and
/// the one the watch settles in now (marks `m`), listed from its mark with
/// its countdown, in hour order (#2966).
pub(super) fn extra_rows(t: &FreeTable, m: &FreeMarks) -> Vec<ExtraRow> {
    let mut extra = t.extra.clone();
    let Some((p, _)) = m.settling else {
        return extra;
    };
    let hours = session::Position::HALF_HOURS;
    let label = position_label(p);
    let listed = card_order().contains(&p) || extra.iter().any(|e| e.0 == label);
    let Some(hour) = hours.iter().position(|h| *h == p).filter(|_| !listed) else {
        return extra;
    };
    let at = extra
        .iter()
        .filter(|e| hours.iter().position(|h| h.common() == e.1) < Some(hour))
        .count();
    extra.insert(
        at,
        (label, p.common(), 0.0, FreeCell::NotMarked, FigureSes::NONE),
    );
    extra
}

/// `t` with each position not marked that has a stretch in `ended` (start,
/// end and the position's label: Session::ended_in_settle) as one that
/// ended within its `settle_s` Settle, the first such stretch's times
/// given (Hugh 102 on #2159).
pub fn mark_ended_in_settle(t: &mut FreeTable, ended: &[(f64, f64, String)], settle_s: f64) {
    for (label, _, cell, _) in &mut t.rows {
        if *cell != FreeCell::NotMarked {
            continue;
        }
        if let Some(&(a, b, _)) = ended.iter().find(|e| e.2 == *label) {
            *cell = FreeCell::EndedInSettle(a, b, settle_s);
        }
    }
}

/// A marked position's cell: read, heard with nothing read, or too short.
fn cell_of(r: &session::PositionRow) -> FreeCell {
    match &r.measurement {
        Some(m) => match (m.rate_s_per_day, m.amplitude_deg, m.beat_error()) {
            (None, None, None) => FreeCell::Unread,
            (rate, amp, be) => FreeCell::Read(rate, amp, be),
        },
        None if r.duration_s > 0.0 => FreeCell::Short,
        None => FreeCell::NotMarked,
    }
}

/// A read position's ±s: its reading's (core [`FigureSes::of`], #2085).
fn pms_of(r: &session::PositionRow) -> FigureSes {
    r.measurement
        .as_ref()
        .map_or(FigureSes::NONE, FigureSes::of)
}

/// The swatch beside the Beat Error heading: its figures are in the text
/// colour in light mode, and the swatch says whose they are.
fn be_swatch(ui: &egui::Ui, head: &str) -> Option<egui::Color32> {
    let pal = theme::pal(ui);
    let be = pal.trace_beat_error;
    (head == "Beat Error" && pal.ink(be) != be).then_some(be)
}

/// Each figure column's width, Duration to Beat Error: as wide as its
/// heading and its widest cell (Hugh 119 on #2085).
fn free_cols(ui: &egui::Ui, t: &FreeTable, extra: &[ExtraRow], m: &FreeMarks) -> [f32; 4] {
    let rows: Vec<[String; 4]> = t
        .rows
        .iter()
        .map(|r| free_cells(r.1, &r.2, r.3, None))
        .chain(extra.iter().map(|e| free_cells(e.2, &e.3, e.4, None)))
        .collect();
    // The widest countdown the Settle gives, so the column is as wide
    // before the countdown comes as while it runs (#2966).
    let mut means = means_cells(t);
    means.extend(
        m.widest()
            .map(|w| [w, String::new(), String::new(), String::new()]),
    );
    let mut c = 0;
    ["Duration", "Rate", "Amplitude", "Beat Error"].map(|h| {
        let i = c;
        c += 1;
        let extra = if be_swatch(ui, h).is_some() {
            SWATCH_W
        } else {
            0.0
        };
        let cells = rows.iter().map(|r| r[i].clone());
        let more = means.iter().map(|r| r[i].clone());
        table_cols::column_w(ui, (FIGURE_W, h, extra), cells.chain(more))
    })
}

/// A stop's cells as its row writes them: Duration (or what the stop has
/// in its place), then Rate, Amplitude and Beat Error with their ±s, empty
/// where there are none. While its position settles, `left` seconds
/// left, the Duration cell counts them down and its figures stay
/// (#2966).
fn free_cells(duration: f64, cell: &FreeCell, pm: FigureSes, left: Option<f64>) -> [String; 4] {
    let mut cells = cells_of(duration, cell, pm);
    if let Some(left) = left {
        cells[0] = settling_cell(left).0;
    }
    cells
}

/// [`free_cells`] with no countdown.
fn cells_of(duration: f64, cell: &FreeCell, pm: FigureSes) -> [String; 4] {
    let none = String::new;
    match cell {
        FreeCell::EndedInSettle(..) => [
            timegrapher_core::take::ended_in_settle_cell(),
            none(),
            none(),
            none(),
        ],
        FreeCell::NotMarked => [NOT_MARKED.into(), none(), none(), none()],
        FreeCell::Short => [table_duration(duration), UNDER_10_S.into(), none(), none()],
        FreeCell::Unread => [
            table_duration(duration),
            "No reading".into(),
            none(),
            none(),
        ],
        FreeCell::Read(rate, amp, be) => [
            table_duration(duration),
            with_pm(*rate, pm.rate, RATE, true),
            with_pm(*amp, pm.amplitude, AMPLITUDE, false),
            with_pm(*be, pm.beat_error, BEAT_ERROR, false),
        ],
    }
}

/// The Average and Largest Difference rows' cells, Duration to Beat Error,
/// once two positions have readings.
fn means_cells(t: &FreeTable) -> Vec<[String; 4]> {
    // Each mean where two positions give it, as every Average row (#3598).
    let over = [0, 1].map(|i| {
        let gives = |r: &&(String, f64, FreeCell, FigureSes)| match r.2 {
            FreeCell::Read(rate, amp, _) => [rate, amp][i].is_some(),
            _ => false,
        };
        t.rows.iter().filter(gives).count()
    });
    let Some(mean) = timegrapher_core::stop::table::average_row(t.mean, over) else {
        return Vec::new();
    };
    vec![
        [
            format!("{} of 6", t.read),
            signed(mean[0], RATE),
            plain(mean[1], AMPLITUDE),
            plain(mean[2], BEAT_ERROR),
        ],
        [
            String::new(),
            plain(t.largest[0], RATE),
            plain(t.largest[1], AMPLITUDE),
            plain(t.largest[2], BEAT_ERROR),
        ],
    ]
}

/// The seconds left in the row named `label` while its position settles,
/// and its countdown's hover.
fn settle_in(m: &FreeMarks, label: &str) -> Option<(f64, String)> {
    let left = m.left_in(Kind::Positions, label)?;
    Some((left, m.settling_hover(left)))
}

/// One stop's row: its name (with `hint` on hover), Duration, Rate,
/// Amplitude and Beat Error, each with its ± (`pm`), as far as read, in
/// columns `ws` wide.
fn free_row(
    ui: &mut egui::Ui,
    (label, duration, cell, pm): (&str, f64, &FreeCell, FigureSes),
    (ws, hint, left): (&[f32; 4], Option<&str>, Option<(f64, String)>),
) {
    let pal = theme::pal(ui);
    // A position settling is marked, though it has no time yet (#2966).
    let marked = *cell != FreeCell::NotMarked || left.is_some();
    let color = if marked { pal.text } else { pal.text_tertiary };
    // Shown in the names chosen (#1994); the row keeps its label to match.
    let names = crate::app::position::names(ui.ctx());
    let shown = Kind::Positions.shown_row(label, names);
    let name = ui.label(RichText::new(shown).color(color));
    // Its other names after its hover, as a guided table's row gives them.
    let also = Kind::Positions.shown_also(label, names);
    let hover = hint
        .map(str::to_string)
        .or_else(|| row_hover(cell).map(|h| h.to_string()));
    match (hover, also.is_empty()) {
        (Some(h), true) => {
            name.on_hover_text(h);
        }
        (Some(h), false) => {
            name.on_hover_text(format!("{h}\n\n{also}"));
        }
        (None, false) => {
            name.on_hover_text(also);
        }
        (None, true) => {}
    }
    let left_s = left.as_ref().map(|l| l.0);
    let [d, rate, amp, be] = free_cells(duration, cell, pm, left_s);
    let d_ink = match (left_s, cell) {
        (Some(_), _) | (None, FreeCell::EndedInSettle(..)) => pal.text_secondary,
        (None, FreeCell::NotMarked) => pal.text_tertiary,
        _ => pal.text,
    };
    let d = right_in(ui, ws[0], d, false, d_ink);
    if let Some((_, hover)) = left {
        d.on_hover_text(hover);
    }
    match cell {
        FreeCell::EndedInSettle(..) | FreeCell::NotMarked => empty_figures(ui),
        FreeCell::Short => {
            under_10_s_cell(ui, (ws[1], false));
            for _ in 0..2 {
                ui.label("");
            }
        }
        FreeCell::Unread => {
            right_in(ui, ws[1], rate, false, pal.text_secondary);
            for _ in 0..2 {
                ui.label("");
            }
        }
        FreeCell::Read(..) => {
            right_in(ui, ws[1], rate, false, pal.trace_rate);
            right_in(ui, ws[2], amp, false, pal.trace_amplitude);
            right_in(ui, ws[3], be, false, pal.ink(pal.trace_beat_error));
        }
    }
    ui.end_row();
}

/// A row's three figure cells, empty.
pub(super) fn empty_figures(ui: &mut egui::Ui) {
    let figures = 3;
    for _ in 0..figures {
        ui.label("");
    }
}

/// The hover on a row's name, for a position whose stretch ended within
/// its Settle: core's words, with its times (Hugh 102 on #2159).
pub(crate) fn row_hover(cell: &FreeCell) -> Option<String> {
    match *cell {
        FreeCell::EndedInSettle(marked_s, ended_s, settle_s) => Some(
            timegrapher_core::take::ended_in_settle_hover(marked_s, ended_s, settle_s),
        ),
        _ => None,
    }
}

/// The hover on a 45° stop's row.
pub(crate) const FORTY_FIVE_HINT: &str =
    "Read in a Quick Listen. Not in Average or Largest Difference.";

/// A free take's table's Average and Largest Difference rows.
fn free_means(ui: &mut egui::Ui, t: &FreeTable, ws: &[f32; 4]) {
    let pal = theme::pal(ui);
    let inks = [
        pal.trace_rate,
        pal.trace_amplitude,
        pal.ink(pal.trace_beat_error),
    ];
    for (i, [d, figures @ ..]) in means_cells(t).into_iter().enumerate() {
        if i == 0 {
            ui.label(RichText::new("Average").strong().color(pal.text))
                .on_hover_text("Over the positions read");
            right_in(ui, ws[0], d, false, pal.text_secondary);
        } else {
            largest_label(ui);
            ui.label("");
        }
        for ((f, w), ink) in figures.into_iter().zip(&ws[1..]).zip(inks) {
            right_in(ui, *w, f, true, ink);
        }
        ui.end_row();
    }
}
