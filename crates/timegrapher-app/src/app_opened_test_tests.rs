//! An opened Positions Test's take shows the test's own table, not This
//! Take's: step order, From Average, beat errors from the drop greyed and
//! why a position has no figures (#2348, #2835, #2844).

use super::poise_tests::draw;
use super::tests::reopened;
use super::*;
use timegrapher_core::measure::Caveat;
use timegrapher_core::session::{BeatErrorSource, Position as P};
use timegrapher_core::synth::{generate, SynthConfig};

/// Seconds in each position.
const EACH_S: f64 = 25.0;

/// A take measured in `stops` in turn, each its code and the beat rate of
/// the watch in it, 28,800 bph set, in a folder of its own named for
/// `name`; a Positions Test's where `test`, with its results file beside.
/// A stop at 0 bph is silent.
fn take(name: &str, stops: &[(&str, u32)], test: bool) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-opened-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut toml = String::from("bph = 28800\nlift = 52.0\nlift_known = true\n");
    let mut sound: Option<timegrapher_core::audio::Audio> = None;
    for (i, &(code, bph)) in stops.iter().enumerate() {
        let cfg = SynthConfig {
            duration_s: EACH_S,
            bph: if bph == 0 { 28_800 } else { bph },
            ..Default::default()
        };
        let mut part = generate(&cfg, |_| 280.0, |_| i as f64);
        if bph == 0 {
            part.samples.fill(0.0);
        }
        match &mut sound {
            Some(all) => all.samples.extend(part.samples),
            None => sound = Some(part),
        }
        let (from, to) = (i as f64 * EACH_S, (i + 1) as f64 * EACH_S);
        toml += &format!(
            "\n[[recording]]\nfile = \"take.wav\"\nposition = \"{code}\"\n\
             start_s = {from:.1}\nend_s = {to:.1}\nsettle_s = 0.0\n"
        );
    }
    timegrapher_core::audio::write_wav(&dir.join("take.wav"), &sound.unwrap()).unwrap();
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    if test {
        std::fs::write(dir.join(guided::RESULTS_FILE), "{}").unwrap();
    }
    dir
}

/// Where each of `words` is first in `text`, in that order.
fn in_order(text: &str, words: &[&str]) {
    let at: Vec<_> = words.iter().map(|w| text.find(w)).collect();
    assert!(at.iter().all(Option::is_some), "{at:?}: {text}");
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}: {text}");
}

/// The test's table comes back in step order (Crown Left before Crown Up,
/// which This Take lists the other way) with From Average, and says under
/// it that Dial Down was heard at another beat rate; its CSV has the same
/// rows. The same sound marked by hand still shows This Take.
#[test]
fn an_opened_positions_test_shows_its_own_table() {
    let stops = [
        ("DU", 28_800),
        ("DD", 21_600),
        ("CD", 28_800),
        ("CL", 28_800),
        ("CU", 28_800),
    ];
    let steps = [
        "Dial Up (DU)",
        "Dial Down (DD)",
        "Crown Down (CD, 9H)",
        "Crown Left (CL, 6H)",
        "Crown Up (CU, 3H)",
    ];
    let dir = take("six", &stops, true);
    let mut app = reopened(&dir);
    // Read now, so the pane has it on its first frame; its sound is read
    // again for the rate Dial Down was heard at.
    let _ = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let drawn = draw(&mut app, Pane::PositionsTest);
    in_order(&drawn, &steps);
    for words in [
        "This Test",
        "From Average",
        "Dial Down (DD): Heard at 21600 bph, not at the test's beat rate",
    ] {
        assert!(drawn.contains(words), "{words}: {drawn}");
    }
    assert!(!drawn.contains("This Take"), "{drawn}");
    // Dial Down's watch is named once: the whole take's read names it, and
    // the table doesn't look for it again (#3450).
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let dd = t.six.0.iter().find(|r| r.position == P::CB).expect("read");
    let other = |c: &&Caveat| matches!(c, Caveat::OtherRateHeard { .. });
    let named: Vec<_> = dd.measurement.caveats.iter().filter(other).collect();
    assert_eq!(named.len(), 1, "{named:?}");
    let csv = app.positions_export(&egui::Context::default(), ',');
    in_order(&csv.expect("measured"), &steps);
    // Save as Text writes them in the table's order too.
    let kept = app.positions_kept(&egui::Context::default()).expect("read");
    let (kind, about) = (guided::Kind::Positions, app.guided_about());
    let text = guided::kept_report_text(&kept, kind, &about, true, None).expect("a report");
    in_order(&text, &steps);
    let by_hand = take("hand", &stops, false);
    let mut app = reopened(&by_hand);
    let _ = std::fs::remove_dir_all(&by_hand);
    let _ = app.free_table(&egui::Context::default()).expect("a table");
    let drawn = draw(&mut app, Pane::PositionsTest);
    assert!(drawn.contains("This Take"), "{drawn}");
    assert!(!drawn.contains("From Average"), "{drawn}");
}

/// A test of ten opened again has its 45° stops in their own places in the
/// table and its exports; and a beat error read from the drop is greyed
/// with the note that leaves it out, as the test showed it.
#[test]
fn an_opened_test_of_ten_keeps_its_stops_and_greys_a_drop_beat_error() {
    let stops = [("DU", 28_800), ("CD", 28_800), ("7H30", 28_800)];
    let dir = take("ten", &stops, true);
    let app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = egui::Context::default();
    let mut t = app.free_table(&ctx).expect("a table");
    let read = |t: &guided::FreeTable| -> Vec<P> {
        let all = guided::opened_readings(t);
        all.iter().map(|r| r.position).collect()
    };
    let ten = guided::List::Ten.order().iter().map(|p| p.core());
    let marked = [P::CH, P::H9, P::H7h30];
    let steps: Vec<P> = ten.filter(|p| marked.contains(p)).collect();
    assert_eq!(steps.len(), 3);
    assert_eq!(read(&t), steps);
    let kept = app.positions_kept(&ctx).expect("read");
    assert_eq!(kept.iter().map(|r| r.position).collect::<Vec<_>>(), steps);
    let marks = app.free_marks(&t);
    let grey = |t: &guided::FreeTable| guided::opened_test_table(t, &marks).beat_error_dimmed;
    assert_eq!(grey(&t), [false; 3]);
    t.six.0[0].measurement.beat_error_source = Some(BeatErrorSource::Drop);
    let shown = guided::opened_test_table(&t, &marks);
    assert_eq!(shown.beat_error_dimmed, [true, false, false]);
    let left_out = |n: &String| n.contains("Dial Up (DU), read from the drop, is left out");
    assert!(shown.notes.iter().any(left_out), "{:?}", shown.notes);
}

/// `dir`'s session file with each of its entries' Settle set, in turn.
fn settle(dir: &Path, each: &[f64]) {
    let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let mut parts = toml.split("settle_s = 0.0");
    let mut out = parts.next().unwrap().to_string();
    for (part, s) in parts.zip(each) {
        out += &format!("settle_s = {s:.1}{part}");
    }
    std::fs::write(dir.join(MANIFEST), out).unwrap();
}

/// A stop that ended in its Settle says so in its row, as This Take does,
/// a 45° one too, whose list is then Ten.
#[test]
fn an_opened_test_says_which_stop_ended_in_its_settle() {
    let stops = [("DU", 28_800), ("CD", 28_800), ("7H30", 28_800)];
    let dir = take("settle", &stops, true);
    settle(&dir, &[0.0, 0.0, 60.0]);
    let mut app = reopened(&dir);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let shown = guided::opened_test_table(&t, &app.free_marks(&t));
    assert_eq!(shown.order, guided::List::Ten.order());
    let drawn = draw(&mut app, Pane::PositionsTest);
    assert!(drawn.contains("Ended in Settle"), "{drawn}");
}

/// The rate a position was heard at instead is asked of its own visits
/// that are read, one after another until one is heard, and of nothing
/// else: not of a visit under 10 s (Dial Down's first, at 18,000), not of
/// the watch between two (at 18,000 too, for longer than both), past a
/// silent one, and for a 45° stop as for the six (Vernon 412 and 415 on
/// #3606).
#[test]
fn a_rate_heard_instead_is_asked_of_each_visit_that_is_read() {
    let stops = [
        ("DD", 18_000),
        ("DU", 28_800),
        ("DD", 0),
        ("CU", 18_000),
        ("CU", 18_000),
        ("CU", 18_000),
        ("DD", 21_600),
        ("7H30", 21_600),
    ];
    let dir = take("visits", &stops, true);
    settle(&dir, &[17.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let app = reopened(&dir);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let notes = guided::opened_test_table(&t, &app.free_marks(&t)).notes;
    let heard = |name: &str, bph: u32| {
        let words = format!("Heard at {bph} bph, not at the test's beat rate");
        assert!(
            notes.iter().any(|n| n.contains(name) && n.contains(&words)),
            "{name}, {bph}: {notes:?}"
        );
    };
    heard("Dial Down (DD)", 21_600);
    heard("(CU, 3H)", 18_000);
    heard("7:30", 21_600);
}

/// A cycled run's table, one entry to `session`, isn't asked for the rate
/// heard instead (#3440; Vernon 415 on #3606). The other watch beats at half
/// the run's rate, which the whole take's read doesn't tell apart (#2905):
/// one it does is named, as in every reading (#3450).
#[test]
fn a_cycled_run_is_not_asked_for_the_rate_heard() {
    use timegrapher_core::power_reserve::cycle::Cycle;
    let stops = [
        ("DU", 28_800),
        ("DU", 28_800),
        ("DD", 14_400),
        ("DD", 14_400),
    ];
    let dir = take("cycled", &stops, false);
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52.0\nlift_known = true\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\nsettle_s = 0.0\n",
    )
    .unwrap();
    let mut t = reserve::finished_run(1);
    let mut c = Cycle::start(&[P::CH, P::CB], 10.0, 40.0, 0.0).unwrap();
    c.turned(48.0, 50.0);
    let mut r = t.results.take().unwrap();
    c.keep(&mut r);
    timegrapher_core::power_reserve::write(&dir, &r).unwrap();
    let app = reopened(&dir);
    assert!(app.reserve_visits().is_some(), "visits");
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let said = format!("{t:?}");
    assert!(t.six.0.len() == 2, "{said}");
    assert!(!said.contains("14400"), "{said}");
}

/// `test` in the position it begins in, Settle 5 s and Each Position 60 s, stopped
/// at `secs` after `marked` was done to it at 15 s, its take saved in
/// `base`: the app as it is after Stop, and where the take is.
fn stopped_and_saved(
    base: &Path,
    mut test: guided::Test,
    secs: usize,
    marked: impl Fn(&mut guided::Test),
) -> (TimegrapherApp, PathBuf) {
    let _ = std::fs::remove_dir_all(base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.change_position(test.position());
    app.bench.session.set_settle_s(5.0);
    app.bench.session.listen();
    let cfg = SynthConfig {
        duration_s: secs as f64,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let info = app.info("test", 48000, 16);
    let mut r = Recorder::start(&base.join("kept"), info).unwrap();
    let began = std::time::SystemTime::now();
    test.tick(0.0);
    for (i, samples) in audio.samples.chunks(48000).enumerate() {
        let at = began + std::time::Duration::from_secs(i as u64 + 1);
        r.write(&timegrapher_core::capture::Block {
            samples: samples.to_vec(),
            at,
        })
        .unwrap();
        let live = app.bench.recording.live.as_mut().unwrap();
        for b in samples.chunks(960) {
            live.push(b);
        }
        if i + 1 == 15 {
            marked(&mut test);
        }
        test.tick((i + 1) as f64);
    }
    r.flush().unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.test.guided = Some(test);
    app.stop_test();
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    (app, saved)
}

/// A Positions Test stopped before its first position was measured, paused
/// first or not, or still settling, opens as it showed after Stop: six
/// empty rows under the words that say why, and nothing to save. Its take
/// still lists Dial Up; a position painted on it is read (#3756).
#[test]
fn a_test_stopped_with_nothing_measured_opens_as_it_stopped() {
    type Then = fn(&mut guided::Test);
    let cases: [(&str, usize, Then); 3] = [
        ("paused", 45, |t| {
            t.pause(12.0);
            t.resume(15.0);
        }),
        ("measuring", 45, |_| {}),
        ("settling", 4, |_| {}),
    ];
    let ctx = egui::Context::default();
    for (case, secs, then) in cases {
        let test = guided::Test::new().timed(5.0, 60.0);
        let base = std::env::temp_dir().join(format!("tg-none-{case}-{}", std::process::id()));
        let (mut app, saved) = stopped_and_saved(&base, test, secs, then);
        let stopped = draw(&mut app, Pane::PositionsTest);
        let mut app = reopened(&saved);
        let opened = draw(&mut app, Pane::PositionsTest);
        let line = "The test was stopped before any position was measured.";
        for (when, drawn) in [("stopped", &stopped), ("opened", &opened)] {
            assert_eq!(drawn.matches(line).count(), 1, "{case}, {when}: {drawn}");
            assert!(drawn.contains("Crown Right"), "{case}, {when}: {drawn}");
        }
        // Under the toolbar, over the notes at the foot.
        let table = |drawn: &str| {
            let (from, to) = (drawn.find(line).unwrap(), drawn.find("(CR, 12H)").unwrap());
            drawn[from..to].to_string()
        };
        assert_eq!(table(&opened), table(&stopped), "{case}");
        assert!(app.positions_kept(&ctx).is_none(), "{case}");
        assert!(app.positions_export(&ctx, ',').is_none(), "{case}");
        let each = app.recorded_lengths(&ctx, guided::Kind::Positions);
        assert_eq!(each, None, "{case}");
        let (m, _) = read_manifest(&saved).unwrap().unwrap();
        assert_eq!(m.recordings[0].position.as_deref(), Some("DU"), "{case}");
        if case == "measuring" {
            app.bench
                .session
                .paint(5.0, 45.0, Position::DialDown, Position::DialUp, 45.0);
            let t = app.free_table(&ctx).expect("a table");
            assert_eq!(t.read, 1, "painted: {t:?}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Dynamic Poise Test stopped the same way opens as it showed after Stop
/// too, and the read its row in Watches and Compare With go by finds no
/// stop (#3762).
#[test]
fn a_poise_test_stopped_with_nothing_measured_opens_as_it_stopped() {
    let base = std::env::temp_dir().join(format!("tg-none-poise-{}", std::process::id()));
    let test = guided::Test::poise().timed(5.0, 60.0);
    let (mut app, saved) = stopped_and_saved(&base, test, 45, |t| {
        t.pause(12.0);
        t.resume(15.0);
    });
    let stopped = draw(&mut app, Pane::DynamicPoise);
    let (m, _) = read_manifest(&saved).unwrap().unwrap();
    assert_eq!(m.recordings[0].position.as_deref(), Some("CD"));
    let settings = library::own_settings(&m).unwrap();
    let row = compare_take::table_of_take(&saved, &m, settings).unwrap();
    assert_eq!(row, guided::FreeTable::default());
    let mut app = reopened(&saved);
    let _ = std::fs::remove_dir_all(&base);
    let opened = draw(&mut app, Pane::DynamicPoise);
    let from = |drawn: &str| {
        let line = drawn.find("The test was stopped before any position was measured.");
        drawn[line.unwrap_or_else(|| panic!("{drawn}"))..].to_string()
    };
    assert_eq!(from(&opened), from(&stopped));
    assert!(app.poise_kept(&egui::Context::default()).is_none());
}
