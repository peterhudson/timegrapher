//! The Positions Test: marking positions, the positions table, the full
//! wind search, and the power reserve test waiting on the bench.

use super::tests::{frames, hear_all, queued_capture, synthetic, themed, SETTLE_S};
use super::*;
use std::time::Instant;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::text_report;

/// The settling's hint names the settling the app uses, the Positions
/// Test pane's Settle, in a free take as in a test: 20 s unless set.
#[test]
fn the_settle_hint_names_the_settle_in_use() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.bench.session.settle_len(), guided::SETTLE_S);
    let hint = settle_hint(app.bench.session.settle_len());
    assert!(hint.starts_with("For the first 20 seconds"), "{hint}");
    app.bench.session.set_settle_s(30.0);
    let hint = settle_hint(app.bench.session.settle_len());
    assert!(hint.starts_with("For the first 30 seconds"), "{hint}");
}

/// Record, save, carry on, pause, change position, resume, save again
/// and reopen: sound after a save still counts as unsaved, Save Again
/// keeps it, and the saved take keeps the position it started in.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn a_take_saved_twice_across_a_move_keeps_everything() {
    let base = std::env::temp_dir().join(format!("tg-app-twice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let audio = generate(
        &SynthConfig {
            duration_s: 90.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let third = audio.samples.len() / 3;
    let began = std::time::SystemTime::now();
    let feed = |app: &mut TimegrapherApp, i: usize| {
        let block = timegrapher_core::capture::Block {
            samples: audio.samples[i * third..(i + 1) * third].to_vec(),
            // Blocks arrive at their final frame, with a 60 s pause
            // between the second and third blocks.
            at: began + std::time::Duration::from_secs([30, 60, 150][i]),
        };
        app.bench
            .session
            .recorder
            .as_mut()
            .unwrap()
            .write(&block)
            .unwrap();
        // Like poll(), send the same sound to the recorder and the
        // live analyser so their clocks agree before each transition.
        hear_all(app.bench.recording.live.as_mut().unwrap(), &block.samples);
    };
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
    feed(&mut app, 0);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    assert_eq!(app.unsaved_s(), 0.0);
    // Carrying on after the save: that sound isn't saved yet.
    feed(&mut app, 1);
    assert!((app.unsaved_s() - 30.0).abs() < 0.1, "{}", app.unsaved_s());
    // Paused, moved to dial down, resumed through the same session
    // lifecycle as pause()/resume_microphone(), without opening a mic.
    let paused_at = app.bench.recording.live.as_ref().unwrap().duration_s();
    assert_eq!(paused_at, 60.0);
    assert_eq!(
        app.bench.session.recorder.as_ref().unwrap().duration_s(),
        60.0
    );
    app.bench.session.pause(paused_at).unwrap().unwrap();
    app.bench.session.set_settle_s(SETTLE_S);
    app.change_position(Position::DialDown);
    assert!(
        app.bench.session.settles().is_empty(),
        "settling waits for Resume"
    );
    app.bench.session.resume("test").unwrap();
    // Inject a deterministic elapsed pause instead of waiting for the
    // wall-clock duration returned by resume().
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(60.0);
    app.bench.session.resumed_at(live.duration_s());
    assert_eq!(app.bench.session.settles(), [(120.0, 120.0 + SETTLE_S)]);
    for t in [60.0, 90.0, 120.0] {
        assert_eq!(app.bench.session.audio_of(t), Some(60.0));
    }
    feed(&mut app, 2);
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().duration_s(),
        150.0
    );
    assert_eq!(
        app.bench.session.recorder.as_ref().unwrap().duration_s(),
        90.0
    );
    assert_eq!(app.bench.session.audio_of(120.0 + SETTLE_S), Some(70.0));
    assert_eq!(app.bench.session.audio_of(150.0), Some(90.0));
    assert!((app.unsaved_s() - 60.0).abs() < 0.1, "{}", app.unsaved_s());
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    assert_eq!(app.unsaved_s(), 0.0);
    let saved = app
        .bench
        .session
        .saved_to()
        .map(Path::to_path_buf)
        .expect("saved");
    let text = std::fs::read_to_string(saved.join(MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    let got: Vec<_> = m
        .recordings
        .iter()
        .map(|e| (e.position.clone().unwrap(), e.start_s, e.end_s))
        .collect();
    assert_eq!(
        got,
        [
            ("DU".to_string(), Some(0.0), Some(60.0)),
            ("DD".to_string(), Some(60.0 + SETTLE_S), None)
        ],
        "{text}"
    );
    // The pause is a break, its sound in a file of its own.
    let session: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(saved.join("session.json")).unwrap())
            .unwrap();
    assert_eq!(session["breaks"].as_array().map(Vec::len), Some(1));
    assert_eq!(session["breaks"][0]["segment"], "audio-002.wav");
    assert_eq!(session["breaks"][0]["audio_s"], 60.0);
    assert_eq!(session["breaks"][0]["gap_s"], 60.0);
    assert_eq!(session["duration_s"], 90.0);
    // Reopened, all 90 s are there in both positions.
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let t = Instant::now();
    while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let live = again.bench.recording.live.as_ref().expect("analysed");
    assert!(
        (live.duration_s() - 90.0).abs() < 0.5,
        "{}",
        live.duration_s()
    );
    assert_eq!(
        again.bench.session.stretches(),
        [(0.0, Position::DialUp), (60.0, Position::DialDown)]
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Sound never saved that was moved as it recorded opens with its
/// positions: the stretches, settling and position its saved copy opens
/// with (#2397). Before, the whole take was one position, the last it
/// was moved to.
#[test]
fn a_recovered_take_opens_with_the_positions_it_was_moved_through() {
    let base = std::env::temp_dir().join(format!(
        "otg-app-recovered-positions-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.set_settle_s(SETTLE_S);
    app.bench.session.listen();
    let audio = generate(
        &SynthConfig {
            duration_s: 90.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let third = audio.samples.len() / 3;
    let began = std::time::SystemTime::now();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
    for (i, to) in [Some(Position::DialDown), Some(Position::CrownUp), None]
        .into_iter()
        .enumerate()
    {
        let block = timegrapher_core::capture::Block {
            samples: audio.samples[i * third..(i + 1) * third].to_vec(),
            at: began + std::time::Duration::from_secs(30 * (i as u64 + 1)),
        };
        app.bench
            .session
            .recorder
            .as_mut()
            .unwrap()
            .write(&block)
            .unwrap();
        hear_all(app.bench.recording.live.as_mut().unwrap(), &block.samples);
        if let Some(p) = to {
            app.change_position(p);
        }
    }
    let kept = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .dir()
        .to_path_buf();
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .flush()
        .unwrap();
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app
        .bench
        .session
        .saved_to()
        .map(Path::to_path_buf)
        .expect("saved");
    let open = |path: &Path| {
        let mut again = TimegrapherApp::with_devices(Vec::new(), None);
        again.bench.session.set_settle_s(SETTLE_S);
        again.start_batch(path);
        let t = Instant::now();
        while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            again.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(again.bench.recording.live.is_some(), "{}", path.display());
        again
    };
    let from_copy = open(&saved);
    let recovered = open(&kept);
    let moved = [
        (0.0, Position::DialUp),
        (30.0, Position::DialDown),
        (60.0, Position::CrownUp),
    ];
    assert_eq!(from_copy.bench.session.stretches(), moved);
    assert_eq!(recovered.bench.session.stretches(), moved);
    assert_eq!(
        recovered.bench.session.settles(),
        from_copy.bench.session.settles()
    );
    assert_eq!(recovered.bench.take.position, from_copy.bench.take.position);
    assert_eq!(recovered.bench.take.position, Position::CrownUp);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A guided test, `test`, with no watch picked, two positions measured and
/// the third begun, the watch in the hand between them, recording under `base`:
/// the app and the recording's folder.
fn two_positions_measured(base: &Path, test: guided::Test) -> (TimegrapherApp, PathBuf) {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48_000, "test".into());
    app.bench.session.set_settle_s(2.0);
    app.bench.session.listen();
    let info = app.info("test", 48_000, 16);
    let r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let kept = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    let mut test = test.timed(2.0, 12.0);
    test.tick(0.0);
    app.bench.test.guided = Some(test);
    // In the hand from 16 s to 26 s, 300 s/d fast.
    let in_hand = |t: f64| {
        if (16.0..26.0).contains(&t) {
            300.0
        } else {
            0.0
        }
    };
    let cfg = SynthConfig {
        duration_s: 50.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 280.0, in_hand).samples;
    let began = std::time::SystemTime::now();
    for (i, s) in sound.chunks(48_000).enumerate() {
        let at = began + std::time::Duration::from_secs(i as u64 + 1);
        let block = timegrapher_core::capture::Block {
            samples: s.to_vec(),
            at,
        };
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&block).unwrap();
        app.bench.recording.live.as_mut().unwrap().push(s);
        let now = (i + 1) as f64;
        let test = app.bench.test.guided.as_mut().unwrap();
        test.tick(now);
        if now == 40.0 {
            // Kept as the position ends, once the sound it lists is.
            app.poll();
            assert!(kept.join(MANIFEST).is_file());
            let wav = std::fs::read_dir(&kept).unwrap().flatten();
            let mut wav = wav.filter(|f| f.path().extension().is_some_and(|e| e == "wav"));
            let wav = hound::WavReader::open(wav.next().unwrap().path()).unwrap();
            assert_eq!(wav.duration(), 40 * 48_000);
        }
        let test = app.bench.test.guided.as_mut().unwrap();
        if [26.0, 45.0].contains(&now) {
            let next = test.next_position().unwrap();
            test.advance(now);
            app.change_position(next);
        }
    }
    app.bench
        .recording
        .live
        .as_mut()
        .unwrap()
        .read_as_file_now();
    (app, kept)
}

/// A guided test with no watch picked, left by a crash or by a quit that
/// can't ask: its finished positions open as they were measured, as its
/// saved take's do, and nothing is read of the turns between, nor of the
/// position it was cut short in (#4155). Before, each ran on to the next
/// press.
#[test]
fn a_test_cut_short_opens_with_its_positions_as_measured() {
    for name in ["crash", "quit", "new take"] {
        let base = std::env::temp_dir().join(format!("tg-app-cut-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (mut app, kept) = two_positions_measured(&base, guided::Test::new());
        let spans = app.bench.test.guided.as_ref().unwrap().stretches().to_vec();
        assert_eq!(spans.len(), 2, "{spans:?}");
        app.poll();
        assert!(kept.join(MANIFEST).is_file(), "{name}");
        let saved = base.join("saved");
        app.set_lift(44.0);
        if name == "quit" {
            app.bench_exit(false);
        } else if name == "new take" {
            app.reset_session(48_000, "next".into());
            assert!(app.bench.keeping.test_kept.is_none());
        } else {
            // A setting changed since is there within a few seconds.
            let lift = || {
                let text = std::fs::read_to_string(kept.join(MANIFEST)).unwrap();
                toml::from_str::<Manifest>(&text).unwrap().lift
            };
            let looked = &mut app.bench.keeping.test_kept.as_mut().unwrap().0;
            *looked = looked.checked_sub(Duration::from_secs(5)).unwrap();
            app.poll();
            assert_eq!(lift(), Some(44.0));
            // Its positions gone, so is the file.
            let test = app.bench.test.guided.take();
            app.poll();
            assert!(!kept.join(MANIFEST).exists());
            app.bench.test.guided = test;
            app.poll();
            assert!(kept.join(MANIFEST).is_file());
            // A save writes its own in its place, which the recorder
            // refuses while this one is there, and the test goes on.
            app.save_into(&saved);
            app.wait_for_save();
            assert_eq!(std::fs::read_dir(&saved).unwrap().count(), 1);
            assert!(!kept.join(MANIFEST).exists());
            app.poll();
            std::mem::forget(app.bench.session.recorder.take());
        }

        let open = |path: &Path| {
            let mut again = TimegrapherApp::with_devices(Vec::new(), None);
            again.start_batch(path);
            let t = Instant::now();
            while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
                again.poll();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let s = &again.bench.session;
            let now = again.bench.take.position;
            let read = |p| s.settled_spans(now, p);
            let read = [Position::DialUp, Position::DialDown, Position::CrownDown].map(read);
            assert!(again.bench.recording.live.is_some(), "{:?}", again.message);
            (read, again.bench.take.lift_deg)
        };
        let (cut, lift) = open(&kept);
        assert_eq!(lift, 44.0);
        for take in std::fs::read_dir(&saved).into_iter().flatten().flatten() {
            assert_eq!(open(&take.path()).0, cut);
        }
        let measured = |i: usize| vec![(spans[i].1, spans[i].2)];
        assert_eq!(cut, [measured(0), measured(1), Vec::new()], "{name}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The session file kept while a guided test runs, when it can't be
/// written or can't go: tried again within a few seconds, with nothing
/// else changed since (#4508).
#[test]
fn a_test_so_far_that_could_not_be_kept_is_tried_again() {
    let base = std::env::temp_dir().join(format!("tg-app-so-far-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (mut app, kept) = two_positions_measured(&base, guided::Test::new());
    app.poll();
    let (file, aside) = (kept.join(MANIFEST), kept.join("aside"));
    let lift = || {
        let text = std::fs::read_to_string(&file).unwrap();
        toml::from_str::<Manifest>(&text).unwrap().lift
    };
    let later = |app: &mut TimegrapherApp| {
        let looked = &mut app.bench.keeping.test_kept.as_mut().unwrap().0;
        *looked = looked.checked_sub(Duration::from_secs(5)).unwrap();
        app.poll();
    };
    // A folder in its place: it can be neither written nor removed.
    let block = || {
        std::fs::rename(&file, &aside).unwrap();
        std::fs::create_dir(&file).unwrap();
    };
    let unblock = || {
        std::fs::remove_dir(&file).unwrap();
        std::fs::rename(&aside, &file).unwrap();
    };
    assert_eq!(lift(), Some(52.0));
    block();
    app.set_lift(44.0);
    later(&mut app);
    later(&mut app);
    unblock();
    assert_eq!(lift(), Some(52.0));
    later(&mut app);
    assert_eq!(lift(), Some(44.0));

    // Its positions gone, so is the file, once it can be.
    block();
    app.bench.test.guided = None;
    app.poll();
    unblock();
    later(&mut app);
    assert!(!file.exists());
    app.poll();
    assert!(app.bench.keeping.test_kept.is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// The session file kept while a guided test runs says that its times
/// count from the take's start, so that a last part left alone is known to
/// need them moved back (#4167); the take saved from it doesn't.
#[test]
fn a_test_so_far_says_where_its_times_count_from() {
    let base = std::env::temp_dir().join(format!("tg-app-so-far-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (mut app, kept) = two_positions_measured(&base, guided::Test::new());
    app.poll();
    let so_far = |dir: &Path| {
        let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        text.starts_with(timegrapher_core::recorder::SO_FAR)
    };
    assert!(so_far(&kept));
    let saved = base.join("saved");
    app.save_into(&saved);
    app.wait_for_save();
    let take = std::fs::read_dir(&saved).unwrap().next().unwrap().unwrap();
    assert!(!so_far(&take.path()));
    let _ = std::fs::remove_dir_all(&base);
}

/// The last part of a take whose first hour went with it, found at the
/// next start: each position is read on its own sound (#4167), from the
/// moves noted as it was heard and from a guided test's session file. With
/// an hour gone from between two, it is in none, and the app says why.
#[test]
fn the_last_part_of_a_take_opens_with_its_positions_on_their_own_sound() {
    for (test, middle) in [(false, false), (true, false), (true, true)] {
        let name = format!("tg-app-part-{test}-{middle}-{}", std::process::id());
        let base = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&base);
        let app = TimegrapherApp::with_devices(Vec::new(), None);
        let mut r = Recorder::start(&base, app.info("test", 48_000, 16)).unwrap();
        let cfg = SynthConfig {
            duration_s: 43.0,
            ..Default::default()
        };
        let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let began = std::time::SystemTime::now();
        for (i, s) in sound.chunks(48_000).enumerate() {
            if i == 24 || i == 36 {
                r.pause().unwrap();
                r.resume("test");
            }
            if i == 26 {
                r.moved_to("DD").unwrap();
            }
            r.write(&timegrapher_core::capture::Block {
                samples: s.to_vec(),
                at: began + Duration::from_secs(i as u64 + 1),
            })
            .unwrap();
        }
        let dir = r.finish_as_flac(None).unwrap();
        let gone = if middle { 2 } else { 1 };
        std::fs::remove_file(dir.join(format!("audio-00{gone}.flac"))).unwrap();
        if test {
            let entry = |code: &str, from: f64, to: f64| RecordingEntry {
                file: ".".into(),
                position: Some(code.into()),
                start_s: Some(from),
                end_s: Some(to),
                settle_s: Some(0.0),
                ..Default::default()
            };
            let mut m = app.take_manifest();
            m.recordings = vec![entry("DU", 2.0, 25.0), entry("DD", 28.0, 40.0)];
            let so_far = timegrapher_core::recorder::SO_FAR.to_string();
            std::fs::write(dir.join(MANIFEST), so_far + &toml::to_string(&m).unwrap()).unwrap();
        }
        assert!(kept_sounds(&base)[0].partial);
        let mut again = TimegrapherApp::with_devices(Vec::new(), None);
        again.bench.session.set_settle_s(2.0);
        again.start_batch(&dir);
        let t = Instant::now();
        while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            again.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        let now = again.bench.take.position;
        let read = [Position::DialUp, Position::DialDown];
        let read = read.map(|p| again.bench.session.settled_spans(now, p));
        let up = if test {
            vec![(f64::NEG_INFINITY, 1.0)]
        } else {
            vec![]
        };
        let down = (4.0, if test { 16.0 } else { f64::INFINITY });
        let want = if middle {
            [vec![], vec![]]
        } else {
            [up, vec![down]]
        };
        assert_eq!(read, want, "{test}");
        let said = again.message.clone().unwrap().0;
        assert_eq!(said.contains("positions aren't known"), middle, "{said}");
        assert_eq!(again.names_no_position(), middle);
        // A mask saved there leaves them counted so at the next start.
        again.set_masked(vec![(8.0, 9.0)]);
        again.save_marks();
        assert!(!again.marks_unsaved(), "{:?}", again.message);
        let saved = std::fs::read(dir.join(MANIFEST)).unwrap();
        assert!(kept_sounds(&base)[0].partial);
        assert_eq!(std::fs::read(dir.join(MANIFEST)).unwrap(), saved);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The words for an hour gone from the middle are for a watch that moved.
/// One that never did keeps its position, and sound whole but begun in no
/// position says nothing of an hour gone (#4167).
#[test]
fn only_a_watch_that_moved_loses_its_positions_with_an_hour() {
    for gone in [true, false] {
        let name = format!("tg-app-unmoved-{gone}-{}", std::process::id());
        let base = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let mut info = app.info("test", 48_000, 16);
        info.position = if gone { "DD".into() } else { String::new() };
        let mut r = Recorder::start(&base, info).unwrap();
        let cfg = SynthConfig {
            duration_s: 9.0,
            ..Default::default()
        };
        let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let began = std::time::SystemTime::now();
        for (i, s) in sound.chunks(3 * 48_000).take(3).enumerate() {
            r.write(&timegrapher_core::capture::Block {
                samples: s.to_vec(),
                at: began + Duration::from_secs(3 * (i as u64 + 1)),
            })
            .unwrap();
            r.pause().unwrap();
            r.resume("test");
        }
        let dir = r.finish_as_flac(None).unwrap();
        if gone {
            std::fs::remove_file(dir.join("audio-002.flac")).unwrap();
        }
        app.start_batch(&dir);
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(app.names_no_position(), !gone);
        if gone {
            assert_eq!(app.bench.take.position, Position::DialDown);
        }
        let said = app.message.clone().unwrap().0;
        assert!(!said.contains("positions aren't known"), "{said}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take of four "hours" recorded into `base`, each in a position of its
/// own and at its own rate: its folder, and its session file as written.
pub(super) fn four_hours(base: &Path) -> (PathBuf, Manifest, String) {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut r = Recorder::start(base, app.info("test", 48_000, 16)).unwrap();
    let began = std::time::SystemTime::now();
    let mut at = 0;
    for (i, rate) in [5.0, 60.0, -90.0, 150.0].into_iter().enumerate() {
        if i > 0 {
            r.pause().unwrap();
            r.resume("test");
        }
        let cfg = SynthConfig {
            duration_s: 20.0,
            rate_s_per_day: rate,
            ..Default::default()
        };
        for s in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(48_000) {
            at += 1;
            r.write(&timegrapher_core::capture::Block {
                samples: s.to_vec(),
                at: began + Duration::from_secs(at),
            })
            .unwrap();
        }
    }
    let dir = r.finish_as_flac(None).unwrap();
    let mut m = app.take_manifest();
    let four = [("DU", 2.0), ("DD", 22.0), ("CD", 42.0), ("CL", 62.0)];
    m.recordings = (four.into_iter())
        .map(|(code, from)| RecordingEntry {
            file: ".".into(),
            position: Some(code.into()),
            start_s: Some(from),
            end_s: Some(from + 18.0),
            settle_s: Some(0.0),
            ..Default::default()
        })
        .collect();
    let listed = toml::to_string(&m).unwrap();
    std::fs::write(dir.join(MANIFEST), &listed).unwrap();
    (dir, m, listed)
}

/// A saved take of four hours, each in a position of its own and at its own
/// rate, its third hour's file gone: the positions before it are read on
/// their own sound, those after it aren't shown, and the app says why
/// (#4254). Nothing is saved over its times, and with the file put back it
/// is as it was. With its first gone too, it is in none.
#[test]
fn a_position_after_an_hour_gone_is_not_shown_on_anothers_sound() {
    let base = std::env::temp_dir().join(format!("tg-app-hour-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, m, listed) = four_hours(&base);
    let open = || {
        let mut again = TimegrapherApp::with_devices(Vec::new(), None);
        again.start_batch(&dir);
        let first = again.bench.recording.batch.as_ref().unwrap();
        let first: Vec<_> = first.stretches.iter().map(|s| s.1).collect();
        let t = Instant::now();
        while again.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            again.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        let shown: Vec<_> = again
            .bench
            .session
            .stretches()
            .iter()
            .map(|s| s.1)
            .collect();
        assert_eq!(shown, first, "the same as it opens and once it has");
        let now = again.bench.take.position;
        let read = [
            Position::DialUp,
            Position::DialDown,
            Position::CrownDown,
            Position::CrownLeft,
        ];
        let read = read.map(|p| again.bench.session.settled_spans(now, p).len());
        (again, read)
    };
    let said = |a: &TimegrapherApp| {
        let m = a.message.clone().unwrap().0;
        m.contains(timegrapher_core::recorder::SOUND_GONE)
    };
    let (whole, read) = open();
    assert_eq!((read, said(&whole)), ([1; 4], false));

    let hour = |i: usize| dir.join(format!("audio-00{i}.flac"));
    std::fs::rename(hour(3), base.join("third")).unwrap();
    let (mut gone, read) = open();
    assert_eq!((read, said(&gone)), ([1, 1, 0, 0], true));
    assert!(!gone.names_no_position() && !gone.marks_unsaved());
    let settings = gone.shown_entry_settings(&m);
    let (m, _) = read_manifest(&dir).unwrap().unwrap();
    let rows = super::compare_take::table_of_take(&dir, &m, settings).unwrap();
    let rates: Vec<_> = (super::compare_take::kept_rows(&rows).iter())
        .map(|r| (r.position.clone(), r.rate_s_per_day.unwrap().round()))
        .collect();
    assert_eq!(rates, [("DU".to_string(), 5.0), ("DD".to_string(), 60.0)]);
    gone.set_masked(vec![(8.0, 9.0)]);
    gone.save_marks();
    assert!(gone.marks_unsaved(), "{:?}", gone.message);
    assert_eq!(std::fs::read_to_string(dir.join(MANIFEST)).unwrap(), listed);

    std::fs::rename(hour(1), base.join("first")).unwrap();
    let (none, read) = open();
    assert_eq!((read, said(&none)), ([0; 4], true));
    assert!(none.names_no_position() && !none.marks_unsaved());

    std::fs::rename(base.join("first"), hour(1)).unwrap();
    std::fs::rename(base.join("third"), hour(3)).unwrap();
    assert_eq!(open().1, [1; 4]);

    // Sound never saved, given its positions by hand with an hour gone:
    // they are of the sound left, and open so, moved to a watch or not.
    std::fs::remove_file(dir.join(MANIFEST)).unwrap();
    std::fs::remove_file(hour(3)).unwrap();
    let (mut left, _) = open();
    let end = left.heard_now().unwrap();
    let s = &mut left.bench.session;
    s.paint(0.0, 30.0, Position::DialDown, Position::DialUp, end);
    s.paint(30.0, end, Position::CrownLeft, Position::DialUp, end);
    left.save_marks();
    let pick = timegrapher_core::library::TakePick {
        lift: Some((48.0, true)),
        ..Default::default()
    };
    timegrapher_core::library::keep_take_pick(&dir, &pick, &Default::default()).unwrap();
    let (left, read) = open();
    assert_eq!(
        (read, said(&left)),
        ([0, 1, 0, 1], false),
        "{:?}",
        left.message
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Whichever of a take's hours is gone, the app reads no position on other
/// sound: its four positions, and one with all but its third hour masked,
/// which is never read on the fourth (#4495, #4496). With its first gone it
/// opens in none, all of it masked, and says why, and nothing is saved over
/// its times.
#[test]
fn whichever_hour_is_gone_no_position_moves_to_other_sound() {
    let base = std::env::temp_dir().join(format!("tg-app-any-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, four, _) = four_hours(&base);
    let mut one = four.clone();
    one.recordings.truncate(1);
    let e = &mut one.recordings[0];
    (e.position, e.start_s, e.end_s) = (Some("CD".into()), None, None);
    e.masked = vec![[0.0, 40.0], [60.0, 80.0]];
    let rates = [("DU", 5.0), ("DD", 60.0), ("CD", -90.0), ("CL", 150.0)];
    for (m, up_to) in [(&four, [0, 1, 2, 3]), (&one, [0, 0, 0, 1])] {
        let listed = toml::to_string(m).unwrap();
        std::fs::write(dir.join(MANIFEST), &listed).unwrap();
        for gone in 0..4 {
            let hour = dir.join(format!("audio-00{}.flac", gone + 1));
            std::fs::rename(&hour, base.join("away")).unwrap();
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.start_batch(&dir);
            let t = Instant::now();
            while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
                app.poll();
                std::thread::sleep(Duration::from_millis(20));
            }
            let name = format!("{gone} gone: {:?}", app.message);
            let settings = app.shown_entry_settings(m);
            let (now, _) = read_manifest(&dir).unwrap().unwrap();
            let rows = super::compare_take::table_of_take(&dir, &now, settings);
            let rows = rows.map_or_else(|_| Vec::new(), |t| super::compare_take::kept_rows(&t));
            let read: Vec<_> = (rows.iter())
                .filter_map(|r| Some((r.position.as_str(), r.rate_s_per_day?.round())))
                .collect();
            let want = match m.recordings.len() {
                1 => &rates[2..2 + up_to[gone]],
                _ => &rates[..up_to[gone]],
            };
            assert_eq!(read, want, "{name}");
            let shown = app.reading().and_then(|r| r.rate_s_per_day);
            assert!(
                shown.is_none_or(|r| want.iter().any(|w| w.1 == r.round())),
                "{name} {shown:?}"
            );
            let said = app.message.clone().unwrap().0;
            let lost = gone < 3;
            assert_eq!(
                said.contains(timegrapher_core::recorder::SOUND_GONE),
                lost,
                "{name}"
            );
            assert_eq!(app.names_no_position(), gone == 0, "{name}");
            if lost {
                app.set_masked(vec![(8.0, 9.0)]);
                app.save_marks();
                assert!(app.marks_unsaved(), "{name}");
            }
            assert_eq!(std::fs::read_to_string(dir.join(MANIFEST)).unwrap(), listed);
            std::fs::rename(base.join("away"), &hour).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The take in `dir` opened, once it is read.
fn opened(dir: &Path) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(dir);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(Duration::from_millis(20));
    }
    app
}

/// With an hour gone, the positions painted again on the sound left are saved
/// and read there when the take is opened again, whether they were painted
/// before the hour went or since: the file can't say which (#4495). They take
/// no notes, hours or masks of the sound that moved, saved again they are as
/// they were, and nothing is saved over the times kept while all is masked.
#[test]
fn positions_painted_again_on_the_sound_left_are_saved() {
    let base = std::env::temp_dir().join(format!("tg-app-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, mut four, _) = four_hours(&base);
    for e in &mut four.recordings {
        (e.notes, e.wind_h) = (e.position.clone(), Some(3.0));
        e.clock = Some(timegrapher_core::take::CLOCK_LOG.into());
    }
    let mut one = four.clone();
    one.recordings.truncate(1);
    one.recordings[0].end_s = None;
    one.recordings[0].masked = vec![[0.0, 4.0], [17.0, 70.0]];
    let open = || opened(&dir);
    let file = dir.join(MANIFEST);
    let away = base.join("away");
    for (m, gone, notes) in [
        (&four, 1, [None, None, None]),
        (&one, 1, [None, None, None]),
        (&four, 2, [Some("DU"), None, None]),
        (&one, 2, [Some("DU"), None, None]),
    ] {
        let listed = toml::to_string(m).unwrap();
        std::fs::write(&file, &listed).unwrap();
        let hour = dir.join(format!("audio-00{gone}.flac"));
        std::fs::rename(&hour, &away).unwrap();
        let mut app = open();
        let end = app.heard_now().unwrap();
        let at = [(0.0, 20.0), (20.0, 40.0), (40.0, end)];
        let codes = [Position::CrownUp, Position::CrownRight, Position::CrownLeft];
        let codes = match gone {
            1 => codes,
            _ => [Position::DialUp, codes[1], codes[2]],
        };
        for ((a, b), p) in at.into_iter().zip(codes).skip(gone - 1) {
            app.bench.take.brush = Some(p);
            app.paint_position(a, b);
        }
        if gone == 1 {
            app.save_marks();
            assert!(app.marks_unsaved(), "all masked: {:?}", app.message);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), listed);
            app.set_masked(Vec::new());
        }
        // Of those kept, what is of its own sound alone.
        let masks = match (m.recordings.len(), gone) {
            (1, 2) => vec![(0.0, 4.0), (17.0, 20.0)],
            _ => Vec::new(),
        };
        app.save_marks();
        assert!(!app.marks_unsaved(), "{:?}", app.message);
        let mut app = open();
        assert_eq!(app.bench.take.masked, masks);
        app.set_masked([&masks[..], &[(56.0, 57.0)]].concat());
        app.save_marks();
        let text = std::fs::read_to_string(&file).unwrap();
        let line = timegrapher_core::recorder::OF_SOUND_LEFT;
        assert_eq!(text.matches(line).count(), 1, "{text}");
        assert!(gone == 2 || !text.contains("[[recorded]]"), "{text}");
        assert!(!app.names_no_position() && !app.marks_unsaved(), "{text}");
        let (now, _) = read_manifest(&dir).unwrap().unwrap();
        assert_eq!(now.placed_to_s, None);
        let said: Vec<_> = now.recordings.iter().map(|e| e.notes.as_deref()).collect();
        assert_eq!(said, notes, "{text}");
        let wound = now.recordings.iter().map(|e| e.wind_h.is_some());
        assert!(wound.eq(notes.map(|n| n.is_some())), "{text}");
        assert!(now.recordings.iter().all(|e| e.clock.is_some()), "{text}");
        let settings = app.shown_entry_settings(&now);
        let table = super::compare_take::table_of_take(&dir, &now, settings).unwrap();
        let read: Vec<_> = (super::compare_take::kept_rows(&table).iter())
            .filter_map(|r| Some((r.position.clone(), r.rate_s_per_day?.round())))
            .collect();
        let first = [60.0, 5.0][gone - 1];
        let want = [(codes[0], first), (codes[1], -90.0), (codes[2], 150.0)];
        let mut want = want.map(|(p, r)| (p.code().to_string(), r)).to_vec();
        want.sort_by_key(|w| read.iter().position(|r| r.0 == w.0));
        assert_eq!(read, want, "{text}");
        std::fs::rename(&away, &hour).unwrap();
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Painted in part on the sound left: with the first hour gone, the rest is
/// in no position; painted only before a gap, it is refused, so that the
/// positions after that stay listed (#4495, #4570).
#[test]
fn sound_left_painted_in_part_names_and_drops_no_other() {
    let base = std::env::temp_dir().join(format!("tg-app-part-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, _, listed) = four_hours(&base);
    let (file, away) = (dir.join(MANIFEST), base.join("away"));
    let cr = |start_s, end_s| ("CR", start_s, end_s);
    let past = ("DU", Some(2.0), Some(10.0));
    let end = f64::INFINITY;
    // The hour gone, what is painted, and the entries saved: cut at the gap,
    // as what is after it is of other sound.
    for (gone, (a, b), saved) in [
        (1, (20.0, 40.0), vec![cr(Some(20.0), Some(40.0))]),
        (1, (0.0, end), vec![cr(None, None)]),
        (2, (0.0, 10.0), Vec::new()),
        (
            2,
            (10.0, end),
            vec![past, cr(Some(10.0), Some(20.0)), cr(Some(20.0), None)],
        ),
    ] {
        std::fs::write(&file, &listed).unwrap();
        let hour = dir.join(format!("audio-00{gone}.flac"));
        std::fs::rename(&hour, &away).unwrap();
        let mut app = opened(&dir);
        app.set_masked(Vec::new());
        assert_eq!(app.names_no_position(), gone == 1);
        assert_eq!(app.opened_entries().is_empty(), gone == 1);
        assert_eq!(app.free_stretches().is_empty(), gone == 1);
        app.bench.take.brush = Some(Position::CrownRight);
        app.paint_position(a, b);
        assert!(!app.names_no_position());
        app.save_marks();
        assert_eq!(app.marks_unsaved(), saved.is_empty(), "{:?}", app.message);
        let shown = app.opened_entries();
        let text = std::fs::read_to_string(&file).unwrap();
        if saved.is_empty() {
            assert_eq!(text, listed);
        } else {
            let (now, _) = read_manifest(&dir).unwrap().unwrap();
            let at: Vec<_> = (now.recordings.iter())
                .map(|e| (e.position.as_deref().unwrap(), e.start_s, e.end_s))
                .collect();
            assert_eq!(at, saved, "{text}");
            if gone == 1 {
                assert_eq!(opened(&dir).opened_entries(), shown, "{text}");
            }
        }
        std::fs::rename(&away, &hour).unwrap();
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take in one position with no time in its session file, its first hour's
/// file gone, then masked: the mask is of the sound left, and is there when
/// the take is opened again (#4496).
#[test]
fn a_mask_saved_with_the_first_hour_gone_opens_as_saved() {
    let base = std::env::temp_dir().join(format!("tg-app-mask-left-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, mut m, _) = four_hours(&base);
    m.recordings.truncate(1);
    m.recordings[0].start_s = None;
    m.recordings[0].end_s = None;
    std::fs::write(dir.join(MANIFEST), toml::to_string(&m).unwrap()).unwrap();
    std::fs::remove_file(dir.join("audio-001.flac")).unwrap();
    let open = || {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.start_batch(&dir);
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        app
    };
    let masks = vec![(20.0, 60.0)];
    let mut app = open();
    app.set_masked(masks.clone());
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let app = open();
    assert_eq!(app.bench.take.masked, masks);
    assert!(!app.names_no_position(), "{:?}", app.message);
    let (m, _) = read_manifest(&dir).unwrap().unwrap();
    assert_eq!(m.placed_to_s, None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take listed in one position, an hour's file gone from its middle, then
/// painted: what is painted is of the sound left, and is there when the take
/// is opened again (#4254).
#[test]
fn positions_painted_with_an_hour_gone_open_as_painted() {
    let base = std::env::temp_dir().join(format!("tg-app-hour-painted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (dir, mut m, _) = four_hours(&base);
    m.recordings.truncate(1);
    m.recordings[0].start_s = None;
    m.recordings[0].end_s = None;
    std::fs::write(dir.join(MANIFEST), toml::to_string(&m).unwrap()).unwrap();
    std::fs::remove_file(dir.join("audio-003.flac")).unwrap();
    let open = || {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.start_batch(&dir);
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
            std::thread::sleep(Duration::from_millis(20));
        }
        app
    };
    let mut app = open();
    let end = app.heard_now().unwrap();
    let s = &mut app.bench.session;
    s.paint(40.0, end, Position::CrownLeft, Position::DialUp, end);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    let mut again = open();
    let at: Vec<_> = (again.bench.session.stretches().iter())
        .map(|s| s.1)
        .collect();
    assert_eq!(at, [Position::DialUp, Position::CrownLeft]);
    again.set_masked(vec![(8.0, 9.0)]);
    again.save_marks();
    assert!(!again.marks_unsaved(), "{:?}", again.message);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test or a Dynamic Poise Test saved part way, then quit
/// without saving the rest: the take keeps the positions finished by then,
/// as Stop Test would (#4191).
#[test]
fn a_test_saved_part_way_keeps_its_finished_positions() {
    use timegrapher_core::library::POISE_TEST_FILE;
    for (name, test) in [
        ("positions", guided::Test::new()),
        ("poise", guided::Test::poise()),
    ] {
        let base = std::env::temp_dir().join(format!("tg-app-part-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut begun = TimegrapherApp::with_devices(Vec::new(), None);
        begun.bench.test.guided = Some(test);
        let none = begun.results_files().unwrap();
        assert!(none.is_empty(), "{name}: none finished");
        let test = begun.bench.test.guided.take().unwrap();
        let (mut app, _) = two_positions_measured(&base, test);
        app.poll();
        app.guided_tick(&egui::Context::default());
        let done = app.bench.test.guided.as_ref().unwrap().readings_so_far();
        let done: Vec<_> = done.iter().map(|r| r.position.file_code()).collect();
        assert_eq!(done.len(), 2, "{name}");
        assert!(!app.metadata_unsaved());
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        assert!(!app.metadata_unsaved(), "{name}");
        let take = app.bench.session.saved_to().expect("saved").to_path_buf();
        app.set_lift(44.0);
        app.bench_exit(true);
        assert_eq!(take.join(POISE_TEST_FILE).is_file(), name == "poise");
        let kept = std::fs::read_to_string(take.join(guided::RESULTS_FILE));
        if name == "positions" {
            let kept = guided::FullWind::from_json(&kept.unwrap()).unwrap();
            let rows: Vec<_> = kept.positions.iter().map(|p| p.position.as_str()).collect();
            assert_eq!(rows, done);
            assert!(kept.listened && kept.lift_angle_deg != Some(44.0));
        } else {
            assert!(kept.is_err());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A beat rate picked while a Positions Test runs, its take saved part way,
/// then quit without saving the rest: the positions finished by then, read
/// at the rate before, are read again at the one saved (#4490).
#[test]
fn a_test_saved_part_way_at_another_beat_rate_is_read_again() {
    let base = std::env::temp_dir().join(format!("tg-app-part-rate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (mut app, _) = two_positions_measured(&base, guided::Test::new());
    app.poll();
    app.guided_tick(&egui::Context::default());
    app.change_bph(Some(21_600));
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("saved").to_path_buf();
    app.bench_exit(true);
    drop(app);
    let kept = results_again::kept(&take).unwrap();
    let outdated = results_again::outdated(&take);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(kept.bph, Some(21_600));
    assert!(kept.positions.iter().all(|r| r.rate_s_per_day.is_some()));
    assert!(outdated, "read at 28800");
}

/// A Positions Test begun with the watch already dial up: the strip
/// marks Dial Up from the start, with the time before the test named,
/// though the watch never moved.
#[test]
fn a_positions_test_is_marked_from_its_first_position() {
    let mut app = synthetic(20.0, 0.0);
    assert!(app.position_bands().is_empty(), "one position, no test");
    let mut test = guided::Test::new();
    test.tick(5.0);
    app.bench.test.guided_unused = test.unused(10.0);
    app.bench.test.guided_measured = test.measured(10.0);
    let bands = app.position_bands();
    assert_eq!(bands.len(), 1);
    assert_eq!(bands[0].2, "Dial Up (DU)");
    let settles = app.strip_settles();
    assert_eq!(settles[0], (0.0, 5.0, guided::BEFORE_TEST));
    assert_eq!(settles[1], (5.0, 10.0, guided::SETTLING));
    // The test's settling leaves the readings as a move's does; the time
    // before it began stays read, and neither is a mask by hand (#1233).
    app.mask_engine();
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().masked(),
        [(5.0, 10.0)]
    );
    assert!(app.bench.take.masked.is_empty());
    // A move's settling before the test began is culled though the strip
    // shades it as the time before the test; the rest of that time is not.
    app.bench.session.load(
        &[(0.0, Position::DialDown), (1.0, Position::DialUp)],
        &[(1.0, 3.0)],
    );
    // Shaded as settling where it is culled, settling winning the overlap;
    // the rest of the time before the test keeps its kind (Hugh).
    assert_eq!(
        app.strip_settles(),
        [
            (0.0, 1.0, guided::BEFORE_TEST),
            (1.0, 3.0, guided::SETTLING),
            (3.0, 5.0, guided::BEFORE_TEST),
            (5.0, 10.0, guided::SETTLING),
        ]
    );
    app.mask_engine();
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().masked(),
        [(1.0, 3.0), (5.0, 10.0)]
    );
    assert!(app.bench.take.masked.is_empty());
    // A move's settling overlapping the test's merges with it, one band
    // and one mask.
    app.bench.session.load(
        &[
            (0.0, Position::DialDown),
            (1.0, Position::DialUp),
            (4.0, Position::DialDown),
        ],
        &[(1.0, 3.0), (4.0, 6.0)],
    );
    assert_eq!(
        app.strip_settles(),
        [
            (0.0, 1.0, guided::BEFORE_TEST),
            (1.0, 3.0, guided::SETTLING),
            (3.0, 4.0, guided::BEFORE_TEST),
            (4.0, 10.0, guided::SETTLING),
        ]
    );
    app.mask_engine();
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().masked(),
        [(1.0, 3.0), (4.0, 10.0)]
    );
}

/// A new position keeps the strip's beats and marks the stretch; the
/// readings and the distributions take only the position the watch is
/// in, and going back to an earlier position joins its stretches for
/// the steadiness tests.
/// Each position button's bar fills with the seconds heard in that
/// position: settled and not masked, other positions' time left out.
/// The whole reading names the position on show only where the take
/// reads more than one: an opening stretch moved off within the Settle is
/// the watch being handled and not one of them (#1980, Trevor on #2148).
#[test]
fn a_handled_opening_is_not_a_position_the_whole_reading_names() {
    for (opening, want) in [(5.0, "the whole take"), (20.5, "all of Dial Down")] {
        let mut app = synthetic(opening, 0.0);
        app.bench.session.listen();
        app.bench.session.set_state(session::State::Paused {
            since: Instant::now(),
        });
        let moved = app.bench.recording.live.as_ref().unwrap().duration_s();
        app.set_position(Position::DialDown);
        app.bench.session.start_settle(moved);
        let cfg = SynthConfig {
            duration_s: 40.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
        assert_eq!(app.bench.session.stretches().len(), 2, "opening {opening}");
        assert_eq!(app.whole_named(), want, "opening {opening}");
        // Named as Position Names has it (#3858).
        if opening > SETTLE_S {
            app.bench.take.position = Position::CrownDown;
            app.position_names = super::position::Names::Pendant;
            assert_eq!(app.whole_named(), "all of Pendant Down");
        }
    }
}

/// The Distributions pane's 2 s windows are the settled stretch of the
/// position the watch is in now, picked by core's one rule (#636): none
/// from the position before, and none from the settling.
#[test]
fn the_distributions_take_the_windows_of_the_position_now() {
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    let before = app.position_windows().len();
    assert!(before > 0, "Dial Up's own windows");
    let moved = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.set_position(Position::DialDown);
    app.bench.session.start_settle(moved);
    let cfg = SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 220.0, |_| 0.0);
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    let wins = app.position_windows();
    assert!(wins.len() > 5, "{} windows", wins.len());
    let settled = moved + app.bench.session.settle_len();
    for w in &wins {
        let mid = 0.5 * (w.start_s + w.end_s);
        assert!(
            mid >= settled,
            "a window at {mid} s, settled from {settled} s"
        );
        let a = w.mean().unwrap();
        assert!((a - 220.0).abs() < 15.0, "Dial Down reads 220, not {a}");
    }
}

/// A stop marked under 10 s is listed for the Dynamic Poise pane by the
/// name its table gives it, by the hour (#2128).
fn short_named_by_the_hour(t: &guided::FreeTable) {
    assert!(t.short.iter().any(|s| s.0 == "Crown Up (3H)"), "{t:?}");
}

/// With no guided test, the Positions Test pane reads every position
/// marked in the take: each one's settled duration and readings, the
/// positions never marked, and the largest rate difference.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn the_positions_table_reads_a_free_take() {
    let mut app = synthetic(40.0, 0.0);
    app.bench.session.listen();
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    let cfg = SynthConfig {
        duration_s: 40.0,
        rate_s_per_day: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    // Moved while listening, so the settling starts at once.
    let moved = |app: &mut TimegrapherApp, p: Position| {
        app.bench.session.set_state(session::State::Listening);
        app.set_position(p);
        app.bench.session.set_state(session::State::Paused {
            since: Instant::now(),
        });
    };
    moved(&mut app, Position::DialDown);
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let row = |label: &str| t.rows.iter().find(|r| r.0 == label).unwrap().clone();
    let du = row("Dial Up (DU)");
    let dd = row("Dial Down (DD)");
    let (guided::FreeCell::Read(du_rate, ..), guided::FreeCell::Read(dd_rate, ..)) = (&du.2, &dd.2)
    else {
        panic!("{t:?}");
    };
    assert!(du_rate.unwrap().abs() < 5.0, "{du_rate:?}");
    assert!((dd_rate.unwrap() - 60.0).abs() < 5.0, "{dd_rate:?}");
    // Dial Down's settling is left out of its duration.
    assert!(
        (dd.1 - (40.0 - app.bench.session.settle_len())).abs() < 1.0,
        "{}",
        dd.1
    );
    assert_eq!(row("Crown Up (CU, 3H)").2, guided::FreeCell::NotMarked);
    assert_eq!(t.read, 2);
    assert!((t.largest[0].unwrap() - 60.0).abs() < 8.0);
    // The mean and the largest differences are core's, over the two
    // positions read.
    let (
        guided::FreeCell::Read(Some(du_rate), Some(du_amp), Some(du_be)),
        guided::FreeCell::Read(Some(dd_rate), Some(dd_amp), Some(dd_be)),
    ) = (&du.2, &dd.2)
    else {
        panic!("{t:?}");
    };
    let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
    assert!(near(t.mean[0], (du_rate + dd_rate) / 2.0));
    assert!(near(t.mean[1], (du_amp + dd_amp) / 2.0));
    assert!(near(t.mean[2], (du_be + dd_be) / 2.0));
    assert!(near(t.largest[0], (du_rate - dd_rate).abs()));
    assert!(near(t.largest[1], (du_amp - dd_amp).abs()));
    assert!(near(t.largest[2], (du_be - dd_be).abs()));

    // The pane draws it, with Each Position's word for a free take.
    let ctx = themed();
    let mut drawn = String::new();
    let mut shapes = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::PositionsTest);
                app.positions_pane(ui);
            });
        });
        drawn = format!("{:?} {:?}", out.shapes, theme::tools_drawn(&ctx));
        shapes = out.shapes;
    }
    // Each unit's line, under its column's name, clear of the first row's
    // stripe (Walter's walk of #1110).
    let at = |want: &str| {
        shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == want => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    };
    let row = at("Dial Up (DU)").expect("first row drawn");
    let stripe = shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.contains(row.center()) && r.rect.height() < 40.0 => {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("first row striped");
    for unit in ["s/d", "°", "ms"] {
        let u = at(unit).unwrap_or_else(|| panic!("{unit} drawn"));
        assert!(u.bottom() <= stripe.top(), "{unit} {u:?} under {stripe:?}");
    }
    let missing: Vec<&str> = [
        "This Take",
        "Duration",
        "Not marked",
        "Average",
        "Largest Difference",
        "2 of 6",
    ]
    .into_iter()
    .filter(|want| !drawn.contains(want))
    .collect();
    // Each Position's scope is its field's hover alone, not a note on the
    // pane (Hugh, #1528).
    let moved_out = drawn.contains("Each Position applies only");
    assert!(missing.is_empty() && !moved_out, "{missing:?}: {drawn}");

    // A position too short to read says so.
    moved(&mut app, Position::CrownUp);
    let audio = generate(
        &SynthConfig {
            duration_s: app.bench.session.settle_len() + 5.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    let t = app.free_table(&egui::Context::default()).unwrap();
    let cu = t.rows.iter().find(|r| r.0 == "Crown Up (CU, 3H)").unwrap();
    assert_eq!(cu.2, guided::FreeCell::Short, "{t:?}");
    short_named_by_the_hour(&t);
    // Twelve seconds more: 17 s measured, which holds a whole 10 s
    // reading on the take's tiling (readings start on multiples of 5 s,
    // #636) whatever the position's phase.
    let audio = generate(
        &SynthConfig {
            duration_s: 12.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    let t = app.free_table(&egui::Context::default()).unwrap();
    let cu = t.rows.iter().find(|r| r.0 == "Crown Up (CU, 3H)").unwrap();
    assert!(
        matches!(cu.2, guided::FreeCell::Read(Some(_), Some(_), Some(_))),
        "{t:?}"
    );
    // A second masked in its middle leaves 11 s with no 10 s clear for a
    // rate. Its regularity is judged as live judges it, looking back to
    // the mask, where no whole window fits, so the beats' sound says a
    // watch (Norm on #1688): the row keeps the amplitude and beat error
    // its shorter windows give, and no rate.
    let end = app.latest_s();
    app.bench.take.masked.push((end - 7.0, end - 6.0));
    let t = app.free_table(&egui::Context::default()).unwrap();
    let cu = t.rows.iter().find(|r| r.0 == "Crown Up (CU, 3H)").unwrap();
    assert!(
        matches!(cu.2, guided::FreeCell::Read(None, Some(_), Some(_))),
        "{t:?}"
    );
}

#[test]
fn the_positions_table_reads_again_every_second_in_the_background_while_listening() {
    let base = std::env::temp_dir().join(format!("tg-free-table-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    let feed = |app: &mut TimegrapherApp, s: f64| {
        let cfg = SynthConfig {
            duration_s: s,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    };
    feed(&mut app, 30.0);
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running());
    let ctx = egui::Context::default();
    let du = |t: &guided::FreeTable| t.rows.iter().find(|r| r.0 == "Dial Up (DU)").unwrap().1;
    // The first table is read at once, to the last whole second.
    let first = app.free_table(&ctx).expect("a table");
    assert_eq!(du(&first), app.latest_s().floor());
    // Under a second more: the same second, the same table, nothing read.
    feed(&mut app, 0.5);
    assert_eq!(app.latest_s().floor(), du(&first));
    assert_eq!(du(&app.free_table(&ctx).unwrap()), du(&first));
    assert!(app.bench.results.free_job.borrow().is_none());
    // Into the next seconds: the table on show stays while the next is
    // read in the background, then the next one shows.
    feed(&mut app, 2.0);
    assert_eq!(du(&app.free_table(&ctx).unwrap()), du(&first));
    assert!(app.bench.results.free_job.borrow().is_some());
    let since = Instant::now();
    let next = loop {
        let t = app.free_table(&ctx).unwrap();
        if du(&t) != du(&first) {
            break t;
        }
        assert!(since.elapsed().as_secs() < 30, "never read again");
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(du(&next), app.latest_s().floor());
    assert!(
        du(&next) >= du(&first) + 2.0,
        "{} {}",
        du(&first),
        du(&next)
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Each table read while listening leaves its window fits for the next, so
/// that one fits only the sound new to it (#4759); a new session lets them go.
#[test]
fn a_table_read_while_listening_leaves_its_fits_for_the_next() {
    let base = std::env::temp_dir().join(format!("tg-free-fits-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let feed = |app: &mut TimegrapherApp, s: f64| {
        let cfg = SynthConfig {
            duration_s: s,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    };
    let held = |app: &TimegrapherApp| format!("{:?}", app.bench.results.free_fits.borrow());
    let none = format!("{:?}", core_session::KeptFits::default());
    feed(&mut app, 30.0);
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.quick_listen = true;
    let ctx = egui::Context::default();
    app.free_table(&ctx).expect("a table");
    let first = held(&app);
    assert_ne!(first, none, "the first table's");
    feed(&mut app, 10.0);
    app.free_table(&ctx).expect("the table on show");
    assert_eq!(held(&app), none, "with the table being read");
    let since = Instant::now();
    while app.bench.results.free_job.borrow().is_some() {
        assert!(since.elapsed().as_secs() < 30, "never read again");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.free_table(&ctx).expect("a table");
    }
    let next = held(&app);
    assert!(next != none && next != first, "the next table's");
    app.new_take(NewTake::Positions, true);
    assert_eq!(held(&app), none, "gone with the sound");
    let _ = std::fs::remove_dir_all(&base);
}

/// New Test over a Quick Listen whose Positions Test table was being
/// read again in the background: that read goes with the listening, so
/// neither the test set up nor Cancel Test after it shows "Reading the
/// take…" for a read that isn't happening (Shane, #2329).
#[test]
fn new_test_over_a_listen_leaves_no_table_being_read() {
    let base = std::env::temp_dir().join(format!("tg-free-table-new-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let feed = |app: &mut TimegrapherApp, s: f64| {
        let cfg = SynthConfig {
            duration_s: s,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    };
    feed(&mut app, 30.0);
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.quick_listen = true;
    let ctx = egui::Context::default();
    app.free_table(&ctx).expect("a table");
    feed(&mut app, 2.0);
    app.free_table(&ctx).expect("the table on show");
    assert!(
        app.bench.results.free_job.borrow().is_some(),
        "the next one being read"
    );
    // New Test, its sound asked about and let go.
    app.new_take(NewTake::Positions, true);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    assert!(
        !app.free_table_reading(),
        "no read under way for the test set up"
    );
    assert!(
        app.free_table_shown(&ctx).is_none(),
        "nothing of the take before"
    );
    app.leave_ready_test();
    assert!(!app.free_table_reading(), "nor after Cancel Test");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_guided_test_reads_the_position_under_way_as_it_is_measured() {
    let mut app = synthetic(20.0, 0.0);
    let start = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(5.0, 60.0);
    test.tick(start);
    app.bench.test.guided = Some(test);
    let ctx = egui::Context::default();
    // One stretch of sound at +30 s/d, heard in two parts.
    let audio = generate(
        &SynthConfig {
            duration_s: 40.0,
            rate_s_per_day: 30.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let (first, rest) = audio.samples.split_at(12 * 48_000);
    let feed = |app: &mut TimegrapherApp, samples: &[f32]| {
        hear_all(app.bench.recording.live.as_mut().unwrap(), samples);
    };
    // Settled, but under 10 s measured: nothing to show yet.
    feed(&mut app, first);
    assert_eq!(app.guided_live(&ctx), None);
    // 35 s measured: its figures so far.
    feed(&mut app, rest);
    let Some(guided::FreeCell::Read(Some(rate), Some(_), _)) = app.guided_live(&ctx) else {
        panic!("{:?}", app.guided_live(&ctx));
    };
    assert!((rate - 30.0).abs() < 5.0, "{rate}");
}

/// While a take is read, the status bar's bar says how far, not the
/// take's name again: that is already at the bar's left.
#[test]
fn the_analysing_bar_says_how_far_not_the_name() {
    assert_eq!(batch_words(0.374, true), "Analysing, 37%");
    assert_eq!(batch_words(0.0, false), "Analysing…");
}

/// Stop Test… on the Listen card, answered Stop Test, keeps the
/// positions measured in the table, stops listening, and leaves the
/// position free to set again.
#[test]
fn a_positions_tests_stop_keeps_its_rows_and_stops_listening() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-stop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let start = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(1.0, 5.0);
    test.tick(start);
    app.bench.test.guided = Some(test);
    assert!(app.guided_running());
    assert!(app.test_listening());
    app.stop_test();
    assert!(app.bench.session.paused(), "listening stopped");
    let kept = app.bench.test.guided.as_ref().expect("the table stays");
    assert!(kept.readings.is_some(), "finished");
    assert!(!app.guided_running());
    assert!(app.bench.recording.capture.is_none());
    // A finished test sets nothing while listening goes on.
    let _tx2 = queued_capture(&mut app, &base);
    app.bench.session.listen();
    assert!(app.running() && app.position_editable());
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The microphone unplugged, or the disk full, in the middle of a
/// Positions Test ends it as Stop Test does: the positions measured stay
/// in the table, and no banner goes on measuring over an input that is
/// gone (#4138). The status bar says why, its take's save under it.
#[test]
fn a_positions_test_whose_input_fails_ends_with_its_rows() {
    for (tag, fails, why) in [
        ("input", Some("device unplugged"), "Input stopped."),
        ("disk", None, "no space left"),
    ] {
        let base = std::env::temp_dir().join(format!("tg-app-guided-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut app = synthetic(20.0, 0.0);
        app.bench.session.listen();
        let info = app.info("test", 48000, 16);
        app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
        let tx = queued_capture(&mut app, &base);
        let end = app.bench.recording.live.as_ref().unwrap().duration_s();
        let mut test = guided::Test::new().timed(0.5, 10.0);
        test.tick(end - 15.0);
        assert_eq!(test.tick(end - 4.0), guided::Phase::Turn, "{tag}");
        test.advance(end - 4.0);
        app.bench.test.guided = Some(test);
        assert!(app.guided_running() && app.test_listening(), "{tag}");
        match fails {
            Some(e) => {
                tx.send(timegrapher_core::capture::Event::Error(e.into()))
                    .unwrap();
                app.poll_for(std::time::Duration::from_millis(200));
            }
            None => app.recording_failed("no space left on device".into()),
        }
        assert!(app.bench.recording.capture.is_none(), "{tag}: let go");
        assert!(!app.guided_running(), "{tag}: ended");
        app.guided_tick(&egui::Context::default());
        let kept = app.bench.test.guided.as_mut().expect("the table stays");
        let phase = kept.tick(end);
        assert!(!guided::shows_banner(kept, phase), "{tag}: {phase:?}");
        assert_eq!(kept.readings.as_ref().map(|r| r.len()), Some(1), "{tag}");
        if fails.is_some() {
            app.done_msg("Saved it".into());
        }
        let said = app.message.as_ref().map(|m| m.0.clone()).unwrap();
        assert!(said.contains(why), "{tag}: {said}");
        drop(tx);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// New Test sets the Positions Test up on the Bench and starts
/// nothing: the pane shows, the Position card reads Dial Up, and the
/// status bar says the test is ready, not started.
#[test]
fn a_new_positions_test_waits_ready_on_the_bench() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.watches_view.view = View::Watches;
    set_pane_visible(
        &mut app.bench.panes_view.panes.tiles,
        Pane::PositionsTest,
        false,
    );
    app.set_position(Position::CrownDown);
    app.new_take(NewTake::Positions, false);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    assert!(app.bench.test.guided.is_none() && !app.running());
    assert_eq!(app.watches_view.view, View::Bench);
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::PositionsTest
    ));
    assert_eq!(app.bench.take.position, Position::DialUp);
    let words = app.status_words();
    assert!(
        words.contains("Positions Test") && words.ends_with(" · Ready"),
        "{words}"
    );
    // With no watch, nothing holds Start Test back.
    assert_eq!(app.start_test_why_not(), None);
}

/// A Positions Test set up for 24 Hours After is set against one of
/// the picked watch's own full-wind tests, picked in Compare With:
/// picking another watch while it waits offers that watch's, and
/// Start Test waits for the pick.
#[test]
fn a_ready_test_finds_the_picked_watchs_full_wind() {
    let base = std::env::temp_dir().join(format!("tg-app-ready-wind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Seiko 5")).unwrap();
    lib.add(&library::Watch::new("Daytona")).unwrap();
    let seiko = lib.find("Seiko 5").unwrap().watch.id.clone();
    let daytona = lib.find("Daytona").unwrap();
    let (daytona, take) = (
        daytona.watch.id.clone(),
        daytona.dir.join(library::TAKES).join("full wind"),
    );
    drop(lib);
    // Daytona's full-wind test, begun 31 h ago.
    std::fs::create_dir_all(&take).unwrap();
    let full = guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: String::new(),
        began_unix: guided::unix_now() - 31.0 * 3600.0,
        watch: "Daytona".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: vec![guided::KeptRow {
            position: "DU".into(),
            rate_s_per_day: Some(4.0),
            amplitude_deg: Some(290.0),
            beat_error_ms: Some(0.3),
            beat_error_source: Some(timegrapher_core::session::BeatErrorSource::Unlock),
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
            correction: None,
            clock_corrected: None,
        }],
        stops: Vec::new(),
        sphere: None,
    };
    std::fs::write(take.join(guided::RESULTS_FILE), full.to_json()).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&seiko);
    // Nothing in its way: the pane says to wind the watch and start.
    app.new_take(NewTake::Positions, false);
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    assert!(drawn.contains("press Start Test"), "{drawn}");
    app.bench.test.guided_after = true;
    app.new_take(NewTake::Positions, false);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    let why = app.start_test_why_not();
    assert!(
        why.as_deref()
            .is_some_and(|w| w.starts_with("Seiko 5 has no")),
        "{why:?}"
    );
    // The pane says so, and not to wind the watch and start (#3908).
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    assert!(drawn.contains("Seiko 5 has no"), "{drawn}");
    assert!(!drawn.contains("press Start Test"), "{drawn}");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let frame = |app: &mut TimegrapherApp| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.panels(ctx));
    };
    app.pick_watch(&daytona);
    frame(&mut app);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    // Offered, not picked for you.
    assert_eq!(app.bench.test.guided_choices.len(), 1);
    assert_eq!(app.bench.test.guided_earlier, None);
    let why = app.start_test_why_not();
    assert!(
        why.as_deref()
            .is_some_and(|w| w.starts_with("Pick the full-wind test")),
        "{why:?}"
    );
    app.pick_full_wind(0);
    assert_eq!(app.start_test_why_not(), None);
    assert_eq!(
        app.bench
            .test
            .guided_earlier
            .as_ref()
            .map(|f| f.watch.as_str()),
        Some("Daytona")
    );
    // And back: Seiko 5 has none.
    app.pick_watch(&seiko);
    frame(&mut app);
    assert!(app.start_test_why_not().is_some());
    let _ = std::fs::remove_dir_all(&base);
}

/// A full-wind test for Compare With, from the watch named `watch`.
pub(super) fn full_wind_named(watch: &str) -> guided::FullWind {
    guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: String::new(),
        began_unix: 0.0,
        watch: watch.into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: Vec::new(),
        stops: Vec::new(),
        sphere: None,
    }
}

/// With no watch there is no Compare With, and a full-wind table loaded
/// can be below This Take, out of sight: the status bar says the take is
/// being read, then where its table is (#2911). A read let go, or a watch
/// picked, whose Compare With says both, leaves nothing said.
#[test]
fn loading_a_full_wind_take_with_no_watch_is_said_in_the_status_bar() {
    let base = std::env::temp_dir().join(format!("otg-2911-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("kept take");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(timegrapher_core::take::MANIFEST), "").unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let said = |app: &TimegrapherApp| app.message.as_ref().map(|m| m.0.clone());
    app.read_compare_take(dir.clone());
    assert_eq!(said(&app).as_deref(), Some("Reading kept take…"));
    app.set_compare_with(None, false);
    assert_eq!(said(&app), None, "let go");
    app.read_compare_take(dir.clone());
    app.error("Something else".into());
    app.set_compare_with(None, false);
    assert_eq!(said(&app).as_deref(), Some("Something else"));
    let read = |app: &mut TimegrapherApp| {
        app.read_compare_take(dir.clone());
        // Stood in for by a read under the test's own hand.
        let (tx, reading) = super::compare_take::Reading::pending("kept take");
        app.bench.test.compare_take = Some(reading);
        tx.send(Ok(full_wind_named("A"))).unwrap();
        app.poll_compare_take();
        assert!(app.bench.test.guided_earlier.is_some());
    };
    read(&mut app);
    assert_eq!(
        said(&app).as_deref(),
        Some("Loaded kept take as the Full Wind table, the last in the Positions Test pane.")
    );
    app.message = None;
    app.use_library(Some(base.join("Timegrapher Data")));
    app.watches_view.watch_form = Some(watches::Form {
        watch: library::Watch::new("Pepsi"),
        new: true,
        error: None,
    });
    app.save_watch_form();
    assert!(app.open_watch().is_some());
    read(&mut app);
    assert_eq!(said(&app), None);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Compare With is empty, a take being read, or a choice made: a take
/// still being read when another full-wind test is picked never lands
/// over it, whichever finishes first, and Start Test waits for a take
/// being read, then takes what it read, never the choice it replaced
/// (#2411, Astra finding 10).
#[test]
fn a_take_still_read_for_compare_with_never_replaces_a_newer_pick() {
    let (a, b) = (full_wind_named("A"), full_wind_named("B"));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.new_take(NewTake::Positions, false);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    app.bench.test.guided_choices = vec![b.clone()];
    let earlier = |app: &TimegrapherApp| app.bench.test.guided_earlier.clone();
    // A's read lands after B is picked: B stays.
    let (tx, reading) = super::compare_take::Reading::pending("A");
    app.bench.test.compare_take = Some(reading);
    app.pick_full_wind(0);
    let _ = tx.send(Ok(a.clone()));
    app.poll_compare_take();
    assert_eq!(earlier(&app), Some(b.clone()), "the newer pick stands");
    assert!(app.bench.test.compare_take.is_none());
    assert!(!app.bench.test.guided_earlier_file);
    // A's read lands before B is picked: B, the later choice.
    let (tx, reading) = super::compare_take::Reading::pending("A");
    app.bench.test.compare_take = Some(reading);
    let _ = tx.send(Ok(a.clone()));
    app.poll_compare_take();
    assert_eq!(earlier(&app), Some(a.clone()));
    assert!(app.bench.test.guided_earlier_file);
    app.pick_full_wind(0);
    assert_eq!(earlier(&app), Some(b.clone()));
    // Cleared while A is read: A never lands either.
    let (tx, reading) = super::compare_take::Reading::pending("A");
    app.bench.test.compare_take = Some(reading);
    app.set_compare_with(None, false);
    let _ = tx.send(Ok(a.clone()));
    app.poll_compare_take();
    assert_eq!(earlier(&app), None);
    // Start Test pressed while A is read, with B picked before: it
    // waits, and says why, rather than start against B.
    app.pick_full_wind(0);
    let dir = std::env::temp_dir().join(format!("tg-app-2411-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(timegrapher_core::take::MANIFEST), "").unwrap();
    app.read_compare_take(dir.clone());
    assert!(app.bench.test.compare_take.is_some(), "being read");
    assert_eq!(earlier(&app), None, "B is no longer the choice");
    let why = app.start_test_why_not();
    assert!(
        why.as_deref().is_some_and(|w| w.starts_with("Reading ")),
        "{why:?}"
    );
    // Stood in for by a read under the test's own hand.
    let (tx, reading) = super::compare_take::Reading::pending("A");
    app.bench.test.compare_take = Some(reading);
    app.start_ready_test();
    assert_eq!(app.ready_test(), Some(NewTake::Positions), "still waiting");
    assert!(app.bench.test.guided.is_none());
    assert!(app.bench.recording.capture.is_none(), "nothing began");
    // A lands with the Positions Test pane hidden, so Compare With is
    // never drawn: the window's frame collects it all the same, and
    // Start takes A.
    app.show_pane(Pane::PositionsTest, false);
    let _ = tx.send(Ok(a.clone()));
    let ctx = egui::Context::default();
    theme::install(&ctx);
    frames(&mut app, &ctx, 1);
    assert!(app.bench.test.compare_take.is_none(), "collected");
    assert_eq!(app.start_test_why_not(), None);
    assert_eq!(earlier(&app), Some(a.clone()));
    let _ = std::fs::remove_dir_all(&dir);
    // A take still being read is let go, and never lands, when Clear is
    // pressed, when 24 Hours After is toggled (as another watch picked
    // is), and when the test set up is left.
    type LetGo = (&'static str, fn(&mut TimegrapherApp));
    let lets_go: [LetGo; 3] = [
        ("Clear", |app| {
            app.positions_pane_action(guided::Action::ClearEarlier, None)
        }),
        ("24 Hours After", |app| {
            app.find_full_wind_at(0.0);
            app.bench.test.guided_after = !app.bench.test.guided_after;
            app.find_full_wind_at(0.0);
        }),
        ("left", |app| app.leave_ready_test()),
    ];
    for (what, go) in lets_go {
        app.new_take(NewTake::Positions, false);
        let (tx, reading) = super::compare_take::Reading::pending("A");
        app.bench.test.compare_take = Some(reading);
        go(&mut app);
        assert!(app.bench.test.compare_take.is_none(), "{what}: let go");
        let _ = tx.send(Ok(a.clone()));
        frames(&mut app, &ctx, 1);
        assert_eq!(earlier(&app), None, "{what}: never lands");
    }
    // A take being read holds back only a Positions Test: another test
    // set up starts as it would.
    app.new_take(NewTake::Poise, false);
    assert_eq!(app.ready_test(), Some(NewTake::Poise));
    let (_tx, reading) = super::compare_take::Reading::pending("A");
    app.bench.test.compare_take = Some(reading);
    assert_eq!(app.start_test_why_not(), None);
}

/// A test set up just before the full-wind test's 12 hour mark can
/// start once the mark passes, and a full-wind take removed is no
/// longer found: the search sees the time and the takes, not only the
/// watch and the Wind setting.
#[test]
fn a_ready_tests_full_wind_search_sees_the_time_and_the_takes() {
    let base = std::env::temp_dir().join(format!("tg-app-wind-time-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Seiko 5")).unwrap();
    let entry = lib.find("Seiko 5").unwrap();
    let (seiko, take) = (
        entry.watch.id.clone(),
        entry.dir.join(library::TAKES).join("full wind"),
    );
    drop(lib);
    // Its full-wind test began 11 h 30 min ago.
    let now = guided::unix_now();
    std::fs::create_dir_all(&take).unwrap();
    let full = guided::FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: guided::engine(),
        full_wind_unread: false,
        format: guided::RESULTS_FORMAT.to_string(),
        began_utc: String::new(),
        began_unix: now - 11.5 * 3600.0,
        watch: "Seiko 5".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: vec![guided::KeptRow {
            position: "DU".into(),
            rate_s_per_day: Some(4.0),
            amplitude_deg: Some(290.0),
            beat_error_ms: Some(0.3),
            beat_error_source: Some(timegrapher_core::session::BeatErrorSource::Unlock),
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
            correction: None,
            clock_corrected: None,
        }],
        stops: Vec::new(),
        sphere: None,
    };
    std::fs::write(take.join(guided::RESULTS_FILE), full.to_json()).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&seiko);
    app.bench.test.guided_after = true;
    app.new_take(NewTake::Positions, false);
    app.find_full_wind_at(now);
    assert!(app.start_test_why_not().is_some(), "too soon");
    // An idle window still draws at the next minute, to search again.
    let at = (now / 60.0).floor() * 60.0 + 15.0;
    let wait = app
        .full_wind_recheck(at)
        .expect("waits on its full-wind test");
    assert!((wait.as_secs_f64() - 45.05).abs() < 1e-6, "{wait:?}");
    // An hour on, past the mark, with nothing else changed: offered,
    // and once picked, the test can start.
    app.find_full_wind_at(now + 3600.0);
    assert_eq!(app.bench.test.guided_choices.len(), 1);
    assert!(app.start_test_why_not().is_some(), "not yet picked");
    app.pick_full_wind(0);
    assert_eq!(app.start_test_why_not(), None);
    // No test set up (the last one done, the Bench left as it was) with
    // Compare With still shown: its list is searched all the same, and
    // waits on the minute too (#1714).
    let ready = app.bench.test.test_ready.take();
    app.bench.test.guided_choices.clear();
    app.bench.test.guided_earlier_for = None;
    app.find_full_wind_at(now + 3600.0);
    assert_eq!(app.bench.test.guided_choices.len(), 1);
    assert!(app.full_wind_recheck(at).is_some());
    // While a test is under way Compare With is hidden: its list is
    // neither searched nor rechecked.
    app.bench.test.guided = Some(guided::Test::new());
    assert!(app.guided_running());
    assert!(!app.compare_with_shown());
    app.bench.test.guided_choices.clear();
    app.bench.test.guided_earlier_for = None;
    app.find_full_wind_at(now + 3600.0);
    assert!(app.bench.test.guided_choices.is_empty());
    assert!(app.full_wind_recheck(at).is_none());
    app.bench.test.guided = None;
    app.bench.test.test_ready = ready;
    // The take removed, in the same minute: no longer found, even with
    // the takes folder's time as it was, as Windows can leave it.
    let takes = take.parent().unwrap().to_path_buf();
    let was = std::fs::metadata(&takes).unwrap().modified().unwrap();
    std::fs::remove_dir_all(&take).unwrap();
    // Set back by hand where a folder can be opened to set it.
    #[cfg(unix)]
    {
        std::fs::File::open(&takes)
            .unwrap()
            .set_modified(was)
            .unwrap();
        assert_eq!(std::fs::metadata(&takes).unwrap().modified().unwrap(), was);
    }
    #[cfg(not(unix))]
    let _ = was;
    app.find_full_wind_at(now + 3600.0);
    assert!(app.start_test_why_not().is_some(), "removed");
    assert_eq!(
        app.bench.test.guided_earlier, None,
        "the pick goes with its take"
    );
    // With 24 Hours After off, nothing waits on the minute.
    app.bench.test.guided_after = false;
    assert_eq!(app.full_wind_recheck(at), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// The sixth position measured and read, the Positions Test ends by
/// itself: listening stops and the table keeps all six.
#[test]
fn a_positions_test_ends_by_itself_after_the_sixth_position() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-end-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(0.5, 2.0);
    let mut t = end - 18.0;
    test.tick(t);
    for i in 0..guided::ORDER.len() {
        t += 2.75;
        assert_eq!(test.tick(t), guided::Phase::Turn, "position {i}");
        if i + 1 < guided::ORDER.len() {
            test.advance(t);
        }
    }
    app.bench.test.guided = Some(test);
    assert!(app.test_listening());
    app.bench.take.lift_deg = 53.0;
    let ctx = egui::Context::default();
    app.guided_tick(&ctx);
    assert!(!app.guided_running(), "ended");
    assert!(app.bench.session.paused(), "listening stopped");
    let kept = app.bench.test.guided.as_ref().expect("the table stays");
    assert_eq!(kept.readings.as_ref().map(|r| r.len()), Some(6));
    assert_eq!(kept.lift_deg, Some(53.0), "read at the lift in use (#1884)");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A finished test's stretches are fixed: Settle changed after it is for
/// the next test, and leaves the test's settling, and so its marks, its
/// readings and its saved state, as they were (#1956, the v1.1
/// shakedown).
#[test]
fn a_settle_changed_after_a_test_leaves_the_test_alone() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    app.bench.session.set_settle_s(0.5);
    let tx = queued_capture(&mut app, &base);
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(0.5, 2.0);
    let mut t = end - 18.0;
    test.tick(t);
    for i in 0..guided::ORDER.len() {
        t += 2.75;
        assert_eq!(test.tick(t), guided::Phase::Turn, "position {i}");
        if i + 1 < guided::ORDER.len() {
            let (old, new) = (guided::ORDER[i], guided::ORDER[i + 1]);
            app.bench.session.move_to(t, old, new).unwrap();
            test.advance(t);
        }
    }
    app.bench.test.guided = Some(test);
    app.bench.take.lift_deg = 53.0;
    let ctx = egui::Context::default();
    app.guided_tick(&ctx);
    assert!(!app.guided_running(), "ended");
    let settles = app.bench.session.settles();
    assert_eq!(settles.len(), 5, "{settles:?}");
    // Kept: what it would save now is what was saved.
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let snap = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(end, base.clone(), snap);
    assert!(!app.metadata_unsaved());
    let watch = std::mem::replace(&mut app.bench.take.watch, "Another".into());
    assert!(app.metadata_unsaved(), "an edit does show as unsaved");
    app.bench.take.watch = watch;
    for s in [30.0, 10.0, 30.0] {
        app.bench.session.resettle(s);
        app.positions_moved(app.bench.take.position);
        assert_eq!(app.bench.session.settles(), settles, "Settle {s}");
        assert!(
            !app.metadata_unsaved(),
            "Settle {s}: the kept take is still saved"
        );
    }
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Settle is one record, the session's (#1988): re-settled as the
/// pane's Settle does it, the strip's settling after a move, the saved
/// Settings and the next guided test all read the new value, and Settings
/// loaded again give it back to the session.
#[test]
fn the_strip_and_the_test_read_one_settle() {
    let base = std::env::temp_dir().join(format!("otg-app-settle-record-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    app.bench
        .session
        .move_to(10.0, Position::DialUp, Position::DialDown)
        .unwrap();
    assert_eq!(
        app.bench.session.settles(),
        [(10.0, 10.0 + guided::SETTLE_S)]
    );
    for s in [30.0, 12.0] {
        app.bench.session.resettle(s);
        assert_eq!(app.bench.session.settle_len(), s);
        assert_eq!(app.bench.session.settles(), [(10.0, 10.0 + s)], "the strip");
        assert_eq!(app.settings().positions_settle_s, s, "saved");
    }
    app.start_guided(None);
    let test = app.bench.test.guided.as_ref().expect("the test runs");
    assert_eq!(test.settle_s, 12.0, "the test settles as the strip does");
    // Saved and loaded again, as at the next launch: the session has it.
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(app.settings());
    assert_eq!(
        again.bench.session.settle_len(),
        12.0,
        "loaded from Settings"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test begins with the input listening, which says whether its
/// rates compare with an earlier test's (#4878); where another input listed
/// has its name, with none, as it can't be told which the earlier one was.
#[test]
fn a_positions_test_begins_with_the_input_listening() {
    let listed = |id: &str| InputDevice {
        id: id.into(),
        name: "USB Mic".into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let (one, two) = (listed("coreaudio:a"), listed("coreaudio:b"));
    for (n, devices) in [vec![one.clone()], vec![one, two]].into_iter().enumerate() {
        let base = std::env::temp_dir().join(format!("tg-test-input-{n}-{}", std::process::id()));
        let twin = devices.len() > 1;
        let mut app = TimegrapherApp::with_devices(devices, None);
        app.reset_session(48_000, "test".into());
        app.bench.session.listen();
        let tx = queued_capture(&mut app, &base);
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "USB Mic".into(),
            id: Some("coreaudio:a".into()),
            port: None,
            shown: "USB Mic".into(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: CLOCK_MEASURE_S,
            fit: None,
        });
        app.start_guided(None);
        let test = app.bench.test.guided.as_ref().expect("the test runs");
        let [full, own] = &test.cards;
        assert!(full.is_none(), "no full-wind test");
        let id = own.as_ref().and_then(|i| i.id.as_deref());
        assert_eq!(id, (!twin).then_some("coreaudio:a"));
        drop(tx);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Positions Test keeps the lift its positions were read at, so its
/// amplitudes are set against full wind's only at the same lift
/// (#1884): read as it goes at the lift in use, and read again at a new
/// one.
#[test]
fn a_positions_test_keeps_the_lift_it_was_read_at() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-lift-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(0.5, 2.0);
    let mut t = end - 18.0;
    test.tick(t);
    for _ in 0..2 {
        t += 2.75;
        test.tick(t);
        test.advance(t);
    }
    assert_eq!(test.lift_deg, None);
    app.bench.test.guided = Some(test);
    app.bench.take.lift_deg = 55.0;
    app.guided_tick(&egui::Context::default());
    assert!(app.guided_running());
    let lift = |app: &TimegrapherApp| app.bench.test.guided.as_ref().unwrap().lift_deg;
    assert_eq!(lift(&app), Some(55.0), "read as it goes");
    app.bench.take.lift_deg = 50.0;
    app.reread_guided();
    assert_eq!(lift(&app), Some(50.0), "read again");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Watches view's Power Reserve Test only sets the take up: the
/// pane shows on the Bench, and nothing starts until its Start Test,
/// the position set first on the card.
#[test]
fn the_watches_power_reserve_test_waits_on_the_bench() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.watches_view.view = View::Watches;
    set_pane_visible(
        &mut app.bench.panes_view.panes.tiles,
        Pane::PowerReserve,
        false,
    );
    app.new_take(NewTake::PowerReserve, false);
    assert!(app.bench.test.reserve.is_none() && !app.running());
    assert_eq!(app.watches_view.view, View::Bench);
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::PowerReserve
    ));
    assert!(app.position_editable(), "the card sets it");
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test checking the joined beats with core's plain fit"
)]
fn a_new_position_marks_a_stretch_and_keeps_the_strip() {
    // Dial Up just past the Settle, a position and not the watch being
    // handled (#1980).
    let mut app = synthetic(20.5, 0.0);
    app.bench.session.listen();
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    let feed = |app: &mut TimegrapherApp, rate: f64| {
        let cfg = SynthConfig {
            duration_s: 20.0,
            rate_s_per_day: rate,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let live = app.bench.recording.live.as_mut().unwrap();
        hear_all(live, &audio.samples);
        app.rebuild_trend();
    };
    let first = app.bench.recording.live.as_ref().unwrap().beats().len();
    app.set_position(Position::DialDown);
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().beats().len(),
        first,
        "kept"
    );
    feed(&mut app, 60.0);
    app.set_position(Position::DialUp);
    feed(&mut app, 0.0);
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(live.beats().len() > 2 * first);
    assert_eq!(app.bench.session.stretches().len(), 3);
    let bands = app.position_bands();
    assert_eq!(
        bands.iter().map(|b| b.2).collect::<Vec<_>>(),
        ["Dial Up (DU)", "Dial Down (DD)", "Dial Up (DU)"]
    );
    assert!(app.in_position(10.0) && !app.in_position(30.0) && app.in_position(50.0));
    // The readings since the move are Dial Up's alone.
    let r = app.reading().unwrap();
    assert!(
        r.rate_s_per_day.unwrap().abs() < 5.0,
        "{:?}",
        r.rate_s_per_day
    );
    // Dial Up's two stretches joined, without Dial Down's beats.
    let spans = app.current_spans();
    assert_eq!(spans.len(), 2);
    let log = steady::log_of(live).unwrap();
    let joined = steady::join(&log, &spans, &[], None).0;
    let dd = log
        .beats
        .iter()
        .filter(|b| b.time > spans[0].1 && b.time < spans[1].0)
        .count();
    assert!(dd > 100);
    assert!(joined.beats.len() + dd <= log.beats.len());
    assert!(joined.beats.len() + dd + 40 > log.beats.len());
    assert!(joined
        .beats
        .windows(2)
        .all(|w| w[1].time > w[0].time && w[1].index > w[0].index));
    let want = steady::joined_duration(&spans, live.duration_s(), None);
    assert!((joined.duration_s - want).abs() < 1e-9);
    assert!((want - (live.duration_s() - 20.0 + timegrapher_core::joined::JOIN_S)).abs() < 1.0);
    let fit = timegrapher_core::timing::fit(&joined.beats, joined.bph).unwrap();
    assert!(fit.rate_s_per_day.abs() < 5.0, "{}", fit.rate_s_per_day);
    // And it all draws, bands and all.
    let ctx = themed();
    for p in [Pane::Charts, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, true);
    }
    frames(&mut app, &ctx, 2);
    app.relayout(false);
    frames(&mut app, &ctx, 2);
}

/// A stretch dragged over on the strip is masked out of the readings
/// and the charts; a click on it brings it back.
#[test]
fn a_masked_stretch_leaves_the_readings_and_comes_back() {
    let mut app = synthetic(60.0, 0.0);
    let heard = |app: &TimegrapherApp| {
        app.bench
            .results
            .trend
            .iter()
            .filter(|p| p.t > 30.0 && p.t < 40.0 && p.rate_s_per_day.is_some())
            .count()
    };
    // The 2-second stretches the distributions count, too.
    let stretches = |app: &TimegrapherApp| {
        app.position_windows()
            .iter()
            .filter(|w| w.end_s > 30.0 && w.start_s < 45.0)
            .count()
    };
    assert!(heard(&app) > 0);
    assert!(stretches(&app) > 0);
    app.mask(30.2, 30.4);
    assert!(app.bench.take.masked.is_empty(), "a slip of the mouse");
    app.mask(40.0, 30.0);
    app.mask(35.0, 45.0);
    assert_eq!(app.bench.take.masked, [(30.0, 45.0)], "joined");
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().masked(),
        app.bench.take.masked
    );
    // As the next frame reads them.
    app.refresh_trend();
    assert_eq!(heard(&app), 0);
    assert_eq!(stretches(&app), 0);
    app.unmask_at(10.0);
    assert_eq!(app.bench.take.masked.len(), 1, "nothing masked there");
    app.unmask_at(33.0);
    assert!(app.bench.take.masked.is_empty());
    app.refresh_trend();
    assert!(heard(&app) > 0);
    assert!(stretches(&app) > 0);
}

/// A masked stretch's edges move, and one moved over another joins it
/// for good; one moved to nothing comes back.
#[test]
fn a_masked_stretch_can_be_reshaped() {
    let mut app = synthetic(60.0, 0.0);
    app.set_masked(vec![(10.0, 15.0), (30.0, 40.0)]);
    app.reshape_mask((30.0, 40.0), (25.0, 40.0));
    assert_eq!(app.bench.take.masked, [(10.0, 15.0), (25.0, 40.0)]);
    app.reshape_mask((10.0, 15.0), (10.0, 28.0));
    assert_eq!(app.bench.take.masked, [(10.0, 40.0)], "joined");
    app.reshape_mask((99.0, 100.0), (1.0, 2.0));
    assert_eq!(app.bench.take.masked, [(10.0, 40.0)], "no such stretch");
    app.reshape_mask((10.0, 40.0), (10.0, 10.2));
    assert!(app.bench.take.masked.is_empty());
}

/// A take opened from Watches, with no test on the Bench: its This Take
/// table can be saved as CSV, saved as text and copied (#1660). The
/// exports read the six the table shows, and write them through the
/// same core functions a test's exports use. A take keeps no test of
/// its own, so the text leaves out the settling and measuring lines.
#[test]
fn an_opened_takes_table_can_be_saved_and_copied() {
    let (mut app, base) =
        super::poise_tests::saved_and_opened("six", guided::Kind::Positions.order());
    let ctx = egui::Context::default();
    let t = app.free_table(&ctx).expect("a table");
    assert_eq!(t.read, 6, "{t:?}");
    let kept = app.positions_kept(&ctx).expect("not Nothing measured yet");
    assert_eq!(guided::TakeReadings(kept.clone()), t.six);
    let about = app.guided_about();
    // Each row in the order the pane lists it (Hugh on #1705).
    let in_order = |text: &str| {
        let at: Vec<usize> = t
            .rows
            .iter()
            .map(|(label, ..)| text.find(label.as_str()).unwrap_or(usize::MAX))
            .collect();
        assert!(at[0] < usize::MAX, "{text}");
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}: {text}");
    };
    let csv = guided::kept_rows_text(&kept, guided::Kind::Positions, &about, ',');
    in_order(&csv);
    assert!(!csv.contains("Test Began"), "{csv}");
    assert!(!csv.contains("-0.0"), "{csv}");
    // Save as CSV… writes core's table of the six, after a byte-order
    // mark, and Copy the same with tabs and no mark (#2851).
    use timegrapher_core::csv_report;
    let figures = text_report::figures(&kept);
    let head = csv_report::Head {
        watch: about.watch.clone(),
        calibre: about.calibre.clone(),
        bph: about.bph,
        lift_angle_deg: Some(about.lift_angle_deg),
        ..Default::default()
    };
    let order = csv_report::order_of(&figures);
    assert_eq!(
        csv,
        csv_report::positions(&head, &figures, &kept, None, &order, ',')
    );
    assert_eq!(
        app.positions_csv_file(&ctx),
        Some(csv_report::file_text(&csv))
    );
    assert_eq!(
        app.positions_export(&ctx, '\t'),
        Some(csv_report::positions(
            &head, &figures, &kept, None, &order, '\t'
        ))
    );
    let take = app
        .take_on_show()
        .and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()));
    let text = guided::kept_report_text(
        &kept,
        guided::Kind::Positions,
        &about,
        app.lift_known(),
        take.as_deref(),
    )
    .expect("a Positions Test report");
    let header = text_report::Header {
        watch: Some(about.watch.clone()),
        date: take.as_deref().and_then(text_report::take_date),
        calibre: Some(about.calibre.clone()),
        bph: about.bph,
        // No calibre gives it, so the lift is in the heading, as in the CSV.
        lift_angle_deg: Some(about.lift_angle_deg),
        settle_s: None,
        measure_s: None,
        names: Default::default(),
        unread: Vec::new(),
    };
    assert!(!about.calibre.contains('°'), "{}", about.calibre);
    let card = guided::card_order();
    assert_eq!(text, text_report::positions_in(&header, &kept, None, &card));
    in_order(&text);
    assert!(text.contains("Lift Angle"), "{text}");
    assert!(
        !text.contains("Settling") && !text.contains("Measured"),
        "{text}"
    );
    // A plain take, no guided test: the toolbar keeps the settings, for
    // the next test, in normal ink; how long each position was read is
    // the table's Duration (Hugh on #1969, which replaces #1733's greyed
    // lengths for a plain take; a 67 h take showed "67:29:10" there).
    // Its stops are 62 s, the first read whole, the rest less the 20 s
    // settling after each change of position.
    let read = app.free_table(&ctx).expect("a table");
    assert_eq!(app.recorded_lengths(&ctx, guided::Kind::Positions), None);
    let durations: Vec<f64> = read.six.0.iter().map(|r| r.duration_s).collect();
    let least = durations.iter().copied().fold(f64::MAX, f64::min);
    let most = durations.iter().copied().fold(f64::MIN, f64::max);
    assert_eq!((least.round(), most.round()), (42.0, 62.0));
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    let lines: Vec<&str> = drawn.lines().collect();
    let each = lines.iter().position(|l| *l == "Each Position");
    let shown = each.and_then(|i| lines.get(i + 1));
    assert_eq!(
        shown,
        Some(&fields::duration(app.bench.test.guided_measure_s).as_str()),
        "{drawn}"
    );
    for d in [least, most].map(guided::table_duration) {
        assert!(
            lines.contains(&d.as_str()),
            "{d} in the Duration column: {drawn}"
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The greyed measuring field's hover is in its pane's word: "each
/// stretch" on the Complication Test (Hugh on #1843).
#[test]
fn the_greyed_lengths_hover_names_its_panes_measure() {
    use super::positions_test::recorded_hint;
    assert_eq!(
        recorded_hint("Each Stretch"),
        "How long each stretch was recorded in this take."
    );
    assert_eq!(
        recorded_hint("Each Position"),
        "How long each position was recorded in this take."
    );
}

/// A take of the six positions not saved as a Positions Test, picked in
/// Compare With by its session.json: the take is read as the test it is
/// set against, begun when the take began (#1851). Before, it said "not
/// a saved Positions Test (missing field `format`)". Each row is the
/// row the take's own This Take table shows, to the bit, a position held
/// twice read as one, its two settled stretches joined (Norm on #1853).
#[test]
fn an_ordinary_take_of_the_six_positions_loads_to_compare_with() {
    let mut stops = guided::Kind::Positions.order().to_vec();
    stops.push(stops[0]);
    // Crown Up painted over the middle of Dial Down, so what was recorded
    // is kept under the painting and loaded with the positions (Norm on
    // #1853): the take's Crown Up is two stretches too.
    let (mut app, base) =
        super::poise_tests::saved_and_opened_after("compare1851", &stops, 62.0, |app| {
            let end = app.latest_s();
            app.bench
                .session
                .paint(85.0, 100.0, Position::CrownUp, app.bench.take.position, end);
        });
    let saved =
        std::fs::read_to_string(PathBuf::from(&app.bench.keeping.opened_path).join("session.toml"))
            .unwrap_or_default();
    assert!(
        saved.contains("[[recorded]]"),
        "recorded under the painting: {saved}"
    );
    let file = PathBuf::from(&app.bench.keeping.opened_path).join("session.json");
    let dir = super::compare_take::take_dir_of(&file).expect("a take's file");
    app.read_compare_take(dir);
    let t = Instant::now();
    while app.bench.test.compare_take.is_some() && t.elapsed().as_secs() < 300 {
        app.poll_compare_take();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let full = app
        .bench
        .test
        .guided_earlier
        .clone()
        .expect("read to compare with");
    assert!(app.bench.test.guided_earlier_file);
    assert_eq!(full.positions.len(), 6, "{full:?}");
    assert!(full.wind_h.is_none(), "a full-wind test to set against");
    let about: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(Some(full.began_utc.as_str()), about["started_utc"].as_str());
    let table = app.free_table(&egui::Context::default()).expect("a table");
    // The first position is held twice: its two stretches are one row,
    // longer than any position held once.
    let first = core_session::Position::parse(stops[0].code()).unwrap();
    let held = |p| {
        app.bench
            .session
            .settled_spans(app.bench.take.position, p)
            .len()
    };
    assert_eq!(held(stops[0]), 2, "two stretches in {}", stops[0].code());
    assert_eq!(held(Position::CrownUp), 2, "painted and recorded");
    let long = |r: &core_session::Reading| r.duration_s;
    let twice = table.six.0.iter().find(|r| r.position == first).unwrap();
    assert!(
        table
            .six
            .0
            .iter()
            .filter(|r| r.position != first)
            .all(|r| long(r) < long(twice)),
        "{table:?}"
    );
    // Every figure the bits the table shows.
    let bits = |rows: &[guided::KeptRow]| {
        rows.iter()
            .map(|r| {
                (
                    r.position.clone(),
                    r.rate_s_per_day.map(f64::to_bits),
                    r.amplitude_deg.map(f64::to_bits),
                    r.beat_error_ms.map(f64::to_bits),
                    r.beat_error_source,
                )
            })
            .collect::<Vec<_>>()
    };
    let shown = super::compare_take::kept_rows(&table);
    assert_eq!(shown.len(), 6);
    assert_eq!(bits(&full.positions), bits(&shown));
    kept_rows_keep_the_tables_pms(&full.positions, &table);
    // Kept in the test's order, the Full Wind rows read across This
    // Take's row by row, in its order (Hugh on #1853).
    assert_ne!(guided::card_order(), {
        let p: Vec<_> = full.positions.iter().map(|k| k.position.clone()).collect();
        p.iter()
            .filter_map(|c| core_session::Position::parse(c))
            .collect::<Vec<_>>()
    });
    app.bench.panes_view.positions_series = [false; 3];
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    let labels: Vec<String> = guided::card_order()
        .into_iter()
        .map(guided::position_label)
        .collect();
    let rows: Vec<&str> = drawn
        .lines()
        .filter(|l| labels.iter().any(|x| x == l))
        .collect();
    assert_eq!(rows.len(), 12, "This Take, then Full Wind: {drawn}");
    assert_eq!(rows[..6], rows[6..], "{drawn}");
    assert_eq!(
        rows[..6],
        labels.iter().map(String::as_str).collect::<Vec<_>>()[..]
    );
    // Its saved results alone still load as before.
    assert!(super::compare_take::take_dir_of(&base.join("nowhere.json")).is_none());
    let _ = std::fs::remove_dir_all(base);
}

/// The take set against in Compare With is read again once the lift on
/// show changes, while it is read too, or a mask is saved in it (#2915):
/// before, it kept the lift and the masks it was first read with until it
/// was picked again. One moved since keeps its figures.
#[test]
fn a_take_set_against_is_read_again_once_changed() {
    let stops = &guided::Kind::Positions.order()[..3];
    let (mut app, base) = super::poise_tests::saved_and_opened("again2915", stops);
    let dir = PathBuf::from(&app.bench.keeping.opened_path);
    super::poise_tests::keep_watch_and_lift(&dir, "W", 49.0);
    app.bench.take.watch = "W".into();
    let ctx = egui::Context::default();
    // Frames until none is being read: what it is set against.
    let land = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        app.compare_with_each_frame(&ctx);
        while app.bench.test.compare_take.is_some() {
            assert!(t.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(20));
            app.compare_with_each_frame(&ctx);
        }
        let full = app.bench.test.guided_earlier.clone();
        full.unwrap_or_else(|| panic!("{:?}", app.message))
    };
    let of = |f: &guided::FullWind| (f.lift_angle_deg, f.positions[0].amplitude_deg.unwrap());
    app.read_compare_take(dir.clone());
    let lift = app.bench.take.lift_deg;
    let first = of(&land(&mut app));
    assert_eq!(first.0, Some(lift));
    app.set_lift(lift - 7.0);
    let lower = of(&land(&mut app));
    assert_eq!(lower.0, Some(lift - 7.0));
    assert!(lower.1 < first.1 - 10.0, "{lower:?} from {first:?}");
    // Another watch on the Bench, the lift the same: at the take's own.
    app.bench.take.watch = "Another".into();
    assert_eq!(land(&mut app).lift_angle_deg, Some(49.0));
    app.bench.take.watch = "W".into();
    assert_eq!(of(&land(&mut app)), lower);
    app.set_lift(lift - 3.0);
    app.compare_with_each_frame(&ctx);
    assert!(app.bench.test.compare_take.is_some(), "being read");
    app.set_lift(lift);
    assert_eq!(of(&land(&mut app)), first);
    // A mask saved in it, over all of its first position.
    let at = land(&mut app).positions.len();
    let ends = app.bench.session.stretches()[1].0;
    app.mask(0.0, ends);
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    assert_eq!(land(&mut app).positions.len(), at - 1);
    // A test running against it is left alone.
    app.bench.test.guided = Some(guided::Test::new());
    app.set_lift(lift - 1.0);
    app.compare_with_each_frame(&ctx);
    assert!(app.bench.test.compare_take.is_none());
    app.bench.test.guided = None;
    app.set_lift(lift);
    // Set against none: another lift doesn't bring it back.
    app.set_compare_with(None, false);
    app.set_lift(lift - 1.0);
    app.compare_with_each_frame(&ctx);
    assert!(app.bench.test.compare_take.is_none());
    app.set_lift(lift);
    app.read_compare_take(dir.clone());
    land(&mut app);
    // Moved: what was read stays.
    timegrapher_core::recorder::rename_settled(&dir, &base.join("aside")).unwrap();
    app.set_lift(lift - 7.0);
    assert_eq!(land(&mut app).lift_angle_deg, Some(lift));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of another watch set against, its lift from a calibre of the
/// user's own, is read again once that calibre's lift is changed, and once
/// its session file, unreadable for a while, is mended (#4505): before, it
/// kept the old lift until it was picked again.
#[test]
fn a_take_set_against_follows_its_calibre_and_a_mended_file() {
    use timegrapher_core::calibre_store::{default_path, CustomCalibre, UserCalibres};
    const MARKER: &str = "OTG_COMPARED_CALIBRE";
    if std::env::var_os(MARKER).is_none() {
        // The user's calibres are in the settings folder: one of its own, in
        // a child test process.
        let root = std::env::temp_dir().join(format!("otg-4505-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = module_path!().split_once("::").unwrap().1;
        let name = "a_take_set_against_follows_its_calibre_and_a_mended_file";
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
        return;
    }
    let calibres = default_path().unwrap();
    let keep = |lift: f64| {
        let own = format!("name = \"Own\"\nlift_angle_deg = {lift:?}\nbph = 28800\n");
        let own: CustomCalibre = toml::from_str(&own).unwrap();
        let user = UserCalibres {
            custom: vec![own],
            ..Default::default()
        };
        user.save(&calibres).unwrap();
    };
    keep(49.0);
    let stops = &guided::Kind::Positions.order()[..2];
    let (mut app, base) = super::poise_tests::saved_and_opened("follow4505", stops);
    let dir = PathBuf::from(&app.bench.keeping.opened_path);
    let file = dir.join(MANIFEST);
    let mut m = super::poise_tests::keep_watch_and_lift(&dir, "Reference", 49.0);
    let with_lift = m.clone();
    (m.lift, m.lift_known, m.calibre) = (None, None, Some("Own".into()));
    std::fs::write(&file, toml::to_string(&m).unwrap()).unwrap();
    app.bench.take.watch = "Different".into();
    let ctx = egui::Context::default();
    let land = |app: &mut TimegrapherApp| {
        let t = Instant::now();
        app.compare_with_each_frame(&ctx);
        while app.bench.test.compare_take.is_some() {
            assert!(t.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(20));
            app.compare_with_each_frame(&ctx);
        }
        let full = app.bench.test.guided_earlier.as_ref();
        let full = full.unwrap_or_else(|| panic!("{:?}", app.message));
        (
            full.lift_angle_deg,
            full.positions[0].amplitude_deg.unwrap(),
        )
    };
    app.read_compare_take(dir.clone());
    let first = land(&mut app);
    assert_eq!(first.0, Some(49.0));
    keep(55.0);
    let raised = land(&mut app);
    assert_eq!(raised.0, Some(55.0));
    assert!(raised.1 > first.1 + 20.0, "{raised:?} from {first:?}");
    // Its session file, then the calibres: what was read stays meanwhile.
    std::fs::write(&file, "[").unwrap();
    assert_eq!(land(&mut app), raised);
    assert!(app.message.take().is_some_and(|m| m.1), "said");
    assert_eq!(land(&mut app), raised);
    assert_eq!(app.message, None, "said once");
    std::fs::write(&file, toml::to_string(&with_lift).unwrap()).unwrap();
    assert_eq!(land(&mut app), first);
    std::fs::write(&file, toml::to_string(&m).unwrap()).unwrap();
    assert_eq!(land(&mut app), raised);
    std::fs::write(&calibres, "[").unwrap();
    assert_eq!(land(&mut app), raised);
    keep(49.0);
    assert_eq!(land(&mut app), first);
    let _ = std::fs::remove_dir_all(&base);
}

/// Each kept row has the ±s the take's own table reads it with
/// (`FigureSes::of` of that row's reading), and one is not none, so the
/// Full Wind side writes them (Vernon 211 on #2995).
fn kept_rows_keep_the_tables_pms(kept: &[guided::KeptRow], table: &guided::FreeTable) {
    for k in kept {
        let want = core_session::Position::parse(&k.position).unwrap();
        let r = table.six.0.iter().find(|r| r.position == want).unwrap();
        let m = &r.measurement;
        assert_eq!(k.ses, core_session::FigureSes::of(m), "{}", k.position);
    }
    assert!(
        kept.iter().any(|k| k.ses != core_session::FigureSes::NONE),
        "a ± to keep: {:?}",
        kept
    );
}

/// A take picked in Compare With is read at its own beat rate, never the
/// Bench's, and, of the same watch, at the lift on show, so the two
/// tests' amplitudes rest on one lift; of another watch, at its own lift
/// (#2879, Norm 144 on #2909). Its file keeping 49° and the Bench another
/// beat rate: its rows are the bits its own This Take table shows at the
/// lift on show, and the Full Wind keeps its own beat rate.
#[test]
fn a_take_compared_with_is_read_at_its_own_beat_rate_and_the_lift_on_show() {
    let stops = &guided::Kind::Positions.order()[..3];
    let (mut app, base) = super::poise_tests::saved_and_opened("compare2879", stops);
    let lift = app.bench.take.lift_deg;
    let table = app.free_table(&egui::Context::default()).expect("a table");
    let own = super::compare_take::kept_rows(&table);
    assert_eq!(own.len(), stops.len(), "{table:?}");
    let dir = PathBuf::from(&app.bench.keeping.opened_path);
    let m = super::poise_tests::keep_watch_and_lift(&dir, "W", 49.0);
    assert!(m.bph.is_some(), "kept with its beat rate");
    assert_ne!(lift, 49.0, "another lift on show");
    assert_ne!(m.bph, Some(21_600));
    app.bench.take.bph = Some(21_600);
    let read = |app: &mut TimegrapherApp, watch: &str| {
        app.bench.take.watch = watch.into();
        app.read_compare_take(dir.clone());
        let t = Instant::now();
        while app.bench.test.compare_take.is_some() && t.elapsed().as_secs() < 300 {
            app.poll_compare_take();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        app.bench
            .test
            .guided_earlier
            .clone()
            .unwrap_or_else(|| panic!("read to compare with: {:?}", app.message))
    };
    let bits = |rows: &[guided::KeptRow]| {
        rows.iter()
            .map(|r| {
                (
                    r.position.clone(),
                    r.rate_s_per_day.map(f64::to_bits),
                    r.amplitude_deg.map(f64::to_bits),
                    r.beat_error_ms.map(f64::to_bits),
                    r.beat_error_source,
                )
            })
            .collect::<Vec<_>>()
    };
    // The same watch: at the lift on show, its own beat rate.
    let full = read(&mut app, "W");
    assert_eq!(bits(&full.positions), bits(&own));
    assert_eq!((full.bph, full.lift_angle_deg), (m.bph, Some(lift)));
    // Another watch: its own lift, so other amplitudes.
    let other = read(&mut app, "Another");
    assert_eq!((other.bph, other.lift_angle_deg), (m.bph, Some(49.0)));
    let amplitudes =
        |f: &guided::FullWind| -> Vec<_> { f.positions.iter().map(|r| r.amplitude_deg).collect() };
    assert_ne!(amplitudes(&other), amplitudes(&full));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Every chart off in the Positions Test pane (#1852): the table stays,
/// no chart's Horizontal and Vertical lanes are drawn; on again, they are.
#[test]
fn every_chart_off_leaves_the_positions_table() {
    let (mut app, base) =
        super::poise_tests::saved_and_opened("charts1852", guided::Kind::Positions.order());
    app.free_table(&egui::Context::default()).expect("a table");
    let lanes = |drawn: &str| drawn.lines().filter(|l| *l == "Horizontal").count();
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    assert!(lanes(&drawn) > 0, "{drawn}");
    app.bench.panes_view.positions_series = [false; 3];
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    assert_eq!(lanes(&drawn), 0, "{drawn}");
    assert!(drawn.contains("Crown Down (CD, 9H)"), "the table: {drawn}");
    let _ = std::fs::remove_dir_all(base);
}

/// A silent app listening on a queued capture, 5 s heard, its beat never
/// found, with a Positions Test started at the first second and `then`
/// done to it at 3 s.
fn silent_test(
    base: &Path,
    then: impl Fn(&mut guided::Test),
) -> (TimegrapherApp, std::sync::mpsc::Sender<Event>) {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "silence".into());
    app.bench.session.listen();
    let tx = queued_capture(&mut app, base);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in vec![0.0; 5 * 48000].chunks(960) {
        live.push(b);
    }
    assert!(
        app.bench
            .recording
            .live
            .as_ref()
            .and_then(steady::log_of)
            .is_none(),
        "no beat"
    );
    let mut test = guided::Test::new().timed(1.0, 2.0);
    test.tick(1.0);
    then(&mut test);
    app.bench.test.guided = Some(test);
    (app, tx)
}

/// Stop Test before the beat is found ends the test all the same: it
/// stays ended at the next frame rather than settling again, and a
/// paused or redone position ends the same way (#1888).
#[test]
fn a_positions_test_stopped_before_the_beat_is_found_stays_ended() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-unlocked-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    type Then = fn(&mut guided::Test);
    let cases: [(&str, Then); 4] = [
        ("settling", |_| {}),
        ("paused", |t| t.pause(3.0)),
        ("paused and resumed", |t| {
            t.pause(2.0);
            t.resume(3.0);
        }),
        ("redone", |t| t.redo(3.0)),
    ];
    let ctx = egui::Context::default();
    for (case, then) in cases {
        let (mut app, _tx) = silent_test(&base, then);
        assert!(app.guided_running(), "{case}: under way");
        app.stop_test();
        assert!(!app.guided_running(), "{case}: ended");
        assert!(app.bench.session.paused(), "{case}: listening stopped");
        app.guided_tick(&ctx);
        let test = app.bench.test.guided.as_mut().expect("the table stays");
        assert_eq!(
            test.tick(9.0),
            guided::Phase::Finished,
            "{case}: not settling again"
        );
        assert_eq!(test.readings_so_far().len(), 0, "{case}: nothing read");
        // Nothing read: nothing to save for the 24 hour half, and no
        // beat error whose source to name (#1911).
        let ctx = themed();
        let mut drawn = String::new();
        let mut tools = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::PositionsTest);
                    app.positions_pane(ui);
                });
            });
            drawn = super::tests::painted_text(&out);
            tools = theme::tools_drawn(&ctx);
        }
        assert!(
            tools.iter().any(|k| k.ends_with("/Save as Text…")),
            "{case}: {tools:?}"
        );
        assert!(
            !tools
                .iter()
                .any(|k| k.contains("Save Results for 24 Hours")),
            "{case}: {tools:?}"
        );
        assert!(!drawn.contains("source not recorded"), "{case}: {drawn}");
        assert!(!drawn.contains("no mean"), "{case}: {drawn}");
        // Nor the hint that leads on to the 24 hour half (Vernon on #1929).
        assert!(
            !drawn.contains("Save Results for 24 Hours"),
            "{case}: {drawn}"
        );
        assert!(!drawn.contains("24 hours after winding"), "{case}: {drawn}");
        // What the empty table is, plainly, and no fault (#2147).
        assert!(
            drawn.contains("The test was stopped before any position was measured."),
            "{case}: {drawn}"
        );
        assert!(!drawn.contains("analysed again"), "{case}: {drawn}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of the six and a 45° stop, as a Quick Listen walks them: This
/// Take lists the 45° stop as a row of its own after the six, outside
/// their Average and Largest Difference, which stay over the six (Peter,
/// 2026-11-18, #1941: "We should keep them out of the averages, but we
/// should at least show them"). Main only (Norm 263 on #3215).
#[test]
fn a_45_degree_stop_gets_its_own_row_outside_the_average_on_main() {
    let mut stops = guided::Kind::Positions.order().to_vec();
    // Read 7H30 before 1H30: listed in hour order all the same, as
    // their lanes (Hugh on #1964).
    stops.extend([Position::Up7h30, Position::Up1h30]);
    let (mut app, base) = super::poise_tests::saved_and_opened("rows1941", &stops);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    assert_eq!(t.rows.len(), 6, "the six");
    assert_eq!(t.read, 6);
    let codes: Vec<&str> = t.extra.iter().map(|e| e.1).collect();
    assert_eq!(codes, ["1H30", "7H30"], "{t:?}");
    assert!(matches!(
        t.extra[0].3,
        guided::FreeCell::Read(Some(_), Some(_), _)
    ));
    app.bench.panes_view.positions_series = [false; 3];
    let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
    let lines: Vec<&str> = drawn.lines().collect();
    let at = |s: &str| lines.iter().position(|l| *l == s);
    let (cr, h130, avg, largest) = (
        at("Crown Right (CR, 12H)").expect("CR"),
        at("1:30 Up (1H30)").expect("its own row"),
        at("Average").expect("Average"),
        lines
            .iter()
            .position(|l| l.starts_with("Largest"))
            .expect("Largest Difference"),
    );
    // The six's Average and Largest Difference right under them, then
    // the 45° stop (Hugh on #1964).
    assert!(cr < avg && avg < largest && largest < h130, "{drawn}");
    assert!(drawn.contains("6 of 6"), "{drawn}");
    let _ = std::fs::remove_dir_all(base);
}

/// A Quick Listen listening with `secs` s of sound not saved, no watch
/// picked; its sound kept under `dir`.
fn quick_listening(base: &std::path::Path, dir: &str, secs: usize) -> TimegrapherApp {
    let mut app = synthetic(5.0, 0.0);
    let _ = queued_capture(&mut app, base);
    app.bench.session.listen();
    let info = app.info("Quick", 48000, 16);
    let mut r = Recorder::start(&base.join(dir), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * secs],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.recording.quick_listen = true;
    assert!(app.running() && app.quick_unsaved() && app.open_watch().is_none());
    app
}

/// New Test over a Quick Listen still listening, with no watch picked,
/// asks about its unsaved sound before setting the test up, for each
/// test (#2328); once asked, the listening stops and the test is set
/// up. Listening again lets the sound go unasked, as before, and so
/// does New Test over 5 s or less of sound, or sound already saved.
#[test]
fn a_new_test_over_a_quick_listen_asks_first() {
    let base = std::env::temp_dir().join(format!("tg-app-new-test-quick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let ctx = themed();
    for kind in [
        NewTake::Positions,
        NewTake::Poise,
        NewTake::Complication,
        NewTake::PowerReserve,
    ] {
        let mut app = quick_listening(&base, "scratch", 30);
        app.new_take(kind, false);
        assert_eq!(app.confirm, Some(Confirm::NewTake(kind)), "{kind:?}");
        // The question shows, rather than carrying on unasked.
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx));
        }
        assert_eq!(app.confirm, Some(Confirm::NewTake(kind)), "{kind:?}");
        assert!(app.running(), "{kind:?}: still listening");
        assert!(
            app.bench.session.recorder.is_some(),
            "{kind:?}: nothing let go"
        );
        assert_eq!(app.ready_test(), None, "{kind:?}");
        // Don't Save: the listening stops and the test is set up.
        app.confirm = None;
        app.new_take(kind, true);
        assert!(!app.running(), "{kind:?}");
        assert_eq!(app.ready_test(), Some(kind), "{kind:?}");
    }
    // Listening again, with no watch, lets the sound go unasked.
    let app = quick_listening(&base, "again", 30);
    assert!(!app.new_take_asks(NewTake::Listen));
    assert!(app.new_take_asks(NewTake::Positions));
    // 5 s or less isn't asked about: the test is set up at once.
    let mut app = quick_listening(&base, "short", 5);
    app.new_take(NewTake::Positions, false);
    assert_eq!(app.confirm, None);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    // Nor is sound already saved.
    let mut app = quick_listening(&base, "saved", 30);
    let snap = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(30.0, base.join("kept"), snap);
    assert!(!app.quick_unsaved());
    app.new_take(NewTake::Poise, false);
    assert_eq!(app.confirm, None);
    assert_eq!(app.ready_test(), Some(NewTake::Poise));
    let _ = std::fs::remove_dir_all(&base);
}

/// Save… (Return) on New Test's question over a Quick Listen, with no
/// Watches folder to save it into, asks for a folder and waits for it:
/// the listening and its sound stay until the folder is picked.
#[test]
fn save_on_new_tests_question_waits_for_the_folder() {
    let base = std::env::temp_dir().join(format!("tg-app-new-test-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = quick_listening(&base, "scratch", 30);
    assert!(app.watch_takes_dir().is_none(), "no Watches folder");
    app.new_take(NewTake::Positions, false);
    assert_eq!(app.confirm, Some(Confirm::NewTake(NewTake::Positions)));
    let ctx = themed();
    let enter = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx));
    let input = egui::RawInput {
        events: vec![enter(true), enter(false)],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.confirm_dialog(ctx));
    assert!(app.picking(), "the folder dialog is asked for");
    for _ in 0..2 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.confirm_dialog(ctx));
    }
    assert_eq!(app.confirm, Some(Confirm::NewTake(NewTake::Positions)));
    assert!(app.running() && app.bench.session.recorder.is_some());
    assert_eq!(app.ready_test(), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// A position measured on Auto keeps the beat rate it was measured at
/// (#2375): another watch heard at 21600 bph while the test waits to be
/// turned, time the strip marks Not Used, changes neither the Copy's
/// Beat Rate line nor, after Stop, the row's rate read at 28800 bph.
#[test]
fn a_measured_position_keeps_the_beat_rate_it_was_measured_at() {
    let mut app = synthetic(5.0, 0.0);
    assert_eq!(app.bench.take.bph, None, "on Auto");
    let start = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(2.0, 20.0);
    test.tick(start);
    app.bench.test.guided = Some(test);
    let ctx = egui::Context::default();
    let feed = |app: &mut TimegrapherApp, bph: u32, rate: f64, secs: f64| {
        let audio = generate(
            &SynthConfig {
                duration_s: secs,
                bph,
                rate_s_per_day: rate,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        for b in audio.samples.chunks(48_000) {
            app.bench.recording.live.as_mut().unwrap().push(b);
            app.guided_tick(&ctx);
        }
        app.bench
            .recording
            .live
            .as_mut()
            .unwrap()
            .read_as_file_now();
    };
    // Dial Up at +30 s/d, 28800 bph, measured and read.
    feed(&mut app, 28_800, 30.0, 25.0);
    let du =
        |app: &TimegrapherApp| app.bench.test.guided.as_ref().unwrap().readings_so_far()[0].clone();
    assert_eq!(du(&app).bph, 28_800);
    let rate_of =
        |r: &timegrapher_core::session::Reading| r.measurement.rate_s_per_day.expect("a rate");
    let read_at = rate_of(&du(&app));
    assert!((read_at - 30.0).abs() < 5.0, "{read_at}");
    let copied = |app: &TimegrapherApp| {
        guided::export_text(
            app.bench.test.guided.as_ref().unwrap(),
            &app.guided_about(),
            '\t',
        )
    };
    let text = copied(&app);
    assert!(text.contains("28800"), "{text}");
    // The pane's Copy and Save as CSV… write the running test's table.
    assert_eq!(app.positions_export(&ctx, '\t'), Some(text.clone()));
    let csv = guided::export_text(
        app.bench.test.guided.as_ref().unwrap(),
        &app.guided_about(),
        ',',
    );
    assert_eq!(
        app.positions_csv_file(&ctx),
        Some(timegrapher_core::csv_report::file_text(&csv))
    );
    // Before Dial Down is started, a 21600 bph watch on the stand.
    feed(&mut app, 21_600, 0.0, 40.0);
    assert_eq!(
        app.bench.recording.live.as_ref().and_then(|l| l.bph()),
        Some(21_600),
        "Auto heard the other watch"
    );
    let text = copied(&app);
    assert!(!text.contains("21600"), "{text}");
    assert!(text.contains("28800"), "{text}");
    // Stopped: the row is read at the rate it was measured at.
    app.stop_test();
    let test = app.bench.test.guided.as_ref().unwrap();
    assert!(test.readings.is_some(), "finished");
    let row = &test.readings_so_far()[0];
    assert_eq!(row.bph, 28_800);
    let stopped = rate_of(row);
    assert!((stopped - 30.0).abs() < 5.0, "{stopped}");
    let text = copied(&app);
    assert!(!text.contains("21600"), "{text}");
    // A stretch of the other watch masked: read again, still at 28800.
    app.mask(40.0, 45.0);
    let row = &app.bench.test.guided.as_ref().unwrap().readings_so_far()[0];
    assert_eq!(row.bph, 28_800, "read again after a mask");
    let masked = rate_of(row);
    assert!((masked - 30.0).abs() < 5.0, "{masked}");
}

/// [`a_measured_position_keeps_the_beat_rate_it_was_measured_at`] kept
/// (Walter 62 on #2447): Stop, then saved. The take's session file names
/// the rate Dial Up was measured at, so its read again from the saved
/// sound, a mask after it, and its saved results all keep 28800 bph,
/// though the stand was heard at 21600 at Stop.
#[test]
fn a_kept_test_keeps_the_beat_rate_its_position_was_measured_at() {
    let base = std::env::temp_dir().join(format!("tg-app-2375-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(0.0, 0.0);
    assert_eq!(app.bench.take.bph, None, "on Auto");
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let tx = queued_capture(&mut app, &base);
    app.bench.test.guided = Some(guided::Test::new().timed(2.0, 20.0));
    app.bench.test.guided_measure_s = 20.0;
    app.bench.session.set_settle_s(2.0);
    app.bench.session.set_state(session::State::Listening);
    let ctx = egui::Context::default();
    let mut frames = 0u64;
    let mut feed = |app: &mut TimegrapherApp, bph: u32, rate: f64, secs: f64| {
        let audio = generate(
            &SynthConfig {
                duration_s: secs,
                bph,
                rate_s_per_day: rate,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        for s in audio.samples.chunks(48_000) {
            frames += s.len() as u64;
            let at = std::time::Duration::from_nanos(frames * 62_500 / 3);
            tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples: s.to_vec(),
                at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000) + at,
            }))
            .unwrap();
            let want = frames as f64 / 48_000.0;
            let t = Instant::now();
            while app.bench.recording.live.as_ref().unwrap().duration_s() < want - 1e-6
                && t.elapsed().as_secs() < 30
            {
                app.poll();
            }
            app.guided_tick(&ctx);
        }
    };
    feed(&mut app, 28_800, 30.0, 25.0);
    feed(&mut app, 21_600, 0.0, 40.0);
    assert_eq!(
        app.bench.recording.live.as_ref().and_then(|l| l.bph()),
        Some(21_600),
        "Auto heard the other watch"
    );
    app.stop_test();
    drop(tx);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let t = Instant::now();
    while app.bench.results.bg.test_read.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let rate_of =
        |r: &timegrapher_core::session::Reading| r.measurement.rate_s_per_day.expect("a rate");
    let du =
        |app: &TimegrapherApp| app.bench.test.guided.as_ref().unwrap().readings_so_far()[0].clone();
    let test = app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.saved_read, guided::SavedRead::Read, "read again");
    let row = du(&app);
    assert_eq!(row.bph, 28_800, "read again from the saved take");
    assert!((rate_of(&row) - 30.0).abs() < 5.0, "{}", rate_of(&row));
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let (m, _) = read_manifest(&dir).unwrap().unwrap();
    assert_eq!(m.bph, Some(28_800), "the session file's rate");
    let on_disk: guided::FullWind =
        serde_json::from_str(&std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap())
            .unwrap();
    assert_eq!(on_disk.bph, Some(28_800), "the saved results' rate");
    // A mask after the save reads Dial Up again at the same rate.
    app.mask(40.0, 45.0);
    let row = du(&app);
    assert_eq!(row.bph, 28_800, "read again after a mask");
    assert!((rate_of(&row) - 30.0).abs() < 5.0, "{}", rate_of(&row));
    let text = guided::export_text(
        app.bench.test.guided.as_ref().unwrap(),
        &app.guided_about(),
        '\t',
    );
    assert!(text.contains("28800") && !text.contains("21600"), "{text}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A position measured while Auto hears another rate is read as it is
/// measured at the test's rate, as Stop reads it (Vernon 62 on #2447):
/// Dial Up at 28800 bph, then Dial Down with a 21600 bph watch on the
/// stand. Its running row and its row after Stop agree. That row is not
/// a reading of this watch (Norm on #2448): it gives no rate, amplitude
/// or beat error, its note names the 21600 bph heard, Dial Up reads as
/// before and the Copy's Beat Rate is still 28800.
#[test]
fn a_position_heard_at_another_rate_reads_as_stop_reads_it() {
    let mut app = synthetic(5.0, 0.0);
    assert_eq!(app.bench.take.bph, None, "on Auto");
    let start = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(2.0, 20.0);
    test.tick(start);
    app.bench.test.guided = Some(test);
    let ctx = egui::Context::default();
    let feed = |app: &mut TimegrapherApp, bph: u32, secs: f64| {
        let audio = generate(
            &SynthConfig {
                duration_s: secs,
                bph,
                rate_s_per_day: 30.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        for b in audio.samples.chunks(48_000) {
            app.bench.recording.live.as_mut().unwrap().push(b);
            app.guided_tick(&ctx);
        }
        app.bench
            .recording
            .live
            .as_mut()
            .unwrap()
            .read_as_file_now();
    };
    feed(&mut app, 28_800, 25.0);
    let now = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.apply_guided_action(guided::Action::Next, now);
    feed(&mut app, 21_600, 25.0);
    assert_eq!(
        app.bench.recording.live.as_ref().and_then(|l| l.bph()),
        Some(21_600),
        "Auto heard the other watch"
    );
    let rows = |app: &TimegrapherApp| -> Vec<u32> {
        let test = app.bench.test.guided.as_ref().unwrap();
        test.readings_so_far().iter().map(|r| r.bph).collect()
    };
    let running = rows(&app);
    assert_eq!(running.len(), 2, "Dial Down read as it was measured");
    other_rate_rows(&app, "running");
    app.stop_test();
    assert!(app.bench.test.guided.as_ref().unwrap().readings.is_some());
    assert_eq!(rows(&app), running, "Stop reads each row as it ran");
    assert_eq!(running, [28_800, 28_800], "the test's one rate");
    other_rate_rows(&app, "stopped");
}

/// The test on the Bench as #2448 reads it with Dial Up measured at
/// 28800 bph and Dial Down with a 21600 bph watch on the stand: Dial Up
/// with its figures, Dial Down with none and the rate heard, in its row,
/// its note under the table and the Copy, whose Beat Rate is 28800.
fn other_rate_rows(app: &TimegrapherApp, when: &str) {
    use timegrapher_core::measure::Caveat;
    let test = app.bench.test.guided.as_ref().unwrap();
    let [du, dd] = test.readings_so_far() else {
        panic!("{when}: two rows");
    };
    let rate = du.measurement.rate_s_per_day.expect("Dial Up's rate");
    assert!((rate - 30.0).abs() < 5.0, "{when}: Dial Up {rate}");
    assert!(du.measurement.amplitude_deg.is_some(), "{when}");
    let m = &dd.measurement;
    assert_eq!(
        (m.rate_s_per_day, m.amplitude_deg, m.beat_error()),
        (None, None, None),
        "{when}: Dial Down gives no figures"
    );
    assert!(
        m.caveats
            .iter()
            .any(|c| matches!(c, Caveat::OtherRateHeard { heard: 21_600, .. })),
        "{when}: {:?}",
        m.caveats
    );
    let notes = guided::table(test.readings_so_far(), test.kind).notes;
    let note = "Dial Down (DD): Heard at 21600 bph, not at the test's beat rate";
    assert!(notes.iter().any(|n| n == note), "{when}: {notes:?}");
    let text = guided::export_text(test, &app.guided_about(), '\t');
    assert!(text.contains("Beat Rate (bph)\t28800"), "{when}: {text}");
    assert!(text.contains(note), "{when}: {text}");
}

/// [`a_position_heard_at_another_rate_reads_as_stop_reads_it`] kept
/// (Norm on #2448): saved, the take is read again from its sound at its
/// session file's 28800 bph, as `timegrapher session` reads it. Dial
/// Down's sound, read at 28800, holds no regular beat; listening locks on
/// to it at 21600, so its row names that rate, and the saved results keep
/// no figures for it.
#[test]
fn a_kept_position_heard_at_another_rate_gives_no_figures() {
    let base = std::env::temp_dir().join(format!("tg-app-2448-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(0.0, 0.0);
    assert_eq!(app.bench.take.bph, None, "on Auto");
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let tx = queued_capture(&mut app, &base);
    app.bench.test.guided = Some(guided::Test::new().timed(2.0, 20.0));
    app.bench.test.guided_measure_s = 20.0;
    app.bench.session.set_settle_s(2.0);
    app.bench.session.set_state(session::State::Listening);
    let ctx = egui::Context::default();
    let mut frames = 0u64;
    // An hour on, so however slow the machine no sound is late (#3710).
    let start = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    let mut feed = |app: &mut TimegrapherApp, bph: u32, rate: f64, secs: f64| {
        let audio = generate(
            &SynthConfig {
                duration_s: secs,
                bph,
                rate_s_per_day: rate,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        for s in audio.samples.chunks(48_000) {
            frames += s.len() as u64;
            let at = std::time::Duration::from_nanos(frames * 62_500 / 3);
            tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples: s.to_vec(),
                at: start + at,
            }))
            .unwrap();
            let want = frames as f64 / 48_000.0;
            let t = Instant::now();
            while app.bench.recording.live.as_ref().unwrap().duration_s() < want - 1e-6
                && t.elapsed().as_secs() < 30
            {
                app.poll();
            }
            app.guided_tick(&ctx);
        }
    };
    feed(&mut app, 28_800, 30.0, 25.0);
    let now = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.apply_guided_action(guided::Action::Next, now);
    feed(&mut app, 21_600, 0.0, 25.0);
    assert_eq!(
        app.bench.recording.live.as_ref().and_then(|l| l.bph()),
        Some(21_600),
        "Auto heard the other watch"
    );
    app.stop_test();
    drop(tx);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let t = Instant::now();
    while app.bench.results.bg.test_read.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let test = app.bench.test.guided.as_ref().unwrap();
    assert_eq!(test.saved_read, guided::SavedRead::Read, "read again");
    other_rate_rows(&app, "read again from the saved take");
    let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
    let on_disk: guided::FullWind =
        serde_json::from_str(&std::fs::read_to_string(dir.join(guided::RESULTS_FILE)).unwrap())
            .unwrap();
    assert_eq!(on_disk.bph, Some(28_800), "the saved results' rate");
    let [du, dd] = &on_disk.positions[..] else {
        panic!("two saved rows: {:?}", on_disk.positions);
    };
    assert!(du.rate_s_per_day.is_some(), "{du:?}");
    assert_eq!(
        (dd.rate_s_per_day, dd.amplitude_deg, dd.beat_error_ms),
        (None, None, None),
        "{dd:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Dial Up marked at the take's start and left at 13 s, within the 20 s
/// Settle: This Take says it ended in its Settle, with core's hover, not
/// "Not marked"; the strip draws the whole stretch as one settle band,
/// live as reopened, and its hover says it ended in its Settle (Hugh 102
/// on #2159, Walter's walk of #2148).
#[test]
fn a_position_left_within_its_settle_ended_in_settle_live_and_reopened() {
    let base = std::env::temp_dir().join(format!("tg-app-ended-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = moved_on_at_13_s(&base);
    let ctx = egui::Context::default();
    let du_cell = |app: &TimegrapherApp| {
        let t = app.free_table(&ctx).expect("a table");
        t.rows
            .iter()
            .find(|r| r.0 == "Dial Up (DU)")
            .unwrap()
            .2
            .clone()
    };
    let live_cell = du_cell(&app);
    let guided::FreeCell::EndedInSettle(marked_s, ended_s, settle_s) = live_cell else {
        panic!("{live_cell:?}");
    };
    assert_eq!(marked_s, 0.0);
    assert!((ended_s - 13.0).abs() < 0.05, "{ended_s}");
    assert_eq!(settle_s, 20.0);
    assert_eq!(
        guided::row_hover(&live_cell).as_deref(),
        Some("Marked at 0 s; it ended at 13 s, within the 20 s Settle, so nothing was read.")
    );
    // A position never marked keeps its own words.
    let t = app.free_table(&ctx).unwrap();
    let cu = t.rows.iter().find(|r| r.0 == "Crown Up (CU, 3H)").unwrap();
    assert_eq!(cu.2, guided::FreeCell::NotMarked);
    assert_eq!(guided::row_hover(&cu.2), None);
    // The strip's band over it, and what it says on hover.
    let band = |app: &TimegrapherApp| {
        let settles = app.strip_settles();
        let ended: Vec<(f64, f64)> = app
            .ended_in_settle()
            .into_iter()
            .map(|(a, b, _)| (a, b))
            .collect();
        let (a, b, _) = app.bench.session.position_spans(app.bench.take.position)[0];
        let (a, b) = (a.max(0.0), b);
        let s = crate::strip::settle_band(a, b, &settles, &app.bench.take.masked)
            .expect("a settle band");
        let said = crate::strip::band_hover(a, b, s, "Dial Up (DU)", &ended);
        (settles, s, said)
    };
    let (live_settles, live_band, live_said) = band(&app);
    assert!(
        live_band.0 == 0.0 && (live_band.1 - 13.0).abs() < 0.05,
        "{live_band:?}"
    );
    assert_eq!(live_said, "Dial Up (DU) ended in Settle, 13 s: not read");
    assert_live_marks_exactly(&app);
    // Reopened, the same.
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app
        .bench
        .session
        .saved_to()
        .map(Path::to_path_buf)
        .expect("saved");
    let again = opened_at_settle_20(&saved);
    let (opened_settles, opened_band, opened_said) = band(&again);
    assert_eq!(opened_said, live_said);
    let near = |x: (f64, f64), y: (f64, f64)| (x.0 - y.0).abs() < 0.05 && (x.1 - y.1).abs() < 0.05;
    assert!(
        near(opened_band, live_band),
        "{opened_band:?} {live_band:?}"
    );
    assert_eq!(
        opened_settles.len(),
        live_settles.len(),
        "{opened_settles:?} {live_settles:?}"
    );
    for (o, l) in opened_settles.iter().zip(&live_settles) {
        assert!(near((o.0, o.1), (l.0, l.1)) && o.2 == l.2, "{o:?} {l:?}");
    }
    assert!(
        matches!(du_cell(&again), guided::FreeCell::EndedInSettle(..)),
        "{:?}",
        du_cell(&again)
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A take on the microphone, saved as it records under `base/kept`: Dial
/// Up from its start, moved to Dial Down at 13 s, 53 s in all, Settle 20 s.
fn moved_on_at_13_s(base: &Path) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28800);
    app.reset_session(48000, "test".into());
    app.bench.session.set_settle_s(20.0);
    app.bench.session.listen();
    let audio = generate(
        &SynthConfig {
            duration_s: 53.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let moved = 13 * 48000;
    let began = std::time::SystemTime::now();
    let info = app.info("test", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("kept"), info).unwrap());
    // Three blocks, so the clock log has the three entries it needs.
    let half = moved + 20 * 48000;
    let parts = [
        (&audio.samples[..moved], 13),
        (&audio.samples[moved..half], 33),
        (&audio.samples[half..], 53),
    ];
    for (i, (part, at)) in parts.into_iter().enumerate() {
        let block = timegrapher_core::capture::Block {
            samples: part.to_vec(),
            at: began + std::time::Duration::from_secs(at),
        };
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&block).unwrap();
        hear_all(app.bench.recording.live.as_mut().unwrap(), &block.samples);
        if i == 0 {
            app.change_position(Position::DialDown);
        }
    }
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .flush()
        .unwrap();
    app
}

/// The take at `saved` opened again, Settle 20 s.
fn opened_at_settle_20(saved: &Path) -> TimegrapherApp {
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.bench.session.set_settle_s(20.0);
    again.start_batch(saved);
    let t0 = Instant::now();
    while again.bench.recording.batch.is_some() && t0.elapsed().as_secs() < 120 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    again
}

/// `app` as [`moved_on_at_13_s`] left it, exactly: Dial Up alone ended in
/// its Settle; the strip one settle band, Dial Up's 13 s then Dial Down's
/// 20 s Settle, never the read Dial Down after; Dial Down's band an
/// ordinary settling; and Dial Down, read, keeps its figures whatever is
/// passed to mark (Trevor on #2797).
fn assert_live_marks_exactly(app: &TimegrapherApp) {
    let ended = app.ended_in_settle();
    assert_eq!(ended.len(), 1, "{ended:?}");
    assert!(
        ended[0].0 == 0.0 && (ended[0].1 - 13.0).abs() < 0.05,
        "{ended:?}"
    );
    assert_eq!(ended[0].2, Position::DialUp);
    let settles = app.strip_settles();
    assert_eq!(settles.len(), 1, "{settles:?}");
    assert!(
        settles[0].0 == 0.0 && (settles[0].1 - 33.0).abs() < 0.05,
        "{settles:?}"
    );
    assert_eq!(settles[0].2, guided::SETTLING);
    let dd = crate::strip::settle_band(ended[0].1, 53.0, &settles, &app.bench.take.masked)
        .expect("Dial Down's band");
    let ended_at: Vec<(f64, f64)> = ended.iter().map(|e| (e.0, e.1)).collect();
    assert_eq!(
        crate::strip::band_hover(ended[0].1, 53.0, dd, "Dial Down (DD)", &ended_at),
        "Settling, 20 s: not read"
    );
    let mut t = app.free_table(&egui::Context::default()).unwrap();
    let read = |t: &guided::FreeTable| {
        t.rows
            .iter()
            .find(|r| r.0 == "Dial Down (DD)")
            .unwrap()
            .2
            .clone()
    };
    assert!(matches!(read(&t), guided::FreeCell::Read(..)), "{t:?}");
    guided::mark_ended_in_settle(&mut t, &[(0.0, 13.0, "Dial Down (DD)".into())], 20.0);
    assert!(matches!(read(&t), guided::FreeCell::Read(..)), "{t:?}");
}

/// While listening, the stretch under way is not ended in its Settle, even
/// inside it; once stopped inside its Settle it is, ending at the end of
/// the sound, and This Take, as the window reads it, says so (Hugh 102 and
/// Trevor on #2797: the reason for "ended", not "moved").
#[test]
fn a_take_stopped_in_its_settle_ended_there_and_one_listening_has_not() {
    let base = std::env::temp_dir().join(format!("tg-app-stopped-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = moved_on_at_13_s(&base);
    let _tx = super::tests::queued_capture(&mut app, &base.join("input"));
    assert!(app.running());
    app.change_position(Position::CrownUp);
    let more = generate(
        &SynthConfig {
            duration_s: 10.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    hear_all(app.bench.recording.live.as_mut().unwrap(), &more.samples);
    let ended = app.ended_in_settle();
    assert_eq!(ended.len(), 1, "listening: {ended:?}");
    assert_eq!(ended[0].2, Position::DialUp);
    let cu = |t: &guided::FreeTable| {
        t.rows
            .iter()
            .find(|r| r.0 == "Crown Up (CU, 3H)")
            .unwrap()
            .2
            .clone()
    };
    let ctx = egui::Context::default();
    assert_eq!(
        cu(&app.free_table(&ctx).unwrap()),
        guided::FreeCell::NotMarked
    );
    // Stopped: Crown Up ended in its Settle, at the end of the sound.
    app.bench.recording.capture = None;
    let sound = app.bench.recording.live.as_ref().unwrap().duration_s();
    assert!(
        app.latest_s() < sound - 0.01,
        "the last beat before the sound's end"
    );
    let ended = app.ended_in_settle();
    assert_eq!(ended.len(), 2, "stopped: {ended:?}");
    assert_eq!(ended[1].2, Position::CrownUp);
    assert!((ended[1].0 - 53.0).abs() < 0.05, "{ended:?}");
    assert!((ended[1].1 - sound).abs() < 1e-9, "{ended:?} {sound}");
    let t0 = Instant::now();
    let shown = loop {
        if let Some(t) = app.free_table_shown(&ctx) {
            break t;
        }
        assert!(t0.elapsed().as_secs() < 60, "a table");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(
        cu(&shown),
        guided::FreeCell::EndedInSettle(ended[1].0, sound, 20.0)
    );
    assert!(
        matches!(shown.rows[0].2, guided::FreeCell::EndedInSettle(..)),
        "Dial Up: {shown:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// What the window draws: This Take's Dial Up row and the strip's bands
/// say on hover what core words, and a guided test, which marks its own
/// settling, draws no band for a stretch ended in its Settle (Trevor on
/// #2797).
#[test]
fn the_window_draws_ended_in_settle_hovers_and_a_test_draws_none() {
    let base = std::env::temp_dir().join(format!("tg-app-drawn-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = moved_on_at_13_s(&base);
    app.bench.panes_view.strip.span_s = 60.0;
    let table = hovers_over(
        &mut app,
        |app, ui| app.positions_pane(ui),
        &["Dial Up (DU)"],
    );
    assert!(
        table.iter().any(|h| h
            == "Marked at 0 s; it ended at 13 s, within the 20 s Settle, so nothing was read.\
                \n\nAlso: CH"),
        "{table:?}"
    );
    let strip = hovers_over(
        &mut app,
        |app, ui| app.strip_pane(ui),
        &["Settling", "STL", "S"],
    );
    for want in [
        "Dial Up (DU) ended in Settle, 13 s: not read",
        "Settling, 20 s: not read",
    ] {
        assert!(strip.iter().any(|h| h == want), "{want}: {strip:?}");
    }
    // In a guided test, none.
    let mut test = guided::Test::new();
    test.tick(30.0);
    app.bench.test.guided_unused = test.unused(40.0);
    assert!(app.in_test());
    assert!(app.strip_ended().is_empty());
    let _ = std::fs::remove_dir_all(&base);
}

/// A Positions Test's take, stopped while it measured Dial Down: Dial Up
/// is measured from 5 to 25 s, and the session file adds `masked`.
fn stopped_in_dial_down(name: &str, masked: &str) -> std::path::PathBuf {
    use timegrapher_core::synth::{generate, SynthConfig};
    use timegrapher_core::test_marks::{Mark, Marked, Test, TestMarks, FILE};
    let dir = std::env::temp_dir().join(format!("otg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: 70.0,
        snr_db: 30.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    let toml = format!(
        "settle_s = 0.0\n[[recording]]\nfile = \"audio-001.wav\"\n\
         position = \"DU\"\nstart_s = 5.0\nend_s = 25.0\n{masked}"
    );
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    let marks = [
        (0.0, 5.0, Mark::Settling),
        (25.0, 28.0, Mark::NotUsed),
        (28.0, 48.0, Mark::Settling),
        (48.0, 70.0, Mark::NotUsed),
    ];
    let marks = marks.map(|(start_s, end_s, mark)| Marked {
        start_s,
        end_s,
        mark,
    });
    let marks = TestMarks::new(Test::Positions, marks.to_vec(), vec![(5.0, 25.0)]);
    std::fs::write(dir.join(FILE), marks.to_json()).unwrap();
    dir
}

/// A Positions Test stopped while it measured Dial Down, opened again: the
/// session file ends with Dial Up, so no position's stretch holds Dial
/// Down's settle. The strip still names it, as the cards count it down
/// (Walter 297 on #3650).
#[test]
fn a_settle_past_an_opened_takes_last_position_is_named_on_the_strip() {
    let dir = stopped_in_dial_down("settle-off-track", "");
    let mut app = super::whole_tests::opened_take(&dir);
    assert!(app.marks_opened(), "{:?}", app.message);
    app.bench.panes_view.strip.span_s = 20.0;
    // What Stop Test cut short says so too (#3684); not moved back, the
    // cards read the last figures measured.
    let mut says = |at: Option<f64>| {
        app.bench.panes_view.strip_end = at;
        app.cards_unheard().map(|c| c.0)
    };
    assert_eq!(says(None), None);
    for at in [26.0, 50.0, 60.0] {
        assert_eq!(says(Some(at)).as_deref(), Some(guided::NOT_USED), "{at}");
    }
    assert_eq!(says(Some(24.0)), None, "measured");
    assert_eq!(says(Some(46.0)).as_deref(), Some("Settling, 2 s"));
    let said = hovers_over(&mut app, |app, ui| app.strip_pane(ui), &["Settling"]);
    let want = "Settling, 20 s: not read";
    assert!(said.iter().any(|h| h == want), "{said:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The stand begins to turn the moment a position's measuring ends, and that
/// turn is masked: the take opened again reads up to there, as one with no
/// such mask, never "No Beats Heard" over its beats (Walter 299, #3970).
#[test]
fn a_mask_where_the_last_position_ends_leaves_its_reading() {
    let read = |name: &str, masked: &str| {
        let dir = stopped_in_dial_down(name, masked);
        let app = super::whole_tests::opened_take(&dir);
        let live = app.bench.recording.live.as_ref().unwrap();
        let said = [2.0, 10.0, 20.0, 60.0].map(|average| {
            let r = app.stopped_reading(live, average);
            assert!(r.watch_heard, "{name}, over {average} s: {r:?}");
            (r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms)
        });
        let _ = std::fs::remove_dir_all(&dir);
        said
    };
    let plain = read("turn-unmasked", "");
    assert_eq!(read("turn-masked", "masked = [[25.0, 25.2]]\n"), plain);
    assert_eq!(read("end-masked", "masked = [[25.0, 70.0]]\n"), plain);
}

/// Each hover the pane `draw` shows over a piece of its text that is one
/// of `words`, the pointer on each in turn.
fn hovers_over(
    app: &mut TimegrapherApp,
    draw: impl Fn(&mut TimegrapherApp, &mut egui::Ui),
    words: &[&str],
) -> Vec<String> {
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let pass = |app: &mut TimegrapherApp, at: Option<egui::Pos2>| {
        let input = egui::RawInput {
            events: at.map(egui::Event::PointerMoved).into_iter().collect(),
            ..super::tests::screen()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        })
    };
    let texts = |out: &egui::FullOutput| -> Vec<(String, egui::Pos2)> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()).center(),
                )),
                _ => None,
            })
            .collect()
    };
    // The background reads come in over a few frames.
    let mut spots = Vec::new();
    for _ in 0..50 {
        spots = texts(&pass(app, None))
            .into_iter()
            .filter(|t| words.contains(&t.0.as_str()))
            .map(|t| t.1)
            .collect();
        if !spots.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let mut hovers = Vec::new();
    for at in spots {
        for _ in 0..3 {
            hovers.extend(
                texts(&pass(app, Some(at)))
                    .into_iter()
                    .map(|t| t.0)
                    .filter(|t| !words.contains(&t.as_str())),
            );
        }
    }
    hovers.sort();
    hovers.dedup();
    hovers
}

/// Ended whole, the Positions Test's Restart carries listening on in its
/// take and measures Crown Right again once the input opens (#3012). An
/// input that doesn't open leaves the test as it ended.
#[test]
fn restart_after_the_sixth_position_carries_on_and_measures_it_again() {
    let base = std::env::temp_dir().join(format!("tg-app-guided-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(20.0, 0.0);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    let mut test = guided::Test::new().timed(0.5, 2.0);
    let mut t = end - 18.0;
    test.tick(t);
    for i in 0..guided::ORDER.len() {
        t += 2.75;
        assert_eq!(test.tick(t), guided::Phase::Turn, "position {i}");
        if i + 1 < guided::ORDER.len() {
            test.advance(t);
        }
    }
    app.bench.test.guided = Some(test);
    let ctx = egui::Context::default();
    app.guided_tick(&ctx);
    assert!(app.bench.session.paused(), "ended, listening stopped");
    // The next frame, paused: the frame notes the take can carry on.
    app.guided_tick(&ctx);
    fn finished(a: &TimegrapherApp) -> &guided::Test {
        a.bench.test.guided.as_ref().unwrap()
    }
    assert_eq!(finished(&app).last_again(), Some(5), "{:?}", app.message);
    let now = app.bench.recording.live.as_ref().unwrap().duration_s();
    // The input fails to open: the test stays as it ended.
    let answer = app.resume_opening();
    app.apply_guided_action(guided::Action::Redo, now);
    answer.send(Err("gone".into())).unwrap();
    app.poll();
    assert!(!app.running());
    assert_eq!(finished(&app).readings.as_ref().map(Vec::len), Some(6));
    // It opens: listening carries on, and Crown Right settles again.
    app.guided_tick(&ctx);
    let answer = app.resume_opening();
    app.apply_guided_action(guided::Action::Redo, now);
    assert!(finished(&app).readings.is_some(), "waits for the input");
    let (c, _audio) = super::tests::quiet_input(&base.join("again"));
    answer.send(Ok(c)).unwrap();
    app.poll();
    assert!(app.running(), "{:?}", app.message);
    let again = finished(&app);
    assert!(again.readings.is_none());
    assert_eq!((again.step, again.stretches().len()), (5, 5));
    assert_eq!(again.readings_so_far().len(), 5, "the old Crown Right gone");
    assert_eq!(again.position(), Position::CrownRight);
    assert_eq!(
        app.bench.take.position,
        Position::CrownRight,
        "the watch back there"
    );
    let at = app.bench.recording.live.as_ref().unwrap().duration_s();
    let test = app.bench.test.guided.as_mut().unwrap();
    assert!(matches!(test.tick(at), guided::Phase::Settling(_)));
    app.stop();
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}
