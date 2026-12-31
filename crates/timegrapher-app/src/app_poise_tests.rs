//! The Dynamic Poise test and its pane (#1474): set up at 9H with the
//! card at 10, led through the eight upright stops, kept out of the
//! Positions Test's pane, and drawn with core's fit.

use super::poise_pane::PoiseView;
use super::tests::{queued_capture, save_failure_fixture, synthetic_varying, themed};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// The Watches view's Dynamic Poise Test sets the take up on the Bench:
/// its pane shows, the card turns to 10 at 9H, and nothing starts until
/// Start Test.
#[test]
fn a_dynamic_poise_test_is_set_up_at_9h_with_the_card_at_10() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.watches_view.view = View::Watches;
    assert!(!pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::DynamicPoise
    ));
    assert!(!app.bench.test.ten_positions);
    app.new_take(NewTake::Poise, false);
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.ready_test(), Some(NewTake::Poise));
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::DynamicPoise
    ));
    assert_eq!(app.bench.take.position, Position::CrownDown);
    assert_eq!(app.bench.take.position.witschi(), "9H");
    assert!(
        app.bench.test.ten_positions,
        "Start was pressed: the card shows the eight"
    );
    assert!(app.bench.test.guided.is_none() && !app.running());
    assert_eq!(NewTake::Poise.name(), "Dynamic Poise Test");
}

/// The pane's words before a test lead with the button to press next:
/// New Test, then, once the test is set up, Start Test on the Listen card,
/// as the Positions Test's (#2184: a newcomer pressed the Listen card's
/// button first and got a Quick Listen).
#[test]
fn the_intro_names_new_test_then_start_test() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let before = draw(&mut app, Pane::DynamicPoise);
    assert!(
        before.contains("New Test leads you through the eight upright positions"),
        "{before}"
    );
    assert!(
        !before.contains("Start Test, on the Listen card"),
        "{before}"
    );
    // Another test set up is not this one: still New Test (Vernon 164).
    app.new_take(NewTake::Complication, false);
    let other = draw(&mut app, Pane::DynamicPoise);
    assert!(
        other.contains("New Test leads you through the eight upright positions"),
        "{other}"
    );
    app.new_take(NewTake::Poise, false);
    let set_up = draw(&mut app, Pane::DynamicPoise);
    assert!(
        set_up.contains("Start Test, on the Listen card, leads you through the eight"),
        "{set_up}"
    );
}

/// Cancel Test, or a test's take thrown away, leaves the Bench as it was
/// before New Test: the card back on its position, with its 6 or 10
/// (Shane, #2340). A test whose take is kept leaves the card as the test
/// left it, at 10.
#[test]
fn a_test_let_go_puts_the_card_back_as_it_was() {
    // Set up, then Cancel Test: from Crown Left, and from Dial Up at 6.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_position(Position::CrownLeft);
    app.new_take(NewTake::Positions, false);
    assert_eq!(app.bench.take.position, Position::DialUp, "where it begins");
    // A second test set up over the first keeps the card from before both.
    app.new_take(NewTake::Poise, false);
    assert_eq!(app.bench.take.position, Position::CrownDown);
    app.leave_ready_test();
    assert_eq!(app.bench.take.position, Position::CrownLeft);
    assert!(!app.bench.test.ten_positions);
    // Shane's sequence: Dial Up at 6, a Dynamic Poise Test begun, ended,
    // then thrown away from the Keep question; and the same kept.
    let card_after = |how: &str| {
        let (mut app, base) = save_failure_fixture(&format!("poise-card-{how}"));
        app.new_session();
        app.set_position(Position::DialUp);
        app.bench.test.ten_positions = false;
        app.new_take(NewTake::Poise, false);
        assert!(app.bench.test.ten_positions);
        // Start Test: listening begins first, then the test.
        app.bench.test.test_ready = None;
        app.reset_session(48000, "test".into());
        app.bench.session.listen();
        app.bench.session.recorder =
            Some(Recorder::start(&base.join("live2"), app.info("test", 48000, 16)).unwrap());
        super::tests::append_save_test_second(&mut app, 1);
        app.bench.test.guided = Some(guided::Test::poise());
        assert_eq!(app.bench.take.position, Position::CrownDown);
        if how == "kept" {
            app.save_into(&base.join("saved"));
            app.wait_for_save();
            assert!(app.bench.session.saved_to().is_some(), "{:?}", app.message);
        }
        // Throw Away on the Keep question.
        app.bench.test.test_keep = None;
        app.new_session();
        let card = (app.bench.take.position, app.bench.test.ten_positions);
        app.bench.session.discard_recording();
        let _ = std::fs::remove_dir_all(base);
        card
    };
    assert_eq!(card_after("thrown"), (Position::DialUp, false));
    assert_eq!(card_after("kept"), (Position::CrownDown, true));
}

/// A Power Reserve Test set up, the card then moved for it, begun and
/// thrown away: the card goes back to where it was before New Test, as
/// for the guided tests (Trevor 77 on #2471).
#[test]
fn a_thrown_away_power_reserve_test_puts_the_card_back() {
    let (mut app, base) = save_failure_fixture("reserve-card-thrown");
    app.new_session();
    app.set_position(Position::DialUp);
    app.bench.test.ten_positions = false;
    app.new_take(NewTake::PowerReserve, false);
    assert_eq!(app.ready_test(), Some(NewTake::PowerReserve));
    // Run in Crown Left at 10, set on the card before Start Test.
    app.bench.test.ten_positions = true;
    app.set_position(Position::CrownLeft);
    app.bench.test.test_ready = None;
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live2"), app.info("test", 48000, 16)).unwrap());
    super::tests::append_save_test_second(&mut app, 1);
    app.begin_reserve();
    assert!(app.bench.test.reserve.is_some() && app.bench.test.guided.is_none());
    assert_eq!(app.bench.take.position, Position::CrownLeft);
    app.new_session();
    assert_eq!(
        (app.bench.take.position, app.bench.test.ten_positions),
        (Position::DialUp, false)
    );
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// The test runs the eight upright stops in core's order, half way round
/// then 45° on (#4359), and its table lists them round the dial, 45°
/// apart, each named by the hour at the top.
#[test]
fn the_poise_order_and_its_tables_are_cores() {
    let core = |ps: &[Position]| ps.iter().map(|p| p.core()).collect::<Vec<_>>();
    let run = guided::Kind::Poise.order();
    assert_eq!(core(run), core_session::Position::POISE_RUN);
    let rows = guided::Kind::Poise.rows();
    assert_eq!(core(rows), core_session::Position::UPRIGHT);
    let hours: Vec<&str> = rows.iter().map(|p| p.witschi()).collect();
    assert_eq!(
        hours,
        ["9H", "7H30", "6H", "4H30", "3H", "1H30", "12H", "10H30"]
    );
}

/// A rate that goes once round as the watch turns, fastest with 6H at the
/// top: the eight stops are measured, the test ends by itself after the
/// eighth, core's fit names 6H, and the Positions Test's pane and its
/// 24 hour results take no part in it.
fn a_poise_test_measures_eight_stops_and_core_fits_the_wave(app: &TimegrapherApp) {
    assert!(!app.guided_running(), "ended after the eighth");
    let kept = app.poise_test().expect("the table stays");
    let readings = kept.readings.as_ref().unwrap();
    assert_eq!(readings.len(), 8);
    // The Mean row is over all eight, the 45° stops too.
    let table = guided::table(readings, guided::Kind::Poise);
    let rates: Vec<f64> = table.rows.iter().filter_map(|r| r.1).collect();
    assert_eq!(rates.len(), 8);
    let mean = rates.iter().sum::<f64>() / 8.0;
    assert!(
        (table.mean_rate.unwrap() - mean).abs() < 1e-9,
        "{:?}",
        table.mean_rate
    );
    assert!(kept.kept(&app.guided_about()).is_none(), "no 24 hour half");
    let fit = guided::poise_fit(readings).expect("fitted from eight");
    assert_eq!(fit.positions, 8);
    assert!(fit.wave_clear, "{}", fit.text);
    assert!(
        fit.short_text.contains("fastest near 6H at the top"),
        "{}",
        fit.short_text
    );
    assert!((fit.wave.size.value - 30.0).abs() < 3.0, "{}", fit.text);
    // Copy: the table in the pane's order, its stops named by the hour
    // (#2128), Average, no Largest Difference, then core's sentence.
    let text = guided::export_text(kept, &app.guided_about(), '\t');
    assert!(text.contains("\nCrown Down (9H)\t"), "{text}");
    assert!(!text.contains("(CD"), "{text}");
    assert!(
        text.contains("\nAverage\t") && text.contains("\tFrom Average (s/d)\t"),
        "{text}"
    );
    assert!(!text.contains("Largest Difference") && !text.contains("Vertical less"));
    assert!(text.trim_end().ends_with(&fit.text), "{text}");
}

/// The measured Dynamic Poise test's checks, each of them a test of its
/// own until #1757, on one measured take: measuring it was nearly all of
/// each one's time, about 12 s. Each check starts from the pane's view
/// and Info as measured; Save as Text…, which takes the app, runs last.
#[test]
fn a_measured_poise_test_passes_each_check() {
    let (mut app, base, tx) = measured("measured-checks");
    let fresh = (
        app.bench.panes_view.poise_views,
        app.bench.panes_view.poise_info,
    );
    let reset = |app: &mut TimegrapherApp| {
        app.bench.panes_view.poise_views = fresh.0;
        app.bench.panes_view.poise_info = fresh.1;
    };
    a_poise_test_measures_eight_stops_and_core_fits_the_wave(&app);
    a_measured_poise_tests_take_is_marked_as_one(&app);
    the_picture_has_its_key_and_mean_and_info_says_each_fact_once(&mut app);
    reset(&mut app);
    the_heavy_spot_is_in_a_facts_box_and_the_notes_in_info(&mut app);
    reset(&mut app);
    the_table_tightens_beside_the_picture_then_goes_under_it(&mut app);
    reset(&mut app);
    both_views_sit_side_by_side_where_there_is_room(&mut app);
    reset(&mut app);
    only_the_table_scrolls_and_a_short_pane_scrolls_the_picture(&mut app);
    reset(&mut app);
    the_dial_has_its_watch_case_behind_it(&mut app);
    reset(&mut app);
    save_as_text_writes_the_poise_tests_report(app, &base);
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A measured Dynamic Poise Test's take, saved or kept as its analysis
/// alone (both write [`TimegrapherApp::results_files`]), is marked as one,
/// so its Watches row names the test (#2002); no Positions Test results.
fn a_measured_poise_tests_take_is_marked_as_one(app: &TimegrapherApp) {
    use timegrapher_core::library::POISE_TEST_FILE;
    let files = app.results_files().unwrap();
    let mark = files
        .iter()
        .find(|f| f.0 == POISE_TEST_FILE)
        .expect("marked");
    assert_eq!(
        mark.1,
        timegrapher_core::poise_test::Mark::new(None, None, std::path::Path::new(""))
            .text()
            .as_bytes()
    );
    assert!(!files.iter().any(|f| f.0 == guided::RESULTS_FILE));
}

/// The checks of a take of the eight upright stops saved and opened
/// again, each of them a test of its own until #1757, on one such take:
/// saving and opening it was nearly all of each one's time, about 13 s.
/// Save as Text…, which takes the app, runs last.
#[test]
fn a_saved_and_opened_poise_take_passes_each_check() {
    let (mut app, base) = saved_and_opened("saved-checks", guided::Kind::Poise.order());
    a_saved_poise_take_opened_again_shows_its_stops_and_fit(&mut app);
    a_reopened_poise_takes_copy_copies_the_table_it_shows(&mut app);
    save_as_text_writes_an_opened_poise_takes_report(app, &base);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose stops were run round the dial in turn, as a test ran them
/// before #4359, opens with the same rates, amplitudes, rows and fit.
#[test]
fn a_poise_take_run_round_the_dial_opens_the_same() {
    let (mut app, base) = saved_and_opened("saved-round", guided::Kind::Poise.rows());
    a_saved_poise_take_opened_again_shows_its_stops_and_fit(&mut app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Dynamic Poise test run through its eight stops on a synthetic take,
/// 62 s each, whose rate goes 30 s/d each way once round, fastest at 6H
/// at the top; with its capture folder and channel.
fn measured(name: &str) -> (TimegrapherApp, std::path::PathBuf, impl Sized) {
    let base = std::env::temp_dir().join(format!("tg-app-poise-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let (t0, each, settle) = (5.0, 62.0, 2.0);
    let order = guided::Kind::Poise.order();
    // 30 s/d each way, fastest at 180° (6H at the top).
    let extra = move |t: f64| {
        let k = ((t - t0) / each).floor();
        if !(0.0..8.0).contains(&k) {
            return 0.0;
        }
        let deg = order[k as usize].core().top_deg().unwrap();
        30.0 * (deg - 180.0).to_radians().cos()
    };
    let mut app = synthetic_varying(t0 + 8.0 * each + 5.0, 4.0, extra);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let mut test = guided::Test::poise().timed(settle, each - settle);
    let mut t = t0;
    test.tick(t);
    for i in 0..order.len() {
        t += each;
        assert_eq!(test.tick(t), guided::Phase::Turn, "stop {i}");
        if i + 1 < order.len() {
            assert_eq!(test.advance(t), Some(order[i + 1]));
        }
    }
    app.bench.test.guided = Some(test);
    assert!(app.test_listening());
    assert!(app.positions_test().is_none(), "not the Positions Test's");
    let ctx = egui::Context::default();
    app.guided_tick(&ctx);
    (app, base, tx)
}

/// A take still being listened to, with `stops` marked by hand in turn,
/// `each` s apart, its rate 30 s/d each way round the dial (fastest with
/// 6H at the top, as `measured`, and no change dial up or down), its
/// sound kept; and its folder.
fn listened(name: &str, stops: &[Position]) -> (TimegrapherApp, std::path::PathBuf) {
    listened_each(name, stops, 62.0)
}

/// [`listened`] with stops `each` seconds long.
fn listened_each(
    name: &str,
    stops: &[Position],
    each: f64,
) -> (TimegrapherApp, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-app-poise-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let tops: Vec<Option<f64>> = stops.iter().map(|p| p.core().top_deg()).collect();
    let extra = move |t: f64| {
        let top = tops[((t / each).floor() as usize).min(tops.len() - 1)];
        top.map_or(0.0, |deg| 30.0 * (deg - 180.0).to_radians().cos())
    };
    let mut app = synthetic_varying(0.0, 0.0, |_| 0.0);
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let cfg = SynthConfig {
        duration_s: each * stops.len() as f64,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, extra);
    let per_stop = (each * 48_000.0) as usize;
    let mut second = 1_700_000_000;
    for (p, sound) in stops.iter().zip(audio.samples.chunks(per_stop)) {
        app.bench.session.set_state(session::State::Listening);
        app.set_position(*p);
        // A second at a time, each stamped, so the clock log can be read.
        for s in sound.chunks(48_000) {
            let block = timegrapher_core::capture::Block {
                samples: s.to_vec(),
                at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(second),
            };
            second += 1;
            let r = app.bench.session.recorder.as_mut().unwrap();
            r.write(&block).unwrap();
            app.bench.recording.live.as_mut().unwrap().push(s);
        }
        app.bench
            .recording
            .live
            .as_mut()
            .unwrap()
            .read_as_file_now();
    }
    (app, base)
}

/// The take in `dir` kept as of the watch `watch` at lift `lift_deg`: its
/// session file rewritten so; and the session file as it now is.
pub(crate) fn keep_watch_and_lift(
    dir: &Path,
    watch: &str,
    lift_deg: f64,
) -> timegrapher_core::session::Manifest {
    let file = dir.join(timegrapher_core::take::MANIFEST);
    let mut m: timegrapher_core::session::Manifest =
        toml::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    m.watch = Some(watch.into());
    m.lift = Some(lift_deg);
    m.lift_known = Some(true);
    std::fs::write(&file, toml::to_string(&m).unwrap()).unwrap();
    m
}

/// [`listened`], saved, then opened in a fresh app as a saved take is
/// opened (#1619); and the folder to remove.
pub(super) fn saved_and_opened(
    name: &str,
    stops: &[Position],
) -> (TimegrapherApp, std::path::PathBuf) {
    saved_and_opened_each(name, stops, 62.0)
}

/// [`saved_and_opened`] with stops `each` seconds long.
fn saved_and_opened_each(
    name: &str,
    stops: &[Position],
    each: f64,
) -> (TimegrapherApp, std::path::PathBuf) {
    saved_and_opened_after(name, stops, each, |_| {})
}

/// [`saved_and_opened_each`] with `before` done to the take heard before
/// it is saved, such as painting a stretch.
pub(super) fn saved_and_opened_after(
    name: &str,
    stops: &[Position],
    each: f64,
    before: impl FnOnce(&mut TimegrapherApp),
) -> (TimegrapherApp, std::path::PathBuf) {
    let (mut app, base) = listened_each(name, stops, each);
    before(&mut app);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let t = Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 300 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(again.bench.recording.live.is_some(), "{:?}", again.message);
    assert!(again.bench.test.guided.is_none(), "no test on the Bench");
    (again, base)
}

/// A take of the eight upright stops, saved and opened again (#1619):
/// the pane reads each stop from the take's saved marks, as the
/// Positions pane reads its six, so the table and core's fit come back.
fn a_saved_poise_take_opened_again_shows_its_stops_and_fit(app: &mut TimegrapherApp) {
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let readings = &t.upright.0;
    assert_eq!(readings.len(), 8, "{t:?}");
    // Each stop its own rate, whichever order they were read in, and the
    // table's rows round the dial.
    let mean = readings.iter().filter_map(|r| r.measurement.rate_s_per_day);
    let mean = mean.sum::<f64>() / 8.0;
    for r in readings {
        let deg = r.position.top_deg().expect("upright");
        let want = 30.0 * (deg - 180.0).to_radians().cos();
        let rate = r.measurement.rate_s_per_day.expect("a rate") - mean;
        assert!((rate - want).abs() < 1.0, "{:?}: {rate} {want}", r.position);
        assert!(r
            .measurement
            .amplitude_deg
            .is_some_and(|a| (a - 280.0).abs() < 2.0));
    }
    let table = guided::table(readings, guided::Kind::Poise);
    assert_eq!(table.order, guided::Kind::Poise.rows());
    // The synthetic take has no noise, so core states no ± and no
    // fastest hour; the wave it fits is the one put in.
    let fit = guided::poise_fit(readings).expect("fitted from eight");
    assert!((fit.wave.size.value - 30.0).abs() < 1.0, "{}", fit.text);
    assert!(
        (fit.wave.peak_deg.value - 180.0).abs() < 3.0,
        "{}",
        fit.text
    );
    // The six positions' own table is as it was: only its six.
    assert_eq!(t.rows.len(), 6);
    let drawn = draw(app, Pane::DynamicPoise);
    for label in ["Crown Down (9H)", "7:30 Up (7H30)", "10:30 Up (10H30)"] {
        assert!(drawn.contains(label), "{label}: {drawn}");
    }
    assert!(drawn.contains(&fit.short_text), "{drawn}");
    assert!(!drawn.contains(&poise_pending()), "{drawn}");
}

/// A reopened Dynamic Poise take's Copy copies the rows its table
/// shows: it is not greyed out as "Nothing measured yet", and the text
/// has the eight stops and the fit (#1657, from an external audit).
fn a_reopened_poise_takes_copy_copies_the_table_it_shows(app: &mut TimegrapherApp) {
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let fit = guided::poise_fit(&t.upright.0).expect("fitted from eight");
    let text = guided::kept_rows_text(&t.upright.0, guided::Kind::Poise, &app.guided_about(), '\t');
    for label in ["Crown Down (9H)", "7:30 Up (7H30)", "10:30 Up (10H30)"] {
        assert!(text.contains(label), "{label}: {text}");
    }
    assert!(text.contains(&fit.text), "{text}");
    let size = Vec2::new(1280.0, 820.0);
    let drawn = draw_at(app, Pane::DynamicPoise, size);
    let (_, copy) = drawn
        .iter()
        .find(|(t, _)| t == "Copy")
        .unwrap_or_else(|| panic!("Copy in {drawn:?}"));
    let copied = click(app, Pane::DynamicPoise, size, copy.center());
    assert_eq!(
        copied.as_deref(),
        Some(text.as_str()),
        "what the table shows"
    );
    let said = app.message.as_ref().map(|(m, _)| m.as_str());
    assert_eq!(said, Some("Copied the Dynamic Poise table"));
}

/// A saved take of only the four vertical positions, as a Positions Test
/// leaves them, opened again: the pane shows its four and says what the
/// fit lacks, not that it waits for a stop that won't come (Hugh on
/// #1622).
#[test]
fn a_saved_take_of_four_stops_says_it_needs_five() {
    let four = [
        Position::CrownDown,
        Position::CrownLeft,
        Position::CrownUp,
        Position::CrownRight,
    ];
    let (mut app, base) = saved_and_opened("four", &four);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    assert_eq!(t.upright.0.len(), 4, "{t:?}");
    let drawn = draw(&mut app, Pane::DynamicPoise);
    let lacks = timegrapher_core::poise::unfitted_text(4, true);
    assert_eq!(lacks, "Needs 5 upright positions to fit; this take has 4");
    assert!(drawn.contains(&lacks), "{drawn}");
    assert!(!drawn.contains(&poise_pending()), "{drawn}");
    assert!(drawn.contains("Crown Left (6H)"), "{drawn}");
    let _ = std::fs::remove_dir_all(&base);
}

/// The same four stops marked by hand while still listening: more may
/// come, so the pane waits for five (Trevor on #1622).
#[test]
fn a_take_still_listening_with_four_stops_waits_for_five() {
    let four = [
        Position::CrownDown,
        Position::CrownLeft,
        Position::CrownUp,
        Position::CrownRight,
    ];
    let (mut app, base) = listened("four-live", &four);
    // Sound still coming in.
    let tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.test.guided.is_none());
    let t = app.free_table(&egui::Context::default()).expect("a table");
    assert_eq!(t.upright.0.len(), 4, "{t:?}");
    let drawn = draw(&mut app, Pane::DynamicPoise);
    assert!(drawn.contains(&poise_pending()), "{drawn}");
    assert!(!drawn.contains("this take has"), "{drawn}");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The pane draws a test part way, before five stops are in: the table's
/// rows in the stand's order, core's words for the fit to come, and in
/// either view no wave yet. The Positions Test's pane keeps to its own.
#[test]
fn the_pane_says_the_fit_waits_for_five_stops_in_both_views() {
    let mut app = synthetic_varying(30.0, 0.0, |_| 0.0);
    app.bench.test.guided = Some(guided::Test::poise().timed(1.0, 5.0));
    for view in [PoiseView::Plot, PoiseView::Dial] {
        app.bench.panes_view.poise_views.0 =
            [view == PoiseView::Plot, view == PoiseView::Dial, false];
        let drawn = draw(&mut app, Pane::DynamicPoise);
        assert!(drawn.contains(&poise_pending()), "{view:?}: {drawn}");
        for label in ["Crown Down (9H)", "7:30 Up (7H30)", "10:30 Up (10H30)"] {
            assert!(drawn.contains(label), "{label}");
        }
        assert!(drawn.contains("Hour at the top") == (view == PoiseView::Plot));
        assert!(!drawn.contains("Fastest"), "no wave yet");
    }
    let positions = draw(&mut app, Pane::PositionsTest);
    assert!(!positions.contains("Crown Down (CD, 9H)"), "{positions}");
}

/// Before any test, the line over the picture is the next test's: 5 of
/// its 8 stops (Walter 212, Vernon 291 on #3148).
#[test]
fn before_a_test_the_pending_line_is_for_the_eight() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let drawn = draw(&mut app, Pane::DynamicPoise);
    assert!(
        drawn.contains("Fitted once 5 positions are measured"),
        "{drawn}"
    );
}

/// Info opens core's note on the band near 220°.
#[test]
fn info_shows_cores_note_on_the_band() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let note = timegrapher_core::poise::null_band_note();
    assert!(!draw(&mut app, Pane::DynamicPoise).contains(&note));
    app.bench.panes_view.poise_info = true;
    assert!(draw(&mut app, Pane::DynamicPoise).contains(&note));
}

/// Hugh's review of #1499 on a measured run: the plot's key and its
/// dotted Average, named as the table's Average row; the dial's ring named
/// too; and Info says 219.5° once, in the band's note.
fn the_picture_has_its_key_and_mean_and_info_says_each_fact_once(app: &mut TimegrapherApp) {
    let readings = app.poise_test().unwrap().readings.clone().unwrap();
    let (_, mean) = guided::poise_mean(&readings).unwrap();
    let row = guided::table(&readings, guided::Kind::Poise)
        .mean_rate
        .unwrap();
    assert!(mean.starts_with("Average ") && mean.contains(&format!("{:.1}", row.abs())));
    app.bench.panes_view.poise_views.0 = [true, false, false];
    let plot = draw(app, Pane::DynamicPoise);
    for word in ["Upright positions (8)", "Fitted wave", mean.as_str()] {
        assert!(plot.contains(word), "{word}: {plot}");
    }
    // The Mean's dotted line reaches the screen: short level dashes
    // across the plot, apart from the grid's full-width lines.
    let dashes = plot_dashes(app);
    assert!(dashes > 20, "{dashes} dashes");
    app.bench.panes_view.poise_views.0 = [false, true, false];
    let dial = draw(app, Pane::DynamicPoise);
    assert!(
        dial.contains(&mean) && dial.contains("Fastest 6H"),
        "{dial}"
    );
    app.bench.panes_view.poise_info = true;
    let info = draw(app, Pane::DynamicPoise);
    assert_eq!(info.matches("least at 219.5°").count(), 1, "{info}");
}

/// The heavy spot is a facts box's one row on the picture, in both views,
/// and nothing else of it is over the picture; its caveats and the
/// table's notes are in Info, once (Hugh on #1537). On the dial the box
/// sits above the hours' names.
fn the_heavy_spot_is_in_a_facts_box_and_the_notes_in_info(app: &mut TimegrapherApp) {
    let readings = app.poise_test().unwrap().readings.clone().unwrap();
    let fit = guided::poise_fit(&readings).expect("a fit");
    let (name, value) = fit.heavy_spot_row();
    let notes = guided::poise_table_notes(&readings);
    let caveat = fit.caveat_line();
    for view in [PoiseView::Plot, PoiseView::Dial] {
        app.bench.panes_view.poise_views.0 =
            [view == PoiseView::Plot, view == PoiseView::Dial, false];
        app.bench.panes_view.poise_info = false;
        let texts = draw_at(app, Pane::DynamicPoise, Vec2::new(1280.0, 820.0));
        let at = |want: &str| texts.iter().find(|(t, _)| t == want).map(|(_, r)| *r);
        let n = at(&name).unwrap_or_else(|| panic!("{view:?}: {texts:?}"));
        let v = at(&value).unwrap_or_else(|| panic!("{value} {view:?}: {texts:?}"));
        assert!(
            (n.center().y - v.center().y).abs() < 1.0,
            "one row: {n:?} {v:?}"
        );
        assert!(at(&fit.heavy_spot_line()).is_none(), "{view:?}");
        assert!(caveat.is_empty() || at(&caveat).is_none(), "{view:?}");
        for note in &notes {
            assert!(at(note).is_none(), "{note} out of Info");
        }
        if view == PoiseView::Dial {
            let hour = at(timegrapher_core::poise::hour_code(0.0)).expect("12H");
            assert!(v.bottom() < hour.top(), "{v:?} over {hour:?}");
        }
        app.bench.panes_view.poise_info = true;
        let info = draw(app, Pane::DynamicPoise);
        for note in &notes {
            assert_eq!(info.matches(note.as_str()).count(), 1, "{note}: {info}");
        }
    }
}

/// The plot's key and the heavy spot's facts box never cover each
/// other: where the plot is too narrow for both in its top, the key goes
/// in a row under it (Walter's walk and Hugh on #1964: they clashed from
/// about 1100 down to 950 px with five or more uprights read).
#[test]
fn the_key_never_covers_the_heavy_spot() {
    let order = guided::Kind::Poise.order();
    let (mut app, base) = saved_and_opened("key5", &order[..5]);
    let app = &mut app;
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let readings = &t.upright.0;
    assert_eq!(readings.len(), 5, "{t:?}");
    let fit = guided::poise_fit(readings).expect("fitted from five");
    let (name, value) = fit.heavy_spot_row();
    let key = [
        timegrapher_core::poise_picture::points_key(5),
        timegrapher_core::poise_picture::WAVE_KEY.to_string(),
    ];
    app.bench.panes_view.poise_info = false;
    for views in [[true, true, false], [true, false, false]] {
        app.bench.panes_view.poise_views.0 = views;
        for w in [1600.0, 1400.0, 1100.0, 1050.0, 1000.0, 950.0] {
            let texts = draw_at(app, Pane::DynamicPoise, Vec2::new(w, 820.0));
            let at = |want: &str| texts.iter().find(|(t, _)| t == want).map(|(_, r)| *r);
            let plate = [&name, &value].map(|t| at(t).unwrap_or_else(|| panic!("{t} at {w}")));
            for k in &key {
                // Its dot or line too, left of its words.
                let r = at(k).unwrap_or_else(|| panic!("{k} at {w}"));
                let r = r.with_min_x(r.left() - 20.0);
                for p in plate {
                    assert!(!r.intersects(p), "{k} {r:?} over {p:?} at {w} {views:?}");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(base);
}

/// The dial has the watch case behind it (#1762, Peter's version A, from
/// core's `poise_case`): its bezel just outside the outer ring, the whole
/// case inside the pane, lugs and crown included, and the 3H name past
/// the crown; in both themes, and in a short wide pane as in a tall one.
fn the_dial_has_its_watch_case_behind_it(app: &mut TimegrapherApp) {
    use timegrapher_core::poise_case;
    app.bench.panes_view.poise_views.0 = [false, true, false];
    for (dark, size) in [
        (true, Vec2::new(1280.0, 820.0)),
        (false, Vec2::new(1280.0, 820.0)),
        (true, Vec2::new(1000.0, 520.0)),
        // Short and wide: the lugs, not the crown, set the dial's size.
        (true, Vec2::new(2400.0, 760.0)),
    ] {
        let ctx = themed();
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        // The measured test rests turned to its last stop (#1993): its
        // case is checked with 12H at the top, as the menu turns it.
        app.dial_at_twelve(&ctx);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let mut out = None;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::DynamicPoise);
                    app.poise_pane(ui);
                });
            }));
        }
        let out = out.unwrap();
        let palette = timegrapher_core::palette::palette(dark);
        let colour = |c: timegrapher_core::palette::Rgb| egui::Color32::from_rgb(c.r, c.g, c.b);
        let (_, line) = palette.case_over(palette.window);
        let line = colour(line);
        let card = colour(palette.window);
        assert_eq!(card, ctx.style().visuals.panel_fill, "the dial's back");
        // The bezel: a circle filled with the window, the colour behind
        // the dial, outlined in the case's line (Hugh on #1772).
        let bezel = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Circle(b) if b.fill == card && b.stroke.color == line => Some(*b),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{dark} {size:?}: no bezel"));
        let ring = f64::from(bezel.radius) / poise_case::RING_TO_BEZEL;
        // Every outline of the case whole inside the dial's room.
        case_uncut(&out, line, screen, (dark, size));
        let face = colour(palette.case_over(palette.window).0);
        faces_convex(&out, face);
        // Each lug filled right up to its straight inner edge, as egui
        // paints it (Peter, via Hugh on #1772).
        lugs_filled(&ctx, &out, face, (bezel.center, ring), (dark, size));
        // The 3H name past the crown's end.
        let three = timegrapher_core::poise::hour_code(90.0);
        let name = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == three => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{dark} {size:?}: no {three}"));
        let crown_end = bezel.center.x + poise_case::reach(ring) as f32;
        assert!(name.left() > crown_end, "{name:?} {crown_end}");
        // The fastest hour's note clear of that hour's name (Hugh on
        // #1772).
        let texts: Vec<(String, egui::Rect)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
        let note = texts
            .iter()
            .find(|t| t.0.starts_with("Fastest "))
            .unwrap_or_else(|| panic!("{dark} {size:?}: no note"));
        let hour = note.0.trim_start_matches("Fastest ");
        let named = texts.iter().find(|t| t.0 == hour).expect("its hour");
        assert!(!note.1.intersects(named.1), "{note:?} {named:?}");
        if let Ok(d) = std::env::var("SHOT_DIR") {
            let back = ctx.style().visuals.window_fill;
            let svg = crate::export::svg(&out.shapes, screen, back);
            let theme = if dark { "dark" } else { "light" };
            let name = format!("{d}/dial-case-{theme}-{}.svg", size.x);
            std::fs::write(name, svg).unwrap();
        }
    }
}

/// Every piece of the case's face, drawn in `face`, convex, as egui fills
/// only convex shapes (Max on #1772): the lugs filled from core's convex
/// pieces, not whole.
fn faces_convex(out: &egui::FullOutput, face: egui::Color32) {
    let faces: Vec<&Vec<egui::Pos2>> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Path(p) if p.closed && p.fill == face => Some(&p.points),
            _ => None,
        })
        .collect();
    assert!(!faces.is_empty(), "no face");
    for f in faces {
        let n = f.len();
        let turns: Vec<f32> = (0..n)
            .map(|i| {
                let (a, b, c) = (f[i], f[(i + 1) % n], f[(i + 2) % n]);
                (b - a).x * (c - b).y - (b - a).y * (c - b).x
            })
            .filter(|t| t.abs() > 1e-3)
            .collect();
        let convex = turns.iter().all(|t| *t > 0.0) || turns.iter().all(|t| *t < 0.0);
        assert!(convex, "a concave fill: {f:?}");
    }
}

/// The inside of each of the four lugs filled with the case's `face` as
/// egui paints it, right up to the lug's straight inner edge and no
/// further (Peter saw the 1H30 and 7H30 lugs' edges missing; Hugh on
/// #1772): past the bezel, points 2 px inside each inner edge under a
/// triangle of the face in egui's own tessellation of the frame, and
/// points 2 px outside it under none. No face reaches off the case
/// either. The dial is centred at
/// `centre`, its outer ring `ring`.
fn lugs_filled(
    ctx: &egui::Context,
    out: &egui::FullOutput,
    face: egui::Color32,
    (centre, ring): (egui::Pos2, f64),
    (dark, size): (bool, egui::Vec2),
) {
    let case = timegrapher_core::poise_case::case(ring);
    let shapes: Vec<Vec<egui::Pos2>> = case
        .shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|p| centre + egui::vec2(p[0] as f32, p[1] as f32))
                .collect()
        })
        .collect();
    // Within `px` of the case: inside a shape or that near its edge.
    let near_case = |q: egui::Pos2, px: f32| {
        shapes.iter().any(|s| {
            let n = s.len();
            let mut on = false;
            for i in 0..n {
                let (a, b) = (s[i], s[(i + 1) % n]);
                if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y)
                {
                    on = !on;
                }
                let t = ((q - a).dot(b - a) / (b - a).length_sq().max(1e-6)).clamp(0.0, 1.0);
                if (a + t * (b - a)).distance(q) <= px {
                    return true;
                }
            }
            on
        })
    };
    let mut tris: Vec<[egui::Pos2; 3]> = Vec::new();
    for p in ctx.tessellate(out.shapes.clone(), 1.0) {
        let egui::epaint::Primitive::Mesh(m) = &p.primitive else {
            continue;
        };
        for t in m.indices.chunks(3) {
            let v = [0, 1, 2].map(|i| &m.vertices[t[i] as usize]);
            if v.iter().all(|v| v.color == face) {
                tris.push(v.map(|v| v.pos));
            }
            // The face's feathered edge stays at the case's edge: a
            // sliver's needle tip feathered out past it as a hairline
            // (#1780).
            if v.iter().any(|v| v.color == face) {
                for q in v.map(|v| v.pos) {
                    assert!(
                        near_case(q, 2.0),
                        "{dark} {size:?}: the face reaches {q:?}, off the case"
                    );
                }
            }
        }
    }
    let inside = |t: &[egui::Pos2; 3], q: egui::Pos2| {
        let side = |a: egui::Pos2, b: egui::Pos2| (b - a).x * (q - a).y - (b - a).y * (q - a).x;
        let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
        s.iter().all(|x| *x >= 0.0) || s.iter().all(|x| *x <= 0.0)
    };
    // The body first, then the four lugs; each lug's inner edge runs from
    // its second point to its third.
    let mut checked = 0;
    for lug in &case.shapes[1..5] {
        let (a, b) = (lug[1], lug[2]);
        for i in 0..=20 {
            let t = f64::from(i) / 20.0;
            // 2 px either side of the edge: the lug's side filled, the
            // other bare, so the edge's line shows (the old fill spilled
            // the face over it, from the dial's centre).
            let at = |off: f64| {
                let p = [
                    a[0] + t * (b[0] - a[0]) + a[0].signum() * off,
                    a[1] + t * (b[1] - a[1]),
                ];
                (
                    p[0].hypot(p[1]),
                    centre + egui::vec2(p[0] as f32, p[1] as f32),
                )
            };
            let ((r, q), (_, beyond)) = (at(2.0), at(-2.0));
            if r < case.bezel_r + 3.0 {
                continue;
            }
            assert!(
                tris.iter().any(|t| inside(t, q)),
                "{dark} {size:?}: the lug at {q:?} isn't filled to its inner edge"
            );
            assert!(
                !tris.iter().any(|t| inside(t, beyond)),
                "{dark} {size:?}: the face spills past the lug's inner edge to {beyond:?}"
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 20,
        "{dark} {size:?}: only {checked} points past the bezel"
    );
}

/// Every outline of the dial's case, drawn in `line`, whole inside the
/// dial's room, none of it cut off at the room's edge: lugs, guards and
/// crown (Trevor on #1772).
fn case_uncut(
    out: &egui::FullOutput,
    line: egui::Color32,
    screen: egui::Rect,
    (dark, size): (bool, Vec2),
) {
    let outlines: Vec<(egui::Rect, egui::Pos2)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Path(p)
                if p.closed && p.stroke.color == egui::epaint::ColorMode::Solid(line) =>
            {
                Some(
                    p.points
                        .iter()
                        .map(|q| (c.clip_rect, *q))
                        .collect::<Vec<_>>(),
                )
            }
            _ => None,
        })
        .flatten()
        .collect();
    assert!(!outlines.is_empty(), "{dark} {size:?}: no case");
    let cut: Vec<_> = outlines
        .iter()
        .filter(|(clip, q)| !clip.intersect(screen).contains(*q))
        .collect();
    assert!(cut.is_empty(), "{dark} {size:?}: the case cut: {cut:?}");
}

/// The table stays beside the picture, tight, while the picture keeps its
/// least width, and the tight table fits the room it is given; narrower
/// still the picture, the result, goes over the table (Hugh, #1499).
fn the_table_tightens_beside_the_picture_then_goes_under_it(app: &mut TimegrapherApp) {
    let at = |app: &mut TimegrapherApp, w: f32| {
        let texts = draw_at(app, Pane::DynamicPoise, Vec2::new(w, 820.0));
        let find = |want: &str| {
            texts
                .iter()
                .find(|(t, _)| t.starts_with(want))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{want} at {w}"))
        };
        (
            find("Crown Down (9H)"),
            find("Once-round wave"),
            find("Beat Error"),
        )
    };
    // Wide: the full table, beside.
    let (row, title, _) = at(app, 1280.0);
    assert!(
        title.left() > row.left() + guided::POISE_TABLE_W,
        "{row:?} {title:?}"
    );
    // Narrower: tight, still beside, and the picture clear of the table's
    // last column, which is as wide as its cells (Hugh 119 on #2085): with
    // its ± each figure needs more than the old fixed tight column, so the
    // tight table is wider and needs a wider pane to sit beside.
    let (row, title, last) = at(app, 940.0);
    assert!(
        title.left() > row.left() + guided::TIGHT_TABLE_W,
        "{row:?} {title:?}"
    );
    assert!(
        title.left() < row.left() + guided::POISE_TABLE_W,
        "tight: {title:?}"
    );
    assert!(title.left() > last.right(), "{last:?} {title:?}");
    // Narrow: the picture over the table.
    let (row, title, _) = at(app, 780.0);
    assert!(title.bottom() < row.top(), "{row:?} {title:?}");
}

/// The level dashes drawn in the pane at 1280 by 820: the Plot's dotted
/// lines, which only the Mean's is.
fn plot_dashes(app: &mut TimegrapherApp) -> usize {
    let ctx = themed();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1280.0, 820.0),
        )),
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.poise_pane(ui));
    });
    out.shapes
        .iter()
        .filter(|c| match &c.shape {
            egui::Shape::LineSegment { points: [a, b], .. } => {
                a.y == b.y && (b.x - a.x).abs() > 1.5 && (b.x - a.x).abs() < 4.0
            }
            _ => false,
        })
        .count()
}

fn poise_pending() -> String {
    timegrapher_core::poise::pending_text()
}

/// The pane's toolbar and body drawn twice at 1280 by 820, its text.
pub(super) fn draw(app: &mut TimegrapherApp, pane: Pane) -> String {
    draw_at(app, pane, Vec2::new(1280.0, 820.0))
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The pane drawn twice at `size`: each text and where it is.
fn draw_at(app: &mut TimegrapherApp, pane: Pane, size: Vec2) -> Vec<(String, egui::Rect)> {
    let ctx = themed();
    let mut drawn = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, pane);
                match pane {
                    Pane::DynamicPoise => app.poise_pane(ui),
                    _ => app.positions_pane(ui),
                }
            });
        });
        drawn = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
        // A picture of both views for review (#1729).
        if let (Ok(d), [true, true, _]) = (
            std::env::var("SHOT_DIR"),
            app.bench.panes_view.poise_views.0,
        ) {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let back = ctx.style().visuals.window_fill;
            let svg = crate::export::svg(&out.shapes, screen, back);
            std::fs::write(format!("{d}/poise-both-{}.svg", size.x), svg).unwrap();
        }
    }
    drawn
}

/// The pane's Start button goes through the guided tests' one handler
/// (#1563): pressed after the first stop, it turns the card to the second,
/// the strip's measured and not-used stretches follow the test, and the
/// engine is given the new masks.
#[test]
fn the_panes_start_button_turns_to_the_next_stop() {
    let base = std::env::temp_dir().join(format!("tg-app-poise-next-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let (t0, each) = (5.0, 20.0);
    let order = guided::Kind::Poise.order();
    let mut app = synthetic_varying(t0 + 2.0 * each, 4.0, |_| 0.0);
    app.bench.session.listen();
    let _tx = queued_capture(&mut app, &base);
    let mut test = guided::Test::poise().timed(2.0, each - 2.0);
    test.tick(t0);
    assert_eq!(test.tick(t0 + each), guided::Phase::Turn);
    app.bench.test.guided = Some(test);
    app.set_position(order[0]);
    app.bench.test.guided_measured.clear();
    app.bench.test.guided_unused.clear();
    app.bench.recording.live.as_mut().unwrap().set_masked(&[]);
    let size = Vec2::new(1280.0, 900.0);
    let drawn = draw_at(&mut app, Pane::DynamicPoise, size);
    let start = format!("Start {} Measurement", order[1].witschi());
    let (_, button) = drawn
        .iter()
        .find(|(t, _)| t.contains(&start))
        .unwrap_or_else(|| panic!("{start} in {drawn:?}"));
    click(&mut app, Pane::DynamicPoise, size, button.center());
    assert_eq!(app.bench.take.position, order[1]);
    assert_eq!(app.poise_test().map(|t| t.step), Some(1));
    assert!(
        !app.bench.test.guided_measured.is_empty(),
        "the strip follows the test"
    );
    assert!(
        app.bench
            .test
            .guided_unused
            .iter()
            .any(|&(a, b, _)| a == 0.0 && b == t0),
        "the time before the test reads as not used: {:?}",
        app.bench.test.guided_unused
    );
    let engine = app.bench.recording.live.as_ref().unwrap().masked().to_vec();
    assert!(!engine.is_empty(), "the engine leaves the unused time out");
    assert_eq!(engine, app.engine_masked());
    let _ = std::fs::remove_dir_all(&base);
}

/// The pane drawn with a press and release at `at`; the text it put on
/// the clipboard, if any.
fn click(app: &mut TimegrapherApp, pane: Pane, size: Vec2, at: egui::Pos2) -> Option<String> {
    let ctx = themed();
    let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let frames = [
        vec![egui::Event::PointerMoved(at)],
        vec![press(true)],
        vec![press(false)],
        vec![],
    ];
    let mut copied = None;
    for events in frames {
        let input = egui::RawInput {
            screen_rect: screen,
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, pane);
                app.poise_pane(ui);
            });
        });
        for c in out.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                copied = Some(t);
            }
        }
    }
    copied
}

/// A saved Dynamic Poise take whose stops start between the 2 s windows
/// of its whole sound (61 s each), so the window over each stop's start
/// holds the end of the stop before. The app, reading the take's stops,
/// and `timegrapher session`, reading its whole sound, give each stop
/// the same figures and ±s: a stop takes only the windows wholly inside
/// it (Norm on #1624).
#[test]
fn a_saved_poise_take_reads_the_same_in_the_app_and_the_cli() {
    let (app, base) = saved_and_opened_each("edge", guided::Kind::Poise.order(), 61.0);
    assert_eq!(reads_as_the_cli(&app).len(), 8);
    let _ = std::fs::remove_dir_all(base);
}

/// A take of one stop is a plain take, not a test: its edge falls inside
/// a window, and the app keeps that window by the midpoint rule and
/// borrows from the take around it, as the CLI does (Norm and Trevor on
/// #1700).
#[test]
fn a_saved_one_stop_take_reads_the_same_in_the_app_and_the_cli() {
    let one = &guided::Kind::Poise.order()[..1];
    let (app, base) = saved_and_opened_each("one", one, 61.0);
    let read = reads_as_the_cli(&app);
    assert_eq!(read.len(), 1);
    let c = read[0].confidence.as_ref().expect("a watch heard");
    assert!(c.amplitude.se.is_some(), "amplitude ± kept");
    let _ = std::fs::remove_dir_all(base);
}

/// Each stop of the opened take `app` read by the app and by
/// `take::measure_entry` gives the same figures and ±s; the stops
/// compared, as the app read them.
fn reads_as_the_cli(app: &TimegrapherApp) -> Vec<timegrapher_core::session::Measurement> {
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let dir = app.bench.session.saved_to().map(Path::to_path_buf);
    let dir = dir.unwrap_or_else(|| PathBuf::from(&app.bench.keeping.opened_path));
    let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let m: timegrapher_core::session::Manifest = toml::from_str(&text).unwrap();
    let settings = timegrapher_core::take::EntrySettings {
        stream: timegrapher_core::stream::StreamConfig::default(),
        card_clock: false,
        settle_s: None,
    };
    let mut compared = Vec::new();
    for e in &m.recordings {
        let cli = timegrapher_core::take::measure_entry(
            &dir,
            &m,
            e,
            &settings,
            |_| Ok(None),
            |_| Ok(None),
        )
        .expect("read")
        .measurement;
        let label = e.position.as_deref().unwrap();
        let Some(r) = t.upright.0.iter().find(|r| r.position.common() == label) else {
            continue;
        };
        let (a, b) = (&r.measurement, &cli);
        let near = |x: Option<f64>, y: Option<f64>, tol: f64| match (x, y) {
            (Some(x), Some(y)) => (x - y).abs() <= tol,
            (x, y) => x.is_none() && y.is_none(),
        };
        assert!(
            near(a.amplitude_deg, b.amplitude_deg, 1e-6),
            "{label} amplitude"
        );
        assert!(
            near(a.beat_error_unlock_ms, b.beat_error_unlock_ms, 1e-6),
            "{label} beat error"
        );
        let (ca, cb) = (a.confidence.unwrap(), b.confidence.unwrap());
        assert!(
            near(ca.amplitude.se, cb.amplitude.se, 1e-6),
            "{label} amplitude ±"
        );
        assert!(
            near(ca.beat_error.se, cb.beat_error.se, 1e-6),
            "{label} beat error ±"
        );
        assert!(near(ca.rate.se, cb.rate.se, 1e-3), "{label} rate ±");
        compared.push(a.clone());
    }
    compared
}

/// Press the Dynamic Poise pane's Save as Text…, found where the
/// toolbar drew it, then pick `path` as the dialog would: what it wrote.
fn press_save_as_text(mut app: TimegrapherApp, path: &std::path::Path) -> String {
    let ctx = themed();
    let size = Vec2::new(1280.0, 820.0);
    let run = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::DynamicPoise);
                app.poise_pane(ui);
            });
        });
    };
    run(&mut app, vec![]);
    run(&mut app, vec![]);
    let tools = theme::tools_drawn_at(&ctx);
    let at = tools
        .iter()
        .find(|(k, _)| k.ends_with("/Save as Text…"))
        .unwrap_or_else(|| panic!("Save as Text… in {tools:?}"))
        .1
        .center();
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    run(&mut app, vec![egui::Event::PointerMoved(at)]);
    run(&mut app, vec![press(true)]);
    run(&mut app, vec![press(false)]);
    assert!(app.picking(), "Save as Text… asks where");
    saved_text(app, path).1
}

/// What Save as Text… writes, picked to `path` as the dialog would.
fn saved_text(app: TimegrapherApp, path: &std::path::Path) -> (TimegrapherApp, String) {
    let app = std::sync::Mutex::new(app);
    assert!(crate::pick::answer(&app, |_, pick| {
        assert_eq!(pick, crate::pick::Pick::Save);
        vec![path.to_path_buf()]
    }));
    let text = std::fs::read_to_string(path).expect("the report written");
    (app.into_inner().unwrap(), text)
}

/// Save as Text… on the Dynamic Poise pane, pressed with its test on the
/// Bench, writes core's poise report of the test (#1509): the watch, how
/// it was read with Settle and Each Position, the table and the fit. The
/// Positions Test's Save as Text… asks nothing for it.
fn save_as_text_writes_the_poise_tests_report(mut app: TimegrapherApp, base: &std::path::Path) {
    let about = app.guided_about();
    app.save_test_text(&about, guided::Kind::Positions, None, None);
    assert!(!app.picking(), "no Positions Test on the Bench");
    let t = app.poise_test().expect("the test");
    let take = guided::began_name(t);
    let readings = t.readings_so_far().to_vec();
    let header = timegrapher_core::text_report::Header {
        watch: Some(about.watch.clone()),
        date: timegrapher_core::text_report::take_date(&take),
        calibre: Some(about.calibre.clone()),
        bph: about.bph,
        // No calibre gives it, so the lift is in the heading.
        lift_angle_deg: Some(about.lift_angle_deg),
        settle_s: Some(t.settle_s),
        measure_s: Some(t.measure_s),
        names: Default::default(),
        unread: Vec::new(),
    };
    assert!(!about.calibre.contains('°'), "{}", about.calibre);
    let text = press_save_as_text(app, &base.join("poise.txt"));
    assert_eq!(readings.len(), 8);
    assert_eq!(
        text,
        timegrapher_core::text_report::poise(&header, &readings)
    );
}

/// Save as Text… on the Dynamic Poise pane, pressed for a take opened
/// again with no test on the Bench, writes core's poise report of the upright stops
/// the pane shows, with no Settle or Each Position (#1509).
fn save_as_text_writes_an_opened_poise_takes_report(app: TimegrapherApp, base: &std::path::Path) {
    // The pane's table is read off the window's thread: wait for it.
    let ctx = egui::Context::default();
    let start = Instant::now();
    let kept = loop {
        if let Some(k) = app.poise_kept(&ctx) {
            break k;
        }
        assert!(start.elapsed().as_secs() < 300, "never read");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(kept.len(), 8);
    let about = app.guided_about();
    let take = app
        .take_on_show()
        .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    let header = timegrapher_core::text_report::Header {
        watch: Some(about.watch.clone()),
        date: take
            .as_deref()
            .and_then(timegrapher_core::text_report::take_date),
        calibre: Some(about.calibre.clone()),
        bph: about.bph,
        lift_angle_deg: Some(about.lift_angle_deg),
        settle_s: None,
        measure_s: None,
        names: Default::default(),
        unread: Vec::new(),
    };
    let text = press_save_as_text(app, &base.join("kept.txt"));
    assert_eq!(text, timegrapher_core::text_report::poise(&header, &kept));
}

/// With no stops at all, as on a fresh Quick Listen, the pane says how a
/// test fits, not that the take lacks positions (Hugh on #1622).
#[test]
fn a_take_with_no_stops_says_how_the_test_fits() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let drawn = draw(&mut app, Pane::DynamicPoise);
    assert!(
        drawn.contains(&timegrapher_core::poise::pending_text()),
        "{drawn}"
    );
    assert!(!drawn.contains("Needs 5"), "{drawn}");
}

/// A Dynamic Poise test run live with the pane's Next on one continuous
/// sound (no handling between stops), settling 5 s and measuring 30 s at
/// each, saved and opened again: every stop reads the same live as
/// reopened (#1720, Norm: the reopened table is right).
/// Main only (Vernon 327 on #3215).
#[test]
fn a_poise_test_reads_the_same_live_as_reopened_on_main() {
    let base = std::env::temp_dir().join(format!("tg-app-poise-live1720-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let (settle, measure) = (5.0, 30.0);
    let mut app = synthetic_varying(0.0, 0.0, |_| 0.0);
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let cfg = SynthConfig {
        // A second more for each stop: one is read on the pass after its
        // end, once its beats are final (#2510).
        duration_s: 8.0 * (settle + measure + 1.0) + 1.0,
        snr_db: 30.0,
        rate_s_per_day: 9.0,
        seed: 1720,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 310.0, |_| 0.0);
    let tx = queued_capture(&mut app, &base);
    app.bench.test.guided = Some(guided::Test::poise().timed(settle, measure));
    // The pane's Settle, kept by the session, and Each Position.
    app.bench.test.guided_measure_s = measure;
    app.bench.session.set_settle_s(settle);
    app.bench.session.set_state(session::State::Listening);
    let ctx = egui::Context::default();
    // Stamped as it comes, as a microphone's: with old times, a frame that ran
    // out of its time counted the sound as years late, and Next waited for it.
    let (t0, mut k) = (std::time::SystemTime::now(), 0u64);
    for s in audio.samples.chunks(48_000) {
        // The 20 ms blocks a microphone sends, taken as listening takes
        // them (saved, read, settling and stretches as the app goes).
        for b in s.chunks(960) {
            tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples: b.to_vec(),
                at: t0 + std::time::Duration::from_millis(20 * k),
            }))
            .unwrap();
            k += 1;
        }
        let want = k as f64 * 0.02;
        let t = Instant::now();
        while app.bench.recording.live.as_ref().unwrap().duration_s() < want - 1e-6
            && t.elapsed().as_secs() < 30
        {
            app.poll();
        }
        let now = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.guided_tick(&ctx);
        // Next, as the pane's button gives it, once the stop is read.
        let next = app.bench.test.guided.as_mut().is_some_and(|t| {
            t.tick(now) == guided::Phase::Turn && !t.needs_reading() && t.next_position().is_some()
        });
        if next {
            app.apply_guided_action(guided::Action::Next, now);
        }
    }
    let live = app
        .poise_test()
        .and_then(|t| t.readings.clone())
        .expect("finished live");
    assert_eq!(live.len(), 8);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let t = Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 300 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let table = again.free_table(&ctx).expect("a table");
    let reopened = &table.upright.0;
    assert_eq!(reopened.len(), 8);
    for l in &live {
        // Live in the order run, reopened round the dial (#4359).
        let r = reopened.iter().find(|r| r.position == l.position);
        let r = r.unwrap_or_else(|| panic!("{} reopened", l.label));
        let (a, b) = (&l.measurement, &r.measurement);
        // Read whole both ways: no settling or turn culls part of a stop.
        assert!(
            a.beats.abs_diff(b.beats) <= 8,
            "{} beats {} live, {} reopened",
            l.label,
            a.beats,
            b.beats
        );
        let (ra, rb) = (a.rate_s_per_day.unwrap(), b.rate_s_per_day.unwrap());
        let (aa, ab) = (a.amplitude_deg.unwrap(), b.amplitude_deg.unwrap());
        assert!(
            (ra - rb).abs() < 0.01,
            "{} rate {ra} live, {rb} reopened",
            l.label
        );
        assert!(
            (aa - ab).abs() < 1.0,
            "{} amplitude {aa} live, {ab} reopened",
            l.label
        );
    }
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Dynamic Poise Test of 8 stops of `measure` s after `settle` s, each
/// turn taking `turn` s, the microphone sending blocks of `block` frames,
/// run to its end and saved into `base`: the app once its read of the
/// saved take is in.
fn poise_test_saved(
    base: &Path,
    block: usize,
    timing: (f64, f64, f64),
    again: bool,
) -> TimegrapherApp {
    guided_test_saved(base, block, timing, again, guided::Test::poise())
}

/// The guided test `guided_test` run as [`poise_test_saved`] runs a Dynamic
/// Poise Test, to its end, saved, and read again from its saved take.
fn guided_test_saved(
    base: &Path,
    block: usize,
    (settle, measure, turn): (f64, f64, f64),
    again: bool,
    guided_test: guided::Test,
) -> TimegrapherApp {
    guided_test_on_a_card(
        synthetic_varying(0.0, 0.0, |_| 0.0),
        base,
        block,
        (settle, measure, turn),
        again,
        guided_test,
        0.0,
    )
}

/// [`guided_test_saved`] in `app`, on a sound card `slow_ppm` slow of true
/// time.
fn guided_test_on_a_card(
    mut app: TimegrapherApp,
    base: &Path,
    block: usize,
    (settle, measure, turn): (f64, f64, f64),
    again: bool,
    guided_test: guided::Test,
    slow_ppm: f64,
) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let cfg = SynthConfig {
        // A second more for each stop: one is read on the pass after its
        // end, once its beats are final (#2510).
        duration_s: 8.0 * (settle + measure + turn + 1.0) + 1.0,
        snr_db: 30.0,
        rate_s_per_day: 9.0,
        seed: 1958,
        ..Default::default()
    };
    let audio = generate(&cfg, |t| 300.0 - 0.1 * t, |_| 0.4);
    let tx = queued_capture(&mut app, base);
    app.bench.test.guided = Some(guided_test.timed(settle, measure));
    app.bench.test.guided_measure_s = measure;
    app.bench.session.set_settle_s(settle);
    app.bench.session.set_state(session::State::Listening);
    let ctx = egui::Context::default();
    // An hour on, so however slow the machine no sound is late (#3710).
    let start = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    let mut frames = 0u64;
    let mut turning: Option<f64> = None;
    for s in audio.samples.chunks(48_000) {
        for b in s.chunks(block) {
            // Each block stamped as it arrives, at its last frame, on
            // true time.
            frames += b.len() as u64;
            let at =
                std::time::Duration::from_nanos(frames * 62_500 / 3).mul_f64(1.0 + slow_ppm * 1e-6);
            tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples: b.to_vec(),
                at: start + at,
            }))
            .unwrap_or_else(|_| {
                panic!(
                    "listening stopped at {:?}: {:?} {:?}",
                    app.bench.recording.live.as_ref().map(|l| l.duration_s()),
                    app.message,
                    app.bench
                        .test
                        .guided
                        .as_ref()
                        .map(|t| (t.step, t.readings.is_some()))
                )
            });
        }
        let want = frames as f64 / 48_000.0;
        let t = Instant::now();
        while app.bench.recording.live.as_ref().unwrap().duration_s() < want - 1e-6
            && t.elapsed().as_secs() < 30
        {
            app.poll();
        }
        let now = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.guided_tick(&ctx);
        // Once the test has ended, listening has stopped: no more sound.
        if app
            .bench
            .test
            .guided
            .as_ref()
            .is_some_and(|t| t.readings.is_some())
        {
            break;
        }
        let ready = app.bench.test.guided.as_mut().is_some_and(|t| {
            t.tick(now) == guided::Phase::Turn && !t.needs_reading() && t.next_position().is_some()
        });
        // Next once the turn has taken its time.
        let began = *turning.get_or_insert(now);
        if ready && now - began >= turn {
            app.apply_guided_action(guided::Action::Next, now);
        }
        if !ready {
            turning = None;
        }
    }
    drop(tx);
    assert!(app
        .bench
        .test
        .guided
        .as_ref()
        .and_then(|t| t.readings.as_ref())
        .is_some());
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    // The window draws again unprompted while it is read, so the reading
    // lands with no input (Walter 16 on #2067).
    assert!(app.bench.results.bg.test_read.is_some());
    assert!(app.repaint_every().is_some());
    // Saved again while it is read: it reads what that save wrote.
    if again {
        app.save_again();
        app.wait_for_save();
    }
    let t = Instant::now();
    while app.bench.results.bg.test_read.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app
}

/// A guided test's figures, once it ends and its take is saved, are the
/// figures `timegrapher session` gives that take, to the last bit: every
/// rate, amplitude and beat error, each ±, and every caveat (Norm's (a)
/// on #1958). Whatever size of block the microphone sends, odd or even,
/// the take saved is the same and reads the same (Norm's (b)).
#[test]
fn a_finished_test_reads_as_session_reads_its_saved_take() {
    let base = std::env::temp_dir().join(format!("tg-app-poise-1958-{}", std::process::id()));
    // Each block size is a test of its own, run and saved in its own
    // folder; the two run side by side and come back in this order.
    let kept = timegrapher_core::cores::on_every_core(&[480, 4093], |&block| {
        let again = block == 4093;
        let app = poise_test_saved(
            &base.join(block.to_string()),
            block,
            (5.0, 30.0, 0.0),
            again,
        );
        let t = app.poise_test().expect("the test");
        assert_eq!(t.saved_read, guided::SavedRead::Read, "block {block}");
        // A full save is read again: never the note of a take kept
        // without its sound (#2070), nor any other.
        assert_eq!(t.saved_read_note(), None);
        assert_eq!(app.repaint_every(), None, "nothing left to draw for");
        assert!(!t.listened());
        let readings = t.readings.clone().expect("finished");
        assert_eq!(readings.len(), 8);
        let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
        let (m, _) = read_manifest(&dir).unwrap().unwrap();
        let settings = app.entry_settings(&m);
        assert_eq!(m.recordings.len(), 8);
        // Each stop is read on its own; they run side by side and come
        // back in this order.
        let sessions = timegrapher_core::cores::on_every_core(&m.recordings, |e| {
            timegrapher_core::take::measure_entry(
                &dir,
                &m,
                e,
                &settings,
                timegrapher_core::take::usb,
                |first| timegrapher_core::take::correction_for(&m, first, None, None),
            )
            .expect("read")
        });
        for (r, session) in readings.iter().zip(sessions) {
            assert_eq!(
                serde_json::to_value(&r.measurement).unwrap(),
                serde_json::to_value(&session.measurement).unwrap(),
                "{} at block {block}",
                r.label
            );
            assert_eq!(r.duration_s, session.stop_s - session.start_s);
        }
        // On the sound card's own clock, so only the sound and the
        // session file count.
        let card = timegrapher_core::take::EntrySettings {
            card_clock: true,
            ..settings
        };
        let on_card: Vec<_> = timegrapher_core::take_context::measure_entries(
            &dir,
            &m,
            &card,
            timegrapher_core::take::usb,
            |_| Ok(None),
            |_, _| {},
        )
        .into_iter()
        .map(|r| serde_json::to_value(r.expect("read").measurement).unwrap())
        .collect();
        let sound = std::fs::read(dir.join("audio-001.flac")).unwrap();
        let file = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        (sound, file, on_card)
    });
    // The block size reaches only the clock log, whose stamps are taken
    // as each block comes: the sound and session file saved are the same
    // to the byte, and read from them the figures are the same to the bit.
    let (a, b) = (&kept[0], &kept[1]);
    assert!(a.0 == b.0, "the sound saved");
    assert_eq!(a.1, b.1, "the session file");
    assert_eq!(a.2, b.2, "480 and 4093 frame blocks on the card's clock");
    // Each read on its own clock log, which the blocks reach, is #2042's.
    let _ = std::fs::remove_dir_all(&base);
}

/// A test on a card its clock log measures 75 ppm slow, 6.5 s/d, more than
/// any difference between positions: running, its table is on the card's
/// clock, as the big Rate is; finished and read again from its saved take,
/// it gives the figures `timegrapher session` gives, on the log's clock, to
/// the bit: a Positions Test, and a Dynamic Poise Test on a second station
/// (Norm 263's ruling on #3480).
#[test]
fn a_finished_test_on_a_card_far_off_reads_as_session() {
    let base = std::env::temp_dir().join(format!("tg-app-3480-{}", std::process::id()));
    timegrapher_core::cores::on_every_core(&[false, true], |&poise| {
        let test = if poise {
            guided::Test::poise()
        } else {
            guided::Test::new()
        };
        let mut app = synthetic_varying(0.0, 0.0, |_| 0.0);
        if poise {
            app.add_station();
            app.bench.station = 1;
        }
        let app = guided_test_on_a_card(
            app,
            &base.join(poise.to_string()),
            960,
            (5.0, 30.0, 0.0),
            false,
            test,
            75.0,
        );
        let t = app.bench.test.guided.as_ref().expect("the test");
        assert_eq!(t.saved_read, guided::SavedRead::Read);
        let readings = t.readings.as_ref().expect("finished");
        assert_eq!(readings.len(), if poise { 8 } else { 6 });
        let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
        let (m, _) = read_manifest(&dir).unwrap().unwrap();
        let settings = app.entry_settings(&m);
        let sessions = timegrapher_core::cores::on_every_core(&m.recordings, |e| {
            timegrapher_core::take::measure_entry(
                &dir,
                &m,
                e,
                &settings,
                timegrapher_core::take::usb,
                |first| timegrapher_core::take::correction_for(&m, first, None, None),
            )
            .expect("read")
        });
        assert_eq!(sessions.len(), readings.len());
        for (r, s) in readings.iter().zip(&sessions) {
            assert_eq!(
                serde_json::to_value(&r.measurement).unwrap(),
                serde_json::to_value(&s.measurement).unwrap(),
                "{}",
                r.label
            );
            // The watch runs +9.4 s/d on the card.
            let rate = r.measurement.rate_s_per_day.expect("a rate");
            assert!((rate - (9.4 - 6.48)).abs() < 0.1, "{}: {rate}", r.label);
        }
    });
    let _ = std::fs::remove_dir_all(&base);
}

/// A guided test's take opened again shows the test's own marks: each
/// settling only as long as the test settled, the turns Not Used, as the
/// strip showed them while it ran (#1957). Its figures are the ones the
/// test ended with.
#[test]
fn a_test_opened_again_keeps_its_marks() {
    let base = std::env::temp_dir().join(format!("tg-app-poise-1957-{}", std::process::id()));
    let app = poise_test_saved(&base, 960, (5.0, 30.0, 3.0), false);
    let ran = app.strip_settles();
    let not_used = ran.iter().filter(|s| s.2 == guided::NOT_USED_POISE).count();
    assert!(not_used >= 7, "{ran:?}");
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let t = Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 300 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let opened = again.strip_settles();
    assert_eq!(opened.len(), ran.len(), "{opened:?}\n{ran:?}");
    for (o, r) in opened.iter().zip(&ran) {
        assert_eq!(o.2, r.2);
        assert!(
            (o.0 - r.0).abs() < 1e-6 && (o.1 - r.1).abs() < 1e-6,
            "{o:?} {r:?}"
        );
    }
    // No settling longer than the test's.
    for s in opened.iter().filter(|s| s.2 == guided::SETTLING) {
        assert!(s.1 - s.0 <= 5.0 + 1e-6, "{s:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test's take opened, one position measured again: moved
/// back into what the test didn't use, the cards and the Tick Tock Profile
/// say the strip's own words for it, never a settle, and each settle
/// counts down to the end of its own band (#3392).
#[test]
fn an_opened_tests_time_not_used_never_reads_settling() {
    use timegrapher_core::test_marks::{Mark, Marked, Test, TestMarks, FILE};
    let dir = std::env::temp_dir().join(format!("otg-app-not-used-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: 80.0,
        snr_db: 30.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    // Crown Right measured from 43 s, given up at 55 and measured again:
    // the session file lists the second run alone.
    let entry = |p: &str, a: f64, b: f64| {
        format!(
            "[[recording]]\nfile = \"audio-001.wav\"\nposition = \"{p}\"\n\
             start_s = {a:.1}\nend_s = {b:.1}\n"
        )
    };
    let runs = [entry("DU", 15.0, 35.0), entry("CR", 60.0, 80.0)];
    let toml = format!("settle_s = 0.0\n{}{}", runs[0], runs[1]);
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    let marks = [
        (0.0, 10.0, Mark::BeforeTest),
        (10.0, 15.0, Mark::Settling),
        (35.0, 38.0, Mark::NotUsed),
        (38.0, 43.0, Mark::Settling),
        (43.0, 55.0, Mark::NotUsed),
        (55.0, 60.0, Mark::Settling),
    ];
    let marks = marks.map(|(start_s, end_s, mark)| Marked {
        start_s,
        end_s,
        mark,
    });
    let measured = vec![(15.0, 35.0), (60.0, 80.0)];
    let marks = TestMarks::new(Test::Positions, marks.to_vec(), measured);
    std::fs::write(dir.join(FILE), marks.to_json()).unwrap();
    let mut app = super::whole_tests::opened_take(&dir);
    assert!(app.marks_opened(), "{:?}", app.message);
    let mut says = |at: f64| {
        app.bench.panes_view.strip_end = Some(at);
        let cards = app.cards_unheard().map(|c| c.0);
        assert_eq!(app.profiles_at(at).wait, cards, "one verdict at {at}");
        cards
    };
    for (at, words) in [
        (5.0, guided::BEFORE_TEST),
        (12.0, "Settling, 3 s"),
        (36.0, guided::NOT_USED),
        (40.0, "Settling, 3 s"),
        (43.0, guided::NOT_USED),
        (50.0, guided::NOT_USED),
        (57.0, "Settling, 3 s"),
    ] {
        assert_eq!(says(at).as_deref(), Some(words), "at {at}");
    }
    assert_eq!(says(32.0), None, "figures where the test measured");
    assert_eq!(says(78.0), None, "and in the run that counts");
    // Masked by hand there, it says so first.
    app.mask(48.0, 52.0);
    app.bench.panes_view.strip_end = Some(50.0);
    assert_eq!(app.cards_unheard().map(|c| c.0).as_deref(), Some("Masked"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// With Plot and Dial both on (#1729), the two sit side by side where
/// there is room, the Plot left of the Dial, and one over the other
/// where there is not.
fn both_views_sit_side_by_side_where_there_is_room(app: &mut TimegrapherApp) {
    app.bench.panes_view.poise_views.0 = [true, true, false];
    // The plot names the fastest hour too: the dial's is the other one.
    let at = |app: &mut TimegrapherApp, w: f32| {
        let texts = draw_at(app, Pane::DynamicPoise, Vec2::new(w, 820.0));
        let all = |want: &str| -> Vec<egui::Rect> {
            texts
                .iter()
                .filter(|(t, _)| t.starts_with(want))
                .map(|(_, r)| *r)
                .collect()
        };
        let hour = *all("Hour at the top").first().expect("the plot");
        let fastest = all("Fastest 6H");
        assert_eq!(fastest.len(), 2, "both views at {w}: {fastest:?}");
        // The heavy spot's plate once, on the plot (Hugh on #1794).
        assert_eq!(all("Heavy spot").len(), 1, "one plate at {w}");
        (hour, fastest)
    };
    let (plot, fastest) = at(app, 2000.0);
    assert!(
        fastest.iter().any(|d| d.left() > plot.right()),
        "side by side: {plot:?} {fastest:?}"
    );
    let (plot, fastest) = at(app, 1100.0);
    assert!(
        fastest.iter().any(|d| d.top() > plot.bottom()),
        "one over the other: {plot:?} {fastest:?}"
    );
}

/// The pane at `size` after a wheel turn of `dy` points with the pointer
/// at `at`: each text and where it is.
fn wheeled(
    app: &mut TimegrapherApp,
    size: Vec2,
    (at, dy): (egui::Pos2, f32),
) -> Vec<(String, egui::Rect)> {
    let ctx = themed();
    let mut drawn = Vec::new();
    for frame in 0..5 {
        let mut events = vec![egui::Event::PointerMoved(at)];
        if frame == 2 {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -dy),
                modifiers: Default::default(),
            });
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::DynamicPoise);
                app.poise_pane(ui);
            });
        });
        drawn = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    drawn
}

/// #1729's rule 2: a wheel over the table scrolls the table and leaves
/// the fit's words and the picture where they were; in a pane too short
/// for the picture, a wheel over it scrolls it on its own, so none of it
/// is cut off (Trevor and Hugh on #1794).
fn only_the_table_scrolls_and_a_short_pane_scrolls_the_picture(app: &mut TimegrapherApp) {
    let find = |texts: &[(String, egui::Rect)], want: &str| {
        texts
            .iter()
            .find(|(t, _)| t.starts_with(want))
            .map(|(_, r)| *r)
    };
    // Short enough that neither the table nor the picture fits.
    let size = Vec2::new(1280.0, 250.0);
    let still = wheeled(app, size, (egui::pos2(-10.0, -10.0), 0.0));
    let row = find(&still, "Crown Down (9H)").expect("the first row");
    let words = find(&still, "Once-round wave").expect("the fit's words");
    // Over the table.
    let rolled = wheeled(app, size, (row.center(), 200.0));
    let row_now = find(&rolled, "Crown Down (9H)");
    assert!(
        row_now.is_none_or(|r| r.top() < row.top() - 20.0),
        "the table scrolled: {row:?} {row_now:?}"
    );
    let words_now = find(&rolled, "Once-round wave").expect("the words stay");
    assert_eq!(words_now.top(), words.top(), "the words stay put");
    // The picture's foot is below the short pane until it is scrolled.
    let hour = find(&still, "Hour at the top");
    assert!(
        hour.is_none_or(|r| r.bottom() > size.y),
        "cut at first: {hour:?}"
    );
    let rolled = wheeled(app, size, (words.center() + Vec2::new(0.0, 120.0), 400.0));
    let hour = find(&rolled, "Hour at the top").expect("the plot's foot");
    assert!(hour.bottom() <= size.y, "scrolled into view: {hour:?}");
    let row_now = find(&rolled, "Crown Down (9H)").expect("the table");
    assert_eq!(row_now.top(), row.top(), "the table stays put");
}

/// Plot and Dial both off (#1852): the table and the wave's words stand
/// alone, no picture drawn; either on again brings its picture back.
/// Main only (Vernon 327 on #3215).
#[test]
fn both_views_off_leave_the_table_and_words_on_main() {
    let (mut app, base) = saved_and_opened("views-off", guided::Kind::Poise.order());
    let axis = timegrapher_core::poise_picture::HOUR_AXIS;
    let key = timegrapher_core::poise_picture::DIAL_KEY;
    // The take's table read first, as the pane reads it.
    app.free_table(&egui::Context::default()).expect("a table");
    app.bench.panes_view.poise_views.0 = [false, false, false];
    let drawn = draw(&mut app, Pane::DynamicPoise);
    assert!(!drawn.contains(axis) && !drawn.contains(key), "{drawn}");
    assert!(drawn.contains("Crown Down (9H)"), "the table: {drawn}");
    assert!(drawn.contains("Once-round wave"), "the words: {drawn}");
    app.bench.panes_view.poise_views.0 = [false, true, false];
    let drawn = draw(&mut app, Pane::DynamicPoise);
    assert!(drawn.contains(key) && !drawn.contains(axis), "{drawn}");
    let _ = std::fs::remove_dir_all(base);
}

/// The Dynamic Poise table says how long each stop was read, as This
/// Take's table does (Peter, 2026-11-18: "We don't show the duration of
/// each measurement in the dynamic poise test pane grid. We should do
/// that."); and a take read in some stops only lists each stop once, the
/// rest unread after them (#1855).
#[test]
fn the_poise_table_shows_each_stops_duration_once() {
    let stops = [
        Position::CrownDown,
        Position::CrownLeft,
        Position::CrownUp,
        Position::Up1h30,
        Position::CrownRight,
    ];
    let (mut app, base) = saved_and_opened("durations", &stops);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let drawn = draw(&mut app, Pane::DynamicPoise);
    assert!(drawn.contains("Duration"), "{drawn}");
    for r in &t.upright.0 {
        let d = guided::table_duration(r.duration_s);
        assert!(drawn.contains(&d), "{d}: {drawn}");
    }
    for label in [
        "Crown Right (12H)",
        "7:30 Up (7H30)",
        "4:30 Up (4H30)",
        "10:30 Up (10H30)",
    ] {
        let n = drawn.lines().filter(|l| *l == label).count();
        assert_eq!(n, 1, "{label} once: {drawn}");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// A test read again from its saved take writes its results where the take
/// is now: a take moved while it was read keeps them (Desmond on #2067).
#[test]
fn a_test_read_again_writes_where_its_take_is_now() {
    let mut app = super::tests::synthetic(5.0, 0.0);
    let base = std::env::temp_dir().join(format!("tg-app-1958-moved-{}", std::process::id()));
    let snap = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(5.0, base.join("take"), snap);
    app.bench.session.saved_moved(&base, &base.join("moved"));
    assert_eq!(
        app.results_dir(base.join("take")),
        base.join("moved").join("take")
    );
}

/// The two notes a finished test's table gives while its saved take is
/// analysed again, and if that fails, whole (Hugh 5 on #2067).
#[test]
fn a_test_read_again_says_so_in_its_table() {
    let mut t = guided::Test::poise();
    t.saved_read = guided::SavedRead::Reading;
    assert_eq!(
        t.saved_read_note().as_deref(),
        Some("Analysing the saved take: these figures may change.")
    );
    t.saved_read = guided::SavedRead::Failed("it stopped part way".into());
    assert_eq!(
        t.saved_read_note().as_deref(),
        Some(
            "These are the figures heard while listening: the saved take couldn't be analysed \
             again (it stopped part way). Opened again, the take may read differently."
        )
    );
}

/// A finished test's note sits at the top of the pane, over its table and
/// outside its scrolling, where the banner was while it ran; once the read
/// lands, the status bar says the figures are updated (Hugh 5 on #2067).
#[test]
fn a_finished_tests_note_is_at_the_top_of_its_pane() {
    let base = std::env::temp_dir().join(format!("tg-app-2067-top-{}", std::process::id()));
    let mut app = poise_test_saved(&base, 4093, (5.0, 30.0, 0.0), false);
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some(super::test_read::SAVED_READ_DONE)
    );
    app.reveal_pane(Pane::DynamicPoise);
    let note = "Analysing the saved take: these figures may change.";
    app.bench.test.guided.as_mut().unwrap().saved_read = guided::SavedRead::Reading;
    let drawn = draw_at(&mut app, Pane::DynamicPoise, Vec2::new(1920.0, 1080.0));
    let at = |s: &str| drawn.iter().find(|(t, _)| t == s).map(|(_, r)| *r);
    let (line, head) = (at(note).expect("the note"), at("Rate").expect("the table"));
    assert!(line.bottom() <= head.top(), "{line:?} {head:?}");
    assert_eq!(drawn.iter().filter(|(t, _)| t == note).count(), 1);
    let _ = std::fs::remove_dir_all(&base);
}

/// #3742: a test its stand stopped, its saved take read again after: the
/// status bar still says why, that line under it in the place of the save's.
#[test]
fn a_test_read_again_keeps_why_its_stand_stopped() {
    let base = std::env::temp_dir().join(format!("tg-app-3742-{}", std::process::id()));
    let mut app = poise_test_saved(&base, 4093, (5.0, 30.0, 0.0), false);
    let why = "The Dynamic Poise Test stopped\nThe stand couldn't turn the watch: unplugged.";
    app.stand_error(why.into());
    app.done_msg("Saved 0:30 of sound in a folder".into());
    app.bench.test.guided.as_mut().unwrap().saved_read = guided::SavedRead::Pending;
    let dir = app.bench.session.saved_to().unwrap().to_path_buf();
    app.read_test_again(&dir, Streamed::No);
    let began = std::time::Instant::now();
    while app.bench.results.bg.test_read.is_some() {
        assert!(began.elapsed().as_secs() < 120, "never read");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_test_read();
    }
    let done = super::test_read::SAVED_READ_DONE;
    assert_eq!(app.message, Some((format!("{why}\n{done}"), true)));
    let _ = std::fs::remove_dir_all(&base);
}

/// A finished test read from its saved take stays read from it when the
/// lift or a mask changes: its table goes to the figures `timegrapher
/// session` gives that take on the new lift, as reopening does, never
/// back to what listening read (#4166). The take keeps its own results
/// until it is saved again.
#[test]
fn a_lift_changed_after_a_test_reads_its_saved_take_again() {
    let base = std::env::temp_dir().join(format!("tg-app-4166-{}", std::process::id()));
    let mut app = guided_test_saved(&base, 960, (5.0, 30.0, 0.0), false, guided::Test::new());
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let results = || std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap();
    let was = results();
    let settled = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        while app.bench.test.guided.as_ref().unwrap().saved_read != guided::SavedRead::Read {
            assert!(t.elapsed().as_secs() < 300, "never read");
            assert!(app.repaint_every().is_some(), "drawn on until read");
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let t = app.bench.test.guided.as_ref().unwrap();
        let read = t.readings.as_ref().unwrap().iter();
        read.map(|r| serde_json::to_value(&r.measurement).unwrap())
            .collect::<Vec<_>>()
    };
    let as_session = |app: &TimegrapherApp, masked: &[[f64; 2]]| {
        let (mut m, _) = read_manifest(&dir).unwrap().unwrap();
        for e in &mut m.recordings {
            e.masked = masked.to_vec();
        }
        let read = super::test_read::read_saved(&dir, &m, &app.entry_settings(&m)).unwrap();
        read.into_iter()
            .map(|(_, _, m)| serde_json::to_value(m).unwrap())
            .collect::<Vec<_>>()
    };
    let before = settled(&mut app);
    app.message = None;
    // Changed twice before the first is read: the last counts.
    app.set_lift(60.0);
    app.poll();
    app.set_lift(55.0);
    // Until it is read, the table says so and isn't saved or copied.
    let waits = "Analysing the saved take: wait for its figures";
    assert_eq!(app.no_export(true), Some(waits));
    let test = app.bench.test.guided.as_ref().unwrap();
    assert!(test.saved_read_note().is_some());
    let after = settled(&mut app);
    assert_eq!(app.no_export(true), None);
    assert_ne!(before, after);
    assert_eq!(after, as_session(&app, &[]));
    app.mask(8.0, 24.0);
    let masked = settled(&mut app);
    assert_ne!(masked, after);
    assert_eq!(
        masked,
        as_session(&app, &app.take_manifest().recordings[0].masked)
    );
    let test = app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.saved_read, guided::SavedRead::Read);
    assert_eq!(results(), was, "the take isn't written to unasked");
    assert_eq!(app.message, None, "nor is it said to be updated");
    assert!(app.metadata_unsaved());
    // Saved, it holds what the table shows.
    app.save_again();
    app.wait_for_save();
    assert_eq!(settled(&mut app), masked);
    assert_ne!(results(), was);
    assert!(!results().contains("listened"));
    assert!(!app.metadata_unsaved());
    let _ = std::fs::remove_dir_all(&base);
}

/// One position of a finished test masked whole, or down to 5 s: its row
/// alone has no figures, and the others have those `session` reads from
/// the saved take, on the table and in the results saved. With the mask
/// off, all six are read again (#4209).
#[test]
fn a_position_masked_whole_leaves_the_others_on_the_saved_take() {
    let base = std::env::temp_dir().join(format!("tg-app-4209-{}", std::process::id()));
    let mut app = guided_test_saved(&base, 960, (5.0, 30.0, 0.0), false, guided::Test::new());
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let read = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        while app.bench.test.guided.as_ref().unwrap().reads_saved() {
            assert!(t.elapsed().as_secs() < 300, "never read");
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let test = app.bench.test.guided.as_ref().unwrap();
        assert_eq!(test.saved_read, guided::SavedRead::Read);
        assert_eq!(test.saved_read_note(), None);
        test.readings.clone().unwrap()
    };
    let (_, from, to) = app.bench.test.guided.as_ref().unwrap().stretches()[1];
    for (masks, unread) in [
        (vec![(from, to)], Some(1)),
        (vec![(from, to - 5.0)], Some(1)),
        (Vec::new(), None),
    ] {
        app.set_masked(masks);
        let shown = read(&mut app);
        app.save_again();
        app.wait_for_save();
        let rows = read(&mut app);
        assert_eq!(rows.len(), 6);
        let kept = std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap();
        assert!(!kept.contains("listened"), "{kept}");
        let kept = guided::FullWind::from_json(&kept).unwrap().positions;
        // Read an entry at a time by core, as `session` reads them.
        let (m, _) = read_manifest(&dir).unwrap().unwrap();
        let s = app.entry_settings(&m);
        let value = |m: &timegrapher_core::session::Measurement| serde_json::to_value(m).unwrap();
        for (i, e) in m.recordings.iter().enumerate() {
            let core = timegrapher_core::take::measure_entry(
                &dir,
                &m,
                e,
                &s,
                timegrapher_core::take::usb,
                |first| timegrapher_core::take::correction_for(&m, first, None, None),
            );
            let row = &rows[i].measurement;
            assert_eq!(value(&shown[i].measurement), value(row), "{i}");
            let figures = (row.rate_s_per_day, row.amplitude_deg, row.beat_error());
            let saved = &kept[i];
            let saved = (
                saved.rate_s_per_day,
                saved.amplitude_deg,
                saved.beat_error_ms,
            );
            assert_eq!(figures, saved, "{i}");
            if Some(i) == unread {
                assert!(core.is_err(), "{i}: session reads none");
                assert_eq!(figures, (None, None, None), "{i}");
            } else {
                assert_eq!(value(row), value(&core.unwrap().measurement), "{i}");
                assert!(figures.0.is_some() && figures.1.is_some(), "{i}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test that ends by itself and is kept, with nothing touched
/// after: once its saved take is read again and its results written into
/// it again, the take is still saved, and nothing asks before New Test
/// or Listen would throw it away (#2106). An edit made after still
/// shows as unsaved.
#[test]
fn a_kept_positions_test_read_again_is_still_saved() {
    let base = std::env::temp_dir().join(format!("tg-app-2106-{}", std::process::id()));
    let mut app = guided_test_saved(&base, 960, (5.0, 30.0, 0.0), false, guided::Test::new());
    let t = app.bench.test.guided.as_ref().expect("the test");
    assert_eq!(t.saved_read, guided::SavedRead::Read);
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some(super::test_read::SAVED_READ_DONE)
    );
    assert!(!app.metadata_unsaved(), "nothing was touched after Keep");
    assert!(!app.needs_save_confirmation());
    // The take holds the figures read again, not the listening's.
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let on_disk: guided::FullWind =
        serde_json::from_str(&std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap())
            .unwrap();
    assert!(!on_disk.listened);
    app.bench.take.calibre = "Another".into();
    assert!(app.metadata_unsaved(), "an edit still shows as unsaved");
    let _ = std::fs::remove_dir_all(&base);
}

/// A Dynamic Poise Test's take in the Watches list (#2010): its row's
/// stops are read again from the take on a thread of their own, in an
/// app with nothing open and its Bench at another lift and beat rate,
/// and give the figures of the Average row its pane shows when the take
/// is opened, not the last stop's; a take not marked as one is read as
/// any take is.
#[test]
fn a_poise_takes_row_shows_the_average_its_pane_shows() {
    use crate::take_readings::poise_rows::PoiseRow;
    let stops = &guided::Kind::Poise.order()[..5];
    let (app, base) = saved_and_opened("watches-row", stops);
    let ctx = egui::Context::default();
    // The stops the pane's table shows (`poise_kept` once read in the
    // background).
    let kept = app.free_table(&ctx).expect("a table").upright.0;
    let shown = guided::table(&kept, guided::Kind::Poise);
    let want = [shown.mean_rate, shown.mean_amplitude, shown.mean_beat_error];
    assert!(want.iter().all(Option::is_some), "{want:?}");
    let last = kept.last().unwrap().measurement.rate_s_per_day;
    assert!(last.is_some() && last != want[0], "{last:?} {want:?}");
    counts_follow_core(&kept, stops.len());
    drop(app);
    // The take as a watch's, in its takes folder.
    let watch = base.join("w");
    std::fs::create_dir_all(&watch).unwrap();
    timegrapher_core::recorder::rename_settled(&base.join("saved"), &watch.join(library::TAKES))
        .unwrap();
    let name = std::fs::read_dir(watch.join(library::TAKES))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name()
        .to_string_lossy()
        .into_owned();
    let take = library::Take {
        name,
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: None,
        positions: stops.iter().map(|p| p.code().to_string()).collect(),
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let e = library::WatchEntry {
        dir: watch.clone(),
        watch: library::Watch::new("Pepsi"),
        takes: vec![take.clone()],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let dir = e.take_dir(&take);
    let mut fresh = TimegrapherApp::with_devices(Vec::new(), None);
    // The Bench at another lift and beat rate: the row reads the take
    // with its own, as its pane does (Walter 147 on #2877).
    fresh.bench.take.lift_deg = 40.0;
    fresh.bench.take.bph = Some(21_600);
    fresh.want_take_readings(&e, &ctx);
    let rows = &fresh.watches_view.take_readings;
    assert!(rows.of(&dir).is_some(), "not marked: read as any take");
    assert_eq!(rows.poise().of(&dir), None);
    std::fs::write(
        dir.join(library::POISE_TEST_FILE),
        timegrapher_core::poise_test::Mark::new(None, None, Path::new("")).text(),
    )
    .unwrap();
    fresh.want_take_readings(&e, &ctx);
    assert_eq!(
        fresh.watches_view.take_readings.poise().of(&dir),
        Some(&PoiseRow::Reading)
    );
    assert!(fresh.watches_view.take_readings.asked_under(&watch));
    let t = Instant::now();
    let read = loop {
        fresh.want_take_readings(&e, &ctx);
        match fresh.watches_view.take_readings.poise().of(&dir) {
            Some(PoiseRow::Read(r)) => break r.clone(),
            _ if t.elapsed().as_secs() > 300 => panic!("never read"),
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    };
    let means = read.expect("read");
    assert_eq!(means.figures, want);
    assert_eq!(means.counts, [stops.len(); 3]);
    // The row's read lets go of the take once in (the take's own reading,
    // asked before it was marked, may still run).
    assert!(!fresh.watches_view.take_readings.poise().being_read(&dir));
    let _ = std::fs::remove_dir_all(&base);
}

/// The stops of a saved take, `kept`, `n` of them, read for a Dynamic
/// Poise row with every rate withheld and with Beat Error from mixed
/// sources: the figures are the pane table's, and each count the stops
/// that figure's Average is over (Norm 134 on #2877).
fn counts_follow_core(kept: &[timegrapher_core::session::Reading], n: usize) {
    // On Auto, a lock off every standard rate withholds each stop's rate
    // and keeps its amplitude and beat error (#2253): the row's figures
    // are still the pane's, and its counts the stops behind each, not
    // none (Norm 134 on #2877).
    let mut withheld = kept.to_vec();
    for r in &mut withheld {
        r.measurement.rate_s_per_day = None;
    }
    let off = crate::take_readings::poise_rows::PoiseMeans::of(&withheld);
    let t = guided::table(&withheld, guided::Kind::Poise);
    assert_eq!(
        off.figures,
        [t.mean_rate, t.mean_amplitude, t.mean_beat_error]
    );
    assert!(off.figures[0].is_none() && off.figures[1].is_some() && off.figures[2].is_some());
    assert_eq!(off.counts, [0, n, n]);
    assert_eq!(off.read, off.counts);
    // Mixed sources, three stops from the unlock and two from the drop:
    // the Beat Error's count is its chosen source's alone (core
    // `group_count`), the stops its Average is over (Norm 134).
    let mut mixed = kept.to_vec();
    for r in mixed.iter_mut().skip(3) {
        let m = &mut r.measurement;
        m.beat_error_unlock_ms = None;
        m.beat_error_ms = Some(0.5);
        m.beat_error_source = Some(timegrapher_core::session::BeatErrorSource::Drop);
    }
    let part = crate::take_readings::poise_rows::PoiseMeans::of(&mixed);
    let t = guided::table(&mixed, guided::Kind::Poise);
    assert_eq!(part.figures[2], t.mean_beat_error);
    assert!(part.figures[2].is_some());
    assert_eq!(part.counts, [n, n, 3]);
    assert_eq!(part.read, [n; 3], "all five read a Beat Error");
    assert!(
        !part.beat_error_lines.is_empty(),
        "the table says two are left out"
    );
}

/// A Dynamic Poise row in the Watches list is read again when its take's
/// files change, and not when the window comes back to the front with
/// nothing it reads changed (#2010, Vernon 176 on #2877): each focus
/// scans the library, and a row keyed on the whole revision would read
/// every Dynamic Poise take's sound again each time.
#[test]
fn a_poise_row_is_read_again_when_its_take_changes_not_at_every_scan() {
    let base = std::env::temp_dir().join(format!("tg-app-poise-rescan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let id = lib.watches[0].watch.id.clone();
    drop(lib);
    let take = dir.join(library::TAKES).join("2026-12-03 04.00");
    std::fs::create_dir_all(&take).unwrap();
    let manifest = |lift: u32| {
        format!("bph = 28800\nlift = {lift}\n\n[[recording]]\nfile = \".\"\nposition = \"9H\"\n")
    };
    std::fs::write(take.join(timegrapher_core::take::MANIFEST), manifest(55)).unwrap();
    std::fs::write(
        take.join(library::POISE_TEST_FILE),
        timegrapher_core::poise_test::Mark::new(None, None, Path::new("")).text(),
    )
    .unwrap();
    let cfg = SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&id);
    let ctx = themed();
    let pane = |app: &mut TimegrapherApp, focus: bool| {
        let events = if focus {
            vec![egui::Event::WindowFocused(true)]
        } else {
            Vec::new()
        };
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.reread_library_on_focus(ctx);
            egui::CentralPanel::default().show(ctx, |ui| app.watch_pane(ui));
        });
    };
    let read = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        while app.watches_view.take_readings.asked_under(&take) {
            assert!(t.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(20));
            pane(app, false);
        }
    };
    let revision = |app: &TimegrapherApp| match &app.library {
        Ok(Some(l)) => l.readings_revision(),
        _ => panic!("no library"),
    };
    pane(&mut app, false);
    assert!(app.watches_view.take_readings.asked_under(&take), "asked");
    read(&mut app);
    let row = app.watches_view.take_readings.poise().of(&take).cloned();
    use crate::take_readings::poise_rows::PoiseRow;
    assert!(matches!(row, Some(PoiseRow::Read(_))), "{row:?}");
    // The window back to the front: a scan, nothing the row reads changed.
    let was = revision(&app);
    pane(&mut app, true);
    assert_ne!(revision(&app), was, "the focus scanned");
    assert!(
        !app.watches_view.take_readings.asked_under(&take),
        "not read again"
    );
    assert_eq!(
        app.watches_view.take_readings.poise().of(&take),
        row.as_ref()
    );
    // Its session file changed, as a re-save of its marks changes it: read
    // again at the next scan.
    std::fs::write(take.join(timegrapher_core::take::MANIFEST), manifest(52)).unwrap();
    pane(&mut app, true);
    assert!(
        app.watches_view.take_readings.asked_under(&take),
        "read again"
    );
    read(&mut app);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4023: a mask made while a finished test is being saved isn't in that
/// save, so the test isn't read again from it: the next save, which has
/// the mask, is the one its table and its kept results come from.
#[test]
fn a_mask_made_during_a_save_is_in_the_tests_table_after_the_next() {
    let base = std::env::temp_dir().join(format!("tg-app-4023-{}", std::process::id()));
    let mut app = guided_test_saved(&base, 960, (5.0, 30.0, 0.0), false, guided::Test::new());
    let land = |app: &mut TimegrapherApp| {
        app.wait_for_save();
        let t = Instant::now();
        while app.bench.results.bg.test_read.is_some() {
            assert!(t.elapsed().as_secs() < 300, "never read");
            app.poll_test_read();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let t = app.bench.test.guided.as_ref().unwrap();
        let masked = t.readings.as_ref().unwrap()[0].measurement.masked_s;
        (t.saved_read.clone(), masked)
    };
    app.mask(100.0, 101.0);
    app.save_again();
    assert!(app.bench.keeping.saving.is_some(), "{:?}", app.message);
    app.mask(8.0, 24.0);
    assert_eq!(land(&mut app), (guided::SavedRead::Pending, 16.0));
    assert!(app.metadata_unsaved(), "the mask isn't saved yet");
    app.save_again();
    assert_eq!(land(&mut app), (guided::SavedRead::Read, 16.0));
    assert!(!app.metadata_unsaved());
    let take = app.bench.session.saved_to().unwrap();
    assert!(!results_again::outdated(take), "read with them (#4223)");
    let _ = std::fs::remove_dir_all(&base);
}

/// A finished Dynamic Poise Test's Duration follows the masks at once and
/// once its saved take is read with them: each stop's time measured less
/// what is masked in it, and none for one masked whole (#4419).
#[test]
fn a_finished_tests_duration_leaves_out_its_masks() {
    let base = std::env::temp_dir().join(format!("tg-app-4419-{}", std::process::id()));
    let mut app = poise_test_saved(&base, 960, (5.0, 20.0, 0.0), false);
    let durations = |app: &TimegrapherApp| {
        let test = app.bench.test.guided.as_ref().unwrap();
        let t = guided::table(test.readings.as_ref().unwrap(), guided::Kind::Poise);
        let said = t.durations.iter().map(|&d| guided::table_duration(d));
        said.collect::<Vec<_>>()
    };
    let whole = durations(&app);
    assert_eq!(whole, vec![guided::table_duration(20.0); 8]);
    let stops = app.bench.test.guided.as_ref().unwrap().stretches().to_vec();
    // The first mask takes in the end of a settle, which was never counted.
    app.set_masked(vec![
        (stops[0].1 - 3.0, stops[0].1 + 6.0),
        (stops[2].1, stops[2].2),
    ]);
    let mut masked = whole;
    masked[0] = guided::table_duration(14.0);
    masked[2] = guided::table_duration(0.0);
    assert_eq!(durations(&app), masked, "at once");
    let t = Instant::now();
    while app.bench.test.guided.as_ref().unwrap().reads_saved() {
        assert!(t.elapsed().as_secs() < 300, "never read");
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let read = &app.bench.test.guided.as_ref().unwrap().saved_read;
    assert_eq!(*read, guided::SavedRead::Read);
    assert_eq!(durations(&app), masked, "from its saved take");
    a_mask_near_its_end_never_says_no_beats(&mut app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The last stop of a test just stopped, masked but for 0.1 s to 9 s of its
/// sound: the cards never say No Beats Heard over the beats left, whether
/// Average Over is shorter than the stop or longer (#4420).
fn a_mask_near_its_end_never_says_no_beats(app: &mut TimegrapherApp) {
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    let heard = timegrapher_core::measure::Wait::NoBeatsHeard.title();
    for average in [10.0, 30.0] {
        app.bench.take.average_s = average;
        for left in [0.1, 0.5, 0.7, 0.8, 0.9, 1.0, 1.6, 2.5, 3.5, 5.0, 9.0] {
            app.set_masked(vec![(end - 15.0, end - left)]);
            app.poll_stop_read();
            assert!(app.whole_take().is_some());
            let says = app.cards_unheard().map(|w| w.0);
            assert_ne!(says.as_ref(), Some(&heard), "{left} s over {average} s");
            let chip = app.status_limits();
            assert!(chip.iter().all(|l| !l.0.contains("0 s of")), "{chip:?}");
        }
    }
}

/// `test` run live, stop after stop, on a watch whose rate turns once
/// round over eight stops: its app, listening, once `n` stops are read.
/// `each_read` is given the app on the pass each stop is first read.
fn heard_stop_by_stop(
    base: &Path,
    test: guided::Test,
    n: usize,
    mut each_read: impl FnMut(&mut TimegrapherApp, usize),
) -> (TimegrapherApp, std::sync::mpsc::Sender<Event>) {
    let _ = std::fs::remove_dir_all(base);
    let mut app = synthetic_varying(0.0, 0.0, |_| 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, base);
    // The time from one stop's start to the next's: two seconds to be
    // read and turned in.
    let each = test.settle_s + test.measure_s + 2.0;
    let cfg = SynthConfig {
        duration_s: each * n as f64,
        ..Default::default()
    };
    // Once round the dial, fastest at 9H, for a Dynamic Poise Test; for a
    // Positions Test, once round in time.
    let order = test.order().to_vec();
    let poise = test.kind == guided::Kind::Poise;
    let rate = move |t: f64| {
        let i = (t / each) as usize;
        let deg = match order.get(i) {
            Some(p) if poise => p.core().top_deg().expect("upright") - 270.0,
            _ => i as f64 * 45.0,
        };
        10.0 * deg.to_radians().cos() + (t / 7.0).sin()
    };
    let audio = generate(&cfg, |_| 280.0, rate);
    app.bench.test.guided = Some(test);
    let ctx = egui::Context::default();
    let mut read = 0;
    for half_second in audio.samples.chunks(24_000) {
        let live = app.bench.recording.live.as_mut().unwrap();
        for block in half_second.chunks(960) {
            live.push(block);
        }
        let now = live.duration_s();
        app.guided_tick(&ctx);
        let so_far = |app: &TimegrapherApp| {
            let t = app.bench.test.guided.as_ref().unwrap();
            t.readings_so_far().len()
        };
        if so_far(&app) > read {
            read = so_far(&app);
            each_read(&mut app, read);
        }
        if read == n {
            break;
        }
        let t = app.bench.test.guided.as_mut().unwrap();
        if now >= each * read as f64 && t.step < read {
            t.advance(now);
        }
    }
    assert_eq!(read, n, "every stop read");
    (app, tx)
}

/// While a guided test runs, its table reads as Stop would leave it on the
/// same sound: the first stops have the ± they borrow from those after
/// them, so the Dynamic Poise Test names its heavy spot at stop seven and
/// asks for no longer measurements (#4518). The Positions Test's ± too.
#[test]
fn a_running_test_reads_as_stop_would_leave_it() {
    let poise = guided::Test::poise().timed(5.0, 60.0);
    let positions = guided::Test::new().timed(5.0, 60.0);
    for (name, test, n) in [("poise", poise, 7), ("positions", positions, 5)] {
        let base = std::env::temp_dir().join(format!("tg-app-4518-{name}-{}", std::process::id()));
        let (mut app, tx) = heard_stop_by_stop(&base, test, n, |_, _| {});
        let about = app.guided_about();
        let says = |app: &TimegrapherApp| {
            let t = app.bench.test.guided.as_ref().unwrap();
            let read = t.readings_so_far().iter();
            let read: Vec<String> = read.map(|r| format!("{:?}", r.measurement)).collect();
            (read, guided::export_text(t, &about, '\t'))
        };
        let running = says(&app);
        if name == "poise" {
            let t = app.poise_test().unwrap();
            for r in t.readings_so_far() {
                let se = r.measurement.confidence.unwrap().rate.se;
                assert!(se.is_some(), "{} has its ±", r.label);
            }
            assert!(!running.1.contains("not stated"), "{}", running.1);
            assert!(!running.1.contains("would give"), "{}", running.1);
        }
        app.stop_test();
        let t = app.bench.test.guided.as_ref().unwrap();
        assert!(t.readings.is_some(), "stopped");
        assert_eq!(running, says(&app), "{name}");
        drop(tx);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Measure Again gives a stop up: those before it, which may have
/// borrowed their noise from it, are read again without it on the next
/// pass, as Stop would read them then (#4518).
#[test]
fn a_stop_measured_again_lends_no_noise_to_those_before_it() {
    let base = std::env::temp_dir().join(format!("tg-app-4518-again-{}", std::process::id()));
    let rate_values = |app: &TimegrapherApp| -> Vec<usize> {
        let read = app.poise_test().unwrap().readings_so_far().iter();
        read.map(|r| r.measurement.confidence.unwrap().rate_pool_values)
            .collect()
    };
    let mut held = Vec::new();
    let test = guided::Test::poise().timed(5.0, 20.0);
    let (mut app, tx) = heard_stop_by_stop(&base, test, 4, |app, _| held.push(rate_values(app)));
    let now = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.bench.test.guided.as_mut().unwrap().redo(now);
    app.guided_tick(&egui::Context::default());
    assert_ne!(held[2], held[3][..3], "the fourth lent its readings");
    assert_eq!(rate_values(&app), held[2], "and no more once given up");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}
