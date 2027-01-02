//! The whole-sphere Positions Test in its pane (#3064): a banner of one line
//! over a progress bar, and a table of every position. Its rows are too
//! many for the step panel's chips, and the pictures go beside the table.

use super::table_cols::{cell_w, column_w};
use super::*;
use crate::app::position::Names;
use timegrapher_core::sphere::{left_words, SphereRow, SphereTable};

/// What a banner over a whole-sphere test says: where the watch is, what
/// is being done, which visit it is, and how far the whole has come.
pub(crate) struct BannerWords {
    pub title: String,
    pub doing: String,
    pub place: String,
    pub far: f32,
}

/// A banner of one line over a bar of how far the test has come; the words
/// fold where the pane is narrow. `buttons`, the rightmost first, are at
/// its right edge, so they keep their place as the words change.
pub(crate) fn plain_banner(
    ui: &mut egui::Ui,
    words: &BannerWords,
    buttons: impl FnOnce(&mut egui::Ui),
) {
    let pal = theme::pal(ui);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
        buttons(ui);
        let wrapped = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
        // As high as a button, or the words sit halfway down the pane.
        let room = egui::Vec2::new(ui.available_width(), ui.min_rect().height());
        ui.allocate_ui_with_layout(room, wrapped, |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(
                RichText::new(&words.title)
                    .font(theme::semibold(15.0))
                    .color(pal.text),
            );
            ui.label(RichText::new(&words.doing).color(pal.text_secondary));
            if !words.place.is_empty() {
                ui.label(RichText::new(&words.place).color(pal.text_secondary));
            }
        });
    });
    ui.add_space(2.0);
    ui.add(
        egui::ProgressBar::new(words.far.clamp(0.0, 1.0))
            .desired_height(4.0)
            .fill(pal.accent),
    );
}

/// A whole-sphere test's banner while it runs, and what its buttons ask.
pub(super) fn sphere_banner(ui: &mut egui::Ui, test: &Test, phase: Phase) -> Option<Action> {
    let mut action = None;
    plain_banner(ui, &banner_words(test, phase)?, |ui| {
        let under_way = matches!(phase, Phase::Settling(_) | Phase::Measuring(_));
        let name = test.step_name(test.step);
        if phase == Phase::Paused {
            let hint = format!("Settle and measure {name} again from now");
            if (ui.add(theme::primary(ui, "Resume")).on_hover_text(hint)).clicked() {
                action = Some(Action::Resume);
            }
        } else if under_way {
            let hint = format!("Settle and measure {name} again from now, as after a knock");
            if (ui.add(theme::secondary(ui, "Restart")).on_hover_text(hint)).clicked() {
                action = Some(Action::Redo);
            }
            let hint = format!(
                "Hold the test here. Resume settles and measures {name} again from the start."
            );
            if (ui.add(theme::secondary(ui, "Pause")).on_hover_text(hint)).clicked() {
                action = Some(Action::Pause);
            }
        }
    });
    action
}

/// The banner's words; none for another test.
pub(super) fn banner_words(test: &Test, phase: Phase) -> Option<BannerWords> {
    let size = test.sphere_size()?;
    let visits = test.order().len();
    // Turning on from a position measured, the next one's.
    let on = matches!(phase, Phase::Turn | Phase::Moving) && test.stretches().len() > test.step;
    let step = (test.step + usize::from(on)).min(visits - 1);
    let (settle, measure) = (test.settle_s, test.measure_s);
    let (doing, left_s) = match phase {
        Phase::Settling(left) => (
            format!(
                "Settling, {:.0} s",
                timegrapher_core::measure::settle_seconds(left)
            ),
            left + measure,
        ),
        Phase::Measuring(done) => (format!("Measuring, {done:.0} s"), measure - done),
        Phase::Paused => ("Paused".into(), settle + measure),
        Phase::Held => ("Held by E-STOP".into(), settle + measure),
        Phase::Moving if test.stand_checking => (
            "The stand turns once you say it matches its drawing".into(),
            settle + measure,
        ),
        Phase::Turn | Phase::Moving => ("The stand is turning".into(), settle + measure),
        Phase::Finished => return None,
    };
    let left = left_words(left_s, visits - 1 - step, settle, measure);
    Some(BannerWords {
        title: test.step_name(step),
        doing,
        place: format!("{}. {left}", size.place_words(step, visits)),
        far: step as f32 / visits as f32,
    })
}

/// A whole-sphere test on show: its heading, its table and the lines under
/// it. `under_way` is the position being worked on, with its figures so
/// far.
pub(super) fn sphere_test(
    ui: &mut egui::Ui,
    t: &SphereTable,
    notes: &[String],
    under_way: Option<(session::Position, Option<&FreeCell>)>,
) {
    heading(
        ui,
        &test_title(None),
        "Each position's figures over its visits, with the watch's drift over the test taken off",
    );
    sphere_grid(ui, t, under_way);
    let pal = theme::pal(ui);
    ui.label(RichText::new(true_minus(&t.drift)).color(pal.text));
    for n in notes {
        ui.label(RichText::new(n).color(pal.text));
    }
}

/// A row's cells: Rate, From Average, Amplitude and Beat Error.
fn cells(r: &SphereRow) -> [String; 4] {
    let (_, rate, amplitude, beat_error, _, ses) =
        (r.figures).unwrap_or((r.position, None, None, None, None, FigureSes::NONE));
    [
        with_pm(rate, ses.rate, RATE, true),
        signed(r.from_average, RATE),
        with_pm(amplitude, ses.amplitude, AMPLITUDE, false),
        with_pm(beat_error, ses.beat_error, BEAT_ERROR, false),
    ]
}

/// The rows of the three figures over the positions: each one's name, what
/// is said under it, and its cells, blank where a figure is never given.
fn summary_rows(t: &SphereTable) -> [(&'static str, Option<&String>, [String; 4]); 3] {
    let [(sphere, [rate, _, amplitude]), (six, [six_rate, six_from, _]), (largest, [most, ..])] =
        t.summary();
    let none = String::new;
    let over_sphere = [
        signed(rate, RATE),
        none(),
        plain(amplitude, AMPLITUDE),
        none(),
    ];
    let usual = [
        signed(six_rate, RATE),
        signed(six_from, RATE),
        none(),
        none(),
    ];
    let difference = [plain(most, RATE), none(), none(), none()];
    [
        (sphere, t.sphere_note.as_ref(), over_sphere),
        (six, None, usual),
        (largest, None, difference),
    ]
}

/// The table's columns, each as wide as its cells.
fn sphere_cols(ui: &egui::Ui, t: &SphereTable, names: Names) -> Cols {
    let rows: Vec<[String; 4]> = (summary_rows(t).into_iter().map(|s| s.2))
        .chain(t.rows.iter().map(cells))
        .collect();
    let figure = |head: &str, i: usize| {
        column_w(ui, (FIGURE_W, head, 0.0), rows.iter().map(|r| r[i].clone()))
    };
    let label = (t.rows.iter().map(|r| r.position.label_in(names)))
        .chain(summary_rows(t).map(|s| s.0.to_string()))
        .chain(t.sphere_note.clone())
        .map(|n| cell_w(ui, &n))
        .fold(LABEL_W, f32::max);
    Cols {
        label: label.ceil(),
        dur: None,
        rate: figure("Rate", 0),
        from: figure("From Average", 1),
        amp: figure("Amplitude", 2),
        be: figure("Beat Error", 3),
        gap: GAP,
        tight: false,
    }
}

fn sphere_grid(
    ui: &mut egui::Ui,
    t: &SphereTable,
    under_way: Option<(session::Position, Option<&FreeCell>)>,
) {
    let names = crate::app::position::names(ui.ctx());
    let c = sphere_cols(ui, t, names);
    crate::reserve::dim_key(ui, t.rows.iter().any(greyed));
    // The heading and the three figures come before the positions.
    let washed = under_way.and_then(|(p, _)| t.rows.iter().position(|r| r.position == p));
    let grid = egui::Grid::new("positions")
        .num_columns(5)
        .spacing(Vec2::new(c.gap, 5.0))
        .min_col_width(c.narrowest())
        .with_row_color(crate::position_lanes::row_colours(
            ui,
            washed.map(|i| i + 4),
        ))
        .show(ui, |ui| {
            let be_hint = crate::reserve::beat_error_hint(BEAT_ERROR_HEAD_HINT);
            head_row(ui, &c, "From Average", &be_hint);
            for row in summary_rows(t) {
                summary_row(ui, &c, row);
            }
            for r in &t.rows {
                let live = under_way.filter(|(p, _)| *p == r.position);
                position_row(ui, &c, r, live.map(|(_, live)| live));
            }
        });
    crate::position_lanes::note_table_w(ui, grid.response.rect.width());
}

/// A row of one of the three figures over the positions.
fn summary_row(
    ui: &mut egui::Ui,
    c: &Cols,
    (name, note, cells): (&str, Option<&String>, [String; 4]),
) {
    let pal = theme::pal(ui);
    let name = RichText::new(name).strong().color(pal.text);
    match note {
        // A vertical of its own would put a name alone above its figures.
        None => drop(ui.label(name)),
        Some(note) => drop(ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(name);
            ui.label(RichText::new(note).small().color(pal.text_secondary));
        })),
    }
    for (w, cell) in [c.rate, c.from, c.amp, c.be].into_iter().zip(cells) {
        right_in(ui, w, cell, true, pal.text);
    }
    ui.end_row();
}

/// A position's row, greyed with dashes before its first visit; with that
/// under way (`live`), its figures so far.
fn position_row(ui: &mut egui::Ui, c: &Cols, r: &SphereRow, live: Option<Option<&FreeCell>>) {
    let pal = theme::pal(ui);
    let names = crate::app::position::names(ui.ctx());
    let so_far = (live.filter(|_| r.figures.is_none())).and_then(live_cells);
    let ink = match (&so_far, r.figures) {
        (Some(_), _) => pal.accent,
        (None, None) => pal.text_tertiary,
        (None, Some(_)) => pal.text,
    };
    let name = if live.is_some() { pal.text } else { ink };
    ui.label(RichText::new(r.position.label_in(names)).color(name))
        .on_hover_text(r.position.also_in(names).unwrap_or_default());
    let [rate, from, amplitude, beat_error] = match so_far {
        Some([rate, amplitude, beat_error]) => [rate, String::new(), amplitude, beat_error],
        None => cells(r),
    };
    for (w, cell) in [(c.rate, rate), (c.from, from), (c.amp, amplitude)] {
        right_in(ui, w, cell, false, ink);
    }
    let ink = if greyed(r) { pal.text_secondary } else { ink };
    let cell = right_in(ui, c.be, beat_error, false, ink);
    if let Some(f) = r.figures {
        cell.on_hover_text(session::beat_error_source_label(f.4));
    }
    ui.end_row();
}

/// Whether the row's beat error is not from the unlock.
fn greyed(r: &SphereRow) -> bool {
    (r.figures).is_some_and(|f| session::BeatErrorSource::greyed(f.3, f.4))
}

#[cfg(test)]
#[path = "sphere_tests.rs"]
mod tests;
