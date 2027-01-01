//! What the panes say after Stop, against the take's saved copy opened:
//! the clock and the beats the strip, Distributions, Steadiness and the
//! Positions Test table read (#3728, #3781), the words of a take stopped
//! in a Settle (#2977) and the picker's beat rate (#2889).
use super::whole_tests::opened_take;
use super::*;
use std::sync::mpsc::Sender;
use timegrapher_core::audio::Audio;
use timegrapher_core::capture::{Block, Event};
use timegrapher_core::synth::{generate, SynthConfig};

/// Seconds the takes here are paused for.
const PAUSE_S: f64 = 60.0;

/// `audio` listened to with a Settle of 20 s on a card `ppm` fast, moved
/// to each of `moves` at its second of sound, paused at `pause`, if any,
/// then stopped and read whole.
fn stopped(
    base: &Path,
    audio: &Audio,
    moves: &[(f64, Position)],
    ppm: f64,
    pause: Option<f64>,
) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "after stop".into());
    app.bench.session.set_settle_s(20.0);
    app.bench.session.listen();
    let info = app.info("after stop", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, base);
    let caught_up =
        |app: &mut TimegrapherApp| while app.poll_for(std::time::Duration::from_secs(60)) > 0 {};
    let mut moves = moves.iter().peekable();
    let mut pause = pause;
    let mut paused_s = 0.0;
    for (k, samples) in audio.samples.chunks(960).enumerate() {
        let t = (k * 960) as f64 / 48_000.0;
        if pause.take_if(|p| *p <= t).is_some() {
            caught_up(&mut app);
            let now = app.bench.recording.live.as_ref().unwrap().duration_s();
            app.bench.session.pause(now).unwrap().unwrap();
            app.bench.session.resume("test").unwrap();
            let live = app.bench.recording.live.as_mut().unwrap();
            live.skip(PAUSE_S);
            let now = live.duration_s();
            app.bench.session.resumed_at(now);
            paused_s = PAUSE_S;
        }
        if let Some((_, p)) = moves.next_if(|m| m.0 <= t) {
            caught_up(&mut app);
            app.change_position(*p);
        }
        let us = 3e6 + ((t + 0.02) * (1.0 - ppm * 1e-6) + paused_s) * 1e6;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
    }
    caught_up(&mut app);
    // Read and kept while listening: read again once the take is.
    app.rebuild_trend();
    dist_rates(&mut app);
    dist_rates_2s(&mut app);
    assert!(app.bench.results.dist_readings.is_some());
    app.stop();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(t.elapsed().as_secs() < 120, "the Stop read");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(app.stopped_take().is_some(), "read whole");
    app.refresh_trend();
    app
}

/// `app`'s take saved, and that saved copy opened.
fn saved_and_opened(app: &mut TimegrapherApp, base: &Path) -> TimegrapherApp {
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let mut opened = opened_take(&dir);
    opened.refresh_trend();
    opened
}

fn watch(bph: u32, duration_s: f64) -> Audio {
    let cfg = SynthConfig {
        bph,
        duration_s,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0)
}

fn base(what: &str) -> PathBuf {
    std::env::temp_dir().join(format!("tg-after-stop-{what}-{}", std::process::id()))
}

/// The rates Distributions shows, s/d.
fn dist_rates(app: &mut TimegrapherApp) -> Vec<f64> {
    app.bench.panes_view.hist_readings = true;
    app.update_dist_readings(None);
    app.hist_values(SeriesKind::Rate, false, crate::theme::palette(false))
        .0
}

/// The 2 s rates Distributions shows, s/d.
fn dist_rates_2s(app: &mut TimegrapherApp) -> Vec<f64> {
    app.refresh_rate_2s();
    app.hist_values(SeriesKind::Rate, true, crate::theme::palette(false))
        .0
}

/// The rates of the Positions Test table's rows read, s/d.
fn table_rates(app: &TimegrapherApp) -> Vec<f64> {
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let readings = t.six.0.iter();
    readings
        .filter_map(|r| r.measurement.rate_s_per_day)
        .collect()
}

/// How many beats Steadiness reads, and in how many windows.
fn steady(app: &TimegrapherApp) -> (usize, usize) {
    let runs = app.heard_runs();
    let log = app.steady_read(&runs, None).expect("beats").log;
    (log.beats.len(), app.position_windows().len())
}

fn assert_near(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: {a:?}, {b:?}");
    for (a, b) in a.iter().zip(b) {
        assert!((a - b).abs() < 1e-3, "{what}: {a} and {b}");
    }
}

/// A watch at +5 s/d on a card 100 ppm fast, stopped: the strip's clock,
/// Distributions' rates and the Positions Test table's are the card's,
/// 13.6 s/d, and those of its saved copy opened (#3781), also after a
/// pause, which the session's times hold and the sound's don't.
#[test]
fn after_stop_every_pane_is_on_the_cards_clock() {
    let audio = watch(28_800, 200.0);
    for (what, pause) in [("no pause", None), ("a pause", Some(60.0))] {
        let base = base("clock");
        let moves = [(100.0, Position::DialDown)];
        let mut app = stopped(&base, &audio, &moves, 100.0, pause);
        let mut opened = saved_and_opened(&mut app, &base);
        let _ = std::fs::remove_dir_all(&base);
        let card = |a: &TimegrapherApp| a.card_reading().unwrap().rate_s_per_day.unwrap();
        assert!((card(&app) - 13.65).abs() < 0.05, "{what}: {}", card(&app));
        assert_near(&[card(&app)], &[card(&opened)], what);
        for a in [&app, &opened] {
            let ppm = a.take_rate_clock().map_or(0.0, |c| c.ppm);
            assert!((ppm - 100.0).abs() < 0.01, "{what}: the strip's {ppm} ppm");
        }
        // Its times are the session's, which already hold the pause.
        let clock = app.take_rate_clock().unwrap();
        let spanned = clock.map(app.latest_s()) - clock.map(10.0);
        assert!(
            (spanned - (app.latest_s() - 10.0)).abs() < 0.1,
            "{what}: {spanned} s"
        );
        let (dist, table) = (dist_rates(&mut app), table_rates(&app));
        assert!(!dist.is_empty() && table.len() == 2, "{what}");
        for r in dist.iter().chain(&table) {
            assert!((r - card(&app)).abs() < 0.1, "{what}: {dist:?}, {table:?}");
        }
        assert_near(&dist, &dist_rates(&mut opened), what);
        let twos = dist_rates_2s(&mut app);
        let mean = twos.iter().sum::<f64>() / twos.len() as f64;
        assert!((mean - card(&app)).abs() < 0.2, "{what}: 2 s, {mean}");
        assert_near(&twos, &dist_rates_2s(&mut opened), what);
        // Values kept from the live engine are never carried on from.
        let kept = &mut app.bench.panes_view.dist.rate_2s;
        assert!(kept.stopped, "{what}");
        (kept.stopped, kept.values[0].1) = (false, 999.0);
        assert_eq!(dist_rates_2s(&mut app), twos, "{what}");
        assert_near(&table, &table_rates(&opened), what);
        assert_eq!(steady(&app), steady(&opened), "{what}");
    }
}

/// A watch taken off for another at a second beat rate, then stopped:
/// Steadiness and Distributions read as many beats, in as many windows,
/// as its saved copy opened (#3728), also after a pause.
#[test]
fn after_stop_steadiness_reads_the_beats_the_opened_take_does() {
    let mut audio = watch(28_800, 45.0);
    audio.samples.extend(vec![0.0; 3 * 48_000]);
    audio.samples.extend(watch(21_600, 40.0).samples);
    for (what, pause) in [("no pause", None), ("a pause", Some(20.0))] {
        let base = base("beats");
        let mut app = stopped(&base, &audio, &[], 0.0, pause);
        let mut opened = saved_and_opened(&mut app, &base);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(steady(&app), steady(&opened), "{what}");
        assert_near(&dist_rates(&mut app), &dist_rates(&mut opened), what);
        assert_near(&dist_rates_2s(&mut app), &dist_rates_2s(&mut opened), what);
    }
}

/// Stopped in a Settle after a position that ended in its own: the cards
/// and the strip say the Settle, as the table does, never that no beats
/// were heard (#2977), and so does its saved copy opened.
#[test]
fn stopped_in_a_second_settle_says_ended_in_settle() {
    use Position::*;
    let base = base("settle");
    let moves = [(50.0, DialDown), (90.0, CrownUp), (100.0, CrownLeft)];
    let mut audio = watch(28_800, 104.0);
    audio.samples[25 * 48_000..45 * 48_000].fill(0.0);
    let mut app = stopped(&base, &audio, &moves, 0.0, None);
    let mut opened = saved_and_opened(&mut app, &base);
    let _ = std::fs::remove_dir_all(&base);
    for (what, a) in [("stopped", &mut app), ("opened", &mut opened)] {
        let title = |a: &TimegrapherApp| a.waiting(a.card_reading().as_ref()).map(|w| w.0);
        assert_eq!(title(a).as_deref(), Some("Ended in Settle"), "{what}");
        let end = a.strip_end_s();
        let note = a.strip_note_shown(false, &[], false, end);
        assert_eq!(note.as_deref(), Some("Ended in Settle."), "{what}");
        // Moved back, that moment's own: its figures, or its silence.
        a.bench.panes_view.strip_end = Some(24.0);
        assert_eq!(title(a), None, "{what}, moved back");
        a.bench.panes_view.strip_end = Some(43.0);
        assert_eq!(title(a).as_deref(), Some("No Beats Heard"), "{what}");
    }
}

/// A take with a long run of beats, then too few after a silence: its
/// cards have no figures at its end, and the beat rate picker names the
/// rate its whole reading is at (#2889), stopped and opened. Moved back
/// into the silence it says "Auto" alone.
#[test]
fn the_picker_names_the_whole_takes_rate_after_a_quiet_end() {
    let base = base("picker");
    let mut audio = watch(28_800, 30.0);
    audio.samples.extend(vec![0.0; 20 * 48_000]);
    audio.samples.extend(watch(28_800, 9.0).samples);
    let mut app = stopped(&base, &audio, &[], 0.0, None);
    let mut opened = saved_and_opened(&mut app, &base);
    let _ = std::fs::remove_dir_all(&base);
    for (what, a) in [("stopped", &mut app), ("opened", &mut opened)] {
        assert!(!a.card_reading().is_some_and(|r| r.watch_heard), "{what}");
        a.whole_take().expect("the whole take");
        assert_eq!(a.bph_shown(a.auto_rate()), "Auto 28800", "{what}");
        a.bench.panes_view.strip_end = Some(45.0);
        assert_eq!(a.bph_shown(a.auto_rate()), "Auto", "{what}, moved back");
    }
}

/// Listening on from Stop, the panes go back to the engine's own beats
/// and clock, and what was kept of the stopped take's is read again.
#[test]
fn listening_on_after_stop_lets_the_stopped_takes_clock_go() {
    let base = base("on");
    let mut app = stopped(&base, &watch(28_800, 200.0), &[], 100.0, None);
    assert!(app.take_rate_clock().is_some());
    let kept = app.bench.take.rev;
    app.bench.session.resume("test").unwrap();
    app.poll_stop_read();
    let _ = std::fs::remove_dir_all(&base);
    assert!(app.stopped_take().is_none());
    assert!(app.take_rate_clock().is_none());
    assert_ne!(app.bench.take.rev, kept);
}

/// `test` run on a card 100 ppm fast, two stretches measured, then
/// Stop, and the Stop read in.
fn guided_stopped(base: &Path, test: guided::Test) -> TimegrapherApp {
    guided_stopped_at(base, test, None)
}

/// [`guided_stopped`] with the beat rate set to `bph` as it is heard.
fn guided_stopped_at(base: &Path, test: guided::Test, bph: Option<u32>) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "after stop".into());
    app.bench.session.listen();
    let info = app.info("after stop", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, base);
    app.change_bph(bph);
    // Long enough for the ten clock lines a correction needs (#4851).
    let mut test = test.timed(5.0, 55.0);
    test.bph_set = bph;
    app.bench.test.guided = Some(test);
    app.bench.session.set_settle_s(5.0);
    let ctx = egui::Context::default();
    for (k, samples) in watch(28_800, 200.0).samples.chunks(960).enumerate() {
        let t = (k + 1) as f64 * 0.02;
        let us = 3e6 + t * (1.0 - 1e-4) * 1e6;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
        tx.send(Event::Audio(Block {
            samples: samples.to_vec(),
            at,
        }))
        .unwrap();
        if k % 50 != 49 {
            continue;
        }
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
        let now = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.guided_tick(&ctx);
        let t = app.bench.test.guided.as_mut().unwrap();
        if t.tick(now) == guided::Phase::Turn && !t.needs_reading() {
            if t.readings_so_far().len() == 2 {
                break;
            }
            app.apply_guided_action(guided::Action::Next, now);
        }
    }
    app.stop_test();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(app.stopped_take().is_some(), "read whole");
    app
}

/// The rates of the guided test's stretches read, s/d.
fn guided_rates(app: &TimegrapherApp) -> Vec<f64> {
    let test = app.bench.test.guided.as_ref().expect("a test");
    let readings = test.readings_so_far().iter();
    readings
        .filter_map(|r| r.measurement.rate_s_per_day)
        .collect()
}

/// A finished test kept by Save Analysis Only is read again from what that
/// kept, as `timegrapher session` reads the folder: its table and the
/// results in the folder are the folder's own, not the listening's
/// (#2070). Saved in full after, it is read again from the sound.
#[test]
fn a_test_kept_as_its_analysis_is_read_again_from_it() {
    let base = base("kept");
    let mut app = guided_stopped(&base, guided::Test::new());
    let landed = |app: &mut TimegrapherApp| {
        assert!(app.bench.results.bg.test_read.is_some(), "reading");
        let t = std::time::Instant::now();
        while app.bench.results.bg.test_read.is_some() {
            app.poll();
            assert!(t.elapsed().as_secs() < 120, "still reading");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let test = app.bench.test.guided.as_ref().unwrap();
        assert_eq!(test.saved_read, guided::SavedRead::Read);
        assert_eq!(test.saved_read_note(), None);
        test.readings.clone().expect("finished")
    };
    let as_session =
        |app: &TimegrapherApp, dir: &Path, table: &[timegrapher_core::session::Reading]| {
            let (m, _) = read_manifest(dir).unwrap().unwrap();
            let read = test_read::read_saved(dir, &m, &app.entry_settings(&m)).unwrap();
            assert_eq!((table.len(), read.len()), (2, 2));
            for (r, (_, _, m)) in table.iter().zip(read) {
                let value = |m| serde_json::to_value(m).unwrap();
                assert_eq!(value(&r.measurement), value(&m), "{}", r.label);
            }
            let file = std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap();
            assert!(!file.contains("listened"), "{file}");
        };
    let keep = |app: &mut TimegrapherApp, parent: &Path| {
        app.start_analysis_save(parent);
        while app.bench.keeping.analysis_save.is_some() {
            app.poll_analysis_save();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let table = landed(app);
        let (kept, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
        as_session(app, &kept, &table);
    };
    keep(&mut app, &base);
    // As where the kept analysis couldn't be read: the sound still is.
    let test = app.bench.test.guided.as_mut().unwrap();
    test.saved_read = guided::SavedRead::Failed("gone".into());
    app.save_into(&base.join("full"));
    app.wait_for_save();
    let table = landed(&mut app);
    let full = app.bench.session.saved_to().expect("saved").to_path_buf();
    as_session(&app, &full, &table);
    // Masked since and kept again: the take saved keeps its own results.
    let results = full.join(guided::RESULTS_FILE);
    let was = std::fs::read_to_string(&results).unwrap();
    app.set_masked(vec![(20.0, 24.0)]);
    keep(&mut app, &base.join("masked"));
    assert_eq!(std::fs::read_to_string(&results).unwrap(), was);
    let _ = std::fs::remove_dir_all(&base);
}

/// Wait until the stopped take and the finished test's are both read.
fn landed(app: &mut TimegrapherApp) {
    let t = std::time::Instant::now();
    loop {
        app.poll();
        app.poll_stop_read();
        let test = app.bench.test.guided.as_ref().unwrap();
        if app.stop_read_waits().is_none() && !test.reads_saved() {
            return;
        }
        assert!(t.elapsed().as_secs() < 120, "never read");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A test run at a wrong beat rate, put right as the app asks, before its
/// take is saved or after: its empty rows are filled from the saved take,
/// and a save writes them (#4188).
#[test]
fn a_test_run_at_a_wrong_beat_rate_is_filled_once_it_is_put_right() {
    for (what, first) in [("wrong-saved", true), ("wrong-unsaved", false)] {
        let base = base(what);
        let mut app = guided_stopped_at(&base, guided::Test::new(), Some(21_600));
        let save = |app: &mut TimegrapherApp| {
            app.save_into(&base.join("full"));
            app.wait_for_save();
            landed(app);
        };
        if first {
            save(&mut app);
            assert_eq!(guided_rates(&app), [0.0; 0], "{what}: a wrong rate");
        }
        app.change_bph(Some(28_800));
        landed(&mut app);
        if !first {
            save(&mut app);
        }
        assert_eq!(guided_rates(&app).len(), 2, "{what}");
        app.save_again();
        app.wait_for_save();
        landed(&mut app);
        let dir = app.bench.session.saved_to().expect("saved");
        let file = std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap();
        assert_eq!(file.matches("rate_s_per_day").count(), 2, "{file}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A wrong beat rate set after a guided test is saved, then put right: its rows
/// are read again at it, and Auto after a wrong rate reads them at the
/// rate heard (#4188).
#[test]
fn a_beat_rate_put_right_after_a_test_fills_its_rows() {
    for (what, test) in [
        ("rate-positions", guided::Test::new()),
        ("rate-poise", guided::Test::poise()),
    ] {
        let base = base(what);
        let mut app = guided_stopped(&base, test);
        app.save_into(&base.join("full"));
        app.wait_for_save();
        landed(&mut app);
        let right = guided_rates(&app);
        assert_eq!(right.len(), 2, "{what}");
        for put_right in [Some(28_800), None] {
            app.change_bph(Some(21_600));
            landed(&mut app);
            assert_eq!(guided_rates(&app), [0.0; 0], "{what}: a wrong rate");
            app.change_bph(put_right);
            landed(&mut app);
            assert_near(&right, &guided_rates(&app), what);
            let test = app.bench.test.guided.as_ref().unwrap();
            assert_eq!(test.bph_set, put_right, "{what}");
            let rows = test.readings_so_far();
            assert!(rows.iter().all(|r| r.bph == 28_800), "{what}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A setting changed after a test's take is saved, Save Again, then Quit
/// before the test is read again: opened again, the take's table is of the
/// settings saved, whichever was changed (#4490).
#[test]
fn a_save_and_quit_before_a_test_is_read_again_leaves_no_old_figures() {
    use timegrapher_core::session::Position as P;
    type Change = fn(&mut TimegrapherApp);
    let changes: [(&str, Change); 4] = [
        ("save-quit-rate", |a| a.pick_bph(Some(21_600))),
        ("save-quit-lift", |a| a.pick_lift(44.0)),
        ("save-quit-mask", |a| a.set_masked(vec![(20.0, 40.0)])),
        ("save-quit-calibre", |a| {
            a.pick_calibre("Omega 9900".into());
            a.keep_escapement();
        }),
    ];
    let shows_old = |what: &str, change: Change| {
        let base = base(what);
        let test = guided::Test::of_positions(&[P::CH, P::CB, P::H6]);
        let mut app = guided_stopped_at(&base, test, Some(28_800));
        app.save_into(&base.join("full"));
        app.wait_for_save();
        landed(&mut app);
        assert_eq!(guided_rates(&app).len(), 2, "{what}");
        let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
        let was = results_again::kept(&dir).unwrap();
        change(&mut app);
        app.save_again();
        app.wait_for_save();
        assert!(!app.needs_save_confirmation(), "{what}: Quit asks nothing");
        app.bench_exit(false);
        drop(app);
        let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
        opened.open_recording(&dir, false);
        let t = std::time::Instant::now();
        while opened.results_reading() || opened.bench.recording.batch.is_some() {
            assert!(t.elapsed().as_secs() < 120, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
            opened.poll();
        }
        let shown = opened.positions_saved().expect("its table").clone();
        let fresh = results_again::read_own(&dir, None).unwrap();
        assert_ne!(fresh.positions, was.positions, "{what}");
        let _ = std::fs::remove_dir_all(&base);
        shown != fresh || shown.listened
    };
    let old = std::thread::scope(|s| {
        let reads = changes.map(|(what, change)| (what, s.spawn(move || shows_old(what, change))));
        let reads = reads.map(|(what, read)| read.join().unwrap().then_some(what));
        reads.into_iter().flatten().collect::<Vec<_>>()
    });
    assert_eq!(old, [""; 0], "old figures under the settings saved");
}

/// A lift changed after a test kept by Save Analysis Only reads its rows
/// again from that analysis, as its folder would be read on the new lift,
/// and writes nothing into it (#4166).
#[test]
fn a_lift_changed_after_a_test_kept_as_its_analysis_reads_that_again() {
    let base = base("kept-lift");
    let mut app = guided_stopped(&base, guided::Test::new());
    app.start_analysis_save(&base);
    while app.bench.keeping.analysis_save.is_some() {
        app.poll_analysis_save();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    landed(&mut app);
    let (kept, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
    let results = || std::fs::read_to_string(kept.join(guided::RESULTS_FILE)).unwrap();
    let was = results();
    app.set_lift(60.0);
    landed(&mut app);
    let test = app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.saved_read, guided::SavedRead::Read);
    let (m, _) = read_manifest(&kept).unwrap().unwrap();
    let read = test_read::read_saved(&kept, &m, &app.entry_settings(&m)).unwrap();
    let rows = test.readings.as_ref().unwrap();
    assert_eq!((rows.len(), read.len()), (2, 2));
    for (r, (_, _, m)) in rows.iter().zip(read) {
        let value = |m| serde_json::to_value(m).unwrap();
        assert_eq!(value(&r.measurement), value(&m), "{}", r.label);
    }
    assert_eq!(results(), was);
    let _ = std::fs::remove_dir_all(&base);
}

/// A co-axial calibre picked once a test's take is saved: its rows are
/// read for the calibre's escapement, as the take saved with it reads,
/// and a save writes those (#4166).
#[test]
fn a_calibre_picked_after_a_test_reads_its_rows_for_its_escapement() {
    let base = base("test-escapement");
    let mut app = guided_stopped(&base, guided::Test::new());
    app.save_into(&base.join("full"));
    app.wait_for_save();
    landed(&mut app);
    let rows = |app: &TimegrapherApp| {
        let test = app.bench.test.guided.as_ref().unwrap();
        let rows = test.readings.as_ref().unwrap().iter();
        rows.map(|r| serde_json::to_value(&r.measurement).unwrap())
            .collect::<Vec<_>>()
    };
    // Set beforehand, and no lift in the table: the calibre picked changes
    // the escapement alone.
    app.change_bph(Some(28_800));
    landed(&mut app);
    let lever = rows(&app);
    assert_eq!(guided_rates(&app).len(), 2);
    app.pick_calibre("Omega 9900".into());
    app.keep_escapement();
    landed(&mut app);
    let picked = rows(&app);
    assert_ne!(picked, lever);
    assert_eq!(guided_rates(&app).len(), 2);
    app.save_again();
    app.wait_for_save();
    landed(&mut app);
    assert_eq!(rows(&app), picked);
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let (m, _) = read_manifest(&dir).unwrap().unwrap();
    let read = test_read::read_saved(&dir, &m, &app.entry_settings(&m)).unwrap();
    let read: Vec<_> = (read.iter())
        .map(|(_, _, m)| serde_json::to_value(m).unwrap())
        .collect();
    assert_eq!(picked, read);
    let _ = std::fs::remove_dir_all(&base);
}

/// A finished test's saved take gone, its lift then changed: its table says
/// that its figures are the listening's, and the next save, of the sound
/// or of its analysis alone, reads it again (#4196).
#[test]
fn a_lift_changed_with_the_tests_saved_take_gone_says_so() {
    for what in ["take-gone", "take-gone-kept"] {
        let base = base(what);
        let mut app = guided_stopped(&base, guided::Test::new());
        app.save_into(&base.join("full"));
        app.wait_for_save();
        landed(&mut app);
        let note = |app: &TimegrapherApp| {
            let test = app.bench.test.guided.as_ref().unwrap();
            test.saved_read_note()
        };
        assert_eq!(note(&app), None);
        let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
        std::fs::rename(&dir, base.join("elsewhere")).unwrap();
        app.set_lift(60.0);
        landed(&mut app);
        let said = note(&app).expect("it says so");
        assert!(
            said.contains("heard while listening") && said.contains("isn't where it was saved"),
            "{said}"
        );
        assert_eq!(guided_rates(&app).len(), 2, "{what}");
        // Another beat rate leaves those figures, so it says they are from
        // before it.
        app.change_bph(Some(21_600));
        landed(&mut app);
        let said = note(&app).expect("it says so");
        assert!(said.contains("before the beat rate"), "{said}");
        app.change_bph(Some(28_800));
        app.set_lift(52.0);
        landed(&mut app);
        let said = note(&app).expect("it says so");
        assert!(said.contains("heard while listening"), "{said}");
        if what == "take-gone" {
            app.save_into(&base.join("again"));
            app.wait_for_save();
        } else {
            analysis_kept(&mut app, &base);
        }
        landed(&mut app);
        assert_eq!(note(&app), None, "{what}: read again");
        let test = app.bench.test.guided.as_ref().unwrap();
        assert_eq!(test.saved_read, guided::SavedRead::Read, "{what}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Wait for the analysis asked for to be written, but not for the test to
/// be read again from it: where it is.
fn analysis_kept(app: &mut TimegrapherApp, parent: &Path) -> PathBuf {
    app.start_analysis_save(parent);
    while app.bench.keeping.analysis_save.is_some() {
        app.poll_analysis_save();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (kept, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
    kept
}

/// Wait for the finished test to be read again.
fn test_read_again(app: &mut TimegrapherApp) {
    let t = std::time::Instant::now();
    while app.bench.results.bg.test_read.is_some() {
        app.poll();
        assert!(t.elapsed().as_secs() < 120, "still reading");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A kept analysis moved while its test is read again from it: the take
/// saved in full keeps its own results (#2070).
#[test]
fn a_kept_analysis_moved_while_read_leaves_the_takes_results() {
    let base = base("kept-moved");
    let mut app = guided_stopped(&base, guided::Test::new());
    app.save_into(&base.join("full"));
    app.wait_for_save();
    test_read_again(&mut app);
    let full = app.bench.session.saved_to().expect("saved").to_path_buf();
    let results = full.join(guided::RESULTS_FILE);
    let was = std::fs::read_to_string(&results).unwrap();
    app.set_masked(Vec::from([(20.0, 24.0)]));
    let kept = analysis_kept(&mut app, &base.join("masked"));
    assert!(app.bench.results.bg.test_read.is_some(), "reading");
    timegrapher_core::recorder::rename_settled(&kept, &base.join("moved")).unwrap();
    test_read_again(&mut app);
    assert_eq!(std::fs::read_to_string(&results).unwrap(), was);
    let _ = std::fs::remove_dir_all(&base);
}

/// A test read from its sound stays so: its analysis kept after, and the
/// take saved again, start no reading (#2070).
#[test]
fn a_test_read_from_its_sound_is_not_read_again_for_a_kept_analysis() {
    let base = base("kept-after");
    let mut app = guided_stopped(&base, guided::Test::new());
    app.save_into(&base.join("full"));
    app.wait_for_save();
    // Still being read from the sound: the analysis kept doesn't take over.
    analysis_kept(&mut app, &base.join("early"));
    test_read_again(&mut app);
    let results = |app: &TimegrapherApp| {
        let full = app.bench.session.saved_to().expect("saved");
        std::fs::read_to_string(full.join(guided::RESULTS_FILE)).unwrap()
    };
    assert!(!results(&app).contains("listened"), "{}", results(&app));
    analysis_kept(&mut app, &base.join("late"));
    assert!(app.bench.results.bg.test_read.is_none(), "kept after");
    app.save_into(&base.join("full"));
    app.wait_for_save();
    assert!(app.bench.results.bg.test_read.is_none(), "saved again");
    let _ = std::fs::remove_dir_all(&base);
}

/// A guided test stopped part way on a card 100 ppm fast: from Stop on its
/// table is on the card's clock, as the Rate card is, before its take is
/// saved, once read again from it, and after a mask changed since (#3885).
#[test]
fn after_stop_a_guided_tests_table_is_on_the_cards_clock() {
    let kinds = [
        ("positions", guided::Test::new()),
        ("poise", guided::Test::poise()),
        ("complication", guided::Test::complication(Position::DialUp)),
    ];
    for (what, test) in kinds {
        let base = base(what);
        let mut app = guided_stopped(&base, test);
        let ended = |a: &TimegrapherApp| a.bench.test.guided.as_ref().unwrap().saved_read.clone();
        assert_eq!(ended(&app), guided::SavedRead::Pending, "{what}");
        let stopped = guided_rates(&app);
        assert_eq!(stopped.len(), 2, "{what}");
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let t = std::time::Instant::now();
        while app.bench.results.bg.test_read.is_some() {
            app.poll();
            assert!(t.elapsed().as_secs() < 120, "{what}: still reading");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(ended(&app), guided::SavedRead::Read, "{what}");
        assert_near(&stopped, &guided_rates(&app), what);
        // The take read whole again leaves the figures read from its save.
        let saved = guided_rates(&app);
        app.start_stop_read();
        while app.stop_read_waits().is_some() {
            app.poll_stop_read();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.stopped_take().is_some(), "{what}: read whole again");
        assert_eq!(ended(&app), guided::SavedRead::Read, "{what}");
        assert_eq!(guided_rates(&app), saved, "{what}");
        app.set_masked(vec![(20.0, 20.6)]);
        assert_eq!(ended(&app), guided::SavedRead::Pending, "{what}");
        for r in stopped.iter().chain(&guided_rates(&app)) {
            assert!((r - 13.65).abs() < 0.05, "{what}: {r}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A long take stopped on a card 100 ppm fast: the Power Reserve pane's
/// hours are on the card's clock, 8.64 s/d from the engine's own (#3885).
#[test]
fn after_stop_a_long_takes_hours_are_on_the_cards_clock() {
    use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
    let base = base("long");
    let mut app = stopped(&base, &watch(28_800, 200.0), &[], 100.0, None);
    let _ = std::fs::remove_dir_all(&base);
    let log = super::masks_tests::long_log(6.5);
    app.long_engine(LiveAnalyzer::from_log(log, LiveConfig::default()));
    let run = app.long_take_reader().expect("a take")().expect("a run");
    let hours = run.results.expect("read").hours;
    assert!(hours.len() > 5, "{}", hours.len());
    for h in hours {
        let rate = h.rate_s_per_day.expect("a rate");
        assert!((rate - 4.32 - 8.64).abs() < 0.01, "{rate}");
    }
}

/// The amplitudes of the 2 s windows Distributions shows, degrees.
fn dist_amplitudes(app: &TimegrapherApp) -> Vec<f64> {
    app.position_windows()
        .iter()
        .filter_map(|w| w.mean())
        .collect()
}

/// A mask, a lift angle and a position changed after a stop, the take
/// paused before it: Steadiness and Distributions follow each, as the
/// saved copy opened does.
#[test]
fn after_stop_a_paused_takes_panes_follow_each_change() {
    let base = base("changed");
    let audio = watch(28_800, 200.0);
    let moves = [(140.0, Position::DialDown)];
    let mut app = stopped(&base, &audio, &moves, 0.0, Some(60.0));
    let frame = |app: &mut TimegrapherApp| {
        app.poll_stop_read();
        app.refresh_trend();
        (steady(app), dist_amplitudes(app))
    };
    let mut was = frame(&mut app);
    type Change = fn(&mut TimegrapherApp);
    let changes: [(&str, Change); 3] = [
        ("a mask", |a| a.set_masked(vec![(300.0, 306.0)])),
        ("a lift angle", |a| a.set_lift(46.0)),
        ("a position", |a| {
            let at = a.bench.session.stretches()[1].0;
            a.move_position_change(at, at + 10.0);
        }),
    ];
    for (what, change) in changes {
        change(&mut app);
        let now = frame(&mut app);
        assert_ne!(was, now, "{what}");
        let opened = saved_and_opened(&mut app, &base);
        assert_eq!(now.0, steady(&opened), "{what}");
        assert_near(&now.1, &dist_amplitudes(&opened), what);
        was = now;
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// What the panes show once `app`'s stopped take is read whole: the beats
/// Steadiness reads, and the amplitudes of Distributions and the chart.
fn panes_once_read(app: &mut TimegrapherApp) -> ((usize, usize), Vec<f64>, Vec<f64>) {
    let t = std::time::Instant::now();
    app.poll_stop_read();
    while app.stop_read_waits().is_some() {
        assert!(t.elapsed().as_secs() < 120, "the Stop read");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_stop_read();
    }
    assert!(app.stopped_take().is_some(), "read whole");
    app.refresh_trend();
    panes(app)
}

/// See [`panes_once_read`].
fn panes(app: &TimegrapherApp) -> ((usize, usize), Vec<f64>, Vec<f64>) {
    let chart = app.bench.results.trend.iter();
    let chart = chart.filter_map(|p| p.amplitude_deg).collect();
    (steady(app), dist_amplitudes(app), chart)
}

/// A lift angle and a mask changed while the take just stopped is still
/// being read: every pane follows them once it is read, as the saved copy
/// opened does, with a pause in the take and without (#4000).
#[test]
fn a_change_made_while_the_stopped_take_is_read_reaches_every_pane() {
    for pause in [None, Some(60.0)] {
        let base = base("while-read");
        let mut app = stopped(&base, &watch(28_800, 200.0), &[], 0.0, pause);
        app.start_stop_read();
        app.set_lift(46.0);
        app.set_masked(vec![(20.0, 40.0)]);
        assert!(app.stop_read_waits().is_some(), "still being read");
        let now = panes_once_read(&mut app);
        let opened = panes(&saved_and_opened(&mut app, &base));
        assert_eq!(now.0, opened.0, "{pause:?}");
        assert_near(&now.1, &opened.1, "Distributions");
        assert_near(&now.2, &opened.2, "the chart");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A co-axial calibre picked after Stop, once the take is read and then
/// while it still is, and a Swiss lever between: the take is read for the
/// calibre's escapement, as its saved copy opens (#4005).
#[test]
fn a_calibre_picked_after_stop_reads_the_take_for_its_escapement() {
    let base = base("escapement");
    let mut app = stopped(&base, &watch(21_600, 60.0), &[], 0.0, None);
    let picks = [
        ("Omega 3861", false),
        ("Miyota 8215", false),
        ("Omega 3861", true),
    ];
    for (calibre, while_read) in picks {
        if while_read {
            app.start_stop_read();
        }
        app.pick_calibre(calibre.into());
        app.keep_escapement();
        let now = panes_once_read(&mut app);
        let opened = saved_and_opened(&mut app, &base);
        let error = |a: &TimegrapherApp| a.card_reading().expect("a reading").beat_error_ms;
        let lever = calibre == "Miyota 8215";
        assert_eq!(error(&app).is_some(), lever, "{calibre}");
        assert_eq!(error(&opened).is_some(), lever, "{calibre}");
        let opened = panes(&opened);
        assert_eq!(now.0, opened.0, "{calibre}");
        assert_near(&now.1, &opened.1, calibre);
        assert_near(&now.2, &opened.2, calibre);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A session heard from [`hear`], kept under `base` by a recorder `set` up.
fn kept_session(base: &Path, set: impl FnOnce(&mut Recorder)) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "after stop".into());
    app.bench.session.listen();
    let info = app.info("after stop", 48000, 16);
    let mut r = Recorder::start(&base.join("live"), info).unwrap();
    set(&mut r);
    app.bench.session.recorder = Some(r);
    app
}

/// Seconds `from` to `to` of a watch at +5 s/d heard on a card 100 ppm
/// fast: 13.65 s/d on true time.
fn hear(app: &mut TimegrapherApp, tx: &Sender<Event>, from: usize, to: usize) {
    hear_late(app, tx, (from, to), |_| 0.0);
}

/// [`hear`], block `k` of 20 ms arriving `late_s(k)` late.
fn hear_late(
    app: &mut TimegrapherApp,
    tx: &Sender<Event>,
    (from, to): (usize, usize),
    late_s: impl Fn(usize) -> f64,
) {
    static AUDIO: std::sync::OnceLock<Audio> = std::sync::OnceLock::new();
    let audio = AUDIO.get_or_init(|| watch(28_800, 120.0));
    for k in from * 50..to * 50 {
        let us = 3e6 + ((k + 1) as f64 * 0.02 * (1.0 - 1e-4) + late_s(k)) * 1e6;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
        let samples = audio.samples[k * 960..(k + 1) * 960].to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
    }
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
}

/// The Rate card's rate, and the strip's clock.
fn rate_and_clock(app: &TimegrapherApp) -> (f64, Option<f64>) {
    let rate = app.card_reading().and_then(|r| r.rate_s_per_day);
    (rate.expect("a rate"), app.take_rate_clock().map(|c| c.ppm))
}

/// A take whose first hour is in its saved take alone, as listening leaves
/// one of over an hour, listened to again and stopped: whole nowhere, so
/// not read again. Its cards and strip are on the card's clock from the
/// Stop on, as its saved copy opens, and not 8.64 s/d off (#3895); a
/// guided test's last position measured again (#3012) too (#3888).
#[test]
fn a_take_whole_nowhere_at_stop_is_on_the_cards_clock() {
    let base = base("again");
    let mut app = kept_session(&base, Recorder::keep_saved_hours_in_copy);
    let tx = super::tests::queued_capture(&mut app, &base);
    hear(&mut app, &tx, 0, 60);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    app.stop();
    app.save_again();
    app.wait_for_save();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some()
        || app.bench.session.recorder.as_ref().unwrap().releasing()
    {
        assert!(t.elapsed().as_secs() < 120, "read, and let go");
        app.poll_stop_read();
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let answer = app.resume_opening();
    let (c, tx) = super::tests::quiet_input(&base.join("again"));
    answer.send(Ok(c)).unwrap();
    app.poll();
    assert!(app.running(), "{:?}", app.message);
    app.bench.test.guided = Some(guided::Test::new());
    hear(&mut app, &tx, 60, 120);
    app.stop();
    app.bench_frame(true);
    assert!(app.stopped_take().is_none(), "whole nowhere");
    assert!(app.stop_read_waits().is_none(), "no wait");
    let at_stop = rate_and_clock(&app);
    app.save_again();
    app.wait_for_save();
    app.bench_frame(true);
    assert_eq!(rate_and_clock(&app), at_stop, "nothing changes after");
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let opened = rate_and_clock(&opened_take(&dir));
    let _ = std::fs::remove_dir_all(&base);
    assert!((at_stop.0 - opened.0).abs() < 0.3, "{at_stop:?} {opened:?}");
    assert!((at_stop.0 - 13.65).abs() < 0.1, "{at_stop:?}");
    assert_eq!(at_stop.1, opened.1, "the strip's clock");
}

/// A take kept with no sound can't be read again at Stop: it is on its
/// clock log's clock then too, where its card has no kept correction, and
/// back on live's once listened to again (#3895).
#[test]
fn a_take_kept_with_no_sound_is_on_the_cards_clock_at_stop() {
    let base = base("no-sound");
    let mut app = kept_session(&base, |r| r.without_sound().unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    hear(&mut app, &tx, 0, 120);
    app.bench_frame(true);
    let heard = rate_and_clock(&app);
    assert!(
        (heard.0 - 5.0).abs() < 0.1 && heard.1.is_none(),
        "{heard:?}"
    );
    app.stop();
    app.bench_frame(true);
    let (rate, ppm) = rate_and_clock(&app);
    assert!((rate - 13.65).abs() < 0.1, "{rate} {:?}", app.message);
    assert!((ppm.expect("its log's") - 100.0).abs() < 1.5, "{ppm:?}");
    let source = app.bench.take.take_clock_source.clone();
    assert!(source.unwrap_or_default().contains("clock.csv"));
    let length_s = app.bench.recording.live.as_ref().unwrap().duration_s();
    let clock = app.bench.take.take_clock.clone().expect("a clock");
    assert!(clock.witnesses(30.0), "the log's own map, no pause in it");
    app.bench.session.resume("test").unwrap();
    app.bench.session.resumed_at(length_s);
    app.bench_frame(true);
    let _ = std::fs::remove_dir_all(&base);
    assert!(rate_and_clock(&app).1.is_none(), "live's again");
}

/// Hold back the end of the ended test's save until what this gives is let
/// go: with sound, its results land then, as the save took them.
fn held_save(app: &mut TimegrapherApp) -> std::sync::mpsc::Sender<()> {
    let (go, held) = std::sync::mpsc::channel::<()>();
    let Some(s) = app.bench.keeping.saving.as_mut() else {
        app.hold_kept_write(held);
        return go;
    };
    let file = s.dest.join(timegrapher_core::power_reserve::FILE);
    let none = std::thread::spawn(|| Err(std::io::ErrorKind::Other.into()));
    let write = std::mem::replace(&mut s.thread, none);
    s.thread = std::thread::spawn(move || {
        let done = write.join().unwrap();
        let took = std::fs::read(&file).unwrap();
        let _ = held.recv();
        std::fs::write(&file, took).unwrap();
        done
    });
    go
}

/// A Power Reserve Test stopped, too short to time its card while listening
/// or timed otherwise then: its hours go on the clock its take's cards are
/// on, and into its take, read whole or, kept as its analysis, from its clock
/// log alone (#4534). A lift angle changed then moves no rate, nor
/// does listening on. A take kept with its hours as they were heard opens
/// with them on its card's clock, its file left as it is.
#[test]
fn a_short_runs_hours_are_on_the_cards_clock_after_stop() {
    use timegrapher_core::power_reserve::{read_in, FILE};
    fn table(app: &TimegrapherApp) -> f64 {
        let t = app.bench.test.reserve.as_ref().unwrap();
        let hours = &t.results.as_ref().expect("a run").hours;
        hours[0].rate_s_per_day.expect("a rate")
    }
    #[track_caller]
    fn on_true_time(app: &mut TimegrapherApp, what: &str) {
        let t = std::time::Instant::now();
        let ctx = egui::Context::default();
        while (table(app) - 13.65).abs() > 0.1 {
            assert!(t.elapsed().as_secs() < 120, "{what}: {}", table(app));
            app.bench_frame(true);
            app.old_hours_shown(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let card = rate_and_clock(app).0;
        assert!((card - table(app)).abs() < 0.1, "{what}: {card}");
    }
    for sound in [true, false] {
        let base = base("short-run");
        let mut app = kept_session(&base, |_| {});
        let root = base.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Pepsi")).unwrap();
        let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
        drop(lib);
        app.use_library(Some(root));
        app.pick_watch(&pepsi);
        let tx = super::tests::queued_capture(&mut app, &base);
        app.bench.test.reserve_keep_sound = sound;
        app.begin_reserve();
        if !sound {
            // As over 20 minutes in, by a clock still 50 ppm short.
            let fit = timegrapher_core::take::clock(None, 0, 0, None, Some(50.0), 120.0);
            app.bench.recording.clock_track = Some(ClockTrack {
                device: "Mic A".into(),
                id: None,
                port: None,
                shown: "Mic A".into(),
                tracker: timegrapher_core::clock::ClockTracker::new(48_000),
                next_s: CLOCK_MEASURE_S,
                fit: fit.unwrap(),
            });
        }
        hear(&mut app, &tx, 0, 120);
        app.bench_frame(true);
        app.reserve_follow();
        if sound {
            // Recording into its folder, as it does each few seconds.
            app.wait_for_save();
            app.save_again_as(Streamed::Yes);
            app.wait_for_save();
            assert!(app.bench.session.saved_to().is_some(), "into its folder");
        }
        app.stop_listening();
        let heard = table(&app);
        let on = if sound { 5.0 } else { 9.32 };
        assert!((heard - on).abs() < 0.1, "{heard}");
        let was = app.bench.test.reserve.as_ref().unwrap().results.clone();
        // Its take is still being written as they are read again, on what
        // the save took at Stop.
        let t = std::time::Instant::now();
        while !app.saving_asked() && !app.kept_saving_under(&base) {
            assert!(t.elapsed().as_secs() < 120, "no save");
            app.pump();
        }
        assert_eq!(table(&app), heard, "before the save");
        let go = held_save(&mut app);
        on_true_time(&mut app, "stopped");
        drop(go);
        let t = std::time::Instant::now();
        while app.bench.keeping.saving.is_some() || app.bench.session.saved_to().is_none() {
            assert!(t.elapsed().as_secs() < 120, "never saved");
            app.pump();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let take = app.bench.session.saved_to().expect("saved").to_path_buf();
        let kept = read_in(&take).unwrap().expect("its run");
        assert_eq!(kept.hours[0].rate_s_per_day, Some(table(&app)), "kept");

        let rate = table(&app);
        let ctx = egui::Context::default();
        app.set_lift(44.0);
        app.reserve_read_now();
        assert!((table(&app) - rate).abs() < 0.01, "{rate} {}", table(&app));
        let length_s = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.bench.session.resume("test").unwrap();
        app.bench.session.resumed_at(length_s);
        app.bench_frame(true);
        app.old_hours_shown(&ctx);
        app.reserve_read_now();
        assert!((table(&app) - rate).abs() < 0.01, "listening on");

        if sound {
            let text = was.expect("heard").to_json();
            std::fs::write(take.join(FILE), &text).unwrap();
            let mut opened = opened_take(&take);
            on_true_time(&mut opened, "opened");
            assert_eq!(std::fs::read_to_string(take.join(FILE)).unwrap(), text);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Power Reserve Test's take copied to another folder just after Stop, its
/// hours read again on its own clock while the copy is written: the take and
/// the copy both have them (#4586), the take once it can be written to where
/// it couldn't then.
#[test]
fn a_take_copied_just_after_stop_has_the_hours_read_again_in_both() {
    use timegrapher_core::power_reserve::{read_in, Results, FILE};
    fn rate(r: Option<&Results>) -> f64 {
        let hours = &r.expect("a run").hours;
        hours[0].rate_s_per_day.expect("a rate")
    }
    let table = |app: &TimegrapherApp| {
        let t = app.bench.test.reserve.as_ref().unwrap();
        rate(t.results.as_ref())
    };
    let kept = |take: &Path| rate(read_in(take).unwrap().as_ref());
    for fails in [false, true] {
        let base = base("copied-run");
        let mut app = kept_session(&base, |_| {});
        let tx = super::tests::queued_capture(&mut app, &base);
        app.bench.test.reserve_keep_sound = true;
        app.begin_reserve();
        hear(&mut app, &tx, 0, 120);
        app.bench_frame(true);
        app.reserve_follow();
        app.stop_listening();
        app.wait_for_save();
        app.save_into(&base.join("one"));
        app.wait_for_save();
        let one = app.bench.session.saved_to().expect("saved").to_path_buf();
        let heard = table(&app);
        assert!((heard - 5.0).abs() < 0.1, "{heard}");
        app.save_into(&base.join("two"));
        let go = held_save(&mut app);
        if fails {
            // A folder of its name is in the way of the file.
            std::fs::remove_file(one.join(FILE)).unwrap();
            std::fs::create_dir_all(one.join(FILE).join("in the way")).unwrap();
        }
        let t = std::time::Instant::now();
        let ctx = egui::Context::default();
        while (table(&app) - 13.65).abs() > 0.1 {
            assert!(t.elapsed().as_secs() < 120, "{}", table(&app));
            app.bench_frame(true);
            app.old_hours_shown(&ctx);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if !fails {
            assert_eq!(kept(&one), table(&app), "its take, at once");
        }
        drop(go);
        app.wait_for_save();
        let two = app.bench.session.saved_to().expect("saved").to_path_buf();
        assert_ne!(one, two);
        assert_eq!(kept(&two), table(&app), "the copy");
        if fails {
            std::fs::remove_dir_all(one.join(FILE)).unwrap();
            assert!(app.reserve_written_now());
        }
        assert_eq!(kept(&one), table(&app), "its take");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take paused 30 s, not read whole at its Stop: the session's times hold
/// the pause already, so its clock adds none, whether its clock log corrects
/// or is too loose to. Such a log leaves the rate to the USB lines measured
/// while listening, or the correction kept for its input (#3895).
#[test]
fn a_paused_take_not_read_whole_counts_its_pause_once() {
    use timegrapher_core::usbclock::{LiveClock, UsbClock};
    // The clock on show, and where it puts the 150 s session's end.
    let shown = |app: &mut TimegrapherApp| {
        app.bench_frame(true);
        let clock = live_usb::reading_clock(app.bench.take.take_clock.as_ref(), false, None, 150.0);
        let end_s = clock.as_ref().map_or(150.0, |c| c.map(150.0) - c.map(0.0));
        assert!((end_s - 150.0).abs() < 0.1, "{end_s}");
        clock.map(|c| c.ppm)
    };
    let from_log = |app: &TimegrapherApp| {
        let source = app.bench.take.take_clock_source.as_deref();
        source.is_some_and(|s| s.contains("clock log clock.csv"))
    };
    for loose in [false, true] {
        let base = base("paused-log");
        let mut app = kept_session(&base, |r| r.without_sound().unwrap());
        let tx = super::tests::queued_capture(&mut app, &base);
        let late = |k: usize| match loose {
            true => f64::from((k as u32 / 50).wrapping_mul(2_654_435_761) >> 16) / 65_536.0 * 0.2,
            false => 0.0,
        };
        hear_late(&mut app, &tx, (0, 60), late);
        let now = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.bench.session.pause(now).unwrap().unwrap();
        app.bench.session.resume("test").unwrap();
        let live = app.bench.recording.live.as_mut().unwrap();
        live.skip(30.0);
        let now = live.duration_s();
        app.bench.session.resumed_at(now);
        hear_late(&mut app, &tx, (60, 120), |k| 30.0 + late(k));
        app.stop();
        let ppm = shown(&mut app);
        if !loose {
            assert!((ppm.expect("its log's") - 100.0).abs() < 5.0, "{ppm:?}");
        } else {
            assert_eq!(ppm, None, "too loose");
            app.put_input_clock(Some(clockstore::DeviceClock {
                device: "after stop".into(),
                id: None,
                port: None,
                ppm: 40.0,
                ppm_sd: None,
                span_s: 600.0,
                measured_utc: "2026-12-24T10:00:00Z".into(),
                source: "measure".into(),
            }));
            assert_eq!(shown(&mut app), Some(40.0), "the kept correction");
            assert!(from_log(&app), "with the log for its breaks");
            let clock = UsbClock {
                ppm: 60.0,
                lines: 8,
                spread_ppm: 0.2,
            };
            let u = app.bench.recording.live_usb.as_mut().unwrap();
            // Over all 120 s, so the app's own read of the first 60 s, in
            // already or not, doesn't stand in its place.
            u.measured(LiveClock::Measured {
                clock,
                over_s: 120.0,
            });
            assert_eq!(shown(&mut app), Some(60.0), "the lines");
            assert!(from_log(&app), "with the log for its breaks");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A guided test stopped on a take not read whole: its table is on the
/// card's clock with the Rate card, not left on live's (#3895).
#[test]
fn a_guided_test_not_read_whole_has_its_table_on_the_cards_clock() {
    let base = base("test-no-sound");
    let mut app = kept_session(&base, |r| r.without_sound().unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    app.bench.test.guided = Some(guided::Test::new().timed(5.0, 40.0));
    app.bench.session.set_settle_s(5.0);
    let ctx = egui::Context::default();
    for s in 0..120 {
        hear(&mut app, &tx, s, s + 1);
        let now = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.guided_tick(&ctx);
        let t = app.bench.test.guided.as_mut().unwrap();
        let read = t.tick(now) == guided::Phase::Turn && !t.needs_reading();
        if read && t.readings_so_far().len() == 1 {
            app.apply_guided_action(guided::Action::Next, now);
        }
    }
    app.stop_test();
    let heard = guided_rates(&app);
    app.bench_frame(true);
    let stopped = guided_rates(&app);
    let _ = std::fs::remove_dir_all(&base);
    assert!(app.stopped_take().is_none(), "whole nowhere");
    assert_eq!((heard.len(), stopped.len()), (2, 2));
    for (heard, stopped) in heard.iter().zip(&stopped) {
        assert!((heard - 5.0).abs() < 0.1, "live's: {heard}");
        assert!((stopped - 13.65).abs() < 0.1, "the card's: {stopped}");
    }
}

/// A Settle cut short by the next move, and one by Stop: the take keeps the
/// Settle it was taken with, and stopped or opened the cards count to its
/// full time, from a stand's arrival where it turned the watch (#3889).
#[test]
fn a_settle_cut_short_counts_to_its_full_time_opened_too() {
    use Position::*;
    for (what, turned, ends) in [
        ("by hand", None, [50.0, 60.0]),
        ("by a stand", Some((30.0, 34.0)), [54.0, 60.0]),
    ] {
        let base = base("cut");
        let moves = [(30.0, DialDown), (40.0, CrownUp)];
        let mut app = stopped(&base, &watch(28_800, 44.0), &moves, 0.0, None);
        app.bench.take.masked.extend(turned);
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
        assert_eq!(timegrapher_core::recorder::settle_kept(&dir), Some(20.0));
        let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        assert!(!toml.contains("settle_s = 20"), "v1.2.1 opens it: {toml}");
        let mut opened = opened_take(&dir);
        assert_eq!(opened.bench.session.settle_read(), 20.0, "{what}");
        assert!(!opened.marks_unsaved(), "{what}: opened, not changed");
        let says = |a: &mut TimegrapherApp, t: f64| {
            a.bench.panes_view.strip_end = Some(t);
            a.waiting(a.card_reading().as_ref()).map(|w| w.0)
        };
        for (t, end) in [(35.0, ends[0]), (39.0, ends[0]), (43.0, ends[1])] {
            let settling = Some(format!("Settling, {} s", end - t));
            // The stand's turn isn't this take's own while it is heard.
            if turned.is_none() {
                assert_eq!(says(&mut app, t), settling, "{what}, stopped, {t} s");
            }
            assert_eq!(says(&mut opened, t), settling, "{what}, opened, {t} s");
        }
        opened.bench.session.set_settle_s(45.0);
        let table = opened.free_table(&egui::Context::default()).unwrap();
        let marks = opened.free_marks(&table);
        assert_eq!(marks.settle_s, 20.0, "the take's, not the pane's: {what}");
        // Set anew and saved with the positions, it is kept too.
        opened.bench.session.resettle(3.0);
        opened.save_marks();
        assert_eq!(timegrapher_core::recorder::settle_kept(&dir), Some(3.0));
        let mut again = opened_take(&dir);
        assert_eq!(again.bench.session.settle_read(), 3.0, "{what}, saved");
        // A session.json cut off half way holds no positions back.
        let about = dir.join(timegrapher_core::take::RECORD);
        let half = "{\"lift_deg\": 52.0, ";
        std::fs::write(&about, half).unwrap();
        again.bench.session.resettle(4.0);
        assert!(again.marks_unsaved());
        again.save_marks();
        assert!(!again.marks_unsaved(), "{what}: {:?}", again.message);
        assert_eq!(std::fs::read_to_string(&about).unwrap(), half, "as it was");
        let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let _ = std::fs::remove_dir_all(&base);
        assert!(toml.contains(&format!("start_s = {:.1}", ends[1] - 16.0)));
    }
}
