//! The one picker of positions (#3705): four usual sets, a tick box for
//! each of the ten, and the order a stand turns them in. A tick takes
//! effect at once and a click outside closes it. A plan's Cycle and Full
//! Wind Positions Test, the Positions Test pane and the Power Reserve pane
//! all pick with it; the sets, the order and the words are core's
//! ([`picks`]).

use super::*;
use timegrapher_core::plan::picks::{self, Set};
use timegrapher_core::plan::EACH_POSITION_S;
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::sphere::{test as sphere, SphereSize};
use timegrapher_core::take::SETTLE_S;

/// The gap between two columns of boxes, points.
const COLUMN_GAP: f32 = 12.0;

/// The whole-sphere tests' row under the sets (#3064): whether the station
/// has the stand they need, the one picked, what it does, said in place
/// of the order, and the one a click picks.
pub(super) struct SphereRow {
    pub(super) can: bool,
    pub(super) size: Option<SphereSize>,
    pub(super) words: Option<String>,
    pub(super) picked: Option<SphereSize>,
}

impl SphereRow {
    fn show(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(self.can, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{}:", sphere::WHOLE_SPHERE));
                for size in SphereSize::ALL {
                    let on = self.size == Some(size);
                    if (ui.add(egui::Button::selectable(on, size.name()).frame(true))).clicked() {
                        self.picked = Some(size);
                    }
                }
            });
        })
        .response
        .on_disabled_hover_text(sphere::NEEDS_STAND);
    }
}

/// The picker's button, saying `shown`, and its popup on `ps`, their names
/// in `names`; `above` is drawn over the sets, and the whole-sphere row
/// under them where given. The positions picked, once a click changes them.
pub(super) fn picker(
    ui: &mut egui::Ui,
    id: egui::Id,
    (shown, hover): (&str, &str),
    (ps, names): (&[CorePosition], position::Names),
    sphere: Option<&mut SphereRow>,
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
            picker_body(ui, id, (ps, names), sphere)
        });
    r.response.on_hover_text(hover);
    r.inner.flatten()
}

/// The popup: the sets, the boxes in core's rows, and the order.
fn picker_body(
    ui: &mut egui::Ui,
    id: egui::Id,
    (ps, names): (&[CorePosition], position::Names),
    mut sphere: Option<&mut SphereRow>,
) -> Option<Vec<CorePosition>> {
    let mut picked = None;
    let now = Set::of(ps);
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
    if let Some(row) = sphere.as_mut() {
        row.show(ui);
    }
    ui.add_space(4.0);
    // The last one ticked stays: one position listed twice is one.
    let one = picks::in_order(ps).len() == 1;
    let boxes = egui::Grid::new(id.with("boxes"))
        .spacing([COLUMN_GAP, ui.spacing().item_spacing.y])
        .show(ui, |ui| {
            for row in picks::rows(names) {
                for p in row {
                    let mut on = ps.contains(&p);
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
    let longest = SphereSize::P50.picked_words(SETTLE_S, EACH_POSITION_S);
    let room = [Some(tallest), sphere.is_some().then_some(longest)]
        .into_iter()
        .flatten()
        .map(|t| ui.fonts_mut(|f| f.layout(t, font.clone(), quiet, w).size().y))
        .fold(0.0, f32::max);
    let line = (sphere.and_then(|s| s.words.clone()))
        .or_else(|| picks::order_line(ps, names))
        .unwrap_or_default();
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
