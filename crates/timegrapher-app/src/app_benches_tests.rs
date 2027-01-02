//! Several benches (#1862, M6): each station's bench records, locks on to
//! its own watch's beat and guards its own take, whether it shows or not.

use super::keep_tests::one_window_frame;
use super::tests::quiet_input;
use super::*;
use std::sync::mpsc::Sender;
use timegrapher_core::synth::{generate, SynthConfig};

/// An app with a second station and a bench for it, not shown.
fn two_benches() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app
}

/// Bench `i` listening, its take recorded under `base`, to what the
/// returned sender sends.
fn listening(app: &mut TimegrapherApp, i: usize, base: &Path) -> Sender<Event> {
    app.with_bench(i, |a| {
        a.reset_session(48000, "test".into());
        a.bench.session.listen();
        a.bench.session.recorder =
            Some(Recorder::start(&base.join("live"), a.info("test", 48000, 16)).unwrap());
        let (capture, tx) = quiet_input(base);
        a.bench.recording.capture = Some(capture);
        a.bench.recording.opened_at = Instant::now();
        tx
    })
    .unwrap()
}

/// `seconds` of a watch beating `bph`, sent as a microphone sends it.
fn send_watch(tx: &Sender<Event>, bph: u32, seconds: f64) {
    send_watch_at(tx, bph, seconds, 0.0);
}

/// [`send_watch`], the watch gaining `rate` s/d.
fn send_watch_at(tx: &Sender<Event>, bph: u32, seconds: f64, rate: f64) {
    let cfg = SynthConfig {
        duration_s: seconds,
        bph,
        rate_s_per_day: rate,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    for (k, b) in audio.samples.chunks(960).enumerate() {
        let at = std::time::UNIX_EPOCH + Duration::from_millis(1000 + 20 * k as u64);
        tx.send(Event::Audio(capture::Block {
            samples: b.to_vec(),
            at,
        }))
        .unwrap();
    }
}

/// Each bench's seconds recorded, in tab order.
fn recorded(app: &mut TimegrapherApp) -> Vec<f64> {
    (0..app.bench_count())
        .map(|i| {
            app.with_bench(i, |a| {
                a.bench
                    .session
                    .recorder
                    .as_ref()
                    .map_or(0.0, Recorder::duration_s)
            })
            .unwrap()
        })
        .collect()
}

fn base(name: &str) -> PathBuf {
    let b = std::env::temp_dir().join(format!("otg-app-benches-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&b);
    b
}

/// Two stations heard at once, each its own watch: each bench locks on to
/// its own beat rate, the one not on show as well as the one on show
/// (Peter, 2 Dec: with several mics, only the recording mic's watch is
/// locked).
#[test]
fn each_bench_locks_on_to_its_own_watch() {
    let b = base("lock");
    let mut app = two_benches();
    let (b0, b1) = (b.join("0"), b.join("1"));
    let tx0 = listening(&mut app, 0, &b0);
    let tx1 = listening(&mut app, 1, &b1);
    send_watch(&tx0, 21600, 20.0);
    send_watch(&tx1, 28800, 20.0);
    for i in 0..app.bench_count() {
        while app.pump_bench(i).unwrap() > 0 {}
    }
    let locked: Vec<_> = (0..2)
        .map(|i| app.with_bench(i, |a| a.bench.take.locked_bph).unwrap())
        .collect();
    let saved = recorded(&mut app);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(locked, [Some(21600), Some(28800)]);
    assert!(saved.iter().all(|s| (s - 20.0).abs() < 1e-6), "{saved:?}");
}

/// A bench not on show keeps recording with no frames drawn: the
/// listening thread takes in every bench's sound, not only the one on
/// show's (#1830: a hidden bench runs its recorder).
#[test]
fn a_bench_not_on_show_records_without_frames() {
    let b = base("hidden");
    let mut app = two_benches();
    let tx = listening(&mut app, 1, &b);
    let shell = crate::pump::Shell::new(app);
    for k in 0..250u64 {
        tx.send(Event::Audio(capture::Block {
            samples: vec![0.0; 960],
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k),
        }))
        .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    let saved = loop {
        let saved = recorded(&mut shell.app());
        if saved[1] >= 5.0 - 1e-6 || Instant::now() > deadline {
            break saved;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    drop(shell);
    drop(tx);
    let _ = std::fs::remove_dir_all(&b);
    assert!((saved[1] - 5.0).abs() < 1e-6, "{saved:?}");
    assert_eq!(saved[0], 0.0, "the bench on show heard nothing");
}

/// One station silent, the other heard: the status bar goes on saying so
/// on both tabs, neither turn taking it off, till that station is heard or
/// stops. Two silent at once don't take turns at it either (#4530): each
/// one's own tab gives its own (#4791).
#[test]
fn a_silent_stations_message_stays_while_another_is_heard() {
    let b = base("one-silent");
    let mut app = two_benches();
    let _txs = [0, 1].map(|i| listening(&mut app, i, &b.join(i.to_string())));
    let turn = |app: &mut TimegrapherApp, i: usize, quiet_s: u64| {
        app.with_bench(i, |a| {
            let last = Instant::now() - Duration::from_secs(quiet_s);
            a.bench.recording.audio_at = Some(last);
            a.poll_for(Duration::from_millis(50));
            assert!(a.running(), "{:?}", a.message);
        })
        .unwrap();
        app.message_here().map(|m| m.0)
    };
    let said = "Station 2: No sound is arriving from this input. The take carries on, and ends \
                if none comes for 10 min.";
    assert_eq!(turn(&mut app, 1, 5).as_deref(), Some(said));
    for _ in 0..3 {
        assert_eq!(turn(&mut app, 0, 0).as_deref(), Some(said), "0 heard");
        assert_eq!(turn(&mut app, 1, 5).as_deref(), Some(said), "1 silent");
    }
    // Both silent, one a Power Reserve Test, whose words differ.
    app.bench.test.reserve = Some(reserve::Test::new(
        Position::DialUp,
        true,
        String::new(),
        0.0,
    ));
    let own = "No sound is arriving from this input. The test carries on, and ends if none \
               comes for 10 min.";
    assert_eq!(turn(&mut app, 0, 5).as_deref(), Some(own), "0 silent too");
    let other = app.with_bench(1, |a| a.message_here().unwrap().0).unwrap();
    assert!(said.ends_with(&other), "its own on 1's tab: {other}");
    // Anything else said, an error above all, still shows on a silent tab.
    let stall = (app.message.clone(), app.message_from.clone());
    app.with_bench(1, |a| a.error("Couldn't save".into()))
        .unwrap();
    let here = app.message_here().unwrap();
    assert_eq!(here, ("Station 2: Couldn't save".to_string(), true));
    (app.message, app.message_from) = stall;
    app.bench.test.reserve = None;
    assert_eq!(turn(&mut app, 0, 0).as_deref(), Some(said), "0 heard again");
    // The other station's stop leaves it; its own takes it off.
    app.release_capture();
    assert_eq!(app.message_here().map(|m| m.0).as_deref(), Some(said));
    app.with_bench(1, |a| a.release_capture()).unwrap();
    assert_eq!(app.message, None);
    let _ = std::fs::remove_dir_all(&b);
}

/// With no backlog the listening rests between its turns, and the app is
/// free while it does (#3603): a window that looks at it every 5 ms looks
/// many times for each turn. A listening that never rested, or kept the
/// app while it rested, has had a turn at almost every look.
#[test]
fn listening_with_no_backlog_rests_and_leaves_the_app_free() {
    let shell = crate::pump::Shell::new(two_benches());
    // Whether the listening had a turn since the last look: each turn writes
    // over the fault put here.
    let had_a_turn = || {
        let mut a = shell.app();
        let had = a.awake_fault.is_none();
        a.awake_fault = Some("no turn since".into());
        had
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    // The rest before the first turn holds nothing: counted from there.
    had_a_turn();
    while !had_a_turn() {
        assert!(Instant::now() < deadline, "no turn in 30 s");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (mut looks, mut turns) = (0, 0);
    while turns < 5 {
        assert!(Instant::now() < deadline, "{turns} turns in 30 s");
        if had_a_turn() {
            turns += 1;
        }
        looks += 1;
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(shell);
    assert!(looks >= 3 * turns, "{looks} looks at {turns} turns");
}

/// A take recorded on a bench not on show can't be deleted, moved or kept
/// as its analysis from the Watches view, and the Watches folder holding
/// it can't be moved, as for the bench on show (#1862).
#[test]
fn a_take_recorded_on_a_bench_not_on_show_is_busy() {
    let b = base("busy");
    let take = b.join("Takes").join("2026-12-09 08.00");
    let mut app = two_benches();
    let _tx = listening(&mut app, 1, &b);
    let quiet = (app.take_busy(&take, false), app.move_wait(&b));
    // Saved into its take as it goes, as a kept take is.
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, take.clone(), m);
    });
    let busy = [false, true].map(|keep| app.take_busy(&take, keep));
    // Only the person ends it: a move waiting for the take is dropped (#3311).
    let ends = app.take_refusal(&take, false).map(|r| r.ends);
    let moving = app.move_wait(&b);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(quiet, (None, None), "nothing saved into it yet");
    assert_eq!(ends, Some(false));
    assert_eq!(
        busy,
        [0, 1].map(|_| Some(
            "Station 2 is still recording this take. Press Stop there first.".to_string()
        ))
    );
    assert!(
        moving.is_some_and(|m| m.contains("being recorded")),
        "{moving:?}"
    );
}

/// Whether the menu's `act` on a take opens its question, and what the
/// status bar then says.
fn ask(app: &mut TimegrapherApp, act: watches::TakeAction) -> (bool, Option<String>) {
    app.message = None;
    app.take_action(Some(act));
    let asked = app.watches_view.take_ask.take().is_some();
    (asked, app.message.take().map(|m| m.0))
}

/// Delete… and Keep Analysis Only… on a take a bench not on show is
/// recording say so at once, with no question first; once it stops, each
/// asks (#2870).
#[test]
fn no_question_is_asked_about_a_take_recorded_on_a_bench_not_on_show() {
    use watches::TakeAction::{Delete, KeepAnalysis};
    let b = base("ask");
    let take = b.join("Takes").join("2026-12-22 08.00");
    let mut app = two_benches();
    let _tx = listening(&mut app, 1, &b);
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, take.clone(), m);
    });
    let recording = [Delete(take.clone()), KeepAnalysis(take.clone())].map(|a| ask(&mut app, a));
    app.with_bench(1, |a| a.bench.recording.capture = None);
    let stopped = [Delete(take.clone()), KeepAnalysis(take.clone())].map(|a| ask(&mut app, a));
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    let why = Some("Station 2 is still recording this take. Press Stop there first.".to_string());
    assert_eq!(recording, [(false, why.clone()), (false, why)]);
    assert_eq!(stopped, [(true, None), (true, None)]);
}

/// A take a bench not on show records is being recorded for the Watches
/// list too: it isn't read while it grows, only once it stops (#3479).
#[test]
fn a_take_recorded_on_a_bench_not_on_show_is_read_once_it_stops() {
    let b = base("writing");
    let mut app = two_benches();
    let _tx = listening(&mut app, 1, &b);
    let take = library::Take {
        name: "2026-12-22 08.30".into(),
        bytes: 96_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(1.0),
        positions: vec!["DU".into()],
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
        dir: b.join("Pepsi"),
        watch: library::Watch::new("Pepsi"),
        takes: vec![take],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let dir = e.take_dir(&e.takes[0]);
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, dir.clone(), m);
    });
    let ctx = egui::Context::default();
    let recording = app.takes_writing();
    app.want_take_readings(&e, &ctx);
    let read_early = app.watches_view.take_readings.of(&dir).is_some();
    app.show_bench(1);
    let on_show = app.takes_writing();
    app.show_bench(0);
    app.with_bench(1, |a| a.bench.recording.capture = None);
    let stopped = app.takes_writing();
    app.want_take_readings(&e, &ctx);
    let read = app.watches_view.take_readings.of(&dir).is_some();
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    let here = watches::Recording::on_show(&dir);
    assert_eq!(on_show, [here], "its own bench on show");
    let there = watches::Recording {
        take: dir,
        station: Some("Station 2".into()),
    };
    assert_eq!(recording, [there]);
    assert!(!read_early, "read while it grows");
    assert!(stopped.is_empty() && read, "{stopped:?}");
}

/// The only station's take, a take's own tab on show: no station is named,
/// as there is no other (#3479).
#[test]
fn a_take_recorded_on_the_only_station_names_no_station() {
    let b = base("only");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let _tx = listening(&mut app, 0, &b);
    let dir = b.join("t");
    let m = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, dir.clone(), m);
    let tab = app.add_take_bench(&b.join("other"));
    app.show_bench(tab);
    let recording = app.takes_writing();
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(recording, [watches::Recording::on_show(&dir)]);
}

/// A take busy with what ends by itself, a read for the list, still gets
/// each question: it may have ended by the answer (#2870).
#[test]
fn a_take_being_read_for_the_list_still_gets_its_question() {
    use watches::TakeAction::{Delete, KeepAnalysis};
    let mut app = two_benches();
    let take = std::env::temp_dir().join("Takes").join("2026-12-22 08.10");
    app.watches_view.take_readings.set_now(Some(take.clone()));
    let read = app.take_refusal(&take, false).map(|r| r.ends);
    assert_eq!(read, Some(true), "it is being read");
    for act in [Delete(take.clone()), KeepAnalysis(take.clone())] {
        assert_eq!(ask(&mut app, act), (true, None));
    }
}

/// A take recorded on the station on show is refused without naming the
/// station: its Stop is the one in view (Hugh 211 on #3441).
#[test]
fn a_take_recorded_on_the_station_on_show_names_no_station() {
    let b = base("shown");
    let take = b.join("Takes").join("2026-12-22 08.20");
    let mut app = two_benches();
    let _tx = listening(&mut app, 0, &b);
    let m = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, take.clone(), m);
    let busy = [false, true].map(|keep| app.take_busy(&take, keep));
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    let why = Some("This take is still being recorded. Press Stop first.".to_string());
    assert_eq!(busy, [why.clone(), why]);
}

/// Benches keep their tab order however they are shown, and each keeps
/// its own station and take.
#[test]
fn benches_keep_their_order_and_their_own_takes() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    assert_eq!(app.add_bench(2), Some(2));
    assert_eq!(app.add_bench(2), None, "one bench a station");
    assert_eq!(app.add_bench(3), None, "no such station");
    app.with_bench(1, |a| a.bench.take.watch = "One".into());
    app.with_bench(2, |a| a.bench.take.watch = "Two".into());
    let order = |a: &mut TimegrapherApp| -> Vec<(usize, String)> {
        (0..a.bench_count())
            .map(|i| {
                a.with_bench(i, |a| (a.bench.station, a.bench.take.watch.clone()))
                    .unwrap()
            })
            .collect()
    };
    let first = order(&mut app);
    for shown in [2, 0, 1, 2, 1, 0] {
        app.show_bench(shown);
        assert_eq!(app.bench.station, shown);
        assert_eq!(order(&mut app), first, "shown {shown}");
    }
    assert_eq!(first[2], (2, "Two".to_string()));
}

/// A new bench is read with the Settle, Measure, Ten Positions and Average
/// Over set now, listens on its station's own microphone, and a station a
/// bench listens for can't be removed; one before it moves the benches
/// after it down.
#[test]
fn a_new_bench_listens_on_its_station_with_the_settings_set_now() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_positions_times(30.0, 90.0);
    app.bench.test.ten_positions = true;
    app.set_average(AVERAGES[0]);
    app.add_station();
    app.add_station();
    app.stations[2].mic = Some("coreaudio:c".into());
    assert_eq!(app.add_bench(2), Some(1));
    let got = app
        .with_bench(1, |a| {
            (
                a.bench.session.settle_len(),
                a.bench.test.guided_measure_s,
                a.bench.test.ten_positions,
                a.bench.take.average_s,
                a.bench.recording.device.clone(),
            )
        })
        .unwrap();
    assert_eq!(
        got,
        (30.0, 90.0, true, AVERAGES[0], Some("coreaudio:c".into()))
    );
    // Picked on the bench, kept for the station.
    app.with_bench(1, |a| a.bench.recording.device = Some("coreaudio:d".into()));
    assert_eq!(app.stations_kept()[2].mic.as_deref(), Some("coreaudio:d"));
    app.remove_station(2);
    assert_eq!(app.stations.len(), 3, "its bench listens");
    app.remove_station(1);
    assert_eq!(app.stations.len(), 2);
    assert_eq!(app.with_bench(1, |a| a.bench.station), Some(1));
    assert_eq!(app.station_mic(1), Some("coreaudio:d"));
}

/// Quitting keeps a bench not on show's unsaved sound for the next start
/// to offer back, even when the bench on show's was let go at Close: that
/// answer was about the bench on show (#1862).
#[test]
fn quitting_keeps_a_bench_not_on_shows_sound() {
    let b = base("quit");
    let mut app = two_benches();
    let (b0, b1) = (b.join("0"), b.join("1"));
    let tx0 = listening(&mut app, 0, &b0);
    let tx1 = listening(&mut app, 1, &b1);
    for tx in [&tx0, &tx1] {
        for k in 0..500u64 {
            tx.send(Event::Audio(capture::Block {
                samples: vec![0.0; 960],
                at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k),
            }))
            .unwrap();
        }
    }
    let dirs: Vec<PathBuf> = (0..2)
        .map(|i| {
            app.with_bench(i, |a| {
                a.bench
                    .session
                    .recorder
                    .as_ref()
                    .unwrap()
                    .dir()
                    .to_path_buf()
            })
            .unwrap()
        })
        .collect();
    app.bench.keeping.quit_answered = Some(true);
    app.may_close = true;
    eframe::App::on_exit(&mut app, None);
    let there: Vec<bool> = dirs.iter().map(|d| d.exists()).collect();
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(there, [false, true]);
}

/// A move of the Watches folder holds every bench's writes, a bench not on
/// show's as well, and the takes every bench holds are kept out of the
/// WAV-to-FLAC keep at start-up (Felix 35 on #3040, #2718).
#[test]
fn library_wide_holds_cover_a_bench_not_on_show() {
    let mut app = two_benches();
    let to = std::env::temp_dir().join("otg-benches-moving-to");
    let (_tx, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((to.clone(), rx));
    let inside = to.join("Unsorted").join("takes").join("t");
    let held = [0, 1].map(|i| app.with_bench(i, |a| a.moving_holds(&inside)).unwrap());
    assert_eq!(held, [true, true], "both benches wait for the move");
    let take = std::env::temp_dir()
        .join("otg-benches-held")
        .join("2026-12-09 08.00");
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, take.clone(), m);
    });
    assert_eq!(app.takes_in_use(), [take]);
}

/// Each bench keeps the watch it was picked for: a bench not on show saves
/// into its own watch, never the one the Watches view picks for the bench
/// on show (Felix 35 on #3040).
#[test]
fn each_bench_keeps_its_own_watch() {
    let mut app = two_benches();
    app.watches_view.watch_open = Some("a".into());
    app.show_bench(1);
    assert_eq!(app.watches_view.watch_open, None, "the new bench has none");
    app.watches_view.watch_open = Some("b".into());
    app.show_bench(0);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some("a"));
    let hidden = app.with_bench(1, |a| a.watches_view.picked()).unwrap();
    assert_eq!(hidden.watch.as_deref(), Some("b"));
    assert_eq!(
        app.watches_view.watch_open.as_deref(),
        Some("a"),
        "put back"
    );
}

/// A stopped bench not on show, saved into a take: its paths follow a
/// move of the Watches folder, and a Delete of that take lets go of it,
/// as for the bench on show (Felix 35 on #3040).
#[test]
fn a_stopped_bench_not_on_show_follows_its_take() {
    let mut app = two_benches();
    let root = std::env::temp_dir().join("otg-benches-follow");
    let (from, to) = (root.join("Old"), root.join("New"));
    let rest = Path::new("Unsorted").join("takes").join("2026-12-09 08.00");
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, from.join(&rest), m);
    });
    app.paths_moved(&from, &to);
    let held = |a: &mut TimegrapherApp| a.with_bench(1, |a| a.take_held()).unwrap();
    assert_eq!(
        held(&mut app),
        Some(to.join(&rest)),
        "moved with the folder"
    );
    app.answer_take_ask(watches::Ask::Delete {
        take: to.join(&rest),
        bytes: 0,
    });
    assert_eq!(held(&mut app), None, "let go of before the delete");
}

/// What waits on a save on a bench not on show (its Stop's read, an ask)
/// goes ahead on the window's frames, as the bench on show's does, and
/// on that bench alone.
#[test]
fn a_bench_not_on_show_goes_on_with_what_waits_on_its_save() {
    let mut app = two_benches();
    app.with_bench(1, |a| {
        a.bench
            .keeping
            .after_save
            .push(Box::new(|a: &mut TimegrapherApp| {
                a.bench.take.watch = "asked".into()
            }));
    });
    app.tend_hidden_benches();
    let watches = [0, 1].map(|i| app.with_bench(i, |a| a.bench.take.watch.clone()).unwrap());
    assert_eq!(watches, [String::new(), "asked".to_string()]);
}

/// With Keep Awake on, a bench not on show listening to its microphone
/// holds the computer awake while the bench on show stands idle (#1830:
/// a hidden bench records).
#[test]
fn a_bench_not_on_show_listening_keeps_the_computer_awake() {
    let b = base("awake");
    let mut app = two_benches();
    app.keep_awake = true;
    assert!(!app.any_wants_awake(), "nothing listens yet");
    let _tx = listening(&mut app, 1, &b);
    let (shown, any) = (app.wants_awake(), app.any_wants_awake());
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert!(!shown && any, "shown {shown}, any {any}");
}

/// With no listening thread (it didn't start), the frames take in a bench
/// not on show's sound.
#[test]
fn without_the_listening_thread_the_frames_record_a_bench_not_on_show() {
    let b = base("no-thread");
    let mut app = two_benches();
    app.pump_fault = Some("refused".into());
    let tx = listening(&mut app, 1, &b);
    for k in 0..250u64 {
        tx.send(Event::Audio(capture::Block {
            samples: vec![0.0; 960],
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k),
        }))
        .unwrap();
    }
    for _ in 0..1000 {
        app.tend_hidden_benches();
        if recorded(&mut app)[1] >= 5.0 - 1e-6 {
            break;
        }
    }
    let saved = recorded(&mut app);
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(&b);
    assert!((saved[1] - 5.0).abs() < 1e-6, "{saved:?}");
}

/// Set Wind… on a take a bench not on show saved into is refused, as on
/// the bench on show: its next save would undo it.
#[test]
fn set_wind_is_refused_on_a_take_a_bench_not_on_show_holds() {
    let mut app = two_benches();
    let take = std::env::temp_dir()
        .join("otg-benches-wind")
        .join("2026-12-09 08.00");
    assert_eq!(app.take_wind_refused(&take), None);
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, take.clone(), m);
    });
    assert_eq!(
        app.take_wind_refused(&take).as_deref(),
        Some(crate::take_wind::HELD)
    );
}

/// A microphone picked for a station whose bench isn't on show goes to
/// that bench, and is kept for the station ([`TimegrapherApp::station_mic_mut`],
/// which the station's menu writes its pick through).
#[test]
fn a_mic_picked_for_a_bench_not_on_show_is_its_own() {
    let mut app = two_benches();
    *app.station_mic_mut(1) = Some("coreaudio:e".into());
    let device = app.with_bench(1, |a| a.bench.recording.device.clone());
    assert_eq!(device, Some(Some("coreaudio:e".into())));
    assert_eq!(app.stations_kept()[1].mic.as_deref(), Some("coreaudio:e"));
    assert_eq!(
        app.bench.recording.device, None,
        "the bench on show keeps its own"
    );
}

/// A take moved to another watch (Keep in a Watch…) that a stopped bench
/// not on show saved into: that bench's next save goes where it is now.
#[test]
fn a_take_moved_follows_on_a_bench_not_on_show() {
    let mut app = two_benches();
    let root = std::env::temp_dir().join("otg-benches-take-moved");
    let (from, to) = (root.join("Unsorted/takes/t"), root.join("W/takes/t"));
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, from.clone(), m);
    });
    app.take_moved(&from, &to);
    assert_eq!(app.with_bench(1, |a| a.take_held()), Some(Some(to)));
}

/// A bench stopped while not on show reads its take whole on the window's
/// frames ([`TimegrapherApp::bench_frame`]), as the bench on show does.
#[test]
fn a_bench_not_on_show_reads_its_stopped_take_whole() {
    let b = base("stop-read");
    let mut app = two_benches();
    let tx = listening(&mut app, 1, &b);
    send_watch(&tx, 28800, 20.0);
    while app.pump_bench(1).unwrap() > 0 {}
    app.with_bench(1, TimegrapherApp::stop);
    let t = Instant::now();
    while app
        .with_bench(1, |a| a.stop_read_waits().is_some())
        .unwrap()
    {
        app.tend_hidden_benches();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    app.tend_hidden_benches();
    let read = app.with_bench(1, |a| a.stopped_take().is_some()).unwrap();
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(&b);
    assert!(read, "the take stopped is read whole");
}

/// A station whose bench listens while not on show is listening: its
/// stand isn't wiggled (#3030, Pairing).
#[test]
fn a_station_listening_on_a_bench_not_on_show_is_listening() {
    let b = base("stand-listening");
    let mut app = two_benches();
    assert!(!app.station_listening(1));
    let _tx = listening(&mut app, 1, &b);
    let listening = [0, 1].map(|i| app.station_listening(i));
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(listening, [false, true]);
}

/// `seconds` of silence in 20 ms blocks, stamped as heard from `from` on,
/// with a jump of `gap_ms` after the first half.
fn send_heard(tx: &Sender<Event>, from: std::time::SystemTime, seconds: u64, gap_ms: u64) {
    let n = seconds * 50;
    for k in 0..n {
        let jump = if k >= n / 2 { gap_ms } else { 0 };
        tx.send(Event::Audio(capture::Block {
            samples: vec![0.0; 960],
            at: from + Duration::from_millis(20 * k + jump),
        }))
        .unwrap();
    }
}

/// The soak log's figures for each bench (#1862 M4): its station, input,
/// whether it listens, the sound its take holds, and its input's breaks,
/// lost sound and backlog since the last line, which a line takes. Over
/// two lines, the sound recovered is the take's gain over the time
/// listened.
#[test]
fn the_soak_log_notes_each_bench() {
    let b = base("soak");
    let mut app = two_benches();
    let (b0, b1) = (b.join("0"), b.join("1"));
    let tx0 = listening(&mut app, 0, &b0);
    let tx1 = listening(&mut app, 1, &b1);
    let heard = std::time::SystemTime::now() - Duration::from_secs(30);
    send_heard(&tx0, heard, 10, 0);
    send_heard(&tx1, heard, 10, 1000);
    for i in 0..app.bench_count() {
        while app.pump_bench(i).unwrap() > 0 {}
    }
    let rows = app.soak_rows();
    let at = |i: usize| {
        (
            rows[i].tab.as_str(),
            rows[i].listening,
            rows[i].counts.breaks,
        )
    };
    assert_eq!(
        (at(0), at(1)),
        (("Station 1", true, 0), ("Station 2", true, 1))
    );
    assert!((rows[0].kept_s - 10.0).abs() < 1e-6, "{rows:?}");
    assert!((rows[1].counts.lost_s - 1.0).abs() < 0.1, "{rows:?}");
    // Heard 30 s ago, taken in now: about 30 s behind at most.
    assert!(
        (rows[0].counts.most_behind_s - 30.0).abs() < 5.0,
        "{rows:?}"
    );
    assert!(
        app.soak_rows()
            .iter()
            .all(|r| r.counts == Default::default()),
        "taken"
    );
    let mut soak = crate::soak::Soak::to(b.join("soak.jsonl"));
    let t = Instant::now();
    let line = soak.line(&rows, vec![30.0, 10.0, 20.0], t);
    assert_eq!(line["frames"], 3);
    assert_eq!(line["frame_ms_max"], 30.0);
    assert_eq!(line["benches"][1]["breaks"], 1);
    assert_eq!(line["benches"][0]["listened_s"], 0.0);
    assert!(line["benches"][0]["recovered"].is_null());
    // 10 s on: bench 1 kept all 10 s heard, bench 2 half.
    send_heard(&tx0, heard + Duration::from_secs(10), 10, 0);
    send_heard(&tx1, heard + Duration::from_secs(11), 5, 0);
    for i in 0..app.bench_count() {
        while app.pump_bench(i).unwrap() > 0 {}
    }
    let rows = app.soak_rows();
    let line = soak.line(&rows, Vec::new(), t + Duration::from_secs(10));
    assert_eq!(line["frames"], 0);
    assert!(line["frame_ms_p95"].is_null());
    let recovered = |i: usize| line["benches"][i]["recovered"].as_f64().unwrap();
    assert!((recovered(0) - 1.0).abs() < 1e-6, "{line}");
    assert!((recovered(1) - 0.5).abs() < 1e-6, "{line}");
    #[cfg(target_os = "linux")]
    assert!(line["rss_bytes"].as_u64().is_some_and(|r| r > 0), "{line}");
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
}

/// The soak log writes one line once [`crate::soak::EVERY`] has passed
/// since the last, and none before.
#[test]
fn the_soak_log_writes_a_line_each_interval() {
    let b = base("soak-tick");
    std::fs::create_dir_all(&b).unwrap();
    let path = b.join("soak.jsonl");
    let app = std::sync::Mutex::new(two_benches());
    let mut soak = crate::soak::Soak::to(path.clone());
    let t = Instant::now();
    let lines = || std::fs::read_to_string(&path).map_or(0, |s| s.lines().count());
    soak.tick(&app, t);
    assert_eq!(lines(), 0, "too soon");
    let next = t + crate::soak::EVERY;
    soak.tick(&app, next);
    assert_eq!(lines(), 1);
    soak.tick(&app, next);
    assert_eq!(lines(), 1, "once per interval");
    soak.tick(&app, next + crate::soak::EVERY);
    assert_eq!(lines(), 2);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
}

/// A take's own tab is no station in the soak log: it is named by its
/// tab, with no station, and leaves Station 1's time listened alone, so
/// Station 1 listening beside it reads 10 s listened, all recovered.
#[test]
fn a_take_tab_is_no_station_in_the_soak_log() {
    let b = base("soak-take");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let tx = listening(&mut app, 0, &b.join("0"));
    let tab = app.add_take_bench(&b.join("a take"));
    let heard = std::time::SystemTime::now() - Duration::from_secs(30);
    let mut soak = crate::soak::Soak::to(b.join("soak.jsonl"));
    let t = Instant::now();
    send_heard(&tx, heard, 10, 0);
    while app.pump_bench(0).unwrap() > 0 {}
    let rows = app.soak_rows();
    assert_eq!(rows[0].station, Some((0, "Station 1".to_string())));
    assert_eq!(rows[tab].station, None);
    assert_ne!(rows[tab].tab, "Station 1");
    let _ = soak.line(&rows, Vec::new(), t);
    send_heard(&tx, heard + Duration::from_secs(10), 10, 0);
    while app.pump_bench(0).unwrap() > 0 {}
    let line = soak.line(&app.soak_rows(), Vec::new(), t + Duration::from_secs(10));
    let s1 = &line["benches"][0];
    assert_eq!(
        (s1["listened_s"].as_f64(), s1["recovered"].as_f64()),
        (Some(10.0), Some(1.0)),
        "{line}"
    );
    assert!(line["benches"][tab]["station"].is_null(), "{line}");
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
}

/// Only the station on show is heard (#3240): with two benches listening
/// and the headphones on, switching tab lets the bench left fall silent
/// and opens them on the one now shown, on the same output and volume.
#[test]
fn the_headphones_follow_the_station_on_show() {
    let base = std::env::temp_dir().join(format!("tg-app-ears-{}", std::process::id()));
    let mut app = two_benches();
    let _tx0 = listening(&mut app, 0, &base.join("0"));
    let _tx1 = listening(&mut app, 1, &base.join("1"));
    let ears = &mut app.bench.recording.hearing;
    ears.set_output(Some("phones".into()));
    ears.set_percent(65.0);
    ears.on = true;
    let opens = || super::recording::hearing::OPENS.with(std::cell::Cell::get);
    let before = opens();
    app.tend_hearing();
    assert!(app.bench.recording.hearing.playing());
    assert_eq!(opens(), before + 1);
    app.show_bench(1);
    let left = app.with_bench(0, |a| a.bench.recording.hearing.playing());
    assert_eq!(left, Some(false), "the bench left is still heard");
    app.tend_hearing();
    let shown = &app.bench.recording.hearing;
    assert!(shown.on && shown.playing(), "the bench on show isn't heard");
    // Opened afresh on the shown bench's microphone, not the one left.
    assert_eq!(opens(), before + 2, "still hearing the bench left");
    assert_eq!(shown.output.as_deref(), Some("phones"));
    assert_eq!(shown.percent(), 65);
    // And back again.
    app.show_bench(0);
    app.tend_hearing();
    assert!(app.bench.recording.hearing.playing());
    let left = app.with_bench(1, |a| a.bench.recording.hearing.playing());
    assert_eq!(left, Some(false));
    for i in 0..2 {
        app.with_bench(i, |a| a.bench.recording.capture = None);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Turning to another station's tab, the reading cards' sparklines draw
/// that station's own seconds, never those read for the station left,
/// though both takes' [`Revision`]s stand at the same counts.
#[test]
fn each_stations_sparklines_are_its_own() {
    let b = base("sparks");
    let mut app = two_benches();
    let (b0, b1) = (b.join("0"), b.join("1"));
    let tx0 = listening(&mut app, 0, &b0);
    let tx1 = listening(&mut app, 1, &b1);
    send_watch_at(&tx0, 21600, 40.0, 60.0);
    send_watch_at(&tx1, 28800, 40.0, -60.0);
    for i in 0..app.bench_count() {
        while app.pump_bench(i).unwrap() > 0 {}
        // Until the first chunk is read again the figures come from reads in the background,
        // which end where they may: read to the end here, as a stop does.
        app.with_bench(i, |a| {
            a.bench.recording.live.as_mut().unwrap().read_as_file_now();
        });
    }
    // The counters start alike on every bench and move with its own take,
    // so two stations' can stand at the same counts.
    let rev = app.bench.take.rev;
    app.with_bench(1, |a| a.bench.take.rev = rev);
    let last = |app: &TimegrapherApp| {
        let r = app.card_reading().expect("a reading");
        let trend = app.spark_trend(&r);
        trend[trend.len() - 2].rate_s_per_day.expect("a rate")
    };
    let first = last(&app);
    app.show_bench(1);
    let second = last(&app);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert!((first - 60.0).abs() < 5.0, "{first}");
    assert!((second + 60.0).abs() < 5.0, "{second}");
}

/// A kept clock forgotten in Settings stops correcting every bench on its
/// input, not only the one on show; another input's stays, and so does a
/// clock measured from the recording's own USB lines (#3428). Run in a
/// child process for its own settings folder.
#[test]
fn a_forgotten_clock_corrects_no_bench() {
    const MARKER: &str = "TIMEGRAPHER_BENCHES_FORGET_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        let root = base("forget");
        std::fs::create_dir_all(&root).unwrap();
        let test = module_path!().split_once("::").unwrap().1;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!("{test}::a_forgotten_clock_corrects_no_bench"),
            ])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let out = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && out.contains("1 passed"), "{out}");
        return;
    }
    let kept = |id: &str| clockstore::DeviceClock {
        device: "USB Audio".into(),
        id: Some(id.into()),
        port: None,
        ppm: 20.0,
        ppm_sd: Some(0.2),
        span_s: 1200.0,
        measured_utc: "2026-12-20T00:00:00Z".into(),
        source: "measure".into(),
    };
    let (gone, other) = (kept("alsa:hw:A"), kept("alsa:hw:B"));
    // The clock each bench's rate is on, as its frame leaves it.
    let ppm = |app: &mut TimegrapherApp| {
        [0, 1].map(|i| {
            app.with_bench(i, |a| {
                a.follow_live_usb();
                a.bench.take.take_clock.as_ref().map(|c| c.ppm)
            })
            .unwrap()
        })
    };
    // Station 1 reads on the clock forgotten; station 2, on show, on
    // another input's, then on the same one.
    for (shown, after) in [(&other, Some(20.0)), (&gone, None)] {
        let mut app = two_benches();
        for (i, clock) in [(0, &gone), (1, shown)] {
            app.with_bench(i, |a| {
                a.reset_session(48000, "test".into());
                a.bench.recording.live_usb = Some(live_usb::LiveUsb::new(48000));
                a.put_input_clock(Some(clock.clone()));
            });
        }
        app.show_bench(1);
        assert_eq!(ppm(&mut app), [Some(20.0); 2]);
        app.forget_clock(&gone);
        assert_eq!(ppm(&mut app), [None, after]);
    }
    // A hidden bench already on its USB lines' clock, with nothing new to
    // follow, stays on it.
    let mut app = two_benches();
    app.reset_session(48000, "test".into());
    app.bench.recording.live_usb = None;
    app.put_input_clock(Some(gone.clone()));
    app.put_take_clock(
        timegrapher_core::take::clock(None, 0, 0, Some(-12.0), Some(20.0), 60.0).unwrap(),
        None,
    );
    app.show_bench(1);
    app.forget_clock(&gone);
    assert_eq!(ppm(&mut app), [Some(-12.0), None]);
}

/// A watch lifted off drops live's template; the charts' points are left as they were read, not
/// worked out again over the whole take, which would hold the app for seconds on a long one.
#[test]
fn a_watch_lifted_off_leaves_the_charts_points_as_read() {
    let b = base("lifted");
    let mut app = two_benches();
    let tx = listening(&mut app, 0, &b);
    let c = SynthConfig {
        // Past the first chunk read again, which takes over about a minute in.
        duration_s: 70.0,
        ..Default::default()
    };
    let watch = generate(&c, |_| 270.0, |_| 0.0).samples;
    let mut r = timegrapher_core::synth::Rng::new(9);
    let empty: Vec<f32> = (0..30 * 48000)
        .map(|_| (r.normal() * 0.002) as f32)
        .collect();
    let mut at = 1.0;
    let mut hear = |app: &mut TimegrapherApp, sound: &[f32]| {
        for part in sound.chunks(9600) {
            at += 0.2;
            tx.send(Event::Audio(capture::Block {
                samples: part.to_vec(),
                at: std::time::UNIX_EPOCH + Duration::from_secs_f64(at),
            }))
            .unwrap();
            app.pump_bench(0);
        }
    };
    let seen = |app: &mut TimegrapherApp| {
        app.with_bench(0, |a| a.bench.recording.rebuild_seen.switch_s)
            .unwrap()
    };
    hear(&mut app, &watch);
    assert!(seen(&mut app).is_some(), "no template took over");
    // A mark on the first point: a fresh read of the run would lose it.
    app.with_bench(0, |a| a.bench.results.trend[0].t = 0.001);
    hear(&mut app, &empty);
    assert_eq!(seen(&mut app), None, "the beat was never lost");
    let marked =
        |app: &mut TimegrapherApp| app.with_bench(0, |a| a.bench.results.trend[0].t) == Some(0.001);
    assert!(marked(&mut app), "the whole run was read again");
    // Put back, the watch is found again and its readings carry on after the ones kept.
    hear(&mut app, &watch);
    app.with_bench(0, |a| {
        let (trend, live) = (&a.bench.results.trend, a.bench.recording.live.as_ref());
        assert!(trend.windows(2).all(|w| w[0].t < w[1].t));
        let last = trend.last().unwrap();
        assert!(last.heard && last.t > live.unwrap().duration_s() - 1.0);
        assert!((last.rate_s_per_day.unwrap() - 5.0).abs() < 1.0, "{last:?}");
        assert!(
            (last.amplitude_deg.unwrap() - 270.0).abs() < 5.0,
            "{last:?}"
        );
    });
    assert!(
        marked(&mut app),
        "the whole run was read again on its return"
    );
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
}

/// A watch lifted off and put back while the charts' whole run is being read in the background:
/// when its template takes over, only the points since it came back are read there and then, and
/// the run is read again in the background, never under the app's lock (#3820).
#[test]
fn a_watch_put_back_while_the_run_is_read_leaves_the_run_to_the_background() {
    let b = base("put-back");
    let mut app = two_benches();
    let tx = listening(&mut app, 0, &b);
    let c = SynthConfig {
        // Past the first chunk read again, which takes over about a minute in.
        duration_s: 70.0,
        ..Default::default()
    };
    let watch = generate(&c, |_| 270.0, |_| 0.0).samples;
    let mut r = timegrapher_core::synth::Rng::new(9);
    let empty: Vec<f32> = (0..30 * 48000)
        .map(|_| (r.normal() * 0.002) as f32)
        .collect();
    let mut at = 1.0;
    let mut hear = |app: &mut TimegrapherApp, sound: &[f32]| {
        for part in sound.chunks(9600) {
            at += 0.2;
            tx.send(Event::Audio(capture::Block {
                samples: part.to_vec(),
                at: std::time::UNIX_EPOCH + Duration::from_secs_f64(at),
            }))
            .unwrap();
            app.pump_bench(0);
        }
    };
    let seen = |app: &mut TimegrapherApp| {
        app.with_bench(0, |a| a.bench.recording.rebuild_seen.switch_s)
            .unwrap()
    };
    hear(&mut app, &watch);
    hear(&mut app, &empty);
    assert_eq!(seen(&mut app), None, "the beat was never lost");
    let (first, rest) = watch.split_at(30 * 48000);
    hear(&mut app, first);
    assert_eq!(
        seen(&mut app),
        None,
        "taken over before a run was asked for"
    );
    // A whole run asked for, still being read as the template takes over, and a mark on the
    // first point: a read of the run here would lose it.
    let ctx = tests::themed();
    let (done, held) = std::sync::mpsc::channel::<()>();
    app.with_bench(0, |a| {
        a.bench.results.trend[0].t = 0.001;
        a.bench.results.bg.trend = Some(take_reads::Job::start(a.trend_now(), &ctx, move || {
            let _ = held.recv();
            (Vec::new(), 0.0)
        }));
    });
    hear(&mut app, rest);
    assert!(seen(&mut app).is_some(), "no template took over");
    app.with_bench(0, |a| {
        assert_eq!(a.bench.results.trend[0].t, 0.001, "read under the lock");
        assert!(a.bench.results.bg.trend.is_none(), "the old run still read");
        assert!(!a.trend_current(), "the run is never read again");
        a.refresh_trend_shown(&ctx);
        assert!(a.bench.results.bg.trend.is_some(), "not in the background");
    });
    drop((done, app));
    let _ = std::fs::remove_dir_all(&b);
}

/// Bench `i`'s save under way held until the returned sender is dropped,
/// as a long take's is.
fn hold_save(app: &mut TimegrapherApp, i: usize) -> Sender<()> {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    app.with_bench(i, |a| {
        let s = a.bench.keeping.saving.as_mut().expect("a save under way");
        let ended = std::thread::spawn(|| Err(std::io::Error::other("held")));
        let write = std::mem::replace(&mut s.thread, ended);
        s.thread = std::thread::spawn(move || {
            let _ = rx.recv();
            write.join().unwrap()
        });
    });
    tx
}

/// The takes kept in the watch `name` under `root`.
fn takes_of(root: &Path, name: &str) -> Vec<PathBuf> {
    let dir = std::fs::read_dir(root.join(name).join(library::TAKES));
    (dir.into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// A Watches folder in `b` with a Daytona (lift 52) and a Reverso (44),
/// and the Reverso's id.
fn daytona_and_reverso(b: &Path) -> (PathBuf, String) {
    let root = b.join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    for (name, lift) in [("Daytona", 52.0), ("Reverso", 44.0)] {
        let mut w = library::Watch::new(name);
        w.lift = Some(lift);
        lib.add(&w).unwrap();
    }
    let mut w = lib.find("Reverso").unwrap().watch.clone();
    (w.bph, w.calibre) = (Some(28_800), Some("Test 1".into()));
    lib.update(&w).unwrap();
    (root, w.id)
}

/// The watch, its calibre, the lift angle and whether it is known, as
/// `take`'s session file has them.
fn filed(take: &Path) -> (String, String, f64, bool) {
    let (m, _) = read_manifest(take).unwrap().unwrap();
    let known = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    let known = known.contains("lift_known = true");
    let calibre = m.calibre.unwrap_or_default();
    (m.watch.unwrap(), calibre, m.lift.unwrap(), known)
}

/// [`filed`] for a take in Reverso, with the lift angle known.
fn as_reverso(lift: f64) -> (String, String, f64, bool) {
    ("Reverso".into(), "Test 1".into(), lift, true)
}

/// A take still being saved, on a station not on show, is neither moved
/// nor deleted under the save, which would put it back: a move waits for
/// it, and a Delete is refused with nothing let go of. Moved, it is in the
/// new watch alone and whole, and its station reads it with that watch's
/// settings (#3663).
#[test]
fn a_take_being_saved_is_moved_or_deleted_only_once_saved() {
    let b = base("saving");
    let (root, reverso) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let tx = listening(&mut app, 1, &b);
    send_watch(&tx, 28_800, 12.0);
    let daytona = root.join("Daytona").join(library::TAKES);
    app.with_bench(1, |a| {
        while a.poll_for(Duration::from_secs(5)) > 0 {}
        a.bench.recording.capture = None;
        a.bench.take.watch = "Daytona".into();
        a.stop();
        a.save_into(&daytona);
    });
    let held = hold_save(&mut app, 1);
    let take = app
        .with_bench(1, |a| a.bench.keeping.saving.as_ref().unwrap().dest.clone())
        .unwrap();
    let name = file_name(&take);

    let said = |app: &mut TimegrapherApp| app.message.take().map(|m| m.0);
    app.move_take(&take, &reverso);
    assert_eq!(
        said(&mut app),
        Some(format!("\"{name}\" moves to Reverso once it is saved."))
    );
    app.move_when_read();
    assert!(!app.watches_view.moves_waiting.is_empty(), "still waits");
    assert!(app.repaint_every().is_some(), "draws on, to move it");
    assert_eq!(takes_of(&root, "Reverso"), [] as [PathBuf; 0]);
    let delete = |take: &Path| watches::Ask::Delete {
        take: take.to_path_buf(),
        bytes: 0,
    };
    let refused = |app: &mut TimegrapherApp, why: &str| {
        app.answer_take_ask(delete(&take));
        assert!(said(app).is_some_and(|m| m.starts_with(why)));
        app.answer_take_ask(watches::Ask::Keep {
            take: take.clone(),
            bytes: 0,
            sound: 0,
        });
        assert!(said(app).is_some_and(|m| m.starts_with(why)));
        assert!(app.bench.keeping.take_keep.is_none());
        app.with_bench(1, |a| {
            assert!(a.bench.recording.live.is_some(), "the bench keeps its take");
            assert!(a.bench.session.recorder.is_some());
        });
    };
    refused(&mut app, "This take is still being saved.");

    drop(held);
    app.with_bench(1, TimegrapherApp::wait_for_save);
    app.watches_view.take_readings.set_now(Some(take.clone()));
    refused(&mut app, "This take is being read");
    app.watches_view.take_readings.set_now(None);
    // Its own figures are read next, and the move waits for those too.
    let began = Instant::now();
    while !app.watches_view.moves_waiting.is_empty() && began.elapsed().as_secs() < 300 {
        app.poll();
        app.tend_hidden_benches();
        app.move_when_read();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(takes_of(&root, "Daytona"), [] as [PathBuf; 0]);
    let to = takes_of(&root, "Reverso");
    assert_eq!(to.len(), 1, "{:?}", app.message);
    assert!(to[0].join(MANIFEST).is_file());
    app.with_bench(1, |a| {
        let began = Instant::now();
        while a.bench.recording.batch.is_some() && began.elapsed().as_secs() < 300 {
            a.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(a.bench.take.watch, "Reverso");
        assert_eq!(a.bench.take.lift_deg, 44.0);
        assert!(!a.metadata_unsaved(), "nothing left to save over it");
    });
    app.answer_take_ask(delete(&to[0]));
    app.with_bench(1, TimegrapherApp::wait_for_save);
    assert_eq!(takes_of(&root, "Reverso"), [] as [PathBuf; 0]);
    let _ = std::fs::remove_dir_all(&b);
}

/// A Stop's save waiting behind the one being written counts too: the
/// take isn't free between them (#3663).
#[test]
fn a_take_with_a_save_waiting_is_still_being_saved() {
    let mut app = two_benches();
    let take = std::env::temp_dir().join("Takes").join("2026-12-23 08.00");
    app.with_bench(1, |a| {
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, take.clone(), m);
        a.bench.keeping.after_save.push(Box::new(|_| {}));
    });
    let ends = |app: &mut TimegrapherApp| app.take_refusal(&take, false).map(|r| r.ends);
    assert_eq!(ends(&mut app), Some(true));
    app.tend_hidden_benches();
    assert_eq!(ends(&mut app), None);
}

/// A take Keep in a Watch files waits for what any station holds, not only
/// the one on show; between it and Move To the last asked for wins; and
/// "Filed" never covers a failure on show (#4300).
#[test]
fn a_take_to_be_filed_waits_for_every_station_and_the_last_ask_wins() {
    let b = base("file-waits");
    let (root, reverso) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let Ok(Some(l)) = &app.library else {
        unreachable!()
    };
    let (unsorted, daytona) = (
        l.unsorted_dir().unwrap(),
        l.find("Daytona").unwrap().watch.id.clone(),
    );
    let kept = |t: &str| {
        let take = unsorted.join(format!("2026-12-23 {t}"));
        std::fs::create_dir_all(&take).unwrap();
        let entry = "[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
        std::fs::write(take.join(MANIFEST), entry).unwrap();
        take
    };
    // Held by the station not on show, on whose take it was asked.
    let hold = |app: &mut TimegrapherApp, take: &Path| {
        app.with_bench(1, |x| {
            let m = x.bench.session.metadata_snapshot(x.save_metadata());
            x.bench.session.mark_saved(1.0, take.into(), m);
            x.bench.keeping.after_save.push(Box::new(|_| {}));
        });
    };
    let free = |app: &mut TimegrapherApp| {
        app.with_bench(1, |x| x.bench.keeping.after_save.clear());
    };
    // A frame's part in it.
    let tick = |app: &mut TimegrapherApp| {
        app.move_when_read();
        app.file_when_read(false);
    };
    let is_in = |watch: &str, take: &Path| {
        let dir = root.join(watch).join(library::TAKES);
        dir.join(file_name(take)).exists()
    };

    let a = kept("08.00");
    hold(&mut app, &a);
    app.with_bench(1, |x| x.file_take(&a, &reverso));
    tick(&mut app);
    assert!(a.exists(), "the other station still holds it");
    free(&mut app);
    app.error("Saving the recording failed".into());
    tick(&mut app);
    assert!(is_in("Reverso", &a), "{:?}", app.message);
    let said = app.message.take();
    assert_eq!(said, Some(("Saving the recording failed".into(), true)));

    // Keep in a Watch, then Move To.
    let c = kept("09.00");
    hold(&mut app, &c);
    app.with_bench(1, |x| x.file_take(&c, &reverso));
    app.move_take(&c, &daytona);
    app.file_when_read(true);
    assert!(c.exists(), "a quit doesn't file it under the first");
    free(&mut app);
    tick(&mut app);
    assert!(is_in("Daytona", &c) && !is_in("Reverso", &c));
    assert!(!app.message.take().unwrap().1);

    // Move To, then Keep in a Watch.
    let d = kept("10.00");
    hold(&mut app, &d);
    app.move_take(&d, &daytona);
    app.with_bench(1, |x| x.file_take(&d, &reverso));
    free(&mut app);
    tick(&mut app);
    assert!(is_in("Reverso", &d) && !is_in("Daytona", &d));
    assert!(!app.message.take().unwrap().1);

    // Free just before Move To, which moves it at once: nothing is left
    // to file.
    let e = kept("11.00");
    hold(&mut app, &e);
    app.with_bench(1, |x| x.file_take(&e, &reverso));
    free(&mut app);
    app.move_take(&e, &daytona);
    tick(&mut app);
    assert!(is_in("Daytona", &e) && !is_in("Reverso", &e));
    assert!(!app.message.take().unwrap().1);
    let _ = std::fs::remove_dir_all(&b);
}

/// Two takes asked to move while each is busy, one with its save and one
/// with its read for the list, both move once they are free, and the one
/// only the person can free says it stays, last (#3678).
#[test]
fn every_take_asked_to_move_while_busy_moves_once_free() {
    let b = base("two-moves");
    let (root, reverso) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let [a, c, d] = ["08.00", "09.00", "10.00"].map(|t| {
        let take = (root.join("Daytona").join(library::TAKES)).join(format!("2026-12-23 {t}"));
        std::fs::create_dir_all(&take).unwrap();
        let entry = "watch = \"Daytona\"\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
        std::fs::write(take.join(MANIFEST), entry).unwrap();
        take
    });
    let saving = |app: &mut TimegrapherApp, take: &Path| {
        app.with_bench(1, |x| {
            let m = x.bench.session.metadata_snapshot(x.save_metadata());
            x.bench.session.mark_saved(1.0, take.into(), m);
            x.bench.keeping.after_save.push(Box::new(|_| {}));
        });
    };
    saving(&mut app, &a);
    app.move_take(&a, "");
    app.move_take(&a, &reverso);
    app.watches_view.take_readings.set_now(Some(c.clone()));
    app.move_take(&c, &reverso);
    let waiting = app.watches_view.moves_waiting.clone();
    assert_eq!(waiting, [&a, &c].map(|t| (t.clone(), reverso.clone())));
    app.with_bench(1, |x| x.bench.keeping.after_save.clear());
    app.move_when_read();
    assert_eq!(takes_of(&root, "Reverso").len(), 1, "{:?}", app.message);
    assert_eq!(app.watches_view.moves_waiting, waiting[1..], "still read");

    saving(&mut app, &d);
    app.move_take(&d, &reverso);
    app.watches_view.moves_waiting.reverse();
    app.with_bench(1, |x| x.bench.keeping.after_save.clear());
    app.watches_view.take_readings.set_now(None);
    app.bench.keeping.opened_path = d.join("take_part01-001.wav").display().to_string();
    let (capture, _tx) = super::tests::quiet_input(&b);
    app.bench.recording.capture = Some(capture);
    app.move_when_read();
    assert_eq!(app.watches_view.moves_waiting, []);
    assert_eq!(takes_of(&root, "Reverso").len(), 2);
    let said = app.message.clone().unwrap();
    assert!(
        said.0
            .starts_with("\"2026-12-23 10.00\" didn't move to Reverso."),
        "{said:?}"
    );
    assert_eq!(takes_of(&root, "Daytona"), [d]);
    let _ = std::fs::remove_dir_all(&b);
}

/// A save that fails stays said: the move waiting for it is off, and the
/// take stays where it is (#3663).
#[test]
fn a_failed_save_calls_off_the_move_waiting_for_it() {
    let mut app = two_benches();
    let take = std::env::temp_dir().join("Takes").join("2026-12-23 09.00");
    let failed = "Saving the recording failed: No space left";
    for (dest, waits) in [
        (take.join("other"), false),
        (take.with_extension("2"), true),
    ] {
        app.watches_view.moves_waiting = vec![(take.clone(), String::new())];
        app.with_bench(1, |a| {
            a.save_failed(Streamed::No, &dest, "No space left".into())
        });
        assert_eq!(!app.watches_view.moves_waiting.is_empty(), waits);
        assert_eq!(app.message.as_ref().map(|m| m.0.as_str()), Some(failed));
    }
}

/// A take moved while its station, on show or not, holds what the take
/// lacks keeps it: sound a failed save left out, or a mask and a position
/// changed since. It takes its new watch's settings, though the take's own
/// file couldn't be given them (a full disk), and Save Again writes them all
/// into the take where it is now (#3669, Walter 299).
#[test]
fn a_move_keeps_what_its_station_has_not_saved() {
    let ways = [(true, false), (true, true), (false, false), (false, true)];
    for (station, (sound, damaged)) in [0, 1].into_iter().flat_map(|s| ways.map(|w| (s, w))) {
        let what = format!("station {station}, sound {sound}, damaged {damaged}");
        let b = base(&format!("left-out-{station}-{sound}-{damaged}"));
        let (root, reverso) = daytona_and_reverso(&b);
        let mut app = two_benches();
        app.use_library(Some(root.clone()));
        let tx = listening(&mut app, station, &b);
        let daytona = root.join("Daytona").join(library::TAKES);
        send_watch(&tx, 28_800, 6.0);
        let take = app.with_bench(station, |a| {
            while a.poll_for(Duration::from_secs(5)) > 0 {}
            a.bench.take.watch = "Daytona".into();
            a.save_into(&daytona);
            a.wait_for_save();
            a.bench.session.saved_to().unwrap().to_path_buf()
        });
        let take = take.unwrap();
        if sound {
            send_watch(&tx, 28_800, 9.0);
        }
        let mask = vec![(1.0, 2.5)];
        let left = app.with_bench(station, |a| {
            while a.poll_for(Duration::from_secs(5)) > 0 {}
            a.stop();
            if sound {
                a.save_failed(Streamed::No, &take, "No space left".into());
            } else {
                a.change_position(Position::from_name("CU").unwrap());
                a.put_masked(mask.clone());
            }
            // Only the move may start it again.
            a.bench.results.bg.stop_read = None;
            a.unsaved_s()
        });
        assert_eq!(left.unwrap() > 8.0, sound, "{what}: {left:?}");
        let bytes = |take: &Path| -> u64 {
            (std::fs::read_dir(take).unwrap().flatten())
                .filter(|e| e.file_name().to_string_lossy().starts_with("audio-"))
                .map(|e| e.metadata().unwrap().len())
                .sum()
        };
        let was = bytes(&take);
        // The take can't be filed, as on a disk with no room (Walter 299).
        let damage = |take: &Path| {
            if damaged {
                std::fs::write(take.join(MANIFEST), "[not").unwrap();
            }
        };
        damage(&take);
        app.move_take(&take, &reverso);
        let to = takes_of(&root, "Reverso");
        assert_eq!(to.len(), 1, "{what}: {:?}", app.message);
        assert_eq!(
            app.message.as_ref().unwrap().1,
            damaged,
            "{:?}",
            app.message
        );
        app.with_bench(station, |a| {
            assert_eq!(Some(a.unsaved_s()), left, "{what}");
            assert_eq!(a.bench.session.saved_to(), Some(to[0].as_path()));
            assert_eq!(a.bench.take.lift_deg, 44.0, "{what}");
            assert_eq!(a.bench.take.bph, Some(28_800), "{what}");
            // Its sound is read with them, and the file it would be offered
            // back from after a crash has them too.
            assert!(a.bench.results.bg.stop_read.is_some(), "{what}");
            let kept = a.bench.session.recorder.as_ref().unwrap().dir();
            let kept = std::fs::read_to_string(kept.join("session.json")).unwrap();
            let kept: serde_json::Value = serde_json::from_str(&kept).unwrap();
            assert_eq!(kept["bph"], 28_800, "{what}: {kept}");
            if !sound {
                assert_eq!(a.bench.take.masked, mask, "{what}");
                assert_eq!(a.position_code(), "CU", "{what}");
                assert!(a.metadata_unsaved(), "{what}: still says so");
            }
            a.save_again();
            a.wait_for_save();
            assert_eq!(a.unsaved_s(), 0.0, "{what}: {:?}", a.message);
            assert!(!a.metadata_unsaved(), "{what}");
        });
        assert_eq!(filed(&to[0]), as_reverso(44.0), "{what}");
        if sound {
            // 6 s of the 15 before, as WAV; whole, it is FLAC, about two
            // thirds of that a second.
            assert!(2 * bytes(&to[0]) > 3 * was, "{} of {was}", bytes(&to[0]));
        } else {
            let toml = std::fs::read_to_string(to[0].join(MANIFEST)).unwrap();
            assert!(toml.contains("CU") && toml.contains("2.5"), "{toml}");
        }
        assert_eq!(takes_of(&root, "Daytona"), [] as [PathBuf; 0]);
        let _ = std::fs::remove_dir_all(&b);
    }
}

/// The Keep Analysis Only just asked for waits while `station` saves,
/// the window drawing on by itself to go on with it once that ends.
fn waits_for_its_save(app: &mut TimegrapherApp, station: usize) {
    // The save's end isn't read yet, so it is still being written.
    app.keep_when_saved();
    let ask = app.watches_view.keep_waiting.take();
    assert!(ask.is_some() && app.bench.keeping.take_keep.is_none());
    app.with_bench(station, |a| a.wait_for_save());
    // Till the readings are done too: nothing else draws the window then.
    let began = Instant::now();
    while app.repaint_every().is_some() {
        assert!(began.elapsed().as_secs() < 60, "still drawing by itself");
        one_window_frame(app);
        std::thread::sleep(Duration::from_millis(20));
    }
    app.watches_view.keep_waiting = ask;
    assert!(app.repaint_every().is_some());
}

/// Keep Analysis Only saves sound a failed save left out of the take
/// first, with no setting changed (#3983).
#[test]
fn keep_analysis_only_saves_the_sound_left_out_first() {
    let b = base("keep-left-out");
    let (root, _) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let tx = listening(&mut app, 1, &b);
    send_watch(&tx, 28_800, 6.0);
    let daytona = root.join("Daytona").join(library::TAKES);
    let hear = |a: &mut TimegrapherApp| while a.poll_for(Duration::from_secs(5)) > 0 {};
    app.with_bench(1, |a| {
        hear(a);
        a.bench.take.watch = "Daytona".into();
        a.save_into(&daytona);
        a.wait_for_save();
    });
    let take = takes_of(&root, "Daytona").remove(0);
    send_watch(&tx, 28_800, 9.0);
    app.with_bench(1, |a| {
        hear(a);
        a.stop();
        a.save_failed(Streamed::No, &take, "No space left".into());
        a.bench.results.bg.stop_read = None;
        assert!(a.unsaved_s() > 8.0 && !a.metadata_unsaved());
    });
    app.answer_take_ask(watches::Ask::Keep {
        take: take.clone(),
        bytes: 0,
        sound: 0,
    });
    waits_for_its_save(&mut app, 1);
    assert_eq!(app.with_bench(1, |a| a.unsaved_s()), Some(0.0));
    one_window_frame(&mut app);
    assert!(app.watches_view.keep_waiting.is_none());
    assert!(app.bench.keeping.take_keep.is_some(), "{:?}", app.message);
    let began = Instant::now();
    while app.bench.keeping.take_keep.is_some() && began.elapsed().as_secs() < 120 {
        app.poll_take_keep();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(checkpoint::is_kept(&take), "{:?}", app.message);
    let _ = std::fs::remove_dir_all(&b);
}

/// Keep Analysis Only deletes nothing of another take put in its take's
/// place while it read: that one keeps its sound, and the status line says
/// why (#4094).
#[test]
fn keep_analysis_only_leaves_another_take_put_in_its_place() {
    let b = base("keep-another");
    let (root, _) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let tx = listening(&mut app, 1, &b);
    send_watch(&tx, 28_800, 8.0);
    app.with_bench(1, |a| {
        while a.poll_for(Duration::from_secs(5)) > 0 {}
        a.stop();
        a.save_into(&root.join("Daytona").join(library::TAKES));
        a.wait_for_save();
    });
    let take = takes_of(&root, "Daytona").remove(0);
    app.start_take_keep(take.clone());
    // Its analysis is written, and the app hasn't looked yet.
    let (_, _, job) = app.bench.keeping.take_keep.as_mut().unwrap();
    let kept = job.rx.recv_timeout(Duration::from_secs(120)).unwrap();
    let (done, rx) = std::sync::mpsc::channel();
    done.send(kept).unwrap();
    job.rx = rx;
    timegrapher_core::recorder::rename_settled(&take, &b.join("moved")).unwrap();
    std::fs::create_dir(&take).unwrap();
    std::fs::write(take.join("other.wav"), "other sound").unwrap();
    std::fs::write(take.join(MANIFEST), "[[recording]]\nfile = \".\"\n").unwrap();
    app.poll_take_keep();
    assert!(app.bench.keeping.take_keep.is_none());
    assert!(take.join("other.wav").is_file() && !checkpoint::is_kept(&take));
    let (said, error) = app.message.clone().unwrap();
    assert!(
        error && said.contains("another take was put there"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&b);
}

/// A take whose save is written but not yet seen by the app is that
/// station's: opened then, it goes to the station's tab, so no second tab
/// saves its marks over the first's (#4095).
#[test]
fn a_take_whose_save_just_ended_is_not_opened_twice() {
    let b = base("just-saved");
    let mut app = two_benches();
    let tx = listening(&mut app, 1, &b);
    send_watch(&tx, 28_800, 8.0);
    let take = app.with_bench(1, |a| {
        while a.poll_for(Duration::from_secs(5)) > 0 {}
        a.stop();
        a.save_into(&b.join("takes"));
        let saving = a.bench.keeping.saving.as_ref().unwrap();
        let began = Instant::now();
        while !saving.thread.is_finished() && began.elapsed().as_secs() < 30 {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(saving.thread.is_finished() && a.bench.session.saved_to().is_none());
        saving.dest.clone()
    });
    app.open_recording(&take.unwrap(), true);
    assert_eq!(app.shown_at, 1, "{:?}", app.message);
    assert!(app.bench_at(0).take_on_show().is_none());
    let _ = std::fs::remove_dir_all(&b);
}

/// Keep Analysis Only on a take its station, on show or not, has changes
/// for saves them into it first, so the analysis kept has the lift angle
/// set last. Where they can't be saved, it says so, the take keeps its
/// sound and the station its change (#3983).
#[test]
fn keep_analysis_only_saves_what_its_station_has_not_saved() {
    for (station, fails) in [(0, false), (1, false), (1, true)] {
        let what = format!("station {station}, fails {fails}");
        let b = base(&format!("keep-unsaved-{station}-{fails}"));
        let (root, _) = daytona_and_reverso(&b);
        let mut app = two_benches();
        app.use_library(Some(root.clone()));
        let tx = listening(&mut app, station, &b);
        send_watch(&tx, 28_800, 12.0);
        let daytona = root.join("Daytona").join(library::TAKES);
        app.with_bench(station, |a| {
            while a.poll_for(Duration::from_secs(5)) > 0 {}
            a.bench.take.watch = "Daytona".into();
            a.stop();
            a.save_into(&daytona);
            a.wait_for_save();
            a.bench.results.bg.stop_read = None;
            a.set_lift(53.0);
            assert!(a.metadata_unsaved(), "{what}");
            if fails {
                // The recorder's own sound is gone: nothing to save from.
                let _ = std::fs::remove_dir_all(a.recording_dir().unwrap());
            }
        });
        let take = takes_of(&root, "Daytona").remove(0);
        assert_eq!(filed(&take).2, 52.0, "{what}");
        app.message = None;
        app.answer_take_ask(watches::Ask::Keep {
            take: take.clone(),
            bytes: 0,
            sound: 0,
        });
        assert!(app.watches_view.keep_waiting.is_some(), "{what}");
        if !fails {
            waits_for_its_save(&mut app, station);
        }
        one_window_frame(&mut app);
        assert!(app.watches_view.keep_waiting.is_none(), "{what}");
        assert_eq!(app.bench.keeping.take_keep.is_none(), fails, "{what}");
        let began = Instant::now();
        while app.bench.keeping.take_keep.is_some() && began.elapsed().as_secs() < 120 {
            app.poll_take_keep();
            std::thread::sleep(Duration::from_millis(20));
        }
        let said = app.message.clone().unwrap();
        assert_eq!(said.1, fails, "{what}: {said:?}");
        assert_eq!(checkpoint::is_kept(&take), !fails, "{what}: {said:?}");
        assert_eq!(filed(&take).2, if fails { 52.0 } else { 53.0 }, "{what}");
        let left = app.with_bench(station, |a| a.metadata_unsaved());
        assert_eq!(left, Some(fails), "{what}");
        let _ = std::fs::remove_dir_all(&b);
    }
}

/// After such a move the take ends with its new watch's settings however
/// it goes on: listened to again and stopped, listened to again and quit,
/// quit while it is being saved, moved with nothing unsaved but its file
/// not written, moved to a watch with the lift angle it assumed (Vernon
/// 411), or with a lift angle corrected by hand, which stands (Felix 89 on
/// #3669).
#[test]
fn a_moved_take_keeps_its_new_settings_however_it_goes_on() {
    for (station, how) in [
        (0, "stop"),
        (1, "stop"),
        (0, "quit"),
        (1, "saving"),
        (0, "damaged"),
        (0, "same lift"),
        (0, "edit"),
    ] {
        let what = format!("station {station}, {how}");
        let b = base(&format!("goes-on-{station}-{how}"));
        let (root, reverso) = daytona_and_reverso(&b);
        if how == "same lift" {
            let mut lib = library::Library::open(&root).unwrap();
            let mut w = lib.find("Reverso").unwrap().watch.clone();
            w.lift = Some(52.0);
            lib.update(&w).unwrap();
        }
        let mut app = two_benches();
        app.use_library(Some(root.clone()));
        let tx = listening(&mut app, station, &b);
        send_watch(&tx, 28_800, 6.0);
        let take = app.with_bench(station, |a| {
            while a.poll_for(Duration::from_secs(5)) > 0 {}
            a.bench.take.watch = "Daytona".into();
            a.save_into(&root.join("Daytona").join(library::TAKES));
            a.wait_for_save();
            a.bench.session.saved_to().unwrap().to_path_buf()
        });
        let take = take.unwrap();
        assert!(!filed(&take).3, "{what}: a lift angle assumed");
        if how != "damaged" {
            send_watch(&tx, 28_800, 3.0);
        }
        app.with_bench(station, |a| {
            while a.poll_for(Duration::from_secs(5)) > 0 {}
            a.stop();
            if how == "damaged" {
                assert_eq!(a.unsaved_s(), 0.0, "{what}");
                std::fs::write(take.join(MANIFEST), "[not").unwrap();
            } else {
                a.save_failed(Streamed::No, &take, "No space left".into());
            }
        });
        app.move_take(&take, &reverso);
        let to = takes_of(&root, "Reverso").remove(0);
        app.with_bench(station, |a| {
            let written = |a: &mut TimegrapherApp| {
                a.wait_for_save();
                a.run_after_save();
                a.wait_for_save();
            };
            if how == "saving" {
                a.save_again();
                return a.bench_exit(false);
            } else if how == "edit" {
                a.set_lift(48.0);
            } else if how != "same lift" {
                let (capture, tx) = quiet_input(&b);
                a.bench.recording.capture = Some(capture);
                a.bench.recording.opened_at = Instant::now();
                a.bench.session.listen();
                send_watch(&tx, 28_800, 3.0);
                while a.poll_for(Duration::from_secs(5)) > 0 {}
                if how == "quit" {
                    return a.bench_exit(false);
                }
                a.save_again_as(Streamed::Yes);
                written(a);
                a.stop();
            }
            a.save_again();
            written(a);
            assert_eq!(a.unsaved_s(), 0.0, "{what}: {:?}", a.message);
        });
        let lift = match how {
            "edit" => 48.0,
            "same lift" => 52.0,
            _ => 44.0,
        };
        assert_eq!(filed(&to), as_reverso(lift), "{what}");
        let _ = std::fs::remove_dir_all(&b);
    }
}

/// Masks painted on an opened take and not saved yet stay when it is
/// moved, and it is read with its new watch's settings (#3669).
#[test]
fn a_move_keeps_the_masks_painted_on_an_opened_take() {
    let b = base("painted");
    let (root, reverso) = daytona_and_reverso(&b);
    let take = root.join("Daytona").join(library::TAKES).join("2026-12-23");
    drop(super::tests::opened_recording(&take, "audio-001.wav", 12.0));
    std::fs::write(
        take.join(MANIFEST),
        "watch = \"Daytona\"\nlift = 52.0\n\n[[recording]]\nfile = \"audio-001.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let read = |app: &mut TimegrapherApp| {
        let began = Instant::now();
        while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    app.open_recording(&take, false);
    read(&mut app);
    let mask = vec![(2.0, 4.0)];
    app.set_masked(mask.clone());
    assert!(app.marks_unsaved(), "{:?}", app.message);
    app.move_take(&take, &reverso);
    assert_eq!(takes_of(&root, "Reverso").len(), 1, "{:?}", app.message);
    assert!(app.bench.recording.batch.is_some(), "read again");
    read(&mut app);
    assert_eq!(app.bench.take.masked, mask);
    assert!(app.marks_unsaved(), "still to save");
    assert_eq!(app.bench.take.lift_deg, 44.0);
    let _ = std::fs::remove_dir_all(&b);
}

/// A take moved, so read again, while a change dragged and not saved cuts
/// its settling short: the app says the whole settling, then and once the
/// change is dragged back (#4438).
#[test]
fn a_move_while_a_settling_is_cut_says_the_whole_one() {
    let b = base("cut-settling");
    let (root, reverso) = daytona_and_reverso(&b);
    let take = root.join("Daytona").join(library::TAKES).join("2026-12-26");
    drop(super::tests::opened_recording(&take, "audio-001.wav", 30.0));
    std::fs::write(
        take.join(MANIFEST),
        "watch = \"Daytona\"\nlift = 52.0\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
         settle_s = 6.0\nend_s = 15.0\n\n[[recording]]\nfile = \".\"\nposition = \"CU\"\n\
         start_s = 15.0\nsettle_s = 0.0\n",
    )
    .unwrap();
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let read = |app: &mut TimegrapherApp| {
        let began = Instant::now();
        while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    app.open_recording(&take, false);
    read(&mut app);
    let said = |app: &TimegrapherApp| {
        let s = &app.bench.session;
        (s.settles()[0].1, app.settle_shown(), s.settling_left(1.0))
    };
    assert_eq!(said(&app), (6.0, 6.0, Some(5.0)));
    app.move_position_change(15.0, 4.0);
    assert_eq!(said(&app), (4.0, 6.0, Some(5.0)), "cut");
    app.move_take(&take, &reverso);
    assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
    read(&mut app);
    assert_eq!(app.bench.take.lift_deg, 44.0, "read again");
    assert_eq!(said(&app), (4.0, 6.0, Some(5.0)), "cut, read again");
    app.move_position_change(4.0, 15.0);
    assert_eq!(said(&app), (6.0, 6.0, Some(5.0)), "dragged back");
    let _ = std::fs::remove_dir_all(&b);
}

/// A Settle set on an opened take, its one settling cut short by the next
/// change, is still said, and saved with the take, once the take is read
/// again: at another beat rate, and at a third before that reading is in,
/// then in another watch. The one the take was taken with, where it keeps
/// one, is not said in its place (#4443). One set while the take is read
/// is the take's once it is in, and the next Listen's.
#[test]
fn a_settle_set_on_an_opened_take_outlasts_a_reading() {
    use timegrapher_core::recorder::settle_kept;
    let b = base("settle-set");
    let (root, reverso) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let read = |app: &mut TimegrapherApp| {
        let began = Instant::now();
        while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let said = |app: &TimegrapherApp| {
        let s = &app.bench.session;
        (s.settles()[0].1, app.settle_shown(), s.settling_left(1.0))
    };
    for (name, record, kept) in [
        ("keeps-none", "{\"lift_deg\": 52.0}", None),
        ("keeps-its-own", "{\"settle_s\": 6.0}", Some(6.0)),
    ] {
        let take = root.join("Daytona").join(library::TAKES).join(name);
        drop(super::tests::opened_recording(&take, "audio-001.wav", 30.0));
        std::fs::write(
            take.join(MANIFEST),
            "watch = \"Daytona\"\nlift = 52.0\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
             settle_s = 6.0\nend_s = 15.0\n\n[[recording]]\nfile = \".\"\nposition = \"CU\"\n\
             start_s = 15.0\nsettle_s = 0.0\n",
        )
        .unwrap();
        std::fs::write(take.join(timegrapher_core::take::RECORD), record).unwrap();
        assert_eq!(settle_kept(&take), kept);
        app.open_recording(&take, false);
        read(&mut app);
        assert_eq!(app.settle_shown(), 6.0, "{name}");
        app.bench.session.resettle(20.0);
        let set = (15.0, 20.0, Some(19.0));
        assert_eq!(said(&app), set, "{name}: set");
        app.change_bph(Some(21_600));
        assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
        app.change_bph(Some(19_800));
        read(&mut app);
        assert_eq!(app.bench.take.bph, Some(19_800));
        assert_eq!(said(&app), set, "{name}: at another beat rate");
        app.move_take(&take, &reverso);
        assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
        read(&mut app);
        assert_eq!(app.bench.take.lift_deg, 44.0, "{name}: moved");
        assert_eq!(said(&app), set, "{name}: in the other watch");
        app.save_marks();
        assert!(!app.marks_unsaved(), "{name}: {:?}", app.message);
        let moved = PathBuf::from(&app.bench.keeping.opened_path);
        assert_eq!(settle_kept(&moved), Some(20.0), "{name}: saved");
        app.open_recording(&moved, false);
        read(&mut app);
        assert_eq!(said(&app), set, "{name}: opened again");
        app.bench.session.resettle(18.0);
        app.change_bph(Some(21_600));
        assert!(app.bench.recording.batch.is_some(), "{:?}", app.message);
        app.bench.session.resettle(12.0);
        read(&mut app);
        let typed = (12.0, 12.0, Some(11.0));
        assert_eq!(said(&app), typed, "{name}: set while it was read");
        let read_from = app.bench.recording.live.as_ref().unwrap().breaks();
        assert!(read_from.contains(&12.0), "{name}: {read_from:?}");
        let next = app.bench.session.settle_len();
        assert_eq!(next, 12.0, "{name}: the next Listen's");
    }
    let _ = std::fs::remove_dir_all(&b);
}

/// A take open by its sound file is read again on a move, as one open by
/// its folder is: with nothing unsaved, and with masks it keeps (#4096).
/// Moved back to Unsorted Takes, the next Listen is a Quick Listen.
#[test]
fn a_take_open_by_its_sound_file_is_read_again_on_a_move() {
    let b = base("by-file");
    let (root, reverso) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root.clone()));
    let read = |app: &mut TimegrapherApp| {
        let began = Instant::now();
        while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    for (name, mask) in [("plain", vec![]), ("painted", vec![(2.0, 4.0)])] {
        let take = root.join("Daytona").join(library::TAKES).join(name);
        drop(super::tests::opened_recording(&take, "du.wav", 12.0));
        std::fs::write(
            take.join(MANIFEST),
            "watch = \"Daytona\"\nlift = 52.0\n\n[[recording]]\nfile = \"du.wav\"\nposition = \"DU\"\n",
        )
        .unwrap();
        app.open_recording(&take.join("du.wav"), false);
        read(&mut app);
        assert_eq!(app.bench.take.lift_deg, 52.0);
        if !mask.is_empty() {
            app.set_masked(mask.clone());
            assert!(app.marks_unsaved(), "{:?}", app.message);
        }
        app.move_take(&take, &reverso);
        let to = root.join("Reverso").join(library::TAKES).join(name);
        assert_eq!(filed(&to), as_reverso(44.0), "{:?}", app.message);
        assert!(app.bench.recording.batch.is_some(), "{name}: read again");
        read(&mut app);
        assert_eq!(app.take_on_show(), Some(to.join("du.wav")));
        assert_eq!(app.bench.take.lift_deg, 44.0, "{name}");
        assert_eq!(app.bench.take.masked, mask);
        assert_eq!(app.marks_unsaved(), !mask.is_empty(), "{name}");
    }
    let to = root.join("Reverso").join(library::TAKES).join("painted");
    app.watches_view.quick_defaults = false;
    app.move_take(&to, "");
    assert!(app.watches_view.quick_defaults, "{:?}", app.message);
    let _ = std::fs::remove_dir_all(&b);
}

/// Two stations listening, a watch on each, and `crashes` blocks in a row
/// that crash the reading of the one not on show; the app after, with each
/// one's seconds recorded.
fn heard_through(name: &str, crashes: u32) -> (TimegrapherApp, Vec<f64>, PathBuf) {
    let b = base(name);
    let mut app = two_benches();
    let tx = [0, 1].map(|i| listening(&mut app, i, &b.join(i.to_string())));
    let pump = |app: &mut TimegrapherApp, i| {
        for _ in 0..200 {
            app.pump_bench(i).unwrap();
        }
    };
    for (i, bph) in [21600, 28800].into_iter().enumerate() {
        send_watch(&tx[i], bph, 40.0);
    }
    pump(&mut app, 0);
    crash::CRASHES.set(crashes);
    pump(&mut app, 1);
    crash::CRASHES.set(0);
    let saved = recorded(&mut app);
    (app, saved, b)
}

/// A crash in reading a station's sound (#3755): its take goes on with a
/// break there and it locks on again, the other station's is untouched,
/// each stays on its own tab, and the app says so.
#[test]
fn a_crash_in_the_reading_leaves_every_take_recording() {
    let (mut app, saved, b) = heard_through("crash", 1);
    let at = [0, 1].map(|i| {
        app.with_bench(i, |a| {
            let breaks = a.bench.session.recorder.as_ref().unwrap().breaks().len();
            (
                a.bench.station,
                a.running(),
                a.bench.take.locked_bph,
                breaks,
            )
        })
        .unwrap()
    });
    let said = app.message.clone();
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(at, [(0, true, Some(21600), 0), (1, true, Some(28800), 1)]);
    assert!(saved.iter().all(|s| (s - 40.0).abs() < 1e-6), "{saved:?}");
    let (said, error) = said.unwrap();
    assert!(
        error && said.contains("still records after a crash"),
        "{said}"
    );
}

/// A station that crashes again and again stops recording, its sound so
/// far kept, and says so; the other goes on.
#[test]
fn a_station_that_keeps_crashing_stops_and_says_so() {
    let (mut app, saved, b) = heard_through("crashes", 9);
    let runs = [0, 1].map(|i| app.with_bench(i, |a| a.running()).unwrap());
    let said = app.message.clone();
    let kept = b.join("1").join("live").exists();
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!(runs, [true, false]);
    assert!((saved[0] - 40.0).abs() < 1e-6 && kept, "{saved:?}");
    let (said, error) = said.unwrap();
    assert!(error && said.starts_with("Recording stopped"), "{said}");
}

/// A crash in the rest of a station's turn, after its sound is taken in,
/// costs it no sound either.
#[test]
fn a_crash_beside_the_sound_leaves_the_take_recording() {
    let b = base("crash-beside");
    let mut app = two_benches();
    let tx = listening(&mut app, 1, &b);
    app.with_bench(1, |a| {
        a.bench
            .keeping
            .after_save
            .push(Box::new(|_| panic!("a test's crash")));
    });
    send_watch(&tx, 28800, 5.0);
    for _ in 0..100 {
        app.pump_bench(1).unwrap();
    }
    let saved = recorded(&mut app);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert!((saved[1] - 5.0).abs() < 1e-6, "{saved:?}");
}

/// A stall of 2 s, after which core's gap rule holds the sound back and
/// then lets it all go at once: a crash in reading the first of it loses
/// none (Felix 89 on #3769).
#[test]
fn a_crash_after_a_stall_loses_no_sound() {
    let b = base("crash-stall");
    let mut app = two_benches();
    let tx = listening(&mut app, 1, &b);
    let cfg = SynthConfig {
        duration_s: 40.0,
        bph: 28800,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    for (k, samples) in audio.samples.chunks(960).enumerate() {
        if k == 1000 {
            for _ in 0..200 {
                app.pump_bench(1).unwrap();
            }
            crash::CRASHES.set(1);
        }
        let late = if k < 1000 { 0 } else { 2000 };
        let at = std::time::UNIX_EPOCH + Duration::from_millis(1000 + late + 20 * k as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(capture::Block { samples, at }))
            .unwrap();
    }
    for _ in 0..200 {
        app.pump_bench(1).unwrap();
    }
    let crashed = crash::CRASHES.replace(0) == 0;
    // What the gap rule still holds at the end comes in at the stop.
    app.with_bench(1, TimegrapherApp::pause);
    let saved = recorded(&mut app);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert!(crashed && (saved[1] - 40.0).abs() < 1e-6, "{saved:?}");
}

/// A crash in the reading as a Stop or a quit takes in the sound still
/// waiting: every block is written, however often it crashes, with a break
/// at each crash (#4097).
#[test]
fn a_crash_as_listening_ends_loses_no_sound() {
    for (quit, crashes) in [(false, 1), (false, 5), (true, 1)] {
        let what = format!("quit {quit}, {crashes}");
        let b = base(&format!("crash-end-{quit}-{crashes}"));
        let mut app = two_benches();
        let tx = listening(&mut app, 0, &b);
        let take = app.bench.session.recorder.as_ref().unwrap();
        let take = take.dir().to_path_buf();
        send_watch(&tx, 28800, 7.0);
        crash::CRASHES.set(crashes);
        if quit {
            app.bench_exit(false);
        } else {
            app.stop();
            // The note of the Stop's save goes under it.
            app.done_msg("Saved".into());
            let (said, error) = app.message.clone().unwrap();
            let words = "Nothing heard is lost, but the take has a break there.\nSaved";
            assert!(error && said.ends_with(words), "{what}: {said}");
            let r = app.bench.session.recorder.as_ref().unwrap();
            assert_eq!(r.breaks().len(), crashes as usize, "{what}");
        }
        assert_eq!(crash::CRASHES.replace(0), 0, "{what}: each crash came");
        let heard = timegrapher_core::audio::load(&take).unwrap();
        drop(app);
        let _ = std::fs::remove_dir_all(&b);
        assert_eq!(heard.samples.len(), 336_000, "{what}");
    }
}

/// A station that three crashes stopped opens a recording as any other
/// does, at once (Felix 89 on #3769).
#[test]
fn a_station_that_kept_crashing_opens_a_recording() {
    let b = base("crashes-open");
    let mut app = two_benches();
    let take = b.join("take");
    drop(super::tests::opened_recording(&take, "audio-001.wav", 2.0));
    let opening = |a: &mut TimegrapherApp| a.bench.recording.batch.is_some();
    app.with_bench(1, |a| {
        a.bench.recording.crashes = Some((3, Instant::now()));
        a.open_recording(&take, false);
        assert!(opening(a), "{:?}", a.message);
    });
    let began = Instant::now();
    while app.with_bench(1, opening).unwrap() && began.elapsed().as_secs() < 40 {
        app.pump_bench(1).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    let opened = !app.with_bench(1, opening).unwrap();
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert!(opened, "still opening");
}

/// A crash in a bench's work puts back the one on show, so no other's take
/// takes its place.
#[test]
fn a_crash_puts_back_the_bench_on_show() {
    let mut app = two_benches();
    let was = app.bench.station;
    let crash = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        app.with_bench(1, |_| panic!("a test's crash"))
    }));
    assert!(crash.is_err() && app.bench.station == was);
}

/// Three crashes in a row stop a station's take, and no fewer; the count
/// goes with a new take, so one crash in that leaves it recording (Vernon
/// 407 on #3769).
#[test]
fn the_third_crash_in_a_row_stops_a_take_and_the_next_starts_afresh() {
    let b = base("crash-third");
    let mut app = two_benches();
    let heard = |app: &mut TimegrapherApp, tx: &Sender<Event>, crashes| {
        crash::CRASHES.set(crashes);
        send_watch(tx, 28800, 1.0);
        for _ in 0..60 {
            app.pump_bench(1).unwrap();
        }
        assert_eq!(crash::CRASHES.replace(0), 0, "each crash came");
        app.with_bench(1, |a| a.running()).unwrap()
    };
    let tx = listening(&mut app, 1, &b.join("first"));
    let two = heard(&mut app, &tx, 2);
    let third = heard(&mut app, &tx, 1);
    let tx = listening(&mut app, 1, &b.join("next"));
    let next = heard(&mut app, &tx, 1);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert_eq!((two, third, next), (true, false, true));
}

/// A crash as a frame of the window takes the sound in: the take on show
/// goes on with a break, and the app says so (Vernon 407 on #3769).
#[test]
fn a_crash_in_the_windows_own_frame_leaves_the_take_recording() {
    let b = base("crash-frame");
    let mut app = two_benches();
    let tx = listening(&mut app, 0, &b);
    crash::CRASHES.set(1);
    send_watch(&tx, 28800, 1.0);
    for _ in 0..60 {
        app.poll();
    }
    crash::CRASHES.set(0);
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks().len();
    let (runs, said, saved) = (app.running(), app.message.clone(), recorded(&mut app));
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
    assert!(runs && breaks == 1, "{breaks}");
    assert!((saved[0] - 1.0).abs() < 1e-6, "{saved:?}");
    let (said, error) = said.unwrap();
    assert!(
        error && said.contains("still records after a crash"),
        "{said}"
    );
}

/// The window's close asked for: whether the app closes, rather than ask.
pub(super) fn closes(app: &mut TimegrapherApp) -> bool {
    let mut input = egui::RawInput::default();
    let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    root.events.push(egui::ViewportEvent::Close);
    let out = egui::Context::default().run(input, |ctx| app.close_requests(ctx));
    let sent = &out.viewport_output[&egui::ViewportId::ROOT].commands;
    let stays = sent.contains(&egui::ViewportCommand::CancelClose);
    assert_eq!(stays, app.confirm == Some(Confirm::Quit));
    !stays
}

/// Quit's question on screen, its button `press` pressed: whether the app
/// goes on to close.
pub(super) fn quit_answer(app: &mut TimegrapherApp, press: &str) -> bool {
    assert_eq!(app.confirm, Some(Confirm::Quit), "asked");
    let ctx = super::tests::themed();
    let mut draw = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..super::tests::screen()
        };
        ctx.run(input, |ctx| app.confirm_dialog(ctx))
    };
    // A sheet sizes itself on its first frame and draws on the next.
    let _ = draw(Vec::new());
    let shapes = draw(Vec::new()).shapes;
    let label = |s: &egui::epaint::ClippedShape| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == press => Some(t.visual_bounding_rect().center()),
        _ => None,
    };
    let pos = shapes.iter().find_map(label).expect(press);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let moved = egui::Event::PointerMoved(pos);
    let out = draw(vec![moved, button(true), button(false)]);
    let sent = &out.viewport_output[&egui::ViewportId::ROOT].commands;
    sent.contains(&egui::ViewportCommand::Close)
}

/// #4091: a lift angle, watch name or mask changed after Stop on a tab not
/// on show is asked about at Quit, that tab shown. Save writes it.
#[test]
fn quit_asks_about_a_stopped_take_changed_on_another_tab() {
    let b = base("quit-changed");
    let changes: [fn(&mut TimegrapherApp); 3] = [
        |a| a.set_lift(44.0),
        |a| a.bench.take.watch = "Reverso".into(),
        |a| a.mask(2.0, 4.0),
    ];
    for (k, change) in changes.into_iter().enumerate() {
        let b = b.join(k.to_string());
        let mut app = two_benches();
        let tx = listening(&mut app, 0, &b);
        send_watch(&tx, 28_800, 12.0);
        while app.poll_for(Duration::from_secs(5)) > 0 {}
        app.stop();
        app.save_into(&b.join("takes"));
        app.wait_for_save();
        let manifest = app.bench.session.saved_to().unwrap().join(MANIFEST);
        let before = std::fs::read_to_string(&manifest).unwrap();
        app.show_bench(1);
        assert!(closes(&mut app), "{k}: nothing changed");
        app.with_bench(0, change);
        app.watches_view.view = View::Watches;
        assert!(!closes(&mut app), "{k}: asks");
        assert_eq!((app.shown_at, app.watches_view.view), (0, View::Bench));
        quit_answer(&mut app, "Save…");
        app.wait_for_save();
        app.run_after_save();
        assert!(!app.metadata_unsaved(), "{k}: {:?}", app.message);
        assert_ne!(std::fs::read_to_string(&manifest).unwrap(), before, "{k}");
    }
    let _ = std::fs::remove_dir_all(&b);
}

/// #4091: a take recording into its folder on another tab isn't asked
/// about: quitting stops it, and a mask made on it is saved with it.
#[test]
fn quit_saves_a_mask_on_a_take_recording_on_another_tab() {
    let b = base("quit-recording");
    let mut app = two_benches();
    let tx = listening(&mut app, 0, &b);
    send_watch(&tx, 28_800, 12.0);
    while app.poll_for(Duration::from_secs(5)) > 0 {}
    app.save_into(&b.join("takes"));
    app.wait_for_save();
    let take = app.bench.session.saved_to().unwrap().to_path_buf();
    // Saved by hand, a test with no watch say, it is asked about.
    app.mask(2.0, 4.0);
    app.show_bench(1);
    assert!(!closes(&mut app));
    assert!(!quit_answer(&mut app, "Cancel"));
    app.bench.recording.quick_listen = true;
    assert!(app.streams(), "a kept Quick Listen");
    app.show_bench(1);
    assert!(closes(&mut app), "nothing is lost, so nothing is asked");
    eframe::App::on_exit(&mut app, None);
    let text = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    let _ = std::fs::remove_dir_all(&b);
    assert!(text.contains("masked"), "{text}");
}

/// Bench 0 on show listening to a take, and bench 1's take changed since it
/// was saved: both saved under `b`.
fn listening_beside_a_changed_take(b: &Path) -> (TimegrapherApp, Sender<Event>) {
    let mut app = two_benches();
    let mut last = None;
    for i in [1, 0] {
        app.show_bench(i);
        let tx = listening(&mut app, i, &b.join(i.to_string()));
        send_watch(&tx, 28_800, 12.0);
        while app.poll_for(Duration::from_secs(5)) > 0 {}
        if i == 1 {
            app.stop();
        }
        app.save_into(&b.join(format!("takes{i}")));
        app.wait_for_save();
        last = Some(tx);
    }
    app.with_bench(1, |a| a.set_lift(44.0));
    (app, last.unwrap())
}

/// #4091, Vernon 418: the other tabs are asked about before a take recording
/// on the tab on show is stopped, so Cancel leaves it recording. Quit then,
/// with its folder gone, its sound is kept for the next start.
#[test]
fn cancel_leaves_the_take_on_show_recording() {
    let b = base("quit-cancel-recording");
    let (mut app, _tx) = listening_beside_a_changed_take(&b);
    app.bench.recording.quick_listen = true;
    assert!(app.streams());
    // A change its Stop saves isn't asked about.
    app.set_lift(44.0);
    let sound = app.recording_dir().unwrap();
    assert!(!closes(&mut app));
    assert_eq!(app.shown_at, 1);
    assert!(!quit_answer(&mut app, "Cancel"));
    assert_eq!(app.with_bench(0, |a| a.streams()), Some(true), "goes on");
    app.show_bench(0);
    std::fs::remove_dir_all(b.join("takes0")).unwrap();
    std::fs::write(b.join("takes0"), "in its place").unwrap();
    assert!(!closes(&mut app));
    assert!(quit_answer(&mut app, "Quit Without Saving"));
    eframe::App::on_exit(&mut app, None);
    let kept = sound.exists();
    let _ = std::fs::remove_dir_all(&b);
    assert!(kept, "offered back at the next start");
}

/// #4091, Vernon 418: what a tab hears after its Save, while another tab is
/// asked about, is added to its take as the app quits.
#[test]
fn sound_heard_after_save_at_quit_is_added_to_its_take() {
    let b = base("quit-heard-after");
    let (mut app, tx) = listening_beside_a_changed_take(&b);
    app.set_lift(44.0);
    assert!(app.running() && !app.streams());
    assert!(!closes(&mut app));
    assert_eq!(app.shown_at, 0);
    quit_answer(&mut app, "Save…");
    app.wait_for_save();
    // The question's next frame, the save written.
    let ctx = super::tests::themed();
    let _ = ctx.run(super::tests::screen(), |ctx| app.confirm_dialog(ctx));
    assert_eq!(app.shown_at, 1, "{:?}", app.message);
    send_watch(&tx, 28_800, 30.0);
    while app.pump_bench(0).unwrap() > 0 {}
    assert!(quit_answer(&mut app, "Quit Without Saving"));
    eframe::App::on_exit(&mut app, None);
    let take = std::fs::read_dir(b.join("takes0")).unwrap().next();
    let sound = timegrapher_core::audio::load(&take.unwrap().unwrap().path()).unwrap();
    let _ = std::fs::remove_dir_all(&b);
    let heard = sound.samples.len() as f64 / f64::from(sound.sample_rate);
    assert!(heard > 41.0, "{heard} s");
}

/// #4091, Felix 91: sound never saved on another tab is asked about, so what
/// the next start couldn't offer back with it, its masks and the positions
/// painted on it, never goes unasked; Save keeps them.
#[test]
fn quit_asks_about_sound_never_saved_on_another_tab() {
    let b = base("quit-never-saved");
    let (root, _) = daytona_and_reverso(&b);
    let mut app = two_benches();
    app.use_library(Some(root));
    let tx = listening(&mut app, 0, &b);
    send_watch(&tx, 28_800, 12.0);
    while app.poll_for(Duration::from_secs(5)) > 0 {}
    app.stop();
    app.mask(1.0, 2.0);
    app.bench.take.brush = Some(Position::CrownDown);
    app.paint_position(5.0, 9.0);
    app.watches_view.pick(watches_view::Picked::UNSORTED);
    app.show_bench(1);
    assert!(!closes(&mut app));
    assert_eq!(app.shown_at, 0);
    quit_answer(&mut app, "Save…");
    app.wait_for_save();
    let take = app.bench.session.saved_to();
    let take = take
        .unwrap_or_else(|| panic!("{:?}", app.message))
        .join(MANIFEST);
    let text = std::fs::read_to_string(take).unwrap();
    let _ = std::fs::remove_dir_all(&b);
    assert!(text.contains("masked") && text.contains("CD"), "{text}");
}

/// #4091: "Quit Without Saving" lets go of the sound of the tab it was
/// about, though another tab is asked about, and shown, after it.
#[test]
fn quit_without_saving_holds_for_a_tab_left_for_the_next_question() {
    let b = base("quit-sound");
    let mut app = two_benches();
    for i in [1, 0] {
        app.show_bench(i);
        let tx = listening(&mut app, i, &b.join(i.to_string()));
        send_watch(&tx, 28_800, 12.0);
        while app.poll_for(Duration::from_secs(5)) > 0 {}
        app.stop();
    }
    let sound = app.recording_dir().unwrap();
    let save = |a: &mut TimegrapherApp| {
        a.save_into(&b.join("takes"));
        a.wait_for_save();
        a.set_lift(44.0);
    };
    app.with_bench(1, save);
    assert!(!closes(&mut app));
    assert_eq!(app.shown_at, 0, "the tab on show first");
    assert!(!quit_answer(&mut app, "Quit Without Saving"));
    assert_eq!(app.shown_at, 1);
    assert!(sound.exists());
    assert!(quit_answer(&mut app, "Quit Without Saving"));
    eframe::App::on_exit(&mut app, None);
    let kept = sound.exists();
    let _ = std::fs::remove_dir_all(&b);
    assert!(!kept, "not offered back at the next start");
}
