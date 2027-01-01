//! Settings' cards, one way for every kind (#3340, Hugh 211's spec):
//! Stations', Test Plans' and Reports' cards sit in one masonry grid, in
//! one card frame, with one name field and its pencil. The rules are in the
//! design guide, "Settings cards".

use super::*;

/// The most columns a grid has.
const MOST_COLUMNS: usize = 3;
/// Between cards, across and down.
pub(super) const CARD_GAP: f32 = 20.0;
/// A card's inner margin across, in its header and its body.
pub(super) const CARD_PAD: f32 = 16.0;
const HEAD_PAD_Y: f32 = 12.0;
/// The height of the tile that makes another ([`new_tile`]).
const NEW_TILE_H: f32 = 140.0;
/// The icon in a card's header.
pub(super) const HEAD_ICON: f32 = 32.0;
/// A name in a card's header.
pub(super) const NAME_PT: f32 = 19.0;
/// The pencil after a name, and the room before it (#3258).
const PENCIL: f32 = 14.0;
const PENCIL_GAP: f32 = 6.0;

/// Columns whose feet are within this of each other are as short.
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

/// The shortest of the columns whose `feet` these are, the leftmost
/// where two are as short.
fn shortest(feet: &[f32]) -> usize {
    let mut c = 0;
    for k in 1..feet.len() {
        if feet[k] < feet[c] - SAME_H {
            c = k;
        }
    }
    c
}

/// The column each of a grid's cells is in, how many columns there are,
/// and the pass that drew them last.
#[derive(Clone, Default)]
struct Placed {
    columns: Vec<usize>,
    cols: usize,
    pass: u64,
}

/// `n` cells in a masonry grid across the room left, each at least
/// `least` wide, stretched edge to edge: `cell` draws cell `k` in its `w`.
/// Each goes to the foot of the shortest column as it is first drawn, and
/// keeps that column (`id` remembers it) while the grid stays open with
/// as many cells and columns: a card that grows moves only what is under
/// it (#3455).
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
    let pass = ui.ctx().cumulative_pass_nr();
    let was: Placed = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let kept = was.columns.len() == n && was.cols == cols && was.pass + 1 >= pass;
    let origin = ui.cursor().min;
    let mut feet = vec![0.0_f32; cols];
    let mut columns = Vec::with_capacity(n);
    for k in 0..n {
        let col = match was.columns.get(k) {
            Some(&col) if kept => col,
            _ => shortest(&feet),
        };
        let at = origin + Vec2::new(col as f32 * (w + CARD_GAP), feet[col]);
        let rect = egui::Rect::from_min_size(at, Vec2::new(w, f32::INFINITY));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("card", k))
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_width(w);
        cell(&mut child, k, w);
        feet[col] += child.min_rect().height() + CARD_GAP;
        columns.push(col);
    }
    let bottom = feet.iter().fold(0.0_f32, |a, b| a.max(*b)) - CARD_GAP;
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(
        origin,
        Vec2::new(room, bottom.max(0.0)),
    ));
    let placed = Placed {
        columns,
        cols,
        pass,
    };
    ui.data_mut(|d| d.insert_temp(id, placed));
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

/// A header, grey, for a card of something the user names (a plan, a
/// report; neither has a colour shown elsewhere, Hugh 211): its icon, its
/// `name` to edit with a pencil after it, its `caption`, and `error` under
/// them. The name typed, once the field is left or Return pressed.
pub(super) fn named_head(
    ui: &mut egui::Ui,
    w: f32,
    icon: theme::Icon,
    (id, name, hover): (egui::Id, &str, &str),
    caption: &str,
    error: Option<&str>,
) -> Option<String> {
    let pal = theme::pal(ui);
    card_head(ui, w, pal.control, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            head_icon(ui, icon);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let mut typed: String = ui
                    .data(|d| d.get_temp(id))
                    .unwrap_or_else(|| name.to_string());
                let w = ui.available_width();
                let r = name_field(ui, name_field_id(id), &mut typed, "", hover, w);
                let left = r.lost_focus();
                let out = (left && typed.trim() != name).then(|| typed.clone());
                match left {
                    true => ui.data_mut(|d| d.remove::<String>(id)),
                    false => ui.data_mut(|d| d.insert_temp(id, typed)),
                }
                head_caption(ui, caption);
                if let Some(e) = error {
                    ui.add(egui::Label::new(RichText::new(e).color(pal.bad)).wrap());
                }
                out
            })
            .inner
        })
        .inner
    })
}

/// The field of the name that [`named_head`] keeps as `id`.
pub(super) fn name_field_id(id: egui::Id) -> egui::Id {
    id.with("field")
}

/// The words under a card's name.
pub(super) fn head_caption(ui: &mut egui::Ui, words: &str) {
    let c = theme::pal(ui).text_secondary;
    let words = RichText::new(words).size(theme::CAPTION_PT).color(c);
    ui.add(egui::Label::new(words).wrap());
}

/// The dashed tile after a grid's cards that makes another, `w` wide:
/// whether its button `words` was pressed.
/// `error` is why the last one pressed for wasn't kept.
pub(super) fn new_tile(
    ui: &mut egui::Ui,
    w: f32,
    (words, hint): (&str, &str),
    error: Option<&str>,
) -> bool {
    let pal = theme::pal(ui);
    let top = ui.cursor().min;
    let pressed = ui
        .vertical_centered(|ui| {
            ui.set_width(w);
            ui.set_min_height(NEW_TILE_H);
            ui.add_space(30.0);
            ui.label(RichText::new("+").size(32.0).color(pal.accent));
            ui.add_space(6.0);
            let r = ui.add(theme::secondary(ui, words)).on_hover_text(hint);
            if let Some(e) = error {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(e).color(pal.bad)).wrap());
            }
            ui.add_space(30.0);
            r.clicked()
        })
        .inner;
    let rect = egui::Rect::from_min_max(top, egui::pos2(top.x + w, ui.min_rect().bottom()));
    super::station_card::dashed_outline(ui.painter(), rect, pal.text_tertiary);
    pressed
}

/// The sheet `id` that asks `question` before what a card is of is deleted:
/// its button's words and hover `delete`, and Cancel's hover `keep`. Whether
/// to delete it, once answered.
pub(super) fn delete_sheet(
    (ctx, id): (&egui::Context, &str),
    question: &str,
    (delete, hint): (&str, &str),
    keep: &str,
) -> Option<bool> {
    let mut choice = None;
    theme::sheet(egui::Id::new(id)).show(ctx, |ui| {
        ui.set_max_width(theme::DELETE_W);
        ui.add(egui::Label::new(question).wrap());
        ui.add_space(12.0);
        choice = theme::dialog_buttons(
            ui,
            &[
                theme::DialogButton::new(theme::Role::Destructive, delete, hint),
                theme::DialogButton::new(theme::Role::Cancel, "Cancel", keep),
            ],
        );
    });
    choice.map(|i| i == 0)
}

/// Put the keyboard in the [`name_field`] `id`, its whole name selected to
/// type over.
pub(super) fn edit_name(ctx: &egui::Context, id: egui::Id) {
    ctx.memory_mut(|m| m.request_focus(id));
    ctx.data_mut(|d| d.insert_temp(select_all(id), true));
}

/// That the whole name in the field `id` is to be selected.
fn select_all(id: egui::Id) -> egui::Id {
    id.with("select all")
}

/// A card's name as a field `w` wide, `id`'s, with a pencil 6 pt after
/// its text as drawn (#3258): a click on the name or the pencil selects
/// the whole name to type over. While it is edited the field takes all
/// of `w` and the pencil hides; not edited, a name too long for its room
/// ends in "…", whole in its hover (#3280). `hint` shows where `text` is
/// empty; `hover` is both hovers. The field's response.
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
    let select = select_all(id);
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
    let cut = !editing && !text.is_empty() && text_w > field_w;
    let whole = cut.then(|| format!("{text}\n\n{hover}"));
    let mut ending = |ui: &egui::Ui, t: &dyn egui::TextBuffer, w: f32| {
        let ink = ui.visuals().widgets.inactive.text_color();
        let font = theme::display(NAME_PT);
        let mut job = egui::text::LayoutJob::simple_singleline(t.as_str().into(), font, ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
        ui.fonts_mut(|f| f.layout_job(job))
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut field = egui::TextEdit::singleline(text)
            .id(id)
            .font(theme::display(NAME_PT))
            .hint_text(hint)
            .frame(false)
            .margin(egui::Margin::ZERO)
            .desired_width(field_w);
        if cut {
            field = field.layouter(&mut ending);
        }
        let r = ui
            .add(field)
            .on_hover_text(whole.as_deref().unwrap_or(hover));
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
                edit_name(ui.ctx(), id);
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

    /// One pass of a grid of cells `heights` tall, `cols` across: each
    /// cell's column and top as drawn.
    fn drawn(ctx: &egui::Context, heights: &[f32], cols: usize) -> Vec<(usize, f32)> {
        let least = 100.0;
        let room = least * cols as f32 + CARD_GAP * (cols - 1) as f32;
        let mut at = Vec::new();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::Area::new(egui::Id::new("grid")).show(ctx, |ui| {
                ui.set_width(room);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                at.clear();
                let o = ui.cursor().min;
                card_grid(
                    ui,
                    egui::Id::new("cells"),
                    least,
                    heights.len(),
                    |ui, k, w| {
                        let p = ui.cursor().min - o;
                        at.push(((p.x / (w + CARD_GAP)).round() as usize, p.y));
                        ui.allocate_exact_size(Vec2::new(w, heights[k]), egui::Sense::hover());
                    },
                );
            });
        });
        at
    }

    /// Where a grid just opened draws each card.
    fn masonry(heights: &[f32], cols: usize) -> Vec<(usize, f32)> {
        drawn(&egui::Context::default(), heights, cols)
    }

    /// A card that grows while the grid is open moves only the cards
    /// under it, and covers none (#3455); the grid closed and opened
    /// again fills from the shortest column afresh.
    #[test]
    fn a_card_that_grows_keeps_every_card_in_its_column() {
        let ctx = egui::Context::default();
        let before = [100.0, 110.0, 120.0, 50.0, 50.0];
        let cols = |p: &[(usize, f32)]| p.iter().map(|c| c.0).collect::<Vec<_>>();
        assert_eq!(cols(&drawn(&ctx, &before, 3)), [0, 1, 2, 0, 1]);
        let grown = [200.0, 110.0, 120.0, 50.0, 50.0];
        let placed = drawn(&ctx, &grown, 3);
        assert_eq!(cols(&placed), [0, 1, 2, 0, 1]);
        assert_eq!(placed[3].1, 200.0 + CARD_GAP, "under the grown card");
        assert_eq!(placed[4].1, 110.0 + CARD_GAP, "not moved");
        // A pass without it: closed.
        let _ = ctx.run(Default::default(), |_| {});
        assert_eq!(cols(&drawn(&ctx, &grown, 3)), [0, 1, 2, 1, 2]);
    }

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
