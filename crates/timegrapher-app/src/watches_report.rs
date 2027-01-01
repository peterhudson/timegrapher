//! Save Watch Report in the Watches view's menus (#1866): on one take, on
//! several picked as files are, and on a watch for all its takes. Which
//! takes the rows picked are of is core's
//! ([`timegrapher_core::plan::takes::covered`]).

use super::*;
use timegrapher_core::plan::takes::covered;

/// The takes a report is asked for: their folders, newest first, and how
/// many more were picked and can't be read now.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportOf {
    pub takes: Vec<PathBuf>,
    pub left_out: usize,
}

impl From<PathBuf> for ReportOf {
    fn from(take: PathBuf) -> Self {
        ReportOf {
            takes: vec![take],
            left_out: 0,
        }
    }
}

/// Why Open acts on nothing with several rows picked.
pub(super) const PICK_ONE: &str = "Pick one take to open";

/// Why several of Unsorted's takes are not in one report.
const UNSORTED: &str = "File these takes under a watch first";

/// Ends a take's hover.
pub(super) const PICK_MORE: &str = if cfg!(target_os = "macos") {
    "⌘-click to pick more than one."
} else {
    "Ctrl-click to pick more than one."
};

impl TakesContext<'_> {
    /// Whether the row of `row`, a take's folder or a plan run's file, is
    /// picked.
    pub(super) fn is_picked(&self, row: &Path) -> bool {
        self.picked == Some(row) || self.also.iter().any(|p| p == row)
    }

    /// Whether what is picked in `e` counts as several takes: more rows than
    /// one, or a plan run's.
    pub(super) fn several(&self, e: &WatchEntry) -> bool {
        !self.also.is_empty() || plans::picked_run(e, self).is_some()
    }

    fn rows(&self) -> Vec<PathBuf> {
        let first = self.picked.map(Path::to_path_buf);
        first.into_iter().chain(self.also.iter().cloned()).collect()
    }
}

/// What a click on `row` picks, as in a list of files: it alone; with Ctrl
/// (⌘ on a Mac) it as well, or no more; with Shift every row shown from the
/// last one clicked.
pub(super) fn click(ui: &egui::Ui, e: &WatchEntry, cx: &TakesContext, row: PathBuf) -> TakeAction {
    let keys = ui.input(|i| i.modifiers);
    if keys.shift {
        return TakeAction::PickRows(rows_to(e, cx, &row));
    }
    match keys.command {
        true => TakeAction::PickMore(row),
        false => TakeAction::Pick(row),
    }
}

/// The rows shown from the last one clicked, which comes first, to `row`.
fn rows_to(e: &WatchEntry, cx: &TakesContext, row: &Path) -> Vec<PathBuf> {
    let mut shown: Vec<PathBuf> = Vec::new();
    for r in timegrapher_core::plan::takes::rows(e) {
        match r {
            TakesRow::Take(i) => shown.push(e.take_dir(&e.takes[i])),
            TakesRow::Plan(g) => {
                shown.extend(plans::run_file(e, &g));
                let open = plans::shown_open(e, &g, cx);
                let takes = g.takes.iter().filter(|_| open);
                shown.extend(takes.map(|&i| e.take_dir(&e.takes[i])));
            }
        }
    }
    let at = |p: &Path| shown.iter().position(|s| s == p);
    match (cx.picked.and_then(at), at(row)) {
        (Some(from), Some(to)) if from <= to => shown[from..=to].to_vec(),
        (Some(from), Some(to)) => shown[to..=from].iter().rev().cloned().collect(),
        _ => vec![row.to_path_buf()],
    }
}

/// The menu on several takes picked: one report of them.
pub(super) fn several_menu(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    cx: &TakesContext,
) -> Option<TakeAction> {
    let takes = covered(e, &cx.rows());
    let busy = (cx.writing, cx.keeping.map(|k| k.0));
    let (of, refused) = report_of(e, &takes, busy);
    let refused = (cx.unsorted && takes.len() > 1)
        .then_some(UNSORTED)
        .or(refused);
    takes_item(ui, of, cx.reports, refused)
}

/// The menu on a watch in the list: a report of all its takes. `keeping`,
/// the take whose sound is being removed.
pub fn watch_menu(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    (writing, keeping): (&[Recording], Option<&Path>),
    reports: &[String],
) -> Option<TakeAction> {
    let all: Vec<usize> = (0..e.takes.len()).collect();
    let (of, refused) = report_of(e, &all, (writing, keeping));
    takes_item(ui, of, reports, refused)
}

fn takes_item(
    ui: &mut egui::Ui,
    of: ReportOf,
    reports: &[String],
    refused: Option<&str>,
) -> Option<TakeAction> {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    let report = item(ui, of.takes.len(), reports, refused)?;
    Some(TakeAction::Report(of, report))
}

/// The report on `takes` of `e`'s without those recorded now or whose sound
/// is being removed, and why there is none where that leaves no take.
fn report_of(
    e: &WatchEntry,
    takes: &[usize],
    (writing, keeping): (&[Recording], Option<&Path>),
) -> (ReportOf, Option<&'static str>) {
    let all: Vec<PathBuf> = takes.iter().map(|&i| e.take_dir(&e.takes[i])).collect();
    let n = all.len();
    let recorded = |d: &PathBuf| writing.iter().any(|r| r.take == *d);
    let removing = |d: &PathBuf| keeping == Some(d.as_path());
    let why = match (all.first(), all.iter().any(recorded)) {
        (None, _) => buttons::NO_TAKES,
        (_, true) => crate::take_note::RECORDING,
        _ => REMOVING,
    };
    let takes: Vec<PathBuf> = (all.into_iter())
        .filter(|d| !recorded(d) && !removing(d))
        .collect();
    let refused = takes.is_empty().then_some(why);
    let left_out = n - takes.len();
    (ReportOf { takes, left_out }, refused)
}

/// Save Watch Report… on one take.
pub(super) fn report_item(
    ui: &mut egui::Ui,
    reports: &[String],
    refused: Option<&str>,
) -> Option<String> {
    item(ui, 1, reports, refused)
}

/// Save Watch Report… of `takes` takes where there is one of `reports`, else
/// a list of them; greyed where `refused` says why. The report picked, by
/// name.
fn item(
    ui: &mut egui::Ui,
    takes: usize,
    reports: &[String],
    refused: Option<&str>,
) -> Option<String> {
    let (words, hint) = match takes {
        0 | 1 => (
            "Save Watch Report".to_string(),
            "Save this take as a PDF for the watch's owner",
        ),
        n => (
            format!("Save Watch Report of {n} Takes"),
            "Save these takes as one PDF for the watch's owner",
        ),
    };
    if reports.len() < 2 || refused.is_some() {
        return ui
            .add_enabled(refused.is_none(), egui::Button::new(format!("{words}…")))
            .on_hover_text(hint)
            .on_disabled_hover_text(refused.unwrap_or_default())
            .clicked()
            .then(|| reports.first().cloned().unwrap_or_default());
    }
    let mut picked = None;
    theme::long_submenu(ui, &words, |ui| {
        for name in reports {
            let item = |ui: &mut egui::Ui, name| ui.button(name);
            if theme::menu_name(ui, name, item).clicked() {
                picked = Some(name.clone());
            }
        }
    })
    .on_hover_text(hint);
    picked
}

#[cfg(test)]
#[path = "watches_report_tests.rs"]
mod tests;
