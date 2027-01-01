//! Save Watch Report… in a take's menu (#1866): where to save it, then the
//! take read and the report written on a thread of its own. Core makes the
//! page ([`timegrapher_core::watch_report`]).

use super::*;
use timegrapher_core::watch_report::{self, About};

/// Why a take can't be moved or deleted now while its report is made.
pub(super) const READ_FOR_REPORT: &str =
    "This take is being read for its watch report. Wait for it to finish, then try again.";

/// A watch report being made.
pub(super) struct Making {
    take: PathBuf,
    /// The file it is saved as.
    to: PathBuf,
    /// The thread's answer: the characters the page had no letter for. None
    /// while what the take lacks is saved into it first.
    rx: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
}

impl TimegrapherApp {
    /// Ask where the report on `take` goes, unless the take is recorded or
    /// played now, which the status bar says.
    pub(super) fn ask_watch_report(&mut self, take: PathBuf) {
        if self.refused_before_asking(&take, true) || self.moving_refuses(&take) {
            return;
        }
        let name = self.watch_filed(&take).map(|w| w.name);
        let name = watch_report::file_name(name.as_deref().unwrap_or("Watch"), &take);
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save Watch Report")
            .set_file_name(name)
            .add_filter("PDF", &["pdf"]);
        let start = self.save_start();
        if start.is_dir() {
            dialog = dialog.set_directory(start);
        }
        self.pick(Picker::one(dialog, Pick::Save, move |a, to| {
            a.start_watch_report(take, to);
        }));
    }

    /// The watch `take` is filed under, with the fields its page shows: a
    /// removed one's value has no box to be seen or cleared in. None for a
    /// take in Unsorted Takes.
    fn watch_filed(&self, take: &Path) -> Option<library::Watch> {
        let Ok(Some(l)) = &self.library else {
            return None;
        };
        Some(l.with_listed_fields(&l.watch_of(take)?.watch))
    }

    /// Make the report on `take` and save it as `to`, once what the take
    /// lacks is saved into it.
    pub(super) fn start_watch_report(&mut self, take: PathBuf, to: PathBuf) {
        if self.moving_refuses(&take) {
            return;
        }
        self.info_msg(format!("Making the watch report \"{}\"…", file_name(&to)));
        self.saves_first(&take);
        let making = Making { take, to, rx: None };
        self.watches_view.reports.push(making);
    }

    /// Whether a report is being made from a take in `dir`.
    pub(super) fn report_reading_under(&self, dir: &Path) -> bool {
        let reports = &self.watches_view.reports;
        reports.iter().any(|r| r.take.starts_with(dir))
    }

    /// Start each report whose take is saved, and say how each one ended.
    pub(super) fn make_watch_reports(&mut self) {
        for mut r in std::mem::take(&mut self.watches_view.reports) {
            let Some(rx) = &r.rx else {
                if self
                    .any_bench(|a| a.saving_into(&r.take).then_some(()))
                    .is_none()
                {
                    // Not saved: the save said why.
                    if self
                        .any_bench(|a| a.holds_unsaved(&r.take).then_some(()))
                        .is_some()
                    {
                        continue;
                    }
                    r.rx = Some(self.make_watch_report(&r.take, &r.to));
                }
                self.watches_view.reports.push(r);
                continue;
            };
            match rx.try_recv() {
                Err(TryRecvError::Empty) => self.watches_view.reports.push(r),
                Ok(Ok(missing)) => self.info_msg(saved_words(&r.to, &missing)),
                Ok(Err(e)) => self.report_failed(&e),
                Err(TryRecvError::Disconnected) => self.report_failed("it stopped part way"),
            }
        }
    }

    /// A close that waited for the report leaves why to be read.
    fn report_failed(&mut self, why: &str) {
        self.stay_open();
        self.error(format!("The watch report couldn't be saved: {why}"));
    }

    fn make_watch_report(
        &self,
        take: &Path,
        to: &Path,
    ) -> std::sync::mpsc::Receiver<Result<String, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (take, to) = (take.to_path_buf(), to.to_path_buf());
        let (watch, names) = (self.watch_filed(&take), self.position_names);
        std::thread::spawn(move || {
            let about = About {
                watch: watch.as_ref(),
                paper: crate::paper_region::paper(),
                names,
            };
            let made = watch_report::positions_test(&take, &about)
                .and_then(|r| library::write_atomic(&to, &r.pdf).map(|()| r.missing));
            let _ = tx.send(made);
        });
        rx
    }
}

/// The status bar's words for a report saved as `to`, and the characters
/// its page has no letters for, if any.
fn saved_words(to: &Path, missing: &str) -> String {
    let saved = format!("Saved the watch report to {}.", to.display());
    match missing.chars().count() {
        0 => saved,
        _ => format!(
            "{saved} It shows an empty box for each letter its font lacks: {}",
            missing
                .chars()
                .map(String::from)
                .collect::<Vec<_>>()
                .join(" ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::synth::{generate, SynthConfig};

    /// Wait for the report being made, then the status bar's words.
    fn made(app: &mut TimegrapherApp) -> String {
        let began = Instant::now();
        while !app.watches_view.reports.is_empty() {
            assert!(began.elapsed().as_secs() < 300, "never made");
            std::thread::sleep(Duration::from_millis(10));
            app.make_watch_reports();
        }
        app.message.take().unwrap_or_default().0
    }

    /// The report of a watch's Positions Test is saved where it was asked
    /// for; until then its take can't be deleted, nor the library moved, and
    /// the window doesn't close. One that can't be written says so in a
    /// window that stays open, and what was there stays (#1866).
    #[test]
    fn a_takes_report_is_saved_and_holds_the_take_until_then() {
        let base = std::env::temp_dir().join(format!("tg-app-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        let watch = lib.add(&library::Watch::new("Explorer")).unwrap();
        drop(lib);
        let take = (watch.join(library::TAKES)).join("2026-12-15 21.19 Positions Test");
        std::fs::create_dir_all(&take).unwrap();
        let cfg = SynthConfig {
            duration_s: 25.0,
            ..Default::default()
        };
        let sound = generate(&cfg, |_| 280.0, |_| 0.0);
        timegrapher_core::audio::write_wav(&take.join("take.wav"), &sound).unwrap();
        let session = "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = \"take.wav\"\n\
                       position = \"DU\"\n";
        std::fs::write(take.join(MANIFEST), session).unwrap();
        std::fs::write(take.join(library::POSITIONS_TEST_FILE), "{}").unwrap();

        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let to = base.join("Explorer report.pdf");
        app.start_watch_report(take.clone(), to.clone());
        assert!(app.repaint_every().is_some());
        let refused = app.take_refusal(&take, false).expect("busy");
        assert!(refused.ends, "{}", refused.why);
        assert_eq!(
            app.move_wait(&root),
            Some(library_folder::WATCH_REPORT_INSIDE)
        );
        let ctx = egui::Context::default();
        app.close_once_written(&ctx);
        assert_eq!(app.written(), Some((closing::Written::Report, None)));
        assert!(!app.closes_after_save());
        let said = made(&mut app);
        assert!(app.closes_after_save());
        app.no_close_waits();
        assert_eq!(said, format!("Saved the watch report to {}.", to.display()));
        assert!(std::fs::read(&to).unwrap().starts_with(b"%PDF-"));
        assert!(app.take_refusal(&take, false).is_none());

        // A folder can't be written over by a file.
        let taken = base.join("taken.pdf");
        std::fs::create_dir_all(taken.join("inside")).unwrap();
        app.start_watch_report(take, taken.clone());
        app.close_once_written(&ctx);
        let said = made(&mut app);
        assert!(!app.closes_after_save(), "says why");
        assert!(
            said.starts_with("The watch report couldn't be saved: "),
            "{said}"
        );
        assert!(taken.join("inside").is_dir());
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A field removed from every watch is off its report too, and back on
    /// it once it is added again.
    #[test]
    fn a_report_has_the_fields_of_the_watchs_page() {
        let base = std::env::temp_dir().join(format!("tg-report-fields-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut lib = library::Library::create(&base).unwrap();
        let mut w = library::Watch::new("Explorer");
        w.fill_field("customer", "", "A. Rossi").unwrap();
        let take = lib.add(&w).unwrap().join(library::TAKES).join("1");
        std::fs::create_dir_all(&take).unwrap();
        drop(lib);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(base.clone()));
        for (listed, printed) in [(true, 1), (false, 0), (true, 1)] {
            if let Ok(Some(l)) = &mut app.library {
                let _ = match listed {
                    true => l.add_field("Customer"),
                    false => l.remove_field("Customer"),
                };
            }
            let w = app.watch_filed(&take).unwrap();
            assert_eq!(w.field_values("Customer").count(), printed);
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Letters the page has none for are named, not left for the customer
    /// to find.
    #[test]
    fn the_status_bar_names_the_letters_the_page_lacks() {
        let to = Path::new("a.pdf");
        assert_eq!(saved_words(to, ""), "Saved the watch report to a.pdf.");
        assert!(saved_words(to, "腕時").ends_with("lacks: 腕 時"));
    }
}
