//! The Watches pane: the watch list, a watch's page and takes, keeping takes into a watch, and the watch form.

use super::*;
use crate::take_readings::poise_rows::{PoiseKey, PoiseMeans, PoiseRow, Reader};
use crate::watches::Recording;
use watches_view::Side;

/// Why a take can't be moved now while the Watches list reads it: its
/// sound is open (Windows refuses to move it).
const READ_FOR_LIST: &str =
    "This take is being read for the Watches list. Wait for its figures, then try again.";

/// Why a take can't be deleted or kept now while it is being saved: the
/// save would put it back (#3663).
const SAVING_INTO: &str = "This take is still being saved. Wait for that, then try again.";

/// Why a take can't be moved, deleted or kept now
/// ([`TimegrapherApp::take_refusal`]).
pub(super) struct Busy {
    /// The refusal, as the status bar gives it.
    pub(super) why: String,
    /// It ends by itself (a save, a read or an analysis), so a move asked for
    /// meanwhile waits for it ([`TimegrapherApp::move_when_read`]);
    /// otherwise only the person ends it.
    pub(super) ends: bool,
}

/// The dialog titled `title` that picks photos to add.
pub(super) fn photos_dialog(title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new().set_title(title).add_filter(
        "Photos",
        &[
            "jpg", "jpeg", "png", "heic", "heif", "tif", "tiff", "JPG", "JPEG", "PNG", "HEIC",
            "HEIF", "TIF", "TIFF",
        ],
    )
}

/// What the list says with no watch in it.
fn no_watches_yet(ui: &mut egui::Ui) {
    let words =
        "No watches yet. New Watch… adds one, and the takes of it you save are kept with it.";
    ui.label(RichText::new(words).color(theme::pal(ui).text_secondary));
}

/// What Keep Analysis Only reads a take from: its sound files, their
/// length in seconds, the companion files, the settings and the shape
/// stretches.
impl TimegrapherApp {
    /// The Watches view: where the sound comes from and what to do with it,
    /// then the watch itself. Before anything is open it stands beside
    /// the ways in, so the microphone and the watch can be set first.
    pub(super) fn watch_pane(&mut self, ui: &mut egui::Ui) {
        let wide = ui.available_width() >= WATCHES_SIDE_BY_SIDE;
        // Another page opens on its takes, this one too once it is back.
        let shown = self.watches_view.shown();
        self.watches_view.side.take_if(|(of, _)| *of != shown);
        // The toolbar, drawn first, goes by this: drawn again at once when
        // it changes.
        if wide != self.watches_view.watches_wide {
            ui.ctx().request_repaint();
        }
        self.watches_view.watches_wide = wide;
        let scroll = |ui: &mut egui::Ui, id: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
            crate::theme::scroll(egui::ScrollArea::vertical())
                .id_salt(id)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Clear of the scroll bar.
                    ui.set_max_width(ui.available_width() - 8.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    add(ui);
                });
        };
        if !wide {
            self.watches_view.details_beside = false;
            self.watches_view.note_beside = false;
            // One at a time: the list, or the watch with ‹ All Watches.
            let one = !self.list_shown()
                && (self.shown_watch().is_some() || self.watches_view.shown().unsorted);
            scroll(ui, "watch pane", &mut |ui| {
                if one {
                    self.watch_side(ui);
                } else {
                    self.watch_list_card(ui);
                }
            });
            return;
        }
        // The list, the watch's details and the picked take's note where
        // they fit, and the takes between them, each scrolling by itself.
        // The note gives way first, and stays away as the details do too.
        let full = ui.available_rect_before_wrap();
        let column = |x: f32, w: f32| {
            egui::Rect::from_min_size(egui::pos2(x, full.top()), Vec2::new(w, full.height()))
        };
        let separator = egui::Stroke::new(1.0_f32, theme::pal(ui).separator);
        let list = column(full.left(), WATCH_LIST_W);
        ui.painter()
            .vline(list.right() + 8.0, full.y_range(), separator);
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            scroll(ui, "watch list", &mut |ui| self.watch_list_card(ui));
        });
        let mut left = list.right() + 17.0;
        let takes_left = left + WATCH_DETAILS_W + 25.0;
        let shown = self.shown_watch().cloned();
        let fits = full.right() - takes_left >= WATCH_TAKES_LEAST;
        let folded = shown.is_some() && !fits;
        let beside = shown.filter(|_| fits);
        self.watches_view.details_beside = beside.is_some();
        if let Some(e) = beside {
            let details = column(left, WATCH_DETAILS_W);
            ui.painter()
                .vline(details.right() + 12.0, full.y_range(), separator);
            ui.scope_builder(egui::UiBuilder::new().max_rect(details), |ui| {
                scroll(ui, "watch details", &mut |ui| {
                    self.watch_header(ui, &e);
                    self.watch_details(ui, &e);
                });
            });
            left = takes_left;
        }
        let room = full.right() - left;
        let beside = (self.open_group())
            .filter(|_| !folded && room >= WATCH_TAKES_LEAST + 25.0 + TAKE_NOTE_LEAST);
        self.watches_view.note_beside = beside.is_some();
        let room = match beside {
            Some(_) => room - 25.0 - TAKE_NOTE_LEAST,
            None => room,
        };
        let side = column(left, room.min(WATCH_SIDE_MAX));
        ui.scope_builder(egui::UiBuilder::new().max_rect(side), |ui| {
            scroll(ui, "watch side", &mut |ui| self.watch_side(ui));
        });
        if let Some(e) = beside {
            ui.painter()
                .vline(side.right() + 12.0, full.y_range(), separator);
            let left = side.right() + 25.0;
            let note = column(left, (full.right() - left).min(TAKE_NOTE_MAX));
            ui.scope_builder(egui::UiBuilder::new().max_rect(note), |ui| {
                scroll(ui, "picked take's note", &mut |ui| {
                    self.take_note_column(ui, &e);
                });
            });
        }
        ui.allocate_rect(full, egui::Sense::hover());
    }

    /// Why a new take can't start from the Watches view: a station holds one take at a time.
    pub(super) fn watches_busy(&self) -> Option<&'static str> {
        (self.running() || self.bench.recording.batch.is_some())
            .then_some("Stop the take on the Bench first.")
    }

    /// The picked watch, or Unsorted Takes: New Take and its takes. Where
    /// its details have no column of their own, its header comes first. Where
    /// they or the picked take's note have none, a choice of those and its
    /// takes does.
    pub(super) fn watch_side(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let why = self.new_take_why();
        let on = self.new_take_on_words();
        if let Some(e) = self.shown_watch().cloned() {
            if !self.watches_view.details_beside {
                self.watch_header(ui, &e);
            }
            match self.side_choice(ui, &e) {
                Side::Details => return self.watch_details(ui, &e),
                Side::Note => return self.take_note_column(ui, &e),
                Side::Takes => {}
            }
            watches::title_row(ui, "New Take", None, |ui| {
                // Why it's greyed; else, with several stations, where it
                // starts (#1862, M9).
                if let Some(words) = why.as_deref().or(on.as_deref()) {
                    ui.label(RichText::new(words).small().color(pal.text_secondary));
                }
            });
            // The position card named by its title at this width.
            let hints = NEW_TAKES
                .map(|(_, _, hint, _)| hint.replace("{card}", self.bench.test.position_card_title));
            let names: Vec<(&str, &str, &str)> = NEW_TAKES
                .iter()
                .zip(&hints)
                .map(|(t, hint)| (t.1, hint.as_str(), t.3))
                .collect();
            // With several stations, the long tests ask which: Power
            // Reserve Test, and Test Plan, which needs the station with
            // the stand (A8).
            let rows = self.station_rows();
            let mut asked = None;
            let mut menu = |i: usize, ui: &mut egui::Ui| {
                asked =
                    asked.or(free_station::station_menu(ui, &rows, NEW_TAKES[i].0).map(|s| (i, s)));
                asked.is_some()
            };
            let asking: Vec<usize> = (NEW_TAKES.iter().enumerate())
                .filter(|(_, t)| free_station::asks_station(t.0))
                .map(|(i, _)| i)
                .filter(|_| self.reserve_asks())
                .collect();
            let ask = (!asking.is_empty()).then_some((
                asking.as_slice(),
                &mut menu as &mut dyn FnMut(usize, &mut egui::Ui) -> bool,
            ));
            let pressed = watches::new_take_tiles(ui, &names, why.as_deref(), ask);
            if let Some((i, s)) = asked {
                self.new_take_on(NEW_TAKES[i].0, Some(s));
            } else if let Some(i) = pressed {
                self.new_take_on(NEW_TAKES[i].0, None);
            }
            self.watch_takes_section(ui, &e);
        } else if let Some(e) = self.open_group() {
            if self.side_choice(ui, &e) == Side::Note {
                return self.take_note_column(ui, &e);
            }
            watches::unsorted_details(ui);
            self.watch_takes_section(ui, &e);
        } else {
            ui.add_space(24.0);
            ui.label(
                RichText::new("Pick a watch in the list to see its takes and start a new one.")
                    .color(pal.text_secondary),
            );
        }
    }

    /// The watch picked in the Watches view, as the library last read it.
    pub(super) fn open_watch(&self) -> Option<&library::WatchEntry> {
        self.watch_entry(self.watches_view.watch_open.as_deref()?)
    }

    /// The watch whose page the Watches view shows: the one picked, or one
    /// only looked at while the Bench listens (#3489).
    fn shown_watch(&self) -> Option<&library::WatchEntry> {
        self.watch_entry(self.watches_view.shown().watch.as_deref()?)
    }

    fn watch_entry(&self, id: &str) -> Option<&library::WatchEntry> {
        match &self.library {
            Ok(Some(l)) => l.watches.iter().find(|e| e.watch.id == id),
            _ => None,
        }
    }

    /// The watch whose page shows, or Unsorted when the pane shows it.
    pub(super) fn open_group(&self) -> Option<library::WatchEntry> {
        match &self.library {
            Ok(Some(l)) if self.watches_view.shown() == watches_view::Picked::UNSORTED => {
                Some(l.unsorted.clone())
            }
            _ => self.shown_watch().cloned(),
        }
    }

    /// Where Save… keeps a take: the `takes/` of the watch picked, or
    /// Unsorted's after Quick Listen or with Unsorted shown, where the
    /// library can be written.
    pub(super) fn watch_takes_dir(&self) -> Option<PathBuf> {
        match &self.library {
            Ok(Some(l)) if l.read_only.is_none() => match self.open_watch() {
                Some(e) => Some(e.dir.join(library::TAKES)),
                None if self.bench.recording.quick_listen || self.watches_view.unsorted_open => {
                    l.unsorted_dir().ok()
                }
                None => None,
            },
            _ => None,
        }
    }

    /// Why the watch picked doesn't take the session's sound as it is
    /// heard: this copy of the app can only read the library. None with no
    /// watch picked, and for a Quick Listen, which says its own.
    pub(super) fn watch_only_read(&self) -> Option<&str> {
        let picked = !self.bench.recording.quick_listen && self.open_watch().is_some();
        match &self.library {
            Ok(Some(l)) if picked => l.read_only.as_deref(),
            _ => None,
        }
    }

    /// The library's watches, or what stands in for them.
    fn watch_list_card(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let shows = self.list_shows().map(str::to_string);
        let mut show_unsorted = false;
        let mut unread = None;
        let writing = self.takes_writing();
        let keeping = (self.benches()).find_map(|b| Some(b.keeping.take_keep.as_ref()?.0.clone()));
        let reports = self.reports.names();
        let mut act = None;
        let picked = match &self.library {
            Ok(Some(l)) => {
                let shown = watches::shown(
                    l,
                    &self.watches_view.watch_search,
                    self.watches_view.watch_sort,
                );
                // Unsorted Takes first, any word about the list under it.
                let tiled = shown.iter().any(|e| !e.photos.is_empty());
                let page = self.watches_view.shown();
                let marked = page.watch.as_deref();
                if watches::unsorted_row(
                    ui,
                    &l.unsorted,
                    tiled,
                    page == watches_view::Picked::UNSORTED,
                    &writing,
                ) {
                    show_unsorted = true;
                }
                if !l.watches.is_empty() && shown.is_empty() {
                    ui.label(
                        RichText::new("No watch matches the search.").color(pal.text_secondary),
                    );
                } else if l.watches.is_empty() && l.unreadable.is_empty() {
                    no_watches_yet(ui);
                }
                let picked = watches::list(
                    ui,
                    &shown,
                    marked,
                    &mut self.watches_view.thumbs,
                    l.fields(),
                    shows.as_deref(),
                    &self.watches_view.watch_search,
                    &writing,
                    |ui, e| {
                        let busy = (&writing[..], keeping.as_deref());
                        act = watches::watch_menu(ui, e, busy, &reports).or(act.take());
                    },
                );
                unread = watches::unread_lines(ui, &l.unreadable);
                // How many the search hid.
                if !self.watches_view.watch_search.trim().is_empty() && !l.watches.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "{} of {} {}",
                            shown.len(),
                            l.watches.len(),
                            if l.watches.len() == 1 {
                                "watch"
                            } else {
                                "watches"
                            }
                        ))
                        .small()
                        .color(pal.text_secondary),
                    );
                }
                if let Some(why) = &l.read_only {
                    ui.label(
                        RichText::new(format!("{why}."))
                            .small()
                            .color(pal.text_secondary),
                    );
                }
                picked
            }
            Ok(None) => {
                no_watches_yet(ui);
                None
            }
            Err(e) => {
                theme::alert_label(
                    ui,
                    theme::Alert::Bad,
                    &format!("Your watches can't be read: {e}"),
                    false,
                );
                None
            }
        };
        if show_unsorted {
            self.unsorted_clicked();
        }
        if let Some(dir) = unread {
            if let Err(e) = reveal(&dir) {
                self.error(format!("Couldn't open {}: {e}", dir.display()));
            }
        }
        if let Some(id) = picked {
            self.list_pick(id);
        }
        self.take_action(act);
    }

    /// The rows picked in `e`'s takes, each a take's folder or a plan run's
    /// file, the last one clicked first. One set by anything but a click in
    /// the list is picked alone.
    pub(super) fn rows_picked(&self, e: &library::WatchEntry) -> Vec<PathBuf> {
        let last = &self.bench.keeping.take_picked;
        let (watch, several) = &self.watches_view.several;
        if *watch != e.watch.id || several.first() != last.as_ref() {
            return last.iter().cloned().collect();
        }
        let there = |p: &&PathBuf| {
            !timegrapher_core::plan::takes::covered(e, std::slice::from_ref(p)).is_empty()
        };
        several.iter().filter(there).cloned().collect()
    }

    /// Pick `rows`, the last one clicked first.
    fn pick_rows(&mut self, rows: Vec<PathBuf>) {
        self.bench.keeping.take_picked = rows.first().cloned();
        let watch = self.watches_view.shown().watch.unwrap_or_default();
        self.watches_view.several = (watch, rows);
    }

    /// A watch picked in the Watches view's list, or just added there.
    /// While the Bench listens, its page shows and the Bench is left as it
    /// is: looking at a watch never files the take in it (#3489), nor a
    /// take stopped and not saved (#3565), nor moves a test
    /// set up for another watch (#3577), nor puts away the take of a tab
    /// of its own, which would go with it (#3454); one from outside the
    /// Watches folder stays through any pick ([`Self::pick_watch`]).
    pub(super) fn list_pick(&mut self, id: String) {
        let own_tab = self.bench.take_only && !self.shown_outside_watches();
        if self.running() || own_tab {
            return (self.watches_view).look_at(watches_view::Picked::watch(id));
        }
        let again = id.clone();
        if self.behind_save(move |a| a.list_pick(again)) {
            return;
        }
        if self.unsaved_held() || self.holds_watchs() {
            return (self.watches_view).look_at(watches_view::Picked::watch(id));
        }
        self.pick_watch(&id);
    }

    /// The picked watch's photos, as a strip.
    pub(super) fn watch_photos(&mut self, ui: &mut egui::Ui, e: &library::WatchEntry) {
        let writable = matches!(&self.library, Ok(Some(l)) if l.read_only.is_none());
        let strip = watches::Strip {
            photos: &e.photos,
            of: "watch",
            refused: (!writable).then_some(watches::ONLY_READS),
            not_copied: &[],
        };
        match watches::photo_strip(ui, &strip, &mut self.watches_view.thumbs) {
            Some(watches::PhotoAction::Delete(photo)) => {
                self.watches_view.take_ask = Some(watches::Ask::DeletePhoto { photo });
            }
            Some(act) => self.show_photo(act),
            None => {}
        }
    }

    /// Open a photo, or its folder, in the computer's own viewer.
    pub(super) fn show_photo(&mut self, act: watches::PhotoAction) {
        match act {
            watches::PhotoAction::Open(p) => {
                if let Err(err) = reveal(&p) {
                    self.error(format!("Couldn't open {}: {err}", p.display()));
                }
            }
            watches::PhotoAction::Show(p) => {
                let dir = p.parent().unwrap_or(&p).to_path_buf();
                if let Err(err) = reveal(&dir) {
                    self.error(format!("Couldn't open {}: {err}", dir.display()));
                }
            }
            watches::PhotoAction::Delete(_) => {}
        }
    }

    /// Add Photos…: copy the photos picked into the open watch's.
    pub(super) fn add_photos(&mut self) {
        let Some(id) = self.shown_watch().map(|e| e.watch.id.clone()) else {
            return;
        };
        let d = photos_dialog("Add Photos of the Watch");
        self.pick(Picker::files(d, move |a, files| {
            a.add_photo_files(&id, &files)
        }));
    }

    /// Copy `files` into the photos of the watch `id`, saying how many.
    fn add_photo_files(&mut self, id: &str, files: &[PathBuf]) {
        let Ok(Some(lib)) = &mut self.library else {
            return;
        };
        match lib.add_photos(id, files) {
            Ok(added) => self.info_msg(format!(
                "Added {}.",
                if added.len() == 1 {
                    "1 photo".to_string()
                } else {
                    format!("{} photos", added.len())
                }
            )),
            Err(e) => self.error(format!("The photos couldn't be added: {e}")),
        }
    }

    /// The watch's takes: the title row with Open and "…", then the table.
    fn watch_takes_section(&mut self, ui: &mut egui::Ui, e: &library::WatchEntry) {
        self.take_add_row(ui, &e.watch.id);
        // Another watch's several go as it is left.
        if self.watches_view.several.0 != e.watch.id {
            let (_, of) = std::mem::take(&mut self.watches_view.several);
            if of.len() > 1 && of.first() == self.bench.keeping.take_picked.as_ref() {
                self.bench.keeping.take_picked = None;
            }
        }
        let (others, writable) = match &self.library {
            Ok(Some(l)) => (
                l.watches
                    .iter()
                    .filter(|w| w.watch.id != e.watch.id)
                    .map(|w| (w.watch.id.clone(), w.watch.name.clone()))
                    .collect(),
                l.read_only.is_none(),
            ),
            _ => (Vec::new(), false),
        };
        self.want_take_readings(e, ui.ctx());
        // Whichever tab it was started from (#4723); of two, this watch's.
        let keeps = || self.benches().filter_map(|b| b.keeping.take_keep.as_ref());
        let here =
            |k: &&(PathBuf, String, AnalysisSave)| e.takes.iter().any(|t| e.take_dir(t) == k.0);
        let keeping = keeps().find(here).or_else(|| keeps().next());
        let keeping = keeping.map(|(t, _, job)| {
            let read = f64::from_bits(job.progress.load(std::sync::atomic::Ordering::Relaxed));
            (
                t.as_path(),
                (read / (2.0 * job.total_s).max(1e-9)).clamp(0.0, 1.0) as f32,
            )
        });
        if keeping.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        let on_show = self.take_on_show();
        let held = self.take_held();
        let writing = self.takes_writing();
        let picked = self.rows_picked(e);
        let now_unix = plan_run::plan_clock();
        let plans_running = self.plans_running(now_unix);
        let reports = self.reports.names();
        let cx = watches::TakesContext {
            others: &others,
            writable,
            keeping,
            unsorted: e.watch.id.is_empty(),
            picked: picked.first().map(PathBuf::as_path),
            also: picked.get(1..).unwrap_or_default(),
            on_show: on_show.as_deref(),
            held: held.as_deref(),
            writing: &writing,
            readings: &self.watches_view.take_readings,
            plans_open: &self.watches_view.plans_open,
            plans_running: &plans_running,
            reports: &reports,
            now_unix,
        };
        let mut act = None;
        watches::title_row(ui, "Takes", Some(e.takes.len()), |ui| {
            act = watches::takes_buttons(ui, e, &cx);
        });
        if let Some(a) = watches::takes_table(ui, e, &cx) {
            act = Some(a);
        }
        self.take_action(act);
    }

    /// Do what was asked of a take in the Watches view's list.
    pub(super) fn take_action(&mut self, act: Option<watches::TakeAction>) {
        match act {
            Some(watches::TakeAction::Pick(dir)) => self.pick_rows(vec![dir]),
            Some(watches::TakeAction::PickMore(row)) => {
                let e = self.open_group();
                let mut rows = e.map_or_else(Vec::new, |e| self.rows_picked(&e));
                match rows.iter().position(|r| *r == row) {
                    Some(i) => drop(rows.remove(i)),
                    None => rows.insert(0, row),
                }
                self.pick_rows(rows);
            }
            Some(watches::TakeAction::PickRows(rows)) => self.pick_rows(rows),
            Some(watches::TakeAction::ShowPlan { run, pick }) => {
                if pick.is_some() {
                    self.watches_view.plans_open.insert(run);
                } else {
                    self.watches_view.plans_open.remove(&run);
                }
                self.pick_rows(pick.into_iter().collect());
            }
            Some(watches::TakeAction::OpenRun { run, pick }) => {
                let found = self.shown_watch().and_then(|e| {
                    let kept = e.plan_runs.iter().find(|r| r.id() == run)?;
                    Some((e.dir.clone(), kept.clone()))
                });
                if let Some((dir, kept)) = found {
                    self.watches_view.plans_open.insert(run);
                    self.open_run(dir, kept);
                    self.bench.keeping.take_picked = pick;
                }
            }
            Some(watches::TakeAction::Open(dir)) => self.open_take_tab(dir),
            Some(watches::TakeAction::Show(dir)) => {
                if let Err(err) = reveal(&dir) {
                    self.error(format!("Couldn't open {}: {err}", dir.display()));
                }
            }
            Some(watches::TakeAction::Report(of, report)) => {
                self.ask_watch_report(of, &report);
            }
            Some(watches::TakeAction::SetWind(take, wind_h)) => self.set_take_wind(&take, wind_h),
            Some(watches::TakeAction::Note(take)) => {
                self.pick_rows(vec![take]);
                let v = &mut self.watches_view;
                v.side = Some((v.shown(), Side::Note));
                v.note_asked = true;
            }
            Some(watches::TakeAction::Delete(take)) => {
                if self.refused_before_asking(&take, false) {
                    return;
                }
                let bytes = folder_size(&take);
                self.watches_view.take_ask = Some(watches::Ask::Delete { take, bytes });
            }
            Some(watches::TakeAction::KeepAnalysis(take)) => {
                if self.refused_before_asking(&take, true) {
                    return;
                }
                let sound = recordings_in(&take)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|f| std::fs::metadata(f).ok())
                    .map(|m| m.len())
                    .sum();
                let bytes = folder_size(&take);
                self.watches_view.take_ask = Some(watches::Ask::Keep { take, bytes, sound });
            }
            Some(watches::TakeAction::MoveTo(take, id)) => self.move_take(&take, &id),
            Some(watches::TakeAction::CancelKeep(take)) => {
                for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
                    b.keeping.take_keep.take_if(|(t, ..)| *t == take);
                }
            }
            None => {}
        }
    }

    /// Whether a change to `take` (`keep`, as in [`Self::take_busy`]) is
    /// refused before the question about it, saying why: it is being
    /// recorded, on any bench, or busy with something else only the person
    /// ends (#2870). What ends by itself may have ended by their answer.
    pub(super) fn refused_before_asking(&mut self, take: &Path, keep: bool) -> bool {
        match self.take_refusal(take, keep) {
            Some(Busy { why, ends: false }) => {
                self.info_msg(why);
                true
            }
            _ => false,
        }
    }

    /// Move a take into another watch (by its id), or back to Unsorted
    /// Takes (an empty id, its entry's): one in Unsorted is filed under
    /// the watch. One being saved, read or analysed moves once that ends
    /// ([`Self::move_when_read`], #3311).
    pub(super) fn move_take(&mut self, take: &Path, id: &str) {
        if let Some(busy) = self.take_refusal(take, false) {
            if busy.ends {
                self.drop_waiting_move(take);
                let waiting = &mut self.watches_view.moves_waiting;
                waiting.push((take.to_path_buf(), id.to_string()));
                return self.info_msg(self.moves_once(take, id, &busy));
            }
            return self.info_msg(busy.why);
        }
        self.drop_waiting_move(take);
        let mut filed = false;
        let mut from = None;
        let moved = match &mut self.library {
            Ok(Some(l)) => {
                filed = l.is_unsorted(take);
                // Filed under the watch its file names already, it leaves none.
                let left = l.watch_left(take).filter(|w| w.watch.id != id);
                from = left.map(|w| w.watch.clone());
                match id.is_empty() {
                    true => l.unfile_take(take),
                    false => l.move_take(take, id),
                }
            }
            _ => Err("There is no Watches folder".into()),
        };
        match moved {
            Ok(to) => {
                self.take_moved(take, &to);
                if id.is_empty() {
                    return self.unfiled(&to, from.as_ref());
                }
                let watch = match &self.library {
                    Ok(Some(l)) => l.watch_of(&to).map(|w| w.watch.clone()),
                    _ => None,
                };
                let mut name = String::new();
                if let Some(w) = watch {
                    let under = library::file_take_under(&to, from.as_ref(), &w, &self.cal.user);
                    // Its row's wind may be the watch's now (#4236).
                    self.scan_library();
                    self.read_moved_everywhere(&to, from.as_ref(), &w, &under);
                    name = w.name;
                    if let Err(e) = under {
                        return self.error(format!(
                            "\"{}\" is in {name} now, but its session file still says what \
                             it was recorded with: {e}",
                            file_name(&to)
                        ));
                    }
                }
                if filed {
                    self.info_msg(format!("Filed \"{}\" under {name}.", file_name(&to)));
                } else {
                    self.info_msg(format!("Moved \"{}\" to {name}.", file_name(&to)));
                }
            }
            Err(err) => self.error(format!("The take couldn't be moved: {err}")),
        }
    }

    /// [`Self::read_moved_again`] on every bench, where the take, moved out
    /// of `from`, is read with something else now: by its file (`written`,
    /// as core's `file_take_under` gives it), or by what the bench holds.
    pub(super) fn read_moved_everywhere(
        &mut self,
        to: &Path,
        from: Option<&library::Watch>,
        w: &library::Watch,
        written: &Result<bool, String>,
    ) {
        let filed = written.is_ok();
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| {
                let holds = a.holds_own_settings(to, filed);
                let back = holds && from.is_some_and(|f| a.let_go_of_watch(to, f));
                if back || *written != Ok(false) {
                    a.read_moved_again(to, w, filed);
                }
                a.moved_test_wind(to);
            });
        }
    }

    /// Whether the bench's take, moved to `to`, is the session's own,
    /// stopped, with something its file lacks, its new settings too where
    /// they couldn't be `filed` in it.
    fn holds_own_settings(&self, to: &Path, filed: bool) -> bool {
        !self.running()
            && self.bench.session.saved_to() == Some(to)
            && (!filed || self.unsaved_s() > 0.0 || self.metadata_unsaved())
    }

    /// What the bench's cards say its take is read with, the beat rate as
    /// set there: none on Auto.
    pub(super) fn settings_now(&self) -> Manifest {
        Manifest {
            bph: self.bench.take.bph,
            ..self.manifest_header()
        }
    }

    /// What the watch `from` set goes from the bench as it goes from the
    /// file of the take at `to`, moved out of it (core's
    /// [`library::let_go_of_watch`], #4360). Whether anything changed.
    fn let_go_of_watch(&mut self, to: &Path, from: &library::Watch) -> bool {
        let Some(r) = self.bench.session.recorder.as_ref() else {
            return false;
        };
        let recorded = r.copy_setup();
        let now = self.settings_now();
        let Some(m) = library::let_go_of_watch(to, &recorded, from, &now, &self.cal.user) else {
            return false;
        };
        if m.calibre != now.calibre {
            self.put_calibre(m.calibre.unwrap_or_default());
            self.bench.take.escapement_set = m.escapement;
        }
        if let (Some(l), Some(known)) = (m.lift, m.lift_known) {
            if (m.lift, m.lift_known) != (now.lift, now.lift_known) {
                self.set_lift(l);
                self.bench.take.lift_context = (l, known);
            }
        }
        if m.bph != now.bph {
            self.put_moved_bph(m.bph);
        }
        true
    }

    /// The bench's take, moved to `to` in the watch `w`, read again with
    /// that watch's settings where the bench shows it: opened, by its folder
    /// or a sound file in it (#4096), or the session's own, stopped (#1978).
    /// On every bench, as each names the new watch (#3663). One holding what
    /// the take lacks, its new settings too where they couldn't be `filed`
    /// in it, keeps that and takes the settings itself, so every later save
    /// writes them (#3669).
    pub(super) fn read_moved_again(&mut self, to: &Path, w: &library::Watch, filed: bool) {
        let opened = self.take_on_show().filter(|t| t.starts_with(to));
        let session = !self.running() && self.bench.session.saved_to() == Some(to);
        if let Some(t) = opened.as_deref().filter(|_| filed && self.marks_unsaved()) {
            self.put_file_settings(t);
            self.read_on_show_again(t);
        } else if self.holds_own_settings(to, filed) {
            self.put_watch_settings(w);
            self.start_stop_read();
        } else if filed && (opened.is_some() || session) {
            self.open_recording(opened.as_deref().unwrap_or(to), false);
        }
    }

    /// What the watch `w` sets, put on the bench as
    /// [`library::file_take_under`] puts it in a take moved there. What the
    /// watch leaves unset is as [`Self::let_go_of_watch`] left it.
    fn put_watch_settings(&mut self, w: &library::Watch) {
        if let Some(c) = w.calibre.clone().filter(|c| !c.is_empty()) {
            self.put_calibre(c);
        }
        if let Some(l) = w.take_lift(&self.cal.user) {
            self.set_lift(l);
            self.bench.take.lift_context = (l, true);
        }
        if let Some(b) = w.take_bph(&self.cal.user) {
            self.put_moved_bph(Some(b));
        }
        self.note_settings();
    }

    /// The beat rate `bph` a move gives the session's take. Without its
    /// sound, its beats stay at the rate they were read at.
    fn put_moved_bph(&mut self, bph: Option<u32>) {
        if self.rate_refused(bph).is_none() && !self.set_live_bph(bph) {
            self.bench.recording.anchor = None;
            self.clear_trends();
        }
    }

    /// The take now at `to`, moved back to Unsorted Takes (#3506): it
    /// names no watch any more, and the next Listen is a Quick Listen.
    /// What the watch it left, `from`, had set in it is gone too (#4268).
    pub(super) fn unfiled(&mut self, to: &Path, from: Option<&library::Watch>) {
        let shown = self.take_on_show().or_else(|| self.take_held());
        if shown.is_some_and(|t| t.starts_with(to)) {
            self.watches_view.quick_defaults = true;
        }
        let name = file_name(to);
        let unnamed = library::unname_take(to, from, &self.cal.user);
        self.read_moved_everywhere(to, from, &library::Watch::new(""), &unnamed);
        match unnamed {
            Ok(_) => self.info_msg(format!("Moved \"{name}\" to Unsorted Takes.")),
            Err(e) => self.error(format!(
                "\"{name}\" is in Unsorted Takes, but still names its watch\n{e}"
            )),
        }
    }

    /// Whether a recording opened from disk is on show: the one test of
    /// it (#2391).
    pub(super) fn opened_recording(&self) -> bool {
        self.bench.recording.input == Input::File && !self.bench.keeping.opened_path.is_empty()
    }

    /// The recording opened, a lone file or a take, when the library can
    /// take it: outside the library by core's one import-path guard
    /// ([`library::not_already_in`], links followed).
    pub(super) fn addable_take(&self) -> Option<PathBuf> {
        if !self.opened_recording() {
            return None;
        }
        let p = PathBuf::from(&self.bench.keeping.opened_path);
        if matches!(&self.library, Ok(Some(l)) if l.read_only.is_some()) {
            return None;
        }
        let root = self.watches_root()?;
        library::not_already_in(&p, &root).is_ok().then_some(p)
    }

    /// Where the Watches folder is: the open library's, else, before the
    /// first watch makes it, the default folder. None where it can't be
    /// read.
    pub(super) fn watches_root(&self) -> Option<PathBuf> {
        match &self.library {
            Ok(Some(l)) => Some(l.root.clone()),
            Ok(None) => self.library_root(),
            Err(_) => None,
        }
    }

    /// Keep what is on show in the watch `id`: the unsaved Quick Listen
    /// take is saved into it, or the recording opened is copied in
    /// (asking for what neither it nor the watch says) and opened whole
    /// from there.
    pub(super) fn keep_into(&mut self, id: &str) {
        if let Some(from) = self.addable_take() {
            // The pane shows the watch it goes into, until a Cancel.
            self.bench.keeping.keep_back = Some(self.watches_view.picked());
            self.watches_view
                .pick(watches_view::Picked::watch(id.to_string()));
            // A take folder with its session file goes in whole, copied
            // or moved.
            let dir = if from.is_dir() {
                from.clone()
            } else {
                from.parent().map(Path::to_path_buf).unwrap_or_default()
            };
            // One part of a take of several opened alone goes in alone,
            // with what is on show.
            let one_of_several = from.is_file() && recordings_in(&dir).is_ok_and(|r| r.len() > 1);
            if !one_of_several && library::is_take_folder(&dir) {
                self.watches_view.take_ask = Some(watches::Ask::Add {
                    from: dir,
                    watch: Some(id.to_string()),
                    keep_original: true,
                });
                return;
            }
            let Some(mut a) = self.open_ask_for(&from) else {
                return self.error(format!(
                    "\"{}\" can't be added to a watch.",
                    file_name(&from)
                ));
            };
            a.add = true;
            a.keeping = true;
            a.watch = Some(id.to_string());
            a.new_watch = false;
            // What is on show is not asked again: its position, its beat
            // rate (set or heard) and its lift angle.
            a.position = a.position.or(Some(self.bench.take.position));
            a.bph = a.bph.or(self.bench.take.bph).or(self.bph_heard());
            a.lift = self.bench.take.lift_deg;
            a.lift_set = true;
            let need = self.open_need(&a);
            if Self::open_asks(&a, need) == OpenNeed::default() {
                self.answer_open_ask(a, need);
            } else {
                self.bench.keeping.open_ask = Some(a);
            }
        } else {
            self.keep_in_watch(id);
        }
    }

    /// Whether the recording being played lies in `dir` (a take, or the
    /// Watches folder): its sound is open, so on Windows `dir` can't be
    /// renamed (#2576, #2644).
    pub(super) fn playing_in(&self, dir: &Path) -> bool {
        self.running() && Path::new(&self.bench.keeping.opened_path).starts_with(dir)
    }

    /// Each take asked to move while it was busy with something that ends
    /// by itself ([`Self::move_take`], #3311), moved once nothing holds
    /// it. Busy then with something only the person can end (recording,
    /// playing, being copied or kept), its move is dropped, and a warning
    /// names it (Hugh 205 on #3312), said after the moves made.
    pub(super) fn move_when_read(&mut self) {
        let mut refused = Vec::new();
        for (take, id) in std::mem::take(&mut self.watches_view.moves_waiting) {
            match self.take_refusal(&take, false) {
                Some(Busy { ends: true, .. }) => {
                    self.watches_view.moves_waiting.push((take, id));
                }
                Some(Busy { why, .. }) => {
                    refused.push(format!(
                        "\"{}\" didn't move to {}. {why}",
                        file_name(&take),
                        self.watch_name(&id)
                    ));
                }
                None => self.move_take(&take, &id),
            }
        }
        if !refused.is_empty() {
            self.error(refused.join(" "));
        }
    }

    /// That `take` moves to the watch of id `id` once `busy` ends.
    fn moves_once(&self, take: &Path, id: &str, busy: &Busy) -> String {
        let ends = match busy.why == SAVING_INTO {
            true => "it is saved",
            false => "its figures are read",
        };
        let watch = self.watch_name(id);
        format!("\"{}\" moves to {watch} once {ends}.", file_name(take))
    }

    /// What the status bar goes on saying of `take`, just saved, while its
    /// filing still waits ([`Self::file_take`]); none when it doesn't.
    pub(super) fn filing_waits(&mut self, take: &Path) -> Option<String> {
        let waiting = &self.watches_view.filings_waiting;
        let id = waiting.iter().find(|(t, _)| t == take)?.1.clone();
        let busy = self.any_bench(|a| a.held_open(take, false))?;
        Some(self.moves_once(take, &id, &busy))
    }

    /// Let go of an earlier ask to move `take`, still waiting: the last one
    /// asked for is made.
    fn drop_waiting_move(&mut self, take: &Path) {
        let v = &mut self.watches_view;
        v.moves_waiting.retain(|(t, _)| t != take);
        v.filings_waiting.retain(|(t, _)| t != take);
    }

    /// File `take`, a bench's own, kept in Unsorted Takes, under the watch
    /// of id `id`, whose settings the bench has already. One being saved or
    /// read, on any bench, is filed once that ends, as
    /// [`Self::move_take`] waits (#4300); one being recorded is filed as it
    /// records.
    pub(super) fn file_take(&mut self, take: &Path, id: &str) {
        self.drop_waiting_move(take);
        if let Some(busy) = self.any_bench(|a| a.held_open(take, false)) {
            let waiting = &mut self.watches_view.filings_waiting;
            waiting.push((take.to_path_buf(), id.to_string()));
            return self.info_msg(self.moves_once(take, id, &busy));
        }
        self.file_take_now(take, id);
    }

    /// [`Self::file_take`], whatever reads the take. Whether it is filed.
    fn file_take_now(&mut self, take: &Path, id: &str) -> bool {
        let Ok(Some(l)) = &mut self.library else {
            return false;
        };
        match l.move_take(take, id) {
            Ok(to) => self.take_moved(take, &to),
            Err(e) => {
                self.error(format!("The take couldn't be filed under its watch: {e}"));
                return false;
            }
        }
        true
    }

    /// File each take whose filing waited ([`Self::file_take`]) and that
    /// nothing holds now; with `quitting`, every one, as what reads them
    /// ends with the app.
    pub(super) fn file_when_read(&mut self, quitting: bool) {
        for (take, id) in std::mem::take(&mut self.watches_view.filings_waiting) {
            if !quitting && self.any_bench(|a| a.held_open(&take, false)).is_some() {
                self.watches_view.filings_waiting.push((take, id));
            } else if self.file_take_now(&take, &id) && !matches!(self.message, Some((_, true))) {
                let watch = self.watch_name(&id);
                self.info_msg(format!("Filed \"{}\" under {watch}.", file_name(&take)));
            }
        }
    }

    /// The name of the watch whose id is `id`, or none; Unsorted Takes
    /// for its empty id.
    fn watch_name(&self, id: &str) -> String {
        if id.is_empty() {
            return "Unsorted Takes".into();
        }
        match &self.library {
            Ok(Some(l)) => l.watches.iter().find(|w| w.watch.id == id),
            _ => None,
        }
        .map(|w| w.watch.name.clone())
        .unwrap_or_default()
    }

    /// Why `take` can't be moved or deleted now (or, with `keep`, kept
    /// as its analysis), if it can't, for any bench
    /// ([`Self::take_refusal`]).
    pub(super) fn take_busy(&mut self, take: &Path, keep: bool) -> Option<String> {
        self.take_refusal(take, keep).map(|b| b.why)
    }

    /// Why `take` can't be moved or deleted now (or, with `keep`, kept
    /// as its analysis), and whether that ends by itself, if it can't,
    /// for any bench ([`Self::bench_take_busy`]): a take recorded on a
    /// bench not on show is as busy (#1862).
    pub(super) fn take_refusal(&mut self, take: &Path, keep: bool) -> Option<Busy> {
        let shown = self.shown_station();
        self.any_bench(|a| a.bench_take_busy(take, keep, shown))
    }

    /// Whether the bench is saving into `take`: a save being written, or
    /// one its Stop has waiting behind that.
    pub(super) fn saving_into(&self, take: &Path) -> bool {
        let k = &self.bench.keeping;
        let saved = self.bench.session.saved_to();
        k.saving.as_ref().is_some_and(|s| s.dest.starts_with(take))
            || !k.after_save.is_empty() && saved.is_some_and(|p| p.starts_with(take))
    }

    /// Why `take` can't be moved or deleted now (or, with `keep`, kept
    /// as its analysis) for the bench, if it can't: it is being recorded,
    /// saved or read, or its analysis is being kept. A stopped session saved
    /// into it is let go of first, by [`Self::answer_take_ask`]. Recorded
    /// on a station other than the one `shown`, it names the station whose
    /// Stop ends it (Hugh 211 on #3441).
    fn bench_take_busy(&self, take: &Path, keep: bool, shown: Option<usize>) -> Option<Busy> {
        let inside = |p: &Path| p.starts_with(take);
        // Only the person ends these: a move waiting for them is dropped.
        let person = |why: String| Some(Busy { why, ends: false });
        if self.running() && self.bench.session.saved_to().is_some_and(inside) {
            return person(match self.shown_station() == shown {
                true => crate::take_note::RECORDING.into(),
                false => format!(
                    "{} is still recording this take. Press Stop there first.",
                    self.station_title(self.bench.station)
                ),
            });
        }
        if self.saving_into(take) {
            return self.held_open(take, keep);
        }
        if self.playing_in(take) {
            return person("This take is being played. Press Stop first.".into());
        }
        if self
            .bench
            .keeping
            .take_add
            .as_ref()
            .is_some_and(|a| a.from().starts_with(take))
        {
            return person(self.adding_already());
        }
        if self
            .bench
            .keeping
            .take_keep
            .as_ref()
            .is_some_and(|(t, ..)| t == take)
        {
            return person(
                "This take's sound is already being removed. Wait for it to finish, or press \
                 Cancel."
                    .into(),
            );
        }
        self.held_open(take, keep)
    }

    /// Why the bench has files in `take` open now, if it has: a save into
    /// it, or a reading of it (its analysis as opened aside, with `keep`).
    /// These end by themselves, so a move or a filing waits for them:
    /// Windows refuses to move the folder until then.
    pub(super) fn held_open(&self, take: &Path, keep: bool) -> Option<Busy> {
        let ends = |why: String| Some(Busy { why, ends: true });
        if self.saving_into(take) {
            return ends(SAVING_INTO.into());
        }
        if self
            .bench
            .keeping
            .positions_json
            .as_ref()
            .is_some_and(|save| save.holds_take(take))
        {
            return ends("This take is being read to save JSON. Wait for it to finish.".into());
        }
        if self.watches_view.take_readings.being_read(take) {
            return ends(READ_FOR_LIST.into());
        }
        if self.report_reading_under(take) {
            return ends(super::watch_reports::READ_FOR_REPORT.into());
        }
        if self.results_reading_under(take) {
            return ends(
                "This take is being read for the Positions Test. Wait for it to finish, then \
                 try again."
                    .into(),
            );
        }
        if self.poise_reading_under(take) {
            return ends(
                "This take is being read for the Dynamic Poise test. Wait for it to finish, then \
                 try again."
                    .into(),
            );
        }
        if self.stop_reading_under(take) {
            return ends(
                "This take is still being analysed. Wait for it to finish, then try again.".into(),
            );
        }
        if self.run_down_reading_under(take) {
            return ends(super::run_down_view::RUN_DOWN_READING.into());
        }
        if !keep
            && self.bench.recording.batch.is_some()
            && Path::new(&self.bench.keeping.opened_path).starts_with(take)
        {
            return ends(
                "This take is still being analysed. Wait for it to finish, or press Cancel.".into(),
            );
        }
        None
    }

    /// A take moved: the recording opened from it follows, and so does
    /// Save Again.
    pub(super) fn take_moved(&mut self, from: &Path, to: &Path) {
        self.report.paths_moved(from, to);
        self.kept_take_moved(from, to);
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| a.bench_take_moved(from, to));
        }
    }

    /// The bench's part of [`Self::take_moved`], for every bench (Felix 35
    /// on #3040): its paths follow, and the watch its take is of.
    fn bench_take_moved(&mut self, from: &Path, to: &Path) {
        // The take on show: opened, or the one the session saved (a Quick
        // Listen kept, then filed: #1978).
        let saved_here = self
            .bench
            .session
            .saved_to()
            .is_some_and(|s| s.starts_with(from));
        let opened = Path::new(&self.bench.keeping.opened_path).starts_with(from) || saved_here;
        self.bench_paths_moved(from, to);
        if opened {
            // The take on show is the watch's it went to now: the Bench's
            // card and the status line name that one (#1280), or none in
            // Unsorted Takes (#3506).
            let went = match &self.library {
                Ok(Some(l)) => l
                    .watch_of(to)
                    .map(|e| {
                        let p = watches_view::Picked::watch(e.watch.id.clone());
                        (p, e.watch.name.clone())
                    })
                    .or_else(|| {
                        (l.is_unsorted(to)).then(|| (watches_view::Picked::UNSORTED, String::new()))
                    }),
                _ => None,
            };
            if let Some((p, name)) = went {
                if saved_here {
                    // What is picked and not saved yet, a beat rate too, is
                    // noted before the take is another watch's.
                    self.note_settings();
                    self.wind_left(from, to);
                }
                match p.watch.clone() {
                    Some(id) => self.pick_with_wind(&id),
                    None => self.watches_view.pick(p),
                }
                // The take as saved names that watch now (#3043).
                if saved_here {
                    self.bench.session.watch_moved(&name);
                }
                self.bench.take.watch = name;
            }
        }
    }

    /// A folder moved, from `from` to `to`: a take, or the whole Watches
    /// folder (#1646). Every path inside it follows: the take saved into
    /// it and its next Save Again, every save noted, the recording opened
    /// and the path typed, Power Reserve results waiting to be written, and the sound Report a Problem reads (#2764).
    pub(super) fn paths_moved(&mut self, from: &Path, to: &Path) {
        self.report.paths_moved(from, to);
        self.kept_take_moved(from, to);
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| a.bench_paths_moved(from, to));
        }
    }

    /// The bench's part of [`Self::paths_moved`], for every bench, a
    /// stopped one not on show too (Felix 35 on #3040).
    fn bench_paths_moved(&mut self, from: &Path, to: &Path) {
        let saved = self.bench.session.saved_to().map(Path::to_path_buf);
        if let Some((take, rest)) = saved
            .as_ref()
            .and_then(|t| Some((t, t.strip_prefix(from).ok()?)))
        {
            // Its next save goes into the take where it is now.
            let now = to.join(rest);
            if let Some(r) = self.bench.session.recorder.as_mut() {
                r.copy_moved(take, &now);
            }
        }
        self.bench.session.saved_moved(from, to);
        self.note_moved(from, to);
        if let Ok(rest) = Path::new(&self.bench.keeping.opened_path).strip_prefix(from) {
            self.bench.keeping.opened_path = to.join(rest).display().to_string();
        }
        if let Ok(rest) = Path::new(self.bench.recording.file_path.trim()).strip_prefix(from) {
            self.bench.recording.file_path = to.join(rest).display().to_string();
            // The Tick Tock Profile's and the Scope's sound, being read
            // from where the recording was, or read from there: read again
            // from where it is now, so a read the move cut short isn't
            // kept as no sound (Walter 262 on #3312).
            let r = &mut self.bench.results;
            (r.sound_job, r.sound_at, r.scope_job, r.scope_audio) = (None, None, None, None);
        }
        // Power Reserve results waiting to be written go into their take
        // where it is now, tried at once: opened again there, the take
        // reads them (#3508).
        let moved = |p: &PathBuf| Some(to.join(p.strip_prefix(from).ok()?));
        if let Some(t) = self.bench.test.reserve.as_mut() {
            if let Some(p) = t.saved.as_ref().and_then(moved) {
                t.saved = Some(p);
            }
            if let Some(p) = t.unwritten.as_ref().and_then(|(p, _)| moved(p)) {
                self.write_reserve_into(p);
            }
        }
        // A plan running notes its steps where its watch is now (Felix 46
        // on #3095).
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.moved(from, to);
        }
    }

    /// The question about a take, while it is open, and what follows a yes.
    pub(super) fn take_ask_dialog(&mut self, ctx: &egui::Context) {
        let Some(ask) = self.watches_view.take_ask.as_mut() else {
            return;
        };
        let watches: Vec<(String, String)> = match &self.library {
            Ok(Some(l)) => l
                .watches
                .iter()
                .map(|w| (w.watch.id.clone(), w.watch.name.clone()))
                .collect(),
            _ => Vec::new(),
        };
        match watches::ask_dialog(ctx, ask, &watches) {
            Some(true) => {
                if let Some(ask) = self.watches_view.take_ask.take() {
                    self.answer_take_ask(ask);
                }
            }
            Some(false) => {
                self.watches_view.take_ask = None;
                self.keep_cancelled();
            }
            None => {}
        }
    }

    /// Keep in a Watch…'s question cancelled: the watch picked before it
    /// is picked again.
    pub(super) fn keep_cancelled(&mut self) {
        if let Some(p) = self.bench.keeping.keep_back.take() {
            self.pick_answered(p);
        }
    }

    pub(super) fn answer_take_ask(&mut self, ask: watches::Ask) {
        self.bench.keeping.keep_back = None;
        let busy = match &ask {
            watches::Ask::Delete { take, .. } => self.take_busy(take, false),
            watches::Ask::DeletePhoto { .. } | watches::Ask::DeleteTakePhoto { .. } => None,
            watches::Ask::Keep { take, .. } => self.take_busy(take, true),
            watches::Ask::Add {
                from,
                keep_original,
                ..
            } => (!keep_original)
                .then(|| self.take_busy(from, false))
                .flatten(),
        };
        if let Some(why) = busy {
            return self.info_msg(why);
        }
        if matches!(&ask, watches::Ask::Keep { take, .. } if self.saves_first(take)) {
            self.watches_view.keep_waiting = Some(ask);
            return;
        }
        // The session just saved into the take, stopped, lets go of it:
        // nothing more is saved there, and what is on show goes. Not before
        // a refusal, which changes nothing (#3663).
        let changed = match &ask {
            watches::Ask::Delete { take, .. } | watches::Ask::Keep { take, .. } => Some(take),
            _ => None,
        };
        // Every bench's, a stopped one not on show too (Felix 35 on #3040).
        for i in 0..self.bench_count() {
            self.with_bench(i, |a| {
                let saved_into = changed.is_some_and(|take| {
                    a.bench
                        .session
                        .saved_to()
                        .is_some_and(|p| p.starts_with(take))
                });
                if saved_into && !a.running() {
                    a.may_let_go();
                    a.new_session();
                }
            });
        }
        if let watches::Ask::DeleteTakePhoto { photo } = &ask {
            return self.delete_note_photo(photo);
        }
        let Ok(Some(lib)) = &mut self.library else {
            return self.error("There is no Watches folder.".into());
        };
        match ask {
            watches::Ask::Delete { take, .. } => match lib.delete_take(&take) {
                Ok(()) => {
                    // A take on show that is deleted leaves the window
                    // empty, as at the start, rather than showing sound
                    // that is gone: set for the next take of the watch
                    // picked, as Listen sets it (#1981).
                    if !self.running()
                        && Path::new(&self.bench.keeping.opened_path).starts_with(&take)
                    {
                        self.take_setup();
                    }
                    self.note_deleted(&take);
                    self.info_msg(format!("Deleted \"{}\".", file_name(&take)))
                }
                Err(e) => self.error(format!("The take couldn't be deleted: {e}")),
            },
            watches::Ask::Keep { take, .. } => self.start_take_keep(take),
            watches::Ask::DeletePhoto { photo } => match lib.delete_photo(&photo) {
                Ok(()) => {
                    self.watches_view.thumbs.forget(&photo);
                    self.info_msg(format!("Deleted \"{}\".", file_name(&photo)));
                }
                Err(e) => self.error(format!("The photo couldn't be deleted: {e}")),
            },
            watches::Ask::Add {
                from,
                watch: Some(id),
                keep_original,
            } => self.start_take_add(from, id, keep_original),
            watches::Ask::Add { watch: None, .. } | watches::Ask::DeleteTakePhoto { .. } => {}
        }
        // A take deleted, or some of it.
        self.look_at_their_takes();
    }

    /// Whether the bench's stopped session, saved into `take`, holds what
    /// the take lacks: a changed lift angle, or sound a failed save left
    /// out.
    pub(super) fn holds_unsaved(&self, take: &Path) -> bool {
        let into = (self.bench.session.saved_to()).is_some_and(|p| p.starts_with(take));
        into && !self.running() && (self.unsaved_s() > 0.0 || self.metadata_unsaved())
    }

    /// Whether some bench holds what `take` lacks, now being saved into it:
    /// before its analysis is kept and the session lets go of it (#3983).
    pub(super) fn saves_first(&mut self, take: &Path) -> bool {
        self.any_bench(|a| {
            a.holds_unsaved(take).then(|| {
                a.info_msg(take_io::GOES_AHEAD.into());
                a.save_again();
            })
        })
        .is_some()
    }

    /// Go on with the Keep Analysis Only that waits for what its take
    /// lacked, once that is saved; the window carries on meanwhile. Where
    /// it couldn't be saved, which says why, the take stays as it is
    /// (#3983).
    pub(super) fn keep_when_saved(&mut self) {
        let Some(watches::Ask::Keep { take, .. }) = &self.watches_view.keep_waiting else {
            return;
        };
        let take = take.clone();
        let saving = |a: &mut Self| a.saving_into(&take).then_some(());
        if self.any_bench(saving).is_some() {
            return;
        }
        let ask = self.watches_view.keep_waiting.take();
        let lacks = |a: &mut Self| a.holds_unsaved(&take).then_some(());
        if self.any_bench(lacks).is_none() {
            ask.into_iter().for_each(|ask| self.answer_take_ask(ask));
        }
    }

    /// How Keep Analysis Only reads a take with session file `m`: as core
    /// reads any take, its session file's beat rate, lift and escape teeth,
    /// else its calibre's, and whether that lift was supplied (#685, #1324).
    /// Core's [`timegrapher_core::analysis_take::plan_keep`] reads it so;
    /// the tests ask it here.
    #[cfg(test)]
    pub(super) fn keep_config(&self, m: &Manifest) -> timegrapher_core::stream::StreamConfig {
        timegrapher_core::analysis_take::keep_settings(m, &self.cal.user)
    }

    /// Read a saved take's sound again for its analysis, in the
    /// background, writing it beside the take; [`Self::poll_take_keep`]
    /// then puts it in the take's place. Only a take whose session file
    /// names the whole folder in each entry, as the app's own takes do.
    pub(super) fn start_take_keep(&mut self, take: PathBuf) {
        if self.bench.keeping.take_keep.is_some() || self.moving_refuses(&take) {
            return;
        }
        self.notes_try();
        let plan = match timegrapher_core::analysis_take::plan_keep(&take, &self.cal.user) {
            Ok(p) => p,
            Err(e) => {
                return self.error(format!(
                    "The sound couldn't be removed from this take, so nothing was changed: {e}"
                ))
            }
        };
        let (total_s, stamp) = (plan.total_s, plan.stamp.clone());
        let software = report::software();
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (p2, c2) = (progress.clone(), cancel.clone());
        let at = take.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                timegrapher_core::analysis_take::write_kept(&at, &plan, software, |s| {
                    p2.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed);
                    if c2.load(std::sync::atomic::Ordering::Relaxed) {
                        std::panic::resume_unwind(Box::new(Cancelled));
                    }
                })
            }));
            match r {
                Ok(r) => {
                    if let Err(std::sync::mpsc::SendError(Ok(dir))) = tx.send(r) {
                        let _ = std::fs::remove_dir_all(dir);
                    }
                }
                Err(e) if e.is::<Cancelled>() => {}
                Err(e) => std::panic::resume_unwind(e),
            }
        });
        self.bench.keeping.take_keep = Some((
            take,
            stamp,
            AnalysisSave {
                rx,
                progress,
                cancel,
                total_s,
            },
        ));
    }

    /// The watch the take is of, as the Calibre card's title and the
    /// status bar name it: the one open in Watches, else the one the take
    /// names itself (its session file's), which isn't in Watches (false);
    /// none for No Watch. A take opened from outside the Watches folder
    /// keeps the name it gives over a watch picked since (#3049).
    pub(super) fn named_watch(&self) -> Option<(String, bool)> {
        let (name, id) = self.named_watch_on(&self.bench)?;
        Some((name, id.is_some()))
    }

    /// [`Self::named_watch`] for bench `b`, on show or not: the watch's name
    /// and, for one in Watches, its id.
    pub(super) fn named_watch_on(&self, b: &bench::Bench) -> Option<(String, Option<String>)> {
        // As a session file wrote it, spaces at the ends dropped.
        let own = Some(b.take.watch.trim())
            .filter(|n| !n.is_empty())
            .map(|n| (n.to_string(), None));
        let picked = match std::ptr::eq(b, &self.bench) {
            true => &self.watches_view.watch_open,
            false => &b.picked.watch,
        };
        let open = picked
            .as_deref()
            .and_then(|id| self.watch_entry(id))
            .filter(|e| !e.watch.name.is_empty())
            .map(|e| (e.watch.name.clone(), Some(e.watch.id.clone())));
        match own.is_some() && open.is_some() && self.outside_watches(b) {
            true => own,
            false => open.or(own),
        }
    }

    /// The kept analysis, once written, put in its take's place.
    pub(super) fn poll_take_keep(&mut self) {
        let Some((.., job)) = &self.bench.keeping.take_keep else {
            return;
        };
        let done = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it stopped part way".into()),
        };
        // Its outcome taken, the job has nothing left to clean up.
        let Some((take, stamp, _)) = self.bench.keeping.take_keep.take() else {
            return;
        };
        let before = folder_size(&take);
        let placed = match (done, &mut self.library) {
            (Ok(kept), Ok(Some(l))) => l.put_kept(&take, &kept, &stamp),
            (Ok(kept), _) => {
                let _ = std::fs::remove_dir_all(&kept);
                Err("the Watches folder is no longer open".into())
            }
            (Err(e), _) => Err(e),
        };
        self.look_at_their_takes();
        match placed {
            Ok(None) => self.info_msg(format!(
                "Removed the sound from \"{}\" and kept its analysis. It now uses {} \
                 (was {}).",
                file_name(&take),
                size_text(folder_size(&take)),
                size_text(before)
            )),
            Ok(Some(why)) => self.error(why),
            Err(e) => self.error(format!(
                "The sound couldn't be removed from this take, so it still has its sound: {e}"
            )),
        }
    }

    /// Pick a watch: the pane shows it, and a new take starts with its
    /// name, calibre, lift angle and beat rate. Refused while listening,
    /// since the readings so far are of the watch already set.
    pub(super) fn pick_watch(&mut self, id: &str) {
        if self.pick_refused("another watch") {
            return;
        }
        // A take on show from another watch or Unsorted Takes is put away,
        // as Unsorted Takes and the Watch line do: the Bench's card and the
        // status line name the watch picked, so never over a take that
        // is another's (#1303). With marks not yet saved, they are asked
        // about first, as the Watch line asks, and until then the card
        // still names the take's own watch (Hugh). A recording opened from
        // outside the Watches folder stays, as it was measured, to be kept
        // in the watch picked (#1966). A take heard here and stopped is
        // the one its session saved into: it is on show as much as a
        // take opened (#3104). So is one whose read failed: the next beat
        // rate brings it back (#4061).
        let shown = (self.take_on_show().or_else(|| self.take_held()))
            .or_else(|| self.bench.take_not_read());
        let elsewhere = shown.is_some_and(|t| {
            let of = match &self.library {
                Ok(Some(l)) => l.owner_of(&t).map(|e| e.watch.id.clone()),
                _ => None,
            };
            of.as_deref() != Some(id) && !self.shown_outside_watches()
        });
        if elsewhere && self.needs_save_confirmation() {
            self.confirm = Some(Confirm::PickWatch(Some(id.to_string())));
            return;
        }
        self.pick_with_wind(id);
        self.forget_quick_wind();
        // The watch picked shows, not the list left over from before.
        self.watches_view.list_for = None;
        self.watches_view.quick_defaults = false;
        let Some(w) = self.open_watch().map(|e| e.watch.clone()) else {
            self.watches_view.watch_open = None;
            return;
        };
        if elsewhere {
            self.new_session();
        }
        // Readings on show keep the settings they were measured with; the
        // watch's apply to its next take.
        if self.bench.recording.live.is_some() {
            return;
        }
        self.bench.recording.quick_listen = false;
        self.apply_watch(&w);
    }

    /// Whether the take on show is a recording opened from outside the
    /// Watches folder: in no watch and not in Unsorted Takes. Picking or
    /// adding a watch leaves it as it was measured (#1966).
    pub(super) fn shown_outside_watches(&self) -> bool {
        self.outside_watches(&self.bench)
    }

    /// [`Self::shown_outside_watches`] for bench `b`, on show or not.
    fn outside_watches(&self, b: &bench::Bench) -> bool {
        let Some(t) = b.take_on_show() else {
            return false;
        };
        match &self.library {
            Ok(Some(l)) => l.owner_of(&t).is_none(),
            _ => true,
        }
    }

    /// Whether the pane shows the list over what is picked.
    pub(super) fn list_shown(&self) -> bool {
        self.watches_view
            .list_for
            .as_ref()
            .is_some_and(|p| *p == self.watches_view.shown())
    }

    /// Whether picking `what` is refused, while listening: the readings
    /// so far are of the watch already set, and the status bar says so.
    /// Once a pick goes through, that refusal no longer stands (Walter).
    fn pick_refused(&mut self, what: &str) -> bool {
        let refusal = |what: &str| format!("Stop listening before picking {what}.");
        if self.running() {
            self.info_msg(refusal(what));
            return true;
        }
        let stale = ["another watch", "Unsorted Takes"].map(refusal);
        if self
            .message
            .as_ref()
            .is_some_and(|(m, _)| stale.contains(m))
            || self.says_taken()
        {
            self.message = None;
        }
        false
    }

    /// Unsorted Takes: Quick Listen again, with no watch, its takes on
    /// show and the settings back to the defaults: no calibre, the
    /// default lift angle and the beat rate found from the beats.
    pub(super) fn pick_unsorted(&mut self) {
        if self.pick_refused("Unsorted Takes") {
            return;
        }
        // A take whose read failed goes, asked about first where its marks
        // aren't saved: the next beat rate would read it again with Quick
        // Listen's settings (#4061).
        if self.bench.take_not_read().is_some() {
            if self.needs_save_confirmation() {
                self.confirm = Some(Confirm::PickWatch(None));
                return;
            }
            self.new_session();
        }
        // A watch's take on show, all of it saved, is put away: Unsorted
        // Takes starts again from Quick Listen's settings.
        let watch_take = self.watches_view.watch_open.is_some()
            && self.bench.recording.live.is_some()
            && !self.needs_save_confirmation()
            && self.bench.session.unsaved_s() < 0.5;
        self.watches_view.pick(watches_view::Picked::UNSORTED);
        // Its takes show, not the list left over from before.
        self.watches_view.list_for = None;
        self.bench.recording.quick_listen = false;
        if watch_take {
            self.new_session();
        }
        // Other readings on show keep the settings they were measured with.
        if self.bench.recording.live.is_some() {
            self.watches_view.quick_defaults = true;
        } else {
            self.quick_listen_defaults();
        }
    }

    /// A beat rate picked, or Auto. A take on show is read again at it,
    /// with the settings and masks as they are now, since its readings
    /// were worked out at the old one; one opening is read at it anyway. One
    /// whose last read failed is read again too (#4061).
    pub(super) fn change_bph(&mut self, bph: Option<u32>) {
        self.bph_changed(bph);
    }

    /// [`Self::change_bph`]: false, saying so and changing nothing, where
    /// the take's sound can't be read now (#4331).
    pub(super) fn bph_changed(&mut self, bph: Option<u32>) -> bool {
        if let Some(why) = self.rate_refused(bph) {
            self.info_msg(why.into());
            return true;
        }
        let rereads =
            !self.running() && !self.bench.recording.opening && self.rate_kept().is_none();
        let shown = rereads
            .then(|| self.take_on_show().or_else(|| self.take_to_read_again()))
            .flatten();
        let unread = match &shown {
            Some(take) => self.sound_unread("beat rate", take),
            None => !self.bench.recording.opening && self.stopped_unread(bph),
        };
        if unread {
            return false;
        }
        self.bench.take.auto_picked = bph.is_none();
        if !self.set_live_bph(bph) || shown.is_some() {
            self.bench.recording.anchor = None;
            self.clear_trends();
        }
        if let Some(take) = shown {
            self.read_on_show_again(&take);
        }
        true
    }

    /// The take on show, `take`, read again with the settings on show
    /// now, its positions and masks kept: for a new beat rate, or a new
    /// escapement (#2600).
    pub(super) fn read_on_show_again(&mut self, take: &Path) {
        let masked = self.bench.take.masked.clone();
        let was = self.bench.take.carried_positions.clone();
        // Still opening, or its read failed, it has none yet: the reading
        // takes its file's.
        let none_yet = self.bench.recording.batch.is_some() || self.bench.take_not_read().is_some();
        if was.is_some() || !none_yet {
            self.bench.take.carried_positions = Some((
                self.positions_now(),
                self.bench.take.opened_positions.clone(),
                self.settle_reset_now(),
            ));
        }
        self.bench.take.reread_with = Some(self.watch_setup());
        if !self.analyse_whole(take, None) {
            self.bench.take.carried_positions = was;
        }
        self.bench.take.reread_with = None;
        self.put_masked(masked);
    }

    /// Set the beat rate, and the live analysis's; true when the beats heard
    /// so far stand, being read at that rate already (such as a calibre's
    /// 28800 after Auto found 28800, or Auto where Auto found the rate, as
    /// core's `set_bph` says), so the strip and trends keep all heard so far.
    /// Beats back from before a rate tried meanwhile are not those on show.
    fn set_live_bph(&mut self, bph: Option<u32>) -> bool {
        self.put_bph(bph);
        let Some(l) = self.bench.recording.live.as_mut() else {
            return false;
        };
        let was = l.bph();
        let stands = l.set_bph(bph) && (was.is_none() || l.bph() == was);
        self.reread_finished_test();
        stands
    }

    /// Quick Listen's settings: no watch, no calibre, the default lift
    /// angle and the beat rate found from the beats.
    fn quick_listen_defaults(&mut self) {
        self.watches_view.quick_defaults = false;
        self.bench.take.watch.clear();
        self.put_calibre(String::new());
        if self.bench.take.lift_deg != DEFAULT_LIFT_DEG {
            self.set_lift(DEFAULT_LIFT_DEG);
        }
        self.bench.take.lift_context = (DEFAULT_LIFT_DEG, false);
        if self.bench.take.bph.is_some() && !self.set_live_bph(None) {
            self.bench.recording.anchor = None;
            self.clear_trends();
        }
        self.note_settings();
    }

    /// The watch `w` was changed: a take of it not yet started follows its
    /// new details, a test waiting for Start Test on another tab too
    /// (#4201). One heard or opened keeps its own.
    pub(super) fn watch_changed(&mut self, w: &library::Watch) {
        self.any_bench(|a| {
            if a.watches_view.watch_open.as_ref() == Some(&w.id)
                && a.bench.recording.live.is_none()
                && a.bench.recording.batch.is_none()
                && a.bench.take_not_read().is_none()
            {
                a.apply_watch(w);
            }
            None::<()>
        });
    }

    /// A watch's details as this take's settings.
    pub(super) fn apply_watch(&mut self, w: &library::Watch) {
        self.bench.take.watch = w.name.clone();
        match w.calibre.clone().filter(|c| !c.is_empty()) {
            Some(c) => self.set_calibre(c),
            // Not the calibre of the watch picked before.
            None => self.put_calibre(String::new()),
        }
        // The calibre's lift angle and beat rate, else the watch's own,
        // else 52° and Auto: nothing kept from the watch picked before.
        let lift = self.cal.lift(&self.bench.take.calibre).or(w.lift);
        let l = lift.unwrap_or(DEFAULT_LIFT_DEG);
        if l != self.bench.take.lift_deg {
            self.set_lift(l);
        }
        self.bench.take.lift_context = (l, lift.is_some());
        let bph = self.cal.bph(&self.bench.take.calibre).or(w.beat_rate());
        if bph != self.bench.take.bph && !self.set_live_bph(bph) {
            self.bench.recording.anchor = None;
            self.clear_trends();
        }
        self.note_settings();
    }

    /// In a narrow window, one at a time: a watch or Unsorted Takes shown
    /// has only the way back to the list in its toolbar. Whether it did.
    fn watches_back(&mut self, ui: &mut egui::Ui) -> bool {
        if self.watches_view.watches_wide || self.list_shown() {
            return false;
        }
        let page = self.watches_view.shown();
        if page == watches_view::Picked::UNSORTED {
            theme::keep_next(ui);
            if theme::tool_word_button(
                ui,
                Icon::Back,
                "All Watches",
                "Back to the list of watches, Unsorted Takes marked",
                false,
                None,
            ) {
                self.watches_view.list_for = Some(watches_view::Picked::UNSORTED);
            }
            return true;
        } else if self.shown_watch().is_some() {
            // Only looked at, Listen doesn't take it (#3489).
            let hint = match self.watches_view.is_picked(&page) {
                true => {
                    "Back to the list of watches, this one marked, the search kept: Listen \
                     and the tests still take it until another row is picked"
                }
                false => "Back to the list of watches, this one marked, the search kept",
            };
            theme::keep_next(ui);
            if theme::tool_word_button(ui, Icon::Back, "All Watches", hint, false, None) {
                self.watches_view.list_for = Some(page);
            }
            return true;
        }
        false
    }

    /// The Watches view's toolbar: the list's search, order and New
    /// Watch…, or, with a watch picked, the way back and Edit….
    pub(super) fn watches_tools(&mut self, ui: &mut egui::Ui) {
        // One at a time in a narrow window: the watch shown has only the
        // way back to the list.
        if self.watches_back(ui) {
            return;
        }
        // The pane's main action first, in words, and never folded: the
        // empty list names it.
        let writable = !matches!(&self.library, Ok(Some(l)) if l.read_only.is_some())
            && self.library_root().is_some();
        theme::keep_next(ui);
        if theme::tool_word_button(
            ui,
            Icon::NewWatch,
            "New Watch…",
            "Add a watch: only its name is needed",
            false,
            (!writable).then_some(
                "This copy of the app can only read your watches, or there is no folder for them",
            ),
        ) {
            self.open_new_watch_form();
        }
        theme::bar_gap(ui);
        // The search stays in the row too: Sort folds first.
        theme::keep_next(ui);
        theme::tool_search(
            ui,
            "Show the watches whose name, calibre, notes or fields hold this",
            |ui| {
                // Narrower in a narrow pane, leaving room for "…" after it.
                let w = (ui.available_width() - 48.0).clamp(72.0, 120.0);
                let field = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.watches_view.watch_search)
                            .hint_text("Search")
                            .desired_width(w),
                    )
                    .on_hover_text(
                        "Show the watches whose name, calibre, notes or fields hold this",
                    );
                if std::mem::take(&mut self.watches_view.watch_search_focus) {
                    // Its text selected, as Find does, so typing replaces it.
                    field.request_focus();
                    let mut state =
                        egui::TextEdit::load_state(ui.ctx(), field.id).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::default(),
                            egui::text::CCursor::new(
                                self.watches_view.watch_search.chars().count(),
                            ),
                        )));
                    state.store(ui.ctx(), field.id);
                }
            },
        );
        let mut sort = self.watches_view.watch_sort;
        theme::tool_field(ui, "Sort", "The order of the list", |ui| {
            egui::ComboBox::from_id_salt("watch sort")
                .selected_text(sort.words())
                .show_ui(ui, |ui| {
                    for s in watches::Sort::ALL {
                        ui.selectable_value(&mut sort, s, s.words());
                    }
                });
        });
        self.watches_view.watch_sort = sort;
        // What each row shows under the watch's name: the calibre, or one
        // of the fields every watch has.
        let labels: Vec<String> = match &self.library {
            Ok(Some(l)) if !l.watches.is_empty() => l.fields().to_vec(),
            _ => Vec::new(),
        };
        // With every field removed, Calibre is the only choice: no
        // drop-down of one (#2342). The choice is kept for when one is back.
        if labels.is_empty() {
            return;
        }
        // A field removed shows as Calibre, the choice kept for when it is
        // back.
        let mut shows = self.list_shows().map(str::to_string);
        let was = shows.clone();
        theme::tool_field(
            ui,
            "List Shows",
            "What each watch's row shows under its name: its calibre, or one of its fields, \
             such as Customer",
            |ui| {
                egui::ComboBox::from_id_salt("watch list shows")
                    .selected_text(shows.as_deref().unwrap_or("Calibre"))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut shows, None, "Calibre");
                        for l in &labels {
                            ui.selectable_value(&mut shows, Some(l.clone()), l);
                        }
                    });
            },
        );
        if shows != was {
            self.watches_view.watch_list_shows = shows;
        }
    }

    /// The field the list shows under each name, while every watch has it;
    /// `None` is the calibre.
    pub(super) fn list_shows(&self) -> Option<&str> {
        let label = self.watches_view.watch_list_shows.as_deref()?;
        match &self.library {
            Ok(Some(l)) => (l.fields().iter())
                .find(|f| library::same_field(f, label))
                .map(String::as_str),
            _ => None,
        }
    }

    /// The form for a new watch: only its name is needed.
    pub(super) fn open_new_watch_form(&mut self) {
        self.watches_view.new_watch_on_mic = false;
        self.bench.keeping.add_after_form = false;
        let mut w = library::Watch::new("");
        w.calibre = Some(String::new());
        self.watches_view.watch_form = Some(watches::Form {
            watch: w,
            new: true,
            error: None,
        });
    }

    /// The form for a watch's details, while it is open.
    pub(super) fn watch_form_dialog(&mut self, ctx: &egui::Context) {
        let Some(f) = self.watches_view.watch_form.as_mut() else {
            return;
        };
        match watches::form(ctx, f, &mut self.cal) {
            Some(watches::FormAction::Save) => self.save_watch_form(),
            Some(watches::FormAction::Cancel) => {
                self.watches_view.watch_form = None;
                self.bench.keeping.keep_after_form = false;
                self.bench.keeping.add_after_form = false;
            }
            None => {}
        }
    }

    /// The take opened whole (or being opened), if one is on show.
    pub(super) fn take_on_show(&self) -> Option<PathBuf> {
        self.bench.take_on_show()
    }

    /// The take the session saved into: Set Wind… there would be undone
    /// by its next save, written from memory (Felix on #1745). A take
    /// opened isn't: each write to it edits its file in place (Felix on
    /// #1947).
    pub(super) fn take_held(&self) -> Option<PathBuf> {
        self.bench.take_held()
    }

    /// The takes every bench has in use, whose files nothing else may
    /// rewrite under it: each bench's take on show
    /// ([`Self::take_on_show`]) and the one its session saves into
    /// ([`Self::take_held`]), recording or stopped, as Save Again writes
    /// there from memory (#1988). A bench not on show holds its takes as
    /// much (#1862).
    pub(super) fn takes_in_use(&self) -> Vec<PathBuf> {
        self.benches()
            .flat_map(|b| b.take_on_show().into_iter().chain(b.take_held()))
            .collect()
    }

    /// The takes being recorded now, on any bench (#3479): the one each
    /// saved into, while its microphone runs. Stopped (paused), or a
    /// recording opened, it is none (Trevor on #2032). Each with its
    /// station where that isn't the one on show.
    pub(super) fn takes_writing(&self) -> Vec<Recording> {
        let shown = self.shown_station();
        self.benches()
            .filter(|b| b.running() && b.session.mic())
            .filter_map(|b| {
                let elsewhere = self.stations.len() > 1 && shown != Some(b.station);
                Some(Recording {
                    take: b.take_held()?,
                    station: elsewhere.then(|| self.station_title(b.station)),
                })
            })
            .collect()
    }

    /// Ask for each of `e`'s takes' own reading, as `timegrapher watches`
    /// gives it; a test's figures are its own, and a take still being
    /// recorded is read once it stops (#2027). `e` is the watch on show, so
    /// its takes are read ahead of any other's (#4271).
    pub(super) fn want_take_readings(&mut self, e: &library::WatchEntry, ctx: &egui::Context) {
        self.watches_view.take_readings.poll();
        self.watches_view.take_readings.show(&e.dir);
        let writing = self.takes_writing();
        // Each is asked again when the library is read again or a setting
        // its reading reads changes, so an edit that keeps a take's size
        // (lift 55 to 52) shows its new reading (#2410).
        let at = match &self.library {
            Ok(Some(l)) => l.readings_revision(),
            _ => Default::default(),
        };
        for t in &e.takes {
            let dir = e.take_dir(t);
            if writing.iter().any(|r| r.take == dir) {
                continue;
            }
            if watches::TakeReadings::read_for(t, &dir) {
                self.watches_view.take_readings.want(&dir, &at, ctx);
            } else if let Some(test) = library::take_test(&dir) {
                // The take's stamp only when the library's revision has
                // changed since it was last asked: a scan that changed
                // nothing it reads doesn't read it again. A Positions
                // Test's results stand while its take is read as they were.
                let read = || test == library::TakeTest::Poise || results_again::outdated(&dir);
                let key = || {
                    read().then(|| PoiseKey {
                        at: at.settings_only(),
                        stamp: library::take_stamp(&dir),
                    })
                };
                let asked = PoiseKey {
                    at: at.clone(),
                    stamp: String::new(),
                };
                self.watches_view
                    .take_readings
                    .want_poise(&dir, &asked, key);
            }
        }
        self.start_poise_row(ctx);
    }

    /// Start reading the next Dynamic Poise take waiting for its row, when
    /// none is being read: its upright stops, by the one reading the
    /// Dynamic Poise pane shows when the take is opened
    /// ([`compare_take::table_of_take`], as Compare With reads a take), read
    /// with the take's own settings, as its own reading is (core
    /// `library::own_settings`), never the Bench's. A Positions Test's
    /// take waiting has its results read again ([`results_again`]).
    pub(super) fn start_poise_row(&mut self, ctx: &egui::Context) {
        let Some((dir, key)) = self.watches_view.take_readings.poise_next() else {
            return;
        };
        let rows = self.watches_view.take_readings.poise_mut();
        let m = match library::manifest_of(&dir) {
            Ok(m) => m,
            Err(e) => return rows.refused(&dir, &key, e),
        };
        let file = dir.join(timegrapher_core::take::MANIFEST);
        let settings = match library::own_settings(&m) {
            Ok(s) => s,
            Err(e) => return rows.refused(&dir, &key, format!("{}: {e}", file.display())),
        };
        let base = dir.clone();
        let test = library::take_test(&dir);
        let read: Reader = Box::new(move || match test {
            Some(library::TakeTest::Positions) => {
                match results_again::read_again(&base, &m, &settings, None) {
                    Ok(full) => PoiseRow::Positions(watches::test_summary(&full)),
                    Err(why) => PoiseRow::Read(Err(why)),
                }
            }
            _ => PoiseRow::Read(
                compare_take::table_of_take(&base, &m, settings)
                    .map(|t| PoiseMeans::of(&t.upright.0)),
            ),
        });
        self.watches_view
            .take_readings
            .poise_mut()
            .start(dir, key, read, ctx);
    }

    /// Make the library at its folder when there is none yet, never where
    /// the one chosen in Settings isn't there ([`Self::look_for_library`]).
    pub(super) fn ensure_library(&mut self) {
        self.look_for_library();
        if matches!(self.library, Ok(None)) {
            self.make_library();
        }
    }

    /// Quick Listen: show Unsorted and listen to the microphone in a new
    /// session, without a watch picked, its name cleared. Stop keeps
    /// nothing until Keep in a Watch… or Save…. Unsaved sound is asked about first, unless
    /// `asked`.
    pub(super) fn quick_listen(&mut self, asked: bool) {
        if self.refuse_mic() || self.behind_save(move |a| a.quick_listen(asked)) {
            return;
        }
        if self.quick_listen_ready(asked) {
            self.start_microphone();
        }
    }

    /// All of Quick Listen but opening the microphone: whether to open it.
    pub(super) fn quick_listen_ready(&mut self, asked: bool) -> bool {
        if self.running() {
            self.info_msg("Stop listening first.".into());
            return false;
        }
        self.ensure_library();
        let ready = match &self.library {
            Ok(Some(l)) => match &l.read_only {
                Some(why) => Err(why.clone()),
                None => l.unsorted_dir().map(|_| ()),
            },
            Ok(None) => Err("There is no Watches folder".into()),
            Err(e) => Err(format!("Your watches can't be read: {e}")),
        };
        if let Err(e) = ready {
            self.error(format!("Quick Listen can't keep its take: {e}"));
            return false;
        }
        if !asked && self.needs_save_confirmation() {
            self.confirm = Some(Confirm::QuickListen);
            return false;
        }
        // Not even a resume: Quick Listen starts a new session.
        if self.saving_busy() {
            return false;
        }
        if self.bench.recording.live.is_some() || self.bench.session.recorder.is_some() {
            self.new_session();
        }
        if self.watches_view.quick_defaults {
            self.quick_listen_defaults();
        }
        self.watches_view.pick(watches_view::Picked::UNSORTED);
        // The Watches view shows the list, Unsorted Takes marked.
        self.watches_view.list_for = Some(watches_view::Picked::UNSORTED);
        self.bench.recording.quick_listen = true;
        self.bench.recording.input = Input::Microphone;
        self.bench.take.watch.clear();
        self.note_settings();
        true
    }

    /// Write the form's watch into the library, making the library first
    /// for the first watch.
    pub(super) fn save_watch_form(&mut self) {
        let Some(f) = self.watches_view.watch_form.clone() else {
            return;
        };
        let mut w = f.watch;
        w.name = w.name.trim().to_string();
        // Empty is the same as not set.
        w.calibre = w.calibre.filter(|c| !c.trim().is_empty());
        // The app keeps no Archived mark: one an older version set goes
        // when the watch is saved, so the command line lists it too.
        w.archived = false;
        self.ensure_library();
        // What the form doesn't show is as the watch has it now: a test may
        // have wound it or let it down since the form opened (#4024).
        let now = (self.library.as_ref().ok().and_then(Option::as_ref))
            .and_then(|l| l.watches.iter().find(|e| e.watch.id == w.id));
        let renamed = now.is_some_and(|e| e.watch.name != w.name);
        if let Some(e) = now {
            w.full_wind = e.watch.full_wind.clone();
            w.balance_kept = e.watch.balance_kept.clone();
            w.notes = e.watch.notes.clone();
            w.fields = e.watch.fields.clone();
        }
        let done = match &mut self.library {
            Ok(Some(lib)) if f.new => lib.add(&w).map(|_| ()),
            Ok(Some(lib)) => lib.update(&w),
            Ok(None) => Err("There is no Watches folder".into()),
            Err(e) => Err(format!("Your watches can't be read: {e}")),
        };
        match done {
            Ok(()) => {
                self.watches_view.watch_form = None;
                if renamed {
                    // Each take of it on a Bench has the name its card
                    // shows (#4205).
                    self.any_bench(|a| {
                        if a.card_watch().is_some_and(|e| e.watch.id == w.id) {
                            a.bench.take.watch = w.name.clone();
                            a.note_settings();
                        }
                        None::<()>
                    });
                }
                if f.new && std::mem::take(&mut self.bench.keeping.add_after_form) {
                    // Add to Watches…: the take opened copied into it.
                    let said = format!("Added {}; this take copied into it.", w.name);
                    self.copy_own_take(w.id.clone(), said);
                } else if f.new && std::mem::take(&mut self.bench.keeping.keep_after_form) {
                    match self.bench.test.test_keep.take() {
                        Some(kind) => self.keep_test(kind, Some(&w.id)),
                        None => self.keep_into(&w.id),
                    }
                } else if f.new && std::mem::take(&mut self.watches_view.new_watch_on_mic) {
                    self.line_pick(Some(w.id.clone()), false);
                } else if f.new {
                    // As a click on it in the list: picked, or only shown
                    // while the Bench listens (#1981, #3489). Its boxes
                    // show first, ready to fill in.
                    let page = watches_view::Picked::watch(w.id.clone());
                    self.watches_view.side = Some((page, Side::Details));
                    self.list_pick(w.id.clone());
                } else {
                    self.watch_changed(&w);
                }
            }
            Err(e) => {
                if let Some(f) = self.watches_view.watch_form.as_mut() {
                    f.error = Some(e);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../app_note_tests.rs"]
mod note_tests;
