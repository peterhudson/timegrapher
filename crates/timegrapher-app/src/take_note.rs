//! Note… on a take's row in Watches (#2222): one free-text note the
//! person writes on a take, written through core
//! ([`timegrapher_core::take_note::set_take_notes`]) and shown under the
//! take's figures in its row.

use crate::theme::{self, DialogButton, Role};
use crate::watches::TakeAction;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};

/// The menu item's hover.
pub const HOVER: &str =
    "Write a note on this take, such as work done on the watch or the room it was in";

/// Why Note… is greyed out on the take the Bench is recording into.
pub const RECORDING: &str = "This take is still being recorded. Press Stop first.";

/// The status bar's words for a note that couldn't be written.
pub fn failed(why: &str) -> String {
    format!("Couldn't save the take's note: {why}")
}

/// The Take Note window, while it is open: the take it writes, and the
/// note as typed so far.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteForm {
    pub take: PathBuf,
    pub text: String,
    /// The box takes the keyboard on the first frame.
    pub focus: bool,
}

impl NoteForm {
    /// The window for the take in `take`, filled with its note `notes`.
    pub fn new(take: PathBuf, notes: Option<&str>) -> Self {
        Self {
            take,
            text: notes.unwrap_or_default().to_string(),
            focus: true,
        }
    }
}

/// Why Note… is greyed out, if it is: where `changes` says the take
/// can't be written, `why`; else while the Bench records into it
/// (`recording`), [`RECORDING`].
pub fn note_refused((changes, recording): (bool, bool), why: &str) -> Option<&str> {
    if !changes {
        Some(why)
    } else if recording {
        Some(RECORDING)
    } else {
        None
    }
}

/// Note… in the menu of the take in `dir`, greyed out as
/// [`note_refused`] says.
pub fn note_menu_item(
    ui: &mut egui::Ui,
    dir: &Path,
    can: (bool, bool),
    why: &str,
) -> Option<TakeAction> {
    let refused = note_refused(can, why);
    ui.add_enabled(refused.is_none(), egui::Button::new("Note…"))
        .on_hover_text(HOVER)
        .on_disabled_hover_text(refused.unwrap_or_default())
        .clicked()
        .then(|| TakeAction::Note(dir.to_path_buf()))
}

/// The Take Note window: one box of several lines, Return making a new
/// line, then Cancel and Save. `Some(true)` on Save, `Some(false)` on
/// Cancel or the window closed.
pub fn note_dialog(ctx: &egui::Context, f: &mut NoteForm) -> Option<bool> {
    let mut answer = None;
    let modal = theme::sheet(egui::Id::new("take note")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.label(RichText::new("Take Note").font(theme::semibold(15.0)));
        ui.add_space(6.0);
        let r = ui.add(
            egui::TextEdit::multiline(&mut f.text)
                .desired_rows(6)
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut f.focus) {
            r.request_focus();
        }
        ui.add_space(6.0);
        if let Some(i) = theme::dialog_buttons(
            ui,
            &[
                DialogButton::new(
                    Role::Default,
                    "Save",
                    "Keep the note with the take. An empty note removes it.",
                ),
                DialogButton::new(Role::Cancel, "Cancel", "Close without changing anything"),
            ],
        ) {
            answer = Some(i == 0);
        }
    });
    if modal.should_close() && answer.is_none() {
        answer = Some(false);
    }
    answer
}

/// A take's note laid out for its row, wrapped in full to `width`, in
/// `color`: never cut short.
pub fn note_galley(
    ui: &egui::Ui,
    note: &str,
    width: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    ui.painter().layout(
        note.to_string(),
        egui::FontId::proportional(12.0),
        color,
        width.max(1.0),
    )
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

    /// Greyed out on a copy that can't write (its words), and on the take
    /// being recorded ([`RECORDING`]); live otherwise.
    #[test]
    fn note_is_greyed_out_where_it_cant_write() {
        let why = "This copy of the app can only read your watches";
        assert_eq!(note_refused((true, true), why), Some(RECORDING));
        assert_eq!(note_refused((false, true), why), Some(why));
        assert_eq!(note_refused((false, false), why), Some(why));
        assert_eq!(note_refused((true, false), why), None);
    }

    /// The window opens filled with the note the take has, or empty.
    #[test]
    fn the_window_opens_on_the_takes_note() {
        let f = NoteForm::new(PathBuf::from("t"), Some("Serviced"));
        assert_eq!(f.text, "Serviced");
        assert!(f.focus);
        assert_eq!(NoteForm::new(PathBuf::from("t"), None).text, "");
    }

    /// A long note wraps onto more lines, never cut: every word is laid
    /// out, and the narrower the row the more lines.
    #[test]
    fn a_long_note_wraps_in_full() {
        let ctx = egui::Context::default();
        let note = "Balance complete replaced with a new one; the old hairspring no \
                    longer breathed concentrically. Demagnetised after.";
        let mut lines = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for w in [2000.0, 400.0, 150.0] {
                    let g = note_galley(ui, note, w, egui::Color32::GRAY);
                    assert_eq!(g.text(), note);
                    assert!(!g.text().contains('…'));
                    lines.push(g.rows.len());
                }
            });
        });
        assert_eq!(lines[0], 1, "{lines:?}");
        assert!(lines[1] > 1 && lines[2] > lines[1], "{lines:?}");
    }
}
