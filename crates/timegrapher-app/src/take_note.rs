//! Note… on a take's row in Watches (#2222), and the first line of the note
//! under the take's figures there. The note itself is written in the column
//! beside the takes (`app/notes_pane.rs`).

use crate::watches::TakeAction;
use eframe::egui;
use std::path::Path;

/// The menu item's hover.
pub const HOVER: &str =
    "Write a note on this take, such as work done on the watch or the room it was in";

/// Why a take the Bench is recording into can't be changed.
pub const RECORDING: &str = "This take is still being recorded. Press Stop first.";

/// The status bar's words for a note that couldn't be written.
pub fn failed(why: &str) -> String {
    format!("Couldn't save the take's note: {why}")
}

/// Note… in the menu of the take in `dir`, greyed out where `refused` says
/// why.
pub fn note_menu_item(ui: &mut egui::Ui, dir: &Path, refused: Option<&str>) -> Option<TakeAction> {
    ui.add_enabled(refused.is_none(), egui::Button::new("Note…"))
        .on_hover_text(HOVER)
        .on_disabled_hover_text(refused.unwrap_or_default())
        .clicked()
        .then(|| TakeAction::Note(dir.to_path_buf()))
}

/// The first line of a take's note for its row, in `color`, cut short with
/// "…" at `width`.
pub fn note_galley(
    ui: &egui::Ui,
    note: &str,
    width: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    let first = note.trim_start().lines().next().unwrap_or_default();
    let font = egui::FontId::proportional(12.0);
    let mut job = egui::text::LayoutJob::simple_singleline(first.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole hover and error strings, as Hugh's spec gives them.
    #[test]
    fn the_words_are_the_specs() {
        assert_eq!(
            HOVER,
            "Write a note on this take, such as work done on the watch or the room it was in"
        );
        assert_eq!(
            failed("permission denied"),
            "Couldn't save the take's note: permission denied"
        );
    }

    /// A note shows its first line with words in it, cut short with "…" where
    /// the row is narrower, never a second one.
    #[test]
    fn a_note_shows_its_first_line() {
        let ctx = egui::Context::default();
        let note = "\n\nBalance complete replaced with a new one.\nDemagnetised after.";
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (w, cut) in [(2000.0, false), (150.0, true)] {
                    let g = note_galley(ui, note, w, egui::Color32::GRAY);
                    assert_eq!(g.text(), "Balance complete replaced with a new one.");
                    assert_eq!((g.rows.len(), g.elided), (1, cut));
                    assert!(g.size().x <= w, "{:?}", g.size());
                }
            });
        });
    }
}
