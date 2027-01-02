//! Save Watch Report… in the Watches view (#1866): where to save it, then the
//! takes read and the report written on a thread of its own, and opened once
//! it is saved. Core makes the page ([`timegrapher_core::watch_report`]).

use super::*;
use crate::watches::ReportOf;
use timegrapher_core::watch_report::store::Template;
use timegrapher_core::watch_report::{self, About, Report};

/// Why a take can't be moved or deleted now while its report is made.
pub(super) const READ_FOR_REPORT: &str =
    "This take is being read for its watch report. Wait for it to finish, then try again.";

/// A watch report being made.
pub(super) struct Making {
    of: ReportOf,
    /// The file it is saved as.
    to: PathBuf,
    /// Which of the user's reports it is.
    report: Template,
    /// The thread's answer. None while what a take lacks is saved into it
    /// first.
    rx: Option<Made>,
}

/// What a report's thread answers: the report saved, or why it isn't.
type Made = std::sync::mpsc::Receiver<Result<Report, String>>;

impl TimegrapherApp {
    /// Ask where the user's report `report` on the takes `of` goes, unless
    /// one is recorded or played now, or the reports couldn't be read, which
    /// the status bar says.
    pub(super) fn ask_watch_report(&mut self, of: impl Into<ReportOf>, report: &str) {
        let of = of.into();
        let mut held = (of.takes.iter())
            .map(|t| self.refused_before_asking(t, true) || self.moving_refuses(t));
        let (false, Some(newest)) = (held.any(|h| h), of.takes.first()) else {
            return;
        };
        let kept = self.reports.kept.as_ref();
        let kept = kept.map(|s| s.get(report).unwrap_or(&s.reports[0]).clone());
        let report = match kept.map_err(|e| format!("Couldn't read the reports kept: {e}")) {
            Ok(r) => r,
            Err(e) => return self.error(e),
        };
        let name = self.watch_filed(newest).map(|w| w.watch.name);
        let name = watch_report::file_name(name.as_deref().unwrap_or("Watch"), newest);
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save Watch Report")
            .set_file_name(name)
            .add_filter("PDF", &["pdf"]);
        let start = self.save_start();
        if start.is_dir() {
            dialog = dialog.set_directory(start);
        }
        self.pick(Picker::one(dialog, Pick::Save, move |a, to| {
            a.start_watch_report(of, to, report);
        }));
    }

    /// The watch `take` is filed under, with the fields its page shows: a
    /// removed one's value has no box to be seen or cleared in. None for a
    /// take in Unsorted Takes.
    pub(super) fn watch_filed(&self, take: &Path) -> Option<library::WatchEntry> {
        let Ok(Some(l)) = &self.library else {
            return None;
        };
        let mut e = l.watch_of(take)?.clone();
        e.watch = l.with_listed_fields(&e.watch);
        Some(e)
    }

    /// Make `report` on the takes `of` and save it as `to`, once what they
    /// lack is saved into them.
    pub(super) fn start_watch_report(
        &mut self,
        of: impl Into<ReportOf>,
        to: PathBuf,
        report: Template,
    ) {
        let of = of.into();
        if of.takes.iter().any(|t| self.moving_refuses(t)) {
            return;
        }
        self.info_msg(format!("Making the watch report \"{}\"…", file_name(&to)));
        for take in &of.takes {
            self.saves_first(take);
        }
        let making = Making {
            of,
            to,
            report,
            rx: None,
        };
        self.watches_view.reports.push(making);
    }

    /// Whether a report is being made from a take in `dir`.
    pub(super) fn report_reading_under(&self, dir: &Path) -> bool {
        let reports = &self.watches_view.reports;
        let mut takes = reports.iter().flat_map(|r| &r.of.takes);
        takes.any(|t| t.starts_with(dir))
    }

    /// Start each report whose takes are saved, and say how each one ended.
    pub(super) fn make_watch_reports(&mut self) {
        for mut r in std::mem::take(&mut self.watches_view.reports) {
            let Some(rx) = &r.rx else {
                let takes = &r.of.takes;
                let mut held = |on: fn(&Self, &Path) -> bool| {
                    self.any_bench(|a| takes.iter().any(|t| on(a, t)).then_some(()))
                        .is_some()
                };
                if !held(Self::saving_into) {
                    // Not saved: the save said why.
                    if held(Self::holds_unsaved) {
                        continue;
                    }
                    // Typed as the take was saved, or just before.
                    if !takes.iter().any(|t| self.note_awaited(t)) {
                        r.rx = Some(self.make_watch_report(&r));
                    }
                }
                self.watches_view.reports.push(r);
                continue;
            };
            match rx.try_recv() {
                Err(TryRecvError::Empty) => self.watches_view.reports.push(r),
                Ok(Ok(made)) => self.watch_report_saved(&r.to, &made),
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

    /// Say the report `made` is saved as `to`, and open it.
    fn watch_report_saved(&mut self, to: &Path, made: &Report) {
        let mut said = saved_words(to, made);
        if let Err(e) = self.open_saved(to) {
            said += &format!(" It couldn't be opened: {e}");
        }
        self.info_msg(said);
    }

    #[cfg(not(test))]
    fn open_saved(&self, to: &Path) -> std::io::Result<()> {
        reveal(to)
    }

    #[cfg(test)]
    fn open_saved(&mut self, to: &Path) -> std::io::Result<()> {
        self.reports.opened.push(to.to_path_buf());
        Ok(())
    }

    fn make_watch_report(&self, r: &Making) -> Made {
        let (tx, rx) = std::sync::mpsc::channel();
        let (of, to, report) = (r.of.clone(), r.to.clone(), r.report.clone());
        let filed = of.takes.first().and_then(|t| self.watch_filed(t));
        let names = self.position_names;
        let kept = self.reports.kept.as_ref();
        let shop = kept.map(|s| s.shop.clone()).unwrap_or_default();
        let (logo, paper) = (self.reports.logo_path(), self.reports.region);
        std::thread::spawn(move || {
            let photos = |t: &PathBuf| timegrapher_core::take_note::photos(t);
            let about = About {
                watch: filed.as_ref().map(|e| &e.watch),
                photos: filed.as_ref().map_or(&[], |e| &e.photos),
                take_photos: &of.takes.iter().flat_map(photos).collect::<Vec<_>>(),
                report: &report,
                shop: &shop,
                logo,
                paper,
                names,
                read: &crate::photos::for_report,
            };
            let made = watch_report::report(&of.takes, of.left_out, &about)
                .and_then(|r| library::write_atomic(&to, &r.pdf).map(|()| r));
            let _ = tx.send(made);
        });
        rx
    }
}

/// The status bar's words for the report `made` saved as `to`: with the
/// characters its page has no letters for, and the pictures it is without.
fn saved_words(to: &Path, made: &Report) -> String {
    let mut said = format!("Saved the watch report to {}.", to.display());
    if !made.missing.is_empty() {
        let each: Vec<String> = made.missing.chars().map(String::from).collect();
        let boxes = " It shows an empty box for each letter it found no font for: ";
        said += &format!("{boxes}{}.", each.join(" "));
    }
    if !made.unread.is_empty() {
        said += &format!(" It is without {}.", made.unread.join(", or "));
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::synth::{generate, SynthConfig};
    use timegrapher_core::watch_report::Paper;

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

    /// A library in `base` with one watch, which has a price, and its take
    /// of a Positions Test; the library's folder and the take's.
    fn library_with_a_test(base: &Path) -> (PathBuf, PathBuf) {
        let _ = std::fs::remove_dir_all(base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        let mut explorer = library::Watch::new("Explorer");
        explorer.fields = vec![library::Field {
            label: "Purchase Price".into(),
            kind: library::FieldKind::Text,
            value: "9100".into(),
        }];
        let watch = lib.add(&explorer).unwrap();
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
        (root, take)
    }

    /// The report of a watch's Positions Test is saved where it was asked
    /// for; until then its take can't be deleted, nor the library moved, and
    /// the window doesn't close. One that can't be written says so in a
    /// window that stays open, and what was there stays; only one saved is
    /// opened (#1866).
    #[test]
    fn a_takes_report_is_saved_and_holds_the_take_until_then() {
        let base = std::env::temp_dir().join(format!("tg-app-report-{}", std::process::id()));
        let (root, take) = library_with_a_test(&base);

        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let to = base.join("Explorer report.pdf");
        app.start_watch_report(take.clone(), to.clone(), Template::new("Summary"));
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
        app.start_watch_report(take, taken.clone(), Template::new("Summary"));
        app.close_once_written(&ctx);
        let said = made(&mut app);
        assert!(!app.closes_after_save(), "says why");
        assert!(
            said.starts_with("The watch report couldn't be saved: "),
            "{said}"
        );
        assert!(taken.join("inside").is_dir());
        assert_eq!(app.reports.opened, [to], "the saved one alone");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A report has the fields of the watch's page, in their order there: one
    /// removed from every watch is off it, and back once it is added again.
    #[test]
    fn a_report_has_the_fields_of_the_watchs_page() {
        let base = std::env::temp_dir().join(format!("tg-report-fields-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut lib = library::Library::create(&base).unwrap();
        let mut w = library::Watch::new("Explorer");
        w.fill_field("Strap", "", "NATO").unwrap();
        w.fill_field("customer", "", "A. Rossi").unwrap();
        let take = lib.add(&w).unwrap().join(library::TAKES).join("1");
        std::fs::create_dir_all(&take).unwrap();
        drop(lib);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(base.clone()));
        let (first, last) = (["Customer", "Strap"], ["Strap", "Customer"]);
        for (listed, printed) in [(true, &first[..]), (false, &["Strap"]), (true, &last)] {
            if let Ok(Some(l)) = &mut app.library {
                let _ = match listed {
                    true => l.add_field("Customer"),
                    false => l.remove_field("Customer"),
                };
            }
            let w = app.watch_filed(&take).unwrap().watch;
            let labels: Vec<&str> = w.fields.iter().map(|f| f.label.as_str()).collect();
            assert_eq!(labels, printed);
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The report picked in the menu is the one made, with the shop, its
    /// logo and paper, the watch's fields and photos, and the take's.
    #[test]
    fn the_report_picked_is_made_with_the_shop_and_the_watch() {
        let base = std::env::temp_dir().join(format!("tg-app-picked-{}", std::process::id()));
        let (root, take) = library_with_a_test(&base);
        let entry = take.parent().unwrap().parent().unwrap();
        let photo = image::RgbImage::from_pixel(60, 20, image::Rgb([9, 99, 9]));
        std::fs::create_dir_all(entry.join(library::PHOTOS)).unwrap();
        (photo.save(entry.join(library::PHOTOS).join("dial.png"))).unwrap();
        let movement = base.join("movement.png");
        image::RgbImage::new(30, 50).save(&movement).unwrap();
        timegrapher_core::take_note::add_photos(&take, &[movement]).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        app.reports = report_cards::Reports::at(Some(base.join("reports.json")));
        app.reports.region = Paper::Letter;
        let logo = base.join("logo.png");
        image::RgbImage::new(40, 30).save(&logo).unwrap();
        app.logo_picked(&logo);
        let mut full = Template::new("For Me");
        full.tick("Purchase Price", true);
        (full.watch_photos, full.take_photos) = (true, true);
        let made_up = full.clone();
        (app.reports).change(report_cards::Card::New, |s| {
            s.shop.name = "Example Repair".into();
            s.shop.paper = Some(Paper::A4);
            s.save(made_up, None)
        });
        app.ask_watch_report(take.clone(), "For Me");
        let to = base.join("full.pdf");
        let asked = std::sync::Mutex::new(app);
        assert!(crate::pick::answer(&asked, |_, _| vec![to.clone()]));
        let mut app = asked.into_inner().unwrap();
        made(&mut app);
        let pdf = std::fs::read(to).unwrap();

        // Core makes the same bytes from what should have been given it.
        let filed = app.watch_filed(&take).unwrap();
        assert_eq!(filed.photos.len(), 1);
        let shop = app.reports.kept.as_ref().unwrap().shop.clone();
        let about = About {
            watch: Some(&filed.watch),
            photos: &filed.photos,
            take_photos: &timegrapher_core::take_note::photos(&take),
            report: &full,
            shop: &shop,
            logo: app.reports.logo_path(),
            paper: Paper::Letter,
            names: app.position_names,
            read: &crate::photos::for_report,
        };
        assert!(about.logo.is_some() && shop.name == "Example Repair");
        let core = watch_report::report(&[take], 0, &about).unwrap();
        assert!(core.unread.is_empty(), "{:?}", core.unread);
        assert!(pdf == core.pdf, "not what was picked");
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/MediaBox [0 0 595."), "not A4");
        for size in [
            ("/Width 40", "/Height 30"),
            ("/Width 60", "/Height 20"),
            ("/Width 30", "/Height 50"),
        ] {
            assert!(text.contains(size.0) && text.contains(size.1), "{size:?}");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Letters the page has none for, and pictures it is without, are named,
    /// not left for the customer to find.
    #[test]
    fn the_status_bar_names_what_the_page_lacks() {
        let words = |missing: &str, unread: &[&str]| {
            let made = Report {
                pdf: Vec::new(),
                missing: missing.into(),
                unread: unread.iter().map(|u| u.to_string()).collect(),
            };
            saved_words(Path::new("a.pdf"), &made)
        };
        assert_eq!(words("", &[]), "Saved the watch report to a.pdf.");
        assert!(words("腕時", &[]).ends_with("found no font for: 腕 時."));
        let dial = "dial.jpg: it is damaged";
        assert!(words("", &[dial]).ends_with("a.pdf. It is without dial.jpg: it is damaged."));
    }

    /// With the reports kept unreadable nothing is asked, and it says so:
    /// the report might print what the user took off it.
    #[test]
    fn no_report_is_made_while_the_kept_ones_cant_be_read() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reports.kept = Err("not JSON".into());
        app.ask_watch_report(PathBuf::from("/nowhere/take"), "");
        let (said, error) = app.message.take().unwrap();
        assert!(error && said.contains("not JSON"), "{said}");
        assert!(app.take_picker().is_none());
        app.reports.kept = Ok(Default::default());
        app.ask_watch_report(PathBuf::from("/nowhere/take"), "Summary");
        assert!(app.take_picker().is_some());
    }
}
