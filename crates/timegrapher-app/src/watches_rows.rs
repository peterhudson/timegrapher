//! One take's row of the Takes table: its cells, tags, note, hover and
//! clicks. Split from `watches.rs` by concern (A8 drew it from two
//! places: on its own, and under a plan run's row).

use super::*;

/// A takes table row's height, its note aside.
pub(super) const TAKE_ROW_H: f32 = 24.0;

/// One take's row of the takes table, in columns `widths` wide. A plan's
/// take (`step`, A8) sits indented under its plan's row, "Step <n>" its
/// first tag.
pub(super) fn take_row(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    t: &Take,
    cx: &TakesContext,
    widths: &[f32],
    step: Option<u32>,
) -> Option<TakeAction> {
    let pal = theme::pal(ui);
    let w = ui.available_width();
    let indent = if step.is_some() { plans::INDENT } else { 0.0 };
    let ctx = ui.ctx().clone();
    let text_w = |t: &str, size: f32| text_width(&ctx, t, size, pal.text);
    let fit = |t: &str, room: f32, font: &egui::FontId| fit_text(&ctx, t, room, font, pal.text);
    let font = egui::FontId::proportional(12.5);
    let dir = e.take_dir(t);
    let picked = cx.is_picked(&dir);
    let means = positions_means(&dir);
    // A note's first line goes under the figures (#2222, #4833).
    let note = (t.notes.as_deref())
        .map(|n| crate::take_note::note_galley(ui, n, w - 12.0 - indent, pal.text_secondary));
    let note_h = note.as_ref().map_or(0.0, |g| g.size().y + 4.0);
    let (whole, r) = ui.allocate_exact_size(Vec2::new(w, TAKE_ROW_H + note_h), Sense::click());
    let rect = egui::Rect::from_min_size(whole.min, Vec2::new(w, TAKE_ROW_H));
    if picked {
        ui.painter().rect_filled(whole, 4.0, pal.control_active);
    } else if r.hovered() {
        ui.painter().rect_filled(whole, 4.0, pal.control_hover);
    }
    if let Some(g) = note {
        let at = egui::pos2(whole.left() + 6.0 + indent, rect.bottom() - 2.0);
        ui.painter_at(whole).galley(at, g, pal.text_secondary);
    }
    let reading = cx.readings.reading(&dir);
    let (mut cells, dim) = row_cells(t, &dir, cx, crate::app::position::names(ui.ctx()));
    // Date and tags share Started's room, never the columns after it:
    // the date, which tells takes apart, comes first, cut short with "…"
    // only when it alone doesn't fit, or Stand Fault wouldn't; the tags
    // take what is left, whole ones only (Hugh 186).
    let tags = take_tags(e, t, cx);
    let tags = match step {
        Some(n) => with_step(&tags, &words::step_tag(n)),
        None => tags,
    };
    let room = widths[0] - 18.0 - indent;
    let keep = stand_fault_room(&tags, |t| text_w(t, 11.0));
    cells[0] = fit(&cells[0], room - keep, &font);
    let cols = plans::indented(rect, widths, indent);
    let dim = dim.then_some(pal.text_tertiary);
    draw_cells(ui, cols.0, &cells, &cols.1, pal.text, dim, &font);
    let date_w = text_w(&cells[0], 12.5);
    started_tags(ui, cols.0, date_w, room - date_w - 10.0, &tags);
    // Its lines in the position names chosen (#1994).
    let names = crate::app::position::names(&r.ctx);
    let hover = take_hover(t, cx, &dir, means.map(|m| m.0), reading, names);
    let hover = names.rename(&hover);
    let r = r.on_hover_text(hover);
    let mut act = None;
    if r.double_clicked() && being_removed(&dir, cx).is_none() {
        act = Some(TakeAction::Open(dir.clone()));
    } else if r.clicked() {
        act = Some(report::click(ui, e, cx, dir.clone()));
    } else if r.secondary_clicked() && !picked {
        // A right-click picks the row too, so the menu acts on the take
        // that is marked.
        act = Some(TakeAction::Pick(dir.clone()));
    }
    r.context_menu(|ui| {
        let a = match picked && cx.several(e) {
            true => report::several_menu(ui, e, cx),
            false => take_menu(ui, e, t, cx),
        };
        act = a.or(act.take());
    });
    act
}

/// A plan step's `tags` with its "Step <n>" `step` tag: first, or after
/// Stand Fault, which always leads (Hugh 186).
pub(super) fn with_step(tags: &str, step: &str) -> String {
    match tags.strip_prefix(STAND_FAULT) {
        _ if tags.is_empty() => step.to_string(),
        Some("") => format!("{STAND_FAULT} · {step}"),
        Some(rest) => format!("{STAND_FAULT} · {step}{rest}"),
        None => format!("{step} · {tags}"),
    }
}

/// A row's small grey `tags` after its date (`date_w` wide) in Started,
/// in `room` points: the whole tags that fit, from the first, the rest
/// left out (Hugh 186).
pub(super) fn started_tags(ui: &egui::Ui, rect: egui::Rect, date_w: f32, room: f32, tags: &str) {
    let pal = theme::pal(ui);
    let small = egui::FontId::proportional(11.0);
    let tags = whole_tags(tags, room, |t| text_width(ui.ctx(), t, 11.0, pal.text));
    if tags.is_empty() {
        return;
    }
    ui.painter_at(rect).text(
        egui::pos2(rect.left() + 6.0 + date_w + 10.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        tags,
        small,
        pal.text_secondary,
    );
}
