//! Which takes Save Watch Report is of, and why it is greyed (#1866).

use super::*;
use crate::watches::hover_tests::drawn_after;
use timegrapher_core::library::{Library, Watch, TAKES};

/// A watch with a take for each of `names`, in a folder that goes with it.
struct Lib(PathBuf, WatchEntry);

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn watch(tag: &str, names: &[&str]) -> Lib {
    let root = std::env::temp_dir().join(format!("otg-report-of-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("W")).unwrap();
    for name in names {
        crate::app::plus_menu_tests::a_take(&dir.join(TAKES).join(name));
    }
    lib.scan();
    let e = lib.find("W").unwrap().clone();
    Lib(root, e)
}

const THREE: [&str; 3] = ["2026-12-03 09.00", "2026-12-02 09.00", "2026-12-01 09.00"];

/// The menu on a watch: pressed on `item`, what it does; rested on, its
/// texts.
fn on_watch(
    e: &WatchEntry,
    writing: &[Recording],
    keeping: Option<&Path>,
    item: &str,
) -> (Option<TakeAction>, Vec<String>) {
    let reports = ["Summary".to_string()];
    let menu = |ui: &mut egui::Ui| watch_menu(ui, e, (writing, keeping), &reports);
    (
        drawn_after(menu, item, true).0,
        drawn_after(menu, item, false).1,
    )
}

/// A take being recorded, or whose sound is being removed, is left out of a
/// watch's report and counted as left out; the item's number is the takes in
/// the report. With none left, or no take, it is greyed and says why.
#[test]
fn a_take_that_cant_be_read_now_is_left_out_and_counted() {
    let l = watch("left", &THREE);
    let e = &l.1;
    let dir = |i: usize| e.take_dir(&e.takes[i]);
    let all = [dir(0), dir(1), dir(2)];
    let of = |takes: &[PathBuf], left_out| {
        let takes = takes.to_vec();
        let of = ReportOf { takes, left_out };
        Some(TakeAction::Report(of, "Summary".into()))
    };
    let (act, _) = on_watch(e, &[], None, "Save Watch Report of 3 Takes…");
    assert_eq!(act, of(&all, 0));
    let now = [Recording::on_show(&all[0])];
    let (act, _) = on_watch(e, &now, None, "Save Watch Report of 2 Takes…");
    assert_eq!(act, of(&all[1..], 1));
    let (act, _) = on_watch(e, &now, Some(&all[2]), "Save Watch Report…");
    assert_eq!(act, of(&all[1..2], 2));

    let one = watch("left-one", &THREE[..1]);
    let take = one.1.take_dir(&one.1.takes[0]);
    let now = [Recording::on_show(&take)];
    let none = watch("left-none", &[]);
    for (e, now, keeping, why) in [
        (&one.1, &now[..], None, crate::take_note::RECORDING),
        (&one.1, &[], Some(take.as_path()), REMOVING),
        (&none.1, &[], None, "There are no takes here yet"),
    ] {
        let (act, texts) = on_watch(e, now, keeping, "Save Watch Report…");
        assert_eq!(act, None, "{why}");
        assert!(texts.iter().any(|t| t == why), "{why}: {texts:?}");
    }
}

/// Several of Unsorted's takes are in no one report: they may be of any
/// watches. Under a watch the same picks are offered. Open is greyed in
/// both, and says to pick one.
#[test]
fn several_unsorted_takes_are_filed_under_a_watch_first() {
    let l = watch("unsorted", &THREE);
    let e = &l.1;
    let [first, second] = [0, 1].map(|i| e.take_dir(&e.takes[i]));
    let (readings, also) = (TakeReadings::default(), [second.clone()]);
    let reports = ["Summary".to_string()];
    let item = "Save Watch Report of 2 Takes…";
    for unsorted in [true, false] {
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted,
            picked: Some(&first),
            also: &also,
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &reports,
            now_unix: 0.0,
        };
        // Open is of one take, wherever the several are.
        let buttons = |ui: &mut egui::Ui| takes_buttons(ui, e, &cx);
        assert_eq!(drawn_after(buttons, "Open", true).0, None);
        let (_, texts) = drawn_after(buttons, "Open", false);
        assert!(texts.iter().any(|t| t == PICK_ONE), "{texts:?}");
        let menu = |ui: &mut egui::Ui| several_menu(ui, e, &cx);
        let (act, _) = drawn_after(menu, item, true);
        let (_, texts) = drawn_after(menu, item, false);
        assert_eq!(act.is_none(), unsorted);
        let why = "File these takes under a watch first";
        assert_eq!(texts.iter().any(|t| t == why), unsorted, "{texts:?}");
    }
}
