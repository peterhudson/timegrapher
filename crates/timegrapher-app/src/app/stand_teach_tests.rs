//! Set Up's Teach step (S8), with the test standing in for the stand's
//! thread: My Stand Is Built Differently leads from Motors through Reach
//! to Teach; Save
//! Here asks for its position and the row shows it saved; Finish waits for
//! one; a stand taught before opens with it chosen; and the sheet shows the
//! rows and fits a short window.

use super::*;
use crate::app::tests::themed;
use timegrapher_core::stand::pairing::{Found, FoundStand};
use timegrapher_core::stand::setup::TAUGHT;

/// A sheet whose stand opened with servos on bus IDs 1 and 2, the test
/// holding the thread's ends; `taught` if it was taught before.
fn opened(taught: bool) -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = StandSetup::new("Set Up Stand A · Station 1".into());
    answer.send(Answer::WasTaught(taught)).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    (s, asked, answer)
}

fn asks(asked: &Receiver<Ask>) -> Vec<Ask> {
    asked.try_iter().collect()
}

/// Both Motors answers given, and the thread done with each ask.
fn motors_answered(s: &mut StandSetup, answer: &Sender<Answer>) {
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(0, Did::Tilted);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    s.answered(1, Did::Turned);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
}

/// No position saved yet.
fn none_saved() -> Vec<TaughtRow> {
    (TAUGHT.iter())
        .map(|&position| TaughtRow {
            position,
            angles: None,
        })
        .collect()
}

/// Teaching started: the Reach step, both ways kept there, then Next on
/// to Teach (#3099).
fn through_reach(s: &mut StandSetup, answer: &Sender<Answer>) {
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Reach, None));
    let reach = [Some(340.0), Some(340.0)];
    answer.send(Answer::Reached(Ok(reach))).unwrap();
    s.poll();
    s.enter(Step::Teach);
    answer.send(Answer::Done(Ok(()))).unwrap();
}

/// The sheet at Teach, nothing running, no position saved.
fn at_teach() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = opened(false);
    s.differently = true;
    motors_answered(&mut s, &answer);
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    through_reach(&mut s, &answer);
    answer.send(Answer::Taught(none_saved())).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Teach, None));
    asks(&asked);
    (s, asked, answer)
}

#[test]
fn built_differently_goes_from_motors_through_reach_to_teach() {
    let (mut s, asked, answer) = opened(false);
    assert!(!s.differently, "the reference design unless chosen");
    s.differently = true;
    motors_answered(&mut s, &answer);
    assert_eq!(
        asks(&asked),
        vec![
            Ask::Show(1),
            Ask::Show(2),
            Ask::KeepRoles(Roles {
                rotation: 2,
                tilt: 1
            }),
            Ask::BuiltDifferently,
        ],
        "teaching starts once the roles are kept"
    );
    assert_eq!(s.busy, Some(Busy::Starting));
    answer.send(Answer::Done(Ok(()))).unwrap();
    s.poll();
    // The reach is recorded first, its jogs guarded (Norm 201).
    assert_eq!(asks(&asked), vec![Ask::ReachStep(true)]);
    through_reach(&mut s, &answer);
    assert_eq!(asks(&asked), vec![Ask::ReachStep(false)]);
    s.poll();
    assert_eq!(s.step, Step::Teach);
    // Not chosen: Match, as before.
    let (mut s, asked, answer) = opened(false);
    motors_answered(&mut s, &answer);
    assert!(!asks(&asked).contains(&Ask::BuiltDifferently));
    assert_eq!(s.step, Step::Match);
}

#[test]
fn a_stand_taught_before_opens_built_differently() {
    let (s, _asked, _answer) = opened(true);
    assert!(s.differently);
}

#[test]
fn save_here_asks_for_its_position_and_the_row_says_saved() {
    let (mut s, asked, answer) = at_teach();
    s.ask(Ask::Teach(Position::H3), Busy::Saving(Position::H3));
    assert_eq!(asks(&asked), vec![Ask::Teach(Position::H3)]);
    let mut rows = none_saved();
    let k = TAUGHT.iter().position(|p| *p == Position::H3).unwrap();
    rows[k].angles = Some([-90.0, 0.0]);
    answer.send(Answer::Done(Ok(()))).unwrap();
    answer.send(Answer::Taught(rows)).unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Teach, None));
    assert_eq!(row_words(&s.taught[k]), "Saved · Rotation −90°, Tilt 0°");
    assert_eq!(row_words(&s.taught[0]), "Not yet");
}

#[test]
fn finish_keeps_them_and_names_what_isnt_taught() {
    let (mut s, asked, answer) = at_teach();
    s.ask(Ask::FinishTaught(PositionNames::HourUp), Busy::Finishing);
    assert_eq!(asks(&asked), vec![Ask::FinishTaught(PositionNames::HourUp)]);
    let missed = vec!["CH isn't taught, so the stand can't turn the watch to it.".to_string()];
    answer.send(Answer::Finished(Ok(missed.clone()))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::Finished);
    assert_eq!(s.missed, missed);
}

/// The texts one frame of the sheet draws, in a window `size` big.
fn drawn(s: StandSetup, size: Vec2) -> (Vec<String>, egui::Rect, egui::Rect) {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands.setup = Some(s);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut texts = Vec::new();
    let mut sheet = egui::Rect::NOTHING;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.stand_setup_dialog(ctx));
        texts = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        sheet = ctx
            .memory(|m| m.area_rect(egui::Id::new("set up a stand")))
            .expect("the sheet is shown");
    }
    (texts, sheet, screen)
}

#[test]
fn teach_shows_a_row_per_position_and_fits_a_short_window() {
    let (s, _asked, _answer) = at_teach();
    let (texts, sheet, screen) = drawn(s, Vec2::new(800.0, 600.0));
    assert!(screen.contains_rect(sheet), "{sheet:?} in {screen:?}");
    for words in [
        "Motors",
        "Teach",
        "Save Here",
        "Not yet",
        "Finish",
        "−",
        "+",
    ] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    for words in ["Clockwise", "Clamp Toward You"] {
        assert!(
            !texts.iter().any(|t| t == words),
            "{words}: Match's words only"
        );
    }
    assert!(!texts.iter().any(|t| t == "Match"), "no Match step");
}

#[test]
fn finish_waits_for_a_position_saved() {
    let ctx = themed();
    let (s, asked, _answer) = at_teach();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands.setup = Some(s);
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1000.0, 1000.0),
        )),
        ..Default::default()
    };
    let mut out = ctx.run(input(), |ctx| app.stand_setup_dialog(ctx));
    for _ in 0..3 {
        out = ctx.run(input(), |ctx| app.stand_setup_dialog(ctx));
    }
    let finish = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Finish" => {
                Some(t.pos + t.galley.rect.center().to_vec2())
            }
            _ => None,
        })
        .expect("Finish is drawn");
    for pressed in [true, false] {
        let mut i = input();
        i.events = vec![egui::Event::PointerButton {
            pos: finish,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }];
        let _ = ctx.run(i, |ctx| app.stand_setup_dialog(ctx));
    }
    assert!(asks(&asked).is_empty(), "nothing saved: Finish is greyed");
}

#[test]
fn a_taught_stand_outside_its_limits_shows_teachs_jog_words() {
    let (mut s, _asked, answer) = StandSetup::new("t".into());
    answer
        .send(Answer::Outside(Ok(Some(
            "Stand A is outside its limits, probably turned by hand while off. Press − to bring \
             the tilt back between them."
                .into(),
        ))))
        .unwrap();
    answer.send(Answer::WasTaught(true)).unwrap();
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    assert_eq!(s.step, Step::Outside);
    let (texts, _, _) = drawn(s, Vec2::new(1000.0, 1000.0));
    assert!(texts.iter().any(|t| t == "+"), "{texts:?}");
    for words in ["Clamp Away From You", "Clockwise"] {
        assert!(!texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
}

#[test]
fn a_stand_closed_while_taught_again_is_not_set_up() {
    // Walter 189: a finished taught stand reopened and closed at Teach is
    // kept as being taught, so its row no longer says "Set up.".
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let id: StandId = serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.stands.found = Some(Found {
        stands: vec![FoundStand {
            id: id.clone(),
            name: "Stand 1".into(),
            detail: String::new(),
            set_up: true,
        }],
        ..Default::default()
    });
    let (mut s, _asked, _answer) = at_teach();
    s.id = Some(id);
    app.stands.setup = Some(s);
    let escape = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    for events in [vec![], vec![escape]] {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.stand_setup_dialog(ctx));
    }
    assert!(app.stands.setup.is_none(), "Escape closes it");
    let row = &app.stands.found.as_ref().unwrap().stands[0];
    assert!(!row.set_up, "not set up until Finish");
}
