//! An opened Positions Test's take shows the test's own table, not This
//! Take's: step order, From Average, beat errors from the drop greyed and
//! why a position has no figures (#2348, #2835, #2844).

use super::poise_tests::draw;
use super::tests::{reopened, themed};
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
pub(super) fn take(name: &str, stops: &[(&str, u32)], test: bool) -> PathBuf {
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
    // The charts beside it, in the same order (#3694).
    let up = ["CD", "CL", "CU"];
    let lanes: Vec<&str> = drawn.lines().filter(|l| up.contains(l)).take(3).collect();
    assert_eq!(lanes, up, "{drawn}");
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

/// A test of positions picked, opened again, says under its table why a
/// position has no figures, as it did while on the Bench: one masked to
/// under 10 s, one silent, and a 45° stop masked whole. Those
/// lines come before the stand's notes, and a position with a saved figure
/// has none, not even masked to under 10 s since (#4235).
#[test]
fn an_opened_test_of_picked_positions_says_why_one_has_no_figures() {
    let stops = [("DU", 28_800), ("DD", 28_800), ("CD", 0), ("7H30", 28_800)];
    let dir = take("why", &stops, true);
    let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let toml = (toml.replace("start_s = 25.0", "masked = [[25.0, 45.0]]\nstart_s = 25.0"))
        .replace("start_s = 75.0", "masked = [[75.0, 100.0]]\nstart_s = 75.0");
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    let kept = |(position, rate, masked): (&str, _, &[_])| guided::KeptRow {
        position: position.into(),
        rate_s_per_day: rate,
        masked: masked.to_vec(),
        ..Default::default()
    };
    let rows = [
        ("DU", Some(5.0), &[][..]),
        ("DD", None, &[[25.0, 45.0]]),
        ("CD", None, &[]),
        ("7H30", None, &[[75.0, 100.0]]),
    ];
    let mut positions = rows.map(kept).to_vec();
    positions[1].stand_notes = vec!["DD moved".into()];
    let results = guided::FullWind {
        bph: Some(28_800),
        lift_angle_deg: Some(52.0),
        positions,
        stops: [P::CH, P::CB, P::H9, P::H7h30].map(Into::into).to_vec(),
        ..plan_run::tests::full_wind(0.0)
    };
    std::fs::write(dir.join(guided::RESULTS_FILE), results.to_json()).unwrap();
    let mut app = reopened(&dir);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let saved = app.positions_saved().expect("its own table").clone();
    let notes = guided::saved_test_table(&saved, Some(&t)).notes;
    let short = |s: &str| format!("{s} s measured after settling, 10 s needed");
    let half_hour = guided::Kind::Positions.row_label(P::H7h30);
    let (stand, why) = notes.split_last().unwrap();
    assert_eq!(stand, "DD moved");
    assert_eq!(why[0], format!("Dial Down (DD): {}", short("5")));
    assert_eq!(why.last(), Some(&format!("{half_hour}: {}", short("0"))));
    let silent = &why[1..why.len() - 1];
    let crown_down = |n: &String| n.starts_with("Crown Down (CD, 9H): ");
    assert!(!silent.is_empty(), "{notes:?}");
    assert!(silent.iter().all(crown_down), "{notes:?}");
    let drawn = draw(&mut app, Pane::PositionsTest);
    assert!(drawn.contains(&notes[0]), "{drawn}");
    app.bench.take.masked.push((0.0, 20.0));
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let unread = |r: &(String, f64, guided::FreeCell, _)| r.2 == guided::FreeCell::Short;
    assert!(unread(&t.rows[0]), "{:?}", t.rows[0]);
    assert_eq!(guided::saved_test_table(&saved, Some(&t)).notes, notes);
}

/// What Copy, Save as CSV… and Save as Text… write of the take on show.
fn written(app: &TimegrapherApp) -> [String; 2] {
    let (ctx, kind) = (egui::Context::default(), guided::Kind::Positions);
    let csv = app.positions_export(&ctx, ',').expect("measured");
    let about = app.about_shown(&ctx, kind);
    let text = match app.positions_saved() {
        Some(s) => guided::saved_report_text(s, &about, true, None),
        None => {
            let kept = app.positions_kept(&ctx).expect("read");
            guided::kept_report_text(&kept, kind, &about, true, None).expect("a report")
        }
    };
    // Its lines wrap.
    [csv, text.split_whitespace().collect::<Vec<_>>().join(" ")]
}

/// What an opened test's saved results show under their table is in what is
/// copied and saved, in the position names chosen; a position left with an
/// amplitude and no rate says why too (#4323).
#[test]
fn an_opened_tests_reasons_are_copied_and_saved() {
    let stops = [("DU", 28_800), ("DD", 0), ("CD", 28_800), ("CU", 28_800)];
    let dir = take("copied", &stops, true);
    let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let toml = toml.replace("start_s = 50.0", "masked = [[54.0, 75.0]]\nstart_s = 50.0");
    // 8 s, then 8.5 s: read, with no run for a rate.
    let toml = toml.replace("start_s = 75.0", "masked = [[83.0, 91.5]]\nstart_s = 75.0");
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    let kept = |position: &str, rate, amplitude, masked: &[_]| guided::KeptRow {
        position: position.into(),
        rate_s_per_day: rate,
        amplitude_deg: amplitude,
        masked: masked.to_vec(),
        ..Default::default()
    };
    let results = guided::FullWind {
        bph: Some(28_800),
        lift_angle_deg: Some(52.0),
        positions: vec![
            kept("DU", Some(5.0), Some(280.0), &[]),
            kept("DD", None, None, &[]),
            kept("CD", None, Some(239.0), &[[54.0, 75.0]]),
            kept("CU", None, Some(280.0), &[[83.0, 91.5]]),
        ],
        stops: [P::CH, P::CB, P::H9, P::H3].map(Into::into).to_vec(),
        ..plan_run::tests::full_wind(0.0)
    };
    std::fs::write(dir.join(guided::RESULTS_FILE), results.to_json()).unwrap();
    // Its results are on show while its take is analysed, and wait for it.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(&dir);
    assert!(app.bench.recording.batch.is_some() && app.positions_saved().is_some());
    let waits = "Analysing the saved take: wait for its figures";
    assert_eq!(app.no_export(true), Some(waits));
    let mut app = reopened(&dir);
    let ctx = egui::Context::default();
    let t = app.free_table(&ctx).expect("a table");
    assert_eq!(app.no_export(true), None);
    // Its sound gone, there is nothing to wait for.
    std::fs::remove_file(dir.join("take.wav")).unwrap();
    let mut gone = TimegrapherApp::with_devices(Vec::new(), None);
    gone.start_batch(&dir);
    let started = Instant::now();
    while gone.bench.recording.batch.is_some()
        || gone.free_table_shown(&ctx).is_none() && gone.free_table_reading()
    {
        assert!(started.elapsed().as_secs() < 120, "never read");
        gone.poll();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(gone.no_export(true), None);
    let _ = std::fs::remove_dir_all(&dir);
    let saved = app.positions_saved().expect("its own table").clone();
    let notes = guided::saved_test_notes(&saved, &t);
    let short = "Crown Down (CD, 9H): 4 s measured after settling, 10 s needed";
    assert!(notes.iter().any(|n| n == short), "{notes:?}");
    let pieces = "Crown Up (CU, 3H): beats were heard, but no run of them lasted 10 s \
                  without a mask or a break";
    assert!(notes.iter().any(|n| n == pieces), "{notes:?}");
    assert!(notes
        .iter()
        .any(|n| n.starts_with("Dial Down (DD): No regular beat")));
    let shown = draw(&mut app, Pane::PositionsTest);
    for file in written(&app) {
        for n in &notes {
            assert!(shown.contains(n), "{n}: {shown}");
            assert_eq!(file.matches(n.as_str()).count(), 1, "{n}: {file}");
        }
        assert!(!file.contains("Dial Up (DU): "), "{file}");
    }
    app.position_names = timegrapher_core::position_names::PositionNames::HourDown;
    for file in written(&app) {
        assert!(file.contains("3 Down: 4 s measured"), "{file}");
        assert!(!file.contains("Crown Down"), "{file}");
    }
}

/// An opened take's positions with nothing read are named, with why, in
/// what is copied and saved, as `session` names them in its files: one
/// under 10 s, one masked whole and one that ended in its Settle. A 45°
/// stop is, in a Positions Test's; This Take's files are of the six (#4514).
#[test]
fn an_opened_takes_files_say_which_positions_were_left_out() {
    let stops = [
        ("DU", 28_800),
        ("DD", 28_800),
        ("CD", 28_800),
        ("CU", 28_800),
        ("7H30", 28_800),
    ];
    for test in [true, false] {
        let dir = take("left", &stops, test);
        settle(&dir, &[0.0, 18.0, 0.0, 60.0, 18.0]);
        let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let toml = toml.replace("start_s = 50.0", "masked = [[50.0, 75.0]]\nstart_s = 50.0");
        std::fs::write(dir.join(MANIFEST), toml).unwrap();
        let app = reopened(&dir);
        let _ = app.free_table(&egui::Context::default()).expect("a table");
        let _ = std::fs::remove_dir_all(&dir);
        for file in written(&app) {
            for line in [
                "Dial Down (DD): 7 s measured after settling, 10 s needed",
                "Crown Down (CD, 9H): 0 s measured after settling, 10 s needed",
                "Crown Up (CU, 3H): ended in Settle",
            ] {
                assert_eq!(file.matches(line).count(), 1, "{test}, {line}: {file}");
            }
            let half = format!("{}: 7 s", guided::Kind::Positions.row_label(P::H7h30));
            assert_eq!(file.contains(&half), test, "{file}");
            assert!(!file.contains("Dial Up (DU): "), "{file}");
        }
    }
}

/// This Take says under its table why a row is blank, in the lines its Copy
/// has: a silent position, and one in pieces of 4 s, whose rate alone is
/// blank. A silent 45° stop, which has a row and is not in Copy, has its
/// line too (#4603).
#[test]
fn this_take_says_why_a_row_is_blank_as_its_copy_does() {
    let stops = [("DU", 28_800), ("DD", 0), ("CU", 28_800), ("7H30", 0)];
    let dir = take("blank", &stops, false);
    let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let pieces = "masked = [[54.0, 57.0], [61.0, 64.0], [68.0, 71.0]]\nstart_s = 50.0";
    let toml = toml.replace("start_s = 50.0", pieces);
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    let mut app = reopened(&dir);
    let _ = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let drawn = draw(&mut app, Pane::PositionsTest);
    assert!(drawn.contains("This Take"), "{drawn}");
    let under = |text: &str, name: &str| -> Vec<String> {
        let own = text.lines().filter(|l| l.starts_with(&format!("{name}: ")));
        own.map(String::from).collect()
    };
    let copied = app.positions_export(&egui::Context::default(), '\t');
    let copied = copied.expect("measured");
    for (name, why) in [
        ("Dial Down (DD)", "No regular beat found"),
        ("Crown Up (CU, 3H)", "no run of them lasted"),
    ] {
        let lines = under(&drawn, name);
        assert!(lines.iter().any(|l| l.contains(why)), "{name}: {drawn}");
        assert_eq!(lines, under(&copied, name), "{copied}");
    }
    assert!(under(&drawn, "Dial Up (DU)").is_empty(), "{drawn}");
    let half = guided::Kind::Positions.row_label(P::H7h30);
    let lines = under(&drawn, &half);
    assert!(
        lines.iter().any(|l| l.contains("No regular beat found")),
        "{drawn}"
    );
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
/// #3606). A watch at half the test's rate is named no rate: one side alone
/// gives the same beats (Crown Down, #4472).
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
        ("CD", 14_400),
    ];
    let dir = take("visits", &stops, true);
    settle(&dir, &[17.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let app = reopened(&dir);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let notes = guided::opened_test_table(&t, &app.free_marks(&t)).notes;
    let says = |name: &str, words: &str| {
        assert!(
            notes.iter().any(|n| n.contains(name) && n.contains(words)),
            "{name}, {words}: {notes:?}"
        );
    };
    let heard = |name: &str, bph: u32| {
        says(
            name,
            &format!("Heard at {bph} bph, not at the test's beat rate"),
        );
    };
    heard("Dial Down (DD)", 21_600);
    heard("(CU, 3H)", 18_000);
    heard("7:30", 21_600);
    says("Crown Down (CD", "Only every second beat heard");
}

/// A test whose last stop holds only another watch says that watch's rate
/// at the take's end, on the cards, the Tick Tock Profile and the strip's
/// note, and with the strip dragged as far as it goes: with a settle, with
/// silence before that watch, or neither, and with the test's own watch in
/// the settle and up to 10 s after it (Walter 297 on #3758). With nothing
/// heard there, or the test's own watch for longer, before the other or
/// after it, the cards give the last figures, as before; moved back into
/// the stop before, they read it (#3723).
#[test]
fn a_test_ending_on_another_watch_names_its_rate_on_the_cards() {
    let heard = Some("21600 bph Heard");
    for (last, settle_s, says) in [
        (&[21_600][..], 0.0, heard),
        (&[21_600], 10.0, heard),
        (&[0, 21_600], 0.0, heard),
        (&[0], 0.0, None),
        (&[21_600, 28_800], 0.0, None),
        (&[28_800, 21_600], 25.0, heard),
        (&[28_800, 21_600], 21.0, heard),
        (&[28_800, 21_600], 5.0, None),
    ] {
        let mut stops = vec![("DU", 21_600), ("DD", 28_800), ("DD", 28_800)];
        stops.extend(last.iter().map(|&bph| ("CD", bph)));
        let dir = take("ends", &stops, true);
        // The last stop is one entry, whatever is heard in it.
        let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let n = toml.match_indices("\n[[recording]]").nth(4);
        let one = &toml[..n.map_or(toml.len(), |n| n.0)];
        let end = format!("end_s = {:.1}", stops.len() as f64 * EACH_S);
        std::fs::write(dir.join(MANIFEST), one.replace("end_s = 100.0", &end)).unwrap();
        settle(&dir, &[0.0, 0.0, 0.0, settle_s]);
        let mut app = reopened(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let what = format!("{last:?} bph, settle {settle_s} s");
        let words = |app: &TimegrapherApp| app.cards_state(app.card_reading()).2.map(|w| w.0);
        let says = says.map(str::to_string);
        assert_eq!(words(&app), says, "{what}");
        let r = app.card_reading().expect("a reading");
        assert_eq!(r.rate_s_per_day.is_some(), says.is_none(), "{what}");
        assert_eq!(r.amplitude_deg.is_some(), says.is_none(), "{what}");
        let end = app.strip_end_s();
        assert_eq!(app.profiles_at(end).wait, says, "{what}, the profile");
        let note = app.strip_note_shown(false, &[], false, end);
        let named = note.is_some_and(|n| n.contains("21600 bph Heard"));
        assert_eq!(named, says.is_some(), "{what}, the strip");
        app.bench.panes_view.strip_end = Some(200.0);
        assert_eq!(words(&app), says, "{what}, dragged on");
        app.bench.panes_view.strip_end = Some(70.0);
        assert_eq!(words(&app), None, "{what}, moved back");
        assert!(app.card_reading().and_then(|r| r.rate_s_per_day).is_some());
    }
}

/// A stop heard in part at another rate says under the table how much of
/// it was left out, and its figures are the other part's (#3723).
#[test]
fn a_stop_partly_another_watchs_says_what_was_left_out() {
    let stops = [
        ("DU", 28_800),
        ("DU", 28_800),
        ("DD", 21_600),
        ("DD", 28_800),
    ];
    let dir = take("part", &stops, true);
    let app = reopened(&dir);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    let dd = t.six.0.iter().find(|r| r.position == P::CB).expect("read");
    assert!(dd.measurement.rate_s_per_day.is_some());
    let notes = guided::opened_test_table(&t, &app.free_marks(&t)).notes;
    let note = "Dial Down (DD): 25 s heard at 21600 bph left out";
    assert!(notes.iter().any(|n| n == note), "{notes:?}");
    assert!(!notes.iter().any(|n| n.contains("Dial Up")), "{notes:?}");
}

/// Two stops, Dial Up to 75 s and Dial Down after it with a settle of
/// 10 s, whatever is heard in them: `heard` for 25 s each. The notes under
/// its table.
fn notes_of_two_stops(heard: &[u32]) -> Vec<String> {
    let stops: Vec<_> = heard.iter().map(|&bph| ("DU", bph)).collect();
    let dir = take("two-stops", &stops, true);
    let entry = |code: &str, from: f64, to: f64, settle: f64| {
        format!(
            "\n[[recording]]\nfile = \"take.wav\"\nposition = \"{code}\"\n\
             start_s = {from:.1}\nend_s = {to:.1}\nsettle_s = {settle:.1}\n"
        )
    };
    let toml = String::from("bph = 28800\nlift = 52.0\nlift_known = true\n")
        + &entry("DU", 0.0, 75.0, 0.0)
        + &entry("DD", 75.0, heard.len() as f64 * EACH_S, 10.0);
    std::fs::write(dir.join(MANIFEST), toml).unwrap();
    let app = reopened(&dir);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let _ = std::fs::remove_dir_all(&dir);
    guided::opened_test_table(&t, &app.free_marks(&t)).notes
}

/// Each position says the seconds the other watch was heard inside its own
/// measured part: not the other position's, nor those in its settle (Norm
/// 263 on #3758), and two parts at one rate in one position added together
/// (Vernon 407 there), each from its first beat to its last.
#[test]
fn a_watch_heard_over_two_stops_counts_in_each_its_own_part() {
    let (own, other) = (28_800, 21_600);
    for (heard, du, dd) in [
        (&[own, own, other, other, own][..], 25, 15),
        (&[own, own, other, own, other, own, other], 25, 49),
    ] {
        let notes = notes_of_two_stops(heard);
        for (stop, s) in [("Dial Up (DU)", du), ("Dial Down (DD)", dd)] {
            let note = format!("{stop}: {s} s heard at 21600 bph left out");
            assert!(notes.contains(&note), "{note}: {notes:?}");
        }
    }
}

/// Beats found in the last stop at the take's own rate that aren't good
/// ones, as in noise before the other watch, are none of its own: it still
/// names the other watch (Vernon 407 on #3758).
#[test]
fn a_last_stops_poor_beats_are_not_its_own_watch() {
    use timegrapher_core::beats::Beat;
    let stops = [("DU", 28_800), ("DD", 28_800), ("CD", 0), ("CD", 21_600)];
    let dir = take("poor", &stops, true);
    let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let n = toml.match_indices("\n[[recording]]").nth(3).unwrap().0;
    let one = toml[..n].replace("end_s = 75.0", "end_s = 100.0");
    std::fs::write(dir.join(MANIFEST), one).unwrap();
    let mut app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    let live = app.bench.recording.live.as_ref().expect("read");
    let mut log = crate::steady::log_of(live).expect("a log");
    let cfg = live.config().clone();
    log.beats.retain(|b| b.time < 50.0);
    for quality in [0.0, 1.0] {
        let mut log = log.clone();
        log.beats.extend((0..160).map(|i| Beat {
            index: 400 + i,
            time: 52.0 + i as f64 * 0.125,
            quality,
        }));
        let live = timegrapher_core::live::LiveAnalyzer::from_log(log, cfg.clone());
        app.bench.recording.live = Some(live);
        let words = app.cards_state(app.card_reading()).2.map(|w| w.0);
        let named = words.as_deref() == Some("21600 bph Heard");
        assert_eq!(named, quality == 0.0, "{quality}: {words:?}");
    }
}

/// A take just stopped, with a minute of sound lost before its last stop,
/// names the other watch in that stop, though the session's time then runs
/// ahead of the sound's. While listening the cards give the newest moment
/// (Vernon 407 on #3758).
#[test]
fn a_take_stopped_after_lost_sound_names_the_watch_in_its_last_stop() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::recorder::Recorder;
    let base = std::env::temp_dir().join(format!("tg-lost-other-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "lost".into());
    app.bench.session.listen();
    app.bench.session.set_settle_s(0.0);
    let info = app.info("lost", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let mut at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(3);
    let mut hear = |app: &mut TimegrapherApp, bph: u32, duration_s: f64| {
        let cfg = SynthConfig {
            duration_s,
            bph,
            ..Default::default()
        };
        for samples in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(960) {
            let samples = samples.to_vec();
            tx.send(Event::Audio(Block { samples, at })).unwrap();
            at += std::time::Duration::from_millis(20);
        }
        at += std::time::Duration::from_secs(60);
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    };
    hear(&mut app, 28_800, 40.0);
    hear(&mut app, 28_800, 20.0);
    app.change_position(Position::DialDown);
    hear(&mut app, 21_600, 30.0);
    let words = |app: &TimegrapherApp| app.cards_state(app.card_reading()).2.map(|w| w.0);
    let newest = app.cards_state(app.reading()).2.map(|w| w.0);
    assert_eq!(words(&app), newest, "listening");
    app.stop();
    let t = std::time::Instant::now();
    while app.stopped_take().is_none() {
        app.poll_stop_read();
        assert!(t.elapsed().as_secs() < 120, "the Stop read is under way");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let from = app.current_spans().last().expect("a stop").0;
    let sound = app.bench.session.audio_of(from).expect("a recorder");
    assert!(from > sound + 50.0, "{from} s, {sound} s of sound");
    assert_eq!(words(&app).as_deref(), Some("21600 bph Heard"));
    let _ = std::fs::remove_dir_all(&base);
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
    test: guided::Test,
    secs: usize,
    marked: impl Fn(&mut guided::Test),
) -> (TimegrapherApp, PathBuf) {
    let sound = SynthConfig::default();
    stopped_in(base, (test, 5.0), (secs, sound), marked)
}

/// [`stopped_and_saved`] with its settle, seconds, and the watch's sound.
fn stopped_in(
    base: &Path,
    (mut test, settle): (guided::Test, f64),
    (secs, sound): (usize, SynthConfig),
    marked: impl Fn(&mut guided::Test),
) -> (TimegrapherApp, PathBuf) {
    let _ = std::fs::remove_dir_all(base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.change_position(test.position());
    app.bench.session.set_settle_s(settle);
    app.bench.session.listen();
    let cfg = SynthConfig {
        duration_s: secs as f64,
        ..sound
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
        app.bench.recording.live.as_mut().unwrap().push(samples);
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

/// A Positions Test, 5 s and 20 s in each position, moved from Dial Down
/// to Crown Down 3 s after that was measured. Stopped while Crown Down
/// settles, it opens as it was after Stop: Crown Down, its figures from
/// before the move, not "Settling, 1 s"; a position painted there since is
/// shown instead (#4406); so too where the file holds a last moment the
/// test hadn't heard at Stop. Stopped part way through measuring Crown Down, of
/// which nothing is kept, it opens on Dial Down, whose figures it shows.
#[test]
fn a_test_stopped_while_a_position_settles_opens_as_it_stopped() {
    for (length_s, unheard, here, moved) in [
        (56_u32, 0, Position::CrownDown, Some(53.0)),
        (56, 19200, Position::CrownDown, Some(53.0)),
        (62, 0, Position::DialDown, None),
        (62, 19200, Position::DialDown, None),
    ] {
        let id = std::process::id();
        let name = format!("otg-in-settle-{length_s}-{unheard}-{id}");
        let base = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.take.bph = Some(28800);
        app.reset_session(48000, "test".into());
        app.change_position(Position::DialUp);
        app.bench.session.set_settle_s(5.0);
        app.bench.session.listen();
        let info = app.info("test", 48000, 16);
        app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
        let mut test = guided::Test::new().timed(5.0, 20.0);
        test.tick(0.0);
        app.bench.test.guided = Some(test);
        let cfg = SynthConfig {
            duration_s: f64::from(length_s),
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |t| if t < 25.0 { 0.0 } else { 40.0 });
        let began = std::time::SystemTime::now();
        for (s, samples) in (1..).zip(audio.samples.chunks(48000)) {
            let block = timegrapher_core::capture::Block {
                samples: samples.to_vec(),
                at: began + std::time::Duration::from_secs(s),
            };
            let recorder = app.bench.session.recorder.as_mut().unwrap();
            recorder.write(&block).unwrap();
            // The last moment is in the file before the window hears it.
            let heard = samples.len() - if s == u64::from(length_s) { unheard } else { 0 };
            let live = app.bench.recording.live.as_mut().unwrap();
            live.push(&samples[..heard]);
            app.bench.test.guided.as_mut().unwrap().tick(s as f64);
            if s == 25 || s == 53 {
                app.apply_guided_action(guided::Action::Next, s as f64);
            }
        }
        // Stop reads everything heard where a microphone is open; here
        // none is.
        let live = app.bench.recording.live.as_mut().unwrap();
        live.read_as_file_now();
        app.stop_test();
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
        let says = |app: &TimegrapherApp| {
            let r = app.card_reading();
            let rate = r.as_ref().and_then(|r| r.rate_s_per_day);
            let waits = app.waiting(r.as_ref()).map(|w| w.0);
            let rate = rate.map(|r| r.round());
            (app.shown_position(), app.stopped_in_settle(), rate, waits)
        };
        let want = (here, moved, Some(45.0), None);
        if moved.is_some() {
            assert_eq!(says(&app), want, "after Stop");
        }
        let mut app = reopened(&saved);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(says(&app), want, "opened, {length_s} s");
        // Moved back, the strip's edge is no longer at that move.
        let ctx = themed();
        for (edge, says_so) in [(None, moved.is_some()), (Some(45.0), false)] {
            app.bench.panes_view.strip_end = edge;
            let drawn = super::readouts_tests::cards_text(&app, &ctx).replace('\n', " ");
            assert_eq!(
                drawn.contains("Before the Settle"),
                says_so,
                "{edge:?}: {drawn}"
            );
        }
        let now = app.bench.take.position;
        let end = f64::from(length_s);
        app.bench
            .session
            .paint(53.0, end, Position::CrownLeft, now, end);
        assert_eq!(app.shown_position(), Position::CrownLeft, "painted");
    }
}

/// One stopped in its first position's settle, with nothing read before
/// it, says so on the cards after Stop and opened alike, not that no
/// beats were heard or that it settles still (#4406).
#[test]
fn a_test_stopped_in_its_first_settle_says_so_on_the_cards() {
    let base = std::env::temp_dir().join(format!("otg-first-settle-{}", std::process::id()));
    let test = guided::Test::new().timed(20.0, 60.0);
    let sound = SynthConfig::default();
    let (stopped, saved) = stopped_in(&base, (test, 20.0), (14, sound), |_| {});
    let opened = reopened(&saved);
    let _ = std::fs::remove_dir_all(&base);
    for app in [stopped, opened] {
        let says = app.waiting(app.card_reading().as_ref()).map(|w| w.0);
        assert_eq!(says.as_deref(), Some("Ended in Settle"));
    }
}

/// Listen after a test stopped in its first settle carries the same take
/// on: opened, only the test's own settling is one, and what was heard
/// since is read as after Stop (Norm 262 on #4415).
#[test]
fn a_take_carried_on_after_its_test_reads_what_came_since() {
    let base = std::env::temp_dir().join(format!("otg-carried-on-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.change_position(Position::DialUp);
    app.bench.session.set_settle_s(20.0);
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
    let mut test = guided::Test::new().timed(20.0, 60.0);
    test.tick(0.0);
    app.bench.test.guided = Some(test);
    let cfg = SynthConfig {
        duration_s: 74.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let began = std::time::SystemTime::now();
    for (s, samples) in (1..).zip(audio.samples.chunks(48000)) {
        let block = timegrapher_core::capture::Block {
            samples: samples.to_vec(),
            at: began + std::time::Duration::from_secs(s),
        };
        let recorder = app.bench.session.recorder.as_mut().unwrap();
        recorder.write(&block).unwrap();
        app.bench.recording.live.as_mut().unwrap().push(samples);
        if s < 14 {
            app.bench.test.guided.as_mut().unwrap().tick(s as f64);
        } else if s == 14 {
            app.stop_test();
            app.bench.session.listen();
        }
    }
    app.stop();
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    let opened = reopened(&saved);
    let _ = std::fs::remove_dir_all(&base);
    for (when, app) in [("after Stop", app), ("opened", opened)] {
        let settling = (app.bench.test.guided_unused.iter()).map(|u| (u.0, u.1));
        assert_eq!(settling.collect::<Vec<_>>(), [(0.0, 14.0)], "{when}");
        let r = app.card_reading().expect(when);
        let rate = r.rate_s_per_day.map(f64::round);
        assert_eq!(rate, Some(5.0), "{when}");
        assert_eq!(app.waiting(Some(&r)).map(|w| w.0), None, "{when}");
    }
}

/// An opened test's files are named by its take, whose name starts with
/// when it began, not by when they are saved (#3908).
#[test]
fn an_opened_tests_files_are_named_by_its_take() {
    let base = std::env::temp_dir().join(format!("otg-named-{}", std::process::id()));
    let test = guided::Test::new().timed(5.0, 10.0);
    let (_, saved) = stopped_and_saved(&base, test, 20, |_| {});
    let app = reopened(&saved);
    let _ = std::fs::remove_dir_all(&base);
    let name = app.test_take_name(guided::Kind::Positions);
    assert_eq!(name.as_deref(), saved.file_name().and_then(|n| n.to_str()));
}

/// Click an actual toolbar or menu hit target over three frames.
fn click_positions_control(run: &impl Fn(Vec<egui::Event>) -> egui::FullOutput, pos: egui::Pos2) {
    run(vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        run(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }
}

/// Save as CSV… and Save as Text… on an opened Positions Test offer the
/// name with when its take began (#3908).
#[test]
fn an_opened_tests_save_buttons_offer_its_takes_name() {
    let base = std::env::temp_dir().join(format!("otg-offered-{}", std::process::id()));
    let test = guided::Test::new().timed(5.0, 10.0);
    let (_, saved) = stopped_and_saved(&base, test, 20, |_| {});
    let take = saved.with_file_name("2026-01-02 03.04 Dial Up");
    // As the app renames: Windows may hold files just written for a moment.
    timegrapher_core::recorder::rename_settled(&saved, &take).unwrap();
    let chosen = base.join(".").join("export.json");
    let app = reopened(&take);
    // Read before it is drawn: the window reads it in the background.
    app.free_table(&egui::Context::default()).expect("a table");
    let app = std::sync::Mutex::new(app);
    let ctx = super::tests::themed();
    let run = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 820.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut app = app.lock().unwrap();
                app.pane_tools(ui, Pane::PositionsTest);
                app.positions_pane(ui);
            });
        })
    };
    for (button, ext) in [
        ("Save as CSV…", "csv"),
        ("Save as Text…", "txt"),
        ("Save as JSON…", "json"),
    ] {
        run(vec![]);
        run(vec![]);
        let tools = theme::tools_drawn_at(&ctx);
        let at = tools.iter().find(|(k, _)| k.ends_with("/Save Results"));
        click_positions_control(&run, at.expect("Save Results").1.center());
        run(vec![]);
        let menu = run(vec![]);
        let pos = menu
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == button => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {button} in Save Results"));
        click_positions_control(&run, pos);
        let mut offered = String::new();
        assert!(crate::pick::answer(&app, |dialog, _| {
            offered = format!("{dialog:?}");
            if ext == "json" {
                vec![chosen.clone()]
            } else {
                Vec::new()
            }
        }));
        let name = format!("Positions Test 2026-01-02 03.04.{ext}");
        assert!(offered.contains(&name), "{offered}");
    }
    {
        let mut app = app.lock().unwrap();
        assert!(app.bench.keeping.positions_json.is_some());
        assert_eq!(app.written(), Some((closing::Written::Json, None)));
        assert!(app.repaint_every().is_some());
        assert_eq!(
            app.no_positions_json_export(true),
            Some("Reading the saved take to save JSON…")
        );
        let began = std::time::Instant::now();
        while app.bench.keeping.positions_json.is_some() && began.elapsed().as_secs() < 60 {
            app.poll_positions_json();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.bench.keeping.positions_json.is_none());
        let document: serde_json::Value =
            serde_json::from_slice(&std::fs::read(base.join("export.json")).unwrap()).unwrap();
        assert!(document["readings"].is_array());
        assert_eq!(
            app.message_here(),
            Some((
                format!("Saved the Positions Test as JSON to {}", chosen.display()),
                false
            ))
        );
        assert_eq!(app.no_positions_json_export(true), None);
        app.bench.take.opened_masks = Some(Vec::new());
        app.bench.take.masked.push((0.0, 1.0));
        assert_eq!(
            app.no_positions_json_export(true),
            Some("Save the changes to the take first: JSON is written from the saved take")
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// An opened Dynamic Poise Test's Each Position is its take's own, as
/// words, not the time the app has for the next test (#3905).
#[test]
fn an_opened_poise_tests_each_position_is_its_own() {
    let base = std::env::temp_dir().join(format!("otg-poise-each-{}", std::process::id()));
    let test = guided::Test::poise().timed(5.0, 60.0);
    let (_, saved) = stopped_and_saved(&base, test, 70, |_| {});
    let mut app = reopened(&saved);
    let _ = std::fs::remove_dir_all(&base);
    app.bench.test.guided_measure_s = 90.0;
    // Read before it is drawn: the window reads it in the background.
    app.free_table(&egui::Context::default()).expect("a table");
    let drawn = draw(&mut app, Pane::DynamicPoise);
    let shown = |of: &str| {
        let mut lines = drawn.lines().skip_while(|l| *l != of);
        lines
            .nth(1)
            .unwrap_or_else(|| panic!("{drawn}"))
            .to_string()
    };
    assert_eq!([shown("Settle"), shown("Each Position")], ["5 s", "1 min"]);
}

/// An opened test's Settle is its own, as words with no field to change
/// it: a new one would cut into what the test measured, and Save would
/// keep that. A test's take that kept no marks has a dash; the same sound
/// marked by hand keeps the field, at the settling it was read with, not
/// the app's 20 s, until another is set (#2263).
#[test]
fn an_opened_tests_settle_is_its_own_and_not_changed() {
    use timegrapher_core::test_marks::{Mark, Marked, Test, TestMarks, FILE};
    let stops = [("DU", 28_800), ("DD", 28_800), ("CD", 28_800)];
    let settle_shown = |app: &mut TimegrapherApp| {
        let drawn = draw(app, Pane::PositionsTest);
        let mut lines = drawn.lines().skip_while(|l| *l != "Settle");
        lines.nth(1).expect("the Settle").to_string()
    };
    for (name, test, marked, shown) in [
        ("own", true, true, "8 to 10 s"),
        // Known for a test's by its marks alone.
        ("marks", false, true, "8 to 10 s"),
        ("unmarked", true, false, "—"),
        ("plain", false, false, "10 s"),
    ] {
        let dir = take(name, &stops, test);
        settle(&dir, &[10.0, 10.0, 8.0]);
        if marked {
            let mark = |start_s, end_s, mark| Marked {
                start_s,
                end_s,
                mark,
            };
            let marks = vec![
                mark(0.0, 10.0, Mark::Settling),
                mark(25.0, 35.0, Mark::Settling),
                // Held a little before it was measured.
                mark(35.0, 37.0, Mark::NotUsed),
                mark(50.0, 58.0, Mark::Settling),
            ];
            let measured = vec![(10.0, 25.0), (37.0, 50.0), (58.0, 75.0)];
            let m = TestMarks::new(Test::Positions, marks, measured);
            std::fs::write(dir.join(FILE), m.to_json()).unwrap();
        }
        let mut app = reopened(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(app.recorded_settle().is_some(), test || marked, "{name}");
        assert_eq!(settle_shown(&mut app), shown, "{name}");
        assert!(!app.marks_unsaved(), "{name}: opened, not changed");
        assert_eq!(app.bench.session.settle_len(), guided::SETTLE_S, "{name}");
        if name == "plain" {
            app.bench.session.resettle(12.0);
            assert_eq!(settle_shown(&mut app), "12 s", "set again");
        }
    }
}

/// With the app's Settle at 15 s for the next test, a plain take settled
/// for 10 s says 10 s in the Positions Test's Info panel, in the cards'
/// words while it settles and in the Current Position card's hover. A
/// test's table has no Duration, whether opened and read again, as saved
/// or running, so its Info panel has no line on it (#4369).
#[test]
fn an_opened_take_never_gives_the_next_tests_settle() {
    let stops = [("DU", 28_800), ("DD", 28_800)];
    let results = guided::FullWind {
        bph: Some(28_800),
        lift_angle_deg: Some(52.0),
        stops: [P::CH, P::CB].map(Into::into).to_vec(),
        ..plan_run::tests::full_wind(0.0)
    };
    for (name, test, saved) in [
        ("info-plain", false, None),
        ("info-test", true, None),
        ("info-saved", true, Some(results.to_json())),
    ] {
        let dir = take(name, &stops, test);
        settle(&dir, &[0.0, 10.0]);
        if let Some(json) = &saved {
            std::fs::write(dir.join(guided::RESULTS_FILE), json).unwrap();
        }
        let mut app = reopened(&dir);
        app.bench.session.set_settle_s(15.0);
        app.bench.panes_view.positions_info = true;
        let _ = app.free_table(&egui::Context::default()).expect("a table");
        let drawn = draw(&mut app, Pane::PositionsTest);
        assert_eq!(app.positions_saved().is_some(), saved.is_some(), "{name}");
        assert!(drawn.contains("once it has 10 s."), "{name}: {drawn}");
        let line = "Duration leaves out the first 10 s after";
        assert_eq!(drawn.contains(line), !test, "{name}: {drawn}");
        assert_eq!(drawn.contains("Duration leaves"), !test, "{name}: {drawn}");
        app.bench.panes_view.strip_end = Some(30.0);
        let (title, text) = app.waiting(app.card_reading().as_ref()).expect("settling");
        assert_eq!(title, "Settling, 5 s", "{name}");
        assert!(text.contains("For the first 10 seconds"), "{name}: {text}");
        let card = app.settle_note();
        assert!(card.contains("settles for 10 s (Settle"), "{name}: {card}");
        app.bench.test.guided = Some(guided::Test::of_positions(&[P::CH]));
        let drawn = draw(&mut app, Pane::PositionsTest);
        assert!(!drawn.contains("Duration leaves"), "{name}: {drawn}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// On an opened test turned by hand, whose session's settlings hold the
/// wait before each Start too, the cards' words, the Current Position
/// card's hover and a stop that ended in its Settle give the test's own
/// 10 s, as its toolbar does, not the 14 s with the wait (#4369).
#[test]
fn an_opened_tests_settle_leaves_out_the_wait_before_start() {
    use timegrapher_core::test_marks::{Mark, Marked, Test, TestMarks, FILE};
    let stops = ["DU", "DD", "CD"].map(|p| (p, 28_800));
    let dir = take("waited", &stops, true);
    settle(&dir, &[10.0, 14.0, 14.0]);
    let mark = |start_s, end_s, mark| Marked {
        start_s,
        end_s,
        mark,
    };
    let marks = vec![
        mark(0.0, 10.0, Mark::Settling),
        mark(25.0, 29.0, Mark::NotUsed),
        mark(29.0, 39.0, Mark::Settling),
        mark(50.0, 54.0, Mark::NotUsed),
        mark(54.0, 64.0, Mark::Settling),
    ];
    let measured = vec![(10.0, 25.0), (39.0, 50.0), (64.0, 75.0)];
    let m = TestMarks::new(Test::Positions, marks, measured);
    std::fs::write(dir.join(FILE), m.to_json()).unwrap();
    let mut app = reopened(&dir);
    app.bench.session.set_settle_s(15.0);
    assert_eq!(app.bench.session.settle_read(), 14.0, "with the wait");
    assert_eq!(app.recorded_settle().as_deref(), Some("10 s"));
    let card = app.settle_note();
    assert!(card.contains("settles for 10 s (Settle"), "{card}");
    app.bench.panes_view.strip_end = Some(33.0);
    let (_, text) = app.waiting(app.card_reading().as_ref()).expect("settling");
    assert!(text.contains("For the first 10 seconds"), "{text}");
    let t = app.free_table(&egui::Context::default()).expect("a table");
    assert_eq!(app.free_marks(&t).settle_s, 10.0);
    // On the Bench, a test's Settle is the one set.
    app.bench.test.guided = Some(guided::Test::of_positions(&[P::CH]));
    app.bench.session.resettle(15.0);
    assert_eq!(app.settle_shown(), 15.0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An opened Dynamic Poise Test, turned by hand, shows as This Take on the
/// Positions Test pane: its Info line and the row that ended in its Settle
/// give the test's 10 s too, to the second, not the 14 s with the wait
/// before each Start (#4369).
#[test]
fn an_opened_poise_tests_settle_leaves_out_the_wait_in_this_take() {
    use timegrapher_core::test_marks::{Mark, Marked, Test, TestMarks, FILE};
    let stops = ["CD", "CL", "CU", "CR"].map(|p| (p, 28_800));
    let dir = take("poise-waited", &stops, false);
    settle(&dir, &[10.0, 14.4, 14.4, 25.0]);
    let marks = [
        (0.0, 10.0, Mark::Settling),
        (25.0, 29.0, Mark::NotUsed),
        (29.0, 39.4, Mark::Settling),
        (50.0, 54.0, Mark::NotUsed),
        (54.0, 64.4, Mark::Settling),
        // Ended before its Settle ran out.
        (75.0, 94.0, Mark::NotUsed),
        (94.0, 100.0, Mark::Settling),
    ]
    .map(|(start_s, end_s, mark)| Marked {
        start_s,
        end_s,
        mark,
    });
    let measured = vec![(10.0, 25.0), (39.4, 50.0), (64.4, 75.0)];
    let m = TestMarks::new(Test::DynamicPoise, marks.to_vec(), measured);
    std::fs::write(dir.join(FILE), m.to_json()).unwrap();
    let mut app = reopened(&dir);
    app.bench.session.set_settle_s(15.0);
    app.bench.panes_view.positions_info = true;
    assert_eq!(app.bench.session.settle_read().round(), 14.0, "with it");
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let ended: Vec<f64> = (t.rows.iter())
        .filter_map(|r| match r.2 {
            guided::FreeCell::EndedInSettle(_, _, settle_s) => Some(settle_s),
            _ => None,
        })
        .collect();
    assert_eq!(ended, [10.0]);
    let drawn = draw(&mut app, Pane::PositionsTest);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(drawn.contains("This Take"), "{drawn}");
    assert!(drawn.contains("leaves out the first 10 s after"), "{drawn}");
}

/// A change of position dragged on an opened test's take takes the test's own
/// marks with it, at once and opened again: what the open take leaves out is
/// what its session file leaves out, and nothing now read is shown as Not
/// Used. The file the test wrote stays, so dragged back it is all as the
/// test ran (#4326).
#[test]
fn a_dragged_change_takes_the_tests_marks_with_it() {
    use guided::{NOT_USED, SETTLING};
    use timegrapher_core::test_marks::{Mark, Marked, Test, TestMarks, FILE};
    let stops = [("DU", 28_800), ("DD", 28_800), ("CD", 28_800)];
    let dir = take("dragged-marks", &stops, true);
    settle(&dir, &[10.0, 10.0, 8.0]);
    let marks = [
        (0.0, 10.0, Mark::Settling),
        (25.0, 28.0, Mark::NotUsed),
        (28.0, 35.0, Mark::Settling),
        (50.0, 52.0, Mark::NotUsed),
        (52.0, 58.0, Mark::Settling),
    ]
    .map(|(start_s, end_s, mark)| Marked {
        start_s,
        end_s,
        mark,
    });
    let measured = vec![(10.0, 25.0), (35.0, 50.0), (58.0, 75.0)];
    let ran = TestMarks::new(Test::Positions, marks.to_vec(), measured).to_json();
    std::fs::write(dir.join(FILE), &ran).unwrap();
    let shown = |app: &TimegrapherApp| {
        let test = &app.bench.test;
        (
            app.strip_settles(),
            test.guided_measured.clone(),
            app.engine_masked(),
        )
    };
    let as_ran = (
        vec![
            (0.0, 10.0, SETTLING),
            (25.0, 28.0, NOT_USED),
            (28.0, 35.0, SETTLING),
            (50.0, 52.0, NOT_USED),
            (52.0, 58.0, SETTLING),
        ],
        vec![(10.0, 25.0), (35.0, 50.0), (58.0, 75.0)],
        vec![(0.0, 10.0), (25.0, 35.0), (50.0, 58.0)],
    );
    let dragged = (
        vec![
            (0.0, 10.0, SETTLING),
            (31.0, 34.0, NOT_USED),
            (34.0, 41.0, SETTLING),
            (50.0, 52.0, NOT_USED),
            (52.0, 58.0, SETTLING),
        ],
        vec![(10.0, 31.0), (41.0, 50.0), (58.0, 75.0)],
        vec![(0.0, 10.0), (31.0, 41.0), (50.0, 58.0)],
    );
    let mut app = reopened(&dir);
    assert_eq!(shown(&app), as_ran, "opened");
    app.move_position_change(25.0, 31.0);
    assert_eq!(shown(&app), dragged, "at once");
    app.save_marks();
    let mut app = reopened(&dir);
    assert_eq!(shown(&app), dragged, "opened again");
    assert!(!app.marks_unsaved(), "opened, not changed");
    app.move_position_change(31.0, 25.0);
    assert_eq!(shown(&app), as_ran, "dragged back");
    app.save_marks();
    let mut app = reopened(&dir);
    assert_eq!(shown(&app), as_ran, "and opened again");
    // Into the settling before it, which it cuts, as the session has it.
    app.move_position_change(50.0, 32.0);
    let cut = [
        (0.0, 10.0, SETTLING),
        (25.0, 28.0, NOT_USED),
        (28.0, 32.0, SETTLING),
        (32.0, 34.0, NOT_USED),
        (34.0, 40.0, SETTLING),
    ];
    assert_eq!(app.strip_settles(), cut);
    assert_eq!(app.engine_masked(), [(0.0, 10.0), (25.0, 40.0)]);
    // Saved and dragged back, that settling stays 7 s long, and the sound
    // after it is read.
    app.save_marks();
    let mut app = reopened(&dir);
    assert_eq!(app.strip_settles(), cut, "cut, opened again");
    app.move_position_change(32.0, 50.0);
    let read = [(0.0, 10.0), (25.0, 32.0), (50.0, 58.0)];
    assert_eq!(app.engine_masked(), read, "cut for good");
    app.save_marks();
    let mut app = reopened(&dir);
    assert_eq!(app.engine_masked(), read);
    assert_eq!(app.bench.test.guided_measured[1], (32.0, 50.0));
    // A stand's turn, masked, stays left out where it was.
    app.set_masked(vec![(25.0, 28.0)]);
    app.move_position_change(25.0, 30.0);
    let turned = [(0.0, 10.0), (25.0, 28.0), (30.0, 37.0), (50.0, 58.0)];
    assert_eq!(app.engine_masked(), turned);
    let kept = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(kept, ran, "the test's own file");
}

/// On a plain take whose stand turned the watch, Settle is the time after
/// each arrival, the turn not counted in, and one set anew runs from the
/// arrival too, saved and opened again (#3750).
#[test]
fn an_opened_takes_settle_is_counted_from_the_stands_arrival() {
    let stops = ["DU", "DD", "DU", "DD"].map(|p| (p, 28_800));
    let dir = take("turned", &stops, false);
    // The turns took 6, 7 and 5 s, then the watch settled for 8, 12 and
    // 10 s: the middle one is shown.
    settle(&dir, &[0.0, 14.0, 19.0, 15.0]);
    let path = dir.join(MANIFEST);
    let toml = std::fs::read_to_string(&path).unwrap();
    let masks = "masked = [[25.0, 31.0], [50.0, 57.0], [75.0, 80.0]]\nfile =";
    std::fs::write(&path, toml.replace("file =", masks)).unwrap();
    let mut app = reopened(&dir);
    let turns = [(25.0, 31.0), (50.0, 57.0), (75.0, 80.0)];
    assert_eq!(app.bench.take.masked, turns);
    let ends = |app: &TimegrapherApp| -> Vec<f64> {
        (app.bench.session.settles().iter().map(|s| s.1)).collect()
    };
    assert_eq!(ends(&app), [39.0, 69.0, 90.0], "as listed");
    assert_eq!(app.bench.session.settle_read(), 10.0);
    assert!(!app.marks_unsaved(), "opened, not changed");
    // None at all, then some again: still from the arrival.
    for s in [12.0, 0.0, 11.0] {
        app.bench.session.resettle(s);
        assert_eq!(ends(&app), [31.0 + s, 57.0 + s, 80.0 + s], "set to {s}");
    }
    app.save_marks();
    let mut again = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ends(&again), [42.0, 68.0, 91.0], "saved");
    assert_eq!(again.bench.session.settle_read(), 11.0);
    // What comes next settles for the app's own Settle, and a new one runs
    // from its own moves, not from the opened take's turns.
    let next = &mut again.bench.session;
    next.clear();
    assert_eq!(next.settle_read(), guided::SETTLE_S);
    next.listen();
    next.move_to(25.0, Position::DialUp, Position::DialDown)
        .unwrap();
    next.resettle(9.0);
    assert_eq!(next.settles(), [(25.0, 34.0)]);
}

/// A take whose Settle was counted from the turn's start and saved so
/// (#3750) may end its settling before the stand arrived: it shows the time
/// listed, and one set anew runs from the arrival at once (Norm 262).
#[test]
fn a_settle_saved_shorter_than_the_turn_is_put_right_by_a_new_one() {
    let dir = take("short", &[("DU", 28_800), ("DD", 28_800)], false);
    settle(&dir, &[0.0, 9.0]);
    let path = dir.join(MANIFEST);
    let toml = std::fs::read_to_string(&path).unwrap();
    let masks = "masked = [[25.0, 37.0]]\nfile =";
    std::fs::write(&path, toml.replace("file =", masks)).unwrap();
    let mut app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    let session = &mut app.bench.session;
    assert_eq!(session.settles(), [(25.0, 34.0)], "as listed");
    assert_eq!(session.settle_read(), 9.0, "as it was set");
    session.resettle(10.0);
    assert_eq!(session.settles(), [(25.0, 47.0)]);
}

/// A Dynamic Poise Test stopped after its first stop opens with the table
/// it had after Stop: the stop's figures, each with its ±, and the stops not
/// reached blank. The table, the whole take and the read Compare With goes
/// by are `session`'s to the bit, though some of the stop's windows aren't
/// read, so its ± rests on the settling before it too (#3775).
#[test]
fn a_poise_test_stopped_after_one_stop_opens_as_it_stopped() {
    let base = std::env::temp_dir().join(format!("tg-one-poise-{}", std::process::id()));
    let test = guided::Test::poise().timed(20.0, 60.0);
    let sound = SynthConfig {
        snr_db: 20.0,
        ..Default::default()
    };
    let (mut app, saved) = stopped_in(&base, (test, 20.0), (95, sound), |_| {});
    let t = Instant::now();
    while app.bench.results.bg.test_read.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let stopped = draw(&mut app, Pane::DynamicPoise);
    let (m, _) = read_manifest(&saved).unwrap().unwrap();
    let settings = library::own_settings(&m).unwrap();
    let session = test_read::read_saved(&saved, &m, &settings).unwrap();
    assert_eq!(session.len(), 1);
    let session = &session[0].2;
    let ran = &app.poise_test().unwrap().readings_so_far()[0].measurement;
    assert_eq!(ran.amplitude_deg, session.amplitude_deg, "after Stop");
    assert_eq!(ran.confidence, session.confidence, "after Stop");
    let pm = session.confidence.and_then(|c| c.amplitude.se);
    assert!(pm.is_some(), "{:?}", session.confidence);

    let ctx = egui::Context::default();
    let compared = compare_take::table_of_take(&saved, &m, settings).unwrap();
    let mut app = reopened(&saved);
    let _ = std::fs::remove_dir_all(&base);
    let table = app.free_table(&ctx).expect("a table");
    let whole = app.whole_take().expect("the take").m;
    let reads = [
        &table.upright.0[0].measurement,
        &compared.upright.0[0].measurement,
        &whole,
    ];
    for (i, read) in reads.into_iter().enumerate() {
        assert_eq!(read.amplitude_deg, session.amplitude_deg, "{i}");
        assert_eq!(read.confidence, session.confidence, "{i}");
    }
    let opened = draw(&mut app, Pane::DynamicPoise);
    let table = |drawn: &str| {
        let (from, to) = (drawn.find("\nPosition\n"), drawn.find("\nNeeds 5 upright"));
        let at = from.zip(to).unwrap_or_else(|| panic!("{drawn}"));
        drawn[at.0..at.1].to_string()
    };
    assert!(table(&stopped).contains(" ± "), "{stopped}");
    assert_eq!(table(&opened), table(&stopped));
}

/// Only a Dynamic Poise Test's own take leaves the free take's words out of
/// the Dynamic Poise pane: a Positions Test's, opened, still says there
/// which stops were not marked (#3775).
#[test]
fn a_positions_tests_take_says_not_marked_in_dynamic_poise() {
    use timegrapher_core::test_marks::FILE;
    let base = std::env::temp_dir().join(format!("tg-other-poise-{}", std::process::id()));
    let test = guided::Test::poise().timed(5.0, 20.0);
    let (_, saved) = stopped_and_saved(&base, test, 35, |_| {});
    let not_marked = || {
        let mut app = reopened(&saved);
        app.free_table(&egui::Context::default()).expect("a table");
        let drawn = draw(&mut app, Pane::DynamicPoise);
        drawn.matches("Not marked").count()
    };
    let own = not_marked();
    let marks = std::fs::read_to_string(saved.join(FILE)).unwrap();
    let positions = marks.replace("dynamic_poise", "positions");
    assert_ne!(marks, positions);
    std::fs::write(saved.join(FILE), positions).unwrap();
    let other = not_marked();
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!((own, other), (0, 7));
}

/// Each position of an opened test starts where it was measured from, on the
/// clock log a listening writes as on one of whole seconds (#4517). The fit
/// can put the change of position a billionth of a second into the next one's
/// first window, and its start was then left out as noise before the watch.
#[test]
fn an_opened_tests_positions_start_alike_on_either_clock_log() {
    let read = |name: &str, log: &str| {
        let stops = [("DU", 28_800), ("DD", 28_800), ("CD", 28_800)];
        let dir = take(name, &stops, true);
        std::fs::write(dir.join("clock.csv"), log).unwrap();
        let toml = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let toml = toml.replace("settle_s", "clock = \"clock.csv\"\nsettle_s");
        std::fs::write(dir.join(MANIFEST), toml).unwrap();
        let app = reopened(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let t = app.free_table(&egui::Context::default()).expect("a table");
        let of = |r: &timegrapher_core::session::Reading| {
            let m = &r.measurement;
            let lead = |c: &Caveat| matches!(c, Caveat::LeadLeftOut { .. });
            (m.start_s, m.beats, m.caveats.iter().any(lead))
        };
        guided::opened_readings(&t)
            .iter()
            .map(of)
            .collect::<Vec<_>>()
    };
    let log = |first: f64| {
        let line = |t: f64| format!("{:.9},{:.0}\n", 1_797_200_000.0 + t, t * 48_000.0);
        let lines: String = (0..=7).map(|i| line(first + 10.0 * f64::from(i))).collect();
        format!("unix_s,frames\n{lines}{}", line(75.0))
    };
    let whole = read("clock-whole", &log(0.0));
    let starts: Vec<(f64, bool)> = whole.iter().map(|r| (r.0, r.2)).collect();
    assert_eq!(starts, [(0.0, false), (25.0, false), (50.0, false)]);
    for i in 1..10 {
        let first = 0.02 * f64::from(i);
        assert_eq!(read(&format!("clock-{i}"), &log(first)), whole, "{first}");
    }
}

#[test]
fn unsaved_positions_json_has_a_reason() {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(
        app.no_positions_json_export(false),
        Some("Nothing measured yet")
    );
    assert_eq!(
        app.no_positions_json_export(true),
        Some("Save the take first: JSON is written from the saved take")
    );
}

/// A setting picked outside Watches changes what the table shows, not
/// what the saved take contains. JSON must not promise those new figures.
#[test]
fn an_opened_take_with_a_different_lift_cannot_save_json() {
    let dir = take("json-different-lift", &[("DU", 28800)], true);
    let mut app = reopened(&dir);
    let ctx = egui::Context::default();
    app.free_table(&ctx).expect("a table");
    assert_eq!(app.no_positions_json_export(true), None);
    let before = std::fs::read(dir.join(MANIFEST)).unwrap();
    app.set_lift(44.0);
    app.free_table(&ctx).expect("a table at 44 degrees");
    assert_eq!(std::fs::read(dir.join(MANIFEST)).unwrap(), before);
    assert_eq!(
        app.no_positions_json_export(true),
        Some("The settings differ from the saved take's: JSON is written from the saved take")
    );
    assert!(
        app.no_export(true).is_none(),
        "the shown table can still be saved"
    );
    app.set_lift(52.0);
    app.free_table(&ctx).expect("a table at the saved lift");
    assert_eq!(app.no_positions_json_export(true), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Read the reopened take again after a setting pick.
fn finish_json_settings_read(app: &mut TimegrapherApp, ctx: &egui::Context) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while app.bench.recording.batch.is_some() {
        assert!(std::time::Instant::now() < until, "still opening");
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.free_table(ctx).expect("a table at the picked settings");
}

/// A beat rate picked outside Watches changes only the shown reading.
#[test]
fn an_opened_take_with_a_different_beat_rate_cannot_save_json() {
    let dir = take("json-different-beat-rate", &[("DU", 28_800)], true);
    let mut app = reopened(&dir);
    let ctx = egui::Context::default();
    app.free_table(&ctx).expect("a table");
    let before = std::fs::read(dir.join(MANIFEST)).unwrap();
    assert_eq!(app.no_positions_json_export(true), None);
    app.pick_bph(Some(21_600));
    assert_eq!(app.settings_now().bph, Some(21_600));
    finish_json_settings_read(&mut app, &ctx);
    assert_eq!(std::fs::read(dir.join(MANIFEST)).unwrap(), before);
    assert_eq!(
        app.no_positions_json_export(true),
        Some("The settings differ from the saved take's: JSON is written from the saved take")
    );
    assert!(app.no_export(true).is_none());
    app.pick_bph(Some(28_800));
    finish_json_settings_read(&mut app, &ctx);
    assert_eq!(app.no_positions_json_export(true), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// A different calibre, even one with the same beat rate and lift, is
/// not the saved take's calibre.
#[test]
fn an_opened_take_with_a_different_calibre_cannot_save_json() {
    let dir = take("json-different-calibre", &[("DU", 28_800)], true);
    let manifest = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&manifest)
        .unwrap()
        .replace("lift = 52.0", "lift = 50.0");
    std::fs::write(&manifest, format!("calibre = \"ETA 2824-2\"\n{text}")).unwrap();
    let before = std::fs::read(&manifest).unwrap();
    let mut app = reopened(&dir);
    let ctx = egui::Context::default();
    app.free_table(&ctx).expect("a table");
    assert_eq!(app.no_positions_json_export(true), None);
    let original = app.settings_now();
    app.pick_calibre("ETA 2836-2".into());
    finish_json_settings_read(&mut app, &ctx);
    let picked = app.settings_now();
    assert_ne!(picked.calibre, original.calibre);
    assert_eq!(picked.bph, original.bph);
    assert_eq!(picked.lift, original.lift);
    assert_eq!(std::fs::read(&manifest).unwrap(), before);
    assert_eq!(
        app.no_positions_json_export(true),
        Some("The settings differ from the saved take's: JSON is written from the saved take")
    );
    assert!(app.no_export(true).is_none());
    app.pick_calibre("ETA 2824-2".into());
    finish_json_settings_read(&mut app, &ctx);
    assert_eq!(app.no_positions_json_export(true), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// A take recorded on Auto is still read as recorded, not as a changed
/// fixed beat rate.
#[test]
fn an_opened_take_recorded_on_auto_can_save_json() {
    let dir = take("json-auto-rate", &[("DU", 28_800)], true);
    let manifest = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&manifest)
        .unwrap()
        .replace("bph = 28800\n", "");
    std::fs::write(&manifest, &text).unwrap();
    let app = reopened(&dir);
    app.free_table(&egui::Context::default()).expect("a table");
    assert_eq!(read_manifest(&dir).unwrap().unwrap().0.bph, None);
    assert_eq!(app.settings_now().bph, None);
    assert_eq!(app.no_positions_json_export(true), None);
    assert_eq!(std::fs::read_to_string(manifest).unwrap(), text);
    let _ = std::fs::remove_dir_all(dir);
}

/// The table's former names still name the same calibre, and a file
/// without its own beat rate uses that calibre's. Neither is a changed pick.
#[test]
fn a_saved_calibre_former_name_and_inherited_rate_still_allow_json() {
    let c = timegrapher_core::calibres::all()
        .iter()
        .find(|c| !c.former_names.is_empty() && c.bph == Some(28800) && c.escapement.is_none())
        .expect("a renamed 28800 bph table calibre");
    let dir = take("json-former-name", &[("DU", 28800)], true);
    let manifest = dir.join(MANIFEST);
    let kept = std::fs::read_to_string(&manifest).unwrap();
    let text = kept.replace(
        "bph = 28800\n",
        &format!("calibre = {:?}\n", c.former_names[0]),
    );
    std::fs::write(&manifest, &text).unwrap();
    let app = reopened(&dir);
    app.free_table(&egui::Context::default()).expect("a table");
    assert_eq!(app.bench.take.calibre, c.calibre);
    assert_eq!(app.bench.take.bph, c.bph);
    assert_eq!(app.no_positions_json_export(true), None);
    assert_eq!(std::fs::read_to_string(manifest).unwrap(), text);
    let _ = std::fs::remove_dir_all(dir);
}

/// Wheels in a saved take name cycles in its document, not the table on
/// show. The app only keeps the wheel settings for a user's own calibre.
#[test]
fn saved_wheels_with_a_table_calibre_or_no_calibre_still_allow_json() {
    for (name, calibre) in [("table", "calibre = \"2824-2\"\n"), ("none", "")] {
        let dir = take(
            &format!("json-saved-wheels-{name}"),
            &[("DU", 28_800)],
            true,
        );
        let manifest = dir.join(MANIFEST);
        let kept = std::fs::read_to_string(&manifest).unwrap();
        let text = format!("{calibre}wheels = {{ \"escape wheel (20 teeth)\" = 5.0 }}\n{kept}");
        std::fs::write(&manifest, &text).unwrap();
        let (saved, _) = read_manifest(&dir).unwrap().unwrap();
        assert!(!saved.wheels.is_empty());
        let app = reopened(&dir);
        app.free_table(&egui::Context::default()).expect("a table");
        assert!(app.settings_now().wheels.is_empty());
        assert_eq!(app.no_positions_json_export(true), None);
        assert_eq!(std::fs::read_to_string(manifest).unwrap(), text);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn save_results_and_copy_fit_a_976_point_positions_pane() {
    let dir = take("json-toolbar-width", &[("DU", 28800)], true);
    let mut app = reopened(&dir);
    let ctx = themed();
    app.free_table(&ctx).expect("a table");
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 820.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(976.0);
                app.pane_tools(ui, Pane::PositionsTest);
            });
        });
    }
    let keys = theme::tools_drawn(&ctx);
    for name in ["/Save Results", "/Copy"] {
        assert!(keys.iter().any(|key| key.ends_with(name)), "{keys:?}");
    }
    assert!(!keys.iter().any(|key| key.ends_with("/…")), "{keys:?}");
    let _ = std::fs::remove_dir_all(dir);
}
