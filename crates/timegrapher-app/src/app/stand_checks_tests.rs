//! Set Up's sheet past Match, the test standing in for its stand's
//! thread: Check moves each servo and back, Yes goes on, the other way
//! moves it again, Something Else goes back to Motors; Copy goes to
//! Match with the other stand's limits typed in; a stand outside its
//! limits is jogged back before Motors; Finish marks the stand set up.

use super::*;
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

/// The sheet at Match, servos on bus IDs 1 and 2, nothing running.
fn at_match() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    done(&mut s, &answer);
    s.answered(0, Did::Tilted);
    done(&mut s, &answer);
    s.answered(1, Did::Turned);
    done(&mut s, &answer);
    assert_eq!(s.step, Step::Match);
    asks(&asked);
    (s, asked, answer)
}

/// The sheet once it matches, Check not yet pressed.
fn matched() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = at_match();
    s.ask(Ask::Match, Busy::Matching);
    done(&mut s, &answer);
    assert_eq!(s.step, Step::Matched);
    asks(&asked);
    (s, asked, answer)
}

/// Check asks what the move did as seen from the front, so its drawing
/// starts from the drawing's own view, however Match's was turned
/// (Walter 227 on #3223).
#[test]
fn check_draws_from_the_home_view_whatever_match_was_turned_to() {
    let (mut s, _asked, _answer) = matched();
    let ctx = egui::Context::default();
    let mut drawing = StandDrawing::new(&ctx);
    let home = drawing.view();
    drawing.drag(Vec2::new(200.0, 40.0));
    assert_ne!(drawing.view(), home);
    s.drawing = Some(drawing);
    s.check(0);
    assert_eq!(s.drawing.as_ref().map(StandDrawing::view), Some(home));
}

#[test]
fn check_moves_rotation_then_tilt_then_limits() {
    let (mut s, asked, answer) = matched();
    s.check(0);
    assert_eq!(asks(&asked), vec![Ask::Check(Role::Rotation)]);
    s.seen(Role::Rotation, Seen::Yes);
    assert!(asks(&asked).is_empty(), "no answer while it moves");
    done(&mut s, &answer);
    assert_eq!((s.step, s.busy), (Step::Check(0), None));
    s.seen(Role::Rotation, Seen::Yes);
    assert_eq!(asks(&asked), vec![Ask::Seen(Role::Rotation, Seen::Yes)]);
    done(&mut s, &answer);
    assert_eq!(asks(&asked), vec![Ask::Check(Role::Tilt)]);
    assert_eq!(s.step, Step::Check(1));
    done(&mut s, &answer);
    s.seen(Role::Tilt, Seen::Yes);
    done(&mut s, &answer);
    // Then Limits: no Reach step (plan #3198).
    assert_eq!(asks(&asked), vec![Ask::Seen(Role::Tilt, Seen::Yes)]);
    assert_eq!((s.step, s.busy), (Step::Limits, None));
}

#[test]
fn the_other_way_moves_it_again_and_something_else_goes_back_to_motors() {
    let (mut s, asked, answer) = matched();
    s.check(0);
    done(&mut s, &answer);
    s.seen(Role::Rotation, Seen::OtherWay);
    done(&mut s, &answer);
    assert_eq!(
        asks(&asked),
        vec![
            Ask::Check(Role::Rotation),
            Ask::Seen(Role::Rotation, Seen::OtherWay),
            Ask::Check(Role::Rotation),
        ]
    );
    assert_eq!(s.step, Step::Check(0));
    done(&mut s, &answer);
    s.seen(Role::Rotation, Seen::SomethingElse);
    done(&mut s, &answer);
    assert_eq!(
        asks(&asked),
        vec![Ask::Seen(Role::Rotation, Seen::SomethingElse), Ask::Show(1)]
    );
    assert_eq!(s.step, Step::Motors(0));
    assert_eq!(s.did, [None, None]);
}

const COPIED: StandLimits = StandLimits {
    rotation: [-135.0, 180.0],
    tilt: [-95.0, 95.0],
};

#[test]
fn a_copy_goes_to_match_with_its_limits_typed_in() {
    let (mut s, _asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    s.ask(
        Ask::Copy(serde_json::from_str(r#"{"controller":{"sim":2},"bus_ids":[1,2]}"#).unwrap()),
        Busy::Copying,
    );
    let roles = Roles {
        rotation: 2,
        tilt: 1,
    };
    answer
        .send(Answer::Copied(Ok(Copied {
            roles,
            limits: COPIED,
        })))
        .unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Match, None));
    assert_eq!(s.ends.limits(), Some(COPIED));
    // A refusal stays where it was and says why.
    answer
        .send(Answer::Copied(Err("that stand isn't set up".into())))
        .unwrap();
    s.poll();
    assert_eq!(s.fault.as_deref(), Some("That stand isn't set up."));
}

#[test]
fn typed_limits_take_signs_and_degrees() {
    let mut ends = Ends::from(COPIED);
    assert_eq!(ends.limits(), Some(COPIED));
    ends.text[0] = ["−135°".into(), " +180 ".into()];
    assert_eq!(ends.limits(), Some(COPIED));
    ends.text[1][0] = "-95.5".into();
    assert_eq!(ends.limits().map(|l| l.tilt), Some([-95.5, 95.0]));
    ends.text[1][1] = "far".into();
    assert_eq!(ends.limits(), None);
    ends.set(1, 1, 42.25);
    assert_eq!(ends.text[1][1], "42.3");
    ends.set(1, 1, 95.0);
    assert_eq!(ends.text[1][1], "95");
    ends.set(0, 0, -0.04);
    assert_eq!(ends.text[0][0], "0");
    assert_eq!(Ends::default().limits(), None);
}

/// Vernon 312 on #3201: a new sheet's limits are the reference stand's,
/// exact through the fields (−163.75, not −163.8), so their gap is the
/// whole 10° and the reach check takes them: Finish can be pressed.
#[test]
fn a_new_sheet_starts_from_the_reference_limits() {
    let (s, _asked, _answer) = StandSetup::new("t".into());
    assert_eq!(
        s.ends.text[0],
        ["−163.75".to_string(), "186.25".to_string()]
    );
    assert_eq!(s.ends.text[1], ["−90".to_string(), "90".to_string()]);
    let limits = s.ends.limits();
    assert_eq!(limits, Some(StandLimits::REFERENCE));
    assert!(reach(&limits.unwrap(), PositionNames::Crown).is_ok());
}

#[test]
fn a_stand_outside_its_limits_is_jogged_back_before_motors() {
    let (mut s, asked, answer) = StandSetup::new("t".into());
    let words = "Stand A is outside its limits, probably turned by hand while off. \
                 Press Clockwise to bring the rotation back between them.";
    answer
        .send(Answer::Outside(Ok(Some(words.into()))))
        .unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Outside, None));
    assert!(asks(&asked).is_empty(), "nothing moves by itself");
    assert_eq!(s.outside.as_deref(), Some(words));
    // A jog done, the sheet looks again.
    s.busy = Some(Busy::Jogging);
    done(&mut s, &answer);
    assert_eq!(asks(&asked), vec![Ask::Outside]);
    answer.send(Answer::Outside(Ok(None))).unwrap();
    s.poll();
    assert_eq!(
        (s.step, s.busy, s.outside.as_deref()),
        (Step::Outside, None, None)
    );
    s.show(0);
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
    // A stand between its limits goes straight to Motors.
    let (mut s, asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Outside(Ok(None))).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::Motors(0));
    assert_eq!(asks(&asked), vec![Ask::Show(1)]);
}

/// Stand `n` on a simulated controller, servos on bus IDs 1 and 2.
fn sim_stand(n: usize) -> StandId {
    serde_json::from_str(&format!(
        r#"{{"controller":{{"sim":{n}}},"bus_ids":[1,2]}}"#
    ))
    .unwrap()
}

#[test]
fn finish_marks_the_stand_set_up_and_says_what_its_limits_miss() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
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
    let (mut s, _asked, answer) = matched();
    s.id = Some(sim_stand(1));
    s.step = Step::Limits;
    let missed = "Rotation needs to reach 12D (+180°). Your limits stop at +170°.";
    answer
        .send(Answer::Finished(Ok(vec![missed.into()])))
        .unwrap();
    app.stands.setup = Some(s);
    // Rest named as the user names positions (Hugh 149).
    app.position_names = PositionNames::Crown;
    let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    // The first frame sizes the sheet; the next paints it.
    let out = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    spot(
        &out,
        "The limits are kept and the stand is back at CR. It is set up.",
    );
    let s = app.stands.setup.as_ref().expect("still open");
    assert_eq!(
        (s.step, s.missed.clone()),
        (Step::Finished, vec![missed.to_string()])
    );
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

#[test]
fn check_and_limits_fit_a_short_window() {
    for step in [Step::Check(0), Step::Check(1), Step::Limits, Step::Finished] {
        let ctx = themed();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (mut s, _asked, _answer) = matched();
        s.step = step;
        s.ends = Ends::from(COPIED);
        s.angles = Some([12.5, -3.0]);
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
        assert!(
            small.contains_rect(sheet),
            "{step:?}: {sheet:?} in {small:?}"
        );
    }
}

/// Check's drawing is sized to the window as Match's is: after a big
/// window, a smaller one still holds the whole sheet (Vernon 322 on
/// #3223).
#[test]
fn check_follows_the_window_down_after_a_big_one() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, _asked, _answer) = matched();
    s.step = Step::Check(0);
    app.stands.setup = Some(s);
    let mut sheet = egui::Rect::NOTHING;
    for size in [Vec2::new(2560.0, 1440.0), Vec2::new(1000.0, 700.0)] {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.stand_setup_dialog(ctx));
            sheet = ctx
                .memory(|m| m.area_rect(egui::Id::new("set up a stand")))
                .expect("the sheet is shown");
        }
        if size.x > 2000.0 {
            assert!(sheet.width() > 1000.0, "{sheet:?}: not sized to the window");
        } else {
            assert!(screen.contains_rect(sheet), "{sheet:?} in {screen:?}");
        }
    }
}

/// Where `words` are drawn in `out`.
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

/// A press and let-go of the primary button at `pos`.
fn click(pos: egui::Pos2) -> Vec<egui::Event> {
    [true, false]
        .map(|pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        })
        .to_vec()
}

#[test]
fn the_copy_menu_shows_over_the_sheet_and_copies() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let found = |n| FoundStand {
        id: sim_stand(n),
        name: format!("Stand {n}"),
        detail: String::new(),
        set_up: n == 2,
    };
    app.stands.found = Some(Found {
        stands: vec![found(1), found(2)],
        ..Default::default()
    });
    let (mut s, asked, answer) = StandSetup::new("t".into());
    answer
        .send(Answer::Kept {
            copies: vec![sim_stand(2)],
            limits: None,
        })
        .unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    done(&mut s, &answer);
    asks(&asked);
    app.stands.setup = Some(s);
    let mut frame = |t: f64, events| {
        let input = egui::RawInput {
            time: Some(t),
            events,
            ..crate::app::tests::screen()
        };
        ctx.run(input, |ctx| app.stand_setup_dialog(ctx))
    };
    let out = (0..4).map(|k| frame(0.1 * f64::from(k), vec![])).last();
    let menu = spot(&out.unwrap(), "Copy From Another Stand…");
    frame(0.5, click(menu));
    // A few frames on, the menu is still above the sheet.
    let out = (0..4)
        .map(|k| frame(0.6 + 0.1 * f64::from(k), vec![]))
        .last();
    let item = spot(&out.unwrap(), "Stand 2");
    frame(1.0, click(item));
    assert_eq!(asks(&asked), vec![Ask::Copy(sim_stand(2))]);
}

/// Limits names each end as its jog button does (stand vocabulary,
/// section 5b), never Low and High, and its words name 6D in the user's
/// Position Names: from the front, + clockwise, tilt + the clamp toward
/// you.
#[test]
fn limits_name_each_end_by_its_way_and_6d_in_the_users_names() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (mut s, _asked, _answer) = matched();
    s.step = Step::Limits;
    s.ends = Ends::from(COPIED);
    s.angles = Some([12.5, -3.0]);
    app.stands.setup = Some(s);
    app.position_names = PositionNames::HourDown;
    let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    let out = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    let texts: Vec<String> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect();
    let drawn = |w: &str| texts.iter().filter(|t| *t == w).count();
    // Each end's label, and its jog button.
    for w in [
        "Anticlockwise",
        "Clockwise",
        "Clamp Away From You",
        "Clamp Toward You",
    ] {
        assert_eq!(drawn(w), 2, "{w} in {texts:?}");
    }
    for w in ["Low", "High", "Dial Left", "Dial Right"] {
        assert_eq!(drawn(w), 0, "{w} in {texts:?}");
    }
    let words = texts.iter().find(|t| t.starts_with("Jog each servo"));
    let words = words.expect("Limits' words");
    assert!(words.contains("Angles are from 6D: rotation + clockwise, as seen from the front; tilt + with the clamp toward you."), "{words}");
    assert!(!words.contains("rest"), "{words}");
}
