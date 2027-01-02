//! A Positions Test's results, read again from its take where the take is
//! read at another lift angle, beat rate or escapement now than they were,
//! with other masks (#4223) or over other stretches (#4273): moved to a
//! watch with another, say; or by another engine, after an update (#4859),
//! or with another clock correction stored since (#4872). The Watches
//! list's row (#3691), the pane of a 24 hour half or a test of positions
//! picked opened (#3696), and a 24 hour half's full-wind test (#4224) show
//! these; the pane follows a lift angle or beat rate picked on the Calibre
//! card too (#4211, #4225).
//! `positions-test.json` stays as the test wrote it.

use super::*;
use timegrapher_core::escapement::Escapement;
use timegrapher_core::recorder;
use timegrapher_core::session::{BeatErrorSource, Position as Stand};
use timegrapher_core::take::{EntryError, EntrySettings};
use timegrapher_core::test_marks::TestMarks;

/// The results of the take opened, being read again for its pane.
pub(super) struct ResultsAgain {
    dir: PathBuf,
    /// And whether its own figures are still those the test kept.
    rx: std::sync::mpsc::Receiver<Result<(guided::FullWind, bool), String>>,
}

/// The results the test kept in the take folder `dir`.
pub(super) fn kept(dir: &Path) -> Result<guided::FullWind, String> {
    let file = dir.join(guided::RESULTS_FILE);
    std::fs::read_to_string(&file)
        .map_err(|e| e.to_string())
        .and_then(|t| guided::FullWind::from_json(&t))
        .map_err(|e| format!("{}: {e}", file.display()))
}

/// Whether the results kept with the take in `dir` were read at another
/// lift angle, beat rate or escapement than its session file gives now, or
/// with other masks, or over other stretches than its test marks say it
/// measured; or were never read from the take as it was last saved
/// ([`guided::FullWind::listened`]), when nothing says what they were read
/// at (#4490); or by another engine ([`guided::FullWind::engine`], #4859),
/// or with another clock correction known for its input ([`stale`]).
/// Not where a file can't be read, or doesn't say, nor for the
/// last three with other positions listed ([`lists_same`]): they can't be
/// read as the test's.
pub(super) fn outdated(dir: &Path) -> bool {
    let (Ok(full), Ok(Some((m, _)))) = (kept(dir), read_manifest(dir)) else {
        return false;
    };
    let Ok(now) = library::own_settings(&m) else {
        return false;
    };
    let against = full.against.as_deref();
    let another_reading = lists_same(&full, &m)
        && (stale(&full, dir) || against.is_some_and(|f| full_wind_due(f, dir, false)))
        && !recorder::some_sound_gone(dir);
    another_reading || read_otherwise(&full, dir, &m, &now, None)
}

/// Whether the same sound of the take in `dir`, read on the same settings,
/// can give other figures now than its results `full`: another engine read
/// them, or another clock correction is known for its input now, where
/// their rates could rest on one ([`guided::KeptRow::correction`], #4872).
fn stale(full: &guided::FullWind, dir: &Path) -> bool {
    full.engine != guided::engine() || corrected(full, dir)
}

/// [`stale`] by the correction alone.
fn corrected(full: &guided::FullWind, dir: &Path) -> bool {
    use timegrapher_core::take::KnownCorrection;
    let Ok(Some((m, _))) = read_manifest(dir) else {
        return false;
    };
    let mut rows = rows_read(full, &m);
    rows.any(|(k, e)| {
        let now = || e.iter().map(|e| KnownCorrection::now(dir, &m, e));
        (k.correction).is_some_and(|was| now().any(|now| now.is_ok_and(|now| now != was)))
    })
}

/// Whether the full-wind test `against` of the half in `dir` is to be read
/// again: [`stale`] by its own take. With that gone, its input isn't known:
/// then where the half is read on another correction now (`half_corrected`)
/// and this test's rates could rest on one too (Norm 268 on #4872).
fn full_wind_due(against: &guided::FullWind, dir: &Path, half_corrected: bool) -> bool {
    against.engine != guided::engine()
        || match full_wind_take(dir, against) {
            Some((take, _)) => corrected(against, &take),
            None => half_corrected && against.positions.iter().any(|k| k.correction.is_some()),
        }
}

/// The take of the full-wind test `against`, beside the half's in `dir`,
/// and the results kept with it.
fn full_wind_take(dir: &Path, against: &guided::FullWind) -> Option<(PathBuf, guided::FullWind)> {
    guided::full_winds(dir.parent()?).find(|(_, f)| f.same_test(against))
}

/// The sound cards the 24 hour half in `dir` and its full-wind test, where
/// its take is beside it, were recorded on, that one first.
pub(super) fn cards(dir: &Path, half: &guided::FullWind) -> guided::Cards {
    let full = (half.against.as_deref()).and_then(|f| full_wind_take(dir, f));
    [full.and_then(|(take, _)| card(&take)), card(dir)]
}

/// The sound card the take in `dir` was recorded on.
pub(super) fn card(dir: &Path) -> Option<clockstore::InputId> {
    clockstore::recorded_on(&dir.join(timegrapher_core::take::RECORD))
}

/// Whether the take in `dir`, session file `m`, read on `now`, is read
/// otherwise than its results `full` were, but for what [`stale`]
/// asks. `picked`, where given, is the beat rate on the cards, none inside
/// for Auto: the take may not hold it yet.
fn read_otherwise(
    full: &guided::FullWind,
    dir: &Path,
    m: &Manifest,
    now: &EntrySettings,
    picked: Option<Option<u32>>,
) -> bool {
    let calibre = Some(full.calibre.clone()).filter(|c| !c.is_empty());
    let then = Manifest {
        // The take's own goes with the calibre it was written for (#4491).
        escapement: m.escapement.filter(|_| calibre == m.calibre),
        calibre,
        ..m.clone()
    };
    let Ok(then) = library::own_settings(&then) else {
        return false;
    };
    let (now, then) = (&now.stream.analysis, &then.stream.analysis);
    let lift = (full.lift_angle_deg).is_some_and(|l| l != now.amplitude.lift_deg);
    let bph = matches!((full.bph, now.bph), (Some(then), Some(now)) if then != now);
    let masked = rows_read(full, m).any(|(k, e)| k.masked != masks_of(&e));
    let rate = match picked {
        // A file from before the lift angle was kept has no rate either.
        Some(picked) => full.lift_angle_deg.is_some() && picked != full.bph,
        None => full.bph.is_some() && recorder::auto_picked(dir),
    };
    let escapement = then.amplitude.escapement != now.amplitude.escapement
        || a_levers(full, now.amplitude.escapement);
    let moved = || matches!(TestMarks::read(dir), Ok(Some(t)) if t.moved_since(m));
    let another_read = lists_same(full, m) && (full.listened || moved());
    lift || bph || rate || masked || escapement || another_read
}

/// Whether `full` holds a beat error from the drop, which only a lever's
/// reading gives, where its take is read for `escapement` (#4491).
fn a_levers(full: &guided::FullWind, escapement: Escapement) -> bool {
    let mut sources = full.positions.iter().map(|k| k.beat_error_source);
    escapement.is_co_axial() && sources.any(|s| s == Some(BeatErrorSource::Drop))
}

/// Whether session file `m` lists the positions the test measured.
fn lists_same(full: &guided::FullWind, m: &Manifest) -> bool {
    full.entries_of(&listed(m)).is_some()
}

/// The positions session file `m` lists, in order.
fn listed(m: &Manifest) -> Vec<Option<Stand>> {
    let of = |e: &RecordingEntry| e.position.as_deref().and_then(Stand::parse);
    m.recordings.iter().map(of).collect()
}

/// Each row of `full` with the entries of session file `m` it was read from
/// ([`guided::FullWind::entries_of`]); where the file lists others, each
/// with the entry in its place.
fn rows_read<'a>(
    full: &'a guided::FullWind,
    m: &'a Manifest,
) -> impl Iterator<Item = (&'a guided::KeptRow, Vec<&'a RecordingEntry>)> {
    let in_place = || (0..m.recordings.len()).map(|i| vec![i]).collect();
    let entries = full.entries_of(&listed(m)).unwrap_or_else(in_place);
    let of = |e: Vec<usize>| e.into_iter().map(|i| &m.recordings[i]).collect();
    full.positions.iter().zip(entries.into_iter().map(of))
}

/// The masks of `entries`: one's as they are, several's each once.
fn masks_of(entries: &[&RecordingEntry]) -> Vec<[f64; 2]> {
    if let [one] = entries {
        return one.masked.clone();
    }
    let mut masks: Vec<[f64; 2]> = Vec::new();
    for &mask in entries.iter().flat_map(|e| &e.masked) {
        if !masks.contains(&mask) {
            masks.push(mask);
        }
    }
    masks
}

/// Note in `full` the masks session file `m` gives each of its positions,
/// as its figures were read with them.
pub(super) fn note_masks(full: &mut guided::FullWind, m: &Manifest) {
    let masks: Vec<_> = rows_read(full, m).map(|(_, e)| masks_of(&e)).collect();
    for (row, masks) in full.positions.iter_mut().zip(masks) {
        row.masked = masks;
    }
}

/// The results kept with the take in `dir`, session file `m`, with each
/// position's figures read again from its sound on `settings`, as the
/// test read them once its take was saved ([`test_read::read_entries`]);
/// none for one with too little left to read. A full-wind test due is read
/// again with them ([`full_wind_due`]). Where nothing but what [`stale`]
/// asks differs, all stay as kept unless all that is due can be read again
/// from the same sound (Norm 268 on #4859). `picked`
/// is as in [`read_otherwise`].
pub(super) fn read_again(
    dir: &Path,
    m: &Manifest,
    settings: &EntrySettings,
    picked: Option<Option<u32>>,
) -> Result<guided::FullWind, String> {
    let kept = kept(dir)?;
    let otherwise = read_otherwise(&kept, dir, m, settings, picked);
    if !otherwise && recorder::some_sound_gone(dir) {
        return Ok(kept);
    }
    let (own, moved) = (stale(&kept, dir), corrected(&kept, dir));
    let read = figures_again(kept.clone(), dir, m, settings);
    let mut full = match read {
        Err(_) if !otherwise => return Ok(kept),
        read => read?,
    };
    if let Some(bph) = picked {
        full.bph = bph;
    }
    if let Some(against) = (full.against.as_mut()).filter(|f| full_wind_due(f, dir, moved)) {
        match full_wind_again(dir, against) {
            Some(now) => **against = now,
            None if otherwise => {}
            None => {
                return Ok(guided::FullWind {
                    full_wind_unread: own,
                    ..kept
                });
            }
        }
    }
    Ok(full)
}

/// The full-wind test `against` as its own take, beside the half's in
/// `dir`, is read now: none where that take isn't there, can't be read, or
/// has lost sound since.
fn full_wind_again(dir: &Path, against: &guided::FullWind) -> Option<guided::FullWind> {
    let (take, full) = full_wind_take(dir, against)?;
    let now = match outdated(&take) {
        true if recorder::some_sound_gone(&take) => return None,
        true => read_own(&take, None).ok()?,
        false => full,
    };
    (!stale(&now, &take)).then_some(now)
}

/// `full`, each position's figures read again ([`read_again`]).
fn figures_again(
    mut full: guided::FullWind,
    dir: &Path,
    m: &Manifest,
    settings: &EntrySettings,
) -> Result<guided::FullWind, String> {
    if !lists_same(&full, m) {
        return Err("its session file lists other stretches than the test measured".into());
    }
    let read = test_read::read_entries(dir, m, settings);
    if let Some(sphere) = full.sphere {
        let mut visits = Vec::new();
        for (e, (p, read)) in m.recordings.iter().zip(listed(m).into_iter().zip(&read)) {
            let measured = match read {
                Ok(r) => Some(&r.measurement),
                Err(EntryError::NoReading(_)) => None,
                Err(EntryError::Failed(why)) => return Err(why.clone()),
            };
            let (from, to) = (e.start_s.unwrap_or(0.0), e.end_s.unwrap_or(0.0));
            visits.extend(p.map(|p| (p, (from + to) / 2.0, measured)));
        }
        let (rows, whole) = guided::sphere_rows(sphere.positions, &visits);
        full.sphere = Some(whole);
        for (row, now) in full.positions.iter_mut().zip(rows) {
            *row = guided::KeptRow {
                stand_notes: std::mem::take(&mut row.stand_notes),
                ..now
            };
        }
        return Ok(read_now(full, dir, m, settings));
    }
    for (row, read) in full.positions.iter_mut().zip(read) {
        match read {
            Ok(r) => row.read(&r.measurement),
            Err(EntryError::NoReading(_)) => {
                *row = guided::KeptRow {
                    position: std::mem::take(&mut row.position),
                    stand_notes: std::mem::take(&mut row.stand_notes),
                    ..Default::default()
                }
            }
            Err(EntryError::Failed(why)) => return Err(why),
        }
    }
    Ok(read_now(full, dir, m, settings))
}

/// `full`, its figures just read from the take in `dir` on `settings`.
fn read_now(
    mut full: guided::FullWind,
    dir: &Path,
    m: &Manifest,
    settings: &EntrySettings,
) -> guided::FullWind {
    note_masks(&mut full, m);
    full.listened = false;
    full.engine = guided::engine();
    let now = &settings.stream.analysis;
    full.lift_angle_deg = Some(now.amplitude.lift_deg);
    full.bph = match recorder::auto_picked(dir) {
        true => None,
        false => now.bph.or(full.bph),
    };
    full
}

/// The lift angle and beat rate a take is on show at: none for the rate it
/// opened with, on Auto, and none inside for Auto picked since.
pub(super) type At = (f64, Option<Option<u32>>);

/// [`read_again`] on the take's own settings, `at` others where given.
pub(super) fn read_own(dir: &Path, at: Option<At>) -> Result<guided::FullWind, String> {
    read_for(dir, at, None)
}

/// [`read_own`], for `escapement` where given.
fn read_for(
    dir: &Path,
    at: Option<At>,
    escapement: Option<Escapement>,
) -> Result<guided::FullWind, String> {
    let (m, _) = read_manifest(dir)?.ok_or("it has no session file")?;
    let mut settings = library::own_settings(&m)?;
    if let Some(x) = escapement {
        settings.stream.analysis.amplitude.escapement = x;
    }
    if let Some((lift, bph)) = at {
        let a = &mut settings.stream.analysis;
        a.amplitude.lift_deg = lift;
        if let Some(bph) = bph {
            timegrapher_core::set_rate::set(a, bph, None, None);
        }
    }
    read_again(dir, &m, &settings, at.and_then(|(_, bph)| bph))
}

impl TimegrapherApp {
    /// Read the results of the take opened from `dir` again for its pane,
    /// on a thread of their own, `at` a lift angle and beat rate where given,
    /// for the escapement on show then too.
    pub(super) fn read_results_again(&mut self, dir: &Path, at: Option<At>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let base = dir.to_path_buf();
        let escapement = at.map(|_| self.escapement());
        std::thread::spawn(move || {
            let read = read_for(&base, at, escapement);
            let _ = tx.send(read.map(|full| {
                let as_kept = kept(&base).is_ok_and(|k| k.positions == full.positions);
                (full, as_kept)
            }));
        });
        let dir = dir.to_path_buf();
        self.bench.results.bg.results_as_kept = false;
        self.bench.results.bg.results_again = Some(ResultsAgain { dir, rx });
    }

    /// Take the opened take's results in once they are read. Where they
    /// can't be, the status bar says why and its pane shows This Take.
    pub(super) fn poll_results_again(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(r) = &self.bench.results.bg.results_again else {
            return self.read_results_as_on_show();
        };
        let read = match r.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("it stopped part way".into()),
            Ok(read) => read,
        };
        let dir = r.dir.clone();
        self.bench.results.bg.results_again = None;
        match read {
            Ok((full, as_kept)) => {
                self.bench.results.bg.results_as_kept = as_kept;
                // A file from before the lift angle was kept has no rate
                // either, and doesn't say it was on Auto.
                let on_auto = full.bph.is_none() && full.lift_angle_deg.is_some();
                self.bench.results.bg.results_on_auto = on_auto;
                self.bench.test.guided_saved = Some(full);
                self.saved_test_wind(&dir);
                // Another lift or rate picked while they were read.
                self.read_results_as_on_show();
            }
            Err(why) => self.error(format!("The test's results couldn't be read again: {why}")),
        }
    }

    /// Whether the opened take's results on show were read at another lift
    /// angle (#4211) or beat rate (#4225) than the take is on show at, or
    /// for a lever where it is a co-axial (#4491).
    pub(super) fn results_at_old_settings(&self) -> bool {
        let Some(full) = self.bench.test.guided_saved.as_ref() else {
            return false;
        };
        let take = &self.bench.take;
        let lift = full.lift_angle_deg.is_some_and(|l| l != take.lift_deg);
        let bph = match (full.bph, take.bph) {
            (Some(then), Some(now)) => then != now,
            (Some(_), None) => take.auto_picked,
            (None, Some(_)) => self.bench.results.bg.results_on_auto,
            (None, None) => false,
        };
        self.take_on_show().is_some() && (lift || bph || a_levers(full, self.escapement()))
    }

    /// Read them again at those, where they were.
    fn read_results_as_on_show(&mut self) {
        if !self.results_at_old_settings() {
            return;
        }
        if let Some(take) = self.take_on_show() {
            let dir = take_dir(&take).unwrap_or(&take);
            self.bench.test.guided_saved = None;
            self.read_results_again(dir, Some(self.at_on_show()));
        }
    }

    /// The lift angle and beat rate the take on show is on show at.
    pub(super) fn at_on_show(&self) -> At {
        let take = &self.bench.take;
        let bph = (take.bph.is_some() || take.auto_picked).then_some(take.bph);
        (take.lift_deg, bph)
    }

    /// Whether the opened take's results are being read again, or about to
    /// be.
    pub(super) fn results_reading(&self) -> bool {
        self.bench.results.bg.results_again.is_some() || self.results_at_old_settings()
    }

    /// Whether they are, from a take in `root`: its sound is open.
    pub(super) fn results_reading_under(&self, root: &Path) -> bool {
        let again = &self.bench.results.bg.results_again;
        again.as_ref().is_some_and(|r| r.dir.starts_with(root))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::take_readings::poise_rows::PoiseRow;
    use timegrapher_core::synth::{generate, SynthConfig};

    /// A 40 s stretch of each position in a take at 21600 bph and `lift`.
    pub(in crate::app) fn session(lift: f64, positions: &[&str]) -> String {
        let entries = positions.iter().enumerate().map(|(i, p)| {
            let (a, b) = (i * 40, i * 40 + 40);
            format!("[[recording]]\nfile = \".\"\nposition = \"{p}\"\nstart_s = {a}\nend_s = {b}\n")
        });
        let entries: String = entries.collect();
        format!("watch = \"Kermit\"\nbph = 21600\nlift = {lift}\n\n{entries}")
    }

    /// A finished test's take in `dir`, Dial Up and Dial Down, its results
    /// read at a lift of 46°: those results.
    pub(in crate::app) fn finished(dir: &Path) -> guided::FullWind {
        std::fs::create_dir_all(dir).unwrap();
        let file = dir.join(timegrapher_core::take::MANIFEST);
        std::fs::write(file, session(46.0, &["DU", "DD"])).unwrap();
        let cfg = SynthConfig {
            bph: 21_600,
            duration_s: 80.0,
            ..Default::default()
        };
        let swing = |t: f64| if t < 40.0 { 280.0 } else { 260.0 };
        let audio = generate(&cfg, swing, |_| 0.0);
        timegrapher_core::audio::write_wav(&dir.join("take_part01-001.wav"), &audio).unwrap();
        let empty = guided::FullWind {
            began_utc: "2026-12-23T04:00:00.000Z".into(),
            bph: Some(21_600),
            lift_angle_deg: Some(46.0),
            positions: ["DU", "DD"].map(kept_row).to_vec(),
            ..plan_run::tests::full_wind(0.0)
        };
        let file = dir.join(guided::RESULTS_FILE);
        std::fs::write(&file, empty.to_json()).unwrap();
        let full = read_own(dir, None).unwrap();
        std::fs::write(&file, full.to_json()).unwrap();
        full
    }

    fn kept_row(position: &str) -> guided::KeptRow {
        guided::KeptRow {
            position: position.into(),
            ..Default::default()
        }
    }

    /// A 24 hour half's take opened where it is read at another lift angle
    /// now: its pane waits, then shows its results read again, the
    /// full-wind test's as they were. Where they can't be read, the status
    /// bar says why, and never the old ones show (#3696).
    #[test]
    fn an_opened_half_reads_at_its_new_watchs_lift() {
        let dir = std::env::temp_dir().join(format!("otg-again-half-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let full = finished(&dir);
        let half = guided::FullWind {
            wind_h: Some(24.0),
            against: Some(Box::new(full.clone())),
            ..full.clone()
        };
        std::fs::write(dir.join(guided::RESULTS_FILE), half.to_json()).unwrap();
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.load_reserve(&dir);
        assert_eq!(app.positions_saved(), Some(&half), "read as it was");
        let mut open = |lift: f64, positions: &[&str]| {
            std::fs::write(&manifest, session(lift, positions)).unwrap();
            app.load_reserve(&dir);
            let waits = app.positions_saved().is_none()
                && app.repaint_every().is_some()
                && app.take_refusal(&dir, false).is_some_and(|b| b.ends)
                && app.move_wait(&dir) == Some(library_folder::TEST_READING_INSIDE);
            assert!(waits, "being read");
            let began = Instant::now();
            while app.results_reading() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(10));
                app.poll();
            }
            (app.positions_saved().cloned(), app.message.take())
        };
        let again = open(53.0, &["DU", "DD"]);
        let failed = open(53.0, &["DU"]);
        // Read at another beat rate alone.
        let faster = guided::FullWind {
            bph: Some(28_800),
            ..half.clone()
        };
        std::fs::write(dir.join(guided::RESULTS_FILE), faster.to_json()).unwrap();
        let (slower, _) = open(46.0, &["DU", "DD"]);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
        let (Some(again), None) = again else {
            panic!("{again:?}");
        };
        assert_eq!(again.lifts(), [Some(46.0), Some(53.0)]);
        assert_eq!(again.against, half.against);
        for (now, was) in again.positions.iter().zip(&half.positions) {
            let (now, was) = (now.amplitude_deg.unwrap(), was.amplitude_deg.unwrap());
            assert!(now > was + 20.0, "{was} {now}");
        }
        assert_eq!(slower, Some(half));
        assert_eq!(failed.0, None);
        let why = failed.1.expect("said").0;
        assert!(why.contains("lists other stretches"), "{why}");
    }

    /// An opened test's table follows a lift angle picked on the card, as
    /// the take reopens at it: none at the old lift from the pick on, and
    /// the last pick's where another came while it was read (#4211). Its
    /// kept results stay as the test wrote them.
    #[test]
    fn an_opened_tests_table_follows_a_lift_picked() {
        let dir = std::env::temp_dir().join(format!("otg-again-lift-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mine = guided::FullWind {
            stops: ["DU", "DD"]
                .map(|p| {
                    timegrapher_core::session::Position::parse(p)
                        .unwrap()
                        .into()
                })
                .to_vec(),
            ..finished(&dir)
        };
        let file = dir.join(guided::RESULTS_FILE);
        std::fs::write(&file, mine.to_json()).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&dir, false);
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
            app.positions_saved().cloned()
        };
        assert_eq!(read(&mut app).as_ref(), Some(&mine), "as the test kept it");
        app.pick_lift(50.0);
        assert!(app.positions_saved().is_none() && app.results_reading());
        app.poll();
        app.pick_lift(53.0);
        let at_53 = read(&mut app).expect("read again");
        assert_eq!(at_53, read_own(&dir, Some((53.0, None))).unwrap());
        assert_eq!(at_53.lift_angle_deg, Some(53.0));
        for (now, was) in at_53.positions.iter().zip(&mine.positions) {
            let (now, was) = (now.amplitude_deg.unwrap(), was.amplitude_deg.unwrap());
            assert!(now > was + 20.0, "{was} {now}");
        }
        app.pick_lift(46.0);
        assert_eq!(read(&mut app).as_ref(), Some(&mine), "picked back");
        assert_eq!(kept(&dir).unwrap(), mine, "its file");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// So does a beat rate picked, and Auto: a test taken at a rate its
    /// watch doesn't beat at gets its figures (#4225).
    #[test]
    fn an_opened_tests_table_follows_a_beat_rate_picked() {
        let dir = std::env::temp_dir().join(format!("otg-again-rate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut mine = finished(&dir);
        mine.stops = (["DU", "DD"].iter())
            .map(|p| {
                timegrapher_core::session::Position::parse(p)
                    .unwrap()
                    .into()
            })
            .collect();
        let right = mine.clone();
        // As it was taken: at 28800, with no figures.
        mine.bph = Some(28_800);
        mine.positions = ["DU", "DD"].map(kept_row).to_vec();
        std::fs::write(dir.join(guided::RESULTS_FILE), mine.to_json()).unwrap();
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        let wrong = session(46.0, &["DU", "DD"]).replace("21600", "28800");
        std::fs::write(&manifest, wrong).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&dir, false);
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
            app.positions_saved().cloned()
        };
        assert_eq!(read(&mut app).as_ref(), Some(&mine), "as the test kept it");
        app.pick_bph(Some(21_600));
        assert_eq!(read(&mut app).as_ref(), Some(&right));
        app.pick_bph(None);
        let auto = read(&mut app).expect("read again");
        assert_eq!(auto.bph, None);
        for (now, set) in auto.positions.iter().zip(&right.positions) {
            let (now, set) = (now.rate_s_per_day.unwrap(), set.rate_s_per_day.unwrap());
            assert!((now - set).abs() < 0.5, "{set} {now}");
        }
        // Auto kept in the take: opened again, its table is Auto's.
        let json = r#"{"lift_deg": 46.0, "bph": 28800}"#;
        std::fs::write(dir.join("session.json"), json).unwrap();
        let pick = library::TakePick {
            bph: Some(None),
            ..Default::default()
        };
        library::keep_take_pick(&dir, &pick, &Default::default()).unwrap();
        app.open_recording(&dir, false);
        assert_eq!(read(&mut app), Some(auto));
        // Then a rate that can't be kept.
        app.pick_bph(Some(28_800));
        let wrong = read(&mut app).expect("read again");
        assert_eq!(wrong.bph, Some(28_800), "a rate picked after Auto");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Auto picked where the take keeps its picks gives the table Auto's
    /// figures, though the take is read as the pick is written to it, and
    /// not the figures of the rate picked before (Walter 307 on #4259).
    #[test]
    fn auto_picked_after_a_rate_kept_in_the_take_gives_its_figures() {
        let base = std::env::temp_dir().join(format!("otg-again-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        let mut w = library::Watch::new("Kermit");
        (w.lift, w.bph) = (Some(46.0), Some(21_600));
        lib.add(&w).unwrap();
        let dir = lib.find("Kermit").unwrap().dir.join(library::TAKES);
        let dir = dir.join("test");
        drop(lib);
        let mut mine = finished(&dir);
        let stop = |p| timegrapher_core::session::Position::parse(p).unwrap();
        mine.stops = vec![stop("DU").into(), stop("DD").into()];
        std::fs::write(dir.join(guided::RESULTS_FILE), mine.to_json()).unwrap();
        let json = r#"{"lift_deg": 46.0, "bph": 21600}"#;
        std::fs::write(dir.join("session.json"), json).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        app.open_recording(&dir, false);
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
            app.positions_saved().cloned().expect("its table")
        };
        assert_eq!(read(&mut app), mine);
        app.pick_bph(Some(28_800));
        let wrong = read(&mut app);
        assert_eq!(wrong.positions[0].rate_s_per_day, None);
        app.pick_bph(None);
        let auto = read(&mut app);
        assert!(recorder::auto_picked(&dir), "kept in the take");
        assert_eq!(auto.bph, None);
        for (now, was) in auto.positions.iter().zip(&mine.positions) {
            let now = now.rate_s_per_day.expect("Auto's figures");
            assert!((now - was.rate_s_per_day.unwrap()).abs() < 0.5, "{now}");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// An opened 24 hour half's table says once that a co-axial's
    /// amplitudes are estimates, and a lever's never (#4286).
    #[test]
    fn an_opened_half_says_a_co_axials_amplitude_is_an_estimate() {
        let dir = std::env::temp_dir().join(format!("otg-again-estimate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let full = finished(&dir);
        let half = guided::FullWind {
            wind_h: Some(24.0),
            against: Some(Box::new(full.clone())),
            ..full
        };
        std::fs::write(dir.join(guided::RESULTS_FILE), half.to_json()).unwrap();
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        for (escapement, times) in [("swiss lever", 0), ("co-axial", 1)] {
            let text = session(46.0, &["DU", "DD"]);
            let text = format!("escapement = \"{escapement}\"\n{text}");
            std::fs::write(&manifest, text).unwrap();
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.open_recording(&dir, false);
            let began = Instant::now();
            let drawn = loop {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
                let drawn = poise_tests::draw(&mut app, Pane::PositionsTest);
                if drawn.contains("This Test, 24.0 h") && app.bench.recording.batch.is_none() {
                    break drawn;
                }
            };
            let drawn = drawn.split_whitespace().collect::<Vec<_>>().join(" ");
            let said = timegrapher_core::measure::COAXIAL_ESTIMATE_LONG;
            assert_eq!(drawn.matches(said).count(), times, "{escapement}: {drawn}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The session file in `dir` with `masks` on each of its entries.
    fn mask(dir: &Path, masks: &str) {
        let file = dir.join(timegrapher_core::take::MANIFEST);
        let text = std::fs::read_to_string(&file).unwrap();
        let on = format!("[[recording]]\nmasked = [{masks}]\n");
        std::fs::write(&file, text.replace("[[recording]]\n", &on)).unwrap();
    }

    /// A mask saved on an opened test is in its table and its row at once,
    /// and gone again once brought back: a position with under 10 s left has
    /// no figures, the other keeps its own. A test kept with a mask is read
    /// again once that is brought back (#4223).
    #[test]
    fn a_mask_saved_on_an_opened_test_is_in_its_results() {
        let dir = std::env::temp_dir().join(format!("otg-again-mask-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let du = timegrapher_core::session::Position::parse("DU").unwrap();
        let dd = timegrapher_core::session::Position::parse("DD").unwrap();
        let mine = guided::FullWind {
            stops: vec![du.into(), dd.into()],
            ..finished(&dir)
        };
        let file = dir.join(guided::RESULTS_FILE);
        std::fs::write(&file, mine.to_json()).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&dir, false);
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
            assert!(
                app.message.as_ref().is_none_or(|m| !m.1),
                "{:?}",
                app.message
            );
            app.positions_saved().cloned()
        };
        assert_eq!(read(&mut app).as_ref(), Some(&mine), "as the test kept it");
        app.set_masked(vec![(3.0, 38.0)]);
        app.save_marks();
        assert!(outdated(&dir), "its row reads it again");
        let masked = read(&mut app).expect("read again");
        assert_eq!(masked, read_own(&dir, None).unwrap());
        assert_eq!(masked.positions[0].rate_s_per_day, None);
        let left = masked.positions[1].amplitude_deg;
        assert!(left.is_some());
        assert_eq!(left, mine.positions[1].amplitude_deg);
        let mean = watches::test_summary(&masked).1;
        assert_eq!(mean, [None; 3], "one position has no average");
        // Another lift, with that mask.
        app.pick_lift(53.0);
        let at_53 = read(&mut app).expect("read at it");
        assert!(at_53.positions[1].amplitude_deg.unwrap() > left.unwrap() + 20.0);
        app.pick_lift(46.0);
        app.set_masked(Vec::new());
        app.save_marks();
        assert_eq!(read(&mut app).as_ref(), Some(&mine), "brought back");
        // Kept with the mask, brought back since.
        std::fs::write(&file, masked.to_json()).unwrap();
        assert!(outdated(&dir), "read with a mask since brought back");
        mask(&dir, "[3.0, 38.0]");
        assert!(!outdated(&dir), "read with this mask");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A change of position dragged on an opened test and saved is in its
    /// table and its row at once, and they are the test's own again once it
    /// is dragged back. Its kept results stay as the test wrote them (#4273).
    #[test]
    fn a_change_dragged_on_an_opened_test_is_in_its_results() {
        use timegrapher_core::test_marks::{Mark, Marked, Test, FILE};
        let dir = std::env::temp_dir().join(format!("otg-again-drag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        finished(&dir);
        // As a test saves it: Dial Down after 10 s of settling, to the end.
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        let text = session(46.0, &["DU", "DD"])
            .replace("start_s = 40", "start_s = 50")
            .replace("position =", "settle_s = 0.0\nposition =");
        std::fs::write(&manifest, text).unwrap();
        let settling = Marked {
            start_s: 40.0,
            end_s: 50.0,
            mark: Mark::Settling,
        };
        let measured = vec![(0.0, 40.0), (50.0, 80.0)];
        let marks = TestMarks::new(Test::Positions, vec![settling], measured);
        std::fs::write(dir.join(FILE), marks.to_json()).unwrap();
        let stop = |p| timegrapher_core::session::Position::parse(p).unwrap();
        let mine = guided::FullWind {
            stops: ["DU", "DD"].map(|p| stop(p).into()).to_vec(),
            ..read_own(&dir, None).unwrap()
        };
        std::fs::write(dir.join(guided::RESULTS_FILE), mine.to_json()).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&dir, false);
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
            app.positions_saved().cloned()
        };
        assert_eq!(read(&mut app).as_ref(), Some(&mine), "as the test kept it");
        let ctx = egui::Context::default();
        let each = |app: &TimegrapherApp| app.recorded_lengths(&ctx, guided::Kind::Positions);
        let lengths = Some(fields::duration_range(30.0, 40.0));
        assert_eq!(each(&app), lengths, "as measured");
        // Dial Up 6 s longer, and Dial Down after its settling, 6 s later.
        app.move_position_change(40.0, 46.0);
        assert_eq!(app.positions_saved(), Some(&mine), "until it is saved");
        assert_eq!(each(&app), lengths, "beside the kept figures (#4326)");
        app.save_marks();
        assert!(outdated(&dir), "its row reads it again");
        let dragged = read(&mut app).expect("read again");
        assert_eq!(dragged, read_own(&dir, None).unwrap());
        let spans = |m: Manifest| m.recordings.iter().map(|e| (e.start_s, e.end_s)).collect();
        let now: Vec<_> = spans(read_manifest(&dir).unwrap().unwrap().0);
        assert_eq!(
            now,
            [(Some(0.0), Some(46.0)), (Some(56.0), None)],
            "as dragged"
        );
        for (now, was) in dragged.positions.iter().zip(&mine.positions) {
            assert!(now.rate_s_per_day.is_some() && now.amplitude_deg.is_some());
            assert_ne!(now, was, "its stretch is another");
        }
        assert_eq!(kept(&dir).unwrap(), mine, "its file");
        // Dragged back or masked, and not saved: beside those figures still.
        let again = Some(fields::duration_range(24.0, 46.0));
        assert_eq!(each(&app), again, "as read again");
        app.move_position_change(46.0, 40.0);
        app.set_masked(vec![(0.0, 9.0)]);
        assert_eq!(app.positions_saved(), Some(&dragged), "until it is saved");
        assert_eq!(each(&app), again, "beside the figures read again (#4390)");
        app.set_masked(Vec::new());
        app.save_marks();
        assert!(!outdated(&dir), "dragged back");
        assert_eq!(read(&mut app).as_ref(), Some(&mine));
        // A position with too little left to read has a dash there, and no
        // length beside it.
        app.set_masked(vec![(45.0, 80.0)]);
        app.save_marks();
        let dash = read(&mut app).expect("read again");
        assert_eq!(dash.positions[1].rate_s_per_day, None);
        assert_eq!(each(&app), Some(fields::duration_range(40.0, 40.0)));
        app.set_masked(Vec::new());
        app.save_marks();
        assert_eq!(read(&mut app).as_ref(), Some(&mine));
        // Other positions listed at other times, by an edit outside the app,
        // as its brush is off here: not the test's to read again, so its own
        // table stays.
        app.bench.take.brush = Some(Position::CrownLeft);
        for (a, b) in [(50.0, 80.0), (10.0, 20.0)] {
            app.paint_position(a, b);
            app.save_marks();
            let now = read_manifest(&dir).unwrap().unwrap().0;
            assert!(!lists_same(&mine, &now), "{:?}", now.recordings);
            assert_eq!(read(&mut app).as_ref(), Some(&mine), "painted");
            assert!(app.message.as_ref().is_none_or(|m| !m.1));
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A position measured twice, the first time masked whole since: that
    /// row alone is dashes, and it alone has no length in Each Position
    /// (Vernon 412 on #4390).
    #[test]
    fn a_position_measured_twice_leaves_out_only_the_time_with_no_figures() {
        use timegrapher_core::test_marks::{Test, FILE};
        let dir = std::env::temp_dir().join(format!("otg-again-twice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let positions = ["DD", "DU", "DD"];
        let full = guided::FullWind {
            stops: positions
                .map(|p| {
                    timegrapher_core::session::Position::parse(p)
                        .unwrap()
                        .into()
                })
                .to_vec(),
            positions: positions.map(kept_row).to_vec(),
            ..finished(&dir)
        };
        let measured = [(0.0, 25.0), (25.0, 50.0), (50.0, 80.0)];
        let entries = positions.iter().zip(measured).map(|(p, (a, b))| {
            format!(
                "[[recording]]\nfile = \".\"\nposition = \"{p}\"\nsettle_s = 0.0\nstart_s = {a:?}\nend_s = {b:?}\n"
            )
        });
        let entries: String = entries.collect();
        let text = format!("watch = \"Kermit\"\nbph = 21600\nlift = 46.0\n\n{entries}");
        std::fs::write(dir.join(timegrapher_core::take::MANIFEST), text).unwrap();
        let marks = TestMarks::new(Test::Positions, Vec::new(), measured.to_vec());
        std::fs::write(dir.join(FILE), marks.to_json()).unwrap();
        let file = dir.join(guided::RESULTS_FILE);
        std::fs::write(&file, full.to_json()).unwrap();
        std::fs::write(&file, read_own(&dir, None).unwrap().to_json()).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&dir, false);
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
        };
        read(&mut app);
        app.set_masked(vec![(0.0, 25.0)]);
        app.save_marks();
        read(&mut app);
        let again = app.positions_saved().expect("read again");
        let figures: Vec<_> = again.positions.iter().map(|r| r.has_figures()).collect();
        assert_eq!(figures, [false, true, true]);
        let each = app.recorded_lengths(&egui::Context::default(), guided::Kind::Positions);
        assert_eq!(each, Some(fields::duration_range(25.0, 30.0)));
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An hour's file gone from the middle of a test's take ends the
    /// position it is in there (#4254). That is no change dragged: the test
    /// keeps the figures it measured while the sound was whole (#4273), and
    /// Each Position says how long that was; at another lift angle both are
    /// of what is left (#4336).
    #[test]
    fn a_test_with_an_hour_gone_keeps_its_results() {
        use timegrapher_core::test_marks::{Test, FILE};
        let base = std::env::temp_dir().join(format!("otg-again-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (dir, mut m, _) = crate::app::positions_tests::four_hours(&base);
        m.recordings.truncate(2);
        // Dial Down into the third hour, which goes.
        m.recordings[1].end_s = Some(58.0);
        m.recordings[0].masked = vec![[5.0, 8.0]];
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        std::fs::write(manifest, toml::to_string(&m).unwrap()).unwrap();
        let marks = TestMarks::new(Test::Positions, Vec::new(), vec![(2.0, 20.0), (22.0, 58.0)]);
        std::fs::write(dir.join(FILE), marks.to_json()).unwrap();
        let stop = |p| timegrapher_core::session::Position::parse(p).unwrap();
        let empty = guided::FullWind {
            bph: m.bph,
            lift_angle_deg: m.lift,
            calibre: String::new(),
            positions: ["DU", "DD"].map(kept_row).to_vec(),
            stops: ["DU", "DD"].map(|p| stop(p).into()).to_vec(),
            ..plan_run::tests::full_wind(0.0)
        };
        let file = dir.join(guided::RESULTS_FILE);
        std::fs::write(&file, empty.to_json()).unwrap();
        let mine = read_own(&dir, None).unwrap();
        std::fs::write(&file, mine.to_json()).unwrap();
        assert!(!outdated(&dir), "whole");
        // Kept by another build, with its last hour gone or a middle one
        // (#4859).
        let old = kept_by(&mine, None);
        std::fs::write(&file, old.to_json()).unwrap();
        assert!(outdated(&dir), "whole, by another build");
        for hour in ["audio-004.flac", "audio-003.flac"] {
            std::fs::rename(dir.join(hour), base.join(hour)).unwrap();
            assert!(!outdated(&dir), "{hour}");
            assert_eq!(read_own(&dir, None), Ok(old.clone()), "{hour}");
            std::fs::rename(base.join(hour), dir.join(hour)).unwrap();
        }
        a_half_stays_as_kept(&base, &dir, &old);
        std::fs::write(&file, mine.to_json()).unwrap();
        std::fs::remove_file(dir.join("audio-003.flac")).unwrap();
        let ends = read_manifest(&dir).unwrap().unwrap().0.recordings[1].end_s;
        assert_eq!(ends, Some(40.0), "ended where the hour went");
        assert!(!outdated(&dir), "its row reads nothing again");
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.load_reserve(&dir);
        assert!(!app.results_reading());
        assert_eq!(app.positions_saved(), Some(&mine));
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&dir, false);
        let ctx = egui::Context::default();
        let each = |app: &mut TimegrapherApp, kind, lift: Option<f64>| {
            if let Some(lift) = lift {
                app.pick_lift(lift);
            }
            let began = Instant::now();
            loop {
                app.poll();
                let read = !app.results_reading() && app.bench.recording.batch.is_none();
                let words = app.recorded_lengths(&ctx, kind);
                if let Some(words) = words.filter(|_| read) {
                    break (words, app.positions_saved() == Some(&mine));
                }
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        let words = fields::duration_range;
        let kept = (words(15.0, 36.0), true);
        let (positions, poise) = (guided::Kind::Positions, guided::Kind::Poise);
        assert_eq!(each(&mut app, positions, None), kept, "as measured");
        // Dynamic Poise's table is of the sound there is.
        let left = words(15.0, 18.0);
        assert_eq!(each(&mut app, poise, None).0, left, "its own table's");
        let lift = m.lift.unwrap() + 3.0;
        let again = each(&mut app, positions, Some(lift));
        assert_eq!(again, (left.clone(), false), "what is left");
        let back = each(&mut app, positions, m.lift);
        assert_eq!(back, kept, "the lift put back: as measured");
        // Results kept with no marks: the table's lengths beside them.
        std::fs::remove_file(dir.join(FILE)).unwrap();
        app.open_recording(&dir, false);
        assert_eq!(each(&mut app, positions, None), (left, true), "no marks");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A half set against the test in `dir`, its results `old` by another
    /// build, isn't read again with what is left of it once an hour is gone,
    /// its own take due to be read at another lift angle now or not.
    fn a_half_stays_as_kept(base: &Path, dir: &Path, old: &guided::FullWind) {
        let half = base.join("half");
        let mut later = finished(&half);
        (later.wind_h, later.engine) = (Some(24.0), None);
        let other_lift = guided::FullWind {
            lift_angle_deg: old.lift_angle_deg.map(|l| l + 3.0),
            ..old.clone()
        };
        later.against = Some(Box::new(other_lift.clone()));
        std::fs::write(half.join(guided::RESULTS_FILE), later.to_json()).unwrap();
        // First with its lift as it was: then its own pane shows it as kept.
        std::fs::write(dir.join(guided::RESULTS_FILE), old.to_json()).unwrap();
        std::fs::rename(dir.join("audio-004.flac"), base.join("4")).unwrap();
        let as_kept = guided::FullWind {
            full_wind_unread: true,
            ..later.clone()
        };
        assert_eq!(read_own(&half, None), Ok(as_kept.clone()), "an hour gone");
        std::fs::rename(base.join("4"), dir.join("audio-004.flac")).unwrap();
        std::fs::write(dir.join(guided::RESULTS_FILE), other_lift.to_json()).unwrap();
        let full_now = |half: &Path| read_own(half, None).unwrap().against.unwrap().engine;
        assert_eq!(full_now(&half), guided::engine(), "whole");
        std::fs::rename(dir.join("audio-004.flac"), base.join("4")).unwrap();
        assert!(outdated(dir));
        assert_eq!(read_own(&half, None), Ok(as_kept), "and another lift");
        std::fs::rename(base.join("4"), dir.join("audio-004.flac")).unwrap();
    }

    /// A test kept by another build, or by one from before its file said
    /// which, is read again by this one for its table and its row, so they
    /// give the rate the Rate card and the report do (#4859).
    #[test]
    fn a_test_kept_by_another_engine_is_read_again() {
        let dir = std::env::temp_dir().join(format!("otg-again-engine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut mine = finished(&dir);
        let stop = |p| timegrapher_core::session::Position::parse(p).unwrap();
        mine.stops = vec![stop("DU").into(), stop("DD").into()];
        let file = dir.join(guided::RESULTS_FILE);
        std::fs::write(&file, mine.to_json()).unwrap();
        assert!(!outdated(&dir), "this build's own");
        for by in [None, Some("1.2.0+0123456789abcdef")] {
            std::fs::write(&file, kept_by(&mine, by).to_json()).unwrap();
            assert!(outdated(&dir), "{by:?}: its row reads it again");
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            assert_eq!(opened(&mut app, &dir).as_ref(), Some(&mine), "{by:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `full` as the build `by` would have kept it, its rates 3.6 s/d lower.
    fn kept_by(full: &guided::FullWind, by: Option<&str>) -> guided::FullWind {
        let mut full = full.clone();
        full.engine = by.map(String::from);
        for row in &mut full.positions {
            *row.rate_s_per_day.as_mut().unwrap() -= 3.6;
        }
        full
    }

    /// The opened take's results, once read.
    fn opened(app: &mut TimegrapherApp, dir: &Path) -> Option<guided::FullWind> {
        app.open_recording(dir, false);
        read_through(app);
        app.positions_saved().cloned()
    }

    /// Poll until the opened take and its results are read.
    fn read_through(app: &mut TimegrapherApp) {
        let began = Instant::now();
        while app.results_reading() || app.bench.recording.batch.is_some() {
            assert!(began.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
    }

    /// The row of the test in `dir` in the library's list, once read: none
    /// where the results its file keeps stand.
    fn row_of(app: &mut TimegrapherApp, dir: &Path) -> Option<PoiseRow> {
        let ctx = egui::Context::default();
        let began = Instant::now();
        app.scan_library();
        loop {
            let e = match &app.library {
                Ok(Some(l)) => l.watch_of(dir).expect("in a watch").clone(),
                _ => panic!("no library"),
            };
            app.want_take_readings(&e, &ctx);
            let rows = &app.watches_view.take_readings;
            if !rows.asked_under(dir) {
                return rows.poise().of(dir).cloned();
            }
            assert!(began.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// A 24 hour half another build kept is read again with its full-wind
    /// test, as that test's own take is read now, in its pane and its row
    /// alike. With that take gone both stay as kept, and the pane says so;
    /// with the half's own sound gone they do too, and nothing is said
    /// (Norm 268 on #4859).
    #[test]
    fn a_half_another_engine_kept_is_read_again_with_its_full_wind_test() {
        let base = std::env::temp_dir().join(format!("otg-again-both-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Kermit")).unwrap();
        let takes = lib.find("Kermit").unwrap().dir.join(library::TAKES);
        drop(lib);
        let [first, second] = ["full", "half"].map(|n| takes.join(n));
        let mut full = finished(&first);
        full.began_unix -= 24.0 * 3600.0;
        let mine = guided::FullWind {
            wind_h: Some(24.0),
            against: Some(Box::new(kept_by(&full, Some("1.2.0+0123456789abcdef")))),
            ..finished(&second)
        };
        let old = kept_by(&mine, None);
        let keep = |dir: &Path, f: &guided::FullWind| {
            std::fs::write(dir.join(guided::RESULTS_FILE), f.to_json()).unwrap();
        };
        keep(&first, &kept_by(&full, None));
        keep(&second, &old);
        // Its lift put right since.
        let manifest = first.join(timegrapher_core::take::MANIFEST);
        std::fs::write(manifest, session(53.0, &["DU", "DD"])).unwrap();
        let halfs = second.join(timegrapher_core::take::MANIFEST);
        let as_tested = std::fs::read(&halfs).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let full_now = read_own(&first, None).unwrap();
        assert_eq!(full_now.lift_angle_deg, Some(53.0));
        let both = guided::FullWind {
            against: Some(Box::new(full_now.clone())),
            ..mine.clone()
        };
        let row = |f: &guided::FullWind| Some(PoiseRow::Positions(watches::test_summary(f)));
        let lines = |app: &mut TimegrapherApp| {
            // Its take's own table is read first, on a thread of its own.
            let began = Instant::now();
            let drawn = loop {
                app.poll();
                let drawn = poise_tests::draw(app, Pane::PositionsTest);
                if drawn.contains("Full Wind Against") {
                    break drawn.split_whitespace().collect::<Vec<_>>().join(" ");
                }
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            use timegrapher_core::session::{TESTS_AS_KEPT, TWO_VERSIONS};
            [TESTS_AS_KEPT, TWO_VERSIONS].map(|l| drawn.contains(l))
        };
        assert_eq!(opened(&mut app, &second), Some(both.clone()));
        assert_eq!(lines(&mut app), [false, false]);
        assert_eq!(row_of(&mut app, &second), row(&both));
        assert_eq!(kept(&second).unwrap(), old, "its file");
        // Its full-wind half alone by another build: that one is read again.
        keep(&second, &mine);
        assert_eq!(opened(&mut app, &second), Some(both));

        std::fs::rename(&first, base.join("elsewhere")).unwrap();
        keep(&second, &old);
        let as_kept = guided::FullWind {
            full_wind_unread: true,
            ..old.clone()
        };
        assert_eq!(opened(&mut app, &second), Some(as_kept));
        assert_eq!(lines(&mut app), [true, true]);
        assert_eq!(row_of(&mut app, &second), row(&old));
        // The half this build's own: only the two versions are said.
        keep(&second, &mine);
        assert_eq!(opened(&mut app, &second), Some(mine.clone()));
        assert_eq!(lines(&mut app), [false, true]);
        keep(&second, &old);
        opened(&mut app, &second);
        // On Auto the half alone is read again, as before, and at another
        // lift.
        app.pick_bph(None);
        read_through(&mut app);
        let auto = app.positions_saved().expect("read on it").clone();
        assert_eq!((auto.engine, auto.bph), (guided::engine(), None));
        app.pick_lift(53.0);
        read_through(&mut app);
        let at_53 = app.positions_saved().expect("read at it").clone();
        assert_eq!(
            (at_53.engine, at_53.against),
            (guided::engine(), old.against.clone())
        );

        // At the test's own lift again, with its sound gone.
        drop(app);
        assert_ne!(std::fs::read(&halfs).unwrap(), as_tested, "the pick's");
        std::fs::write(&halfs, as_tested).unwrap();
        std::fs::rename(base.join("elsewhere"), &first).unwrap();
        std::fs::remove_file(second.join("take_part01-001.wav")).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        app.load_reserve(&second);
        read_through(&mut app);
        assert_eq!(app.positions_saved(), Some(&old), "no sound");
        assert!(app.message.is_none(), "{:?}", app.message);
        assert_eq!(row_of(&mut app, &second), row(&old));
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Run `test`, named `name`, in a child process with a settings folder of
    /// its own, where the clock corrections are.
    fn on_its_own_corrections(name: &str, test: impl FnOnce()) {
        const MARKER: &str = "OTG_CORRECTION_SINCE";
        if std::env::var_os(MARKER).is_some() {
            return test();
        }
        let root = std::env::temp_dir().join(format!("otg-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = module_path!().split_once("::").unwrap().1;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{path}::{name}"), "--nocapture"])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out}\n{err}");
        assert!(out.contains("1 passed"), "{out}");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Store `ppm` for the input "USB Mic", or nothing.
    fn store_correction(ppm: Option<f64>) {
        let mut s = clockstore::ClockStore::default();
        if let Some(ppm) = ppm {
            s.set(clockstore::DeviceClock {
                device: "USB Mic".into(),
                id: None,
                port: None,
                ppm,
                ppm_sd: None,
                span_s: 0.0,
                measured_utc: "2026-12-20T10:00:00Z".into(),
                source: "set".into(),
            });
        }
        s.save_to(&clockstore::path().unwrap()).unwrap();
    }

    fn keep(dir: &Path, f: &guided::FullWind) {
        std::fs::write(dir.join(guided::RESULTS_FILE), f.to_json()).unwrap();
    }

    /// Takes recorded on "USB Mic" in a watch of a library in the settings
    /// folder: a full-wind test and its 24 hour half, with what they keep, and
    /// a test with a clock log of its own that measures the card. And an app
    /// on that library.
    fn on_a_usb_mic() -> (TimegrapherApp, [PathBuf; 3], [guided::FullWind; 3]) {
        let root = clockstore::config_dir().unwrap().join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Kermit")).unwrap();
        let takes = lib.find("Kermit").unwrap().dir.join(library::TAKES);
        drop(lib);
        let dirs = ["full", "half", "logged"].map(|n| {
            let dir = takes.join(n);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("session.json"), r#"{"device": "USB Mic"}"#).unwrap();
            dir
        });
        let [first, second, logged] = &dirs;
        let mut full = finished(first);
        full.began_unix -= 24.0 * 3600.0;
        keep(first, &full);
        let half = guided::FullWind {
            wind_h: Some(24.0),
            against: Some(Box::new(full.clone())),
            ..finished(second)
        };
        keep(second, &half);
        finished(logged);
        let mut log = String::from("unix_s,frames\n");
        for k in 1..=11 {
            log += &format!("{},{}\n", 1_700_000_000 + k * 7, k * 7 * 48_000);
        }
        std::fs::write(logged.join("clock.csv"), log).unwrap();
        let with_log = "clock = \"clock.csv\"\nposition =";
        let text = session(46.0, &["DU", "DD"]).replace("position =", with_log);
        std::fs::write(logged.join(timegrapher_core::take::MANIFEST), text).unwrap();
        let own_log = read_own(logged, None).unwrap();
        keep(logged, &own_log);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        (app, dirs, [full, half, own_log])
    }

    /// Compare With's results, once read.
    fn compared(app: &mut TimegrapherApp) -> guided::FullWind {
        let began = Instant::now();
        loop {
            app.compare_with_each_frame(&egui::Context::default());
            if app.bench.test.compare_take.is_none() {
                break app.bench.test.guided_earlier.clone().expect("compared");
            }
            assert!(began.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Another clock correction stored for a test's input since, or none any
    /// more, is in its table, its row and Compare With, as on the Rate card;
    /// not for a take whose own clock log measures the card (#4872).
    #[test]
    fn a_correction_stored_since_is_in_a_tests_results() {
        on_its_own_corrections("a_correction_stored_since_is_in_a_tests_results", || {
            let (mut app, [first, second, logged], [full, half, own_log]) = on_a_usb_mic();
            let row = |f: &guided::FullWind| Some(PoiseRow::Positions(watches::test_summary(f)));
            assert_eq!(opened(&mut app, &second).as_ref(), Some(&half));
            app.compare_with_results(first.clone(), compare_take::Results::File);
            assert_eq!(compared(&mut app), full);
            store_correction(Some(50.0));
            let full_now = compared(&mut app);
            let due = [&first, &second, &logged].map(|d| outdated(d));
            assert_eq!(due, [true, true, false]);
            let now = opened(&mut app, &second).expect("read again");
            // 50 ppm fast: every rate 4.32 s/d higher, in both halves.
            for (now, was) in [(&now, &half), (&full_now, &full)] {
                for (now, was) in now.positions.iter().zip(&was.positions) {
                    let (now, was) = (now.rate_s_per_day.unwrap(), was.rate_s_per_day.unwrap());
                    assert!((now - was - 4.32).abs() < 0.01, "{was} {now}");
                }
            }
            assert_eq!(now.against.as_deref(), Some(&full_now));
            let said = |f: &guided::FullWind| f.positions[0].clock_corrected;
            let all = [&half, &now, &full_now, &own_log].map(said);
            assert_eq!(all, [false, true, true, true].map(Some), "for #4878");
            assert!(!now.full_wind_unread);
            assert_eq!(row_of(&mut app, &second), row(&now));
            assert_eq!(kept(&second).unwrap(), half, "its file");
            // Kept with one, changed and then forgotten.
            keep(&first, &full_now);
            assert!(!outdated(&first), "read with it");
            store_correction(Some(40.0));
            assert!(outdated(&first), "changed");
            store_correction(None);
            assert!(outdated(&first), "forgotten");
            assert!(!outdated(&second), "as it was kept");
            assert_eq!(read_own(&first, None), Ok(full));
        });
    }

    /// The sound cards of a 24 hour half and its full-wind test are those
    /// their takes name, opened again, set against in Compare With and
    /// against in a plan: neither corrected for its clock, their rates
    /// compare on one card alone (#4878).
    #[test]
    fn two_halves_compare_by_the_cards_their_takes_name() {
        on_its_own_corrections("two_halves_compare_by_the_cards_their_takes_name", || {
            let (mut app, [first, second, _], [full, _, _]) = on_a_usb_mic();
            let written = |app: &mut TimegrapherApp| {
                let half = opened(app, &second).expect("its results");
                let saved = (&half, &app.bench.test.saved_cards);
                let text = guided::saved_report_text(saved, &Default::default(), true, None);
                let csv = app
                    .positions_export(&egui::Context::default(), ',')
                    .unwrap();
                let (_, csv) = csv.split_once("Rate Change (s/d)").unwrap();
                let change = csv.lines().nth(1).unwrap().split(',').nth(3).unwrap();
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                (text, !change.is_empty())
            };
            let (text, change) = written(&mut app);
            assert!(change && !text.contains("No rate change"), "{text}");
            std::fs::write(second.join("session.json"), r#"{"device": "Line In"}"#).unwrap();
            let (text, change) = written(&mut app);
            assert!(
                !change && text.contains("on different sound cards."),
                "{text}"
            );

            let mic = |c: &Option<clockstore::InputId>| c.as_ref().map(|c| c.name.clone());
            app.compare_with_results(first.clone(), compare_take::Results::File);
            let earlier = compared(&mut app);
            let against = app.cards_against(Some(&earlier));
            assert_eq!(mic(&against[0]).as_deref(), Some("USB Mic"));
            assert_eq!(app.cards_against(None)[0], None);
            let another = guided::FullWind {
                began_unix: 0.0,
                ..earlier
            };
            assert_eq!(app.cards_against(Some(&another))[0], None);
            app.bench.test.guided = Some(guided::Test::after(full.clone()));
            app.compare_with_results(first.clone(), compare_take::Results::Plan);
            let test = app.bench.test.guided.take().unwrap();
            assert_eq!(mic(&test.cards[0]).as_deref(), Some("USB Mic"));

            std::fs::remove_dir_all(&first).unwrap();
            let (text, change) = written(&mut app);
            assert!(
                !change && text.contains("sound card isn't known."),
                "{text}"
            );
        });
    }

    /// Each half of a 24 hour test goes by the correction its own rates rest
    /// on: both stay as kept where one that has to be read again can't be, and
    /// one that rests on none holds the other back no more than it is read
    /// again itself (Norm 268 on #4872).
    #[test]
    fn each_half_is_read_again_by_its_own_correction() {
        on_its_own_corrections("each_half_is_read_again_by_its_own_correction", || {
            let (mut app, [first, second, logged], [full, half, own_log]) = on_a_usb_mic();
            let row = |f: &guided::FullWind| Some(PoiseRow::Positions(watches::test_summary(f)));
            let aside = |dir: &Path| dir.with_file_name("aside").join("take");
            std::fs::create_dir_all(aside(&first).parent().unwrap()).unwrap();
            store_correction(Some(50.0));
            let now = opened(&mut app, &second).expect("read again");
            assert_ne!(now.positions, half.positions);
            // The full-wind half alone kept with it: as is.
            store_correction(None);
            let mixed = guided::FullWind {
                against: now.against.clone(),
                ..half.clone()
            };
            keep(&second, &mixed);
            assert_eq!(opened(&mut app, &second).as_ref(), Some(&half));
            // An hour of the full-wind test gone, and then all of its take.
            store_correction(Some(50.0));
            keep(&second, &half);
            let as_kept = guided::FullWind {
                full_wind_unread: true,
                ..half.clone()
            };
            let about = first.join("session.json");
            let hours = r#"{"device": "USB Mic", "segments": ["take_part01-001.wav", "2.wav"]}"#;
            std::fs::write(&about, hours).unwrap();
            assert_eq!(opened(&mut app, &second).as_ref(), Some(&as_kept));
            std::fs::write(&about, r#"{"device": "USB Mic"}"#).unwrap();
            std::fs::rename(&first, aside(&first)).unwrap();
            store_correction(None);
            assert!(!outdated(&second), "nothing stored since");
            store_correction(Some(50.0));
            assert_eq!(opened(&mut app, &second).as_ref(), Some(&as_kept));
            assert_eq!(row_of(&mut app, &second), row(&half));
            std::fs::rename(aside(&first), &first).unwrap();
            // The full-wind test's own log set its rate, its take gone.
            let on_log = Some(Box::new(own_log.clone()));
            let against_log = guided::FullWind {
                against: on_log.clone(),
                ..half.clone()
            };
            keep(&second, &against_log);
            std::fs::rename(&logged, aside(&logged)).unwrap();
            let alone = opened(&mut app, &second).expect("read again");
            assert_eq!((alone.positions, alone.against), (now.positions, on_log));
            std::fs::rename(aside(&logged), &logged).unwrap();
            // And the half's own.
            let half_on_log = guided::FullWind {
                wind_h: Some(24.0),
                against: Some(Box::new(full)),
                ..own_log.clone()
            };
            keep(&logged, &half_on_log);
            let alone = opened(&mut app, &logged).expect("read again");
            assert_eq!(alone.positions, own_log.positions, "as it was");
            assert_eq!(alone.against, now.against);
        });
    }

    /// Auto picked is read where the half would stay as kept but for it, its
    /// full-wind take gone, though the take doesn't hold the pick: a half of
    /// this build taken at a wrong rate, and another build's (Norm 268 on
    /// #4864).
    #[test]
    fn auto_picked_on_a_half_that_stays_as_kept_is_read() {
        let base = std::env::temp_dir().join(format!("otg-again-auto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        // No other test's take beside it.
        let dir = base.join("half");
        let full = finished(&dir);
        let mine = guided::FullWind {
            wind_h: Some(24.0),
            against: Some(Box::new(kept_by(&full, None))),
            ..full.clone()
        };
        let wrong = guided::FullWind {
            bph: Some(28_800),
            positions: ["DU", "DD"].map(kept_row).to_vec(),
            ..mine.clone()
        };
        for (half, bph) in [(wrong, "28800"), (kept_by(&mine, None), "21600")] {
            std::fs::write(dir.join(guided::RESULTS_FILE), half.to_json()).unwrap();
            let text = session(46.0, &["DU", "DD"]).replace("21600", bph);
            std::fs::write(dir.join(timegrapher_core::take::MANIFEST), text).unwrap();
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            let stays = opened(&mut app, &dir).expect("its table");
            assert_eq!(stays.positions, half.positions, "{bph}: as kept");
            app.pick_bph(None);
            read_through(&mut app);
            let auto = app.positions_saved().expect("read on it");
            assert_eq!(auto.bph, None, "{bph}");
            for (now, set) in auto.positions.iter().zip(&full.positions) {
                let (now, set) = (now.rate_s_per_day, set.rate_s_per_day.unwrap());
                let now = now.expect("Auto's figures");
                assert!((now - set).abs() < 0.5, "{bph}: {set} {now}");
            }
        }
        // One kept on Auto follows a rate picked, though it stays as kept.
        let on_auto = guided::FullWind {
            bph: None,
            ..kept_by(&mine, None)
        };
        std::fs::write(dir.join(guided::RESULTS_FILE), on_auto.to_json()).unwrap();
        let text = session(46.0, &["DU", "DD"]).replace("bph = 21600\n", "");
        std::fs::write(dir.join(timegrapher_core::take::MANIFEST), text).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let stays = opened(&mut app, &dir).expect("its table");
        assert_eq!((stays.bph, stays.positions), (None, on_auto.positions));
        app.pick_bph(Some(28_800));
        read_through(&mut app);
        let picked = app.positions_saved().expect("read at it");
        assert_eq!(picked.bph, Some(28_800));
        assert_eq!(picked.positions[0].rate_s_per_day, None);
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A test's results are read again where its take's calibre has another
    /// escapement now.
    #[test]
    fn a_test_moved_to_a_co_axial_watch_is_read_again() {
        let dir = std::env::temp_dir().join(format!("otg-again-coaxial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        finished(&dir);
        let file = dir.join(timegrapher_core::take::MANIFEST);
        let of = |calibre: &str| {
            let text = format!("calibre = \"{calibre}\"\n{}", session(46.0, &["DU", "DD"]));
            std::fs::write(&file, text).unwrap();
            outdated(&dir)
        };
        let read = (of("ETA 2824-2"), of("Omega 8500"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(read, (false, true));
    }

    /// A co-axial calibre of the user's own picked for a lever test with the
    /// same lift angle and beat rate leaves no beat error from the drop in
    /// its table, opened again too; nor does its escapement put right under
    /// the name the test was taken with (#4491).
    #[test]
    fn a_test_given_a_co_axial_of_ones_own_keeps_no_beat_error_from_the_drop() {
        use timegrapher_core::calibre_store::{CustomCalibre, UserCalibres};
        let dir = std::env::temp_dir().join(format!("otg-again-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        finished(&dir);
        // The drop alone is heard, so a lever's beat error is the drop's.
        let mut cfg = SynthConfig {
            bph: 21_600,
            duration_s: 80.0,
            beat_error_ms: 0.8,
            ..Default::default()
        };
        (cfg.sounds[0].gain, cfg.sounds[1].gain) = (0.0, 0.0);
        let audio = generate(&cfg, |_| 250.0, |_| 0.0);
        timegrapher_core::audio::write_wav(&dir.join("take_part01-001.wav"), &audio).unwrap();
        let stop = |p| timegrapher_core::session::Position::parse(p).unwrap();
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        let own = "Own Co-Axial";
        let mut custom: CustomCalibre = toml::from_str(&format!(
            "name = \"{own}\"\nlift_angle_deg = 46.0\nbph = 21600\n"
        ))
        .unwrap();
        custom.escapement = timegrapher_core::calibres::Escapement::added_by_you("co-axial");
        let co_axial = custom.escapement.clone();
        let user = UserCalibres {
            custom: vec![custom],
            ..Default::default()
        };
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            app.keep_escapement();
            while app.results_reading() || app.bench.recording.batch.is_some() {
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
                app.keep_escapement();
            }
            app.positions_saved().expect("its table").clone()
        };
        let sources = |f: &guided::FullWind| -> Vec<_> {
            f.positions.iter().map(|r| r.beat_error_source).collect()
        };
        for calibre in ["ETA 2824-2", own] {
            let text = session(46.0, &["DU", "DD"]);
            std::fs::write(&manifest, format!("calibre = \"{calibre}\"\n{text}")).unwrap();
            let lever = guided::FullWind {
                calibre: calibre.into(),
                stops: ["DU", "DD"].map(|p| stop(p).into()).to_vec(),
                ..read_own(&dir, None).unwrap()
            };
            assert_eq!(
                sources(&lever),
                [Some(BeatErrorSource::Drop); 2],
                "{calibre}"
            );
            std::fs::write(dir.join(guided::RESULTS_FILE), lever.to_json()).unwrap();
            assert!(!outdated(&dir), "{calibre}: as the test kept it");
            // On show, from outside the Watches folder: its file keeps no pick.
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.cal.user = user.clone();
            app.cal.user.custom[0].escapement = None;
            app.open_recording(&dir, false);
            assert_eq!(read(&mut app), lever, "{calibre}");
            app.cal.user.custom[0].escapement.clone_from(&co_axial);
            app.pick_calibre(own.into());
            let picked = read(&mut app);
            assert_eq!(sources(&picked), [None; 2], "{calibre}: picked");
            assert!(!outdated(&dir), "{calibre}: its file as it was");
            drop(app);
            let pick = library::TakePick {
                calibre: Some(own),
                ..Default::default()
            };
            library::keep_take_pick(&dir, &pick, &user).unwrap();
            // Another calibre is told by its name too, where the unlock was heard.
            let mut heard = lever.clone();
            for row in &mut heard.positions {
                row.beat_error_source = Some(BeatErrorSource::Unlock);
            }
            let file = dir.join(guided::RESULTS_FILE);
            std::fs::write(&file, heard.to_json()).unwrap();
            assert_eq!(outdated(&dir), calibre != own, "{calibre}: by its name");
            std::fs::write(&file, lever.to_json()).unwrap();
            assert!(outdated(&dir), "{calibre}: its row reads it again");
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.open_recording(&dir, false);
            let shown = read(&mut app);
            assert_eq!(sources(&shown), [None; 2], "{calibre}: opened again");
            assert!(shown.positions.iter().all(|r| r.rate_s_per_day.is_some()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Compare With sets a full-wind test picked, or loaded from its take's
    /// results file, as its take is read now, and follows a mask saved or
    /// a lift put right in it after (#4224).
    #[test]
    fn compare_with_reads_a_full_wind_test_as_its_take_is_read_now() {
        let base = std::env::temp_dir().join(format!("otg-again-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        let mut w = library::Watch::new("Kermit");
        (w.lift, w.bph) = (Some(53.0), Some(21_600));
        lib.add(&w).unwrap();
        let e = lib.find("Kermit").unwrap();
        let (id, dir) = (e.watch.id.clone(), e.dir.join(library::TAKES).join("test"));
        drop(lib);
        let full = guided::FullWind {
            began_unix: guided::unix_now() - 24.0 * 3600.0,
            ..finished(&dir)
        };
        std::fs::write(dir.join(guided::RESULTS_FILE), full.to_json()).unwrap();
        let manifest = dir.join(timegrapher_core::take::MANIFEST);
        std::fs::write(&manifest, session(53.0, &["DU", "DD"])).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        app.pick_watch(&id);
        app.bench.test.guided_after = true;
        app.new_take(NewTake::Positions, false);
        app.find_full_wind();
        assert_eq!(app.bench.test.guided_choices, std::slice::from_ref(&full));
        let ctx = egui::Context::default();
        let read = |app: &mut TimegrapherApp| {
            let began = Instant::now();
            while app.bench.test.compare_take.is_some() {
                let why = app.start_test_why_not().unwrap();
                assert!(why.starts_with("Reading test"), "{why}");
                assert!(began.elapsed().as_secs() < 300, "never read");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.compare_with_each_frame(&ctx);
            }
            app.bench.test.guided_earlier.clone().expect("set against")
        };
        app.pick_full_wind(0);
        let now = read(&mut app);
        assert_eq!(now, read_own(&dir, None).unwrap());
        assert_eq!(now.lift_angle_deg, Some(53.0));
        // Still the pick once the list is searched again.
        app.find_full_wind_at(guided::unix_now() + 120.0);
        assert_eq!(app.start_test_why_not(), None);
        assert!(!app.bench.test.guided_earlier_file);
        mask(&dir, "[3.0, 38.0]");
        app.compare_with_each_frame(&ctx);
        let masked = read(&mut app);
        assert_eq!(masked.positions[0].rate_s_per_day, None);
        assert_eq!(masked.positions[1], {
            let on = masked.positions[1].masked.clone();
            guided::KeptRow {
                masked: on,
                ..now.positions[1].clone()
            }
        });
        // Its lift put back: as the test kept it, with no reading.
        std::fs::write(&manifest, session(46.0, &["DU", "DD"])).unwrap();
        app.compare_with_each_frame(&ctx);
        assert!(app.bench.test.compare_take.is_none());
        assert_eq!(app.bench.test.guided_earlier, Some(full));
        std::fs::write(&manifest, session(53.0, &["DU", "DD"])).unwrap();
        app.compare_with_results(dir.clone(), compare_take::Results::File);
        assert_eq!(read(&mut app), now);
        // Kept by another build, at the lift its take has now (#4859).
        let old = kept_by(&now, None);
        std::fs::write(dir.join(guided::RESULTS_FILE), old.to_json()).unwrap();
        app.compare_with_results(dir, compare_take::Results::File);
        assert_eq!(read(&mut app), now);
        assert!(app.bench.test.guided_earlier_file);
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Read again at another lift angle, a take with one position masked
    /// whole gives no figures there, its stand's notes kept, and the
    /// other's, not a failure; a take whose sound can't be read is one, for
    /// the test on the Bench too (#4209).
    #[test]
    fn a_position_masked_whole_fails_no_other() {
        let dir = std::env::temp_dir().join(format!("otg-again-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut was = finished(&dir);
        let noted = guided::KeptRow {
            masked: vec![[0.0, 40.0]],
            stand_notes: vec![timegrapher_core::stand::note::StandNote::from("DU")],
            ..kept_row("DU")
        };
        was.positions[0].stand_notes.clone_from(&noted.stand_notes);
        std::fs::write(dir.join(guided::RESULTS_FILE), was.to_json()).unwrap();
        let entries = session(53.0, &["DU", "DD"]);
        let masked = entries.replacen("end_s = 40\n", "end_s = 40\nmasked = [[0, 40]]\n", 1);
        std::fs::write(dir.join(timegrapher_core::take::MANIFEST), masked).unwrap();
        let read = read_own(&dir, None);
        std::fs::write(dir.join("take_part01-001.wav"), "no sound").unwrap();
        let unreadable = read_own(&dir, None);
        let (m, _) = read_manifest(&dir).unwrap().unwrap();
        let test = test_read::read_test(&dir, &m, &library::own_settings(&m).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(unreadable.is_err(), "{unreadable:?}");
        assert!(test.is_err(), "{test:?}");
        let now = read.unwrap().positions;
        assert_eq!(now[0], noted);
        assert!(now[1].amplitude_deg > was.positions[1].amplitude_deg);
    }

    /// While an opened test's results are read again, its pane says so and
    /// gives no figures; another take opened, or a new session, lets the
    /// read go, so it never lands there (#3696).
    #[test]
    fn a_pane_waits_for_its_own_results_only() {
        let base = std::env::temp_dir().join(format!("otg-again-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let test = |watch: &str| guided::FullWind {
            watch: watch.into(),
            wind_h: Some(24.0),
            against: Some(Box::new(plan_run::tests::full_wind(0.0))),
            ..plan_run::tests::full_wind(0.0)
        };
        let other = test("Seiko");
        std::fs::write(base.join(guided::RESULTS_FILE), other.to_json()).unwrap();
        let mut app = crate::app::tests::synthetic(60.0, 0.0);
        let ctx = crate::app::tests::themed();
        let read = |app: &mut TimegrapherApp| {
            let (tx, rx) = std::sync::mpsc::channel();
            let dir = base.join("elsewhere");
            app.bench.results.bg.results_again = Some(ResultsAgain { dir, rx });
            tx
        };
        let drawn = |app: &mut TimegrapherApp| {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.positions_pane(ui));
            });
            crate::app::tests::painted_text(&out)
        };
        let _ = app.free_table(&ctx);
        let before = (app.positions_kept(&ctx).is_some(), drawn(&mut app));
        let tx = read(&mut app);
        let during = (app.positions_kept(&ctx).is_some(), drawn(&mut app));
        tx.send(Ok((test("Kermit"), false))).unwrap();
        app.poll();
        let landed = app.positions_saved().cloned();
        let tx = read(&mut app);
        app.load_reserve(&base);
        let gone = tx.send(Ok((test("Kermit"), false))).is_err();
        app.poll();
        let opened = (gone, app.positions_saved().cloned());
        let tx = read(&mut app);
        app.new_session();
        let gone = tx.send(Ok((test("Kermit"), false))).is_err();
        app.poll();
        let new = (gone, app.positions_saved().cloned());
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
        assert!(before.0 && before.1.contains("Dial Up"), "{before:?}");
        assert!(!during.0 && during.1.contains("Reading the take…"));
        assert!(!during.1.contains("Dial Up"), "{during:?}");
        assert_eq!(landed, Some(test("Kermit")));
        assert_eq!(opened, (true, Some(other)));
        assert_eq!(new, (true, None));
    }

    /// A finished Positions Test's take, moved to a watch with another
    /// lift angle, shows the amplitude its pane shows once opened, not the
    /// old watch's; before the move, and in a watch with the same lift, its
    /// kept results stand and no sound is read (#3691). Changed again, the
    /// row keeps its figures until they are read once more; back at the
    /// test's own lift, it shows what the test kept.
    #[test]
    fn a_moved_tests_row_reads_at_its_new_watchs_lift() {
        let base = std::env::temp_dir().join(format!("otg-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        for (name, lift) in [("Kermit", 46.0), ("Twin", 46.0), ("Seiko", 53.0)] {
            let mut w = library::Watch::new(name);
            (w.lift, w.bph) = (Some(lift), Some(21_600));
            lib.add(&w).unwrap();
        }
        let id = |n: &str| lib.find(n).unwrap().watch.id.clone();
        let (twin, seiko) = (id("Twin"), id("Seiko"));
        let takes = |n: &str| lib.find(n).unwrap().dir.join(library::TAKES);
        let [first, second, last] = ["Kermit", "Twin", "Seiko"].map(|n| takes(n).join("test"));
        drop(lib);
        let full = finished(&first);
        let was = watches::test_summary(&full).1[1].unwrap();

        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        let ctx = egui::Context::default();
        let row = |app: &mut TimegrapherApp, dir: &Path| {
            let began = Instant::now();
            loop {
                let e = match &app.library {
                    Ok(Some(l)) => l.watch_of(dir).expect("in a watch").clone(),
                    _ => panic!("no library"),
                };
                app.want_take_readings(&e, &ctx);
                match app.watches_view.take_readings.poise().of(dir) {
                    Some(PoiseRow::Reading) => assert!(began.elapsed().as_secs() < 300),
                    r => break r.cloned(),
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        };
        assert_eq!(row(&mut app, &first), None, "its own watch");
        app.move_take(&first, &twin);
        assert_eq!(row(&mut app, &second), None, "another of the same lift");
        app.move_take(&second, &seiko);
        let now = row(&mut app, &last);
        let m = read_manifest(&last).unwrap().unwrap().0;
        let settings = library::own_settings(&m).unwrap();
        let pane = compare_take::table_of_take(&last, &m, settings).unwrap();
        let mut at = |lift: f64| {
            let file = last.join(timegrapher_core::take::MANIFEST);
            std::fs::write(file, session(lift, &["DU", "DD"])).unwrap();
            app.scan_library();
            let e = match &app.library {
                Ok(Some(l)) => l.watch_of(&last).unwrap().clone(),
                _ => panic!("no library"),
            };
            app.want_take_readings(&e, &ctx);
            let rows = &app.watches_view.take_readings;
            (rows.poise().of(&last).cloned(), rows.asked_under(&last))
        };
        let again = at(50.0);
        let back = at(46.0).0;
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(again, (now.clone(), true), "kept while read again");
        assert_eq!(back, None, "the test's own lift");
        let Some(PoiseRow::Positions((2, now, _))) = now else {
            panic!("{now:?}");
        };
        assert_eq!(now, pane.mean, "the pane's Average");
        let amplitude = now[1].unwrap();
        assert!(
            (was - 270.0).abs() < 40.0 && amplitude > was + 20.0,
            "{was} {amplitude}"
        );
    }
}
