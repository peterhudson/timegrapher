//! A finished guided test read again from its take's sound as saved,
//! exactly as `timegrapher session` reads that take, so its table and its
//! saved results are the figures a reopen and the command line give
//! (#1958). One read of the saved sound, by core's own reading of each
//! entry ([`take_context::measure_entries`]). And its marks kept with its take
//! ([`test_marks::FILE`]), brought back when the take is opened, so a
//! reopened test shows its Settling, Before Test and Not Used as it did
//! while it ran (#1957).

use super::*;
use timegrapher_core::stop::Stop;
use timegrapher_core::take::{self, EntryError};
use timegrapher_core::test_marks::{self, Mark, Marked, TestMarks};

/// What a test's read again gives: each position measured, in order; or
/// why it failed.
pub(super) type Saved = Result<Vec<guided::SavedEntry>, String>;

/// The status bar once a finished test's saved take is analysed again
/// (Hugh 5 on #2067).
pub(super) const SAVED_READ_DONE: &str =
    "Analysed the saved take again: the test's figures are updated.";

/// The marks a take opened keeps of its test, as its file has them, and as
/// the strip shows them where its positions lie now, with the position the
/// watch was last moved to, as its recording noted it.
pub(super) type OpenedMarks = (TestMarks, Vec<(f64, f64, &'static str)>, Option<Position>);

/// A finished test's read again from its saved take, under way off the
/// window's thread.
pub(super) struct TestRead {
    /// When the test it reads began, so its figures go to no other.
    began_unix: f64,
    /// The take it reads, where its results are written again.
    dir: PathBuf,
    /// As the take is saved, so its results are written into it: not on a
    /// lift or masks changed since, which the next save writes.
    as_saved: bool,
    rx: std::sync::mpsc::Receiver<Saved>,
}

/// Each entry of the take saved in `dir`, read as `timegrapher session`
/// reads it on `settings`.
pub(super) fn read_entries(
    dir: &Path,
    m: &Manifest,
    settings: &take::EntrySettings,
) -> Vec<Result<take::EntryRead, EntryError>> {
    timegrapher_core::take_context::measure_entries(
        dir,
        m,
        settings,
        take::usb,
        |first| take::correction_for(m, first, None, None),
        |_, _| {},
    )
}

/// [`read_entries`] for a finished test: one with no reading, as one too
/// short with its masks, says why in its place, and the others are read all
/// the same (#4209).
pub(super) fn read_test(dir: &Path, m: &Manifest, settings: &take::EntrySettings) -> Saved {
    let read = read_entries(dir, m, settings).into_iter();
    read.map(|r| match r {
        Ok(r) => Ok(Ok((r.measurement.measured_s(), r.log.bph, r.measurement))),
        Err(EntryError::NoReading(why)) => Ok(Err(why.to_string())),
        Err(EntryError::Failed(why)) => Err(why),
    })
    .collect()
}

/// [`read_test`] of a take whose every entry has a reading.
#[cfg(test)]
pub(super) fn read_saved(
    dir: &Path,
    m: &Manifest,
    settings: &take::EntrySettings,
) -> Result<Vec<(f64, u32, timegrapher_core::session::Measurement)>, String> {
    read_test(dir, m, settings)?.into_iter().collect()
}

impl TimegrapherApp {
    /// Once a take is saved into `dir`, not streamed there: a finished
    /// test whose figures are still the listening's is read again from
    /// that take as saved, its sound or its analysis alone (#2070), in the
    /// background. A save again while it is read starts the reading over on
    /// what that save wrote (Vernon on #2067), and a full save after Save
    /// Analysis Only reads it from the sound that one keeps (Hugh 5 on
    /// #2080).
    pub(super) fn read_test_again(&mut self, dir: &Path, streamed: super::Streamed) {
        if streamed != super::Streamed::No {
            return;
        }
        let Ok(Some((m, _))) = read_manifest(dir) else {
            return;
        };
        // Masked while it was being saved: it is read once a save has the
        // masks on show (#4023).
        let masks =
            |m: &Manifest| -> Vec<_> { m.recordings.iter().map(|r| r.masked.clone()).collect() };
        if masks(&m) != masks(&self.take_manifest()) {
            return;
        }
        let reads = (self.bench.test.guided.as_ref()).is_some_and(|t| match t.saved_read {
            guided::SavedRead::Pending
            | guided::SavedRead::Reading
            | guided::SavedRead::Failed(_) => true,
            guided::SavedRead::Read => t.from_kept,
            guided::SavedRead::NotRead => false,
        });
        if reads {
            self.start_test_read(dir, m, true);
        }
    }

    /// A finished test read from its saved take whose lift or masks have
    /// changed since: read from that take again on those now on show, as
    /// reopening it would, one reading at a time (#4166). Where that take
    /// can't be read, its figures are the listening's, and its table says
    /// so, until the next save (#4196).
    fn read_changed_test(&mut self) {
        let Some(t) = (self.bench.test.guided.as_mut()).filter(|t| t.saved_read_due) else {
            return;
        };
        t.saved_read_due = false;
        // Another save's reading is on its way, or none to read from.
        if t.saved_read != guided::SavedRead::Pending {
            return;
        }
        if let Err(why) = self.read_saved_as_shown() {
            if let Some(t) = self.bench.test.guided.as_mut() {
                t.saved_read = guided::SavedRead::Failed(why);
            }
        }
    }

    /// Start reading the finished test again from its saved take on what is
    /// now on show, or why that can't be.
    fn read_saved_as_shown(&mut self) -> Result<(), String> {
        const GONE: &str = "it isn't where it was saved";
        let kept = (self.bench.test.guided.as_ref()).is_some_and(|t| t.from_kept);
        let keeping = &self.bench.keeping;
        let dir = match keeping.analysis_kept_to.as_ref().filter(|_| kept) {
            Some((dir, _)) => dir.clone(),
            None => (self.bench.session.saved_to()).ok_or(GONE)?.to_path_buf(),
        };
        let (mut m, _) = read_manifest(&dir)?.ok_or(GONE)?;
        // The calibre, its escapement and the masks as the next save has them.
        let shown = self.take_manifest();
        if shown.recordings.len() != m.recordings.len() {
            return Err("it doesn't hold all that was heard".into());
        }
        for (e, now) in m.recordings.iter_mut().zip(&shown.recordings) {
            e.masked.clone_from(&now.masked);
        }
        let m = Manifest {
            recordings: m.recordings,
            audio: m.audio,
            ..shown
        };
        self.start_test_read(&dir, m, false);
        Ok(())
    }

    /// Read the finished test on the Bench from the take in `dir`, as
    /// session file `m` lists it, in the background; `as_saved` as
    /// [`TestRead::as_saved`].
    fn start_test_read(&mut self, dir: &Path, m: Manifest, as_saved: bool) {
        let settings = self.entry_settings(&m);
        let Some(t) = self.bench.test.guided.as_mut() else {
            return;
        };
        t.saved_read = guided::SavedRead::Reading;
        t.saved_read_due = false;
        t.from_kept = timegrapher_core::analysis_take::is_analysis_only(dir);
        let (tx, rx) = std::sync::mpsc::channel();
        let read_dir = dir.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("test read again".into())
            .spawn(move || {
                let _ = tx.send(read_test(&read_dir, &m, &settings));
            });
        if let Err(e) = spawned {
            t.saved_read = guided::SavedRead::Failed(e.to_string());
            return;
        }
        self.bench.results.bg.test_read = Some(TestRead {
            began_unix: t.began_unix,
            dir: dir.to_path_buf(),
            as_saved,
            rx,
        });
    }

    /// Whether a finished test's take in `root` is being read again: its
    /// results are written into it once it is in, so Move Watches… waits
    /// (Felix 135 on #2725).
    pub(super) fn test_read_under(&self, root: &Path) -> bool {
        (self.bench.results.bg.test_read.as_ref()).is_some_and(|r| r.dir.starts_with(root))
    }

    /// A read again of the take in `dir` under way, for a test.
    #[cfg(test)]
    pub(super) fn test_read_of(&mut self, dir: &Path) {
        self.bench.results.bg.test_read = Some(TestRead {
            began_unix: 0.0,
            dir: dir.to_path_buf(),
            as_saved: true,
            rx: std::sync::mpsc::channel().1,
        });
    }

    /// The test read again, once it is in: its figures replace the
    /// listening's, and its results are written into its take again.
    /// Where it failed, the table and the results say the figures are
    /// the listening's.
    pub(super) fn poll_test_read(&mut self) {
        use std::sync::mpsc::TryRecvError;
        // Nothing lands while a save is written: one of the same take
        // starts the reading over once it is done.
        if self.bench.keeping.saving.is_some() {
            return;
        }
        let Some(job) = self.bench.results.bg.test_read.as_ref() else {
            return self.read_changed_test();
        };
        let saved = match job.rx.try_recv() {
            Ok(s) => s,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it stopped part way".to_string()),
        };
        let Some(TestRead {
            began_unix,
            dir,
            as_saved,
            ..
        }) = self.bench.results.bg.test_read.take()
        else {
            return;
        };
        let Some(t) =
            self.bench.test.guided.as_mut().filter(|t| {
                t.began_unix == began_unix && t.saved_read == guided::SavedRead::Reading
            })
        else {
            return;
        };
        match saved.and_then(|s| t.take_saved(s)) {
            Ok(()) if as_saved => self.done_msg(SAVED_READ_DONE.into()),
            Ok(()) => {}
            Err(why) => t.saved_read = guided::SavedRead::Failed(why),
        }
        if !as_saved {
            return;
        }
        let dir = self.results_dir(dir);
        self.write_results_into(&dir);
    }

    /// Where a test read again from the take saved in `read` writes its
    /// results: where the take is now, which may have moved while it was
    /// read (Desmond on #2067); its analysis alone is a take of its own.
    pub(super) fn results_dir(&self, read: PathBuf) -> PathBuf {
        if (self.bench.test.guided.as_ref()).is_some_and(|t| t.from_kept) {
            return read;
        }
        self.bench
            .session
            .saved_to()
            .map_or(read, Path::to_path_buf)
    }

    /// The test's results written into the take saved in `dir` again, each
    /// file whole or not at all.
    fn write_results_into(&mut self, dir: &Path) {
        let written = self.results_files().and_then(|files| {
            files.iter().try_for_each(|(name, bytes)| {
                timegrapher_core::library::write_atomic(&dir.join(name), bytes)
                    .map_err(|e| format!("Couldn't write {name}: {e}"))
            })
        });
        match written {
            // The take as saved holds these results now (#2106).
            Ok(()) if self.bench.session.saved_to() == Some(dir) => {
                let kept = self.save_metadata().full_wind;
                self.bench.session.results_saved(kept);
            }
            Ok(()) => {}
            Err(e) => self.error(e),
        }
    }
}

/// The guided test kind a take's marks name, and back.
fn test_of(kind: guided::Kind) -> test_marks::Test {
    match kind {
        guided::Kind::Positions => test_marks::Test::Positions,
        guided::Kind::Poise => test_marks::Test::DynamicPoise,
        guided::Kind::Complication => test_marks::Test::Complication,
    }
}

fn kind_of(test: test_marks::Test) -> guided::Kind {
    match test {
        test_marks::Test::Positions => guided::Kind::Positions,
        test_marks::Test::DynamicPoise => guided::Kind::Poise,
        test_marks::Test::Complication => guided::Kind::Complication,
    }
}

/// What a stretch the test marked was, from the words the strip gives it.
fn mark_of(words: &str) -> Mark {
    match words {
        guided::BEFORE_TEST => Mark::BeforeTest,
        guided::SETTLING => Mark::Settling,
        _ => Mark::NotUsed,
    }
}

/// The words the strip gives a stretch the test `kind` marked `mark`.
fn words_of(mark: Mark, kind: guided::Kind) -> &'static str {
    match mark {
        Mark::BeforeTest => guided::BEFORE_TEST,
        Mark::Settling => guided::SETTLING,
        Mark::NotUsed => kind.not_used(),
    }
}

/// The marks `marks` kept with a take, as the strip shows a test's.
fn unused_of(marks: &TestMarks) -> Vec<(f64, f64, &'static str)> {
    let kind = kind_of(marks.test);
    marks
        .marks
        .iter()
        .map(|m| (m.start_s, m.end_s, words_of(m.mark, kind)))
        .collect()
}

impl TimegrapherApp {
    /// The test marks file among a take's results files, so the test opens
    /// again as it ran (#1957).
    pub(super) fn test_marks_file(&self) -> Option<(&'static str, Vec<u8>)> {
        let m = self.test_marks()?;
        Some((timegrapher_core::test_marks::FILE, m.to_json().into_bytes()))
    }

    /// The guided test's marks for its take's files, in the saved sound's
    /// own seconds; none with no test, or nothing yet in the sound.
    pub(super) fn test_marks(&self) -> Option<TestMarks> {
        let t = self.bench.test.guided.as_ref()?;
        let now = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        let audio = |a: f64, b: f64| -> Option<(f64, f64)> {
            let (a, b) = (
                self.bench.session.audio_of(a)?,
                self.bench.session.audio_of(b)?,
            );
            (b > a).then_some((a, b))
        };
        let marks: Vec<Marked> = t
            .unused(now)
            .into_iter()
            .filter_map(|(a, b, words)| {
                let (start_s, end_s) = audio(a, b)?;
                Some(Marked {
                    start_s,
                    end_s,
                    mark: mark_of(words),
                })
            })
            .collect();
        // Each stretch measured is its step's, in order: its stop goes
        // with it, kept where a stop is not a named position (#3062).
        let (stops, measured): (Vec<Stop>, Vec<(f64, f64)>) = t
            .measured(now)
            .into_iter()
            .zip(t.stops())
            .filter_map(|((a, b), stop)| Some((stop.clone(), audio(a, b)?)))
            .unzip();
        (!marks.is_empty() || !measured.is_empty()).then(|| {
            let m = TestMarks::new(test_of(t.kind), marks, measured);
            m.clone().with_stops(stops).unwrap_or(m)
        })
    }

    /// A take opened from `dir`: its guided test's marks back on the
    /// strip, where it kept them. One whose file can't be read says so
    /// and opens as a take without them.
    pub(super) fn load_test_marks(&mut self, dir: &Path) {
        match TestMarks::read(dir) {
            Ok(Some(m)) => {
                self.bench.test.guided_unused = unused_of(&m);
                self.bench.test.guided_measured.clone_from(&m.measured);
                let moves = timegrapher_core::recorder::recorded_setup(dir).map(|r| r.moves);
                let left_in = moves.and_then(|m| Position::from_name(&m.last()?.1));
                self.bench.results.bg.opened_marks =
                    Some((m, self.bench.test.guided_unused.clone(), left_in));
            }
            Ok(None) => {}
            Err(e) => self.info_msg(format!("The test's marks weren't read: {e}")),
        }
    }

    /// An opened test's marks run to its sound's end, `end_s`
    /// ([`TestMarks::run_to`]), as after Stop.
    pub(super) fn end_test_marks(&mut self, end_s: f64) {
        if !self.marks_opened() {
            return;
        }
        if let Some((kept, shown, _)) = self.bench.results.bg.opened_marks.as_mut() {
            kept.run_to(end_s);
            *shown = unused_of(kept);
            self.bench.test.guided_unused.clone_from(shown);
        }
    }

    /// An opened test's marks put where the take's positions lie now, a
    /// change dragged since, saved or not, taking them with it
    /// ([`TestMarks::placed`], #4326).
    pub(super) fn place_test_marks(&mut self) {
        if !self.marks_opened() {
            return;
        }
        let entries: Vec<_> = (self.opened_entries().into_iter())
            .map(|(start, end, _)| (start.unwrap_or(0.0), end))
            .collect();
        if let Some((kept, shown, _)) = self.bench.results.bg.opened_marks.as_mut() {
            let now = kept.placed(&entries);
            *shown = unused_of(&now);
            self.bench.test.guided_unused.clone_from(shown);
            self.bench.test.guided_measured = now.measured;
        }
    }

    /// Whether the test marks on show came with a take opened, not from a
    /// test on the Bench: what each stretch was is then the marks' word,
    /// over the settling the session file's gaps give.
    pub(super) fn marks_opened(&self) -> bool {
        self.bench.test.guided.is_none()
            && !self.bench.test.guided_unused.is_empty()
            && (self.bench.results.bg.opened_marks.as_ref())
                .is_some_and(|(_, marks, _)| *marks == self.bench.test.guided_unused)
    }

    /// On the take of a test stopped while a position settled, opened: that
    /// position, which its session file doesn't list, as nothing of it was
    /// measured (#4406).
    pub(super) fn opened_settling_in(&self) -> Option<Position> {
        self.opened_as_ran()?;
        self.stopped_in_settle()?;
        self.bench.results.bg.opened_marks.as_ref()?.2
    }

    /// The Positions Test or Dynamic Poise Test whose take is on show, where
    /// it was stopped before any position was measured
    /// ([`TestMarks::none_measured`]), so its table is empty, as it was
    /// after Stop. Positions painted now, not saved yet, are read.
    pub(super) fn opened_unmeasured(&self) -> Option<guided::Kind> {
        let test = self.opened_as_ran()?;
        TestMarks::new(test, Vec::new(), self.bench.test.guided_measured.clone())
            .none_measured()
            .then_some(kind_of(test))
    }

    /// Whether the take on show is a Dynamic Poise Test's, opened again: its
    /// table is the test's own, not a free take's (#3775).
    pub(super) fn opened_poise_test(&self) -> bool {
        self.opened_as_ran() == Some(test_marks::Test::DynamicPoise)
    }

    /// The test whose take is on show, opened with its marks, while no
    /// position is painted on it.
    fn opened_as_ran(&self) -> Option<test_marks::Test> {
        let (marks, ..) = self.bench.results.bg.opened_marks.as_ref()?;
        let ran = self.marks_opened() && self.bench.session.recorded().is_none();
        ran.then_some(marks.test)
    }

    /// Every settling the engine culls ([`Self::settlings`]). On a
    /// test's take opened, whose marks say what each stretch was, the gaps
    /// the session file leaves between its entries are settling only where
    /// the test settled (#1957).
    pub(super) fn settlings_marked(&self) -> Vec<(f64, f64)> {
        let unused = &self.bench.test.guided_unused;
        let settling = self.settlings(self.latest_s());
        if !self.marks_opened() {
            return settling;
        }
        let marked = (unused.iter())
            .filter(|s| s.2 != guided::SETTLING)
            .map(|&(a, b, _)| (a, b));
        settling
            .iter()
            .flat_map(|&(a, b)| crate::strip::showing(a, b, marked.clone()))
            .collect()
    }

    /// On a test's take opened, what its marks say of a moment `at` that
    /// the session file leaves unread, in a gap or past its last position,
    /// and the test didn't settle in: the strip's own words, for the cards
    /// and the Tick Tock Profile (#3392, #3684).
    pub(super) fn not_used_at(&self, at: f64) -> Option<&'static str> {
        let past_the_last = || self.opened_end_s().is_some_and(|end| at > end);
        if !self.marks_opened()
            || (self.bench.session.settling_left(at).is_none() && !past_the_last())
        {
            return None;
        }
        (self.bench.test.guided_unused.iter())
            .find(|s| s.2 != guided::SETTLING && at >= s.0 && at < s.1)
            .map(|s| s.2)
    }
}
