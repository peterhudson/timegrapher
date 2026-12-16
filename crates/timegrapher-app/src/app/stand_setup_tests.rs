//! Set Up's sheet, with the test standing in for its stand's thread: the
//! stand opens and Motors moves each servo in turn; the answers give the
//! roles, or say why not; Match jogs by button and arrow key, held until
//! let go, and Space or Escape stops a moving stand before Escape closes
//! the sheet; and Set Up is one stand at a time, never while the station
//! listens, and lets its stand go when Settings closes.

use super::*;
use crate::app::tests::{screen, themed};

/// A sheet whose stand opened with servos on bus IDs 1 and 2, the test
/// holding the thread's ends.
fn opened() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = StandSetup::new("Set Up Stand A · Station 1".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    (s, asked, answer)
}

/// The asks sent so far.
fn asks(asked: &Receiver<Ask>) -> Vec<Ask> {
    asked.try_iter().collect()
}

/// The sheet past Motors, at Match, with nothing running.
fn at_match() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = opened();
    s.answered(0, Did::Tilted);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(1, Did::Turned);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::Match);
    asks(&asked);
    (s, asked, answer)
}

#[test]
fn motors_moves_the_first_servo_once_the_stand_opens() {
    let (mut s, asked, _answer) = StandSetup::new("t".into());
    assert_eq!(s.busy, Some(Busy::Opening));
    assert!(
        asks(&asked).is_empty(),
        "nothing moves before the stand opens"
    );
    _answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    assert_eq!((s.step, s.busy), (Step::Motors(0), Some(Busy::Showing(1))));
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

#[test]
fn the_answers_give_the_roles_then_match() {
    let (mut s, asked, answer) = opened();
    asks(&asked);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(0, Did::Tilted);
    assert_eq!(asks(&asked), vec![Ask::Show(2)], "then the second servo");
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(1, Did::Turned);
    assert_eq!(
        asks(&asked),
        vec![Ask::KeepRoles(Roles {
            rotation: 2,
            tilt: 1
        })]
    );
    assert_eq!(
        s.step,
        Step::Motors(1),
        "Match waits until the roles are kept"
    );
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::Match);
}

#[test]
fn answers_that_give_no_roles_say_why_and_keep_nothing() {
    let (mut s, asked, answer) = opened();
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(0, Did::Turned);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    asks(&asked);
    s.answered(1, Did::Turned);
    assert!(asks(&asked).is_empty(), "no roles kept");
    assert!(s
        .fault
        .as_deref()
        .unwrap()
        .starts_with("Both servos did the same"));
    assert_eq!(s.did, [None, None], "both asked again");
    // Until they move again, an answer keeps nothing and the fault stands
    // (Hugh 147): it isn't read as servo 1 doing nothing.
    let same = s.fault.clone();
    s.answered(1, Did::Tilted);
    assert!(asks(&asked).is_empty(), "no roles kept");
    assert_eq!(s.fault, same);
    s.show(0);
    assert_eq!(asks(&asked), vec![Ask::Show(1)], "from the first servo");
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(0, Did::Nothing);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(1, Did::Tilted);
    assert!(s.fault.as_deref().unwrap().contains("bus ID 1 didn't move"));
}

/// Walter 211 on #3145: a jog's stall on Motors (a not-known recovery)
/// says why, but leaves the answers open: only Motors' own move refused
/// waits for Move Them Again.
#[test]
fn a_jogs_stall_on_motors_leaves_the_answers() {
    let (mut s, asked, answer) = opened();
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    asks(&asked);
    s.ask(
        Ask::Hold {
            role: Role::Rotation,
            step_deg: 1.0,
            speed: Speed::Slow,
        },
        Busy::Jogging,
    );
    answer
        .send(Answer::Done(Err(
            "it stopped: the tilt cable may be taut".into()
        )))
        .unwrap();
    s.poll();
    assert!(s.fault.is_some());
    assert!(!s.refused(), "the answers stay open");
    // Motors' own move refused does wait.
    s.show(0);
    answer
        .send(Answer::Done(Err("servo on bus ID 1 didn't answer".into())))
        .unwrap();
    s.poll();
    assert!(s.refused());
}

#[test]
fn the_sheet_fits_a_short_window() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, _asked, _answer) = at_match();
    app.stands.setup = Some(s);
    let small = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 600.0));
    let mut sheet = egui::Rect::NOTHING;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(small),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.stand_setup_dialog(ctx));
        sheet = ctx
            .memory(|m| m.area_rect(egui::Id::new("set up a stand")))
            .expect("the sheet is shown");
    }
    assert!(small.contains_rect(sheet), "{sheet:?} in {small:?}");
}

#[test]
fn a_held_jog_asks_once_and_lets_go() {
    let (mut s, asked, answer) = at_match();
    s.jog_step = 5.0;
    s.speed = Speed::Fast;
    s.press(Role::Tilt, -1.0, By::Button);
    assert_eq!(
        asks(&asked),
        vec![Ask::Hold {
            role: Role::Tilt,
            step_deg: -5.0,
            speed: Speed::Fast
        }]
    );
    assert!(!s.stop.load(Ordering::Relaxed));
    s.press(Role::Rotation, 1.0, By::Button);
    assert!(asks(&asked).is_empty(), "one jog at a time");
    s.let_go();
    assert!(s.stop.load(Ordering::Relaxed));
    assert!(s.moving(), "moving until the thread answers");
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    assert!(!s.moving());
}

/// Run the Set Up sheet once with `events`.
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
fn arrow_keys_jog_while_held_and_escape_stops_before_it_closes() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, asked, answer) = at_match();
    app.stands.setup = Some(s);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![key(egui::Key::ArrowRight, true)]);
    frame(&mut app, &ctx, vec![]);
    let held = app.stands.setup.as_ref().unwrap().held;
    assert!(held.is_some(), "its button, marked, doesn't let a key go");
    let step_deg = JOG_STEPS_DEG[1];
    assert_eq!(
        asks(&asked),
        vec![Ask::Hold {
            role: Role::Rotation,
            step_deg,
            speed: Speed::Medium
        }]
    );
    frame(&mut app, &ctx, vec![key(egui::Key::ArrowRight, false)]);
    let s = app.stands.setup.as_ref().unwrap();
    assert!(s.stop.load(Ordering::Relaxed) && s.held.is_none(), "let go");
    // Escape while it still moves stops it and keeps the sheet.
    app.stands
        .setup
        .as_mut()
        .unwrap()
        .press(Role::Tilt, 1.0, By::Key(egui::Key::ArrowUp));
    let _ = asks(&asked);
    frame(&mut app, &ctx, vec![key(egui::Key::Escape, true)]);
    let s = app.stands.setup.as_ref().expect("still open");
    assert!(s.stop.load(Ordering::Relaxed) && s.held.is_none());
    answer.send(Answer::Done(Ok(()))).unwrap();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![key(egui::Key::Escape, true)]);
    assert!(
        app.stands.setup.is_none(),
        "Escape with nothing moving closes it"
    );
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
    assert_eq!(app.stands.setup.as_ref().unwrap().step, Step::Matched);
}

#[test]
fn a_sheet_dropped_stops_its_held_jog() {
    let (mut s, _asked, _answer) = at_match();
    s.press(Role::Rotation, 1.0, By::Button);
    let stop = Arc::clone(&s.stop);
    drop(s);
    assert!(stop.load(Ordering::Relaxed));
}

#[test]
fn it_matches_keeps_the_zeros_then_says_what_comes_next() {
    let (mut s, asked, answer) = at_match();
    s.ask(Ask::Match, Busy::Matching);
    assert_eq!(asks(&asked), vec![Ask::Match]);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::Matched);
    // A refusal stays at Match and says why.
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
    assert_eq!(app.set_up_refused(0), Some("Another stand is being set up"));
    assert_eq!(app.look_refused(), Some("Wait for Set Up to close"));
}

/// Where the frame wrote `words`, as clicked: the middle of its text.
fn spot(out: &egui::FullOutput, words: &str) -> egui::Pos2 {
    out.shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{words} is drawn"))
}

/// One frame of the sheet at `time` seconds with `events`.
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

#[test]
fn a_jog_button_held_past_a_click_keeps_moving_and_a_tap_makes_a_step() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (s, asked, answer) = at_match();
    app.stands.setup = Some(s);
    // The first frames size the sheet and fade it in.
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
    // A tap: press and release in one frame still makes its step.
    at(&mut app, &ctx, 2.5, vec![button(p, true), button(p, false)]);
    let step_deg = JOG_STEPS_DEG[1];
    assert_eq!(
        asks(&asked),
        vec![Ask::Hold {
            role: Role::Rotation,
            step_deg,
            speed: Speed::Medium
        }]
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
        "Tilt the watch so the clamp comes toward you (↑ key). At 6D the dial turns to face \
         your left; at 3D, to face up."
    );
    let crown = jogs(PositionNames::Crown);
    assert!(
        crown[1].2[0]
            .1
            .contains("At CR the dial turns to face your right; at CD, to face down."),
        "{}",
        crown[1].2[0].1
    );
    for (_, _, ways) in down.iter().chain(crown.iter()).chain(teach_jogs().iter()) {
        for (_, hint) in ways {
            for banned in ["as you look", "rest", "Dial Left", "Dial Right"] {
                assert!(!hint.contains(banned), "{hint}");
            }
            assert!(hint.ends_with("key)") || hint.contains("key)."), "{hint}");
        }
    }
}

/// The drawing takes most of a big window, so the person can match small
/// details (#3216), and the sheet still fits a small one.
#[test]
fn the_drawing_takes_most_of_a_big_window_and_the_sheet_fits_a_small_one() {
    // The sheet's margins and its rows other than the drawing.
    let chrome = Vec2::new(24.0, 330.0);
    let big = Vec2::new(2560.0, 1440.0);
    let d = drawing_fit(big, chrome);
    let sheet = d + chrome;
    assert!(sheet.x * sheet.y > 0.5 * big.x * big.y, "{d:?}");
    assert!(sheet.x <= big.x && sheet.y <= big.y, "{d:?}");
    for window in [Vec2::new(1000.0, 700.0), Vec2::new(800.0, 600.0)] {
        let d = drawing_fit(window, chrome);
        assert!(d.x >= SETUP_W && d.y >= DRAWING_MIN_H, "{window:?}: {d:?}");
        assert!((d + chrome).y <= window.y, "{window:?}: {d:?}");
    }
    // Too short for the sheet's rows: the drawing keeps its least size
    // (Vernon 322 on #3223).
    let d = drawing_fit(Vec2::new(800.0, 400.0), chrome);
    assert_eq!(d, Vec2::new(SETUP_W, DRAWING_MIN_H));
    // Tall and narrow: no taller than its shape allows.
    let d = drawing_fit(Vec2::new(800.0, 1440.0), chrome);
    assert!(d.y <= d.x * DRAWING_TALL, "{d:?}");
    assert!(d.y < 1000.0, "{d:?}");
}
