//! A Positions Test's results, read again from its take where the take is
//! read at another lift angle or beat rate now than they were: moved to a
//! watch with another, say (#3691). `positions-test.json` stays as the
//! test wrote it; only the Watches list's row is worked out again.

use super::*;
use timegrapher_core::take::EntrySettings;

/// The results the test kept in the take folder `dir`.
fn kept(dir: &Path) -> Result<guided::FullWind, String> {
    let file = dir.join(guided::RESULTS_FILE);
    std::fs::read_to_string(&file)
        .map_err(|e| e.to_string())
        .and_then(|t| guided::FullWind::from_json(&t))
        .map_err(|e| format!("{}: {e}", file.display()))
}

/// Whether the results kept with the take in `dir` were read at another
/// lift angle or beat rate than its session file gives now. Not where
/// either file can't be read, or doesn't say.
pub(super) fn outdated(dir: &Path) -> bool {
    let (Ok(full), Ok(Some((m, _)))) = (kept(dir), read_manifest(dir)) else {
        return false;
    };
    let Ok(now) = library::own_settings(&m) else {
        return false;
    };
    let now = &now.stream.analysis;
    let lift = (full.lift_angle_deg).is_some_and(|l| l != now.amplitude.lift_deg);
    let bph = matches!((full.bph, now.bph), (Some(then), Some(now)) if then != now);
    lift || bph
}

/// The results kept with the take in `dir`, session file `m`, with each
/// position's figures read again from its sound on `settings`, as the
/// test read them once its take was saved ([`test_read::read_saved`]).
pub(super) fn read_again(
    dir: &Path,
    m: &Manifest,
    settings: &EntrySettings,
) -> Result<guided::FullWind, String> {
    let mut full = kept(dir)?;
    let listed = m.recordings.iter().map(|e| e.position.as_deref());
    let parsed = |p: &str| timegrapher_core::session::Position::parse(p);
    let same =
        (full.positions.iter().map(|k| parsed(&k.position))).eq(listed.map(|p| p.and_then(parsed)));
    if !same {
        return Err("its session file lists other stretches than the test measured".into());
    }
    let read = test_read::read_saved(dir, m, settings)?;
    for (row, (_, _, x)) in full.positions.iter_mut().zip(read) {
        row.read(&x);
    }
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::take_readings::poise_rows::PoiseRow;
    use timegrapher_core::synth::{generate, SynthConfig};

    /// A finished Positions Test's take, moved to a watch with another
    /// lift angle, shows the amplitude its pane shows once opened, not the
    /// old watch's; before the move, and in a watch with the same lift, its
    /// kept results stand and no sound is read (#3691).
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
        std::fs::create_dir_all(&first).unwrap();
        let entry = |p: &str, a: u32| {
            let b = a + 40;
            format!("[[recording]]\nfile = \".\"\nposition = \"{p}\"\nstart_s = {a}\nend_s = {b}\n")
        };
        let (up, down) = (entry("DU", 0), entry("DD", 40));
        let text = format!("watch = \"Kermit\"\nbph = 21600\nlift = 46\n\n{up}\n{down}");
        std::fs::write(first.join(timegrapher_core::take::MANIFEST), text).unwrap();
        let cfg = SynthConfig {
            bph: 21_600,
            duration_s: 80.0,
            ..Default::default()
        };
        let swing = |t: f64| if t < 40.0 { 280.0 } else { 260.0 };
        let audio = generate(&cfg, swing, |_| 0.0);
        timegrapher_core::audio::write_wav(&first.join("take_part01-001.wav"), &audio).unwrap();
        let mut full = guided::FullWind {
            began_utc: "2026-12-23T04:00:00.000Z".into(),
            bph: Some(21_600),
            lift_angle_deg: Some(46.0),
            positions: ["DU", "DD"].map(kept_row).to_vec(),
            ..plan_run::tests::full_wind(0.0)
        };
        let file = first.join(guided::RESULTS_FILE);
        std::fs::write(&file, full.to_json()).unwrap();
        let opened = |dir: &Path| {
            let m = read_manifest(dir).unwrap().unwrap().0;
            let settings = library::own_settings(&m).unwrap();
            (m, settings)
        };
        let (m, settings) = opened(&first);
        full.positions = read_again(&first, &m, &settings).unwrap().positions;
        std::fs::write(&file, full.to_json()).unwrap();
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
        let (m, settings) = opened(&last);
        let pane = compare_take::table_of_take(&last, &m, settings).unwrap();
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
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

    fn kept_row(position: &str) -> guided::KeptRow {
        guided::KeptRow {
            position: position.into(),
            ..Default::default()
        }
    }
}
