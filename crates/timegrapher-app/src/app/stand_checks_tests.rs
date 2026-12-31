//! Set Up's Try It step and after, the test standing in for its stand's
//! thread: Try It's drawing starts from its own view and its words name
//! where it turns in the user's names; a stand outside its limits is
//! jogged back before Which Motor; Finish marks the stand set up and
//! closes Set Up.

use super::*;
use crate::app::stand_turn::tests::{open_fakes, UNREADY};
use crate::app::tests::themed;
use timegrapher_core::stand::pairing::{Found, FoundStand};

/// The asks sent so far.
fn asks(asked: &Receiver<Ask>) -> Vec<Ask> {
    asked.try_iter().collect()
}

/// The thread finished what was asked.
fn done(s: &mut StandSetup, answer: &Sender<Answer>) {
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
}

/// Set Up at Match, servos on bus IDs 1 and 2, nothing running.
fn at_match() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    answer.send(Answer::Shown(Ok(1))).unwrap();
    s.poll();
    s.picked(0, Saw::ClampToward);
    answer.send(Answer::Shown(Ok(1))).unwrap();
    s.poll();
    s.picked(1, Saw::Clockwise);
    done(&mut s, &answer);
    assert_eq!(s.step, Step::Match);
    asks(&asked);
    (s, asked, answer)
}

/// Try It asks what the stand did as seen from the front, so its drawing
/// starts from the drawing's own view, however Match's was turned
/// (Walter 227 on #3223).
#[test]
fn try_it_draws_from_the_home_view_whatever_match_was_turned_to() {
    let ctx = themed();
    let (mut s, _asked, answer) = at_match();
    let mut d = StandDrawing::new(&ctx);
    let home = d.view();
    d.drag(Vec2::new(120.0, 40.0));
    assert_ne!(d.view(), home);
    s.drawing = Some(d);
    s.ask(Ask::Match, Busy::Matching);
    done(&mut s, &answer);
    assert_eq!(s.step, Step::TryIt(0));
    assert_eq!(s.drawing.as_ref().unwrap().view(), home);
}

/// Try It names where it turns in the user's Position Names.
#[test]
fn try_its_words_name_where_it_turns_as_the_user_does() {
    assert_eq!(
        try_text(PositionNames::HourDown),
        "It turns to 4:30 Down, tilts the clamp toward you, then comes back. The \
         picture moves with it."
    );
    assert!(try_text(PositionNames::HourUp).starts_with("It turns to 10:30 Up,"));
}

#[test]
fn a_stand_outside_its_limits_is_jogged_back_before_which_motor() {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    let words = "Stand A is outside its limits. \
                 Press Clockwise to bring the rotation back between them.";
    answer
        .send(Answer::Outside(Ok(Some(words.into()))))
        .unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Outside, None));
    assert!(asks(&asked).is_empty(), "nothing moves by itself");
    assert_eq!(s.outside.as_deref(), Some(words));
    // A jog done, Set Up looks again.
    s.busy = Some(Busy::Jogging);
    done(&mut s, &answer);
    assert_eq!(asks(&asked), vec![Ask::Outside]);
    answer.send(Answer::Outside(Ok(None))).unwrap();
    s.poll();
    assert_eq!(
        (s.step, s.busy, s.outside.as_deref()),
        (Step::Outside, None, None)
    );
    s.ask_again();
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    // A stand between its limits goes straight to Which Motor.
    let (mut s, asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Outside(Ok(None))).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::WhichMotor(0));
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
}

/// Stand `n` on a simulated controller, servos on bus IDs 1 and 2.
fn sim_stand(n: usize) -> StandId {
    serde_json::from_str(&format!(
        r#"{{"controller":{{"sim":{n}}},"bus_ids":[1,2]}}"#
    ))
    .unwrap()
}

/// Yes, the Same Way finishes and closes Set Up: no screen of its own;
/// the station card says the stand is set up, and what its limits miss
/// under the Stand row (Hugh 205 on #3310).
#[test]
fn yes_closes_set_up_and_the_card_says_set_up_and_what_its_limits_miss() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    let stand = |n| FoundStand {
        id: sim_stand(n),
        name: format!("Stand {n}"),
        detail: String::new(),
        set_up: false,
    };
    app.stands.found = Some(Found {
        stands: vec![stand(1), stand(2)],
        ..Default::default()
    });
    let missed = "Rotation needs to reach 12 Down (+180°). Your limits stop at +170°.";
    // Finished again with nothing missed, the card says "Set up." alone.
    for (misses, caption) in [
        (vec![missed.to_string()], format!("Set up. {missed}")),
        (Vec::new(), "Set up.".to_string()),
    ] {
        let (mut s, _asked, answer) = at_match();
        s.id = Some(sim_stand(1));
        s.step = Step::TryIt(3);
        answer.send(Answer::Finished(Ok(misses))).unwrap();
        app.stands.setup = Some(s);
        let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
        assert!(app.stands.setup.is_none(), "Set Up closes at once");
        assert_eq!(app.stand_caption(0), (caption, false));
    }
    let set_up: Vec<bool> = app
        .stands
        .found
        .as_ref()
        .unwrap()
        .stands
        .iter()
        .map(|f| f.set_up)
        .collect();
    assert_eq!(set_up, [true, false]);
}

/// A click outside closes Set Up (Esc is the E-STOP alone, #3285), and
/// the stand set up before still is.
#[test]
fn a_click_outside_closes_set_up() {
    open_fakes(&Default::default());
    assert!(set_up_after_close());
}

/// #3657: a stand set up before, Which Motor answered otherwise and Set Up
/// closed there, is no longer.
#[test]
fn a_stand_closed_with_its_motors_answered_otherwise_is_not_set_up() {
    open_fakes(&Default::default());
    UNREADY.with(|u| u.set(true));
    let after = set_up_after_close();
    UNREADY.with(|u| u.set(false));
    assert!(!after);
}

/// Whether the row of a stand set up before says it is, once a click
/// outside has closed Set Up at Match.
fn set_up_after_close() -> bool {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands.found = Some(Found {
        stands: vec![FoundStand {
            id: sim_stand(1),
            name: "Stand 1".into(),
            detail: String::new(),
            set_up: true,
        }],
        ..Default::default()
    });
    let (mut s, _asked, answer) = at_match();
    // The turn to 6 Down is over: while it runs, a click only stops it.
    done(&mut s, &answer);
    s.id = Some(sim_stand(1));
    app.stands.setup = Some(s);
    let at = egui::pos2(1.0, 1.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0));
    let moved = vec![egui::Event::PointerMoved(at)];
    for events in [vec![], moved, vec![button(true)], vec![button(false)]] {
        assert!(app.stands.setup.is_some(), "open until the click");
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.stand_setup_dialog(ctx));
    }
    assert!(app.stands.setup.is_none(), "a click outside closes it");
    app.stands.found.as_ref().unwrap().stands[0].set_up
}

/// #3449: Yes, the Same Way leaves the stand at 6 down, so the card says
/// so; Set Up closed before it finishes leaves the card alone.
#[test]
fn finishing_set_up_puts_the_card_at_6_down() {
    let ctx = themed();
    for (finished, at) in [
        (true, crate::app::Position::CrownRight),
        (false, crate::app::Position::DialUp),
    ] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.station_mut().stand = Some(sim_stand(1));
        let (mut s, _asked, answer) = at_match();
        s.id = Some(sim_stand(1));
        s.step = Step::TryIt(3);
        if finished {
            answer.send(Answer::Finished(Ok(Vec::new()))).unwrap();
        }
        app.stands.setup = Some(s);
        let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
        assert_eq!(app.stands.setup.is_none(), finished);
        assert_eq!(app.shown_position(), at, "finished {finished}");
        let known = !app.stand_motion(&sim_stand(1)).lost();
        assert_eq!(known, finished);
    }
}

/// Set Up moves the stand, so from its opening the app doesn't know where
/// the stand is, until it finishes or turns back (#3449).
#[test]
fn a_stand_in_set_up_is_not_known() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.stand_motion(&sim_stand(1)).set_lost(false);
    app.open_set_up(&ctx, 0, false);
    assert!(app.stand_motion(&sim_stand(1)).lost());
}

/// The Stand pane's pose, kept from before Set Up ("Not known until Set
/// Up"), is read again once Set Up finishes, not kept until the position
/// changes (Norm 248 on #3290).
#[test]
fn finishing_set_up_makes_the_stand_pane_read_its_pose_again() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.station_mut().stand = Some(sim_stand(1));
    app.stands.pane_pose = Some((sim_stand(1), app.shown_position(), None));
    let (mut s, _asked, answer) = at_match();
    s.id = Some(sim_stand(1));
    s.step = Step::TryIt(3);
    answer.send(Answer::Finished(Ok(Vec::new()))).unwrap();
    app.stands.setup = Some(s);
    let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    assert!(app.stands.setup.is_none());
    assert!(app.stands.pane_pose.is_none(), "{:?}", app.stands.pane_pose);
}

/// Try It moves in steps of 15° and the drawing takes longer than a frame,
/// so its last picture stays until the next is made: the drawing never
/// goes blank as the stand moves.
#[test]
fn try_its_drawing_never_goes_blank_as_the_stand_moves() {
    let ctx = themed();
    let (mut s, _asked, answer) = at_match();
    s.ask(Ask::Match, Busy::Matching);
    done(&mut s, &answer);
    assert_eq!(s.step, Step::TryIt(0));
    let drawn = |s: &mut StandSetup, at: [f64; 2]| {
        answer.send(Answer::At(Some(at))).unwrap();
        s.poll();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1000.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                try_step(ui, s, 0, PositionNames::HourDown);
            });
        });
        let picture = |s: &egui::Shape| matches!(s, egui::Shape::Mesh(m) if m.texture_id != Default::default());
        out.shapes.iter().any(|c| picture(&c.shape))
    };
    crate::app::e_stop::tests::wait("nothing drawn at 6 Down", || drawn(&mut s, [0.0, 0.0]));
    let out = (1..=3).map(|k| [15.0 * f64::from(k), 0.0]);
    let tilted = (1..=3).map(|k| [45.0, 15.0 * f64::from(k)]);
    for at in out.chain(tilted) {
        assert!(drawn(&mut s, at), "blank at {at:?}");
    }
}
