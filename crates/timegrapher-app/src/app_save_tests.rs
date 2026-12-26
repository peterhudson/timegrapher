//! Saving: folders of segments, saves that fail, and the questions
//! before unsaved sound goes.

use super::tests::{
    append_save_test_second, queued_capture, save_failure_fixture, synthetic, SETTLE_S,
};
use super::*;
use timegrapher_core::recorder::{sound_not_in, NotIn};
use timegrapher_core::synth::{generate, SynthConfig};

/// After a move the watch settles for SETTLE_S: nothing is read then,
/// its beats are left out of the position's spans, and a move during a
/// settling starts it again.
#[test]
fn a_move_settles_before_it_is_read() {
    let mut app = synthetic(60.0, 0.0);
    app.bench.session.set_settle_s(SETTLE_S);
    app.bench
        .session
        .load(&[(0.0, Position::DialUp), (30.0, Position::DialDown)], &[]);
    app.bench.take.position = Position::DialDown;
    app.bench.session.start_settle(30.0);
    assert_eq!(app.bench.session.settles(), [(30.0, 30.0 + SETTLE_S)]);
    assert!(!app.in_position(35.0) && app.in_position(45.0));
    assert_eq!(app.current_spans(), [(30.0 + SETTLE_S, f64::INFINITY)]);
    assert!(app.bench.session.settling_left(35.0).is_some() && app.reading_at_time(35.0).is_none());
    assert!(app.bench.session.settling_left(50.0).is_none() && app.reading_at_time(50.0).is_some());
    // Moved again 4 s in: the first settling ends there.
    app.bench.session.start_settle(34.0);
    assert_eq!(
        app.bench.session.settles(),
        [(30.0, 34.0), (34.0, 34.0 + SETTLE_S)]
    );
    assert_eq!(app.bench.session.settle_to(), Some(34.0 + SETTLE_S));
}

/// The folder a take was saved into opens the take inside it; with two
/// takes inside, the message names them.
#[test]
fn a_save_folder_opens_the_take_inside() {
    let base = std::env::temp_dir().join(format!("tg-app-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = base.join("2026-10-11_DD3235");
    std::fs::create_dir_all(&take).unwrap();
    let tone = timegrapher_core::audio::Audio {
        samples: vec![0.0; 800],
        sample_rate: 8000,
    };
    timegrapher_core::audio::write_wav(&take.join("audio-001.wav"), &tone).unwrap();
    assert_eq!(take_folder(&base).unwrap(), take);
    assert_eq!(take_folder(&take).unwrap(), take);
    let other = base.join("2026-10-12_DD3235");
    std::fs::create_dir_all(&other).unwrap();
    timegrapher_core::audio::write_wav(&other.join("audio-001.wav"), &tone).unwrap();
    let e = take_folder(&base).unwrap_err();
    assert!(
        e.contains("2 takes") && e.contains("2026-10-12_DD3235"),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A folder of segments is analysed in name order as one recording,
/// and its Steadiness tests cover the whole of it.
#[test]
fn a_folder_of_segments_is_analysed_as_one_recording() {
    let dir = std::env::temp_dir().join(format!("tg-app-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 360.0,
            rate_s_per_day: 8.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    // Three 2-minute segments, written out of name order, plus a file
    // that isn't a recording.
    let n = audio.samples.len() / 3;
    for (i, name) in [(2, "seg-03.wav"), (0, "seg-01.wav"), (1, "seg-02.wav")] {
        let part = timegrapher_core::audio::Audio {
            samples: audio.samples[i * n..(i + 1) * n].to_vec(),
            sample_rate: audio.sample_rate,
        };
        timegrapher_core::audio::write_wav(&dir.join(name), &part).unwrap();
    }
    std::fs::write(dir.join("notes.txt"), "not audio").unwrap();
    let files = recordings_in(&dir).unwrap();
    let names: Vec<_> = files
        .iter()
        .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["seg-01.wav", "seg-02.wav", "seg-03.wav"]);

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    // Cancelled, the analysis stops without an answer.
    app.start_batch(&dir);
    let b = app.bench.recording.batch.as_ref().unwrap();
    assert_eq!((b.files, b.first.as_str()), (3, "seg-01.wav"));
    b.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    let stopped = b.rx.recv_timeout(std::time::Duration::from_secs(60));
    assert!(
        matches!(
            stopped,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
        ),
        "{stopped:?}"
    );
    app.bench.recording.batch = None;
    app.start_batch(&dir);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let live = app.bench.recording.live.as_ref().expect("analysed");
    assert!(
        (live.duration_s() - 360.0).abs() < 1.0,
        "{}",
        live.duration_s()
    );
    assert!(
        app.bench.recording.source_label.contains("3 files"),
        "{}",
        app.bench.recording.source_label
    );
    let rate = live.reading(60.0).rate_s_per_day.unwrap();
    assert!((rate - 8.0).abs() < 2.0, "rate {rate}");
    // An empty folder says so instead of failing quietly.
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    assert!(recordings_in(&empty).is_err());
    assert!(take_folder(&empty).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Numbers in names count as numbers; a session file's list comes
/// first; files written out of the joining order are pointed out.
#[test]
fn folder_files_join_in_the_agreed_order() {
    use std::cmp::Ordering::Less;
    assert_eq!(natural_order("part2.wav", "part10.wav"), Less);
    assert_eq!(natural_order("take_part01-009", "take_part01-010"), Less);
    assert_eq!(natural_order("take_part01-099", "take_part02-001"), Less);
    assert_eq!(natural_order("A.wav", "b.wav"), Less);

    let dir = std::env::temp_dir().join(format!("tg-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let part = |name: &str| {
        let a = timegrapher_core::audio::Audio {
            samples: vec![0.0; 8000],
            sample_rate: 8000,
        };
        timegrapher_core::audio::write_wav(&dir.join(name), &a).unwrap();
    };
    for n in ["b-1.wav", "a-2.wav", "a-10.wav", "a-1.wav"] {
        part(n);
    }
    let names = |d: &Path| -> Vec<String> {
        recordings_in(d)
            .unwrap()
            .iter()
            .map(|f| file_name(f))
            .collect()
    };
    assert_eq!(names(&dir), ["a-1.wav", "a-2.wav", "a-10.wav", "b-1.wav"]);
    // Written within a second of each other, one second long each.
    assert_eq!(order_warning(&recordings_in(&dir).unwrap()), None);
    std::fs::write(
        dir.join(MANIFEST),
        "[[recording]]\nfile = \"b-1.wav\"\n\n[[recording]]\nfile = \"a-2.wav\"\n",
    )
    .unwrap();
    assert_eq!(names(&dir), ["b-1.wav", "a-2.wav", "a-1.wav", "a-10.wav"]);
    // a-2 written an hour before b-1, which is joined ahead of it.
    let f = std::fs::File::options()
        .write(true)
        .open(dir.join("a-2.wav"))
        .unwrap();
    f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();
    let w = order_warning(&recordings_in(&dir).unwrap()).unwrap();
    assert!(w.starts_with("a-2.wav was written before b-1.wav"), "{w}");
    // Files a take's session.json lists as its segments are in its own
    // order, whatever their times say: an hour kept as FLAC later is
    // written after the hours that follow it (#503).
    std::fs::write(
        dir.join("session.json"),
        r#"{"segments":["b-1.wav","a-2.wav","a-1.wav","a-10.wav"]}"#,
    )
    .unwrap();
    assert_eq!(order_warning(&recordings_in(&dir).unwrap()), None);
    let _ = std::fs::remove_dir_all(&dir);
}

fn saved_file_bytes(dir: &Path) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| (e.file_name(), std::fs::read(e.path()).unwrap()))
        .collect()
}

pub(crate) fn queue_segment_open_failure(
    app: &mut TimegrapherApp,
    base: &Path,
) -> std::sync::mpsc::Sender<Event> {
    let now = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.bench.session.pause(now).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    app.bench.session.resumed_at(now);
    // A real, deterministic failure before writing the next segment.
    // This does not simulate a mid-sample write or a full disk.
    std::fs::create_dir(
        app.bench
            .session
            .recorder
            .as_ref()
            .unwrap()
            .dir()
            .join("audio-002.wav"),
    )
    .unwrap();
    let tx = queued_capture(app, base);
    tx.send(Event::Audio(timegrapher_core::capture::Block {
        samples: vec![0.0; 960],
        at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(2),
    }))
    .unwrap();
    tx
}

/// The recording failed with its take in the folder `saved` already: the
/// notice says where, and nothing of saving, nor do the questions' titles
/// (#3868).
fn says_where_it_is_saved(app: &TimegrapherApp, saved: &Path) {
    let says = app.bench.session.recording_fault().unwrap().description();
    let there = format!("The take is saved up to 0:01 in {}.", saved.display());
    assert!(says.contains(&there), "{says}");
    assert!(!says.contains("cannot Resume or Save"), "{says}");
    assert!(!says.contains("kept apart"), "{says}");
    for (what, title) in [
        (Confirm::NewTake(NewTake::TestPlan), "Start a new take?"),
        (Confirm::Quit, "Quit?"),
        (Confirm::CloseBench, "Remove this station?"),
    ] {
        let (said, text) = app.confirm_says(&what, Some(&says), false, false);
        assert_eq!((said.as_str(), &text), (title, &says));
    }
}

/// A take that lacks more than its last seconds as the recording fails is
/// not one with nothing left to save: the question's title says so (#3868).
#[test]
fn a_failed_recording_whose_take_lacks_sound_still_says_without_saving() {
    let (mut app, base) = save_failure_fixture("recording-lags");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 6],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recording_failed(7.0, "disk full".into());
    assert!(app.unsaved_s() > 5.0);
    let says = app.bench.session.recording_fault().unwrap().description();
    let title = app
        .confirm_says(&Confirm::Quit, Some(&says), false, false)
        .0;
    assert_eq!(title, "Quit without saving?");
    assert!(
        says.ends_with(
            "It can't go on. The last 0:06 are kept apart, and offered at the next start."
        ),
        "{says}"
    );
    app.new_session();
    std::fs::remove_dir_all(base).unwrap();
}

/// How much the take lacks as its recording fails is what the next start
/// says it lacks: read from the files, not from the sound heard, some of
/// which a full disk took in neither (#4118).
#[test]
fn a_failed_recording_lacks_what_the_next_start_says_it_does() {
    let (mut app, base) = save_failure_fixture("recording-lacks");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let r = app.bench.session.recorder.as_mut().unwrap();
    let sound = |s: usize| timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * s],
        at: std::time::SystemTime::now(),
    };
    r.write(&sound(20)).unwrap();
    r.flush().unwrap();
    // Its last bytes are not on the disk yet.
    r.write(&sound(4)).unwrap();
    let dir = r.dir().to_path_buf();
    app.bench.session.recording_failed(25.0, "disk full".into());
    let fault = app.bench.session.recording_fault().unwrap();
    let take = &fault.saved.as_ref().unwrap().1;
    let NotIn::Lacks(s) = sound_not_in(&dir, take) else {
        panic!("{:?}", sound_not_in(&dir, take));
    };
    assert!(s < app.unsaved_s(), "{s}");
    assert_eq!(fault.only_here_s, s);
    let says = fault.description();
    let words = format!(
        "The last {} are kept apart, and offered at the next start.",
        length_text(s)
    );
    assert!(says.ends_with(&words), "{says}");
    assert!(!says.contains(&dir.display().to_string()), "{says}");
    app.new_session();
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
#[expect(
    clippy::cognitive_complexity,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn recording_failure_stops_capture_and_retains_scratch_with_or_without_input_error() {
    for input_error in [false, true] {
        let (mut app, base) = save_failure_fixture(if input_error {
            "recording-input"
        } else {
            "recording-only"
        });
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let saved = app.bench.session.saved_to().unwrap().to_path_buf();
        let saved_bytes = saved_file_bytes(&saved);
        let scratch = app
            .bench
            .session
            .recorder
            .as_ref()
            .unwrap()
            .dir()
            .to_path_buf();
        let tx = queue_segment_open_failure(&mut app, &base);
        let before = app.bench.recording.live.as_ref().unwrap().duration_s();
        if input_error {
            tx.send(Event::Error("queued input failure".into()))
                .unwrap();
        }
        app.poll();
        assert!(!app.running());
        assert!(app.bench.session.paused());
        assert!(app.bench.session.recorder.is_some());
        assert!(!app.can_resume());
        assert!(!app.bench.session.allows(Action::Save));
        assert_eq!(
            app.bench.recording.live.as_ref().unwrap().duration_s(),
            before
        );
        assert_eq!(
            app.bench.session.recorder.as_ref().unwrap().duration_s(),
            1.0
        );
        let fault = app.bench.session.recording_fault().unwrap();
        assert_eq!(fault.recovery_dir, scratch);
        says_where_it_is_saved(&app, &saved);
        assert!(!fault.reason.contains("queued input failure"));
        assert!(fault.marker_error.is_none());
        assert!(scratch.join("RECORDING-ERROR.txt").is_file());
        // The hour kept so far, 48000 frames, whether it is still the WAV
        // or its FLAC: the hour closed at the pause is being kept as FLAC
        // on a thread of its own, which renames the finished FLAC into
        // place and then deletes the WAV (#1101).
        let kept_frames = || {
            let [wav, flac] = ["wav", "flac"].map(|e| scratch.join(format!("audio-001.{e}")));
            (0..2).find_map(|_| {
                let info = |p: &Path| timegrapher_core::audio::info(p).ok()?.frames;
                if flac.is_file() {
                    info(&flac)
                } else {
                    info(&wav)
                }
            })
        };
        assert_eq!(kept_frames(), Some(48000));
        assert!(
            app.needs_save_confirmation(),
            "even a saved, short faulted take needs a retention warning"
        );
        // Direct methods must not reach hardware, a file dialog, or a save.
        app.bench.recording.devices_listed = false;
        app.start_microphone();
        app.resume_microphone();
        assert!(!app.bench.recording.devices_listed);
        assert!(!app.running());
        app.save_into(&base.join("must-not-exist"));
        app.wait_for_save();
        app.save_again();
        app.wait_for_save();
        app.save_recording();
        app.wait_for_save();
        assert!(!base.join("must-not-exist").exists());
        assert_eq!(saved_file_bytes(&saved), saved_bytes);
        app.info_msg("Another notice".into());
        assert!(
            app.bench.session.recording_fault().is_some(),
            "ordinary messages cannot dismiss the fault"
        );
        app.poll();
        assert!(!app.running());
        drop(tx);
        if input_error {
            eframe::App::on_exit(&mut app, None);
        } else {
            app.new_session();
        }
        // The retained hour is kept as FLAC before the recorder is let go,
        // and the folder's session.json names it, so nothing is still
        // writing there once the app has moved on.
        assert!(scratch.join("audio-001.flac").is_file());
        assert!(!scratch.join("audio-001.wav").exists());
        let json = std::fs::read_to_string(scratch.join("session.json")).unwrap();
        assert!(
            json.contains("audio-001.flac") && !json.contains("audio-001.wav"),
            "{json}"
        );
        assert_eq!(saved_file_bytes(&saved), saved_bytes);
        assert!(app.bench.session.recorder.is_none());
        assert!(app.bench.session.recording_fault().is_none());
        std::fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn input_only_failure_keeps_the_existing_resume_and_save_contract() {
    let (mut app, base) = save_failure_fixture("input-only");
    let tx = queued_capture(&mut app, &base);
    tx.send(Event::Error("input disconnected".into())).unwrap();
    app.poll();
    assert!(!app.running());
    assert!(app.can_resume());
    assert!(app.bench.session.allows(Action::Save));
    assert!(app.bench.session.recording_fault().is_none());
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    assert!(app
        .bench
        .session
        .saved_to()
        .unwrap()
        .join(MANIFEST)
        .is_file());
    app.new_session();
    drop(tx);
    std::fs::remove_dir_all(base).unwrap();
}

/// Sound that stops while listening says so in Settings > Stations,
/// as an input that won't open does.
#[test]
fn sound_that_stops_while_listening_says_so_in_the_microphone_row() {
    let (mut app, base) = save_failure_fixture("input-fault");
    let tx = queued_capture(&mut app, &base);
    assert!(app.bench.recording.input_fault.is_none());
    tx.send(Event::Error("input disconnected".into())).unwrap();
    app.poll();
    assert!(!app.running());
    let fault = app.bench.recording.input_fault.clone().unwrap();
    assert!(fault.starts_with("Input stopped."), "{fault}");
    assert_eq!(app.message.as_ref().unwrap().0, fault);
    app.new_session();
    drop(tx);
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn pause_and_input_stop_close_failures_retain_scratch_and_report_marker_failure() {
    for input_stop in [false, true] {
        let (mut app, base) = save_failure_fixture(if input_stop {
            "input-close"
        } else {
            "pause-close"
        });
        let scratch = app
            .bench
            .session
            .recorder
            .as_ref()
            .unwrap()
            .dir()
            .to_path_buf();
        std::fs::remove_file(scratch.join("session.json")).unwrap();
        std::fs::create_dir(scratch.join("session.json")).unwrap();
        std::fs::create_dir(scratch.join("RECORDING-ERROR.txt")).unwrap();
        let tx = queued_capture(&mut app, &base);
        if input_stop {
            tx.send(Event::Error("input disconnected".into())).unwrap();
            app.poll();
        } else {
            app.pause();
        }
        assert!(!app.running());
        assert!(!app.can_resume());
        assert!(!app.bench.session.allows(Action::Save));
        let fault = app.bench.session.recording_fault().unwrap();
        assert!(fault.reason.contains("Couldn't close"));
        assert!(fault.marker_error.is_some());
        let logged = |l: &String| l.contains("the recording-error marker wasn't written");
        assert!(crate::applog::SAID.with_borrow(|said| said.iter().any(logged)));
        assert!(fault
            .description()
            .contains("Couldn't write the recording-error marker"));
        let says = fault.description();
        assert!(says.contains("cannot Resume or Save"), "{says}");
        let title = app
            .confirm_says(&Confirm::Quit, Some(&says), false, false)
            .0;
        assert_eq!(title, "Quit without saving?", "never saved");
        let message = &app.message.as_ref().unwrap().0;
        assert!(message.contains("Recording stopped"));
        if input_stop {
            assert!(message.contains("input disconnected"));
        }
        app.new_session();
        assert!(scratch.join("audio-001.wav").is_file());
        drop(tx);
        std::fs::remove_dir_all(base).unwrap();
    }
}

#[test]
fn persisted_lift_context_only_edit_stays_dirty_until_successful_save() {
    let (mut app, base) = save_failure_fixture("lift-context");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    let old = std::fs::read(dest.join(MANIFEST)).unwrap();
    let explicit: Manifest = toml::from_str("lift = 52\nlift_known = true").unwrap();
    app.apply_manifest(&explicit, &[], None);
    assert!(app.lift_known());
    assert!(
        app.metadata_unsaved(),
        "same value, different persisted context"
    );
    std::fs::remove_file(dest.join(MANIFEST)).unwrap();
    std::fs::create_dir(dest.join(MANIFEST)).unwrap();
    app.save_again();
    app.wait_for_save();
    assert!(app.metadata_unsaved());
    assert!(app.message.as_ref().is_some_and(|(_, error)| *error));
    std::fs::remove_dir(dest.join(MANIFEST)).unwrap();
    std::fs::write(dest.join(MANIFEST), old).unwrap();
    app.save_again();
    app.wait_for_save();
    assert!(!app.metadata_unsaved());
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(dest.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(m.lift_known, Some(true));
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

/// Save hands the copy to a thread of its own and returns: the session
/// isn't marked saved until the copy is written, listening carries on
/// meanwhile, and nothing that would start another save or throw the
/// sound away runs until it is done. The copy holds the sound up to
/// the Save.
#[test]
fn save_copies_in_the_background_while_listening_carries_on() {
    let (mut app, base) = save_failure_fixture("background");
    append_save_test_second(&mut app, 2);
    app.save_into(&base.join("saved"));
    assert!(
        app.bench.keeping.saving.is_some(),
        "the copy is written on its own thread"
    );
    assert_eq!(
        app.bench.session.saved_to(),
        None,
        "not saved until it is written"
    );
    append_save_test_second(&mut app, 3);
    app.save_again();
    app.new_session();
    assert!(
        app.bench.session.recorder.is_some(),
        "the sound being copied is kept"
    );
    assert!(app.bench.keeping.saving.is_some());
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    let audio = timegrapher_core::audio::load(&dest.join("audio-001.wav")).unwrap();
    assert_eq!(audio.samples.len(), 2 * 48000);
    assert_eq!(app.unsaved_s(), 1.0);
    // The Save asked while it was written waits its turn (#1216), then
    // adds the second since.
    assert_eq!(app.bench.keeping.after_save.len(), 1);
    app.run_after_save();
    app.wait_for_save();
    assert_eq!(app.bench.session.saved_to(), Some(dest.as_path()));
    let audio = timegrapher_core::audio::load(&dest.join("audio-001.wav")).unwrap();
    assert_eq!(audio.samples.len(), 3 * 48000);
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

/// The question before a new session, answered Save…, waits for the
/// save it started, then carries on.
#[test]
fn a_save_from_the_question_carries_on_once_it_is_written() {
    let (mut app, base) = save_failure_fixture("confirm-wait");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    for second in 2..=8 {
        append_save_test_second(&mut app, second);
    }
    assert!(app.needs_save_confirmation());
    app.confirm = Some(Confirm::NewSession);
    // What the question's Save… does.
    app.save_again();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let _ = ctx.run(Default::default(), |ctx| app.confirm_dialog(ctx));
    assert!(app.confirm.is_some(), "still waiting for the save");
    assert!(app.bench.session.recorder.is_some());
    app.wait_for_save();
    let _ = ctx.run(Default::default(), |ctx| app.confirm_dialog(ctx));
    assert!(app.confirm.is_none());
    assert!(
        app.bench.session.recorder.is_none(),
        "the new session started"
    );
    let audio = timegrapher_core::audio::load(&dest.join("audio-001.wav")).unwrap();
    assert_eq!(audio.samples.len(), 8 * 48000);
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn saved_metadata_edits_warn_without_new_sound_and_reverts_are_clean() {
    let (mut app, base) = save_failure_fixture("metadata-edits");
    app.bench.take.watch = "original".into();
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    app.bench
        .session
        .pause(app.bench.recording.live.as_ref().unwrap().duration_s())
        .unwrap()
        .unwrap();
    assert!(!app.needs_save_confirmation());
    let original = app.save_metadata();
    app.bench.take.watch = "renamed".into();
    assert!(app.metadata_unsaved());
    assert!(app.needs_save_confirmation());
    assert_eq!(app.unsaved_s(), 0.0);
    app.open_recording(&base.join("other.wav"), true);
    assert!(matches!(app.confirm, Some(Confirm::Open { .. })));
    assert!(app.bench.session.recorder.is_some());
    app.confirm = None;
    app.bench.take.watch = original.watch.clone();
    assert!(!app.needs_save_confirmation());
    app.bench.take.bph = Some(21600);
    assert!(app.metadata_unsaved());
    app.bench.take.bph = original.bph;
    app.set_lift(original.lift_deg + 1.0);
    assert!(app.metadata_unsaved());
    app.set_lift(original.lift_deg);
    app.bench.take.calibre = "another calibre".into();
    assert!(app.metadata_unsaved());
    app.bench.take.calibre = original.calibre.clone();
    app.bench.panes_view.hist_cumulative = !app.bench.panes_view.hist_cumulative;
    assert!(
        !app.metadata_unsaved(),
        "view preferences are not saved take edits"
    );
    app.change_position(Position::DialDown);
    app.change_position(Position::DialUp);
    assert!(
        app.metadata_unsaved(),
        "returning to DU retains appended position notes"
    );
    app.save_again();
    app.wait_for_save();
    // Says why, should Save Again ever fail here (#1169).
    assert!(!app.needs_save_confirmation(), "{:?}", app.message);
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn short_audio_tail_does_not_become_an_unsaved_metadata_warning() {
    let (mut app, base) = save_failure_fixture("metadata-audio");
    app.change_position(Position::DialDown);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let ranges = app.take_manifest().recordings;
    append_save_test_second(&mut app, 2);
    assert_eq!(app.unsaved_s(), 1.0);
    assert_ne!(
        app.take_manifest().recordings.last().unwrap().start_s,
        ranges.last().unwrap().start_s
    );
    assert!(!app.metadata_unsaved());
    assert!(!app.needs_save_confirmation());
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn failed_metadata_only_save_retains_dirty_state_and_the_saved_bytes() {
    let (mut app, base) = save_failure_fixture("metadata-failure");
    let parent = base.join("saved");
    app.save_into(&parent);
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    app.bench
        .session
        .pause(app.bench.recording.live.as_ref().unwrap().duration_s())
        .unwrap()
        .unwrap();
    app.bench.take.watch = "Updated watch".into();
    app.bench.take.position = Position::DialDown;
    let previous = std::fs::read(dest.join(MANIFEST)).unwrap();
    std::fs::remove_file(dest.join(MANIFEST)).unwrap();
    std::fs::create_dir(dest.join(MANIFEST)).unwrap();
    let before = saved_file_bytes(&dest);
    app.save_again();
    app.wait_for_save();
    assert!(app.message.as_ref().is_some_and(|(_, error)| *error));
    assert!(app.metadata_unsaved());
    assert!(
        app.needs_save_confirmation(),
        "the confirmation must not continue after failure"
    );
    assert_eq!(app.unsaved_s(), 0.0);
    assert_eq!(app.bench.session.saved_to(), Some(dest.as_path()));
    assert_eq!(saved_file_bytes(&dest), before);
    std::fs::remove_dir(dest.join(MANIFEST)).unwrap();
    std::fs::write(dest.join(MANIFEST), previous).unwrap();
    app.save_again();
    app.wait_for_save();
    assert!(!app.needs_save_confirmation());
    let manifest: Manifest =
        toml::from_str(&std::fs::read_to_string(dest.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(manifest.watch.as_deref(), Some("Updated watch"));
    let info: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dest.join("session.json")).unwrap()).unwrap();
    // Written again, still with the watch it was recorded with (#4344).
    assert_eq!(info["position"], "DD");
    assert_eq!(info["watch"], "");
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn completed_guided_metadata_is_unsaved_until_the_required_file_succeeds() {
    let (mut app, base) = save_failure_fixture("metadata-guided");
    let parent = base.join("saved");
    app.save_into(&parent);
    app.wait_for_save();
    let mut test = guided::Test::new();
    test.readings = Some(Vec::new());
    app.bench.test.guided = Some(test);
    assert!(app.metadata_unsaved());
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    std::fs::create_dir(dest.join(guided::RESULTS_FILE)).unwrap();
    app.save_again();
    app.wait_for_save();
    assert!(app.metadata_unsaved());
    std::fs::remove_dir(dest.join(guided::RESULTS_FILE)).unwrap();
    app.save_again();
    app.wait_for_save();
    assert!(!app.metadata_unsaved());
    assert!(dest.join(guided::RESULTS_FILE).is_file());
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn successful_save_keeps_the_callers_path_for_messages_and_save_again() {
    let (mut app, base) = save_failure_fixture("caller-path");
    let parent = base.join("saved").join("..").join("saved");
    std::fs::create_dir_all(base.join("saved")).unwrap();
    app.save_into(&parent);
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap();
    assert_eq!(dest.parent().unwrap().as_os_str(), parent.as_os_str());
    assert_eq!(
        app.message.as_ref(),
        Some(&(
            format!("Saved {} of sound in {}", length_text(1.0), dest.display()),
            false
        ))
    );
    assert_eq!(app.bench.keeping.save_dir, parent.display().to_string());
    assert!(dest.join(MANIFEST).is_file());
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn failed_required_manifest_does_not_report_or_mark_a_successful_save() {
    let (mut app, base) = save_failure_fixture("manifest");
    let parent = base.join("saved");
    // Prepare the destination name without marking an app save. A directory
    // at the required file path deterministically rejects the file write.
    let dest = app
        .bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .save_copy(&parent, "", None)
        .unwrap();
    std::fs::create_dir(dest.join(MANIFEST)).unwrap();
    let before = saved_file_bytes(&dest);
    app.save_into(&parent);
    app.wait_for_save();
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, error)| *error && m.contains(MANIFEST)));
    assert_eq!(app.bench.session.saved_to(), None);
    assert_eq!(app.unsaved_s(), 1.0);
    assert_eq!(saved_file_bytes(&dest), before);
    std::fs::remove_dir(dest.join(MANIFEST)).unwrap();
    app.save_into(&parent);
    app.wait_for_save();
    assert_eq!(app.bench.session.saved_to(), Some(dest.as_path()));
    assert_eq!(app.unsaved_s(), 0.0);
    let manifest: Manifest =
        toml::from_str(&std::fs::read_to_string(dest.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(manifest.recordings.len(), 1);
    app.bench.session.discard_recording();
    assert_eq!(
        timegrapher_core::audio::load(&dest.join("audio-001.wav"))
            .unwrap()
            .samples
            .len(),
        48000
    );
    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn failed_required_guided_result_preserves_the_previous_save_and_unsaved_sound() {
    let (mut app, base) = save_failure_fixture("guided");
    let parent = base.join("saved");
    app.save_into(&parent);
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    let before = saved_file_bytes(&dest);
    append_save_test_second(&mut app, 2);
    // Only the finished-state marker is needed here: this test covers
    // required result persistence, not the measurement of guided positions.
    let mut test = guided::Test::new();
    test.readings = Some(Vec::new());
    app.bench.test.guided = Some(test);
    std::fs::create_dir(dest.join(guided::RESULTS_FILE)).unwrap();
    app.save_into(&parent);
    app.wait_for_save();
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, error)| *error && m.contains(guided::RESULTS_FILE)));
    assert_eq!(app.bench.session.saved_to(), Some(dest.as_path()));
    assert_eq!(app.unsaved_s(), 1.0);
    assert_eq!(saved_file_bytes(&dest), before);
    std::fs::remove_dir(dest.join(guided::RESULTS_FILE)).unwrap();
    app.save_into(&parent);
    app.wait_for_save();
    assert_eq!(app.unsaved_s(), 0.0);
    let kept = std::fs::read(dest.join(guided::RESULTS_FILE)).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(json["format"], guided::RESULTS_FORMAT);
    // A later unfinished test (like a 24-hour half) supplies no new full-wind
    // result. Preserve the earlier result as a separate comparison artifact.
    app.bench.test.guided = Some(guided::Test::new());
    app.save_into(&parent);
    app.wait_for_save();
    assert_eq!(
        std::fs::read(dest.join(guided::RESULTS_FILE)).unwrap(),
        kept
    );
    app.bench.session.discard_recording();
    assert_eq!(
        timegrapher_core::audio::load(&dest.join("audio-001.wav"))
            .unwrap()
            .samples
            .len(),
        96000
    );
    let manifest: Manifest =
        toml::from_str(&std::fs::read_to_string(dest.join(MANIFEST)).unwrap()).unwrap();
    assert_eq!(manifest.recordings.len(), 1);
    std::fs::remove_dir_all(base).unwrap();
}

/// A microphone session's sound is kept as it goes, can be saved at
/// any point, and goes with a new session.
#[test]
fn sessions_keep_save_and_discard_their_sound() {
    let base = std::env::temp_dir().join(format!("tg-app-save-{}", std::process::id()));
    let mut app = synthetic(12.0, 20.0);
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    let mut r = Recorder::start(&base.join("kept"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 6],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    let kept = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    assert!(app.unsaved_s() > 5.0, "unsaved sound to ask about");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app
        .bench
        .session
        .saved_to()
        .map(Path::to_path_buf)
        .expect("saved");
    assert!(saved.join("audio-001.wav").is_file());
    assert_eq!(app.unsaved_s(), 0.0);
    // Paused, a session can carry on; a new session forgets it.
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    assert!(app.can_resume());
    app.new_session();
    assert!(
        app.bench.recording.live.is_none()
            && app.bench.session.recorder.is_none()
            && !app.can_resume()
    );
    assert!(!kept.exists(), "the unsaved copy is thrown away");
    assert!(
        saved.join("audio-001.wav").is_file(),
        "the saved copy stays"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Opening a recording over a stopped microphone session with unsaved
/// sound asks first and keeps the sound; Recording chosen sets the
/// session aside instead of showing it as a recording.
#[test]
fn opening_a_recording_asks_before_unsaved_sound_goes() {
    let base = std::env::temp_dir().join(format!("tg-app-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = synthetic(5.0, 0.0);
    app.bench.session.listen();
    let info = app.info("test", 48000, 16);
    let mut r = Recorder::start(&base, info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    app.bench.recording.input = Input::File;
    assert!(app.mic_session_set_aside());
    let elsewhere = base.join("other.wav");
    app.open_recording(&elsewhere, true);
    assert!(matches!(app.confirm, Some(Confirm::Open { .. })));
    assert!(app.bench.session.recorder.is_some() && app.unsaved_s() > 19.0);
    app.bench.recording.input = Input::Microphone;
    assert!(!app.mic_session_set_aside());
    let _ = std::fs::remove_dir_all(&base);
}

/// A file dialog is shown once the frame has let the app go, so the
/// listening thread can take the sound in while it is open (#483). What
/// was picked comes back to the app, a cancel does nothing, and a second
/// dialog isn't asked for while one waits.
#[test]
fn a_file_dialog_lets_listening_carry_on_while_it_is_open() {
    let dir = std::env::temp_dir().join(format!("tg-app-pick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("table.csv");
    let mut app = synthetic(2.0, 0.0);
    app.save_text_as(rfd::FileDialog::new(), "the table", "a,b\n".into());
    // Only the first is kept: this one's text is never written.
    app.save_text_as(rfd::FileDialog::new(), "another", "c,d\n".into());
    assert!(app.picking());
    let app = std::sync::Mutex::new(app);
    let shown = crate::pick::answer(&app, |_, pick| {
        assert_eq!(pick, Pick::Save);
        assert!(
            app.try_lock().is_ok(),
            "the app is held while the dialog is open"
        );
        vec![path.clone()]
    });
    assert!(shown);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a,b\n");
    let mut app = app.into_inner().unwrap();
    assert!(app
        .message
        .as_ref()
        .is_some_and(|(m, error)| !*error && m.contains("Saved the table to")));
    assert!(!app.picking());
    // Cancelled: nothing written, nothing said.
    app.message = None;
    app.save_text_as(rfd::FileDialog::new(), "the table", "e,f\n".into());
    let app = std::sync::Mutex::new(app);
    assert!(crate::pick::answer(&app, |_, _| Vec::new()));
    assert!(!crate::pick::answer(&app, |_, _| unreachable!()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a,b\n");
    assert!(app.into_inner().unwrap().message.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Export adds `.png` to a name without `.png` or `.svg` at its end. A
/// file already there under the whole name, which the dialog never asked
/// about, is left, saying so; typed whole, it is replaced (#3651).
#[test]
fn an_exported_picture_never_replaces_a_file_not_asked_about() {
    use crate::export::png_unless_named as named;
    for (typed, saved) in [
        ("strip", "strip.png"),
        ("strip.PNG", "strip.PNG"),
        ("strip.svg", "strip.svg"),
        ("strip.jpg", "strip.jpg.png"),
        ("Müller 23.12.2026", "Müller 23.12.2026.png"),
    ] {
        assert_eq!(named(PathBuf::from(typed)), PathBuf::from(saved));
    }
    let dir = std::env::temp_dir().join(format!("otg-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("there.png"), "kept").unwrap();
    let mut app = synthetic(2.0, 0.0);
    let mut to = |typed: &str| {
        app.message = None;
        app.export_to(Pane::Scope, dir.join(typed));
        let to = app.bench.panes_view.export.take().map(|e| e.path);
        (to, app.message.take().map(|m| m.0))
    };
    assert_eq!(to("new"), (Some(dir.join("new.png")), None));
    let (none, said) = to("there");
    assert_eq!(none, None);
    assert!(said.unwrap().starts_with("there.png is already there\n"));
    assert_eq!(to("there.png"), (Some(dir.join("there.png")), None));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A session file is put in place whole: the new text replaces the old
/// with nothing left beside it, and a write that can't land says where
/// and leaves nothing behind either (#1286).
#[test]
fn a_session_file_is_put_in_place_whole() {
    let dir = std::env::temp_dir().join(format!("tg-app-replacing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let names = || {
        let mut n: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    };
    let file = dir.join(MANIFEST);
    std::fs::write(&file, "watch = \"Pepsi\"\n").unwrap();
    write_replacing(&file, "watch = \"Daytona\"\n").unwrap();
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "watch = \"Daytona\"\n"
    );
    assert_eq!(names(), [MANIFEST]);
    // A folder with a file in it where the file goes: the rename fails.
    let blocked = dir.join("blocked");
    std::fs::create_dir_all(&blocked).unwrap();
    std::fs::write(blocked.join("inside"), "kept").unwrap();
    let err = write_replacing(&blocked, "text").unwrap_err();
    assert!(err.contains("blocked"), "{err}");
    assert_eq!(names(), ["blocked", MANIFEST]);
    assert_eq!(
        std::fs::read_to_string(blocked.join("inside")).unwrap(),
        "kept"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The question before unsaved work is thrown away names what was
/// asked for, and says what would be lost: the files' fault first, then
/// unsaved masks, then the sound with or without changed settings, and
/// changed settings alone once all the sound is saved.
#[test]
fn the_question_before_throwing_work_away_says_what_is_lost() {
    for (what, title) in [
        (Confirm::NewSession, "Start a new session?"),
        (
            Confirm::NewTake(NewTake::Positions),
            "Start a new take without saving?",
        ),
        (Confirm::ReserveStart, "Start a new take without saving?"),
        (Confirm::PickWatch(None), "Start a new take without saving?"),
        (Confirm::Quit, "Quit without saving?"),
        (Confirm::Microphone, "Start listening without saving?"),
        (Confirm::QuickListen, "Start listening without saving?"),
    ] {
        assert_eq!(super::dialogs::confirm_title(&what), title);
    }
    let dir = std::env::temp_dir().join(format!("tg-app-confirm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.session.listen();
    let info = app.info("Pepsi", 48000, 16);
    let mut r = Recorder::start(&dir, info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    let twenty = length_text(20.0);
    assert_eq!(
        app.confirm_text(None, false, false),
        format!("This session's {twenty} of sound hasn't been saved and will be thrown away.")
    );
    assert_eq!(
        app.confirm_text(None, false, true),
        format!(
            "This session's {twenty} of sound and changes to its settings or position \
             history haven't been saved and will be thrown away."
        )
    );
    assert!(app
        .confirm_text(None, true, true)
        .starts_with("Changes to the masked stretches or positions"));
    assert_eq!(
        app.confirm_text(Some("The disk is full."), true, true),
        "The disk is full."
    );
    // All the sound saved: only the settings are lost.
    let metadata = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench
        .session
        .mark_saved(20.0, dir.join("saved"), metadata);
    assert_eq!(
        app.confirm_text(None, false, true),
        "Changes to this session's settings or position history haven't been saved and \
         will be thrown away."
    );
    app.bench.session.recorder = None;
    let _ = std::fs::remove_dir_all(&dir);
}

/// Settings > General > Run After Saving a Take runs once the save is
/// written, with the take's folder; with no command nothing runs.
#[cfg(not(windows))]
#[test]
fn the_command_set_runs_on_the_saved_take() {
    let (mut app, base) = save_failure_fixture("after-save-command");
    let out = base.join("ran.txt");
    app.after_save_command = format!(
        "printf '%s' \"$TIMEGRAPHER_TAKE\" > '{}'; true",
        out.display()
    );
    app.save_into(&base.join("saved"));
    assert!(!out.exists(), "nothing runs before the take is written");
    app.wait_for_save();
    let dest = app.bench.session.saved_to().unwrap().to_path_buf();
    let began = std::time::Instant::now();
    while !out.exists() && began.elapsed() < std::time::Duration::from_secs(20) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The command writes the file with its redirect before printf fills it.
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        dest.display().to_string()
    );
    std::fs::remove_file(&out).unwrap();
    app.after_save_command.clear();
    append_save_test_second(&mut app, 2);
    app.save_again();
    app.wait_for_save();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!out.exists(), "an empty command runs nothing");
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

/// A take saved into the Watches folder, then the folder moved: Save
/// Again saves into the take where it went, and the old folder isn't
/// made again (#1646, from an external audit).
#[test]
fn save_again_after_move_watches_saves_where_the_take_went() {
    let (mut app, base) = save_failure_fixture("library-move");
    let root = base.join("before").join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    app.use_library(Some(root.clone()));
    app.save_into(&root.join("takes"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().unwrap().to_path_buf();
    assert!(saved.starts_with(&root), "{}", saved.display());
    // Still recording into it: the move is refused where it starts, not
    // only where it was asked for (Vernon on #1667).
    let tx = queued_capture(&mut app, &base);
    assert!(app.running());
    app.move_library(root.clone(), base.join("refused"));
    assert!(app.library_moving.is_none(), "refused while recording");
    // Said under Move Watches…, not in the status bar (#2640).
    assert!(app
        .move_refusal()
        .is_some_and(|m| m.contains("can't move while a take is being recorded")));
    drop(tx);
    app.bench.recording.capture = None;
    app.bench
        .session
        .pause(app.bench.recording.live.as_ref().unwrap().duration_s())
        .unwrap()
        .unwrap();
    let to = base.join("after").join("Timegrapher Data");
    app.move_library(root.clone(), to.clone());
    let ctx = egui::Context::default();
    let t = Instant::now();
    while app.library_moving.is_some() && t.elapsed().as_secs() < 30 {
        app.poll_library_move(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!root.exists() && library::Library::is_library(&to));
    let now = to.join(saved.strip_prefix(&root).unwrap());
    assert_eq!(app.bench.session.saved_to(), Some(now.as_path()));
    app.bench.take.watch = "Saved again".into();
    app.save_again();
    app.wait_for_save();
    assert!(!app.needs_save_confirmation(), "{:?}", app.message);
    assert!(!root.exists(), "the old Watches folder came back");
    let manifest = std::fs::read_to_string(now.join(MANIFEST)).unwrap();
    assert!(manifest.contains("Saved again"), "{manifest}");
    app.bench.session.discard_recording();
    std::fs::remove_dir_all(base).unwrap();
}

/// An app listening into the watch "Pepsi" of a new library, its sound
/// not yet saved, whose first save is refused: the recording's folder
/// holds a file of the session file's name, which a save never
/// overwrites. Returns the app, the scratch folder, the watch's takes, and
/// the local minute the take started, which names its folder.
fn refused_first_save(tag: &str) -> (TimegrapherApp, PathBuf, PathBuf, String) {
    let base = std::env::temp_dir().join(format!("tg-app-claim-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let takes = lib
        .add(&library::Watch::new("Pepsi"))
        .unwrap()
        .join(library::TAKES);
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&pepsi);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 6],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    let minute = watches::local_minute(r.started_utc()).unwrap();
    std::fs::write(r.dir().join(MANIFEST), "").unwrap();
    app.bench.session.recorder = Some(r);
    (app, base, takes, minute)
}

/// Let the refused save of [`refused_first_save`] go ahead.
fn allow_save(app: &mut TimegrapherApp) {
    let r = app.bench.session.recorder.as_ref().unwrap();
    std::fs::remove_file(r.dir().join(MANIFEST)).unwrap();
    app.message = None;
}

/// A take saved into a watch has its folder made as it is named: while
/// its first save hasn't written (here it is refused), another take
/// started in that minute is given the next name, and the save tried
/// again writes into the folder it was given (#1988 N3, Trevor on #2268).
#[test]
fn a_take_saved_into_a_watch_holds_its_folder_before_its_first_save() {
    let (mut app, base, takes, minute) = refused_first_save("watch");
    app.save_again();
    assert!(app.bench.keeping.saving.is_none(), "refused");
    assert!(app.message.as_ref().is_some_and(|(_, bad)| *bad));
    let held = takes.join(&minute);
    assert!(held.is_dir(), "made as it was named");
    let other = library::make_unused_dir(&takes, &minute).unwrap();
    assert_eq!(other, takes.join(format!("{minute} 2")));
    allow_save(&mut app);
    app.save_again();
    app.wait_for_save();
    assert_eq!(app.bench.session.saved_to(), Some(held.as_path()));
    assert!(held.join(MANIFEST).is_file());
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&base);
}

/// The same for a Power Reserve Test's take, saved as the test ends: its
/// folder is made as it is named, before its save writes (Trevor on
/// #2268).
#[test]
fn a_power_reserve_take_holds_its_folder_before_its_first_save() {
    let (mut app, base, takes, minute) = refused_first_save("reserve");
    let started = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .started_utc()
        .to_string();
    app.bench.test.reserve = Some(reserve::Test::new(
        app.bench.take.position,
        true,
        started,
        0.0,
    ));
    app.save_reserve();
    assert!(app.bench.keeping.saving.is_none(), "refused");
    let name = library::power_reserve_take_name(&minute);
    let held = takes.join(&name);
    assert!(held.is_dir(), "made as it was named");
    let other = library::make_unused_dir(&takes, &name).unwrap();
    assert_eq!(other, takes.join(format!("{name} 2")));
    allow_save(&mut app);
    app.save_reserve();
    app.wait_for_save();
    assert_eq!(app.bench.session.saved_to(), Some(held.as_path()));
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    let _ = std::fs::remove_dir_all(&base);
}
