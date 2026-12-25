//! Quitting while Set Up or Find Pairs moves a stand (#3587): it stops
//! where it is and its torque is off before the app goes. Each on core's
//! own simulated controller, slowed so it is part way, in a process of
//! its own so its variables reach no other test.

use super::*;
use crate::app::stand_find::{find_stand_with, Finds, Mic};
use crate::app::stand_row::tests::sim_stand;
use crate::app::tests::quiet_input;
use timegrapher_core::stand::bench;

/// Whether this process is test `name`'s own, its settings in a folder of
/// its own; when it isn't, run one and check that it passed.
fn in_its_own_process(name: &str) -> bool {
    const MARKER: &str = "TIMEGRAPHER_STAND_QUIT_TEST_CHILD";
    if std::env::var_os(MARKER).is_some() {
        return true;
    }
    let root = std::env::temp_dir().join(format!("tg-app-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let path = format!("{}::{name}", module_path!().split_once("::").unwrap().1);
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &path, "--nocapture"])
        .env(MARKER, "1")
        .env("TIMEGRAPHER_CONFIG_DIR", &root)
        .env("OTG_SIM_STAND", "1")
        .env("OTG_STAND_NO_USB", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    let err = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}\n{err}");
    assert!(said.contains("1 passed"), "{said}");
    std::fs::remove_dir_all(root).unwrap();
    false
}

/// An app whose station has stand 1, its servos slow.
fn slow_stand() -> TimegrapherApp {
    bench::sim_slow(1, 1);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations[0].stand = Some(sim_stand(1));
    app
}

/// Wait for a move to be under way, `poll` following it as the window
/// does. Find Pairs listens to the quiet for 4.5 s first.
fn moving(app: &mut TimegrapherApp, mut poll: impl FnMut(&mut TimegrapherApp)) {
    let asked = Instant::now();
    while !bench::sim_torque_on(1) {
        assert!(asked.elapsed() < Duration::from_secs(20), "nothing moved");
        poll(app);
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Quit: the torque is off once the app has.
fn quit(mut app: TimegrapherApp) {
    let asked = Instant::now();
    eframe::App::on_exit(&mut app, None);
    assert!(
        !bench::sim_torque_on(1),
        "it still moves after the app has quit"
    );
    assert!(asked.elapsed() < QUIT_WAIT, "it waited out its limit");
}

#[test]
fn quitting_in_set_up_lets_the_stand_go_first() {
    if !in_its_own_process("quitting_in_set_up_lets_the_stand_go_first") {
        return;
    }
    let mut app = slow_stand();
    app.open_set_up(&egui::Context::default(), 0, false);
    moving(&mut app, |app| app.stands.setup.as_mut().unwrap().poll());
    quit(app);
}

#[test]
fn quitting_just_after_set_up_closed_lets_the_stand_go_first() {
    if !in_its_own_process("quitting_just_after_set_up_closed_lets_the_stand_go_first") {
        return;
    }
    let mut app = slow_stand();
    app.open_set_up(&egui::Context::default(), 0, false);
    moving(&mut app, |app| app.stands.setup.as_mut().unwrap().poll());
    app.stands.setup = None;
    quit(app);
}

#[test]
fn quitting_in_find_pairs_lets_the_stand_go_first() {
    if !in_its_own_process("quitting_in_find_pairs_lets_the_stand_go_first") {
        return;
    }
    let mut app = slow_stand();
    app.stands.find = Finds::stoppable(|id, mics, peaks, stop| {
        find_stand_with(id, mics, peaks, stop, |_| {
            // One that failed counts as heard, so the stand moves.
            let base = std::env::var_os("TIMEGRAPHER_CONFIG_DIR").unwrap();
            let (capture, tx) = quiet_input(std::path::Path::new(&base));
            tx.send(capture::Event::Glitch).unwrap();
            Ok(capture)
        })
    });
    app.find_microphones(vec![sim_stand(1)], vec![(Mic::Station(0), "mic".into())]);
    moving(&mut app, |_| ());
    quit(app);
}

/// A stand that doesn't answer keeps the app from closing no longer than
/// the limit.
#[test]
fn a_stand_that_never_lets_go_is_waited_for_no_longer_than_the_limit() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let (began, begun) = std::sync::mpsc::channel();
    let ends = std::sync::Mutex::new((began, wait));
    app.stands.find = Finds::stoppable(move |_, _, _, _| {
        let (began, wait) = &*ends.lock().unwrap();
        began.send(()).unwrap();
        let _ = wait.recv();
        Err(timegrapher_core::stand::find_run::FindFault::Listen {
            input: 0,
            detail: String::new(),
        })
    });
    app.find_microphones(vec![sim_stand(1)], vec![(Mic::Station(0), "mic".into())]);
    begun.recv().unwrap();
    let ending = app.stop_stands_to_quit();
    let limit = Duration::from_millis(50);
    let asked = Instant::now();
    TimegrapherApp::wait_for_stands(&ending, limit);
    assert!(asked.elapsed() > limit, "it was waited for");
    assert!(
        ending.iter().any(|f| f.strong_count() > 0),
        "it holds still"
    );
    done.send(()).unwrap();
}

/// Shane 11's #3655: a stand unplugged part way through a turn and plugged
/// in again still turns, with nothing in the app driving it. Quitting takes
/// its torque off.
#[test]
fn quitting_lets_go_of_a_stand_nothing_drives() {
    if !in_its_own_process("quitting_lets_go_of_a_stand_nothing_drives") {
        return;
    }
    let app = slow_stand();
    bench::sim_left_turning(1);
    assert!(bench::sim_torque_on(1));
    quit(app);
}

/// Until simulated stand 1's torque is off, `app` drawing on.
fn lets_go(app: &mut TimegrapherApp, case: &str) {
    let asked = Instant::now();
    while bench::sim_torque_on(1) {
        assert!(
            asked.elapsed() < Duration::from_secs(5),
            "{case}: its motor on"
        );
        app.e_stop_follow();
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The same stand at Esc (#3655): held means its torque is off, whatever
/// station's Set Up is open, and one that didn't hear is asked again.
#[test]
fn esc_lets_go_of_a_stand_nothing_drives() {
    if !in_its_own_process("esc_lets_go_of_a_stand_nothing_drives") {
        return;
    }
    let mut app = slow_stand();
    app.stations.push(crate::settings::Station::named(2));
    app.stations[1].stand = Some(sim_stand(2));
    for set_up in [None, Some(0), Some(1)] {
        if let Some(i) = set_up {
            // Opened, Set Up lets its own stand go, and moves nothing.
            bench::sim_left_turning(1);
            app.open_set_up(&egui::Context::default(), i, true);
            if i == 0 {
                lets_go(&mut app, "Set Up opening");
            }
        }
        // No look that it turns: the app's last word to let go may still be
        // on its way (#3928).
        bench::sim_left_turning(1);
        tests::press_esc(&mut app);
        lets_go(&mut app, &format!("Set Up on {set_up:?}"));
        app.stands.setup = None;
    }
    // Set Up closed, it is read back; the last read failed.
    let read = |app: &TimegrapherApp| {
        matches!(
            app.e_stop.as_ref().unwrap().rows[0].read,
            Some(Read::Done(_))
        )
    };
    app.e_stop_follow();
    while !read(&app) {
        app.e_stop_follow();
    }
    app.e_stop.as_mut().unwrap().rows[0].read = Some(Read::Done(Err("no answer".into())));
    app.e_stop.as_mut().unwrap().listed = None;
    bench::sim_left_turning(1);
    app.e_stop_follow();
    lets_go(&mut app, "not heard");
}

/// Set Up lets go of such a stand as it opens it, before anything asks it
/// to move (#3655).
#[test]
fn set_up_opens_a_stand_nothing_drives_let_go() {
    if !in_its_own_process("set_up_opens_a_stand_nothing_drives_let_go") {
        return;
    }
    let mut app = slow_stand();
    bench::sim_left_turning(1);
    app.open_set_up(&egui::Context::default(), 0, true);
    lets_go(&mut app, "Set Up opened");
}

/// Knocked past its encoder's seam between two tests (#3659), a stand is
/// asked about as the next one opens it, before anything tries to turn it.
#[test]
fn a_stand_knocked_past_its_seam_is_asked_about_as_it_opens() {
    if !in_its_own_process("a_stand_knocked_past_its_seam_is_asked_about_as_it_opens") {
        return;
    }
    let servo = |id: u8| {
        format!(r#"{{"bus_id":{id},"direction":"forward","zero":2048,"limits_deg":[-175,175]}}"#)
    };
    let kept = format!(
        r#"{{"schema":"timegrapher.stands/1","stands":[{{"controller":{{"sim":1}},"rotation":{},"tilt":{}}}]}}"#,
        servo(2),
        servo(1)
    );
    let folder = std::env::var_os("TIMEGRAPHER_CONFIG_DIR").unwrap();
    std::fs::write(std::path::Path::new(&folder).join("stands.json"), kept).unwrap();
    let open = || Turner::open(&sim_stand(1), Arc::default(), Default::default()).unwrap();
    bench::sim_turn_by_hand(1, 3900);
    open().confirm();
    assert!(open().confirmed());
    bench::sim_turn_by_hand(1, 100);
    assert!(!open().confirmed());
}
