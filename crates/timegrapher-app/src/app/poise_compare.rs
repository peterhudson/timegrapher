//! The Dynamic Poise pane's Wind and Compare With (#2672; Hugh 79's spec,
//! comment 7265124985 on that issue, sections 1 and 2): the test run
//! fully wound or let down, set against one of the watch's tests at the
//! other wind, and the two drawn together in one table and one picture.
//! Each take is read as its own table reads it, off the window's thread.
//! Core compares them (`poise_compare::compare_pair`), labels them
//! (`poise_picture::test_labels`) and keeps the choice with the take
//! (`poise_test::Mark`); this lists, reads and lays them out.

use super::*;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use timegrapher_core::figure_text::base_digits::{AMPLITUDE, RATE};
use timegrapher_core::poise_compare::{self, Comparison, State};
use timegrapher_core::poise_picture;
use timegrapher_core::poise_test::{Mark, Wind};
use timegrapher_core::session::Reading;

/// The widest Compare With's text runs before it steps down to a
/// shorter label, points: the take's name, then its time (spec section 1).
const COMPARE_W: f32 = 300.0;

/// A kept test read to compare with: its upright readings, its hours
/// since full wind and the Wind its mark gives.
#[derive(Debug, Clone)]
pub(super) struct Other {
    pub(super) readings: Vec<Reading>,
    pub(super) wind_h: Option<f64>,
    pub(super) marked: Option<Wind>,
}

/// The Wind the take in `dir` was run at, as its mark says.
fn marked_in(dir: &Path) -> Option<Wind> {
    Mark::read(dir).ok().flatten().and_then(|m| m.wind)
}

/// Each take read: its folder, and its readings or why they can't be.
type Read = (PathBuf, Result<Other, String>);
type Reads = (Sender<Read>, Receiver<Read>);

/// What Compare With was listed for: the watch, the Wind and the watch's
/// takes. Any of them otherwise, it is listed again.
type ListKey = (String, bool, Vec<String>);

/// The take folders a Dynamic Poise read has open on a thread of its own,
/// for Compare With or for a trial (Felix 132 on #2721): a take in one
/// can't be moved or deleted, nor the Watches folder holding it, till its
/// read lets go of it.
#[derive(Default, Clone)]
pub(crate) struct OpenReads(Arc<Mutex<Vec<PathBuf>>>);

/// The folders one read has open, let go of when the read's thread ends,
/// however it ends.
pub(crate) struct Opened(OpenReads, Vec<PathBuf>);

impl OpenReads {
    fn dirs(&self) -> std::sync::MutexGuard<'_, Vec<PathBuf>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Note `dirs` open till the [`Opened`] given back is dropped.
    pub(crate) fn open(&self, dirs: Vec<PathBuf>) -> Opened {
        self.dirs().extend(dirs.iter().cloned());
        Opened(self.clone(), dirs)
    }

    /// Whether a read has a folder at or under `root` open.
    pub(crate) fn under(&self, root: &Path) -> bool {
        self.dirs().iter().any(|d| d.starts_with(root))
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        let mut open = self.0.dirs();
        for d in &self.1 {
            if let Some(i) = open.iter().position(|o| o == d) {
                open.remove(i);
            }
        }
    }
}

/// Wind, Compare With, and the tests read for them.
#[derive(Default)]
pub(crate) struct CompareState {
    /// The next test is run let down; else just after a full wind.
    pub(super) let_down: bool,
    /// The test the next one is set against, a take folder.
    pub(super) picked: Option<PathBuf>,
    /// The test on the Bench: its Wind and what it is set against, as
    /// they were when Start Test began it.
    pub(super) run: Option<(Wind, Option<PathBuf>)>,
    /// The watch's tests at the other wind, newest first, and what they
    /// were listed for.
    listed: Option<(ListKey, Vec<PathBuf>)>,
    /// Each take read, by folder: its readings, or why they can't be.
    read: HashMap<PathBuf, Result<Other, String>>,
    /// What each take read, or being read, is read on.
    read_on: HashMap<PathBuf, compare_take::Basis>,
    /// The takes being read, and the channel their answers come back on
    /// as each is read.
    reading: Vec<PathBuf>,
    /// The takes listed still to be read, one at a time, in turn.
    queue: Vec<PathBuf>,
    /// The takes whose read's error was said: only the one picked or
    /// named in the mark, once (Trevor 165 on #2721).
    told: std::collections::HashSet<PathBuf>,
    channel: Option<Reads>,
    /// The folders being read now, for this and for a trial.
    pub(crate) open: OpenReads,
}

impl CompareState {
    /// A take's three labels, longest first ([`poise_picture::test_labels`]).
    fn labels(&self, dir: &Path) -> [String; 3] {
        let name = dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let read = self.read.get(dir).and_then(|r| r.as_ref().ok());
        poise_picture::test_labels(&name, read.map(|o| o.readings.as_slice()))
    }

    /// Compare With's rows, each take listed with its whole label; a test
    /// stopped before its first position left out once read, since it can
    /// never compare (Hugh 79 on #2721).
    pub(super) fn rows(&self) -> Vec<(PathBuf, String)> {
        // By core's count, as the label's "0 positions" (Walter 99).
        let none_measured = |d: &PathBuf| matches!(self.read.get(d), Some(Ok(o)) if poise_picture::points(&o.readings).is_empty());
        self.listed
            .iter()
            .flat_map(|l| &l.1)
            .filter(|d| !none_measured(d))
            .map(|d| (d.clone(), self.labels(d)[0].clone()))
            .collect()
    }
}

/// The two tests drawn together: the one on show and the one it is set
/// against, the comparison, and whether the one on show is the fuller.
pub(super) struct Compared {
    pub(super) other: Other,
    pub(super) comparison: Comparison,
    pub(super) this_full: bool,
}

impl Compared {
    /// The two tests' readings, the lower amplitude first: the table's
    /// left group and the picture's filled points (spec section 2).
    pub(super) fn low_high<'a>(&'a self, this: &'a [Reading]) -> [&'a [Reading]; 2] {
        if self.this_full {
            [&self.other.readings, this]
        } else {
            [this, &self.other.readings]
        }
    }
}

impl TimegrapherApp {
    /// Wind and Compare With on the Dynamic Poise toolbar, after New
    /// Test, with a watch picked in Watches (spec section 1). Both are
    /// fixed while a test runs.
    pub(super) fn poise_wind_and_compare(&mut self, ui: &mut egui::Ui, running: bool) {
        if self.open_watch().is_none() {
            return;
        }
        let was = self.bench.test.poise_compare.let_down;
        ui.add_enabled_ui(!running, |ui| {
            theme::tool_choice(
                ui,
                "Wind",
                "When the test is run: just after a full wind, or let down. Compare With lists \
                 the watch's tests at the other.",
                &mut self.bench.test.poise_compare.let_down,
                &[
                    (
                        false,
                        Icon::BarrelIn,
                        "Full Wind",
                        "Just after winding the watch fully: Start Test sets its wind to now",
                    ),
                    (
                        true,
                        Icon::BarrelOut,
                        "Let Down",
                        "The watch let down: its wind on the Listen card is left as it is",
                    ),
                ],
            );
        })
        .response
        .on_disabled_hover_text(FIXED_IN_TEST);
        if self.bench.test.poise_compare.let_down != was {
            self.bench.test.poise_compare.picked = None;
        }
        theme::bar_gap(ui);
        self.poise_list(ui.ctx());
        ui.add_enabled_ui(!running, |ui| self.poise_compare_with(ui))
            .response
            .on_disabled_hover_text(FIXED_IN_TEST);
    }

    /// Compare With's drop-down: None, the tests listed, From a File….
    fn poise_compare_with(&mut self, ui: &mut egui::Ui) {
        let st = &self.bench.test.poise_compare;
        let labels = |dir: &Path| st.labels(dir);
        let font = egui::TextStyle::Button.resolve(ui.style());
        let fits = |t: &str| {
            ui.painter()
                .layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
                <= COMPARE_W.min(ui.available_width() - 2.0 * ui.spacing().icon_width)
        };
        let shown = match &st.picked {
            None => "None".to_string(),
            Some(d) => {
                let l = labels(d);
                l.iter().find(|t| fits(t)).unwrap_or(&l[2]).clone()
            }
        };
        let rows = st.rows();
        // An egui menu never grows past the height it first opened at, so one
        // that lists more is another menu, as the microphones' is (#4433).
        // By the tests listed, not the rows: one left out once it is read
        // would close the menu under the pointer.
        let listed = st.listed.as_ref().map_or(0, |l| l.1.len());
        let picked_now = st.picked.clone();
        let mut picked: Option<Option<PathBuf>> = None;
        let mut from_file = false;
        theme::tool_field(
            ui,
            "Compare With",
            "A test of this watch at the other wind, set against this one: drawn together, \
             with whether one heavy spot on the balance explains both",
            |ui| {
                egui::ComboBox::from_id_salt(("poise compare with", listed))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(picked_now.is_none(), "None").clicked() {
                            picked = Some(None);
                        }
                        for (dir, text) in &rows {
                            let on = picked_now.as_ref() == Some(dir);
                            if ui.selectable_label(on, text).clicked() {
                                picked = Some(Some(dir.clone()));
                            }
                        }
                        ui.separator();
                        if ui
                            .selectable_label(false, RichText::new("From a File…").small())
                            .clicked()
                        {
                            from_file = true;
                        }
                    });
            },
        );
        if let Some(p) = picked {
            self.bench.test.poise_compare.picked = p;
        }
        if from_file {
            self.poise_compare_file();
        }
    }

    /// From a File…: a Dynamic Poise take kept anywhere, picked by its
    /// folder or any file in it.
    fn poise_compare_file(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Compare With a Dynamic Poise Test")
            .pick_folder()
        else {
            return;
        };
        match compare_take::take_dir_of(&path).filter(|d| library::is_poise_test(d)) {
            Some(dir) => self.bench.test.poise_compare.picked = Some(dir),
            None => self.error(format!(
                "{} is not a Dynamic Poise Test's take",
                path.display()
            )),
        }
    }

    /// The watch's Dynamic Poise tests at the other wind, newest first,
    /// listed again when the watch, Wind or its takes change, and each
    /// read in the background. A test kept before its Wind was kept is
    /// listed at either.
    pub(super) fn poise_list(&mut self, ctx: &egui::Context) {
        let Some(e) = self.open_watch() else {
            return;
        };
        let let_down = self.bench.test.poise_compare.let_down;
        let key: ListKey = (
            e.watch.id.clone(),
            let_down,
            e.takes.iter().map(|t| t.name.clone()).collect(),
        );
        let st = &self.bench.test.poise_compare;
        if st.listed.as_ref().is_some_and(|l| l.0 == key) {
            return self.poise_next(ctx);
        }
        let other = if let_down {
            Wind::FullWind
        } else {
            Wind::LetDown
        };
        let dirs: Vec<PathBuf> = e
            .takes
            .iter()
            .map(|t| e.take_dir(t))
            .filter(|d| library::is_poise_test(d))
            .filter(|d| match Mark::read(d) {
                Ok(Some(m)) => m.wind.is_none_or(|w| w == other),
                _ => false,
            })
            .collect();
        let st = &mut self.bench.test.poise_compare;
        // A test of another watch is never set against this one's
        // (Trevor 165 on #2721).
        if st.listed.as_ref().is_some_and(|l| l.0 .0 != key.0) {
            st.picked = None;
        }
        st.queue = dirs.clone();
        st.listed = Some((key, dirs));
        self.poise_next(ctx);
    }

    /// Read the next take listed, one at a time (Trevor 165 on #2721):
    /// each read is the whole take's.
    fn poise_next(&mut self, ctx: &egui::Context) {
        loop {
            let st = &mut self.bench.test.poise_compare;
            if !st.reading.is_empty() || st.queue.is_empty() {
                return;
            }
            let d = st.queue.remove(0);
            self.poise_read(ctx, d);
        }
    }

    /// The test the Dynamic Poise pane's test is set against, read as
    /// needed: for a test on the Bench, or set up for Start Test, the one
    /// picked; for a take opened, the one its mark keeps.
    pub(super) fn poise_other(&mut self, ctx: &egui::Context) -> Option<Other> {
        self.poise_poll();
        let st = &self.bench.test.poise_compare;
        let dir = if self.poise_test().is_some() {
            st.run.as_ref().and_then(|r| r.1.clone())
        } else if self.ready_test() == Some(NewTake::Poise) {
            st.picked.clone()
        } else {
            let take = self.take_on_show()?;
            Mark::read(&take).ok().flatten()?.compare_dir(&take)
        }?;
        self.poise_read_again(&dir);
        let st = &mut self.bench.test.poise_compare;
        match st.read.get(&dir) {
            Some(Ok(o)) => Some(o.clone()),
            Some(Err(e)) => {
                if st.told.insert(dir) {
                    let e = format!("Couldn't read the test to compare with: {e}");
                    self.error(e);
                }
                None
            }
            None => {
                self.poise_read(ctx, dir);
                None
            }
        }
    }

    /// Let go of what was read of the take in `dir` on anything but what it
    /// would be read on now: a mask saved in it since, say (#4028). One
    /// moved or deleted since keeps what was read.
    fn poise_read_again(&mut self, dir: &Path) {
        let now = self.read_basis(dir);
        let st = &mut self.bench.test.poise_compare;
        let stale = st.read_on.get(dir).is_some_and(|was| *was != now) && now.0.is_some();
        if stale && st.read.remove(dir).is_some() {
            st.told.remove(dir);
        }
    }

    /// Read the take in `dir` in the background, unless it is read or
    /// being read: its manifest here, its table on a thread of its own,
    /// with its own beat rate, never the Bench's, and the lift on show
    /// where it is of the same watch (core `library::beside_settings`,
    /// #2879).
    fn poise_read(&mut self, ctx: &egui::Context, dir: PathBuf) {
        self.poise_read_again(&dir);
        let st = &self.bench.test.poise_compare;
        if st.read.contains_key(&dir) || st.reading.contains(&dir) {
            return;
        }
        // As it is now: a change saved while it is read is read after.
        let on = self.read_basis(&dir);
        let wind_h = on.2;
        self.bench
            .test
            .poise_compare
            .read_on
            .insert(dir.clone(), on);
        let m = match library::manifest_of(&dir) {
            Ok(m) => m,
            Err(e) => {
                self.bench.test.poise_compare.read.insert(dir, Err(e));
                return;
            }
        };
        let watch_dir = self.open_watch().map(|e| e.dir.as_path());
        let settings = match library::beside_settings(&dir, &m, &self.on_show(watch_dir)) {
            Ok(s) => s,
            // The user's calibres file, which `e` names, failed: said as a
            // read of the take is (Vernon 185).
            Err(e) => {
                let e = format!("{}: {e}", dir.display());
                self.bench.test.poise_compare.read.insert(dir, Err(e));
                return;
            }
        };
        let marked = marked_in(&dir);
        let st = &mut self.bench.test.poise_compare;
        let tx = st
            .channel
            .get_or_insert_with(std::sync::mpsc::channel)
            .0
            .clone();
        st.reading.push(dir.clone());
        let opened = st.open.open(vec![dir.clone()]);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Its answer always comes back, so the next take listed is
            // read after it, even where the read panics.
            let table = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                compare_take::table_of_take(&dir, &m, settings)
            }))
            .unwrap_or_else(|_| Err("the read stopped".into()));
            let read = table
                .map(|t| Other {
                    readings: t.upright.0,
                    wind_h,
                    marked,
                })
                .map_err(|e| format!("{}: {e}", dir.display()));
            // Let go before the answer goes back: once it is in, the take
            // is free.
            drop(opened);
            let _ = tx.send((dir, read));
            ctx.request_repaint();
        });
    }

    /// Whether a Dynamic Poise read has a take at or under `root` open.
    pub(crate) fn poise_reading_under(&self, root: &Path) -> bool {
        self.bench.test.poise_compare.open.under(root)
    }

    /// Take in each take read since the last frame.
    fn poise_poll(&mut self) {
        let st = &mut self.bench.test.poise_compare;
        let Some((_, rx)) = &st.channel else {
            return;
        };
        while let Ok((dir, read)) = rx.try_recv() {
            st.reading.retain(|d| d != &dir);
            st.read.insert(dir, read);
        }
    }

    /// Start Test began a Dynamic Poise Test: its Wind and the test it is
    /// set against are fixed, and at Full Wind the watch's wind is set to
    /// now, as the Positions Test's full-wind step sets it. A plan's step
    /// takes neither from the pane: it has no Wind and nothing to compare
    /// with (#3705).
    pub(crate) fn poise_started(&mut self, fresh: bool) {
        if self.plan_step_under_way().is_some() {
            self.bench.test.poise_compare.run = None;
            return;
        }
        let watch = self.open_watch().is_some();
        let st = &mut self.bench.test.poise_compare;
        let wind = if st.let_down {
            Wind::LetDown
        } else {
            Wind::FullWind
        };
        st.run = watch.then(|| (wind, st.picked.clone()));
        if watch && wind == Wind::FullWind {
            self.started_from_full_wind(fresh);
        }
    }

    /// The Wind the test on show was run at: the test running's, else
    /// the take on show's mark's.
    pub(super) fn poise_marked(&self) -> Option<Wind> {
        if self.poise_test().is_some() {
            return self.bench.test.poise_compare.run.as_ref().map(|r| r.0);
        }
        marked_in(&self.take_on_show()?)
    }

    /// The Dynamic Poise Test's mark for its take: its Wind and the test
    /// it was set against, kept beside the watch's takes by name.
    pub(crate) fn poise_mark(&self) -> Mark {
        let takes = self
            .open_watch()
            .map(|e| e.dir.join(library::TAKES))
            .unwrap_or_default();
        let run = self.bench.test.poise_compare.run.as_ref();
        Mark::new(run.map(|r| r.0), run.and_then(|r| r.1.as_deref()), &takes)
    }
}

/// The two tests compared, where there is another: core's answer on
/// both, the one on show at `wind_h`, run at the Wind `marked`.
pub(super) fn compared(
    this: &[Reading],
    (wind_h, marked): (Option<f64>, Option<Wind>),
    other: Option<Other>,
) -> Option<Compared> {
    let other = other?;
    let a = State {
        marked,
        ..State::of(this, wind_h)
    };
    let b = State {
        marked: other.marked,
        ..State::of(&other.readings, other.wind_h)
    };
    let (comparison, this_full) = poise_compare::compare_pair(&a, &b, None);
    Some(Compared {
        other,
        comparison,
        this_full,
    })
}

/// The two tests' table (spec section 2): a column group for each,
/// headed by its amplitude range, low on the left, with Rate and
/// Amplitude for each upright position, and one Average row.
pub(super) fn compare_table(ui: &mut egui::Ui, [low, high]: [&[Reading]; 2]) {
    let pal = theme::pal(ui);
    let tables = [low, high].map(|r| guided::table(r, guided::Kind::Poise));
    let order = guided::Kind::Poise.rows();
    let heads = [low, high].map(poise_picture::amplitude_heading);
    // Tight where the pane gives the table less than its widths, as the
    // one-test table goes.
    let (w, gap) = if ui.available_width() < guided::POISE_TABLE_W {
        (guided::TIGHT_FIGURE_W, guided::TIGHT_GAP)
    } else {
        (guided::FIGURE_W, guided::GAP)
    };
    let mut tops = Vec::new();
    // The stop being worked on now washed in the position teal (Hugh 129
    // on #2967), after the two header rows.
    let washed = crate::position_lanes::now(ui.ctx())
        .and_then(|n| order.iter().position(|p| p.core() == n).map(|i| i + 2));
    let grid = egui::Grid::new("poise compare table")
        .num_columns(5)
        .spacing(Vec2::new(gap, 5.0))
        .with_row_color(crate::position_lanes::row_colours(ui, washed))
        .show(ui, |ui| {
            ui.label("");
            for h in &heads {
                guided::right_in(ui, w, h.clone(), true, pal.text);
                ui.label("");
            }
            ui.end_row();
            guided::position_head(ui);
            for _ in 0..2 {
                guided::column_head(ui, w, "Rate", "s/d", "Rate in the position");
                guided::column_head(ui, w, "Amplitude", "°", "Amplitude in the position");
            }
            ui.end_row();
            for p in order {
                tops.push(ui.cursor().top());
                let label = guided::Kind::Poise.row_label(p.core());
                let names = super::position::names(ui.ctx());
                ui.label(
                    RichText::new(guided::Kind::Poise.shown_label(p.core(), names)).color(pal.text),
                );
                for t in &tables {
                    match t.rows.iter().find(|r| r.0 == label) {
                        Some((_, rate, _, amp, _)) => {
                            guided::right_in(ui, w, guided::signed(*rate, RATE), false, pal.text);
                            guided::right_in(
                                ui,
                                w,
                                guided::plain(*amp, AMPLITUDE),
                                false,
                                pal.text,
                            );
                        }
                        None => {
                            ui.label("");
                            ui.label("");
                        }
                    }
                }
                ui.end_row();
            }
            tops.push(ui.cursor().top());
            ui.label(
                RichText::new(poise_picture::AVERAGE)
                    .strong()
                    .color(pal.text),
            );
            for t in &tables {
                let [rate, amp, _] = t.average_row().unwrap_or_default();
                guided::right_in(ui, w, guided::signed(rate, RATE), true, pal.text);
                guided::right_in(ui, w, guided::plain(amp, AMPLITUDE), true, pal.text);
            }
            ui.end_row();
        });
    // The hovered stop's row outlined, as both tests' points at it are
    // ringed (#2175).
    let stops: Vec<_> = order.iter().map(|p| p.core()).collect();
    let x = (grid.response.rect.x_range(), 5.0);
    crate::position_lanes::rows_hovered(ui, x, (&stops, &tops), guided::poise_hover_ids());
}

#[cfg(test)]
#[path = "poise_compare_tests.rs"]
mod tests;
