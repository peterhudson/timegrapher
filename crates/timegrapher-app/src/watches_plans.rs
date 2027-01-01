//! A plan run's row in the Takes table (A8, #3062; Hugh 166's rulings):
//! when it started, the plan's name in Position, dim dashes for the
//! figures (each step's take has its own), the size of its takes; its
//! takes shown or hidden under it; Open reads the run picked as one
//! run-down (#3437). Which takes go together is core's
//! ([`timegrapher_core::plan::takes::rows`]).

use super::*;
use timegrapher_core::plan::takes::PlanGroup;

/// How far a plan's takes sit in from the table's left.
pub const INDENT: f32 = 16.0;

/// The plan run groups of `e`'s takes, in the table's order.
pub fn groups(e: &WatchEntry) -> impl Iterator<Item = PlanGroup> {
    timegrapher_core::plan::takes::rows(e)
        .into_iter()
        .filter_map(|r| match r {
            TakesRow::Plan(g) => Some(g),
            TakesRow::Take(_) => None,
        })
}

/// Whether `g` holds the take in `dir`.
fn holds(e: &WatchEntry, g: &PlanGroup, dir: Option<&Path>) -> bool {
    dir.is_some_and(|d| g.takes.iter().any(|&i| e.take_dir(&e.takes[i]) == d))
}

/// `g`'s run file, by which its row is picked.
pub(super) fn run_file(e: &WatchEntry, g: &PlanGroup) -> Option<PathBuf> {
    timegrapher_core::plan::store::run_path(&e.dir, g.run(e).id()).ok()
}

/// Whether `g`'s row is the one picked.
fn is_picked(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> bool {
    cx.picked.is_some() && cx.picked == run_file(e, g).as_deref()
}

/// The plan run picked in `e`'s takes, if its row is there.
pub fn picked_run(e: &WatchEntry, cx: &TakesContext) -> Option<PlanGroup> {
    cx.picked?;
    groups(e).find(|g| is_picked(e, g, cx))
}

/// Why Open is greyed on a run a bench runs, and on one with fewer than
/// two Cycle takes (Hugh 213).
pub const STILL_RUNNING: &str = "This plan is still running: open it once it has ended";
pub const TOO_FEW_CYCLES: &str =
    "Only a plan run with two or more Cycle takes on one wind opens as one: pick a take under it instead";

/// Whether a bench runs `g`'s plan now.
fn running(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> bool {
    cx.plans_running.iter().any(|id| id == g.run(e).id())
}

/// Why `g`'s run can't be opened now, if it can't.
pub fn run_why(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> Option<&'static str> {
    let run = g.run(e);
    if running(e, g, cx) {
        Some(STILL_RUNNING)
    } else if !timegrapher_core::plan::run_down::offered(&run.plan, run) {
        Some(TOO_FEW_CYCLES)
    } else {
        None
    }
}

/// Open `g`'s run, its row picked.
pub fn open_run(e: &WatchEntry, g: &PlanGroup) -> TakeAction {
    TakeAction::OpenRun {
        run: g.run(e).id().to_string(),
        pick: run_file(e, g),
    }
}

/// Whether `g` stays open whatever is clicked: a bench runs it (so it
/// stays open between steps, while the stand turns: Walter 202), or it
/// holds the take being recorded or the one on the Bench, whose tags
/// must never be hidden.
pub fn kept_open(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> bool {
    running(e, g, cx)
        || (cx.writing.iter().map(|r| r.take.as_path()))
            .chain(cx.on_show)
            .chain(cx.held)
            .any(|d| holds(e, g, Some(d)))
}

/// Whether `g`'s takes show under its row: opened by a click, kept open
/// ([`kept_open`]), or holding the picked take (picked from outside the
/// list, as the Bench's take is).
pub fn shown_open(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> bool {
    let holds = |d| holds(e, g, Some(d));
    cx.plans_open.contains(g.run(e).id())
        || kept_open(e, g, cx)
        || cx.picked.is_some_and(holds)
        || cx.also.iter().any(|d| holds(d))
}

/// The run's start, as a take's row gives its own ([`started_words`]).
fn started(e: &WatchEntry, g: &PlanGroup) -> String {
    timegrapher_core::library::date_time_text(g.run(e).started()).unwrap_or_else(|| "—".into())
}

/// A plan run's cells, in [`TAKE_HEADS`]' columns, the ⏵ or ⏷ aside:
/// its start, the plan's name, dashes for Length and the figures (each
/// step's take gives its own), and the size of its takes, a dash while
/// one records.
pub fn plan_cells(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> [String; 7] {
    let dash = || "—".to_string();
    let bytes = g.takes.iter().map(|&i| e.takes[i].bytes).sum();
    [
        started(e, g),
        name(e, g),
        dash(),
        dash(),
        dash(),
        dash(),
        // A dim "—" while a step records, as its take's own row (Hugh 166).
        if (cx.writing.iter()).any(|r| holds(e, g, Some(&r.take))) {
            dash()
        } else {
            size_text(bytes)
        },
    ]
}

/// The name of `g`'s plan, as its row shows it.
fn name(e: &WatchEntry, g: &PlanGroup) -> String {
    g.run(e).plan.name.trim().to_string()
}

/// A plan run's Started cell, `open` or not, and its tags.
pub fn started_parts(e: &WatchEntry, g: &PlanGroup, cx: &TakesContext) -> (String, String) {
    let run = g.run(e);
    let mark = if shown_open(e, g, cx) { "⏷" } else { "⏵" };
    let mut tags = words::group_tags(run, running(e, g, cx), cx.now_unix);
    // Closed, its takes are hidden: a flagged one shows on the run (#3053,
    // Hugh 186).
    let flagged = g.takes.iter().any(|&i| !e.takes[i].stand_notes.is_empty());
    if flagged && !shown_open(e, g, cx) {
        // First, as on a take (Hugh 186).
        tags = match tags.is_empty() {
            true => super::STAND_FAULT.to_string(),
            false => format!("{} · {tags}", super::STAND_FAULT),
        };
    }
    (format!("{mark} {}", started(e, g)), tags)
}

/// The width, by `text_w`, of the longest word in `e`'s plan names: so
/// much Position needs before Started's tags get room, for a name to
/// wrap only between words; the tags then give way, whole (Walter 202 at
/// 1000, Hugh 186).
pub fn longest_word(e: &WatchEntry, text_w: impl Fn(&str) -> f32) -> f32 {
    (groups(e).map(|g| name(e, &g)))
        .flat_map(|n| n.split_whitespace().map(&text_w).collect::<Vec<_>>())
        .fold(0.0, f32::max)
}

/// `rect` and `widths` with Started `indent` points in from the left.
pub fn indented(rect: egui::Rect, widths: &[f32], indent: f32) -> (egui::Rect, Vec<f32>) {
    let mut w = widths.to_vec();
    w[0] -= indent;
    let mut r = rect;
    r.min.x += indent;
    (r, w)
}

/// A plan run's row: a click picks it and shows its takes, and a click on
/// it picked hides them and drops the pick, except while [`kept_open`]; a
/// double click opens the run as Open does (unless [`run_why`] says why
/// not, #3437). Ctrl, Shift and a right-click are as on a take's row, the
/// run counting as all its takes (#1866).
pub fn plan_row(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    g: &PlanGroup,
    cx: &TakesContext,
    widths: &[f32],
) -> Option<TakeAction> {
    let pal = theme::pal(ui);
    let run = g.run(e);
    let w = ui.available_width();
    let font = egui::FontId::proportional(12.5);
    let mut cells = plan_cells(e, g, cx);
    // The plan's name, whole: wrapped in Position's width when it is
    // longer, the row as tall as it needs (Hugh 166: never cut).
    let name = std::mem::take(&mut cells[1]);
    let name = ui
        .painter()
        .layout(name, font.clone(), pal.text, (widths[1] - 18.0).max(0.0));
    let h = TAKE_ROW_H.max(name.size().y + 10.0);
    let (whole, r) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let rect = egui::Rect::from_min_size(whole.min, Vec2::new(w, TAKE_ROW_H));
    let file = run_file(e, g);
    let marked = file.as_deref().is_some_and(|f| cx.is_picked(f));
    if marked {
        ui.painter().rect_filled(whole, 4.0, pal.control_active);
    } else if r.hovered() {
        ui.painter().rect_filled(whole, 4.0, pal.control_hover);
    }
    let at = egui::pos2(
        whole.left() + 6.0 + widths[0],
        rect.center().y - font.size * 0.5 - 2.0,
    );
    ui.painter_at(whole).galley(at, name, pal.text);
    // Started keeps its date whole first, cut short only when it alone
    // doesn't fit, as a take's.
    let (date, tags) = started_parts(e, g, cx);
    let small = |t: &str| text_width(ui.ctx(), t, 11.0, pal.text);
    let keep = super::stand_fault_room(&tags, small);
    cells[0] = fit_text(ui.ctx(), &date, widths[0] - 18.0 - keep, &font, pal.text);
    draw_cells(
        ui,
        rect,
        &cells,
        widths,
        pal.text,
        Some(pal.text_tertiary),
        &font,
    );
    let date_w = text_width(ui.ctx(), &cells[0], 12.5, pal.text);
    started_tags(ui, rect, date_w, widths[0] - 28.0 - date_w, &tags);
    let names = crate::app::position::names(ui.ctx());
    let r = r.on_hover_text(words::group_hover(run, cx.now_unix, names));
    let mut act = None;
    if let Some(file) = &file {
        r.context_menu(|ui| act = report::several_menu(ui, e, cx).filter(|_| marked));
        if r.secondary_clicked() && !marked {
            return Some(TakeAction::Pick(file.clone()));
        }
        let more = ui.input(|i| i.modifiers.command || i.modifiers.shift);
        if more && r.clicked() {
            return Some(report::click(ui, e, cx, file.clone()));
        }
    }
    if act.is_some() {
        return act;
    }
    let picked = is_picked(e, g, cx) && cx.also.is_empty();
    if r.double_clicked() {
        return run_why(e, g, cx).is_none().then(|| open_run(e, g));
    }
    if !r.clicked() || (picked && kept_open(e, g, cx)) {
        return None;
    }
    let hide = picked && shown_open(e, g, cx);
    Some(TakeAction::ShowPlan {
        run: run.id().to_string(),
        pick: file.filter(|_| !hide),
    })
}

#[cfg(test)]
#[path = "watches_plans_tests.rs"]
mod tests;
