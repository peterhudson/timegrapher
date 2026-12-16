//! Set Up's Reach step (#3099, Norm 201), with the test standing in for
//! the stand's thread: the held state is drawn and read back; only the
//! rotation jogs, at Slow and at most 1° a step; Next waits for both ways
//! and then leaves the step; a wound cable says what to do; and the
//! confirm prompt shows the held state, asks no one to turn anything by
//! hand, and offers guarded jogs while the cable wind isn't known.

use super::*;
use crate::app::tests::themed;

fn asks(asked: &Receiver<Ask>) -> Vec<Ask> {
    asked.try_iter().collect()
}

/// A sheet on the Reach step, servos on bus IDs 1 and 2, the rotation
/// held at +340° with no full turn, the tilt at 0°; nothing kept yet.
fn at_reach() -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
    let (mut s, asked, answer) = StandSetup::new("Set Up Stand A · Station 1".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    asks(&asked);
    s.busy = None;
    s.step = Step::Reach;
    answer.send(Answer::At(Some([340.0, 0.0]))).unwrap();
    answer
        .send(Answer::Held {
            angles: Some([340.0, 0.0]),
            wound: None,
            guarded: true,
            edge: None,
        })
        .unwrap();
    s.poll();
    (s, asked, answer)
}

/// The sheet drawn in a window of `size` a few frames; the texts it shows,
/// its rect and the window's.
/// (The test app names positions in Crown names: 6 down is "CR".)
fn drawn(app: &mut TimegrapherApp, size: Vec2) -> (Vec<String>, egui::Rect, egui::Rect) {
    let ctx = themed();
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

fn app_with(s: StandSetup) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stands.setup = Some(s);
    app
}

#[test]
fn reach_reads_back_the_held_state_and_jogs_only_the_rotation_slowly() {
    let (s, _asked, _answer) = at_reach();
    let mut app = app_with(s);
    let (texts, sheet, screen) = drawn(&mut app, Vec2::new(800.0, 600.0));
    assert!(screen.contains_rect(sheet), "{sheet:?} in {screen:?}");
    for words in [
        "Reach",
        "Read: rotation +340° (0 full turns), tilt 0°.",
        "Anticlockwise",
        "Clockwise",
        "Reach Here",
        "Next",
        "Slow",
        "0.1°",
        "1°",
    ] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    // Toward a taut cable, Slow and small steps only, and no tilt row.
    for words in ["Medium", "Fast", "5°", "15°", "Tilt", "Clamp Toward You"] {
        assert!(!texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    // A step or speed chosen before is brought inside the guard.
    let s = app.stands.setup.as_ref().unwrap();
    assert_eq!((s.jog_step, s.speed), (1.0, Speed::Slow));
}

#[test]
fn a_held_jog_on_the_reach_step_goes_slowly_a_degree_at_most() {
    let (mut s, asked, _answer) = at_reach();
    s.jog_step = JOG_STEPS_DEG[3];
    s.speed = Speed::Fast;
    s.press(Role::Rotation, 1.0, By::Button);
    assert_eq!(
        asks(&asked),
        vec![Ask::Hold {
            role: Role::Rotation,
            step_deg: 1.0,
            speed: Speed::Slow
        }]
    );
}

#[test]
fn next_waits_for_both_ways_then_goes_on_to_limits() {
    let (s, asked, answer) = at_reach();
    let mut app = app_with(s);
    let press_next = |app: &mut TimegrapherApp| {
        let ctx = themed();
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
        let next = (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Next" => {
                    Some(t.pos + t.galley.rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("Next is drawn");
        for pressed in [true, false] {
            let mut i = input();
            i.events = vec![egui::Event::PointerButton {
                pos: next,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }];
            let _ = ctx.run(i, |ctx| app.stand_setup_dialog(ctx));
        }
    };
    answer
        .send(Answer::Reached(Ok([None, Some(340.0)])))
        .unwrap();
    press_next(&mut app);
    assert!(asks(&asked).is_empty(), "one way only: Next is greyed");
    answer
        .send(Answer::Reached(Ok([Some(340.0), Some(340.0)])))
        .unwrap();
    press_next(&mut app);
    assert_eq!(asks(&asked), vec![Ask::ReachStep(false)]);
    answer.send(Answer::Done(Ok(()))).unwrap();
    let s = app.stands.setup.as_mut().unwrap();
    s.poll();
    assert_eq!((s.step, s.busy), (Step::Limits, None));
}

#[test]
fn a_cable_wound_a_full_turn_says_to_jog_back_and_limits_show_the_reach() {
    let (mut s, _asked, answer) = at_reach();
    let wound =
        "The tilt cable is wound 400° clockwise from 6 down, as seen from the front (1 full \
                 turn and 40°). Jog the rotation back to 6 down the way it came before you keep a \
                 reach or limits.";
    answer
        .send(Answer::Held {
            angles: Some([400.0, 0.0]),
            wound: Some(wound.into()),
            guarded: true,
            edge: None,
        })
        .unwrap();
    answer
        .send(Answer::Reached(Ok([Some(340.0), Some(350.0)])))
        .unwrap();
    s.poll();
    let mut app = app_with(s);
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    assert!(texts.iter().any(|t| t == wound), "{texts:?}");
    assert!(
        (texts.iter()).any(|t| t == "Read: rotation +400° (1 full turn), tilt 0°."),
        "{texts:?}"
    );
    // Limits keeps the reach in words, with no Reach Here of its own.
    let s = app.stands.setup.as_mut().unwrap();
    s.step = Step::Limits;
    s.guarded = false;
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    let kept = "Reach from CR, as seen from the front: anticlockwise 340°, clockwise 350°.";
    assert!(texts.iter().any(|t| t == kept), "{texts:?}");
    assert!(texts.iter().any(|t| t == wound), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Reach Here"), "{texts:?}");
}

#[test]
fn the_confirm_prompt_draws_the_held_state_and_asks_for_no_hand_turn() {
    let (mut s, _asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    s.busy = None;
    s.confirm = Some(WindQuestion {
        words: "The tilt cable's wind was kept at +340°. Is the stand like the drawing?".into(),
        choices: Vec::new(),
    });
    answer
        .send(Answer::Held {
            angles: Some([340.0, 0.0]),
            wound: None,
            guarded: false,
            edge: None,
        })
        .unwrap();
    s.poll();
    let mut app = app_with(s);
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    for words in [
        "Read: rotation +340° (0 full turns), tilt 0°.",
        "It's at CR, Cable Unwound",
    ] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    assert!(
        !texts.iter().any(|t| t.contains("Check your stand")),
        "core's question heads it (Hugh 177)"
    );
    // Not known: guarded jogs of the rotation, under the words.
    let s = app.stands.setup.as_mut().unwrap();
    s.confirm = None;
    s.held_at = None;
    s.not_known = Some("The tilt cable's wind isn't known.".into());
    s.guarded = true;
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    for words in [
        "Anticlockwise",
        "Clockwise",
        "Slow",
        "It's at CR, Cable Unwound",
    ] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    for words in ["Fast", "15°", "Tilt"] {
        assert!(!texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
}

/// Norm 201, acceptance 6: no Set Up text asks anyone to turn a servo or
/// the head by hand (the manual joints aside).
#[test]
fn no_set_up_text_asks_for_a_hand_turn() {
    for src in [
        include_str!("stand_setup.rs"),
        include_str!("stand_checks.rs"),
        include_str!("stand_teach.rs"),
        include_str!("stand_reach.rs"),
    ] {
        for line in src.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let l = line.to_lowercase();
            let asks = ["by hand", "rotate the head", "rotated it by"]
                .iter()
                .any(|w| l.contains(w));
            assert!(!asks || l.contains("turned by hand while off"), "{line}");
        }
    }
}

#[test]
fn reach_words_name_the_ways_from_the_front_or_by_sign_when_built_differently() {
    let usual = "Jog the rotation slowly clockwise, as seen from the front, until the tilt cable \
                 is just taut, then press Reach Here. Then do the same anticlockwise. Here a jog \
                 goes at Slow, at most 1° a step, and stops if the cable pulls.";
    let (mut s, _asked, answer) = at_reach();
    answer
        .send(Answer::Reached(Ok([None, Some(340.0)])))
        .unwrap();
    s.poll();
    let mut app = app_with(s);
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    let line = "Reach from CR, as seen from the front: anticlockwise not yet, clockwise 340°.";
    for words in [usual, line] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    let differently = "Jog the rotation slowly with + until the tilt cable is just taut, then \
                       press Reach Here. Then do the same with −. Here a jog goes at Slow, at \
                       most 1° a step, and stops if the cable pulls.";
    app.stands.setup.as_mut().unwrap().differently = true;
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    let line = "Reach from where teaching started: with − not yet, with + 340°.";
    for words in [differently, line, "−", "+"] {
        assert!(texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
    for words in [usual, "Clockwise", "Anticlockwise"] {
        assert!(!texts.iter().any(|t| t == words), "{words} in {texts:?}");
    }
}

#[test]
fn at_the_edge_of_the_jog_the_sheet_says_why_it_goes_no_further() {
    let edge = "Here the rotation goes no further than 350° from CR this way. If the tilt cable \
                isn't taut yet, press Reach Here to keep 350°.";
    let (mut s, _asked, answer) = at_reach();
    answer
        .send(Answer::Held {
            angles: Some([350.0, 0.0]),
            wound: None,
            guarded: true,
            edge: Some(edge.into()),
        })
        .unwrap();
    s.poll();
    let mut app = app_with(s);
    let (texts, _, _) = drawn(&mut app, Vec2::new(1000.0, 1000.0));
    assert!(texts.iter().any(|t| t == edge), "{texts:?}");
}

#[test]
fn the_confirm_prompt_puts_the_question_just_above_its_answers() {
    let (mut s, _asked, answer) = StandSetup::new("t".into());
    answer.send(Answer::Opened(Ok([1, 2]))).unwrap();
    s.poll();
    s.busy = None;
    let question = "The tilt cable's wind was kept at +340°. Is the stand like the drawing?";
    s.confirm = Some(WindQuestion {
        words: question.into(),
        choices: Vec::new(),
    });
    answer
        .send(Answer::Held {
            angles: Some([340.0, 0.0]),
            wound: None,
            guarded: false,
            edge: None,
        })
        .unwrap();
    s.poll();
    let mut app = app_with(s);
    let ctx = themed();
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
    let y = |words: &str| {
        (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == words => Some(t.pos.y),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{words} is drawn"))
    };
    let read = y("Read: rotation +340° (0 full turns), tilt 0°.");
    let asked = y(question);
    let button = y("It's at CR, Cable Unwound");
    assert!(read < asked && asked < button, "{read} {asked} {button}");
}

/// On Reach with the held state not known, no drawing shows, so the
/// sheet stays its own width and doesn't grow frame by frame toward the
/// window's size (Vernon 322 on #3223); once known, the drawing takes
/// the room.
#[test]
fn reach_with_no_held_state_keeps_the_sheet_its_own_size() {
    let (mut s, _asked, _answer) = at_reach();
    s.held_at = None;
    let mut app = app_with(s);
    let size = Vec2::new(2560.0, 1440.0);
    let (_, sheet, _) = drawn(&mut app, size);
    assert!(sheet.width() < SETUP_W + 60.0, "{sheet:?}");
    let first = sheet;
    let (_, again, _) = drawn(&mut app, size);
    assert_eq!(again.size(), first.size(), "the sheet grew");
    let (mut s, _asked, _answer) = at_reach();
    s.drawing_size = Vec2::new(SETUP_W, DRAWING_MIN_H);
    let mut app = app_with(s);
    let (_, sheet, _) = drawn(&mut app, size);
    assert!(sheet.width() > 1000.0, "{sheet:?}");
}
