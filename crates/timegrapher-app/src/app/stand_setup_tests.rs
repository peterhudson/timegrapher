//! Set Up in three pictures (#3219), with the test standing in for its
//! stand's thread: the stand opens and Which Motor moves each servo in
//! turn, again every few seconds; each picture tapped gives its servo's
//! role and direction, the second servo offered only the role left; a
//! stand on a set-up stand's bus IDs copies its motors; Match's handles
//! and arrow keys jog, held until let go, and Space or the E-STOP (Esc)
//! stops a moving stand, Set Up staying open; It Looks Like This runs Try
//! It's three moves, then Yes finishes and No goes back to Which Motor;
//! and Set Up is one stand at a time, fills the window at every width,
//! and lets its stand go when Settings closes.

use super::*;
use crate::app::tests::{screen, themed};

/// Set Up whose stand opened with servos on bus IDs 1 and 2, the test
/// holding the thread's ends.
fn opened() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = StandSetup::new("Station 1".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    (s, asked, answer)
}

/// The asks sent so far.
fn asks(asked: &Receiver<Ask>) -> Vec<Ask> {
    asked.try_iter().collect()
}

/// The thread finished what was asked.
fn done(s: &mut StandSetup, answer: &Sender<Answer>) {
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
}

/// Which Motor's move of the servo shown, its counts gone `way`.
fn shown(s: &mut StandSetup, answer: &Sender<Answer>, way: i32) {
    answer.send(Answer::Shown(Ok(way))).unwrap();
    s.poll();
}

/// Set Up past Which Motor, at Match, with nothing running.
fn at_match() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = opened();
    shown(&mut s, &answer, 1);
    s.picked(0, Saw::ClampToward);
    shown(&mut s, &answer, 1);
    s.picked(1, Saw::Clockwise);
    done(&mut s, &answer);
    asks(&asked);
    // Core turns a stand whose position is known to 6 Down first (#3357).
    done(&mut s, &answer);
    assert_eq!((s.step, s.busy), (Step::Match, None));
    (s, asked, answer)
}

#[test]
fn which_motor_moves_the_first_servo_once_the_stand_opens() {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    assert_eq!(s.busy, Some(Busy::Opening));
    assert!(
        asks(&asked).is_empty(),
        "nothing moves before the stand opens"
    );
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    assert_eq!(
        (s.step, s.busy),
        (Step::WhichMotor(0), Some(Busy::Showing(1)))
    );
}

/// Opened because the person said the stand doesn't match its drawing
/// (plan #3198 step 3): Set Up goes straight to Match, and Which Motor
/// moves nothing.
#[test]
fn set_up_again_after_a_no_starts_at_match() {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    s.rematch = true;
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Match, None));
    assert!(asks(&asked).is_empty(), "nothing moves");
}

#[test]
fn a_stand_that_wont_open_says_why_and_moves_nothing() {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    answer
        .send(Answer::Opened(Err("no such port".into())))
        .unwrap();
    s.poll();
    assert!(asks(&asked).is_empty());
    assert_eq!(
        s.fault.as_deref(),
        Some("Couldn't open the stand: no such port.")
    );
}

/// Hugh 189 on #3219: each picture tapped gives its servo's role and,
/// with the way its counts went, its direction; the second servo is
/// offered only the two pictures of the role left.
#[test]
fn each_picture_gives_its_servos_role_and_direction_then_match() {
    let (mut s, asked, answer) = opened();
    asks(&asked);
    assert_eq!(s.offered(0), Saw::ALL.to_vec(), "all four first");
    s.picked(0, Saw::ClampAway);
    assert!(
        asks(&asked).is_empty(),
        "a picture waits for its servo's move"
    );
    shown(&mut s, &answer, 1);
    s.picked(0, Saw::ClampAway);
    assert_eq!(asks(&asked), vec![Ask::Show(2)], "then the second servo");
    assert_eq!(s.step, Step::WhichMotor(1));
    assert_eq!(s.offered(1), vec![Saw::Clockwise, Saw::Anticlockwise]);
    shown(&mut s, &answer, -1);
    s.picked(1, Saw::Anticlockwise);
    assert_eq!(
        asks(&asked),
        vec![Ask::KeepMotors([
            setup::Answer {
                bus_id: 1,
                way: 1,
                saw: Saw::ClampAway
            },
            setup::Answer {
                bus_id: 2,
                way: -1,
                saw: Saw::Anticlockwise
            }
        ])]
    );
    assert_eq!(
        s.step,
        Step::WhichMotor(1),
        "Match waits until the motors are kept"
    );
    done(&mut s, &answer);
    assert_eq!(s.step, Step::Match);
    // A rotation picked first leaves the tilt's pictures.
    let (mut s, _asked, answer) = opened();
    shown(&mut s, &answer, 1);
    s.picked(0, Saw::Clockwise);
    assert_eq!(s.offered(1), vec![Saw::ClampToward, Saw::ClampAway]);
}

/// Hugh 189 on #3219: the stand moves again every few seconds until a
/// picture is picked, and not while a fault stands.
#[test]
fn which_motor_moves_again_every_few_seconds_until_picked() {
    let (mut s, asked, answer) = opened();
    asks(&asked);
    shown(&mut s, &answer, 1);
    let then = s.shown_at.expect("the move's end is kept");
    s.show_again(then + SHOW_AGAIN / 2);
    assert!(asks(&asked).is_empty(), "not yet");
    s.show_again(then + SHOW_AGAIN);
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    shown(&mut s, &answer, 1);
    s.fault = Some("The motor on bus ID 1 didn't move.".into());
    let then = s.shown_at.unwrap();
    s.show_again(then + SHOW_AGAIN);
    assert!(asks(&asked).is_empty(), "a fault waits for Move It Again");
}

/// Hugh 189 on #3219: a stand on the bus IDs of one set up already
/// copies its motors and starts at Match; Ask me instead goes back to
/// Which Motor.
#[test]
fn a_twin_stand_copies_its_motors_and_starts_at_match() {
    let twin = sim_stand(2);
    let (mut s, asked, answer) = StandSetup::new("t".into());
    s.id = Some(sim_stand(1));
    answer.send(Answer::Twin(Some(twin.clone()))).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(asks(&asked), vec![Ask::Copy(twin.clone())]);
    answer
        .send(Answer::Copied(Ok(Roles {
            rotation: 2,
            tilt: 1,
        })))
        .unwrap();
    s.poll();
    assert_eq!((s.step, s.copied.clone()), (Step::Match, Some(twin)));
    assert_eq!(asks(&asked), vec![Ask::ToDrawing], "6 Down first (#3357)");
    done(&mut s, &answer);
    s.ask_again();
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    assert_eq!((s.step, s.copied.clone()), (Step::WhichMotor(0), None));
}

/// Stand `n` on a simulated controller, servos on bus IDs 1 and 2.
fn sim_stand(n: usize) -> StandId {
    serde_json::from_str(&format!(
        r#"{{"controller":{{"sim":{n}}},"bus_ids":[1,2]}}"#
    ))
    .unwrap()
}

/// Hugh 189 on #3219: It Looks Like This keeps the zeros, then Try It
/// turns, tilts and comes back, and asks; Yes finishes with the
/// reference limits, No goes back to Which Motor.
#[test]
fn try_it_turns_tilts_and_comes_back_then_asks() {
    let (mut s, asked, answer) = at_match();
    s.ask(Ask::Match, Busy::Matching);
    assert_eq!(asks(&asked), vec![Ask::Match]);
    done(&mut s, &answer);
    for n in 0..3 {
        assert_eq!(asks(&asked), vec![Ask::Try(n)]);
        assert_eq!((s.step, s.busy), (Step::TryIt(n), Some(Busy::Trying(n))));
        done(&mut s, &answer);
    }
    assert_eq!((s.step, s.busy), (Step::TryIt(3), None));
    let mut yes = std::mem::replace(&mut s, StandSetup::new("t".into()).0);
    yes.ask(Ask::Finish(PositionNames::HourDown), Busy::Finishing);
    assert_eq!(asks(&asked), vec![Ask::Finish(PositionNames::HourDown)]);
    answer.send(Answer::Finished(Ok(Vec::new()))).unwrap();
    yes.poll();
    assert_eq!(yes.finished, Some(Vec::new()));
    // No: back to Which Motor, from the first servo.
    let (mut s, asked, answer) = at_match();
    s.step = Step::TryIt(3);
    s.ask_again();
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    assert_eq!(s.step, Step::WhichMotor(0));
    assert_eq!((s.ways, s.first), ([None, None], None), "both asked again");
    drop(answer);
}

/// A Try It move refused stops where it is and asks, so the person can
/// answer No.
#[test]
fn a_try_it_move_refused_says_why_and_asks() {
    let (mut s, _asked, answer) = at_match();
    s.try_it(1);
    answer
        .send(Answer::Done(Err("servo on bus ID 2 didn't answer".into())))
        .unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::TryIt(3), None));
    assert_eq!(s.fault.as_deref(), Some("Servo on bus ID 2 didn't answer."));
}

#[test]
fn a_held_jog_asks_once_and_lets_go() {
    let (mut s, asked, answer) = at_match();
    s.press(Role::Tilt, -1.0, By::Button);
    assert_eq!(
        asks(&asked),
        vec![Ask::Hold {
            role: Role::Tilt,
            step_deg: -TAP_DEG,
        }]
    );
    assert!(!s.stop.load(Ordering::Relaxed));
    s.press(Role::Rotation, 1.0, By::Button);
    assert!(asks(&asked).is_empty(), "one jog at a time");
    s.let_go();
    assert!(s.stop.load(Ordering::Relaxed));
    assert!(s.moving(), "moving until the thread answers");
    done(&mut s, &answer);
    assert!(!s.moving());
}

/// Run Set Up once with `events`.
fn frame(app: &mut TimegrapherApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput { events, ..screen() };
    let _ = ctx.run(input, |ctx| app.stand_setup_dialog(ctx));
}

fn key(key: egui::Key, pressed: bool) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    }
}

#[test]
fn arrow_keys_jog_while_held_and_the_e_stop_stops_it() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, asked, answer) = at_match();
    app.stands.setup = Some(s);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![key(egui::Key::ArrowRight, true)]);
    frame(&mut app, &ctx, vec![]);
    let held = app.stands.setup.as_ref().unwrap().held;
    assert!(held.is_some(), "its handle, marked, doesn't let a key go");
    assert_eq!(
        asks(&asked),
        vec![Ask::Hold {
            role: Role::Rotation,
            step_deg: TAP_DEG,
        }]
    );
    frame(&mut app, &ctx, vec![key(egui::Key::ArrowRight, false)]);
    let s = app.stands.setup.as_ref().unwrap();
    assert!(s.stop.load(Ordering::Relaxed) && s.held.is_none(), "let go");
    // The E-STOP (Esc) while it still moves stops it and keeps Set Up
    // (#3285); Esc with nothing moving doesn't close it either.
    app.stands
        .setup
        .as_mut()
        .unwrap()
        .press(Role::Tilt, 1.0, By::Key(egui::Key::ArrowUp));
    let _ = asks(&asked);
    esc_frame(&mut app, &ctx, vec![key(egui::Key::Escape, true)]);
    let s = app.stands.setup.as_ref().expect("still open");
    assert!(s.stop.load(Ordering::Relaxed) && s.held.is_none());
    answer.send(Answer::Done(Ok(()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    esc_frame(&mut app, &ctx, vec![key(egui::Key::Escape, true)]);
    assert!(app.stands.setup.is_some(), "Esc never closes it");
}

/// Behind a question an arrow key moves nothing (#4230), and one held as
/// the question opened still lets go.
#[test]
fn an_arrow_key_behind_a_question_moves_nothing_and_lets_go() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, asked, _answer) = at_match();
    app.stands.setup = Some(s);
    let asking = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput { events, ..screen() };
        let _ = ctx.run(input, |ctx| {
            app.stand_setup_dialog(ctx);
            crate::theme::sheet(egui::Id::new("question")).show(ctx, |ui| ui.label("Quit?"));
            crate::theme::popups_above_dialogs(ctx);
        });
    };
    for _ in 0..3 {
        asking(&mut app, vec![]);
    }
    asking(&mut app, vec![key(egui::Key::ArrowRight, true)]);
    assert!(asks(&asked).is_empty(), "moved behind the question");
    let s = app.stands.setup.as_mut().unwrap();
    s.press(Role::Rotation, 1.0, By::Key(egui::Key::ArrowRight));
    asking(&mut app, vec![key(egui::Key::ArrowRight, false)]);
    assert!(app.stands.setup.as_ref().unwrap().held.is_none(), "let go");
}

/// A frame of Set Up with `events`, its Esc caught first as the app does.
fn esc_frame(app: &mut TimegrapherApp, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput { events, ..screen() };
    let _ = crate::app::e_stop::esc_frame(app, ctx, input, |a, ctx| a.stand_setup_dialog(ctx));
}

/// The E-STOP lets Set Up's jog go, with no stand paired anywhere and
/// no frame between (Vernon 359 on #3289).
#[test]
fn the_e_stop_lets_a_held_jog_go() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, _asked, _answer) = at_match();
    s.press(Role::Rotation, -1.0, By::Key(egui::Key::ArrowLeft));
    app.stands.setup = Some(s);
    frame(&mut app, &ctx, vec![]);
    let s = app.stands.setup.as_ref().unwrap();
    assert!(s.held.is_some() && !s.stop.load(Ordering::Relaxed));
    app.e_stop();
    let s = app.stands.setup.as_ref().unwrap();
    assert!(s.stop.load(Ordering::Relaxed) && s.held.is_none(), "let go");
}

/// Vernon 404 on #3386 and #3389: an E-STOP pressed while Set Up keeps
/// what the person said (Which Motor's answers, a twin's motors, Match)
/// is followed by no move Set Up starts by itself: no turn to 6 Down, no
/// Try It, no Which Motor move. Only a move the person starts goes on.
#[test]
fn after_the_e_stop_set_up_moves_nothing_by_itself() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let e_stopped = |app: &mut TimegrapherApp| {
        app.e_stop();
        app.stands.setup.take().unwrap()
    };
    // Which Motor's answers being kept: matched by eye, nothing turns.
    let (mut s, asked, answer) = opened();
    shown(&mut s, &answer, 1);
    s.picked(0, Saw::ClampToward);
    shown(&mut s, &answer, 1);
    s.picked(1, Saw::Clockwise);
    assert_eq!(s.busy, Some(Busy::Keeping));
    app.stands.setup = Some(s);
    let mut s = e_stopped(&mut app);
    asks(&asked);
    done(&mut s, &answer);
    assert_eq!((s.step, s.busy), (Step::Match, None));
    assert!(asks(&asked).is_empty(), "no turn to 6 Down");
    assert!(s.stop.load(Ordering::Relaxed), "the stop stands");
    // Match being kept: Match is kept, and Try It waits.
    s.ask(Ask::Match, Busy::Matching);
    asks(&asked);
    app.stands.setup = Some(s);
    let mut s = e_stopped(&mut app);
    done(&mut s, &answer);
    assert_eq!((s.step, s.busy), (Step::Match, None));
    assert!(asks(&asked).is_empty(), "no Try It move");
    // A jog the person starts goes on, and so does all after it.
    s.press(Role::Rotation, 1.0, By::Button);
    assert!(!s.stop.load(Ordering::Relaxed));
    s.let_go();
    done(&mut s, &answer);
    s.ask(Ask::Match, Busy::Matching);
    done(&mut s, &answer);
    let asked_now = asks(&asked);
    assert_eq!(asked_now.last(), Some(&Ask::Try(0)));

    // A twin's motors being copied: nothing turns.
    let (mut s, asked, answer) = StandSetup::new("t".into());
    s.id = Some(sim_stand(1));
    answer.send(Answer::Twin(Some(sim_stand(2)))).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    app.stands.setup = Some(s);
    let mut s = e_stopped(&mut app);
    asks(&asked);
    let roles = Roles {
        rotation: 2,
        tilt: 1,
    };
    answer.send(Answer::Copied(Ok(roles))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Match, None));
    assert!(asks(&asked).is_empty(), "no turn to 6 Down");

    // Which Motor stopped: it moves again only on Move It Again.
    let (s, asked, answer) = opened();
    app.stands.setup = Some(s);
    let mut s = e_stopped(&mut app);
    shown(&mut s, &answer, 1);
    asks(&asked);
    let then = s.shown_at.unwrap();
    s.show_again(then + SHOW_AGAIN);
    assert!(asks(&asked).is_empty(), "no Which Motor move");
    // Its words say so until Move It Again (Hugh 211 on #3386).
    let stopped = "The E-STOP stopped the moves. Click Move It Again, then watch the real \
                   stand from the front.";
    let watch = "Watch the real stand from the front: it moves again every few seconds until \
                 you pick.";
    let drawn = |s: StandSetup| {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.stands.setup = Some(s);
        let mut out = None;
        for _ in 0..4 {
            out = Some(ctx.run(screen(), |ctx| app.stand_setup_dialog(ctx)));
        }
        let seen = (texts(&out.unwrap()).into_iter())
            .map(|(t, _)| t.replace('\n', " "))
            .collect::<Vec<_>>();
        (seen, app.stands.setup.take().expect("still open"))
    };
    let (seen, mut s) = drawn(s);
    assert!(seen.iter().any(|t| t == stopped), "{seen:?}");
    assert!(!seen.iter().any(|t| t == watch), "{seen:?}");
    s.move_again(0);
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    shown(&mut s, &answer, 1);
    let (seen, _) = drawn(s);
    assert!(seen.iter().any(|t| t == watch), "{seen:?}");
    assert!(!seen.iter().any(|t| t == stopped), "{seen:?}");
}

/// Vernon 404 on #3386: the E-STOP pressed as Set Up opens the stand's
/// controller, or before a twin's copy fails, leaves Which Motor waiting
/// at the first motor, with no move until Move It Again. And picks made
/// after an E-STOP are the person's own: the turn to 6 Down follows them
/// as usual.
#[test]
fn after_the_e_stop_which_motor_waits_and_picks_go_on() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let e_stopped = |app: &mut TimegrapherApp, s: StandSetup| {
        app.stands.setup = Some(s);
        app.e_stop();
        app.stands.setup.take().unwrap()
    };
    // Stopped while the controller opens.
    let (s, asked, answer) = StandSetup::new("t".into());
    assert_eq!(s.busy, Some(Busy::Opening));
    let mut s = e_stopped(&mut app, s);
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::WhichMotor(0), None));
    assert!(asks(&asked).is_empty(), "no Which Motor move");
    s.move_again(0);
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);

    // Stopped while a twin's motors are copied, and the copy fails.
    let (mut s, asked, answer) = StandSetup::new("t".into());
    s.id = Some(sim_stand(1));
    answer.send(Answer::Twin(Some(sim_stand(2)))).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(asks(&asked), vec![Ask::Copy(sim_stand(2))]);
    let mut s = e_stopped(&mut app, s);
    answer.send(Answer::Copied(Err("no".into()))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::WhichMotor(0), None));
    assert!(asks(&asked).is_empty(), "no Which Motor move");

    // Stopped at Which Motor, then both pictures picked.
    let (s, asked, answer) = opened();
    let mut s = e_stopped(&mut app, s);
    shown(&mut s, &answer, 1);
    s.picked(0, Saw::ClampToward);
    shown(&mut s, &answer, 1);
    s.picked(1, Saw::Clockwise);
    asks(&asked);
    done(&mut s, &answer);
    assert_eq!(asks(&asked), vec![Ask::ToDrawing], "6 Down first, as usual");
    assert_eq!((s.step, s.busy), (Step::Match, Some(Busy::Turning)));
    assert!(!s.stop.load(Ordering::Relaxed), "the turn can move");
}

/// Vernon 416: the E-STOP pressed while Yes, the Same Way finishes stops
/// that move too: Set Up stays open, says why, and Yes pressed again,
/// the person's own move, isn't stopped by the press before it.
#[test]
fn the_e_stop_stops_finish_and_yes_goes_on() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, asked, answer) = at_match();
    s.step = Step::TryIt(setup::TRY_MOVES);
    s.finish(Ask::Finish(PositionNames::HourDown));
    assert_eq!(asks(&asked), vec![Ask::Finish(PositionNames::HourDown)]);
    assert!(!s.e_stopped(), "the move can start");
    app.stands.setup = Some(s);
    app.e_stop();
    let mut s = app.stands.setup.take().unwrap();
    assert!(s.e_stopped(), "stopped");
    let why = "servo on bus ID 1 was stopped before it arrived";
    answer.send(Answer::Finished(Err(why.into()))).unwrap();
    s.poll();
    assert_eq!((s.busy, s.finished.clone()), (None, None));
    assert!(s.fault.as_ref().is_some_and(|f| f.contains("stopped")));
    s.finish(Ask::Finish(PositionNames::HourDown));
    assert_eq!(asks(&asked), vec![Ask::Finish(PositionNames::HourDown)]);
    assert!(!s.e_stopped());
    // Set Up closed: its thread's last move stops, as Esc can't reach it.
    let flag = Arc::clone(&s.e_stopped);
    drop(s);
    assert!(flag.load(Ordering::Relaxed));
}

/// Vernon 416: the E-STOP reaches the controller Set Up's own thread
/// opens, a simulated one, in a process of its own so its variables reach
/// no other test: a move asked while it is on is stopped, and one asked
/// after it moves.
#[test]
fn the_e_stop_reaches_the_controller_set_up_opens() {
    const MARKER: &str = "TIMEGRAPHER_SET_UP_STOP_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        let name = "the_e_stop_reaches_the_controller_set_up_opens";
        let root = std::env::temp_dir().join(format!("tg-app-set-up-stop-{}", std::process::id()));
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
        return;
    }
    let ctx = egui::Context::default();
    let mut s = StandSetup::open(&ctx, sim_stand(1), "Station 1".into(), "Stand A".into());
    let idle = |s: &mut StandSetup| {
        crate::app::e_stop::tests::wait("Set Up's thread never answered", || {
            s.poll();
            s.busy.is_none()
        });
    };
    // On before the controller opens, so no move is asked by itself.
    s.e_stop();
    idle(&mut s);
    assert_eq!((s.servos, s.fault.clone()), (Some([1, 2]), None));
    assert!(!s.moved.load(Ordering::Relaxed), "nothing sent yet");
    s.ask(Ask::Show(1), Busy::Showing(1));
    idle(&mut s);
    let why = s.fault.clone().unwrap_or_default();
    assert!(why.contains("was stopped before it arrived"), "{why}");
    s.move_again(0);
    idle(&mut s);
    assert_eq!(s.fault, None, "it moves again");
    assert!(s.moved.load(Ordering::Relaxed), "the app is told it moved");
}

/// A click that starts a move, taken in the same frame as Esc (a slow
/// frame): Esc wins, so nothing moves.
#[test]
fn esc_in_the_frame_of_a_click_stops_what_it_started() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, asked, _answer) = at_match();
    app.stands.setup = Some(s);
    let raw = egui::RawInput {
        events: vec![key(egui::Key::Escape, true)],
        ..Default::default()
    };
    let _ = crate::app::e_stop::esc_frame(&mut app, &ctx, raw, |app, _| {
        let s = app.stands.setup.as_mut().unwrap();
        s.finish(Ask::Finish(PositionNames::HourDown));
    });
    assert_eq!(asks(&asked).len(), 1, "asked");
    assert!(app.stands.setup.as_ref().unwrap().e_stopped(), "stopped");
}

#[test]
fn space_stops_a_held_jog() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, _asked, _answer) = at_match();
    // Held by a key, so only Space lets it go here (Vernon 241).
    s.press(Role::Rotation, -1.0, By::Key(egui::Key::ArrowLeft));
    app.stands.setup = Some(s);
    frame(&mut app, &ctx, vec![]);
    let s = app.stands.setup.as_ref().unwrap();
    assert!(s.held.is_some() && !s.stop.load(Ordering::Relaxed));
    frame(&mut app, &ctx, vec![key(egui::Key::Space, true)]);
    let s = app.stands.setup.as_ref().unwrap();
    assert!(s.stop.load(Ordering::Relaxed) && s.held.is_none());
}

#[test]
fn an_arrow_key_while_it_matches_runs_moves_nothing() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, asked, answer) = at_match();
    s.ask(Ask::Match, Busy::Matching);
    asks(&asked);
    app.stands.setup = Some(s);
    frame(&mut app, &ctx, vec![key(egui::Key::ArrowRight, true)]);
    assert!(asks(&asked).is_empty(), "no jog after the zeros");
    answer.send(Answer::Done(Ok(()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.stands.setup.as_ref().unwrap().step, Step::TryIt(0));
}

#[test]
fn a_set_up_dropped_stops_its_held_jog() {
    let (mut s, _asked, _answer) = at_match();
    s.press(Role::Rotation, 1.0, By::Button);
    let stop = Arc::clone(&s.stop);
    drop(s);
    assert!(stop.load(Ordering::Relaxed));
}

#[test]
fn a_refused_match_stays_at_match_and_says_why() {
    let (mut s, _asked, answer) = at_match();
    s.ask(Ask::Match, Busy::Matching);
    answer
        .send(Answer::Done(Err("servo on bus ID 2 didn't answer".into())))
        .unwrap();
    s.poll();
    assert_eq!(s.step, Step::Match);
    assert_eq!(s.fault.as_deref(), Some("Servo on bus ID 2 didn't answer."));
}

#[test]
fn closing_settings_lets_the_stand_go() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, _asked, _answer) = at_match();
    app.stands.setup = Some(s);
    app.settings_tab = None;
    let _ = ctx.run(screen(), |ctx| app.settings_window(ctx));
    assert!(app.stands.setup.is_none());
}

#[test]
fn set_up_is_one_stand_at_a_time_and_stops_wiggles_and_looks() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    // No stand picked: refused as a wiggle is.
    assert!(app.set_up_refused(0).is_some());
    let (s, _asked, _answer) = at_match();
    app.stands.setup = Some(s);
    assert_eq!(
        app.set_up_refused(0).as_deref(),
        Some("Another stand is being set up")
    );
    assert_eq!(
        app.look_refused().as_deref(),
        Some("Wait for Set Up to close")
    );
}

/// The texts a frame drew, each with where it was drawn.
fn texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// Where the frame wrote `words`, as clicked: the middle of its text.
fn spot(out: &egui::FullOutput, words: &str) -> egui::Pos2 {
    (texts(out).into_iter())
        .find(|(t, _)| t == words)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{words} is drawn"))
}

/// One frame of Set Up at `time` seconds with `events`.
fn at(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    time: f64,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let input = egui::RawInput {
        time: Some(time),
        events,
        ..screen()
    };
    ctx.run(input, |ctx| app.stand_setup_dialog(ctx))
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// A jog button held past a click keeps moving; a tap makes one step
/// (Walter 183). Shown on a stand outside its limits, whose buttons have
/// words to find.
#[test]
fn a_jog_button_held_past_a_click_keeps_moving_and_a_tap_makes_a_step() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, asked, answer) = at_match();
    s.step = Step::Outside;
    s.outside = Some("Stand A is outside its limits.".into());
    app.stands.setup = Some(s);
    // The first frames size Set Up and fade it in.
    let out = (0..3)
        .map(|k| at(&mut app, &ctx, -0.3 + 0.1 * f64::from(k), vec![]))
        .last()
        .unwrap();
    let p = spot(&out, "Clockwise");
    at(&mut app, &ctx, 0.1, vec![egui::Event::PointerMoved(p)]);
    at(&mut app, &ctx, 0.2, vec![button(p, true)]);
    assert_eq!(asks(&asked).len(), 1, "a press starts a jog");
    // Held for 2 s, longer than egui's longest click (Walter 183).
    for k in 1..=20 {
        at(&mut app, &ctx, 0.2 + 0.1 * f64::from(k), vec![]);
    }
    let s = app.stands.setup.as_ref().unwrap();
    assert!(
        s.held.is_some() && !s.stop.load(Ordering::Relaxed),
        "still held"
    );
    at(&mut app, &ctx, 2.3, vec![button(p, false)]);
    assert!(app.stands.setup.as_ref().unwrap().held.is_none(), "let go");
    answer.send(Answer::Done(Ok(()))).unwrap();
    at(&mut app, &ctx, 2.4, vec![]);
    // The jog done, Set Up looks again: still outside.
    let still = "Stand A is outside its limits.".to_string();
    answer.send(Answer::Outside(Ok(Some(still)))).unwrap();
    at(&mut app, &ctx, 2.45, vec![]);
    // A tap: press and release in one frame still makes its step.
    at(&mut app, &ctx, 2.5, vec![button(p, true), button(p, false)]);
    assert_eq!(
        asks(&asked),
        vec![
            Ask::Outside,
            Ask::Hold {
                role: Role::Rotation,
                step_deg: TAP_DEG,
            }
        ]
    );
    let s = app.stands.setup.as_ref().unwrap();
    assert!(
        s.held.is_none() && s.stop.load(Ordering::Relaxed),
        "one step"
    );
}

/// The jog hints use the stand vocabulary's words, positions in the
/// user's Position Names, and name each arrow as a key, not a direction.
#[test]
fn jog_hints_say_as_seen_from_the_front_and_name_positions_as_the_user_does() {
    let down = jogs(PositionNames::HourDown);
    let [(_, _, rotation), (_, _, tilt)] = &down;
    assert_eq!(
        [rotation[0].0, rotation[1].0, tilt[0].0, tilt[1].0],
        [
            "Anticlockwise",
            "Clockwise",
            "Clamp Away From You",
            "Clamp Toward You"
        ]
    );
    assert_eq!(
        rotation[1].1,
        "Rotate the watch clockwise, as seen from the front (→ key)"
    );
    assert_eq!(
        tilt[1].1,
        "Tilt the watch so the clamp comes toward you (↑ key). At 6 Down the dial turns to face \
         your left; at 3 Down, to face up."
    );
    let crown = jogs(PositionNames::Crown);
    assert!(
        crown[1].2[0]
            .1
            .contains("At CR the dial turns to face your right; at CD, to face down."),
        "{}",
        crown[1].2[0].1
    );
    for (_, _, ways) in down.iter().chain(crown.iter()) {
        for (_, hint) in ways {
            for banned in ["as you look", "rest", "Dial Left", "Dial Right"] {
                assert!(!hint.contains(banned), "{hint}");
            }
            assert!(hint.ends_with("key)") || hint.contains("key)."), "{hint}");
        }
    }
}

/// Set Up drawn at `step` in a window `size` big: the texts of the last
/// frame, Set Up's rect and the window's.
fn drawn_at(step: Step, size: Vec2) -> (Vec<(String, egui::Rect)>, egui::Rect, egui::Rect) {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, _asked, _answer) = at_match();
    s.step = step;
    if step == Step::WhichMotor(0) {
        s.ways = [Some(1), None];
    }
    s.angles = Some([12.5, -3.0]);
    app.stands.setup = Some(s);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(window),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.stand_setup_dialog(ctx)));
    }
    let rect = ctx
        .memory(|m| m.area_rect(egui::Id::new("set up a stand")))
        .expect("Set Up is shown");
    (texts(&out.unwrap()), rect, window)
}

/// Hugh 189 on #3219: Set Up fills the window, inset 32 pt at 2560, 14 pt
/// at 1000 and 10 pt at 800, every step inside it, its words inside it
/// too; the step bar names the steps, or below 900 says which of three.
#[test]
fn set_up_fills_the_window_at_each_width() {
    let steps = [Step::WhichMotor(0), Step::Match, Step::TryIt(3)];
    for (size, inset) in [
        (Vec2::new(2560.0, 1440.0), 32.0),
        (Vec2::new(1000.0, 700.0), 14.0),
        (Vec2::new(800.0, 600.0), 10.0),
    ] {
        for step in steps {
            let (texts, rect, window) = drawn_at(step, size);
            let inner = window.shrink(inset);
            assert!(
                (rect.width() - inner.width()).abs() < 1.0
                    && (rect.height() - inner.height()).abs() < 1.0,
                "{step:?} {size:?}: {rect:?} fills {inner:?}"
            );
            for (t, r) in &texts {
                assert!(rect.contains_rect(*r), "{step:?} {size:?}: {t} at {r:?}");
            }
            let bar = match size.x < NARROW {
                true => "Step ",
                false => "1  Which Motor      2  Match      3  Try It",
            };
            assert!(
                texts.iter().any(|(t, _)| t.starts_with(bar)),
                "{step:?} {size:?}: {bar} in {texts:?}"
            );
        }
    }
}

/// Each step's words, as Hugh 189's spec gives them.
#[test]
fn each_step_says_what_to_do() {
    let big = Vec2::new(2560.0, 1440.0);
    let has = |step, words: &[&str]| {
        let (texts, _, _) = drawn_at(step, big);
        for w in words {
            assert!(texts.iter().any(|(t, _)| t == w), "{w} in {texts:?}");
        }
    };
    has(
        Step::WhichMotor(0),
        &[
            "This stand moved one motor out and back. Which did it look like?",
            "Watch the real stand from the front: it moves again every few seconds until you pick.",
            "Turned clockwise",
            "Turned anticlockwise",
            "Clamp came toward you",
            "Clamp went away from you",
            "Nothing Moved",
            "Move It Again",
        ],
    );
    has(
        Step::Match,
        &[
            "Make your stand look like this",
            "Silver tube upright",
            "Dial toward you, 12 at the top",
            "Tilt cable not wrapped round anything",
            "Turn on its dial",
            "Anticlockwise",
            "Clockwise",
            "Tilt the clamp",
            "Clamp Away From You",
            "Clamp Toward You",
            "Step",
            "0.1°",
            "1°",
            "10°",
            "Tap to move a step, hold to keep moving. Keys: ← → turn, ↑ ↓ tilt, Space stops.",
            "For a perfect match, lay a phone level on the cradle.",
            "It Looks Like This",
        ],
    );
    has(
        Step::TryIt(3),
        &[
            "Watch it move",
            "Did your stand move the same way?",
            "Yes, the Same Way",
            "No",
        ],
    );
}

/// The step bar: done and current in the accent, to come in grey.
#[test]
fn the_step_bar_marks_where_set_up_is() {
    assert_eq!(step_at(Step::WhichMotor(1)), (0, true));
    assert_eq!(step_at(Step::Match), (1, true));
    assert_eq!(step_at(Step::TryIt(2)), (2, true));
    assert_eq!(step_at(Step::Outside), (0, false));
    let pal = theme::LIGHT;
    let job = steps_bar(&STEPS, 1, true, false, &pal);
    let colour = |name: &str| {
        let start = job.text.find(name).unwrap();
        (job.sections.iter())
            .find(|s| s.byte_range.contains(&start))
            .unwrap()
            .format
            .color
    };
    assert_eq!(colour("Which Motor"), pal.accent);
    assert_eq!(colour("Match"), pal.accent);
    assert_eq!(colour("Try It"), pal.text_tertiary);
    let narrow = steps_bar(&STEPS, 1, true, true, &pal);
    assert_eq!(narrow.text, "Step 2 of 3");
}

/// The largest drawing a frame painted: the stand's picture, or its
/// place-holder until the picture comes.
fn drawing_rect(out: &egui::FullOutput) -> egui::Rect {
    let mut best = egui::Rect::NOTHING;
    for c in &out.shapes {
        let r = match &c.shape {
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => m.calc_bounds(),
            // The place-holder's rounding: the window's own and the
            // handles' differ.
            egui::Shape::Rect(r) if r.corner_radius == egui::CornerRadius::same(6) => r.rect,
            _ => continue,
        };
        if r.area() > best.area() || !best.is_positive() {
            best = r;
        }
    }
    best
}

/// #3308: at 2560, 1000 and 800 Match's drawing has nothing on it: the
/// phone-level line lies under it, and no word or button of the jog pad
/// or the column touches it.
#[test]
fn nothing_lies_on_matchs_drawing() {
    for size in [
        Vec2::new(2560.0, 1440.0),
        Vec2::new(1000.0, 700.0),
        Vec2::new(800.0, 600.0),
    ] {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (s, _asked, _answer) = at_match();
        app.stands.setup = Some(s);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        let mut out = None;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(window),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.stand_setup_dialog(ctx)));
        }
        let out = out.unwrap();
        let drawn = drawing_rect(&out);
        assert!(drawn.width() > 300.0, "{size:?}: the drawing is {drawn:?}");
        for (t, r) in texts(&out).into_iter().filter(|(t, _)| !t.is_empty()) {
            if t.starts_with("For a perfect match") {
                assert!(r.top() >= drawn.bottom(), "{size:?}: {t} under {drawn:?}");
            } else {
                assert!(!drawn.intersects(r), "{size:?}: {t} at {r:?} on {drawn:?}");
            }
        }
    }
}

/// Why a jog was refused appears under Match in room kept for it: nothing
/// already drawn moves, and it lies in the sheet (#3327).
#[test]
fn a_refused_jog_moves_nothing_on_match() {
    let why = "The rotation goes no further this way: past here the stand can't tell its \
               angle. Press Anticlockwise to go back";
    for size in [
        Vec2::new(2560.0, 1440.0),
        Vec2::new(1000.0, 700.0),
        Vec2::new(800.0, 600.0),
    ] {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (s, _asked, _answer) = at_match();
        app.stands.setup = Some(s);
        let drawn = |app: &mut TimegrapherApp| {
            let mut out = None;
            for _ in 0..4 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                out = Some(ctx.run(input, |ctx| app.stand_setup_dialog(ctx)));
            }
            let sheet = ctx.memory(|m| m.area_rect(egui::Id::new("set up a stand")));
            (texts(&out.unwrap()), sheet.expect("Set Up is shown"))
        };
        let (before, sheet) = drawn(&mut app);
        app.stands.setup.as_mut().unwrap().refusal(why);
        let (mut after, now) = drawn(&mut app);
        assert_eq!(now, sheet, "{size:?}");
        let said = after
            .iter()
            .position(|(t, _)| t.starts_with("The rotation"));
        let (_, line) = after.remove(said.expect("it says why"));
        assert!(sheet.contains_rect(line), "{size:?}: {line:?} in {sheet:?}");
        assert_eq!(after, before, "{size:?}");
    }
}

/// #3308: a tap moves the step picked, 1° until one is; the step picked
/// is kept for the next Set Up while the app runs.
#[test]
fn a_tap_moves_the_step_picked() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, asked, answer) = at_match();
    app.stands.setup = Some(s);
    let mut out = (0..3)
        .map(|k| at(&mut app, &ctx, -0.3 + 0.1 * f64::from(k), vec![]))
        .last()
        .unwrap();
    let mut time = 0.0;
    let mut tap = |app: &mut TimegrapherApp, words: &str, out: &egui::FullOutput| {
        let p = spot(out, words);
        time += 0.1;
        at(app, &ctx, time, vec![egui::Event::PointerMoved(p)]);
        time += 0.1;
        at(app, &ctx, time, vec![button(p, true), button(p, false)])
    };
    let clockwise = |deg: f64| Ask::Hold {
        role: Role::Rotation,
        step_deg: deg,
    };
    out = tap(&mut app, "Clockwise", &out);
    assert_eq!(asks(&asked), vec![clockwise(TAP_DEG)]);
    answer.send(Answer::Done(Ok(()))).unwrap();
    for (words, deg) in [("0.1°", 0.1), ("10°", 10.0)] {
        out = tap(&mut app, words, &out);
        out = tap(&mut app, "Clockwise", &out);
        assert_eq!(asks(&asked), vec![clockwise(deg)], "{words}");
        answer.send(Answer::Done(Ok(()))).unwrap();
    }
    let kept: Option<f64> = ctx.data(|d| d.get_temp(egui::Id::new("set up tap step")));
    assert_eq!(kept, Some(10.0));
}

/// Hugh 193 on #3234: the pictures swing out and back over the whole
/// swing however soon the real move ends: a sim move that has ended is
/// still at the far end half way through.
#[test]
fn the_pictures_swing_their_whole_way_after_a_quick_move() {
    let (mut s, _asked, _answer) = StandSetup::new("t".into());
    s.busy = None;
    let quarter = std::time::Duration::from_secs_f32(pictures::SWING_S / 4.0);
    let since = |q: u32| Some(std::time::Instant::now() - q * quarter);
    s.showing_since = since(2);
    assert_eq!(pictures::swing(&s), 1.0, "out at half way");
    s.showing_since = since(1);
    assert_eq!(pictures::swing(&s), 0.5);
    s.showing_since = since(5);
    assert_eq!(pictures::swing(&s), 0.0, "back, and still");
    s.showing_since = None;
    assert_eq!(pictures::swing(&s), 0.0);
}

/// Vernon 329 on #3234: a stop during Try It (the E-STOP's, #3285) stops
/// the move and asks at once, and a held jog let go before It Looks Like
/// This doesn't leave the stop set for Try It.
#[test]
fn a_stop_during_try_it_stops_and_asks_and_a_jog_before_it_leaves_no_stop() {
    let (mut s, asked, answer) = at_match();
    s.press(Role::Rotation, 1.0, By::Button);
    s.let_go();
    done(&mut s, &answer);
    s.ask(Ask::Match, Busy::Matching);
    done(&mut s, &answer);
    assert_eq!(asks(&asked).last(), Some(&Ask::Try(0)));
    assert!(!s.stop.load(Ordering::Relaxed), "Try It starts unstopped");
    assert!(s.moving(), "a Try It move under way");
    s.let_go();
    assert!(s.stop.load(Ordering::Relaxed));
    done(&mut s, &answer);
    assert_eq!((s.step, s.busy), (Step::TryIt(setup::TRY_MOVES), None));
    assert!(asks(&asked).is_empty(), "no next move after the stop");
}

/// Vernon 329 on #3234: ↑ tilts the clamp toward you and ↓ away, as the
/// hints and Match's keys line say.
#[test]
fn the_arrow_keys_jog_as_their_hints_say() {
    assert_eq!(key_jog(egui::Key::ArrowUp), Some((Role::Tilt, 1.0)));
    assert_eq!(key_jog(egui::Key::ArrowDown), Some((Role::Tilt, -1.0)));
    assert_eq!(key_jog(egui::Key::ArrowRight), Some((Role::Rotation, 1.0)));
    assert_eq!(key_jog(egui::Key::ArrowLeft), Some((Role::Rotation, -1.0)));
}

/// Vernon 329 on #3234: below 900 the four pictures sit in two rows of
/// two; the second servo's two in one row; wide, one row.
#[test]
fn which_motors_pictures_go_two_by_two_below_900() {
    let room = Vec2::new(780.0, 500.0);
    assert_eq!(pictures::tiles_size(room, 4, true).0, 2);
    assert_eq!(pictures::tiles_size(room, 2, true).0, 1);
    assert_eq!(pictures::tiles_size(room, 4, false).0, 1);
}

/// Hugh 193 on #3234: "Motors copied from" names the station whose
/// stand it is, then the stand's own name.
#[test]
fn motors_copied_from_names_the_station() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let twin = sim_stand(2);
    app.stations[0].name = "Bench 2".into();
    app.stations[0].stand = Some(twin.clone());
    assert_eq!(app.copied_name(&twin), "Bench 2");
    app.stations[0].stand = None;
    assert_ne!(app.copied_name(&twin), "Bench 2");
}

/// #3260 (Vernon 351's m6): Set Up opened from a station names its stand
/// by the station, in the name it hands the thread for its messages
/// ("Bench Left's stand is outside its limits."), not the station's bare
/// title.
#[test]
fn set_up_names_the_stand_by_its_station() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.add_station();
    app.stands_found(crate::app::stand_row::tests::two_found());
    app.stations[1].name = "Bench Left".into();
    app.stations[1].stand = Some(sim_stand(1));
    app.set_up_stand(&ctx, 1);
    let s = app.stands.setup.as_ref().expect("Set Up opened");
    assert_eq!(s.named, "Bench Left's stand");
    assert_eq!(s.title, "Bench Left");
}

/// #3225 (Hugh 189's spec): Set Up's header shows the station's icon in
/// its colour, then its name in the text colour, opened from the station.
#[test]
fn the_header_marks_the_station_in_its_colour() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.devices_listed = true;
    app.add_station();
    app.stands_found(crate::app::stand_row::tests::two_found());
    app.stations[1].name = "Bench Left".into();
    app.stations[1].colour = Some(crate::settings::Tape::Violet);
    app.stations[1].stand = Some(sim_stand(1));
    app.set_up_stand(&ctx, 1);
    // A paired servo stand's station: the servo stand icon.
    assert_eq!(
        app.stands.setup.as_ref().unwrap().mark.map(|m| m.0),
        Some(theme::Icon::ServoStand)
    );
    let mut out = None;
    let mut want = None;
    // A second on, Set Up has faded in.
    for t in 0..3 {
        let input = egui::RawInput {
            time: Some(t as f64),
            ..screen()
        };
        out = Some(ctx.run(input, |ctx| {
            app.stand_setup_dialog(ctx);
            egui::Area::new(egui::Id::new("colours")).show(ctx, |ui| {
                want = Some((app.station_colour(ui, 1), theme::pal(ui).text));
            });
        }));
    }
    let (out, (violet, text)) = (out.unwrap(), want.unwrap());
    let colour = |s: &egui::Shape| match s {
        egui::Shape::Path(p) => match p.stroke.color {
            egui::epaint::ColorMode::Solid(c) if p.stroke.width > 0.0 => Some(c),
            _ => Some(p.fill),
        },
        egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
        egui::Shape::Circle(c) => Some(c.stroke.color),
        egui::Shape::Mesh(m) => m.vertices.first().map(|v| v.color),
        _ => None,
    };
    let set_up = spot(&out, "Set Up");
    let (name, at) = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Bench Left" => Some((
                t.galley.job.sections[0].format.color,
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .expect("the station's name is in the header");
    let icon: Vec<egui::Rect> = (out.shapes.iter())
        .filter(|c| colour(&c.shape) == Some(violet))
        .map(|c| c.shape.visual_bounding_rect())
        // The header's row: the pictures below may draw in violet too.
        .filter(|r| (r.center().y - at.center().y).abs() < 14.0)
        .collect();
    assert!(!icon.is_empty(), "no icon in the station's colour");
    for r in &icon {
        assert!(
            r.left() > set_up.x && r.right() <= at.left(),
            "the icon {r:?} sits between Set Up {set_up:?} and the name {at:?}"
        );
    }
    assert_eq!(name, text, "the name is in the text colour");
}

/// Which Motor asks each picture for its own move (Vernon 353 on #3274):
/// swung right out, each tile shows its picture's pose.
#[test]
fn each_which_motor_picture_asks_for_its_own_pose() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, _asked, _answer) = opened();
    s.step = Step::WhichMotor(0);
    s.busy = None;
    s.ways = [Some(1), None];
    app.stands.setup = Some(s);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 700.0));
    let input = || egui::RawInput {
        screen_rect: Some(window),
        ..Default::default()
    };
    // The swing follows the clock, right out for a moment: drawn again
    // until it was right out both before and after the frame, so all
    // through it, however busy the machine (#3387).
    let half = std::time::Duration::from_secs_f32(pictures::SWING_S / 2.0);
    let started = std::time::Instant::now();
    loop {
        let s = app.stands.setup.as_mut().expect("Set Up is open");
        s.showing_since = Some(std::time::Instant::now() - half);
        let before = pictures::swing(s);
        let _ = ctx.run(input(), |ctx| app.stand_setup_dialog(ctx));
        let s = app.stands.setup.as_ref().expect("Set Up is open");
        if before == 1.0 && pictures::swing(s) == 1.0 {
            break;
        }
        assert!(started.elapsed().as_secs() < 60, "no frame drawn in time");
    }
    let s = app.stands.setup.as_ref().expect("Set Up is open");
    assert_eq!(s.tiles.len(), Saw::ALL.len());
    let pose = |p: setup::Pose| Pose {
        rotation_deg: p.rotation_deg,
        tilt_deg: p.tilt_deg,
    };
    for (saw, tile) in Saw::ALL.into_iter().zip(&s.tiles) {
        assert_eq!(tile.asked(), Some(pose(saw.pose())), "{saw:?}");
    }
}

/// Hugh 211 on #3357: once Which Motor is kept, Set Up asks core to turn
/// a stand whose position is known to 6 Down before Match. Until core
/// answers, Match says so and It Looks Like This waits (Set Up is busy);
/// a click outside stops the turn first. Once there, Match is as before
/// and the words go.
#[test]
fn match_waits_for_the_turn_to_6_down() {
    let (mut s, asked, answer) = opened();
    shown(&mut s, &answer, 1);
    s.picked(0, Saw::ClampToward);
    shown(&mut s, &answer, 1);
    s.picked(1, Saw::Clockwise);
    asks(&asked);
    done(&mut s, &answer);
    assert_eq!(asks(&asked), vec![Ask::ToDrawing]);
    assert_eq!((s.step, s.busy), (Step::Match, Some(Busy::Turning)));
    assert!(s.moving(), "a click outside stops the turn first");
    let words = turning_words(PositionNames::HourDown);
    assert_eq!(words, "Turning to 6 Down…");
    let drawn = |s: StandSetup| {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.position_names = PositionNames::HourDown;
        app.stands.setup = Some(s);
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(2560.0, 1440.0));
        let mut out = None;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(window),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.stand_setup_dialog(ctx)));
        }
        let shown = texts(&out.unwrap())
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>();
        (shown, app.stands.setup.take().expect("still open"))
    };
    let (shown, mut s) = drawn(s);
    assert!(shown.contains(&words), "{shown:?}");
    // It Looks Like This presses nothing while the stand turns.
    assert_eq!(s.busy, Some(Busy::Turning));
    done(&mut s, &answer);
    assert_eq!((s.step, s.busy), (Step::Match, None));
    let (shown, _) = drawn(s);
    assert!(!shown.contains(&words), "{shown:?}");
    assert!(shown.iter().any(|t| t == "It Looks Like This"), "{shown:?}");
}

/// Set Up at `s`, drawn and faded in, the mouse over the button `words`;
/// and where that is.
fn over(s: StandSetup, words: &str) -> (TimegrapherApp, egui::Context, egui::Pos2) {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands.setup = Some(s);
    let out = (0..3)
        .map(|k| at(&mut app, &ctx, -0.3 + 0.1 * f64::from(k), vec![]))
        .last()
        .unwrap();
    let p = spot(&out, words);
    esc_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(p)]);
    (app, ctx, p)
}

/// Shane 11's #3649: a jog button still held down after Esc, or Space,
/// moves nothing more, though the stand has stopped and could move again:
/// only a new press does. The same with an arrow key held.
#[test]
fn a_jog_held_through_a_stop_moves_nothing_until_pressed_again() {
    let hold = || Ask::Hold {
        role: Role::Rotation,
        step_deg: TAP_DEG,
    };
    for stop in [egui::Key::Escape, egui::Key::Space] {
        for by_key in [false, true] {
            let (s, asked, answer) = at_match();
            let (mut app, ctx, p) = over(s, "Clockwise");
            let jog = |down| match by_key {
                true => key(egui::Key::ArrowRight, down),
                false => button(p, down),
            };
            // A held key repeats; a held button says nothing.
            let still = || Vec::from_iter(by_key.then(|| jog(true)));
            esc_frame(&mut app, &ctx, vec![jog(true)]);
            assert_eq!(asks(&asked), vec![hold()], "{stop:?}");
            esc_frame(&mut app, &ctx, still());
            esc_frame(&mut app, &ctx, vec![key(stop, true)]);
            answer.send(Answer::Done(Ok(()))).unwrap();
            for _ in 0..5 {
                esc_frame(&mut app, &ctx, still());
            }
            assert_eq!(asks(&asked), vec![], "{stop:?}, key {by_key}");
            // Another mouse button is no new press.
            let other = |pressed| egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            };
            esc_frame(&mut app, &ctx, vec![other(true)]);
            esc_frame(&mut app, &ctx, vec![other(false)]);
            assert_eq!(asks(&asked), vec![], "{stop:?}, the other button");
            esc_frame(&mut app, &ctx, vec![jog(false)]);
            esc_frame(&mut app, &ctx, vec![]);
            assert_eq!(asks(&asked), vec![], "{stop:?}, let go");
            esc_frame(&mut app, &ctx, vec![jog(true)]);
            assert_eq!(asks(&asked), vec![hold()], "{stop:?}, a new press");
        }
    }
}

/// A button pressed before Esc and let go after it isn't clicked (#3649):
/// Move It Again would turn a motor after the E-STOP. A click after it
/// does.
#[test]
fn a_button_let_go_after_esc_is_not_clicked() {
    let (mut s, asked, answer) = opened();
    shown(&mut s, &answer, 1);
    let (mut app, ctx, p) = over(s, "Move It Again");
    asks(&asked);
    let (press, esc) = (button(p, true), key(egui::Key::Escape, true));
    // Esc a frame after the press, and in the same frame.
    for frames in [
        vec![vec![press.clone()], vec![esc.clone()]],
        vec![vec![press, esc]],
    ] {
        for f in frames {
            esc_frame(&mut app, &ctx, f);
        }
        esc_frame(&mut app, &ctx, vec![]);
        esc_frame(&mut app, &ctx, vec![button(p, false)]);
        esc_frame(&mut app, &ctx, vec![]);
        assert_eq!(asks(&asked), vec![], "nothing moves");
    }
    esc_frame(&mut app, &ctx, vec![button(p, true)]);
    esc_frame(&mut app, &ctx, vec![button(p, false)]);
    assert_eq!(asks(&asked), vec![Ask::Show(1)], "a new click moves it");
}

/// Return held on a button clicks it again and again, but not after Esc
/// until it is let go and pressed again (#3649).
#[test]
fn return_held_through_esc_clicks_nothing_more() {
    let (mut s, asked, answer) = opened();
    shown(&mut s, &answer, 1);
    let (mut app, ctx, p) = over(s, "Move It Again");
    asks(&asked);
    let focused = || {
        let id = ctx.memory(|m| m.focused())?;
        ctx.read_response(id).map(|r| r.rect.contains(p))
    };
    for _ in 0..30 {
        if focused() == Some(true) {
            break;
        }
        for down in [true, false] {
            esc_frame(&mut app, &ctx, vec![key(egui::Key::Tab, down)]);
        }
    }
    let enter = |down| key(egui::Key::Enter, down);
    esc_frame(&mut app, &ctx, vec![enter(true)]);
    assert_eq!(asks(&asked), vec![Ask::Show(1)], "Return clicks it");
    answer.send(Answer::Shown(Ok(1))).unwrap();
    esc_frame(&mut app, &ctx, vec![key(egui::Key::Escape, true)]);
    for _ in 0..5 {
        esc_frame(&mut app, &ctx, vec![enter(true)]);
    }
    assert_eq!(asks(&asked), vec![], "held, it moves nothing");
    esc_frame(&mut app, &ctx, vec![enter(false)]);
    esc_frame(&mut app, &ctx, vec![enter(true)]);
    assert_eq!(asks(&asked), vec![Ask::Show(1)], "a new press moves it");
}

/// A key held at Esc and let go in another window, where this one can't
/// hear it, jogs at its next press (Vernon 416 on #3649).
#[test]
fn a_key_let_go_in_another_window_jogs_at_its_next_press() {
    let (s, asked, answer) = at_match();
    let (mut app, ctx, _) = over(s, "Clockwise");
    let jog = |down| key(egui::Key::ArrowRight, down);
    esc_frame(&mut app, &ctx, vec![jog(true)]);
    assert_eq!(asks(&asked).len(), 1);
    esc_frame(&mut app, &ctx, vec![key(egui::Key::Escape, true)]);
    answer.send(Answer::Done(Ok(()))).unwrap();
    esc_frame(&mut app, &ctx, vec![jog(true)]);
    assert_eq!(asks(&asked), vec![]);
    let focused = |f| vec![egui::Event::WindowFocused(f)];
    esc_frame(&mut app, &ctx, focused(false));
    esc_frame(&mut app, &ctx, focused(true));
    esc_frame(&mut app, &ctx, vec![jog(true)]);
    assert_eq!(asks(&asked).len(), 1, "a new press");
}
