//! An opened take's last position stops being read where its session file
//! ends it, as `timegrapher session` reads the entry, not at the end of
//! the sound (#2975, #3007, #3149).

use super::tests::reopened;
use super::*;
use timegrapher_core::session::Position as P;
use timegrapher_core::synth::{generate, SynthConfig};

/// A take of `entries` in a folder of its own named for `name`: 100 s of a
/// watch at 0 s/d to 70 s, then turned, at +200 s/d.
fn take(name: &str, entries: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-read-end-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: 100.0,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |t| if t < 70.0 { 0.0 } else { 200.0 });
    timegrapher_core::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        format!("bph = 28800\nlift = 52.0\nlift_known = true\n{entries}"),
    )
    .unwrap();
    dir
}

fn entry(position: &str, times: &str) -> String {
    format!(
        "\n[[recording]]\nfile = \"take.wav\"\nposition = \"{position}\"\n{times}\nsettle_s = 0.0\n"
    )
}

/// The take's row in position `p`: its seconds and rate.
fn row(app: &TimegrapherApp, p: P) -> (f64, Option<f64>) {
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let r = t.six.0.iter().find(|r| r.position == p).expect("read");
    (r.duration_s, r.measurement.rate_s_per_day)
}

/// Dial Up to 30 s and Crown Down from 40 to 70 s, turned at 70 s and the
/// sound going on to 100 s: This Take reads Crown Down for its own 30 s,
/// to the bit as `session` reads the entry; the whole take and the card's
/// reading end there too, and the strip names no position after it. The
/// table Compare With reads of the take is the same.
#[test]
fn a_last_position_is_read_to_its_own_end() {
    let entries = entry("DU", "end_s = 30.0") + &entry("CD", "start_s = 40.0\nend_s = 70.0");
    let dir = take("last", &entries);
    let app = reopened(&dir);
    let (m, _) = read_manifest(&dir).unwrap().unwrap();
    let settings = app.entry_settings(&m);
    let session = timegrapher_core::take_context::measure_entries(
        &dir,
        &m,
        &settings,
        timegrapher_core::take::usb,
        |_| Ok(None),
        |_, _| {},
    );
    let compared = compare_take::table_of_take(&dir, &m, settings).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let cli = session[1].as_ref().unwrap().measurement.rate_s_per_day;
    assert!(cli.unwrap().abs() < 1.0, "{cli:?}");
    assert_eq!(row(&app, P::H9), (30.0, cli));
    assert_eq!(Some(compared), app.free_table(&egui::Context::default()));
    assert_eq!(app.current_spans(), [(40.0, 70.0)]);
    assert_eq!(app.whole_take().expect("the whole take").span, 30.0);
    // Average Over the whole stretch, and shorter: both end at 70 s.
    let live = app.bench.recording.live.as_ref().unwrap();
    for average in [60.0, 10.0] {
        let r = app.stopped_reading(live, average);
        assert!(r.time_s <= 70.0, "{average}: {}", r.time_s);
        let rate = r.rate_s_per_day.expect("a rate");
        assert!(rate.abs() < 2.0, "{average}: {rate}");
    }
    let track: Vec<(f64, f64)> = (app.strip_tracks().0.iter()).map(|t| (t.0, t.1)).collect();
    assert_eq!(track, [(0.0, 30.0), (30.0, 70.0)]);
}

/// A take of one position its session file ends early is read to there
/// too; one listed to the end of its sound, or with no end, reads on to
/// it as before.
#[test]
fn one_position_is_read_to_its_own_end() {
    for (name, times, spans) in [
        ("one", "end_s = 70.0", vec![(f64::NEG_INFINITY, 70.0)]),
        (
            "whole",
            "end_s = 100.0",
            vec![(f64::NEG_INFINITY, f64::INFINITY)],
        ),
        ("open", "", vec![(f64::NEG_INFINITY, f64::INFINITY)]),
    ] {
        let dir = take(name, &entry("CD", times));
        let app = reopened(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(app.current_spans(), spans, "{name}");
        assert!(!app.marks_unsaved(), "{name}");
    }
}

/// A take in several files, each read to its end, has no end of its own:
/// the files' lengths added up fall a rounding short of the whole length
/// (Norm 262 on #3470).
#[test]
fn a_take_in_several_files_has_no_end_of_its_own() {
    let dir = take("files", "");
    std::fs::remove_file(dir.join("take.wav")).unwrap();
    let mut entries = String::from("bph = 28800\nlift = 52.0\n");
    for (i, frames) in [490_001usize, 490_003, 490_019].into_iter().enumerate() {
        let cfg = SynthConfig {
            duration_s: 11.0,
            ..Default::default()
        };
        let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
        audio.samples.truncate(frames);
        let file = format!("part-{i}.wav");
        timegrapher_core::audio::write_wav(&dir.join(&file), &audio).unwrap();
        entries += &entry("CD", "").replace("take.wav", &file);
    }
    std::fs::write(dir.join(MANIFEST), entries).unwrap();
    let app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.current_spans(), [(f64::NEG_INFINITY, f64::INFINITY)]);
    assert!(app.bench.session.stretches().is_empty());
}

/// Painted after its last position's end, a take reads what was painted
/// and still nothing of the sound between them; saved and opened again it
/// reads the same, and Remove Painting brings the end back.
#[test]
fn painting_after_the_end_reads_only_what_is_painted() {
    let entries = entry("DU", "end_s = 30.0") + &entry("CD", "start_s = 40.0\nend_s = 60.0");
    let dir = take("paint", &entries);
    let mut app = reopened(&dir);
    let spans = |app: &TimegrapherApp| {
        let s = &app.bench.session;
        (
            s.settled_spans(app.bench.take.position, Position::CrownDown),
            s.settled_spans(app.bench.take.position, Position::CrownUp),
        )
    };
    let opened = (vec![(40.0, 60.0)], vec![]);
    assert_eq!(spans(&app), opened);
    app.bench.take.brush = Some(Position::CrownUp);
    app.paint_position(75.0, 90.0);
    let painted = (vec![(40.0, 60.0)], vec![(75.0, 90.0)]);
    assert_eq!(spans(&app), painted);
    assert_eq!(app.bench.take.position, Position::CrownUp);
    assert!(app.marks_unsaved());
    app.save_marks();
    let mut again = reopened(&dir);
    assert_eq!(spans(&again), painted);
    assert!(!again.marks_unsaved());
    for app in [&mut app, &mut again] {
        app.remove_painting(80.0);
        assert_eq!(spans(app), opened);
        assert_eq!(app.bench.take.position, Position::CrownDown);
        app.save_marks();
        assert_eq!(spans(&reopened(&dir)), opened);
    }
    // Dragged, the change stops short of the position's own end.
    app.move_position_change(30.0, 95.0);
    let last = app.strip_tracks().0.last().map(|t| (t.0, t.1));
    assert_eq!(last, Some((59.5, 60.0)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Dragged later, the start of a stretch painted after the end takes what
/// is read with it: none of the sound it leaves is read.
#[test]
fn a_change_painted_after_the_end_takes_its_reading_with_it() {
    let dir = take("drag", &entry("CD", "end_s = 60.0"));
    let mut app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    app.bench.take.brush = Some(Position::CrownUp);
    app.paint_position(75.0, 90.0);
    let track: Vec<(f64, f64)> = (app.strip_tracks().0.iter()).map(|t| (t.0, t.1)).collect();
    assert_eq!(track, [(0.0, 60.0), (75.0, 90.0)]);
    app.move_position_change(75.0, 78.0);
    let s = &app.bench.session;
    let read = |p| s.settled_spans(app.bench.take.position, p);
    assert_eq!(read(Position::CrownDown), [(f64::NEG_INFINITY, 60.0)]);
    assert_eq!(read(Position::CrownUp), [(78.0, 90.0)]);
}

/// A take of one position its session file ends early keeps that end when
/// its position is painted over, saved and opened again.
#[test]
fn one_position_painted_over_keeps_its_end() {
    let dir = take("repaint", &entry("CD", "end_s = 70.0"));
    let mut app = reopened(&dir);
    app.bench.take.brush = Some(Position::CrownUp);
    app.paint_position(0.0, 70.0);
    assert!(app.marks_unsaved());
    app.save_marks();
    let mut again = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(again.bench.take.position, Position::CrownUp);
    assert_eq!(again.current_spans(), app.current_spans());
    assert_eq!(again.current_spans(), [(f64::NEG_INFINITY, 70.0)]);
    // And so does the position recorded under the painting.
    again.remove_painting(35.0);
    assert_eq!(again.bench.take.position, Position::CrownDown);
    assert_eq!(again.current_spans(), [(f64::NEG_INFINITY, 70.0)]);
}

/// Read again with its positions kept, as at a new escapement, a take
/// still ends where it did.
#[test]
fn a_take_read_again_keeps_its_end() {
    let entries = entry("DU", "end_s = 30.0") + &entry("CD", "start_s = 40.0\nend_s = 70.0");
    let dir = take("again", &entries);
    let mut app = reopened(&dir);
    let read = row(&app, P::H9);
    app.read_on_show_again(&dir);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.current_spans(), [(40.0, 70.0)]);
    assert_eq!(row(&app, P::H9), read);
    assert!(!app.marks_unsaved());
}

/// A take whose read fails, at a new beat rate or as it is first opened,
/// comes back at the next beat rate that reads, with its positions and
/// masks, and need not be opened again (#4061). After New Session nothing
/// is read again.
#[test]
fn a_take_whose_read_failed_is_read_at_the_next_beat_rate() {
    let entries = entry("DU", "end_s = 30.0\nmasked = [[5.0, 10.0]]")
        + &entry("CD", "start_s = 40.0\nend_s = 70.0");
    let dir = take("failed", &entries);
    let read = row(&reopened(&dir), P::H9);
    // The read's thread ends without an answer, as one that panics does.
    let fail = |app: &mut TimegrapherApp| {
        app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
        app.poll();
        assert!(app.take_on_show().is_none(), "nothing of it shows");
    };
    for first in [false, true] {
        let mut app = if first {
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            assert!(app.start_batch(&dir));
            app
        } else {
            let mut app = reopened(&dir);
            app.change_bph(Some(21_600));
            app
        };
        fail(&mut app);
        app.change_bph(Some(18_000));
        fail(&mut app);
        app.change_bph(Some(28_800));
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(app.take_on_show().as_ref(), Some(&dir), "{first}");
        assert_eq!(app.current_spans(), [(40.0, 70.0)], "{first}");
        assert_eq!(row(&app, P::H9), read, "{first}");
        assert_eq!(app.bench.take.masked, [(5.0, 10.0)], "{first}");
        assert!(!app.marks_unsaved(), "{first}");
        app.change_bph(Some(21_600));
        fail(&mut app);
        app.new_session();
        app.change_bph(Some(28_800));
        assert!(app.bench.recording.batch.is_none(), "{first}: let go");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take whose read failed goes when another watch, or Unsorted Takes, is
/// picked, as one on show goes, asked about first where its marks aren't
/// saved: the next beat rate never brings it back under that name, at that
/// watch's lift angle (Felix 88 on #4120).
#[test]
fn a_take_whose_read_failed_goes_when_another_watch_is_picked() {
    let moved = take("picked", &entry("DU", "end_s = 60.0"));
    let base = moved.with_extension("library");
    let _ = std::fs::remove_dir_all(&base);
    let mut lib = library::Library::create(&base).unwrap();
    let mut other = library::Watch::new("Other");
    other.lift = Some(40.0);
    lib.add(&other).unwrap();
    let other = lib.find("Other").unwrap().watch.id.clone();
    let dir = lib.unsorted_dir().unwrap().join("2026-12-25 10.00 Dial Up");
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["take.wav", MANIFEST] {
        std::fs::copy(moved.join(f), dir.join(f)).unwrap();
    }
    drop(lib);
    type Pick = fn(&mut TimegrapherApp, &str);
    let picks: [(&str, Pick); 3] = [
        ("the list", |a, id| a.list_pick(id.into())),
        ("the Watch line", |a, id| {
            a.line_pick(Some(id.into()), false)
        }),
        ("Unsorted Takes", |a, _| a.pick_unsorted()),
    ];
    for (how, pick) in picks {
        for marked in [false, true] {
            let mut app = reopened(&dir);
            app.use_library(Some(base.clone()));
            if marked {
                app.set_masked(vec![(5.0, 10.0)]);
            }
            app.change_bph(Some(21_600));
            app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
            app.poll();
            assert_eq!(app.bench.take_not_read().as_ref(), Some(&dir), "{how}");
            pick(&mut app, &other);
            if marked {
                assert_eq!(app.bench.take_not_read().as_ref(), Some(&dir), "{how}");
                let asked = app.confirm.take().unwrap_or_else(|| panic!("{how} asks"));
                app.confirmed(asked, &egui::Context::default());
            }
            assert!(app.confirm.is_none(), "{how} asks once");
            assert_eq!(app.bench.take_not_read(), None, "{how}");
            let watch = (how != "Unsorted Takes").then_some(&other);
            assert_eq!(app.watches_view.watch_open.as_ref(), watch, "{how}");
            app.change_bph(Some(28_800));
            assert!(app.bench.recording.batch.is_none(), "{how}: not read");
        }
    }
    let _ = std::fs::remove_dir_all(&moved);
    let _ = std::fs::remove_dir_all(&base);
}

/// A test cut short, opened again: the cards, their hovers and the sound
/// panes give the last measured position's own last stretch, not the
/// sound after it under that position's name; the strip moved back into
/// that sound says where it is (#4186).
#[test]
fn a_test_cut_short_shows_its_last_positions_own_figures() {
    // The turn after it masked, as a test's take has it.
    let times = "end_s = 70.0\nmasked = [[70.0, 70.3]]";
    let dir = take("cut", &entry("DU", times));
    let mut app = reopened(&dir);
    assert_eq!(app.bench.take.masked, [(70.0, 70.3)]);
    assert_eq!(app.bench.take.position, Position::DialUp);
    assert!(app.strip_end_s() > 90.0);
    let r = app.card_reading().expect("a reading");
    assert!(r.time_s <= 70.0, "{}", r.time_s);
    assert!(r.rate_s_per_day.expect("a rate").abs() < 2.0);
    assert_eq!(app.read_to_before_end(), Some(70.0));
    let end = app.sound_end_s();
    assert_eq!(end, 70f64.next_down());
    let started = std::time::Instant::now();
    let mut shown = app.profiles_at(end);
    while shown.line.is_some() && started.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        shown = app.profiles_at(end);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shown.line, None, "the sound up to 1:10");
    assert!(shown.profiles.iter().all(Option::is_some));
    for hover in super::whole_tests::whole_hovers(&mut app) {
        assert!(
            hover.contains("ending at 1:10, where the reading stops;"),
            "{hover}"
        );
    }
    // Each sound pane is drawn there: masked, it names the moment.
    app.bench.take.masked = Vec::from([(55.0, 71.0)]);
    let panes: [fn(&mut TimegrapherApp, &mut egui::Ui); 2] =
        [TimegrapherApp::sound_pane, TimegrapherApp::scope_pane];
    for pane in panes {
        let out = super::tests::themed().run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| pane(&mut app, ui));
        });
        let drawn = super::tests::painted_text(&out);
        let at = format!("Masked at {}", length_text(end));
        assert!(drawn.contains(&at), "{at}: {drawn}");
    }
    app.bench.take.masked.clear();
    app.bench.panes_view.strip_end = Some(50.0);
    assert_eq!(app.read_to_before_end(), None);
    assert_eq!(app.sound_end_s(), 50.0);

    // Read to the end of its sound: nothing comes after it.
    let dir = take("uncut", &entry("DU", "end_s = 100.0"));
    let app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(app.read_to_before_end(), None);
    assert_eq!(app.sound_end_s(), app.strip_end_s());
}

/// "At the end of the take" is not said where the cards read an earlier
/// moment, as those of a test cut short do.
#[test]
fn a_test_cut_short_does_not_say_its_cards_read_the_end() {
    let no_beat = ("No Regular Beat".to_string(), String::new());
    for (name, end, said) in [("cut-words", 70.0, false), ("uncut-words", 100.0, true)] {
        let dir = take(name, &entry("DU", &format!("end_s = {end:.1}")));
        let app = reopened(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let words = app.at_end_texts(Some(&no_beat));
        assert_eq!(words.is_some(), said, "{name}");
    }
}

/// What an opened take's last reading rests on, changed one after the
/// other with the cards already read: the cards give the new figures at
/// once, those of an engine that kept nothing (#4274). Another beat rate
/// reads the sound again, tested with the takes just stopped.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a clock made up for the test, not a take's"
)]
fn each_change_to_an_opened_take_shows_on_its_cards_at_once() {
    let dir = take("changed", &entry("DU", ""));
    let mut app = reopened(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    app.bench.take.average_s = 10.0;
    type Change = (&'static str, fn(&mut TimegrapherApp));
    let changes: [Change; 6] = [
        ("Average Over", |a| a.bench.take.average_s = 20.0),
        ("lift angle", |a| a.set_lift(45.0)),
        ("mask", |a| a.set_masked(vec![(60.0, 100.0)])),
        ("clock", |a| {
            let clock = timegrapher_core::clock::ClockFit::fixed(50.0, 40.0);
            a.put_take_clock(Some(clock), None);
        }),
        ("mask off", |a| a.set_masked(Vec::new())),
        ("clock off", |a| a.put_take_clock(None, None)),
    ];
    let mut was = format!("{:?}", app.card_reading().expect("a reading"));
    for (name, change) in changes {
        change(&mut app);
        let now = format!("{:?}", app.card_reading().expect("a reading"));
        assert_ne!(now, was, "{name} moves nothing here");
        let mut fresh = app.bench.recording.live.clone().unwrap();
        fresh.set_max_beats(fresh.config().max_beats);
        let fresh = app.stopped_reading(&fresh, app.bench.take.average_s);
        assert_eq!(now, format!("{fresh:?}"), "{name}");
        was = now;
    }
}

/// With an opened take's drive unplugged, a beat rate or a calibre picked
/// waits, saying that the sound can't be read: the figures on show stay,
/// not "No Beats Heard", and the same pick reads the take once its drive is
/// back (#4331).
#[test]
fn a_pick_waits_while_an_opened_takes_sound_cant_be_read() {
    let dir = take("unplugged", &entry("DU", "end_s = 60.0"));
    let away = dir.with_extension("away");
    let _ = std::fs::remove_dir_all(&away);
    let mut app = reopened(&dir);
    let read = row(&app, P::CH);
    assert!(read.1.is_some(), "{read:?}");
    std::fs::rename(&dir, &away).unwrap();
    type Pick = fn(&mut TimegrapherApp);
    let picks: [(&str, Pick); 3] = [
        ("beat rate", |a| a.pick_bph(Some(21_600))),
        ("beat rate", |a| a.pick_bph(None)),
        ("calibre", |a| a.pick_calibre("Unitas 6497-2".into())),
    ];
    for (what, pick) in picks {
        app.message = None;
        pick(&mut app);
        let (said, error) = app.message.clone().expect("said");
        let words = format!("The take's sound can't be read, so the {what} can't change yet.");
        assert!(error && said.starts_with(&words), "{said}");
        assert!(said.contains(&capture_label(&dir)), "names it: {said}");
        let t = &app.bench.take;
        assert_eq!((t.bph, t.calibre.as_str()), (Some(28_800), ""), "{what}");
        assert!(!t.auto_picked, "{what}");
        assert_eq!(row(&app, P::CH), read, "{what}");
        let r = app.card_reading();
        assert!(r.as_ref().is_some_and(|r| r.rate_s_per_day.is_some()));
        assert_eq!(app.waiting(r.as_ref()), None, "{what}");
    }
    std::fs::rename(&away, &dir).unwrap();
    // One at the take's own beat rate, which reads nothing again.
    app.pick_calibre("ETA 2824-2".into());
    assert_eq!(app.bench.take.calibre, "ETA 2824-2");
    assert!(app.bench.recording.batch.is_none());
    assert_eq!(app.message, None, "no longer so");
    app.pick_bph(Some(21_600));
    assert!(app.bench.recording.batch.is_some(), "read again");
    assert_eq!(app.bench.take.bph, Some(21_600));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A beat rate that waits is not saved to the take's watch either (#4331).
#[test]
fn a_rate_that_waits_is_not_saved_to_the_watch() {
    let made = take("unplugged-watch", &entry("DU", "end_s = 60.0"));
    let base = made.with_extension("lib");
    let _ = std::fs::remove_dir_all(&base);
    let mut lib = library::Library::create(&base).unwrap();
    let mut tank = library::Watch::new("Tank");
    tank.bph = Some(28_800);
    lib.add(&tank).unwrap();
    let takes = lib.find("Tank").unwrap().dir.join(library::TAKES);
    let dir = takes.join("one");
    std::fs::create_dir_all(&takes).unwrap();
    std::fs::rename(&made, &dir).unwrap();
    let id = lib.find("Tank").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.clone()));
    app.pick_watch(&id);
    app.open_recording(&dir, false);
    let began = std::time::Instant::now();
    while app.bench.recording.batch.is_some() {
        assert!(began.elapsed().as_secs() < 120, "still opening");
        app.poll();
    }
    assert!(app.watch_sets_here());
    std::fs::rename(&dir, base.join("away")).unwrap();
    app.pick_bph(Some(21_600));
    let (said, _) = app.message.clone().expect("said");
    assert!(said.starts_with("The take's sound can't be read"), "{said}");
    assert_eq!(app.open_watch().unwrap().watch.bph, Some(28_800));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
