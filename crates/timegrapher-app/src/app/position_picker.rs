//! The one picker of positions (#3705): four usual sets, a tick box for
//! each of the ten, and the order a stand turns them in. A tick takes
//! effect at once and a click outside closes it. A plan's Cycle and Full
//! Wind Positions Test, the Positions Test pane and the Power Reserve pane
//! all pick with it; the sets, the order and the words are core's
//! ([`picks`]).

use super::*;
use timegrapher_core::plan::picks::{self, Set};
use timegrapher_core::session::Position as CorePosition;

/// The gap between two columns of boxes, points.
const COLUMN_GAP: f32 = 12.0;

/// The picker's button, saying `shown`, and its popup on `ps`, their names
/// in `names`; `above` is drawn over the sets. The positions picked, once
/// a click changes them.
pub(super) fn picker(
    ui: &mut egui::Ui,
    id: egui::Id,
    (shown, hover): (&str, &str),
    (ps, names): (&[CorePosition], position::Names),
    above: impl FnOnce(&mut egui::Ui),
) -> Option<Vec<CorePosition>> {
    // As wide as its words, or as the row has room for, its hover giving
    // them whole.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let words = ui.fonts_mut(|f| {
        f.layout_no_wrap(shown.into(), font, egui::Color32::WHITE)
            .size()
            .x
    });
    let s = ui.spacing();
    let around = 2.0 * s.button_padding.x + s.icon_width + s.icon_spacing;
    let w = (words + around).ceil().min(ui.available_width());
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(w)
        .truncate()
        .height(f32::INFINITY)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            above(ui);
            picker_body(ui, id, ps, names)
        });
    r.response.on_hover_text(hover);
    r.inner.flatten()
}

/// The popup: the sets, the boxes in core's rows, and the order.
fn picker_body(
    ui: &mut egui::Ui,
    id: egui::Id,
    ps: &[CorePosition],
    names: position::Names,
) -> Option<Vec<CorePosition>> {
    let mut picked = None;
    let now = Set::of(ps).filter(|_| !h231::any() || h231::on("six"));
    ui.horizontal(|ui| {
        for set in Set::ALL {
            if ui
                .add(egui::Button::selectable(now == Some(set), set.name()).frame(true))
                .clicked()
            {
                picked = Some(set.positions());
            }
        }
    });
    let whole = h231::any() && !h231::on("six");
    if h231::any() {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.label("Whole Sphere");
            for (n, t) in [(26, "About 1 h 40 min"), (50, "About 3 h 10 min"), (100, "About 6 h 20 min")] {
                let _ = ui
                    .add(egui::Button::selectable(whole && n == 50, format!("{n} Positions")).frame(true))
                    .on_hover_text(t);
            }
        });
    }
    ui.add_space(4.0);
    // The last one ticked stays: one position listed twice is one.
    let one = picks::in_order(ps).len() == 1;
    let boxes = egui::Grid::new(id.with("boxes"))
        .spacing([COLUMN_GAP, ui.spacing().item_spacing.y])
        .show(ui, |ui| {
            for row in picks::rows(names) {
                for p in row {
                    let mut on = ps.contains(&p) && !whole;
                    let last = on && one;
                    let r = ui
                        .add_enabled(!last, egui::Checkbox::new(&mut on, p.words_in(names)))
                        .on_disabled_hover_text(picks::LAST_STAYS);
                    if r.changed() {
                        picked = Some(picks::ticked(ps, p, on));
                    }
                }
                ui.end_row();
            }
        });
    ui.add_space(4.0);
    // No wider than what is above it.
    let w = boxes.response.rect.width().max(ui.min_rect().width());
    ui.set_max_width(w);
    // The room the ten's order needs, whatever is ticked: an open popup
    // doesn't grow, so a line longer than it opened with would be cut.
    let quiet = theme::pal(ui).text_secondary;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let tallest = picks::order_line(&picks::ORDER, names).unwrap_or_default();
    let room = ui.fonts_mut(|f| f.layout(tallest, font, quiet, w).size().y);
    let line = picks::order_line(ps, names).unwrap_or_default();
    let line = if whole { "50 positions spread evenly over the sphere, the usual six among them. The stand visits each one twice, in two different orders. About 3 h 10 min, longer where the two visits differ.".into() } else { line };
    // Left, as a popup's own layout would spread the words of a line.
    let left = egui::Layout::top_down(egui::Align::LEFT);
    ui.allocate_ui_with_layout(egui::vec2(w, room), left, |ui| {
        ui.set_min_height(room);
        ui.add(egui::Label::new(RichText::new(line).color(quiet)).wrap());
    });
    picked
}

#[cfg(test)]
#[path = "position_picker_tests.rs"]
mod tests;
