//! The step panel's line of what happens next, and the chips for each
//! position after it: done, under way and to come.

use super::{again_words, phase_words_at, theme, Kind, Phase, Test};
use crate::app::position::{Names, Position};
use eframe::egui::{self, RichText, Vec2};

/// Between one chip and the next, and between them and the line before.
const CHIP_GAP: f32 = 4.0;
const CHIPS_OFF: f32 = 8.0;
/// The least width of the words beside the chips (#3604): in less, the
/// chips are left out.
const WORDS_MIN_W: f32 = 150.0;

/// Every line of what happens next the step panel can show in `test`,
/// at each step settling, measuring, paused and waiting to be turned,
/// and once finished with its last step to measure again (#3012).
fn details(test: &Test) -> Vec<String> {
    let phases = [
        Phase::Settling(test.settle_s),
        Phase::Measuring(test.measure_s),
        Phase::Paused,
        Phase::Held,
        Phase::Turn,
        Phase::Moving,
    ];
    let n = test.order().len();
    (0..n)
        .flat_map(|i| phases.map(|ph| phase_words_at(test, i, ph).1))
        .chain(n.checked_sub(1).map(|last| again_words(test, last)))
        .collect()
}

/// What is happening, wrapped in two lines' room or more, and the chips,
/// in the panel's own width `room`.
pub(super) fn detail_line(ui: &mut egui::Ui, detail: &str, test: &Test, room: f32) {
    let pal = theme::pal(ui);
    // The chips beside it where the panel's own width has room for them,
    // all or none (#2820, #3058).
    let words = chip_words(test);
    let (chip_font, w) = chip_size(ui, &words);
    let chips_w = words.len() as f32 * (w + CHIP_GAP) - CHIP_GAP;
    let beside = room >= CHIPS_OFF + chips_w + WORDS_MIN_W;
    let detail_w = if beside {
        room - CHIPS_OFF - chips_w
    } else {
        room
    };
    // Room for two lines, or for the longest line the test can show
    // wrapped at this width: the panel keeps one height from step to
    // step and phase to phase (Walter on #2819).
    let font = egui::TextStyle::Small.resolve(ui.style());
    let longest = details(test)
        .into_iter()
        .map(|d| {
            ui.fonts_mut(|f| f.layout(d, font.clone(), pal.text_secondary, detail_w))
                .size()
                .y
        })
        .fold(0.0_f32, f32::max);
    let two_lines = (2.0 * ui.text_style_height(&egui::TextStyle::Small) + 4.0).max(longest);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = CHIPS_OFF;
        ui.allocate_ui_with_layout(
            Vec2::new(detail_w, two_lines),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(detail_w);
                ui.set_min_height(two_lines);
                ui.add(
                    egui::Label::new(RichText::new(detail).small().color(pal.text_secondary))
                        .wrap(),
                );
            },
        );
        if beside {
            step_chips(ui, test, &words, (chip_font, w));
        }
    });
}

/// The six positions as chips after what the step is doing: done, the one
/// under way, and those to come, each its code.
fn step_chips(ui: &mut egui::Ui, test: &Test, words: &[&str], (font, w): (egui::FontId, f32)) {
    let pal = theme::pal(ui);
    ui.spacing_mut().item_spacing.x = CHIP_GAP;
    let done = test.stretches().len();
    for (i, word) in words.iter().enumerate() {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 16.0), egui::Sense::hover());
        let (fill, ink) = if i < done {
            (pal.accent.gamma_multiply(0.35), pal.text)
        } else if i == test.step {
            (pal.accent, egui::Color32::WHITE)
        } else {
            (egui::Color32::TRANSPARENT, pal.text_tertiary)
        };
        ui.painter().rect(
            rect,
            4.0,
            fill,
            egui::Stroke::new(1.0_f32, pal.accent.gamma_multiply(0.6)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            *word,
            font.clone(),
            ink,
        );
        let state = if i < done {
            "measured"
        } else if i == test.step {
            "under way"
        } else {
            "to come"
        };
        resp.on_hover_text(format!("{}: {state}", test.step_name(i)));
    }
}

/// What each step's chip says: its position's tag where Hour Down's codes
/// are words, "9" for "9 Down", else its code.
fn chip_words(test: &Test) -> Vec<&'static str> {
    let tags = test.kind != Kind::Complication && test.names == Names::HourDown;
    let word = |(i, p): (usize, &Position)| match tags {
        true => p.tag_in(test.names),
        false => test.step_code(i),
    };
    test.order().iter().enumerate().map(word).collect()
}

/// The chips' font, and the one width they all have: the longest word's,
/// with room at both sides.
fn chip_size(ui: &egui::Ui, words: &[&str]) -> (egui::FontId, f32) {
    let font = egui::FontId::proportional(11.0);
    let width = |w: &&str| {
        let text = w.to_string();
        ui.fonts_mut(|f| f.layout_no_wrap(text, font.clone(), egui::Color32::WHITE))
            .size()
            .x
    };
    let widest = words.iter().map(width).fold(0.0_f32, f32::max);
    (font, (widest + 10.0).ceil())
}
