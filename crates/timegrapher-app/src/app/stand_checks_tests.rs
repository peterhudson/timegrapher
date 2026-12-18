//! Set Up's Try It step and after, the test standing in for its stand's
//! thread: Try It's drawing starts from its own view and its words name
//! where it turns in the user's names; a stand outside its limits is
//! jogged back before Which Motor; Finish marks the stand set up.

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
    assert!(try_text(PositionNames::HourUp).starts_with("It turns to 10H30 at the top,"));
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
    let (mut s, _asked, answer) = at_match();
    s.id = Some(sim_stand(1));
    s.step = Step::TryIt(3);
    let missed = "Rotation needs to reach 12 Down (+180°). Your limits stop at +170°.";
    answer
        .send(Answer::Finished(Ok(vec![missed.into()])))
        .unwrap();
    app.stands.setup = Some(s);
    let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    let out = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    spot(&out, "This stand is set up.");
    spot(&out, missed);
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
    let _ = ctx.run(Default::default(), |ctx| app.stand_setup_dialog(ctx));
    assert_eq!(
        app.stands.setup.as_ref().map(|s| s.step),
        Some(Step::Finished)
    );
    assert!(app.stands.pane_pose.is_none(), "{:?}", app.stands.pane_pose);
}
