//! Listening, headless: sound taken in slices without frames, and the
//! gaps in a live input that core's gap rule makes breaks.

use super::tests::{queued_capture, quiet_input, save_failure_fixture};
use super::*;
use std::sync::mpsc::Sender;
use timegrapher_core::synth::{generate, SynthConfig};

/// Pause and Stop keep the sound the input had already sent: the blocks
/// still queued when the input closes are saved and read too (#873).
#[test]
fn pause_and_stop_keep_sound_already_queued() {
    for stop in [false, true] {
        let (mut app, base) =
            save_failure_fixture(if stop { "stop-queued" } else { "pause-queued" });
        let tx = queued_capture(&mut app, &base);
        let saved = |a: &TimegrapherApp| a.bench.session.recorder.as_ref().unwrap().duration_s();
        let before = saved(&app);
        // 10 s in 20 ms blocks, all queued before the input closes.
        for k in 0..500u64 {
            tx.send(block(2000 + 20 * k)).unwrap();
        }
        if stop {
            app.stop_listening();
        } else {
            app.pause();
        }
        let after = saved(&app);
        drop(app);
        drop(tx);
        let _ = std::fs::remove_dir_all(base);
        assert!(
            (after - before - 10.0).abs() < 1e-6,
            "stop {stop}: 10 s were queued, {} s more were saved",
            after - before
        );
    }
}

/// An input that failed just before Pause still says why, as it would
/// while listening, and the sound before the failure is kept (#873).
#[test]
fn pause_reports_an_input_failure_already_queued() {
    let (mut app, base) = save_failure_fixture("pause-queued-error");
    let tx = queued_capture(&mut app, &base);
    let before = app.bench.session.recorder.as_ref().unwrap().duration_s();
    for k in 0..50u64 {
        tx.send(block(2000 + 20 * k)).unwrap();
    }
    tx.send(Event::Error("device unplugged".into())).unwrap();
    app.pause();
    let after = app.bench.session.recorder.as_ref().unwrap().duration_s();
    let fault = app.bench.recording.input_fault.clone();
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
    assert!(
        (after - before - 1.0).abs() < 1e-6,
        "{} s more were saved",
        after - before
    );
    assert!(fault.is_some_and(|f| f.starts_with("Input stopped.")));
}

/// With the window drawing no frames at all (a locked screen, a
/// minimised window), the sound is still saved and read as it comes in.
#[test]
fn listening_carries_on_without_frames() {
    let (mut app, base) = save_failure_fixture("no-frames");
    let tx = queued_capture(&mut app, &base);
    let before = app.heard_s();
    let saved_before = app.bench.session.recorder.as_ref().unwrap().duration_s();
    let shell = crate::pump::Shell::new(app);
    // 10 s of sound in the 20 ms blocks a microphone sends: several
    // passes of the listening thread, and quick enough in a debug build
    // run alongside the other tests.
    for k in 0..500u64 {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: vec![0.0; 960],
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k),
        }))
        .unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let (heard, saved) = {
            let a = shell.app();
            (
                a.heard_s(),
                a.bench.session.recorder.as_ref().unwrap().duration_s(),
            )
        };
        if heard - before >= 10.0 - 1e-6 && saved - saved_before >= 10.0 - 1e-6 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "heard {heard} s and saved {saved} s without frames"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(shell);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// The input's quiet is counted from once a block is taken in, never
/// across the time the app spends saving and reading it. The block core
/// builds its template again on (#1327) took 3 s in a debug build and 6 s
/// with every core busy, and was taken for "No sound is arriving", which
/// stopped listening with sound still queued (#2137).
#[test]
fn the_time_a_block_takes_is_never_the_inputs_quiet() {
    let (mut app, base) = save_failure_fixture("quiet-after-take");
    let tx = queued_capture(&mut app, &base);
    // A clipped block: the meter notes when it was read, part way in.
    tx.send(Event::Audio(timegrapher_core::capture::Block {
        samples: vec![1.0; 960],
        at: std::time::UNIX_EPOCH + Duration::from_millis(2000),
    }))
    .unwrap();
    assert_eq!(app.poll_for(Duration::from_secs(60)), 1);
    let read = app
        .bench
        .recording
        .meter
        .clipped_at
        .expect("read as clipped");
    let heard = app.bench.recording.audio_at.expect("heard");
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
    assert!(
        heard >= read,
        "the input's quiet counted from before the block was read"
    );
}

/// A backlog is taken a frame's worth at a time, so the window never
/// freezes while it catches up.
#[test]
fn a_backlog_is_taken_in_slices() {
    let (mut app, base) = save_failure_fixture("backlog");
    let tx = queued_capture(&mut app, &base);
    for k in 0..3000u64 {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: vec![0.0; 960],
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k),
        }))
        .unwrap();
    }
    let first = app.poll_for(Duration::from_millis(1));
    assert!((1..3000).contains(&first), "took {first} blocks at once");
    let mut taken = first;
    while taken < 3000 {
        let n = app.poll_for(Duration::from_millis(200));
        assert!(n > 0);
        taken += n;
    }
    assert!(app.running());
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Listening to a take whose kept sound can't be closed.
fn unclosable(name: &str) -> (TimegrapherApp, PathBuf, std::sync::mpsc::Sender<Event>) {
    let (mut app, base) = save_failure_fixture(name);
    let scratch = app.bench.session.recorder.as_ref().unwrap().dir();
    std::fs::remove_file(scratch.join("session.json")).unwrap();
    std::fs::create_dir(scratch.join("session.json")).unwrap();
    let tx = queued_capture(&mut app, &base);
    assert!(app.running() && app.bench.session.mic());
    (app, base, tx)
}

/// A recording opened over a take whose kept sound can't be closed: it
/// opens, and the error is shown, once (#3522).
#[test]
fn opening_a_recording_keeps_a_close_error() {
    let (mut app, base, tx) = unclosable("open-close");
    let to_open = base.join("other");
    let _ = super::tests::opened_recording(&to_open, "audio-001.wav", 12.0);
    let shown = |app: &TimegrapherApp| app.message.clone().filter(|m| m.1).map(|m| m.0);
    assert!(app.start_batch(&to_open));
    assert!(!app.running() && app.bench.recording.batch.is_some());
    let m = shown(&app).expect("the close error is shown");
    assert!(m.contains("pause"), "{m}");
    app.bench.keeping.open_note = Some("Read in the order of their names.".into());
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(Duration::from_millis(10));
    }
    let both = format!("{m} Read in the order of their names.");
    assert_eq!(shown(&app), Some(both), "still, once it is read");
    // Said once: the next recording opened says nothing of it.
    assert!(app.start_batch(&to_open));
    assert_eq!(shown(&app), None);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// The take being recorded opened itself, when it can't be closed: it
/// opens, and the error is shown (Vernon 411 on #3663).
#[test]
fn opening_the_take_being_recorded_keeps_a_close_error() {
    let (mut app, base, tx) = unclosable("open-own");
    let held = base.join("own");
    drop(super::tests::opened_recording(&held, "audio-001.wav", 12.0));
    let m = (app.bench.session).metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, held.clone(), m);
    assert!(app.start_batch(&held));
    let (m, error) = app.message.clone().unwrap();
    assert!(error && m.contains("pause"), "{m}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// An input that failed as another recording is opened isn't a failed
/// close: the take before is whole, and nothing is said over the one
/// opened.
#[test]
fn opening_a_recording_says_nothing_of_an_input_that_ended() {
    let (mut app, base) = save_failure_fixture("open-input-ended");
    let tx = queued_capture(&mut app, &base);
    tx.send(Event::Error("device unplugged".into())).unwrap();
    let to_open = base.join("other");
    drop(super::tests::opened_recording(
        &to_open,
        "audio-001.wav",
        12.0,
    ));
    assert!(app.start_batch(&to_open));
    assert_eq!(app.message.as_ref().filter(|m| m.1), None);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// The take being recorded opened itself, when it can't be closed nor
/// then read: both are said (Felix 89 on #3663).
#[test]
fn a_take_that_neither_closes_nor_opens_says_both() {
    let (mut app, base, tx) = unclosable("open-itself");
    let held = base.join("deleted since");
    let m = (app.bench.session).metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, held.clone(), m);
    assert!(!app.start_batch(&held));
    let (m, error) = app.message.clone().unwrap();
    assert!(
        error && m.contains("pause") && m.contains("deleted since"),
        "{m}"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// New Session while listening, when closing the kept sound fails:
/// the error stays shown and listening doesn't start again over it.
#[test]
fn new_session_keeps_a_close_error() {
    let (mut app, base, tx) = unclosable("new-session-close");
    app.new_session();
    assert!(!app.running());
    let (m, error) = app.message.clone().expect("the close error is shown");
    assert!(error, "{m}");
    assert!(m.contains("pause"), "{m}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A computer that slept mid-take carries on, with the gap a break.
/// Core's gap rule holds the blocks after a jump until it has seen
/// enough of them, so the sound runs on 10 s after waking (#689).
#[test]
fn a_sleep_becomes_a_break() {
    let (app, heard, base) = stalled("slept", 3_600_000);
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1);
    assert!(
        (breaks[0].gap_s - 3600.0).abs() < 0.05,
        "{}",
        breaks[0].gap_s
    );
    assert!((app.heard_s() - heard - 3610.0).abs() < 0.05);
    let (m, error) = app.message.clone().unwrap();
    assert!(!error);
    assert!(m.contains("timestamps jumped by"), "{m}");
    let _ = std::fs::remove_dir_all(base);
}

/// A stall of a second, under the 5 s the app once took for a sleep,
/// is a break by core's gap rule, as `record` lists it (#689).
#[test]
fn a_short_stall_is_a_break_by_cores_rule() {
    let (app, heard, base) = stalled("stall", 1000);
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1);
    assert!((breaks[0].gap_s - 1.0).abs() < 0.05, "{}", breaks[0].gap_s);
    assert!((app.heard_s() - heard - 11.0).abs() < 0.05);
    let _ = std::fs::remove_dir_all(base);
}

/// Sound the input dropped because its queue was full (#483) is a break
/// of just that stretch, however short, and is never spliced: the take
/// lists it, the time runs on across it, and the message says why.
#[test]
fn sound_the_input_dropped_is_a_break() {
    let (mut app, base, tx, heard) = listened("dropped");
    let saved = app.bench.session.recorder.as_ref().unwrap().duration_s();
    // 30 ms dropped, so the next block arrives 30 ms after the last
    // one's end.
    tx.send(Event::Lost(1_440)).unwrap();
    send_after(&tx, 30, 500);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.running());
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1, "{breaks:?}");
    assert!((breaks[0].gap_s - 0.03).abs() < 1e-9, "{}", breaks[0].gap_s);
    assert!(
        (breaks[0].audio_s - saved).abs() < 1e-9,
        "{}",
        breaks[0].audio_s
    );
    assert!((app.heard_s() - heard - 10.03).abs() < 1e-6);
    let (m, error) = app.message.clone().unwrap();
    assert!(!error);
    assert!(m.starts_with("30 ms of sound was lost"), "{m}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A glitch the input carries on after (a buffer underrun or overrun,
/// #1046) doesn't stop the take: it is a break of no time lost where it
/// fell, the sound either side never read across, and the message says
/// so. Two with no sound between are one.
#[test]
fn a_glitch_is_a_break_not_a_stop() {
    let (mut app, base, tx, heard) = listened("glitch");
    let saved = app.bench.session.recorder.as_ref().unwrap().duration_s();
    tx.send(Event::Glitch).unwrap();
    tx.send(Event::Glitch).unwrap();
    send_after(&tx, 0, 500);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.running());
    assert!(app.bench.recording.input_fault.is_none());
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1, "{breaks:?}");
    assert_eq!(breaks[0].gap_s, 0.0);
    assert!((breaks[0].audio_s - saved).abs() < 1e-9, "{breaks:?}");
    assert!((app.heard_s() - heard - 10.0).abs() < 1e-6);
    let (m, error) = app.message.clone().unwrap();
    assert!(!error);
    assert_eq!(m, timegrapher_core::breaks::GLITCH_TEXT);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A busy computer starves the input's reader, and the input glitches,
/// losing a read of sound (#2605): the take lists the break with the
/// sound lost, measured from the blocks' arrival either side, and the
/// sound after it goes on in the same file. Here 11 ms are lost three
/// times, a second apart, as under a build running beside the take.
#[test]
fn a_starved_input_lists_the_sound_it_lost_in_the_same_file() {
    let (mut app, base, tx, heard) = listened("starved");
    let files = |a: &TimegrapherApp| a.bench.session.recorder.as_ref().unwrap().segment_paths();
    let before = files(&app);
    let mut late = 0;
    for k in 0..3u64 {
        late += 11;
        tx.send(Event::Glitch).unwrap();
        let woke = 2000 + 20 * 50 + 1000 * k + late;
        for j in 0..50 {
            tx.send(block(woke + 20 * j)).unwrap();
        }
    }
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.running());
    let breaks = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .breaks()
        .to_vec();
    assert_eq!(breaks.len(), 3, "{breaks:?}");
    for b in &breaks {
        assert!((b.gap_s - 0.011).abs() < 1e-6, "{breaks:?}");
    }
    assert_eq!(files(&app), before, "no file of its own for each break");
    assert!(
        (app.heard_s() - heard - 3.0).abs() < 1e-6,
        "{}",
        app.heard_s()
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Only a block of sound counts as heard for the stall check: an input
/// that sends nothing but glitches and dropped-sound notes past the time
/// a silence is waited out is still silent, so listening stops and says
/// why (#2506).
#[test]
fn glitches_alone_are_still_quiet() {
    let (mut app, base, tx, _) = listened("glitch-quiet");
    // The last block heard long enough ago that silence stops listening.
    let past = timegrapher_core::power_reserve::STOP_AFTER_S + 1.0;
    app.bench.recording.audio_at = Some(Instant::now() - Duration::from_secs_f64(past));
    tx.send(Event::Glitch).unwrap();
    tx.send(Event::Lost(1_440)).unwrap();
    tx.send(Event::Glitch).unwrap();
    assert_eq!(app.poll_for(Duration::from_secs(60)), 0);
    let running = app.running();
    let fault = app.bench.recording.input_fault.clone();
    let message = app.message.clone();
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
    assert!(!running, "listening carried on with no sound arriving");
    assert_eq!(
        fault.as_deref(),
        Some("No sound is arriving from this input.")
    );
    let (m, error) = message.expect("a message");
    assert!(
        error && m.contains("No sound is arriving from this input."),
        "{m}"
    );
}

/// A take whose microphone falls silent, with no error said, opens it
/// again and goes on: the same take, the time lost its one break, and the
/// status bar saying so meanwhile. One that doesn't open is tried again
/// (#4530).
#[test]
fn a_silent_input_is_opened_again_and_its_take_goes_on() {
    use std::sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    };
    let (mut app, base, tx, heard) = listened("again");
    let opens = Arc::new(AtomicU32::new(0));
    let (count, sends) = (opens.clone(), tx.clone());
    // Open, refused, then heard from 14 s after the last sound.
    let stream = capture::Stream::start(move || match count.fetch_add(1, Ordering::SeqCst) {
        1 => Err("busy".into()),
        n => {
            if n == 2 {
                send_after(&sends, 14_000, 500);
            }
            Ok(Box::new(()) as capture::OpenStream)
        }
    });
    app.bench.recording.capture.as_mut().unwrap().stream = Some(stream.unwrap());
    let take = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .dir()
        .to_owned();
    app.bench.recording.audio_at = Some(Instant::now() - Duration::from_secs(4));
    let until = |app: &mut TimegrapherApp, done: &dyn Fn(&TimegrapherApp) -> bool| {
        let began = Instant::now();
        while !done(app) {
            assert!(
                began.elapsed() < Duration::from_secs(60),
                "{:?}",
                app.message
            );
            app.poll_for(Duration::from_secs(60));
            assert!(app.running(), "{:?}", app.message);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let answered = |a: &TimegrapherApp| matches!(a.bench.recording.again, Some((_, None)));
    until(&mut app, &answered);
    assert_eq!(opens.load(Ordering::SeqCst), 2);
    assert_eq!(
        app.message.clone().unwrap(),
        (
            "No sound is arriving from this input. The take carries on, and ends if none comes \
             for 10 min."
                .to_string(),
            false
        )
    );
    // Not tried again at once.
    app.poll_for(Duration::from_secs(60));
    assert_eq!(opens.load(Ordering::SeqCst), 2);
    app.bench.recording.again.as_mut().unwrap().0 -= Duration::from_secs(11);
    until(&mut app, &|a| a.heard_s() > heard + 9.9);
    assert_eq!(opens.load(Ordering::SeqCst), 3);
    let recorder = app.bench.session.recorder.as_ref().unwrap();
    assert_eq!(recorder.dir(), take);
    let breaks = recorder.breaks();
    assert_eq!(breaks.len(), 1, "{breaks:?}");
    assert!((breaks[0].gap_s - 14.0).abs() < 0.05, "{breaks:?}");
    assert!((breaks[0].audio_s - heard).abs() < 0.05, "{breaks:?}");
    assert!(app.bench.recording.input_fault.is_none());
    let said = app.message.clone().map(|m| m.0).unwrap_or_default();
    assert!(!said.contains("No sound is arriving"), "{said}");
    // The next silence is opened again at once too.
    assert!(app.bench.recording.again.is_none());
    app.stop();
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A take whose microphone goes, as Windows takes it away for Remote
/// Desktop, opens it again at once, without the 3 s of a silence, and goes
/// on, the time lost its one break; gone for good, the take ends after
/// 10 min and says why (#4788).
#[test]
fn an_input_taken_away_is_opened_again_and_its_take_goes_on() {
    let (mut app, base, tx, heard) = listened("gone");
    let gone = format!("{} (OS Error 1)", capture::GONE_TEXT);
    let (sends, mut opens) = (tx.clone(), 0);
    // Open, then heard from 14 s after the last sound, then not there.
    let stream = capture::Stream::start(move || {
        opens += 1;
        match opens {
            1 => {}
            2 => send_after(&sends, 14_000, 500),
            _ => return Err("not there".into()),
        }
        Ok(Box::new(()) as capture::OpenStream)
    });
    app.bench.recording.capture.as_mut().unwrap().stream = Some(stream.unwrap());
    let said = |a: &TimegrapherApp| a.message.clone().map(|m| m.0).unwrap_or_default();
    let words = "This microphone was unplugged, or the computer took it away. The take carries \
                 on, and ends if it isn't back in 10 min.";
    tx.send(Event::Error(gone.clone())).unwrap();
    app.poll_for(Duration::from_secs(60));
    assert_eq!(said(&app), words);
    let began = Instant::now();
    while app.heard_s() < heard + 9.9 {
        assert!(began.elapsed() < Duration::from_secs(60), "{}", said(&app));
        app.poll_for(Duration::from_secs(60));
        assert!(app.running(), "{}", said(&app));
        std::thread::sleep(Duration::from_millis(5));
    }
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1, "{breaks:?}");
    assert!((breaks[0].gap_s - 14.0).abs() < 0.05, "{breaks:?}");
    app.poll_for(Duration::from_secs(60));
    assert_ne!(said(&app), words);

    tx.send(Event::Error(gone)).unwrap();
    app.poll_for(Duration::from_secs(60));
    assert!(app.running() && said(&app) == words, "{}", said(&app));
    // Back with no break to tell of: the words go with the loss.
    let last = app.heard_s();
    send_after(&tx, 14_500, 5);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.heard_s() > last);
    assert_ne!(said(&app), words, "back, and still said to be gone");
    let gone = format!("{} (OS Error 1)", capture::GONE_TEXT);
    tx.send(Event::Error(gone)).unwrap();
    app.poll_for(Duration::from_secs(60));
    // Opened anew, as Resume opens it, it isn't gone.
    assert!(app.input_quiet());
    let r = &mut app.bench.recording;
    let (gone, at) = (r.gone.clone(), r.audio_at);
    r.input_opened();
    assert!(!app.input_quiet());
    let r = &mut app.bench.recording;
    (r.gone, r.audio_at) = (gone, at);
    let past = timegrapher_core::power_reserve::STOP_AFTER_S + 1.0;
    app.bench.recording.audio_at = Some(Instant::now() - Duration::from_secs_f64(past));
    app.poll_for(Duration::from_secs(60));
    assert!(!app.running());
    let ended = "Input stopped. This microphone was unplugged, or the computer took it away. \
                 (OS Error 1)";
    assert_eq!(app.bench.recording.input_fault.as_deref(), Some(ended));
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A microphone back in under half a second, its sound in before the app
/// reads that it opened: the log says it is back, and the take goes on with
/// a break where the sound was lost (#4788).
#[test]
fn an_input_back_at_once_is_logged_and_its_loss_is_a_break() {
    let (mut app, base, tx, heard) = listened("back-at-once");
    let (sends, mut opens) = (tx.clone(), 0);
    let (sent, opened) = std::sync::mpsc::channel();
    let stream = capture::Stream::start(move || {
        opens += 1;
        if opens == 2 {
            // As an input opened again sends: a glitch, then its sound.
            sends.send(Event::Glitch).unwrap();
            send_after(&sends, 300, 100);
            sent.send(()).unwrap();
        }
        Ok(Box::new(()) as capture::OpenStream)
    });
    app.bench.recording.capture.as_mut().unwrap().stream = Some(stream.unwrap());
    tx.send(Event::Error(format!("{} (OS Error 1)", capture::GONE_TEXT)))
        .unwrap();
    app.poll_for(Duration::from_secs(60));
    opened.recv_timeout(Duration::from_secs(60)).unwrap();
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!((app.heard_s() - heard - 2.0).abs() < 1e-6);
    let back = "Station 1: sound is coming from the input again";
    let said = crate::applog::SAID.with(|s| s.borrow().iter().filter(|l| *l == back).count());
    assert_eq!(said, 1);
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1, "{breaks:?}");
    // 300 ms from the last block's start, itself 20 ms long.
    assert!((breaks[0].gap_s - 0.28).abs() < 0.002, "{breaks:?}");
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A microphone gone, then Stop and Listen: the next take's input has sent
/// nothing yet, so the log doesn't say sound is back (#4788).
#[test]
fn the_next_takes_input_is_not_said_to_be_back() {
    use super::recording::opening::HOLD_OPEN;
    let (mut app, base, tx, _) = listened("back-at-stop");
    let mut opens = 0;
    let stream = capture::Stream::start(move || {
        opens += 1;
        match opens {
            1 => Ok(Box::new(()) as capture::OpenStream),
            _ => Err("not there".into()),
        }
    });
    app.bench.recording.capture.as_mut().unwrap().stream = Some(stream.unwrap());
    tx.send(Event::Error(format!("{} (OS Error 1)", capture::GONE_TEXT)))
        .unwrap();
    app.poll_for(Duration::from_secs(60));
    assert!(app.bench.recording.again.is_some());
    app.stop_listening();
    HOLD_OPEN.with(|h| h.set(true));
    app.start_microphone();
    HOLD_OPEN.with(|h| h.set(false));
    let (next, _sends) = quiet_input(&base);
    app.opened_with(next);
    assert!(app.running(), "{:?}", app.message);
    app.poll_for(Duration::from_secs(60));
    let back = "Station 1: sound is coming from the input again";
    assert!(!crate::applog::SAID.with(|s| s.borrow().iter().any(|l| l == back)));
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// `poll_for` counts the blocks of sound it took, never the glitches or
/// dropped-sound notes between them: the frame budget rests on it (#2506).
#[test]
fn poll_for_counts_only_blocks() {
    let (mut app, base, tx, _) = listened("count-blocks");
    tx.send(Event::Glitch).unwrap();
    tx.send(Event::Glitch).unwrap();
    tx.send(Event::Lost(1_440)).unwrap();
    // The next block 30 ms after the last one's end, as the drop left it.
    send_after(&tx, 30, 25);
    let taken = app.poll_for(Duration::from_secs(60));
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
    assert_eq!(taken, 25, "25 blocks and 3 other events were sent");
}

/// Sound held by core's gap rule after a jump counts as heard, so the
/// input isn't taken for silent ("No sound is arriving") while the rule
/// waits on it (#689).
#[test]
fn sound_held_after_a_jump_is_heard() {
    let (mut app, base, tx, _) = listened("held-heard");
    // The last block heard long enough ago that silence would stop
    // listening, then half a second of sound after a 1 s jump: held.
    app.bench.recording.audio_at = Some(Instant::now() - Duration::from_secs(10));
    send_after(&tx, 1000, 25);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.running());
    assert!(app.bench.recording.audio_at.unwrap().elapsed() < Duration::from_secs(3));
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Stopped while core's gap rule holds sound after a jump, the take
/// keeps that sound and its break (#689).
#[test]
fn a_pause_keeps_the_sound_held_after_a_jump() {
    let (mut app, base, tx, heard) = listened("held-pause");
    send_after(&tx, 1000, 25);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    app.pause();
    let breaks = app.bench.session.recorder.as_ref().unwrap().breaks();
    assert_eq!(breaks.len(), 1);
    assert!((breaks[0].gap_s - 1.0).abs() < 0.05, "{}", breaks[0].gap_s);
    assert!(
        (app.heard_s() - heard - 1.5).abs() < 0.05,
        "{}",
        app.heard_s()
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A take listened to for 1 s, then nothing for `gap_ms` by the
/// blocks' timestamps, then 10 s more: the app after all of it, what
/// it had heard before the gap, and the take's folder.
fn stalled(name: &str, gap_ms: u64) -> (TimegrapherApp, f64, PathBuf) {
    let (mut app, base, tx, heard) = listened(name);
    send_after(&tx, gap_ms, 500);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.running());
    drop(tx);
    (app, heard, base)
}

/// A take listened to for 1 s of 20 ms blocks: the app, its folder, the
/// input's queue and what it has heard.
fn listened(name: &str) -> (TimegrapherApp, PathBuf, Sender<Event>, f64) {
    let (mut app, base) = save_failure_fixture(name);
    let tx = queued_capture(&mut app, &base);
    for k in 0..50 {
        tx.send(block(2000 + 20 * k)).unwrap();
    }
    // Everything queued, however long it takes.
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    let heard = app.heard_s();
    assert!(app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .breaks()
        .is_empty());
    (app, base, tx, heard)
}

/// `n` blocks after [`listened`]'s, the first `gap_ms` after its last.
fn send_after(tx: &Sender<Event>, gap_ms: u64, n: u64) {
    let woke = 2000 + 20 * 49 + gap_ms;
    for k in 0..n {
        tx.send(block(woke + 20 * k)).unwrap();
    }
}

/// A 20 ms block of silence at 48 kHz stamped `ms` after the epoch.
/// Sound fed far faster than real time while the figures are read as a
/// file (#1987): the app's feed never waits for a read, so every second
/// is heard and saved at once, none dropped, and Stop reads it all.
#[test]
fn a_fast_feed_keeps_all_its_sound() {
    let (mut app, base) = save_failure_fixture("fast-feed");
    let tx = queued_capture(&mut app, &base);
    let saved = |a: &TimegrapherApp| a.bench.session.recorder.as_ref().unwrap().duration_s();
    let (heard_before, saved_before) = (app.heard_s(), saved(&app));
    let watch = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let blocks = watch.samples.chunks(960).count();
    for (k, c) in watch.samples.chunks(960).enumerate() {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: c.to_vec(),
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k as u64),
        }))
        .unwrap();
    }
    let (mut taken, deadline) = (0, Instant::now() + Duration::from_secs(60));
    while taken < blocks {
        taken += app.poll_for(Duration::from_millis(20));
        assert!(Instant::now() < deadline, "took {taken} of {blocks} blocks");
    }
    let (heard, kept) = (app.heard_s() - heard_before, saved(&app) - saved_before);
    assert!((heard - 20.0).abs() < 1e-6, "{heard} s of 20 s heard");
    assert!((kept - 20.0).abs() < 1e-6, "{kept} s of 20 s saved");
    app.stop_listening();
    let live = app.bench.recording.live.as_ref().unwrap();
    assert_eq!(
        live.read_as_file_to(),
        Some(live.duration_s()),
        "Stop reads it all"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// At a stop while the figures are read as a file, the Tick Tock Profile
/// shown is the one core cut from that read's beats, not live's own
/// (#3197), also when the sound ends seconds before the stop.
#[test]
fn a_stop_shows_the_profile_of_its_read() {
    let (mut app, base) = save_failure_fixture("stopped-profile");
    let tx = queued_capture(&mut app, &base);
    let watch = generate(
        &SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    // 8 s of quiet after the watch, as when Stop comes a while after it.
    let mut sound = watch.samples.clone();
    sound.resize(sound.len() + 8 * 48_000, 0.0);
    let blocks = sound.chunks(960).count();
    for (k, c) in sound.chunks(960).enumerate() {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: c.to_vec(),
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k as u64),
        }))
        .unwrap();
    }
    let (mut taken, deadline) = (0, Instant::now() + Duration::from_secs(60));
    while taken < blocks {
        taken += app.poll_for(Duration::from_millis(20));
        assert!(Instant::now() < deadline, "took {taken} of {blocks} blocks");
    }
    app.pause();
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(live.reads_as_file());
    let medians = |p: &[Option<timegrapher_core::profile::TickProfile>; 2]| {
        p.iter()
            .map(|s| s.as_ref().map(|s| s.median.clone()))
            .collect::<Vec<_>>()
    };
    let settled = medians(live.tick_profiles());
    assert!(
        settled.iter().all(Option::is_some),
        "no Profile at the stop"
    );
    // What the pane draws, at the strip's newest edge.
    let shown = app.profiles_at(app.strip_end_s()).profiles;
    assert_eq!(medians(&shown), settled, "not the stopped read's Profile");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

fn block(ms: u64) -> Event {
    Event::Audio(timegrapher_core::capture::Block {
        samples: vec![0.0; 960],
        at: std::time::UNIX_EPOCH + Duration::from_millis(ms),
    })
}

/// A run being read in the background when live's first chunk is read
/// again with the file's template (#1327) rests on the old template: it is
/// never shown, and the run is read again from live as it now is (#1825).
#[test]
fn a_run_read_before_the_takeover_is_never_shown_after_it() {
    let (mut app, base) = save_failure_fixture("takeover-bg");
    let tx = queued_capture(&mut app, &base);
    let ctx = super::tests::themed();
    let audio = generate(
        &SynthConfig {
            duration_s: 80.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let mut planted = None;
    for (k, c) in audio.samples.chunks(480).enumerate() {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: c.to_vec(),
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 10 * k as u64),
        }))
        .unwrap();
        if k % 50 == 49 {
            app.poll();
            let live = app.bench.recording.live.as_ref().unwrap();
            if planted.is_none() && live.duration_s() > 20.0 && live.template_switch_s().is_none() {
                // A new Average Over, its run read on the old template.
                let stale = TrendPoint::of(0.123, &live.reading_at(20.0, 1.0));
                app.bench.take.average_s *= 2.0;
                let key = app.trend_now();
                let job = take_reads::Job::start(key, &ctx, move || (vec![stale], 0.0));
                app.bench.results.bg.trend = Some(job);
                planted = Some(stale);
            }
        }
    }
    for _ in 0..1000 {
        app.poll();
        if app.bench.recording.live.as_ref().unwrap().duration_s() >= 79.9 {
            break;
        }
    }
    let stale = planted.expect("taken over before a run was asked for");
    assert!(
        app.bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .template_switch_s()
            .is_some(),
        "not taken over"
    );
    // The clock's first measurements move the take's footing early in a
    // capture, which would drop the job by itself; on a long take nothing
    // else changes, so the job keeps the footing the app has now.
    let now = app.trend_now();
    if let Some(job) = app.bench.results.bg.trend.as_mut() {
        job.key = now;
    }
    let start = Instant::now();
    app.refresh_trend_shown(&ctx);
    while app.bench.results.bg.trend.is_some() {
        assert!(start.elapsed() < Duration::from_secs(60), "never read");
        std::thread::sleep(Duration::from_millis(10));
        app.refresh_trend_shown(&ctx);
    }
    assert!(
        !app.bench.results.trend.contains(&stale),
        "the old template's run shown"
    );
    assert!(!app.bench.results.trend.is_empty());
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Live's first chunk read again with the file's template takes over
/// about a minute in (#1327): the readings carry on with an amplitude, the
/// charts' points are read again with none past the newest, and the strip's
/// anchor moves with the beats by under a millisecond, so the view stays.
#[test]
fn listening_carries_on_when_the_first_chunk_read_again_takes_over() {
    let (mut app, base) = save_failure_fixture("takeover");
    let tx = queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 80.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut before = None;
    for (k, c) in audio.samples.chunks(480).enumerate() {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: c.to_vec(),
            at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 10 * k as u64),
        }))
        .unwrap();
        if k % 50 == 49 {
            let live = app.bench.recording.live.as_ref().unwrap();
            if live.template_switch_s().is_none() {
                before = app
                    .bench
                    .recording
                    .anchor
                    .map(|a| (a, live.beats().to_vec()));
            }
            app.poll();
        }
    }
    // Each poll takes in what a frame's time allows: all of it, in time.
    for _ in 0..1000 {
        app.poll();
        if app.bench.recording.live.as_ref().unwrap().duration_s() >= 79.9 {
            break;
        }
    }
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(live.template_switch_s().is_some(), "not taken over");
    assert!(app.reading().and_then(|r| r.amplitude_deg).is_some());
    assert!(app.bench.results.trend.windows(2).all(|w| w[0].t < w[1].t));
    // A beat 30 s in stands where it stood on the strip, within the
    // scatter of a beat's time between two templates.
    let (a0, beats0) = before.expect("an anchor before the takeover");
    let a1 = app.bench.recording.anchor.expect("an anchor after");
    let period = 3600.0 / live.bph().unwrap() as f64;
    let lead = |a: &timegrapher_core::timing::Anchor, beats: &[timegrapher_core::beats::Beat]| {
        let b = beats
            .iter()
            .min_by(|x, y| (x.time - 30.0).abs().total_cmp(&(y.time - 30.0).abs()));
        let b = b.unwrap();
        b.time - a.time - (b.index - a.index) as f64 * period
    };
    let moved = lead(&a1, live.beats()) - lead(&a0, &beats0);
    assert!(moved.abs() < 2e-4, "{moved}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// While listening, the Scope reads a moment further back than the
/// engine holds from the take being recorded, at the take's own time
/// across a break: the sound kept leaves the break's gap out. It once
/// said "No sound kept" for anything but the last few seconds, though
/// the take held it.
#[test]
fn the_scope_reads_the_take_being_recorded_across_a_break() {
    let (mut app, base, tx, resumed) = numbered_after_a_break("scope-heard");
    // Block 250 by the take's time, which runs on across the gap.
    let lo = resumed + 0.02 * 250.0 + 0.005;
    let (a, b, sp) = scope_read(&mut app, lo, lo + 0.01).expect("a job to read the take");
    assert!(a <= lo && b >= lo + 0.01);
    assert!((block_at(&sp, lo) - 0.25).abs() < 2e-3, "at {lo}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// No sound is read for a stretch across a break, or within the break
/// itself: the sound either side isn't one stretch, and the break holds
/// none. Near a break, the seconds read either side stop at it, so what
/// is kept for later looks never holds sound from before it at the
/// wrong time.
#[test]
fn the_scope_reads_nothing_across_a_break_and_stops_its_margin_there() {
    let (mut app, base, tx, resumed) = numbered_after_a_break("scope-break");
    let paused = resumed - 1.0;
    // Across the break: from before it to after it.
    assert!(scope_read(&mut app, paused - 0.3, resumed + 0.3).is_none());
    // Within the break: the second the input stalled.
    assert!(scope_read(&mut app, paused + 0.3, paused + 0.4).is_none());
    // Half a second after it: read, but not from before the break.
    let lo = resumed + 0.02 * 25.0 + 0.005;
    let (a, b, sp) = scope_read(&mut app, lo, lo + 0.01).expect("read after the break");
    assert!(
        a >= resumed - 1e-9,
        "read from {a}, before the break at {resumed}"
    );
    assert!(b >= lo + 0.01);
    assert!((block_at(&sp, lo) - 0.025).abs() < 2e-3, "at {lo}");
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A take listened to as [`listened`], a second's stall (a break), then
/// 10 s whose blocks each carry their number over 1000: the app, its
/// folder, the input's queue and the take's time it carried on at.
fn numbered_after_a_break(name: &str) -> (TimegrapherApp, PathBuf, Sender<Event>, f64) {
    let (mut app, base, tx, heard) = listened(name);
    let woke = 2000 + 20 * 49 + 1000;
    for k in 0..500u64 {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: vec![k as f32 / 1000.0; 960],
            at: std::time::UNIX_EPOCH + Duration::from_millis(woke + 20 * k),
        }))
        .unwrap();
    }
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert_eq!(
        app.bench.session.recorder.as_ref().unwrap().breaks().len(),
        1
    );
    assert!(app.bench.session.mic());
    (app, base, tx, heard + 1.0)
}

/// What the Scope reads for `lo` to `hi` while listening: the stretch
/// read and its sound, or none when it reads nothing.
fn scope_read(app: &mut TimegrapherApp, lo: f64, hi: f64) -> Option<(f64, f64, crate::span::Span)> {
    app.bench.results.scope_job = None;
    if !app.start_scope_job(lo, hi) {
        return None;
    }
    let read = app
        .bench
        .results
        .scope_job
        .take()?
        .recv_timeout(Duration::from_secs(30))
        .unwrap();
    Some((read.from, read.to, read.got.unwrap()))
}

/// The numbered block's value in `sp` at the take's time `t`.
fn block_at(sp: &crate::span::Span, t: f64) -> f32 {
    sp.mono[((t - sp.t0) * sp.rate).round() as usize]
}

/// An input refused as faster than real time stops listening, and the
/// refusal stays on show: a take too short to read whole after the stop
/// goes to the log, never over why listening stopped (#2379).
#[test]
fn a_fast_input_refusal_stays_on_show_after_the_stop_read() {
    let (mut app, base) = save_failure_fixture("fast-input");
    let tx = queued_capture(&mut app, &base);
    for k in 0..100u64 {
        tx.send(block(2000 + 20 * k)).unwrap();
    }
    tx.send(Event::Error(capture::FAST_TEXT.into())).unwrap();
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    assert!(app.bench.recording.capture.is_none(), "listening stopped");
    if app.stop_read_waits().is_some() {
        app.break_stop_read();
    }
    app.poll_stop_read();
    let message = app.message.clone();
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
    let (m, is_error) = message.expect("a message is on show");
    assert!(is_error);
    assert!(
        m.starts_with("Input stopped. This input sends sound faster than real time"),
        "{m}"
    );
}

/// At Stop the charts' run is read again from the engine just settled
/// (#2210, Norm's ruling A1-A5): sound queued faster than it is read as a
/// file, as an app catching up or the blocks a pause takes in, leaves the
/// points pushed while listening far short of the sound heard. After Stop
/// the run is core's own run of the settled engine, point for point, and
/// reaches the end of the sound with every figure the cards have.
#[test]
fn stop_reads_the_charts_run_again_to_the_end_of_the_sound() {
    let (mut app, base) = save_failure_fixture("stop-run-again");
    let tx = queued_capture(&mut app, &base);
    let ctx = super::tests::themed();
    let watch = generate(
        &SynthConfig {
            duration_s: 40.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let send = |from: usize, to: usize| {
        for (k, c) in watch.samples.chunks(960).enumerate().take(to).skip(from) {
            tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples: c.to_vec(),
                at: std::time::UNIX_EPOCH + Duration::from_millis(2000 + 20 * k as u64),
            }))
            .unwrap();
        }
    };
    // Each frame reads the run while listening, as the window does, so it
    // is on what the take rests on (#1825)...
    let read_run = |app: &mut TimegrapherApp| {
        let start = Instant::now();
        app.refresh_trend_shown(&ctx);
        while app.bench.results.bg.trend.is_some() || !app.trend_current() {
            assert!(start.elapsed() < Duration::from_secs(120), "never read");
            std::thread::sleep(Duration::from_millis(10));
            app.refresh_trend_shown(&ctx);
        }
    };
    // ...over 10 s heard in its own time, its figures read as a file to
    // the end of it. A pass shows the newest read's figures at that read's
    // end; with none landed yet, as when the read's thread waits on a busy
    // computer, it shows live's own at the sound's end, so the points
    // pushed in the pause below would reach the end (#3094).
    send(0, 500);
    while app.poll_for(Duration::from_secs(60)) > 0 {}
    let start = Instant::now();
    let live = app.bench.recording.live.as_mut().unwrap();
    while live.read_as_file_to() < Some(live.duration_s()) {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "never read as a file"
        );
        std::thread::sleep(Duration::from_millis(10));
        live.push(&[]);
    }
    read_run(&mut app);
    // ...then 30 s more queued and taken in at the pause, far faster than
    // it is read as a file.
    send(500, usize::MAX);
    // A run being read on the engine before it settles, as a frame just
    // before the Stop may have started: it must not be the run kept.
    let old_run = app.bench.results.trend.clone();
    let key = app.trend_now();
    app.bench.results.bg.trend = Some(take_reads::Job::start(key, &ctx, move || (old_run, 0.0)));
    app.pause();
    let pushed = app.bench.results.trend.last().map_or(0.0, |p| p.t);
    read_run(&mut app);
    let live = app.bench.recording.live.as_ref().unwrap();
    let (heard, average_s) = (live.duration_s(), app.bench.take.average_s);
    // The case: the points pushed while listening fell far short.
    assert!(
        heard - pushed > 10.0,
        "pushed to {pushed:.1} s of {heard:.1} s"
    );
    let mut settled = live.trend(average_s);
    settled.retain(|p| app.bench.session.replay_reading_allowed(p.t));
    let run = &app.bench.results.trend;
    assert_eq!(run, &settled, "the settled engine's run, point for point");
    let last = run.last().expect("a run");
    let end = *timegrapher_core::live::trend_times(heard).last().unwrap();
    assert_eq!(
        last.t, end,
        "the run ends at {:.1} s, the last step of {heard:.1} s heard is {end:.1} s",
        last.t
    );
    for (figure, v) in [
        ("rate", last.rate_s_per_day),
        ("amplitude", last.amplitude_deg),
        ("Tick's amplitude", last.amplitude_even_deg),
        ("Tock's amplitude", last.amplitude_odd_deg),
        ("beat error", last.beat_error_unlock_ms),
        ("drop beat error", last.beat_error_ms),
    ] {
        assert!(v.is_some(), "{figure} at the end");
    }
    drop(app);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}
