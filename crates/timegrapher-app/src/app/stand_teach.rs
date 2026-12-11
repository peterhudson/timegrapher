//! Set Up, variant B (#3030, S8): a stand built differently is taught each
//! position. **My Stand Is Built Differently**, on Motors, leads from the
//! roles to Teach: the user jogs to each position and presses its **Save
//! Here**; each row shows the position saved, with both servos' angles
//! from where teaching started, or Not yet. **Finish** keeps them. What is
//! saved, the limits and the seams are core's
//! ([`timegrapher_core::stand::setup`]); these only show them and ask.

use super::*;
use timegrapher_core::stand::setup::{angle_words, MINUS, PLUS};

/// The steps of a stand built differently, as the sheet's header names
/// them.
pub(super) const TEACH_STEPS: [&str; 2] = ["Motors", "Teach"];

const DIFFERENTLY: &str = "My Stand Is Built Differently";

const DIFFERENTLY_HINT: &str = "For a stand not built like the drawing: after Motors, jog it to \
     each position and save it there, instead of Match, Check and Limits";

const DIFFERENTLY_WORDS: &str = "After Motors, you teach the stand each position.";

const TEACH_WORDS: &str = "Jog the stand to each position and press Save Here.";

const SAVE_HINT: &str = "Keep where the stand is now as this position";

const FINISH_HINT: &str =
    "Keep the positions saved. Then a servo may turn to the middle of the range it was taught \
     over, the tilt first.";

/// Teach's jog buttons: by the sign of the angle the rows show, since on
/// a stand built differently no one has checked which way a servo turns
/// the watch (Hugh 154 on #3073). Match keeps the ways the user sees. Each
/// hint gives the arrow key that jogs that way.
pub(super) fn teach_jogs() -> Jogs {
    [
        (
            Role::Rotation,
            "Rotation",
            [
                (
                    MINUS,
                    "Move the rotation servo so its angle in the rows below gets smaller (← key)"
                        .into(),
                ),
                (
                    PLUS,
                    "Move the rotation servo so its angle in the rows below gets larger (→ key)"
                        .into(),
                ),
            ],
        ),
        (
            Role::Tilt,
            "Tilt",
            [
                (
                    MINUS,
                    "Move the tilt servo so its angle in the rows below gets smaller (↓ key)"
                        .into(),
                ),
                (
                    PLUS,
                    "Move the tilt servo so its angle in the rows below gets larger (↑ key)".into(),
                ),
            ],
        ),
    ]
}

const NOT_YET: &str = "Not yet";

/// The words once a stand built differently is finished.
const TAUGHT_FINISHED_WORDS: &str = "The positions saved are kept. The stand is set up.";

/// The rows' height in the sheet: a short window scrolls them. Less the
/// Reach row's height (#3099), so the sheet still fits 800 x 600.
const ROWS_H: f32 = 220.0;

/// The width of a row's position name.
const NAME_W: f32 = 70.0;

/// My Stand Is Built Differently, on Motors: pressed, it stays chosen
/// until pressed again; Motors then leads to Teach.
pub(super) fn differently_button(ui: &mut egui::Ui, s: &mut StandSetup) {
    let idle = s.busy.is_none();
    let button = egui::Button::new(DIFFERENTLY).selected(s.differently);
    if ui
        .add_enabled(idle, button)
        .on_hover_text(DIFFERENTLY_HINT)
        .clicked()
    {
        s.differently = !s.differently;
    }
    if s.differently {
        let words = RichText::new(DIFFERENTLY_WORDS)
            .size(12.0)
            .color(theme::pal(ui).text_secondary);
        ui.label(words);
    }
}

/// A row's state: Saved with both servos' angles, or Not yet.
pub(super) fn row_words(row: &TaughtRow) -> String {
    match row.angles {
        Some([rotation, tilt]) => format!(
            "Saved · Rotation {}, Tilt {}",
            angle_words(rotation),
            angle_words(tilt)
        ),
        None => NOT_YET.into(),
    }
}

/// Teach: the jog controls, a row per position with Save Here, and Finish
/// once one is saved.
pub(super) fn teach_step(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    let pal = theme::pal(ui);
    let words = RichText::new(TEACH_WORDS)
        .size(12.5)
        .color(pal.text_secondary);
    ui.add(egui::Label::new(words).wrap());
    jog_controls(ui, s, &teach_jogs());
    let idle = s.busy.is_none();
    // A stand built differently records its reach the same way (Norm 195
    // on #3099): the rotation's free jog stops near its start until then.
    super::checks::reach_row(ui, s, idle, "where teaching started");
    ui.add_space(4.0);
    let mut save = None;
    theme::scroll(egui::ScrollArea::vertical())
        .id_salt("taught positions")
        .max_height(ROWS_H)
        .show(ui, |ui| {
            for row in &s.taught {
                ui.horizontal(|ui| {
                    let name = row.position.short_in(names);
                    ui.add_sized([NAME_W, 20.0], egui::Label::new(name));
                    let state = RichText::new(row_words(row)).size(12.0);
                    let state = match row.angles {
                        Some(_) => state.color(pal.text),
                        None => state.color(pal.text_tertiary),
                    };
                    ui.label(state);
                    let row_ui = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(row_ui, |ui| {
                        if ui
                            .add_enabled(idle, theme::secondary(ui, "Save Here"))
                            .on_hover_text(SAVE_HINT)
                            .clicked()
                        {
                            save = Some(row.position);
                        }
                    });
                });
            }
        });
    if let Some(p) = save {
        s.ask(Ask::Teach(p), Busy::Saving(p));
    }
    let saved = s.taught.iter().any(|r| r.angles.is_some());
    if ui
        .add_enabled(idle && saved, theme::primary(ui, "Finish"))
        .on_hover_text(FINISH_HINT)
        .clicked()
    {
        s.ask(Ask::FinishTaught(names), Busy::Finishing);
    }
}

/// After Finish on a stand built differently: set up, and the positions
/// it wasn't taught, which a test leaves out.
pub(super) fn taught_finished_step(ui: &mut egui::Ui, s: &StandSetup) {
    finished_lines(ui, TAUGHT_FINISHED_WORDS, &s.missed);
}

#[cfg(test)]
#[path = "stand_teach_tests.rs"]
mod tests;
