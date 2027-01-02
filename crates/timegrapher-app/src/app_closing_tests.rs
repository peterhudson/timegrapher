//! The window closed while something is still being written (#4660).

use super::listen_tests::{hold_save, listening, recording_into_its_take, silence};
use super::reserve_tests::press_on;
use super::tests::{painted_text, screen, themed};
use super::*;
use egui::ViewportCommand::{CancelClose, Close};
use std::sync::mpsc::{channel, Sender};

/// One frame of the window, its close asked for or not.
fn frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    close: bool,
    events: Vec<egui::Event>,
) -> (Vec<egui::ViewportCommand>, egui::FullOutput) {
    let mut input = egui::RawInput { events, ..screen() };
    if close {
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.events.push(egui::ViewportEvent::Close);
    }
    let mut eframe = eframe::Frame::_new_kittest();
    let out = ctx.run(input, |ctx| eframe::App::update(app, ctx, &mut eframe));
    let told = out.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .clone();
    (told, out)
}

/// The window's × clicked once: it stays open. The frame then drawn.
pub(super) fn close_waits(app: &mut TimegrapherApp, ctx: &egui::Context) -> egui::FullOutput {
    let (told, _) = frame(app, ctx, true, Vec::new());
    assert!(told.contains(&CancelClose) && !told.contains(&Close));
    // A sheet's first frame only measures it.
    let mut last = None;
    for _ in 0..3 {
        let (told, out) = frame(app, ctx, false, Vec::new());
        assert!(!told.contains(&Close), "closed while it is written");
        last = Some(out);
    }
    last.unwrap()
}

/// The window goes on by itself: whether it closes, or stays open for 20
/// frames after what it waited for is written, and the last frame drawn.
pub(super) fn goes_on(app: &mut TimegrapherApp, ctx: &egui::Context) -> (bool, egui::FullOutput) {
    let until = Instant::now() + Duration::from_secs(60);
    let mut after = 0;
    loop {
        let (told, out) = frame(app, ctx, false, Vec::new());
        // The listening thread tends the tabs not on show.
        for i in 0..app.bench_count() {
            app.pump_bench(i);
        }
        if told.contains(&Close) {
            let (told, out) = frame(app, ctx, true, Vec::new());
            if !told.contains(&CancelClose) {
                return (true, out);
            }
        }
        after += usize::from(app.written().is_none());
        if after > 20 {
            return (false, out);
        }
        assert!(Instant::now() < until, "still written");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A take stopped, `more_s` of it still being saved until the sender sends,
/// with another tab on show if `hidden`.
fn stopped_and_saving(
    name: &str,
    more_s: u64,
    hidden: bool,
) -> (TimegrapherApp, PathBuf, PathBuf, Sender<()>) {
    let (mut app, base, take, _tx) = recording_into_its_take(name, |_| {});
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(more_s, 3)).unwrap();
    app.stop_listening();
    let go = hold_save(&mut app);
    if hidden {
        app.add_station();
        assert_eq!(app.add_bench(1), Some(1));
        app.show_bench(1);
    }
    (app, base, take, go)
}

/// One click on × while a stopped take is saved, on the tab on show or on
/// another, is enough, over New Session's wait for the save too: the window
/// says so with a bar of the save's own bytes, and closes by itself once the
/// take is saved, not before.
#[test]
fn a_close_during_a_save_waits_for_it_then_closes_by_itself() {
    // The last seconds of a take on another tab are waited for too, though
    // nothing asks about them.
    for (hidden, more_s) in [(false, 12), (true, 12), (true, 2)] {
        let name = format!("close-saving-{hidden}-{more_s}");
        let (mut app, base, take, go) = stopped_and_saving(&name, more_s, hidden);
        // All of it copied, but the save not yet over.
        let until = Instant::now() + Duration::from_secs(30);
        let so_far = |a: &mut TimegrapherApp| a.bench.keeping.save_so_far().unwrap();
        while app
            .with_bench(0, so_far)
            .is_none_or(|(done, all)| done < all || all == 0)
        {
            assert!(Instant::now() < until, "the save's bytes are counted");
            std::thread::sleep(Duration::from_millis(2));
        }
        if !hidden {
            app.confirm = Some(Confirm::NewSession);
        }
        let ctx = themed();
        let said = painted_text(&close_waits(&mut app, &ctx));
        assert_eq!(app.confirm, None, "{hidden}");
        for words in [
            "Saving…",
            "Checking…",
            "Open Timegrapher closes once the take is saved.",
            "Stay Open",
        ] {
            assert!(said.contains(words), "{hidden}: {words} in {said}");
        }
        go.send(()).unwrap();
        assert!(goes_on(&mut app, &ctx).0, "{hidden}: closes");
        let saves = |a: &mut TimegrapherApp| (a.bench.keeping.saving.is_some(), a.unsaved_s());
        assert_eq!(app.with_bench(0, saves), Some((false, 0.0)));
        let sound = timegrapher_core::audio::load(&take).unwrap();
        assert_eq!(
            sound.samples.len(),
            (3 + more_s as usize) * 48000,
            "{hidden}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// × on a take still recording stops it, and the same window shows while
/// its end is saved.
#[test]
fn a_close_on_a_recording_take_shows_the_save_of_its_end() {
    let (mut app, base, _, _tx) = recording_into_its_take("close-recording", |_| {});
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(12, 3)).unwrap();
    app.stream_tick();
    let go = hold_save(&mut app);
    let ctx = themed();
    let said = painted_text(&close_waits(&mut app, &ctx));
    assert!(!app.running(), "stopped");
    assert!(said.contains("closes once the take is saved"), "{said}");
    go.send(()).unwrap();
    assert!(goes_on(&mut app, &ctx).0, "closes");
    assert_eq!(app.unsaved_s(), 0.0);
    let _ = std::fs::remove_dir_all(&base);
}

/// Stay Open calls off the close, not the save. The next × closes.
#[test]
fn stay_open_calls_off_the_close_and_not_the_save() {
    for hidden in [false, true] {
        let name = format!("stay-open-{hidden}");
        let (mut app, base, _, go) = stopped_and_saving(&name, 12, hidden);
        let ctx = themed();
        let out = close_waits(&mut app, &ctx);
        frame(&mut app, &ctx, false, press_on(&out, "Stay Open"));
        assert!(app.written().is_some(), "{hidden}: still saving");
        go.send(()).unwrap();
        let (closes, out) = goes_on(&mut app, &ctx);
        assert!(!closes, "{hidden}: stays open");
        assert!(!painted_text(&out).contains("Stay Open"));
        assert_eq!(app.with_bench(0, |a| a.unsaved_s()), Some(0.0));
        let (told, _) = frame(&mut app, &ctx, true, Vec::new());
        assert!(!told.contains(&CancelClose), "{hidden}: closes");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The save being written ends in a failure, its sound written nowhere the
/// app knows of.
fn save_fails(a: &mut TimegrapherApp) {
    let s = a.bench.keeping.saving.as_mut().unwrap();
    let ended = std::thread::spawn(|| Err(std::io::Error::other("held")));
    let write = std::mem::replace(&mut s.thread, ended);
    s.thread = std::thread::spawn(move || {
        let _ = write.join();
        Err(std::io::Error::other(
            "No space left on device (os error 28)",
        ))
    });
}

/// A save that fails keeps the app open: Quit's question gives the reason
/// first, and its Save tries again. Then it closes.
#[test]
fn a_save_that_fails_keeps_the_app_open_and_says_why() {
    for hidden in [false, true] {
        let name = format!("close-fails-{hidden}");
        let (mut app, base, _, go) = stopped_and_saving(&name, 12, hidden);
        app.with_bench(0, save_fails);
        let ctx = themed();
        close_waits(&mut app, &ctx);
        go.send(()).unwrap();
        let (closes, out) = goes_on(&mut app, &ctx);
        assert!(!closes && !app.may_close, "{hidden}: stays open");
        let said = painted_text(&out).replace('\n', " ");
        let why = "The save failed: No space left on device. This session's 0:15 of sound";
        assert!(said.contains("Quit without saving?"), "{hidden}: {said}");
        assert!(said.contains(why), "{hidden}: {said}");
        frame(&mut app, &ctx, false, press_on(&out, "Save…"));
        assert!(goes_on(&mut app, &ctx).0, "{hidden}: saved, it closes");
        assert_eq!(app.unsaved_s(), 0.0);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Quick Listen, let go without a question otherwise, is asked about once
/// a save of it failed: it was to be kept. The next one isn't.
#[test]
fn a_quick_listen_whose_save_fails_is_asked_about() {
    let (mut app, base, _capture) = listening("close-quick-fails");
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&silence(12, 3)).unwrap();
    app.stop_listening();
    assert!(app.quick_unsaved() && !app.quit_loses());
    app.save_again();
    let go = hold_save(&mut app);
    save_fails(&mut app);
    let ctx = themed();
    close_waits(&mut app, &ctx);
    go.send(()).unwrap();
    let (closes, out) = goes_on(&mut app, &ctx);
    assert!(!closes, "stays open");
    let said = painted_text(&out).replace('\n', " ");
    let why = "The save failed: No space left on device. This Quick Listen's 0:15 of sound";
    assert!(said.contains(why), "{said}");
    app.question_off();
    app.reset_session(48000, String::new());
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("next"), info).unwrap();
    r.write(&silence(12, 60)).unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.recording.quick_listen = true;
    assert!(app.quick_unsaved() && app.unsaved_s() > 5.0);
    assert!(!app.quit_loses(), "the failure was the take's before");
    let _ = std::fs::remove_dir_all(&base);
}

/// An unsaved Quick Listen longer than 5 min is asked about before
/// listening again or quitting throws it away, and one of 5 min isn't
/// (#4788). A quit that can't ask keeps it for the next start.
#[test]
fn a_quick_listen_over_five_minutes_is_asked_about() {
    for (more_s, asks) in [(297, false), (298, true)] {
        let (mut app, base, _capture) = listening(&format!("close-quick-long-{more_s}"));
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(more_s, 3)).unwrap();
        let dir = r.dir().to_path_buf();
        assert_eq!(app.quit_loses(), asks, "listening, {more_s}");
        app.stop_listening();
        assert!((app.unsaved_s() - 3.0 - more_s as f64).abs() < 1e-6);
        assert_eq!(app.quit_loses(), asks, "{more_s}");
        assert_eq!(app.exit_keeps(false), asks, "{more_s}");
        assert_eq!(app.quick_listen_ready(false), !asks, "{more_s}");
        assert_eq!(app.confirm == Some(Confirm::QuickListen), asks, "{more_s}");
        assert_eq!(dir.exists(), asks, "{more_s}");
        if asks {
            let (_, said) = app.confirm_says(&Confirm::QuickListen, None, false, false);
            assert!(said.contains("This Quick Listen's 5:01 of sound"), "{said}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Quick Listen still listening on show, under 5 min as Quit asks nothing
/// of it and over by the time the quit goes on, held by the question about
/// a note, is kept for the next start (#4788).
#[test]
fn a_quick_listen_grown_while_a_quit_waited_is_kept() {
    for (more_s, kept) in [(1, false), (60, true)] {
        let (mut app, base, _capture) = listening(&format!("close-quick-grew-{more_s}"));
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(287, 3)).unwrap();
        assert!(!app.quit_loses(), "4:50 isn't asked about");
        // As Quit Without Saving answers the question about the note.
        app.may_close = true;
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(more_s, 290)).unwrap();
        let dir = r.dir().to_path_buf();
        eframe::App::on_exit(&mut app, None);
        assert_eq!(dir.exists(), kept, "{more_s}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A quit that can't ask (the Mac's Dock, a logout) keeps a Quick Listen
/// whose save failed, before it or during it, for the next start to offer
/// back (#4749). One nobody tried to save goes, as ever.
#[test]
fn a_quit_that_cannot_ask_keeps_a_quick_listen_whose_save_failed() {
    for (name, tried, before) in [
        ("before", true, true),
        ("during", true, false),
        ("untried", false, false),
    ] {
        let (mut app, base, _capture) = listening(&format!("dock-quick-{name}"));
        let r = app.bench.session.recorder.as_mut().unwrap();
        r.write(&silence(12, 3)).unwrap();
        let dir = r.dir().to_path_buf();
        app.stop_listening();
        if tried {
            app.save_again();
            save_fails(&mut app);
        }
        if before {
            app.wait_for_save();
        }
        let said = app.close_bench_text();
        eframe::App::on_exit(&mut app, None);
        let kept = kept_sounds(&base.join("unsaved"));
        let kept: Vec<_> = (kept.iter()).map(|k| (&k.dir, k.duration_s)).collect();
        match tried {
            true => assert_eq!(kept, [(&dir, Some(15.0))], "{name}"),
            false => assert!(kept.is_empty() && !dir.exists(), "{name}: {kept:?}"),
        }
        // Remove Station's question says the same.
        assert_eq!(said.contains("offered again"), before, "{name}: {said}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The same while the Watches folder is moved. Where the move fails, the
/// app stays open and says why, and what was answered to an earlier × ("Don't
/// Save") holds no longer: sound recorded since is asked about.
#[test]
fn a_close_waits_for_a_move_of_the_watches_folder() {
    for fails in [false, true] {
        let name = format!("close-moving-{fails}");
        let (mut app, base, _, _tx) = recording_into_its_take(&name, |_| {});
        app.stop_listening();
        app.wait_for_save();
        let (tx, rx) = channel();
        app.library_moving = Some((base.join("moved"), rx));
        app.may_close = true;
        let ctx = themed();
        let said = painted_text(&close_waits(&mut app, &ctx));
        assert!(said.contains("Moving Your Watches…"), "{said}");
        assert!(said.contains("closes once they are moved"), "{said}");
        let ended = match fails {
            true => Err("the disk is full".to_string()),
            false => Ok(None),
        };
        tx.send(ended).unwrap();
        assert_eq!(goes_on(&mut app, &ctx).0, !fails);
        assert_eq!(app.may_close, !fails);
        let said = app.message.clone().unwrap().0;
        assert_eq!(said.contains("the disk is full"), fails, "{said}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
