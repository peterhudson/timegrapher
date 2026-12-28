//! The Takes title row's Open and "…", acting on the take picked (Open on
//! a plan run picked too), and why Open is greyed out. Split from `watches.rs` by concern.

use super::*;
use timegrapher_core::plan::run_down::OPEN_RUN_DOWN_HINT;

/// Open's hover on a take, here and in its menu.
pub(super) const OPEN_HINT: &str =
    "Analyse the whole take in a tab of its own; a long take takes a while to read";

/// Why Open has nothing to act on in a watch, or Unsorted, with no takes.
pub const NO_TAKES: &str = "There are no takes here yet";

/// Why the Takes row's Open and "…" are greyed out with no take picked:
/// nothing to pick, or none picked (#2007).
pub(super) fn none_picked(e: &WatchEntry) -> &'static str {
    match e.takes.is_empty() {
        true => NO_TAKES,
        false => "Pick a take first",
    }
}

/// The Takes title row's Open and "…", acting on the picked take: greyed
/// out with none picked, and Open while the take's sound is being removed.
/// On a plan run picked, Open opens it as one run-down
/// ([`plans::run_why`] says why not, `busy` with the station on show) and
/// "…" is greyed out (#3437).
pub fn takes_buttons(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    cx: &TakesContext,
    busy: Option<&str>,
) -> Option<TakeAction> {
    let mut act = None;
    let picked = picked_take(e, cx);
    let r = ui.add_enabled(picked.is_some(), theme::secondary(ui, "…"));
    let r = r
        .on_hover_text("More for the picked take: Show in the folder, Keep Analysis Only…, move it, or delete it")
        .on_disabled_hover_text(none_picked(e));
    if let Some(t) = picked {
        egui::Popup::menu(&r)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                if let Some(a) = take_menu(ui, e, t, cx) {
                    act = Some(a);
                }
            });
    }
    let run = plans::picked_run(e, cx);
    let (why, hint) = match &run {
        Some(g) => (plans::run_why(e, g, cx, busy), OPEN_RUN_DOWN_HINT),
        None => {
            let why = picked.map_or(Some(none_picked(e)), |t| being_removed(&e.take_dir(t), cx));
            (why, OPEN_HINT)
        }
    };
    if ui
        .add_enabled(why.is_none(), theme::secondary(ui, "Open"))
        .on_hover_text(hint)
        .on_disabled_hover_text(why.unwrap_or_default())
        .clicked()
    {
        act = (run.map(|g| plans::open_run(e, &g)))
            .or_else(|| picked.map(|t| TakeAction::Open(e.take_dir(t))));
    }
    act
}
