//! Settings' cards, one way for every kind (#3340, Hugh 211's spec):
//! Stations' and Test Plans' cards sit in one masonry grid, in one card
//! frame, with one name field and its pencil. Reports' templates follow
//! after v1.3. The rules are in the design guide, "Settings cards".

use super::*;

/// The most columns a grid has.
const MOST_COLUMNS: usize = 3;
/// Between cards, across and down.
pub(super) const CARD_GAP: f32 = 20.0;
/// A card's inner margin across, in its header and its body.
pub(super) const CARD_PAD: f32 = 16.0;
const HEAD_PAD_Y: f32 = 12.0;
/// The icon in a card's header.
pub(super) const HEAD_ICON: f32 = 32.0;
/// A name in a card's header.
pub(super) const NAME_PT: f32 = 19.0;
/// The pencil after a name, and the room before it (#3258).
const PENCIL: f32 = 14.0;
const PENCIL_GAP: f32 = 6.0;

/// Heights within this of each other are the same: two columns as
/// short, or a card's height unchanged since last frame.
const SAME_H: f32 = 0.5;

/// How many columns sit across `room`: as many as fit `least` wide, one
/// to three.
pub(super) fn grid_columns(room: f32, least: f32) -> usize {
    let fit = ((room + CARD_GAP) / (least + CARD_GAP)).floor() as usize;
    fit.clamp(1, MOST_COLUMNS)
}

/// A card's width in `cols` columns across `room`: edge to edge.
pub(super) fn grid_width(room: f32, cols: usize) -> f32 {
    (room - CARD_GAP * (cols - 1) as f32) / cols as f32
}

/// Where each card goes, given their `heights` in order: its column and
/// its top. Each goes to the foot of the shortest column, the leftmost
/// where two are as short.
pub(super) fn masonry(heights: &[f32], cols: usize) -> Vec<(usize, f32)> {
    let mut feet = vec![0.0_f32; cols.max(1)];
    (heights.iter())
        .map(|h| {
            let mut c = 0;
            for k in 1..feet.len() {
                if feet[k] < feet[c] - SAME_H {
                    c = k;
                }
            }
            let top = feet[c];
            feet[c] += h + CARD_GAP;
            (c, top)
        })
        .collect()
}

/// `n` cells in a masonry grid across the room left, each at least
/// `least` wide, stretched edge to edge: `cell` draws cell `k` in its `w`.
/// The cells' heights are last frame's (`id` keeps them); a frame whose
/// heights changed is laid again before it is shown.
pub(super) fn card_grid(
    ui: &mut egui::Ui,
    id: egui::Id,
    least: f32,
    n: usize,
    mut cell: impl FnMut(&mut egui::Ui, usize, f32),
) {
    let room = ui.available_width();
    let cols = grid_columns(room, least);
    let w = grid_width(room, cols);
    let key = id.with(("grid heights", cols));
    let mut was: Vec<f32> = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    was.resize(n, 0.0);
    let origin = ui.cursor().min;
    let mut heights = Vec::with_capacity(n);
    let mut bottom = origin.y;
    for (k, (col, top)) in masonry(&was, cols).into_iter().enumerate() {
        let at = origin + Vec2::new(col as f32 * (w + CARD_GAP), top);
        let rect = egui::Rect::from_min_size(at, Vec2::new(w, f32::INFINITY));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("card", k))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_width(w);
        cell(&mut child, k, w);
        let r = child.min_rect();
        heights.push(r.height());
        bottom = bottom.max(r.bottom());
    }
    ui.advance_cursor_after_rect(egui::Rect::from_min_max(
        origin,
        egui::pos2(origin.x + room, bottom),
    ));
    let moved = heights
        .iter()
        .zip(&was)
        .any(|(h, w)| (h - w).abs() > SAME_H);
    if moved {
        ui.data_mut(|d| d.insert_temp(key, heights));
        ui.ctx().request_discard("settings cards' heights changed");
    }
}

/// A Settings card `w` wide, `add` drawn in it: first its
/// [`card_head`], then its body. Its response is the card's.
pub(super) fn card_frame<R>(
    ui: &mut egui::Ui,
    w: f32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(theme::panel_fill(ui))
        .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
        .show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        })
}

/// A card's header, `w` wide, on `fill`: a station's tint, or the
/// control grey for a thing with no colour shown elsewhere (a plan).
pub(super) fn card_head<R>(
    ui: &mut egui::Ui,
    w: f32,
    fill: egui::Color32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let top = egui::CornerRadius {
        nw: theme::CARD_RADIUS,
        ne: theme::CARD_RADIUS,
        sw: 0,
        se: 0,
    };
    egui::Frame::new()
        .fill(fill)
        .corner_radius(top)
        .inner_margin(egui::Margin::symmetric(CARD_PAD as i8, HEAD_PAD_Y as i8))
        .show(ui, |ui| {
            ui.set_width(w - 2.0 * CARD_PAD);
            add(ui)
        })
        .inner
}

/// A card's header icon, in the text colour.
pub(super) fn head_icon(ui: &mut egui::Ui, icon: theme::Icon) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(HEAD_ICON), egui::Sense::hover());
    crate::icons::draw(ui.painter(), rect, icon, theme::pal(ui).text);
    r
}

/// A card's name as a field `w` wide, `id`'s, with a pencil 6 pt after
/// its text as drawn (#3258): a click on the name or the pencil selects
/// the whole name to type over. While it is edited the field takes all
/// of `w` and the pencil hides. `hint` shows where `text` is empty;
/// `hover` is both hovers. The field's response.
pub(super) fn name_field(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
    hint: &str,
    hover: &str,
    w: f32,
) -> egui::Response {
    let editing = ui.memory(|m| m.has_focus(id));
    // Focused last frame, by a click on it or its pencil: the whole name
    // selected now.
    let select = id.with("select all");
    if ui.data_mut(|d| d.remove_temp::<bool>(select)).is_some() {
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::default(),
                egui::text::CCursor::new(text.chars().count()),
            )));
        state.store(ui.ctx(), id);
    }
    let shown = match text.is_empty() {
        true => hint.to_string(),
        false => text.clone(),
    };
    let text_w = ui.fonts_mut(|f| {
        f.layout_no_wrap(shown, theme::display(NAME_PT), egui::Color32::WHITE)
            .size()
            .x
    });
    let field_w = match editing {
        true => w,
        false => text_w.min(w - PENCIL_GAP - PENCIL).max(0.0),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let r = ui
            .add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .font(theme::display(NAME_PT))
                    .hint_text(hint)
                    .frame(false)
                    .margin(egui::Margin::ZERO)
                    .desired_width(field_w),
            )
            .on_hover_text(hover);
        if r.gained_focus() {
            ui.data_mut(|d| d.insert_temp(select, true));
        }
        if !editing {
            ui.add_space(PENCIL_GAP);
            let (pencil, p) = ui.allocate_exact_size(Vec2::splat(PENCIL), egui::Sense::click());
            crate::icons::draw(
                ui.painter(),
                pencil,
                theme::Icon::Pencil,
                theme::pal(ui).text_tertiary,
            );
            if p.on_hover_text(hover).clicked() {
                ui.memory_mut(|m| m.request_focus(id));
                ui.data_mut(|d| d.insert_temp(select, true));
            }
            ui.add_space((w - field_w - PENCIL_GAP - PENCIL).max(0.0));
        }
        r
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spec's case (Hugh 211 on #3340): a tall first card, then four
    /// short ones and the New tile, three across. Cards 2 to 5 go to
    /// columns 2, 3, 2, 3, and the New tile to the shortest, the
    /// leftmost of the two as short.
    #[test]
    fn each_card_goes_to_the_foot_of_the_shortest_column() {
        let placed = masonry(&[600.0, 100.0, 100.0, 100.0, 100.0, 100.0], 3);
        let cols: Vec<usize> = placed.iter().map(|p| p.0).collect();
        assert_eq!(cols, [0, 1, 2, 1, 2, 1]);
        let tops: Vec<f32> = placed.iter().map(|p| p.1).collect();
        let next = 100.0 + CARD_GAP;
        assert_eq!(tops, [0.0, 0.0, 0.0, next, next, 2.0 * next]);
    }

    /// One column stacks every card in order.
    #[test]
    fn one_column_stacks_in_order() {
        let placed = masonry(&[50.0, 10.0, 30.0], 1);
        assert_eq!(
            placed,
            [(0, 0.0), (0, 50.0 + CARD_GAP), (0, 60.0 + 2.0 * CARD_GAP)]
        );
    }

    /// Columns are as many as fit at the least width, one to three, and
    /// the cards stretch edge to edge.
    #[test]
    fn columns_fit_the_least_width_and_stretch() {
        assert_eq!(grid_columns(2456.0, 440.0), 3);
        assert_eq!(grid_columns(932.0, 440.0), 2);
        assert_eq!(grid_columns(740.0, 440.0), 1);
        assert_eq!(grid_columns(2400.0, 700.0), 3);
        assert_eq!(grid_columns(1440.0, 700.0), 2);
        assert_eq!(grid_columns(960.0, 700.0), 1);
        assert_eq!(grid_columns(300.0, 700.0), 1);
        let w = grid_width(2456.0, 3);
        assert_eq!(3.0 * w + 2.0 * CARD_GAP, 2456.0);
    }
}
