use super::*;
use timegrapher_core::poise::{amplitude_factor, Point};
use timegrapher_core::poise_compare::Lacks;
use timegrapher_core::poise_correction::{Level, NoShare, ScrewSplit, Test, Trial};

fn themed() -> egui::Context {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx
}

/// The view drawn twice in a `size` square, with `input`'s balance and
/// the heavy spot named `heavy`; its shapes and what a press asked for.
fn drawn(
    input: &BalanceIn,
    heavy: Option<f64>,
    size: f32,
    events: &[Vec<egui::Event>],
) -> (
    Vec<egui::epaint::ClippedShape>,
    Option<BalanceAction>,
    egui::Rect,
) {
    let ctx = themed();
    let mut out = (Vec::new(), None, egui::Rect::NOTHING);
    let frames = events.len().max(2);
    for f in 0..frames {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::splat(size + 40.0),
            )),
            events: events.get(f).cloned().unwrap_or_default(),
            time: Some(f as f64),
            ..Default::default()
        };
        let mut action = None;
        let mut at = egui::Rect::NOTHING;
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                at = rect;
                action = balance_view(ui, (rect, None), input, heavy);
            });
        });
        out = (full.shapes, action.or(out.1), at);
    }
    out
}

/// The balance's toolbar controls drawn in a row, a frame for each of
/// `events` (two at least): their shapes and what a press asked for.
fn tools(
    input: &BalanceIn,
    events: &[Vec<egui::Event>],
) -> (Vec<egui::epaint::ClippedShape>, Option<BalanceAction>) {
    let ctx = themed();
    let mut out = (Vec::new(), None);
    for f in 0..events.len().max(2) {
        let raw = egui::RawInput {
            events: events.get(f).cloned().unwrap_or_default(),
            time: Some(f as f64),
            ..Default::default()
        };
        let mut action = None;
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                action = ui.horizontal(|ui| balance_tools(ui, input)).inner;
            });
        });
        out = (full.shapes, action.or(out.1));
    }
    out
}

fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Pos2)> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()).center(),
            )),
            _ => None,
        })
        .collect()
}

fn text_at(shapes: &[egui::epaint::ClippedShape], words: &str) -> egui::Pos2 {
    texts(shapes)
        .into_iter()
        .find(|t| t.0 == words)
        .unwrap_or_else(|| panic!("{words} in {:?}", texts(shapes)))
        .1
}

/// Where the last of `words` is drawn: an open menu's item, over a
/// toolbar that shows the same words (the Stops menu's 8, #3062 step A2).
fn last_text_at(shapes: &[egui::epaint::ClippedShape], words: &str) -> egui::Pos2 {
    texts(shapes)
        .into_iter()
        .rfind(|t| t.0 == words)
        .unwrap_or_else(|| panic!("{words} in {:?}", texts(shapes)))
        .1
}

/// The screws drawn: each circle of a screw's radius, where and filled.
fn screws(shapes: &[egui::epaint::ClippedShape]) -> Vec<(egui::Pos2, egui::Color32)> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Circle(k) if (k.radius - SCREW_R).abs() < 1e-3 => Some((k.center, k.fill)),
            _ => None,
        })
        .collect()
}

/// The screws picked out: filled in the text's colour, in either theme.
fn lit(shapes: &[egui::epaint::ClippedShape]) -> Vec<usize> {
    let text = [theme::palette(false).text, theme::palette(true).text];
    screws(shapes)
        .iter()
        .enumerate()
        .filter(|(_, s)| text.contains(&s.1))
        .map(|(i, _)| i)
        .collect()
}

fn screwed(n: usize) -> Balance {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(n).unwrap();
    b
}

fn input(balance: Option<Balance>) -> BalanceIn {
    BalanceIn {
        balance,
        from_calibre: None,
        correction: None,
        trial: None,
        can_trial: Err("not here".into()),
    }
}

fn centre(rect: egui::Rect, _input: &BalanceIn) -> egui::Pos2 {
    wheel_at(rect, None).centre
}

/// Hugh's amendment on #2672: the heavy spot named "9H at the top" hangs
/// towards the dial's 3H, which seen from the back is the crown's side,
/// at 9H there; "3H at the top" is on the far side. Every place is
/// core's `back_view_deg`: an app that mirrored nothing, or twice, fails.
#[test]
fn heavy_is_drawn_on_the_crowns_side_with_9h_at_the_top() {
    let b = input(Some(Balance::new(Kind::PlainRim)));
    for (named, crown_side) in [(270.0, true), (90.0, false)] {
        let (shapes, _, rect) = drawn(&b, Some(named), 400.0, &[]);
        let c = centre(rect, &b);
        let (heavy, light) = (text_at(&shapes, "Heavy"), text_at(&shapes, "Light"));
        assert_eq!(heavy.x < c.x - 20.0, crown_side, "{named}: {heavy:?} {c:?}");
        assert_eq!(light.x < c.x - 20.0, !crown_side, "{named}: {light:?}");
        // Beside their marks, which are level with the middle.
        assert!((heavy.y - c.y).abs() < 25.0 && (light.y - c.y).abs() < 25.0);
    }
    // The case's crown, its widest point, is on the left.
    let (shapes, _, rect) = drawn(&b, None, 400.0, &[]);
    let c = centre(rect, &b);
    let xs: Vec<f32> = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Path(p) => Some(p.points.iter().map(|q| q.x).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    let left = xs.iter().fold(f32::MAX, |a, &b| a.min(b));
    let right = xs.iter().fold(f32::MIN, |a, &b| a.max(b));
    assert!(c.x - left > right - c.x + 10.0, "{left} {right} {c:?}");
}

/// 12H at the top hangs lowest at the dial's 6H: seen from the back
/// that is 6H too, under the middle.
#[test]
fn heavy_with_12h_at_the_top_is_drawn_at_the_bottom() {
    let (shapes, _, rect) = drawn(&input(Some(screwed(4))), Some(0.0), 400.0, &[]);
    let c = centre(rect, &input(Some(screwed(4))));
    assert!(text_at(&shapes, "Heavy").y > c.y + 20.0);
    assert!(text_at(&shapes, "Light").y < c.y - 20.0);
    assert!(text_at(&shapes, "12H").y < c.y);
    // Its title is the pane's caption over it now (Hugh 129 on #2967).
    assert!(!texts(&shapes).iter().any(|t| t.0 == "Seen from the back"));
}

/// With no heavy spot named the drawing names none: the Heavy spot row
/// over the pictures says so (Hugh 129 on #2967: one fact, one place).
#[test]
fn with_no_heavy_spot_named_the_balance_is_bare() {
    let (shapes, _, _) = drawn(&input(Some(screwed(6))), None, 400.0, &[]);
    let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
    assert!(
        !words.contains(&"No heavy spot named".to_string()),
        "{words:?}"
    );
    assert!(!words.iter().any(|w| w == "Heavy" || w == "Light"));
    assert!(lit(&shapes).is_empty(), "none picked out");
}

/// Each screw is drawn and numbered 1 to N clockwise seen from the back
/// from the one nearest 12H, and those nearest the heavy spot are picked
/// out, as core's `heavy_screws` names them.
#[test]
fn the_screws_are_numbered_and_those_by_the_heavy_spot_picked_out() {
    let mut b = screwed(4);
    b.move_screw(0, 350.0);
    let (shapes, _, rect) = drawn(&input(Some(b.clone())), Some(135.0), 400.0, &[]);
    let c = centre(rect, &input(Some(b.clone())));
    let drawn_screws = screws(&shapes);
    assert_eq!(drawn_screws.len(), 4);
    // Screw 1, nearest 12H, at the top; 2 at 3H seen from the back.
    assert!(text_at(&shapes, "1").y < c.y - 20.0);
    assert!(text_at(&shapes, "2").x > c.x + 20.0);
    let lit = lit(&shapes);
    let mut want = b.heavy_screws(135.0);
    want.sort();
    assert_eq!(lit, want);
    assert!(!lit.is_empty());
}

/// A screw dragged round the rim is asked to be kept where it was let go.
#[test]
fn a_dragged_screw_is_kept_where_it_is_let_go() {
    let b = input(Some(screwed(4)));
    let (shapes, _, rect) = drawn(&b, None, 400.0, &[]);
    let start = screws(&shapes)[0].0;
    let c = centre(rect, &b);
    let r = (start - c).length();
    let end = c + Vec2::new(r, 0.0);
    let press = |p: egui::Pos2, down: bool| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed: down,
        modifiers: Default::default(),
    };
    let mid = c + Vec2::new(r * 0.7, -r * 0.7);
    let events = vec![
        vec![egui::Event::PointerMoved(start)],
        vec![press(start, true)],
        vec![egui::Event::PointerMoved(start + Vec2::new(8.0, 0.0))],
        vec![egui::Event::PointerMoved(mid)],
        vec![egui::Event::PointerMoved(end)],
        vec![press(end, false)],
        vec![],
    ];
    let (_, action, _) = drawn(&b, None, 400.0, &events);
    match action {
        Some(BalanceAction::Screw(0, deg)) => assert!((deg - 90.0).abs() < 1.0, "{deg}"),
        other => panic!("{other:?}"),
    }
}

/// A share on screws: the screws core's split names are picked out, each
/// with an arrow the trial's way and its level's name from core; on a
/// plain rim, the level is core's step's, read from the range's low end,
/// never the point.
#[test]
fn a_share_is_drawn_on_the_screws_its_split_names() {
    let b = screwed(8);
    let split = ScrewSplit {
        first_deg: b.screws_named()[2],
        first: 0.8,
        second_deg: b.screws_named()[3],
        second: 0.2,
        first_level: Some(Level::Medium),
        second_level: Some(Level::VerySmall),
    };
    let share = share_at(Some(split), None);
    let trial = KeptTrial::new(b.screws_back_deg[2], Act::TurnedIn, &b).unwrap();
    let mut inp = input(Some(screwed(4)));
    inp.correction = Some(correction(Outcome::Share(share), &trial));
    inp.trial = Some(trial);
    let (shapes, _, _) = drawn(&inp, Some(90.0), 420.0, &[]);
    let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
    assert!(
        words.contains(&"Medium".into()) && words.contains(&"Very Small".into()),
        "{words:?}"
    );
    let lit = lit(&shapes);
    // Drawn on the trial's eight screws, not the watch's four now.
    assert_eq!(screws(&shapes).len(), 8);
    assert_eq!(lit, vec![2, 3]);
}

#[test]
fn a_rim_shares_level_is_its_steps_not_its_points() {
    let mut s = share_at(None, Some(Level::Medium));
    // The point alone would read Large.
    (s.point, s.low, s.step) = (1.3, 0.62, 0.6);
    assert_eq!(Level::of(s.point), Level::Large);
    let rim = Balance::new(Kind::PlainRim);
    let trial = KeptTrial::new(0.0, Act::Removed, &rim).unwrap();
    let mut inp = input(Some(rim));
    inp.correction = Some(correction(Outcome::Share(s), &trial));
    inp.trial = Some(trial);
    let (shapes, _, _) = drawn(&inp, Some(0.0), 420.0, &[]);
    let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
    assert!(words.contains(&"Medium".into()), "{words:?}");
    assert!(!words.contains(&"Large".into()));
}

fn share_at(screws: Option<ScrewSplit>, level: Option<Level>) -> Share {
    Share {
        point: 0.9,
        low: 0.6,
        high: 1.2,
        offset_deg: 10.0,
        place_deg: 100.0,
        within_deg: 20.0,
        back_view_deg: back_view_deg(100.0),
        went_past: false,
        step: 0.6,
        screws,
        level,
        moved_off_deg: None,
    }
}

fn correction(outcome: Outcome, trial: &KeptTrial) -> Correction {
    let side = timegrapher_core::poise_compare::Side {
        wind_h: None,
        marked: None,
        positions: 8,
        amplitude_deg: Some(270.0),
    };
    Correction {
        before: side,
        after: side,
        later: None,
        trial: trial.trial(),
        outcome,
        lift_scale: Some(1.0),
        trial_chi2: Some(40.0),
        seen_chi2: 6.18,
        caveats: Vec::new(),
        text: "core's whole answer".into(),
        short_text: "Still needed: Medium".into(),
    }
}

/// An answer that is not a share (Hugh 79 on #2690): core's short form
/// in the heavy spot's row, whole, and its whole sentence in the
/// drawing's hover.
#[test]
fn an_answer_with_no_share_is_in_the_row_and_its_sentence_in_the_hover() {
    let b = screwed(4);
    let trial = KeptTrial::new(b.screws_back_deg[0], Act::TurnedIn, &b).unwrap();
    let why = NoShare::NoFit {
        test: Test::After,
        lacks: Lacks::Positions,
    };
    for (outcome, short) in [
        (Outcome::Done, "Still needed: none clear of the noise"),
        (Outcome::NotSeen, "Still needed: trial not seen"),
        (Outcome::NoShare { why }, "Still needed: can't say"),
    ] {
        let mut c = correction(outcome, &trial);
        (c.short_text, c.text) = (c.still_needed(), c.sentence());
        assert_eq!(c.short_text, short);
        let heavy = (
            "Heavy spot".to_string(),
            "6H at the top, 180 ± 12°".to_string(),
        );
        assert_eq!(
            super::super::facts_rows(heavy.clone(), Some(&c.short_text)),
            vec![heavy, ("Trial".into(), short.into())]
        );
        let mut inp = input(Some(b.clone()));
        inp.correction = Some(c.clone());
        inp.trial = Some(trial.clone());
        let (_, _, rect) = drawn(&inp, Some(0.0), 400.0, &[]);
        let over = vec![egui::Event::PointerMoved(
            centre(rect, &inp) + Vec2::new(30.0, 30.0),
        )];
        let (shapes, _, _) = drawn(&inp, Some(0.0), 400.0, &[over, vec![], vec![], vec![]]);
        let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
        assert!(words.contains(&c.text), "{short}: {words:?}");
    }
    let heavy = ("Heavy spot".to_string(), "Not stated".to_string());
    assert_eq!(super::super::facts_rows(heavy.clone(), None), vec![heavy]);
}

/// With no watch, the balance is a plain rim with nothing to set; with
/// one, its screws are drawn, and its kind, screw count and Record Trial…
/// are in the pane's toolbar, never under the drawing (Hugh 129 on #2967;
/// the toolbar's own test is in poise_layout_tests.rs).
#[test]
fn the_controls_show_only_with_a_watch() {
    let (shapes, _, _) = drawn(&input(None), Some(0.0), 400.0, &[]);
    let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
    assert!(!words
        .iter()
        .any(|w| w.contains("Record Trial") || w == "Plain Rim"));
    assert!(screws(&shapes).is_empty());
    let (shapes, _, _) = drawn(&input(Some(screwed(6))), Some(0.0), 400.0, &[]);
    let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
    for w in ["Screws", "Screw Count", "Record Trial…"] {
        assert!(!words.contains(&w.to_string()), "{w} in {words:?}");
    }
    assert_eq!(screws(&shapes).len(), 6);
}

/// Synthetic upright positions, eight 45° apart, of a heavy spot `u`
/// (s/d at a small swing) hanging lowest with `deg` at the top.
fn state(u: f64, deg: f64) -> State {
    let points = (0..8)
        .map(|i| {
            let a = 45.0 * i as f64;
            let f = amplitude_factor(270.0);
            Point {
                angle_deg: a,
                rate_s_per_day: 5.0 + f * u * (a - deg).to_radians().cos(),
                rate_se: Some(0.3),
                amplitude_deg: Some(270.0),
                amplitude_se: Some(1.0),
            }
        })
        .collect();
    State {
        wind_h: None,
        marked: None,
        points,
    }
}

/// A trial kept with a test's take is read back as the trial core's
/// answer is worked out from, and the dialog's place names its screw.
#[test]
fn a_recorded_trial_is_kept_with_its_take() {
    let base = std::env::temp_dir().join(format!("otg-app-trial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let a = lib.add(&library::Watch::new("Screwed")).unwrap();
    let other = lib.add(&library::Watch::new("Other")).unwrap();
    drop(lib);
    let dir = a.join(library::TAKES).join("t1");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    let b = screwed(4);
    let d = TrialDialog {
        take: dir.clone(),
        balance: b.clone(),
        heavy_deg: 0.0,
        back_deg: b.screws_back_deg[2],
        act: Act::TurnedOut,
    };
    assert_eq!(trial_place(&d), "Screw 3");
    let rev = app.bench.test.poise_trial.rev;
    // Not while the Watches folder may not be written (Felix 121 on #2690).
    if let Ok(Some(lib)) = &mut app.library {
        lib.read_only = Some("Another copy of the app has it open".into());
    }
    app.record_trial(&d);
    assert_eq!(app.bench.test.poise_trial.rev, rev, "nothing recorded");
    assert_eq!(KeptTrial::read(&dir), Ok(None));
    if let Ok(Some(lib)) = &mut app.library {
        lib.read_only = None;
    }
    app.record_trial(&d);
    assert_eq!(app.bench.test.poise_trial.rev, rev + 1, "looked for again");
    let kept = KeptTrial::read(&dir).unwrap().unwrap();
    assert_eq!(kept.act, Act::TurnedOut);
    let t: Trial = kept.trial();
    assert_eq!(t.place_deg, 0.0, "6H seen from the back is 12H at the top");
    // Core's answer on it: a trial that moved the heavy spot clearly.
    let c = poise_correction::correct(&state(20.0, 0.0), &state(12.0, 0.0), None, &t, None, None);
    assert!(!c.text.is_empty());
    let named = TrialDialog {
        back_deg: 45.0,
        ..d
    };
    assert_eq!(trial_place(&named), "4H30 at the top");
    let _ = (other, std::fs::remove_dir_all(&base));
}

/// A kept test's trial and balance are its take's watch's, never the
/// watch open in Watches; a take in Unsorted has none, so Record Trial…
/// is greyed there (Felix 121 on #2690).
#[test]
fn a_kept_tests_watch_is_its_takes_never_the_one_open() {
    let base = std::env::temp_dir().join(format!("otg-app-trial-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut lib = library::Library::create(&base.join("lib")).unwrap();
    let a = lib.add(&library::Watch::new("A")).unwrap();
    lib.add(&library::Watch::new("B")).unwrap();
    let in_a = a.join(library::TAKES).join("t1");
    let unsorted = lib.unsorted_dir().unwrap().join(library::TAKES).join("u1");
    let open = lib.find("B");
    let of =
        |take: Option<&Path>| trial_watch(Some(&lib), take, open).map(|e| e.watch.name.clone());
    assert_eq!(of(Some(&in_a)).as_deref(), Some("A"));
    assert_eq!(of(Some(&unsorted)), None);
    assert_eq!(of(Some(&base.join("elsewhere"))), None);
    assert_eq!(
        trial_watch(None, Some(&in_a), open).map(|e| e.watch.name.as_str()),
        None
    );
    assert_eq!(
        of(None).as_deref(),
        Some("B"),
        "a test not kept yet: the watch open"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// The view for review, as an SVG in `SHOT_DIR` where set.
#[test]
fn shots() {
    let Ok(dir) = std::env::var("SHOT_DIR") else {
        return;
    };
    let mut b = screwed(12);
    b.move_screw(4, 130.0);
    let cases = [
        (
            "plain",
            input(Some(Balance::new(Kind::PlainRim))),
            Some(300.0),
        ),
        ("bare", input(Some(screwed(8))), None),
        ("screws", input(Some(b)), Some(45.0)),
    ];
    for (name, inp, heavy) in cases {
        for size in [300.0, 420.0] {
            let (shapes, _, _) = drawn(&inp, heavy, size, &[]);
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(size + 40.0));
            let svg = crate::export::svg(&shapes, rect, theme::palette(false).card);
            std::fs::write(format!("{dir}/balance-{name}-{size}.svg"), svg).unwrap();
        }
    }
}

fn text_rect(shapes: &[egui::epaint::ClippedShape], words: &str) -> egui::Rect {
    shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{words} in {:?}", texts(shapes)))
}

/// Whether the circle at `c`, radius `r`, reaches into `rect`.
fn touches(rect: egui::Rect, c: egui::Pos2, r: f32) -> bool {
    rect.distance_to_pos(c) < r
}

/// No name touches its mark or line, wherever the heavy spot is (spec
/// section 7; Walter 96 on #2690): Heavy and Light clear of their marks,
/// each screw's number clear of its screw.
#[test]
fn no_name_touches_its_mark() {
    for named in (0..16).map(|i| 22.5 * f64::from(i)) {
        let inp = input(Some(screwed(12)));
        let (shapes, _, rect) = drawn(&inp, Some(named), 420.0, &[]);
        let wheel = wheel_at(rect, None);
        let heavy = back_view_deg(named);
        for (deg, name) in [(heavy, "Heavy"), (heavy + 180.0, "Light")] {
            let mark = wheel.at(deg, wheel.rim - MARK_IN);
            let r = text_rect(&shapes, name);
            assert!(
                !touches(r, mark, MARK_R + 1.0),
                "{named}: {name} {r:?} {mark:?}"
            );
            assert!(r.distance_to_pos(wheel.centre) > 0.0 || r.contains(wheel.centre));
        }
        for (deg, n) in inp
            .balance
            .as_ref()
            .unwrap()
            .screws_back_deg
            .iter()
            .zip(1..)
        {
            let r = text_rect(&shapes, &n.to_string());
            // Clear of the screw and of the pick ring round it.
            let ring = SCREW_R + 4.0 + 1.0;
            assert!(
                !touches(r, wheel.at(*deg, wheel.rim), ring),
                "screw {n}: {r:?}"
            );
        }
    }
}

/// A rim's level name clear of its wedge, and no wedge where core offers
/// no amount (Walter 96 on #2690).
#[test]
fn a_rims_level_is_clear_of_its_wedge_and_no_amount_draws_none() {
    let rim = Balance::new(Kind::PlainRim);
    let trial = KeptTrial::new(0.0, Act::Removed, &rim).unwrap();
    for (place, level) in [
        (100.0, Some(Level::Medium)),
        (300.0, Some(Level::Small)),
        (100.0, None),
    ] {
        let mut s = share_at(None, level);
        s.back_view_deg = place;
        let mut inp = input(Some(rim.clone()));
        inp.correction = Some(correction(Outcome::Share(s), &trial));
        inp.trial = Some(trial.clone());
        let (shapes, _, rect) = drawn(&inp, Some(0.0), 420.0, &[]);
        let wheel = wheel_at(rect, None);
        let wedges: Vec<&egui::epaint::PathShape> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                // Three corners just outside the rim: not the drop-down
                // arrows under the drawing.
                egui::Shape::Path(p)
                    if p.closed
                        && p.points.len() == 3
                        && p.points.iter().all(|q| {
                            let d = (*q - wheel.centre).length();
                            d > wheel.rim && d < wheel.rim + ARROW_TO
                        }) =>
                {
                    Some(p)
                }
                _ => None,
            })
            .collect();
        let Some(l) = level else {
            assert!(wedges.is_empty(), "no amount, no wedge");
            continue;
        };
        assert_eq!(wedges.len(), 1);
        let r = text_rect(&shapes, l.words());
        for p in &wedges[0].points {
            assert!(r.distance_to_pos(*p) > 1.0, "{place}: {r:?} {p:?}");
        }
        assert!(r.distance_to_pos(wheel.centre) > wheel.rim);
    }
}

/// A narrow Balance view of screws keeps every screw inside it, with
/// nothing under the drawing: Record Trial… is the toolbar's, which folds
/// it whole into "…" (Walter 96 on #2690; Hugh 129 on #2967).
#[test]
fn the_controls_stay_inside_a_narrow_view() {
    for size in [260.0, 330.0, 420.0, 600.0] {
        let inp = input(Some(screwed(16)));
        let (shapes, _, rect) = drawn(&inp, Some(0.0), size, &[]);
        assert!(!texts(&shapes).iter().any(|t| t.0 == "Record Trial…"));
        let screws = screws(&shapes);
        assert_eq!(screws.len(), 16);
        assert!(
            screws.iter().all(|s| rect.contains(s.0)),
            "{size}: inside the view"
        );
    }
}

/// Heavy and Light clear of the rim and the arm too, at a small view.
#[test]
fn heavy_and_light_are_clear_of_the_rim_and_the_arm() {
    for size in [300.0, 420.0] {
        for named in (0..8).map(|i| 45.0 * f64::from(i)) {
            let inp = input(Some(Balance::new(Kind::PlainRim)));
            let (shapes, _, rect) = drawn(&inp, Some(named), size, &[]);
            let wheel = wheel_at(rect, None);
            let arm = back_view_deg(named) + 90.0;
            let (a, b) = (wheel.at(arm, wheel.rim), wheel.at(arm + 180.0, wheel.rim));
            for name in ["Heavy", "Light"] {
                let r = text_rect(&shapes, name);
                let far = [
                    r.left_top(),
                    r.right_top(),
                    r.left_bottom(),
                    r.right_bottom(),
                ]
                .map(|p| (p - wheel.centre).length())
                .into_iter()
                .fold(0.0, f32::max);
                assert!(
                    far < wheel.rim - RIM_W,
                    "{size} {named}: {name} past the rim"
                );
                // The arm's line, as a run of points along it.
                let on_arm = (0..=40).map(|k| a + (b - a) * (k as f32 / 40.0));
                assert!(
                    on_arm.into_iter().all(|p| r.distance_to_pos(p) > 1.0),
                    "{size} {named}: {name} on the arm"
                );
            }
        }
    }
}

/// A library with watch "W" picked in Watches, and its folder.
fn with_library(tag: &str) -> (TimegrapherApp, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("otg-app-bal-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let w = lib.add(&library::Watch::new("W")).unwrap();
    let id = lib.find("W").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&id);
    (app, base, w)
}

fn kept_balance(w: &Path) -> Option<Balance> {
    library::Watch::read(w).unwrap().balance()
}

/// The kind, the screw count and a dragged screw are each kept in the
/// watch's `watch.toml`, and a count out of range is refused (Trevor 155
/// on #2690).
#[test]
fn the_balance_set_in_the_view_is_kept_with_the_watch() {
    let (mut app, base, w) = with_library("kept");
    assert_eq!(kept_balance(&w), None);
    app.apply_balance_action(BalanceAction::Kind(Kind::Screws), None);
    assert_eq!(kept_balance(&w), Some(Balance::new(Kind::Screws)));
    app.apply_balance_action(BalanceAction::Count(6), None);
    assert_eq!(kept_balance(&w), Some(screwed(6)));
    app.apply_balance_action(BalanceAction::Screw(2, 130.0), None);
    let mut moved = screwed(6);
    moved.move_screw(2, 130.0);
    assert_eq!(kept_balance(&w), Some(moved.clone()));
    app.apply_balance_action(BalanceAction::Count(40), None);
    assert_eq!(kept_balance(&w), Some(moved), "refused, unchanged");
    app.apply_balance_action(BalanceAction::Kind(Kind::PlainRim), None);
    assert_eq!(kept_balance(&w), Some(Balance::new(Kind::PlainRim)));
    // Record Trial… with no kept test opens nothing.
    app.apply_balance_action(BalanceAction::RecordTrial, Some(0.0));
    assert!(app.bench.test.poise_trial.dialog.is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch of a calibre whose sources give its balance (#2704 item 1)
/// starts from that kind and count, its hover naming the calibre; the
/// first change keeps the whole balance with the watch, which wins from
/// then on, and the hover says so.
#[test]
fn a_watch_starts_from_its_calibres_balance_until_it_keeps_its_own() {
    let (mut app, base, w) = with_library("calibre");
    let mut watch = library::Watch::read(&w).unwrap();
    watch.calibre = Some("Rolex 3135".into());
    match &mut app.library {
        Ok(Some(lib)) => lib.update(&watch).unwrap(),
        _ => panic!("no library"),
    }
    let ctx = egui::Context::default();
    let shown = app.poise_balance_in(&ctx, &[], None);
    let b = shown.balance.clone().unwrap();
    assert_eq!((b.kind, b.screws_back_deg.len()), (Kind::Nuts, 4));
    assert_eq!(shown.from_calibre.as_deref(), Some("Rolex 3135"));
    assert_eq!(
        kind_hint(b.kind, shown.from_calibre.as_deref()),
        "Balance: the kind and count the sources give for the Rolex 3135, nuts evenly \
         spaced; kept with the watch once changed here"
    );
    assert_eq!(kept_balance(&w), None, "shown, not kept");
    app.apply_balance_action(BalanceAction::Screw(1, 100.0), None);
    let mut moved = b;
    moved.move_screw(1, 100.0);
    assert_eq!(kept_balance(&w), Some(moved.clone()));
    let shown = app.poise_balance_in(&ctx, &[], None);
    assert_eq!((shown.balance, shown.from_calibre), (Some(moved), None));
    assert_eq!(
        kind_hint(Kind::Nuts, None),
        "Balance: the kind of balance this watch has, kept with the watch"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// The kind's drop-down shows the hover for the balance drawn: a
/// calibre's nuts are named there (Trevor 173 on #2748).
#[test]
fn the_kind_drop_downs_hover_names_the_calibres_parts() {
    let mut inp = input(Some(Balance::new(Kind::Nuts)));
    inp.from_calibre = Some("Rolex 3135".into());
    let (shapes, _) = tools(&inp, &[]);
    let at = text_at(&shapes, "Nuts");
    let over = vec![egui::Event::PointerMoved(at)];
    let (shapes, _) = tools(&inp, &[over, vec![], vec![], vec![]]);
    let want = kind_hint(Kind::Nuts, Some("Rolex 3135"));
    assert!(want.contains("nuts evenly spaced"));
    let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
    assert!(words.contains(&want), "{words:?}");
}

/// A calibre with turning weights names them in the hover (Hugh 86 on
/// #2748).
#[test]
fn a_calibre_with_turning_weights_names_them_in_the_hover() {
    let (mut app, base, w) = with_library("weights");
    let mut watch = library::Watch::read(&w).unwrap();
    watch.calibre = Some("Patek Philippe 324 S C".into());
    match &mut app.library {
        Ok(Some(lib)) => lib.update(&watch).unwrap(),
        _ => panic!("no library"),
    }
    let shown = app.poise_balance_in(&egui::Context::default(), &[], None);
    let b = shown.balance.unwrap();
    assert_eq!((b.kind, b.screws_back_deg.len()), (Kind::TurningWeights, 4));
    assert_eq!(
        kind_hint(b.kind, shown.from_calibre.as_deref()),
        "Balance: the kind and count the sources give for the Patek Philippe 324 S C, \
         weights evenly spaced; kept with the watch once changed here"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Record Trial…'s greyed reasons with nothing kept (Trevor 155 on
/// #2690): no watch, no heavy spot named, the test not kept yet.
#[test]
fn record_trial_says_why_it_waits() {
    let ctx = egui::Context::default();
    let mut bare = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(
        bare.poise_balance_in(&ctx, &[], Some(0.0)).can_trial,
        Err("Pick the watch in Watches first".into())
    );
    let (mut app, base, _) = with_library("why");
    assert_eq!(
        app.poise_balance_in(&ctx, &[], None).can_trial,
        Err("A trial is recorded after a test that names a heavy spot".into())
    );
    assert_eq!(
        app.poise_balance_in(&ctx, &[], Some(0.0)).can_trial,
        Err("Keep the test first: the trial is kept with its take".into())
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// The answer for `readings` once the kept test is read in the
/// background.
fn answered(app: &mut TimegrapherApp, ctx: &egui::Context, readings: &[Reading]) -> BalanceIn {
    let t = std::time::Instant::now();
    loop {
        let got = app.poise_balance_in(ctx, readings, Some(180.0));
        if got.correction.is_some() || t.elapsed().as_secs() > 120 {
            return got;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Two kept Dynamic Poise tests of a watch, a trial kept with the older:
/// the newer, opened, is set against it by core's `correct` on the two,
/// in the Trial row and Info; its readings changed, the answer follows;
/// a trial recorded makes the pane look again; and each greyed reason
/// of a kept test (Trevor 155 on #2690).
#[test]
fn a_kept_trial_sets_the_next_kept_test_against_it() {
    let Kept {
        mut app,
        base,
        made,
        saved,
        newer,
        rim,
        trial,
    } = two_kept_tests("2690");
    let ctx = egui::Context::default();
    let readings = app
        .free_table(&ctx)
        .expect("the opened test's stops")
        .upright
        .0;
    // The kept tests are read off the window's thread, each take's whole
    // sound, so it is still held when looked at at once: it can't be
    // moved or deleted till the read ends (Felix 132, Trevor 165 on
    // #2721).
    let first = app.poise_balance_in(&ctx, &readings, Some(180.0));
    assert!(first.correction.is_none(), "read in the background");
    assert!(app.poise_reading_under(&base), "the trial's takes held");
    let got = answered(&mut app, &ctx, &readings);
    assert!(!app.poise_reading_under(&base), "let go once read");
    // Both tests are the same take: the older reads as the newer does.
    let state = State::of(&readings, None);
    let want = poise_correction::correct(&state, &state, None, &trial.trial(), None, None);
    let c = got.correction.expect("an answer");
    assert_eq!((&c.text, &c.short_text), (&want.text, &want.short_text));
    assert_eq!(got.trial, Some(trial.clone()));
    assert_eq!(got.can_trial, Ok(()));
    // Record Trial… opens its dialog on the take on show, at the heavy
    // spot.
    app.apply_balance_action(BalanceAction::RecordTrial, Some(180.0));
    let d = app
        .bench
        .test
        .poise_trial
        .dialog
        .take()
        .expect("the dialog");
    assert_eq!(
        (d.take.as_path(), d.back_deg),
        (newer.as_path(), back_view_deg(180.0))
    );
    // In the pane: the Trial row and Info.
    app.bench.panes_view.poise_views.0 = [true, false, true];
    app.bench.panes_view.poise_info = true;
    let drawn = crate::app::poise_tests::draw(&mut app, Pane::DynamicPoise);
    let lines: Vec<&str> = drawn.lines().collect();
    assert!(lines.contains(&"Trial"), "the row's name: {drawn}");
    assert!(lines.contains(&c.short_text.as_str()), "the row: {drawn}");
    assert!(drawn.contains(&c.text), "Info: {drawn}");
    answer_follows_each_test(&mut app, &ctx, (&readings, &trial, &c.text));
    // A trial recorded: looked for again.
    let rev = app.bench.test.poise_trial.rev;
    app.record_trial(&TrialDialog {
        take: newer.clone(),
        balance: rim.clone(),
        heavy_deg: 180.0,
        back_deg: 0.0,
        act: Act::Removed,
    });
    assert_eq!(app.bench.test.poise_trial.rev, rev + 1);
    app.poise_balance_in(&ctx, &readings, Some(180.0));
    let found = app.bench.test.poise_trial.found.as_ref().unwrap();
    assert_eq!(found.0.rev, rev + 1, "looked for again");
    greyed_for_a_kept_test(&mut app, &ctx, (&readings, &base, &saved));
    let _ = (
        std::fs::remove_dir_all(&base),
        std::fs::remove_dir_all(&made),
    );
}

/// The test on the Bench is set against the trial from its start to its
/// end: its take's folder is listed while it runs and marked as a Dynamic
/// Poise Test's only as it ends, and the answer is there before and after,
/// with no other take opened (#3903).
#[test]
fn a_test_on_the_bench_keeps_its_answer_as_its_take_is_marked() {
    let Kept {
        mut app,
        base,
        made,
        newer,
        trial,
        ..
    } = two_kept_tests("3903");
    let ctx = egui::Context::default();
    let readings = app.free_table(&ctx).expect("its stops").upright.0;
    let mark = newer.join(library::POISE_TEST_FILE);
    let text = std::fs::read_to_string(&mark).unwrap();
    std::fs::remove_file(&mark).unwrap();
    // Opened with no test on the Bench, a take not marked is no poise test.
    app.poise_balance_in(&ctx, &readings, Some(180.0));
    let found = app.bench.test.poise_trial.found.as_ref().unwrap();
    assert!(found.1.is_none(), "no trial for another take");
    app.bench.test.guided = Some(guided::Test::poise());
    let running = answered(&mut app, &ctx, &readings);
    assert_eq!(running.trial, Some(trial.clone()), "while it runs");
    // "Stop here" waits for its end, the trial with it.
    let stop_here = |app: &mut TimegrapherApp| {
        let answer = app.bench.test.poise_trial.answer.as_mut().unwrap();
        answer.1.as_mut().unwrap().outcome = Outcome::Done;
        let said = app.poise_balance_in(&ctx, &readings, Some(180.0));
        assert_eq!(said.trial.is_some(), said.correction.is_some());
        said.correction.map(|c| c.outcome)
    };
    assert_eq!(stop_here(&mut app), None, "with stops left");
    app.bench.test.guided.as_mut().unwrap().end_unread();
    assert_eq!(stop_here(&mut app), Some(Outcome::Done), "ended");
    // Marked, as the save at its end does.
    std::fs::write(&mark, text).unwrap();
    // At once: the test before isn't read again.
    let ended = app.poise_balance_in(&ctx, &readings, Some(180.0));
    assert_eq!(ended.trial, Some(trial), "once it has ended");
    let texts = [running, ended].map(|b| b.correction.expect("an answer").text);
    assert_eq!(texts[0], texts[1]);
    // Looked for again after a read that failed, its files as they were:
    // read again, not left unread.
    let st = &mut app.bench.test.poise_trial;
    (st.read, st.rev) = (Some(Err("not read".into())), st.rev + 1);
    assert!(answered(&mut app, &ctx, &readings).trial.is_some());
    drop(app);
    let _ = (
        std::fs::remove_dir_all(&base),
        std::fs::remove_dir_all(&made),
    );
}

/// The kept tests a trial is worked out from are read at their own beat
/// rate, never the Bench's, and at the lift of the test on show, so the
/// fit's one lift scale holds (#2879, Norm 144 on #2909): the older
/// test's file keeping 49° and another watch name (a watch renamed since,
/// still in its folder), and the Bench another beat rate, it still reads
/// as the newer on show does.
#[test]
fn a_trials_kept_tests_are_read_at_their_own_beat_rate_and_the_lift_on_show() {
    let Kept {
        mut app,
        base,
        made,
        newer,
        trial,
        ..
    } = two_kept_tests("2879");
    let ctx = egui::Context::default();
    let readings = app
        .free_table(&ctx)
        .expect("the opened test's stops")
        .upright
        .0;
    let older = newer.parent().unwrap().join("2026-11-01 10.00");
    crate::app::poise_tests::keep_watch_and_lift(&older, "Renamed", 49.0);
    assert_ne!(app.bench.take.lift_deg, 49.0, "another lift on show");
    assert_ne!(app.bench.take.bph, Some(21_600));
    app.bench.take.bph = Some(21_600);
    let got = answered(&mut app, &ctx, &readings);
    let state = State::of(&readings, None);
    let want = poise_correction::correct(&state, &state, None, &trial.trial(), None, None);
    let c = got.correction.expect("an answer");
    assert_eq!((&c.text, &c.short_text), (&want.text, &want.short_text));
    // The kept test read is the test on show to the bit, its amplitudes
    // at the lift on show, not its file's 49°.
    let read = app.bench.test.poise_trial.read.clone();
    let kept = read.expect("read").expect("the kept tests read");
    assert!(!kept.is_empty());
    for k in &kept {
        assert_eq!(k.points, state.points);
    }
    drop(app);
    let _ = (
        std::fs::remove_dir_all(&base),
        std::fs::remove_dir_all(&made),
    );
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// Two kept Dynamic Poise tests of watch "W", the same take twice, a
/// trial on the older, the newer opened.
struct Kept {
    app: TimegrapherApp,
    base: PathBuf,
    made: PathBuf,
    saved: PathBuf,
    newer: PathBuf,
    rim: Balance,
    trial: KeptTrial,
}

/// Made under folders named by `tag`, so two tests run at once don't
/// remove each other's takes (Vernon 185).
fn two_kept_tests(tag: &str) -> Kept {
    let order = guided::Kind::Poise.order();
    let (first, made) = crate::app::poise_tests::saved_and_opened(&format!("trial{tag}"), order);
    let saved = PathBuf::from(&first.bench.keeping.opened_path);
    drop(first);
    let (mut app, base, w) = with_library(&format!("trial{tag}"));
    let takes = w.join(library::TAKES);
    let (older, newer) = (
        takes.join("2026-11-01 10.00"),
        takes.join("2026-11-02 10.00"),
    );
    for t in [&older, &newer] {
        copy_dir(&saved, t);
        std::fs::write(
            t.join(library::POISE_TEST_FILE),
            timegrapher_core::poise_test::Mark::new(None, None, std::path::Path::new("")).text(),
        )
        .unwrap();
    }
    let rim = Balance::new(Kind::PlainRim);
    let trial = KeptTrial::new(0.0, Act::Removed, &rim).unwrap();
    let root = base.join("Timegrapher Data");
    match &app.library {
        Ok(Some(lib)) => lib.keep_trial(&older, &trial).unwrap(),
        _ => panic!("no library"),
    }
    app.use_library(Some(root));
    let id = app
        .library
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .find("W")
        .unwrap()
        .watch
        .id
        .clone();
    app.pick_watch(&id);
    app.start_batch(&newer);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(app.take_on_show().as_deref(), Some(newer.as_path()));
    Kept {
        app,
        base,
        made,
        saved,
        newer,
        rim,
        trial,
    }
}

/// Each greyed reason of a kept test: read-only, listening, and a take
/// outside the watches.
fn greyed_for_a_kept_test(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    (readings, base, saved): (&[Reading], &Path, &Path),
) {
    // Greyed: read-only, then listening.
    if let Ok(Some(lib)) = &mut app.library {
        lib.read_only = Some("Another copy of the app has it open".into());
    }
    let why = app.poise_balance_in(ctx, readings, Some(180.0)).can_trial;
    assert_eq!(why, Err("Another copy of the app has it open".into()));
    if let Ok(Some(lib)) = &mut app.library {
        lib.read_only = None;
    }
    let _tx = crate::app::tests::queued_capture(app, base);
    let why = app.poise_balance_in(ctx, readings, Some(180.0)).can_trial;
    assert_eq!(why, Err("Stop listening first".into()));
    app.bench.recording.capture = None;
    // A take outside the watches: no watch, so no trial.
    app.start_batch(saved);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(app.take_on_show().as_deref(), Some(saved));
    let why = app.poise_balance_in(ctx, readings, Some(180.0)).can_trial;
    assert_eq!(
        why,
        Err("The test is not kept in a watch: move its take into the watch first".into())
    );
}

/// `readings` with the rate of a heavy spot `u` (s/d at a small swing)
/// hanging lowest with `deg` at the top, each with a ±, as [`state`].
fn with_wave(readings: &[Reading], u: f64, deg: f64) -> Vec<Reading> {
    use timegrapher_core::confidence::{Confidence, Reading as Pm};
    let pm = |se| Pm {
        se: Some(se),
        no_pm: None,
    };
    readings
        .iter()
        .map(|r| {
            let mut r = r.clone();
            let top = r.position.top_deg().unwrap();
            let m = &mut r.measurement;
            m.rate_s_per_day =
                Some(5.0 + amplitude_factor(270.0) * u * (top - deg).to_radians().cos());
            m.amplitude_deg = Some(270.0);
            m.confidence = Some(Confidence {
                rate: pm(0.3),
                amplitude: pm(1.0),
                beat_error: Pm {
                    se: None,
                    no_pm: None,
                },
                rate_pool_values: 0,
            });
            r
        })
        .collect()
}

/// Core's answer turns on each test, so one swapped, or the readings on
/// show passed over, gives another (Trevor 155 on #2690): the kept test
/// read as a heavy spot of 20 s/d, the test on show 12 then 6.
fn answer_follows_each_test(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    (readings, trial, first): (&[Reading], &KeptTrial, &str),
) {
    let before = state(20.0, 0.0);
    let st = &mut app.bench.test.poise_trial;
    (st.read, st.answer) = (Some(Ok(vec![before.clone()])), None);
    let mut was = first.to_string();
    for u in [12.0, 6.0] {
        let shown = with_wave(readings, u, 0.0);
        let after = State::of(&shown, None);
        let t = trial.trial();
        let want = poise_correction::correct(&before, &after, None, &t, None, None);
        assert_ne!(want.text, was, "{u}: the answer moves");
        let swapped = poise_correction::correct(&after, &before, None, &t, None, None);
        assert_ne!(want.text, swapped.text, "{u}: the order tells");
        let got = answered(app, ctx, &shown).correction.map(|c| c.text);
        assert_eq!(got.as_deref(), Some(want.text.as_str()), "{u}");
        was = want.text;
    }
}

/// Each timing screw drawn: a square of a screw's size.
fn timing_squares(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::Pos2> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if (r.rect.width() - 2.0 * SCREW_R).abs() < 1e-3 => {
                Some(r.rect.center())
            }
            _ => None,
        })
        .collect()
}

/// A timing screw (#2704 item 3) is drawn as a square and never picked
/// out: the heavy spot's screws are the poising screws either side.
#[test]
fn a_timing_screw_is_drawn_square_and_never_picked_out() {
    let mut b = screwed(8);
    // 12H at the top hangs at 6H seen from the back: screw 5 (stored 4).
    let (shapes, _, _) = drawn(&input(Some(b.clone())), Some(0.0), 400.0, &[]);
    assert_eq!(lit(&shapes), vec![4]);
    assert!(timing_squares(&shapes).is_empty());
    b.set_timing(4, true).unwrap();
    let (shapes, _, rect) = drawn(&input(Some(b.clone())), Some(0.0), 400.0, &[]);
    let c = centre(rect, &input(Some(b.clone())));
    let squares = timing_squares(&shapes);
    assert_eq!(squares.len(), 1);
    assert!(squares[0].y > c.y + 20.0, "at 6H: {squares:?}");
    assert_eq!(screws(&shapes).len(), 7);
    // The circles drawn skip the square, so the poising screws either
    // side, stored 3 and 5, are drawn 4th and 5th.
    assert_eq!(lit(&shapes), vec![3, 4]);
    let mut want = b.heavy_screws(0.0);
    want.sort();
    assert_eq!(want, vec![3, 5]);
}

/// A right-click on a screw opens its menu, whose Timing Screw marks it.
#[test]
fn a_right_click_on_a_screw_marks_it_a_timing_screw() {
    let b = input(Some(screwed(4)));
    let (shapes, _, _) = drawn(&b, None, 400.0, &[]);
    let at = screws(&shapes)[1].0;
    let button = |p: egui::Pos2, which, down: bool| egui::Event::PointerButton {
        pos: p,
        button: which,
        pressed: down,
        modifiers: Default::default(),
    };
    let right = egui::PointerButton::Secondary;
    let open = vec![
        vec![egui::Event::PointerMoved(at)],
        // Down and up in one frame: each frame is a second, longer than a
        // click may be held.
        vec![button(at, right, true), button(at, right, false)],
        vec![],
        vec![],
    ];
    let (shapes, action, _) = drawn(&b, None, 400.0, &open);
    assert_eq!(action, None);
    // The menu's first line names its screw (Hugh 79 on #2722).
    assert!(text_at(&shapes, "Screw 2").y < text_at(&shapes, "Timing Screw").y);
    let item = text_at(&shapes, "Timing Screw");
    let left = egui::PointerButton::Primary;
    let mut events = open.clone();
    events.extend([
        vec![egui::Event::PointerMoved(item)],
        vec![button(item, left, true), button(item, left, false)],
        vec![],
    ]);
    let (_, action, _) = drawn(&b, None, 400.0, &events);
    assert_eq!(action, Some(BalanceAction::Timing(1, true)));
    // Nuts have no timing screws, so no menu.
    let nuts = input(Some(Balance::new(Kind::Nuts)));
    let (shapes, _, _) = drawn(&nuts, None, 400.0, &open);
    assert!(!texts(&shapes).iter().any(|t| t.0 == "Timing Screw"));
}

/// Timing screws are kept with the watch; a kind of other parts starts
/// its own count and drops them; nuts refuse one.
#[test]
fn timing_screws_and_new_kinds_are_kept_with_the_watch() {
    let (mut app, base, w) = with_library("timing");
    app.apply_balance_action(BalanceAction::Kind(Kind::Screws), None);
    app.apply_balance_action(BalanceAction::Count(6), None);
    app.apply_balance_action(BalanceAction::Timing(2, true), None);
    let mut want = screwed(6);
    want.set_timing(2, true).unwrap();
    assert_eq!(kept_balance(&w), Some(want));
    app.apply_balance_action(BalanceAction::Kind(Kind::Nuts), None);
    assert_eq!(kept_balance(&w), Some(Balance::new(Kind::Nuts)));
    app.apply_balance_action(BalanceAction::Timing(0, true), None);
    assert_eq!(kept_balance(&w), Some(Balance::new(Kind::Nuts)), "refused");
    app.apply_balance_action(BalanceAction::Kind(Kind::TurningWeights), None);
    assert_eq!(
        kept_balance(&w).map(|b| b.screws_back_deg.len()),
        Some(balance_core::FIRST_WEIGHT_COUNT)
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Each arrow drawn, as its tail and tip: the tip is the point three of
/// its lines share (the shaft and the head's two).
fn arrows(shapes: &[egui::epaint::ClippedShape], c: egui::Pos2) -> Vec<(f32, f32)> {
    let ends: Vec<[egui::Pos2; 2]> = shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, stroke } if (stroke.width - 2.0).abs() < 1e-3 => {
                Some(*points)
            }
            _ => None,
        })
        .collect();
    let count = |p: egui::Pos2| {
        ends.iter()
            .flatten()
            .filter(|q| (**q - p).length() < 1e-3)
            .count()
    };
    ends.iter()
        .filter(|[a, b]| count(*a) == 1 && count(*b) == 3)
        .map(|[a, b]| ((*a - c).length(), (*b - c).length()))
        .collect()
}

/// A share on nuts or turning weights is drawn with an arrow on each
/// either side, the way the trial moved the weight: out where it added
/// (a nut moved out, a weight's slot turned in), else in.
#[test]
fn a_share_on_nuts_or_weights_points_the_way_the_trial_moved_the_weight() {
    for (kind, act, out) in [
        (Kind::Nuts, Act::MovedOut, true),
        (Kind::Nuts, Act::MovedIn, false),
        (Kind::TurningWeights, Act::SlotTurnedIn, true),
        (Kind::TurningWeights, Act::SlotTurnedOut, false),
        (Kind::Screws, Act::TurnedIn, false),
    ] {
        let b = Balance::new(kind);
        let split = ScrewSplit {
            first_deg: b.screws_named()[0],
            first: 0.8,
            second_deg: b.screws_named()[1],
            second: 0.6,
            first_level: Some(Level::Medium),
            second_level: Some(Level::Medium),
        };
        let trial = KeptTrial::new(b.screws_back_deg[0], act, &b).unwrap();
        let mut inp = input(Some(b.clone()));
        inp.correction = Some(correction(
            Outcome::Share(share_at(Some(split), None)),
            &trial,
        ));
        inp.trial = Some(trial);
        let (shapes, _, rect) = drawn(&inp, Some(90.0), 420.0, &[]);
        let got = arrows(&shapes, centre(rect, &inp));
        assert_eq!(got.len(), 2, "{kind:?} {act:?}");
        for (tail, tip) in got {
            assert_eq!(tip > tail, out, "{kind:?} {act:?}: {tail} {tip}");
        }
    }
}

/// Whether the line from `a` to `b` passes through `r`.
fn crosses(r: egui::Rect, a: egui::Pos2, b: egui::Pos2) -> bool {
    (0..=40).any(|k| r.contains(a.lerp(b, k as f32 / 40.0)))
}

/// No correction's mark crosses a screw's, nut's or weight's number, on
/// a diagonal too, in or out (Walter 100 on #2722: "4↖" on weight 4).
#[test]
fn no_mark_crosses_a_number() {
    for (kind, n, acts) in [
        (
            Kind::TurningWeights,
            8,
            [Act::SlotTurnedOut, Act::SlotTurnedIn],
        ),
        (Kind::Screws, 12, [Act::TurnedIn, Act::TurnedOut]),
        (
            Kind::ScrewsWithWashers,
            12,
            [Act::WasherAdded, Act::WasherRemoved],
        ),
    ] {
        let mut b = Balance::new(kind);
        b.set_count(n).unwrap();
        for act in acts {
            for k in 0..n {
                let named = b.screws_named();
                let split = ScrewSplit {
                    first_deg: named[k],
                    first: 0.8,
                    second_deg: named[(k + 1) % n],
                    second: 0.6,
                    first_level: Some(Level::Medium),
                    second_level: Some(Level::Medium),
                };
                let trial = KeptTrial::new(b.screws_back_deg[k], act, &b).unwrap();
                let mut inp = input(Some(b.clone()));
                inp.correction = Some(correction(
                    Outcome::Share(share_at(Some(split), None)),
                    &trial,
                ));
                inp.trial = Some(trial);
                let (shapes, _, _) = drawn(&inp, None, 420.0, &[]);
                let names: Vec<egui::Rect> = (1..=n)
                    .map(|m| text_rect(&shapes, &m.to_string()))
                    .collect();
                for s in &shapes {
                    let marks: Vec<egui::Rect> = match &s.shape {
                        egui::Shape::LineSegment { points, stroke }
                            if (stroke.width - 2.0).abs() < 1e-3 =>
                        {
                            let hit = names
                                .iter()
                                .filter(|r| crosses(**r, points[0], points[1]))
                                .copied()
                                .collect();
                            hit
                        }
                        egui::Shape::Text(t) if ["+", "−"].contains(&t.galley.text()) => {
                            let r = t.galley.rect.translate(t.pos.to_vec2());
                            names.iter().filter(|q| q.intersects(r)).copied().collect()
                        }
                        _ => Vec::new(),
                    };
                    assert!(marks.is_empty(), "{kind:?} {act:?} at {k}: {marks:?}");
                }
            }
        }
    }
}

/// In Record Trial…'s drawing a click on a timing screw does nothing; on
/// a poising screw it snaps there (Walter 100 on #2722).
#[test]
fn a_trials_click_on_a_timing_screw_does_nothing() {
    let mut b = screwed(8);
    b.set_timing(2, true).unwrap();
    let click = |deg: f64| {
        let ctx = themed();
        let (mut got, mut at) = (None, egui::Pos2::ZERO);
        let size = 300.0;
        for f in 0..4 {
            let button = |down: bool| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: down,
                modifiers: Default::default(),
            };
            let events = match f {
                1 => vec![egui::Event::PointerMoved(at)],
                2 => vec![button(true), button(false)],
                _ => Vec::new(),
            };
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::splat(size + 40.0),
                )),
                events,
                time: Some(f64::from(f)),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
                    let wheel = wheel_in(rect);
                    at = wheel.at(deg, wheel.rim);
                    let shown = Shown {
                        balance: &b,
                        heavy_deg: Some(0.0),
                        share: None,
                        share_text: "",
                        pick: None,
                    };
                    if let Some(p) = draw_balance(ui, rect, &shown, "trial place", false) {
                        got = Some(p);
                    }
                });
            });
        }
        got
    };
    assert_eq!(click(b.screws_back_deg[2] + 1.7), None);
    assert_eq!(
        click(b.screws_back_deg[3]),
        Some(Pressed::At(b.screws_back_deg[3]))
    );
}

/// Record Trial… opens on the poising screw nearest the heavy spot, never
/// on a timing screw where the heavy spot falls on one.
#[test]
fn record_trial_opens_on_the_nearest_poising_screw() {
    let mut b = screwed(8);
    // 12H at the top is drawn at 6H seen from the back: stored screw 4.
    assert_eq!(first_place(&b, 0.0), b.screws_back_deg[4]);
    b.set_timing(4, true).unwrap();
    let at = first_place(&b, 0.0);
    assert!(
        at == b.screws_back_deg[3] || at == b.screws_back_deg[5],
        "{at}"
    );
    assert_eq!(first_place(&Balance::new(Kind::PlainRim), 0.0), 180.0);
}

/// Nuts and weights are named as such in the dialog's place and in the
/// count beside the kind.
#[test]
fn nuts_and_weights_are_named_in_the_dialog_and_the_count() {
    for (kind, count, place) in [
        (Kind::Nuts, "Nut Count", "Nut 2"),
        (Kind::TurningWeights, "Weight Count", "Weight 2"),
        (Kind::ScrewsWithWashers, "Screw Count", "Screw 2"),
    ] {
        let b = Balance::new(kind);
        let d = TrialDialog {
            take: PathBuf::new(),
            balance: b.clone(),
            heavy_deg: 0.0,
            back_deg: b.screws_back_deg[1],
            act: kind.acts()[0],
        };
        assert_eq!(trial_place(&d), place);
        let (shapes, _) = tools(&input(Some(b)), &[]);
        let words: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
        assert!(words.contains(&count.to_string()), "{words:?}");
        assert!(words.contains(&kind.words().to_string()), "{words:?}");
    }
}

/// In Hour Down the Balance view names the stop with 12 at the top by its
/// hour at the bottom, "6 Down", and Record Trial…'s place by its own Hour
/// Down name, with no H anywhere; Crown's as before (#2940).
#[test]
fn hour_down_names_the_balance_views_hours_with_no_h() {
    use super::super::position::{set_names, Names};
    let h_code = |t: &str| {
        t.as_bytes().windows(2).any(|w| {
            (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit())
        })
    };
    let ctx = themed();
    set_names(&ctx, Names::HourDown);
    let b = input(Some(screwed(4)));
    let mut shapes = Vec::new();
    for f in 0..2 {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::splat(440.0),
            )),
            time: Some(f as f64),
            ..Default::default()
        };
        shapes = ctx
            .run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::splat(400.0), egui::Sense::hover());
                    balance_view(ui, (rect, None), &b, Some(0.0));
                });
            })
            .shapes;
    }
    let shown = texts(&shapes);
    assert!(shown.iter().any(|t| t.0 == "6 Down"), "{shown:?}");
    assert!(!shown.iter().any(|t| h_code(&t.0)), "{shown:?}");
    let d = TrialDialog {
        take: std::path::PathBuf::new(),
        balance: screwed(4),
        heavy_deg: 0.0,
        back_deg: 45.0,
        act: Act::TurnedOut,
    };
    assert_eq!(trial_place_in(&d, Names::HourDown), "10:30 Down");
    assert_eq!(trial_place_in(&d, Names::Crown), "4H30 at the top");
}

/// A test of 8 stops at `amp`° whose heavy spot of size `u` is at `deg`.
fn state_at(u: f64, deg: f64, amp: f64) -> State {
    let points = (0..8)
        .map(|i| {
            let a = 45.0 * i as f64;
            Point {
                angle_deg: a,
                rate_s_per_day: 5.0 + amplitude_factor(amp) * u * (a - deg).to_radians().cos(),
                rate_se: Some(0.3),
                amplitude_deg: Some(amp),
                amplitude_se: Some(1.0),
            }
        })
        .collect();
    State {
        wind_h: None,
        marked: None,
        points,
    }
}

/// In Hour Down every place the pane shows core's words on a trial or on
/// two tests names its hours with no H: Info's first notes, the two-test
/// facts box's place, the Balance view's share hover and Record Trial…'s
/// Where as the dialog draws it; Crown's as core wrote them (#2940,
/// Vernon 203 on #2972).
#[test]
fn hour_down_names_the_trial_and_two_test_words_with_no_h() {
    use super::super::position::{set_names, Names};
    let h_code = |t: &str| {
        t.as_bytes().windows(2).any(|w| {
            (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit())
        })
    };
    // A trial at 4H30 and one heavy spot over two amplitudes.
    let trial = Trial {
        place_deg: 135.0,
        balance: poise_correction::Balance::Rim,
    };
    let c = poise_correction::correct(
        &state(20.0, 0.0),
        &state(12.0, 0.0),
        None,
        &trial,
        None,
        None,
    );
    let cmp = timegrapher_core::poise_compare::compare(
        &state_at(6.0, 135.0, 290.0),
        &state_at(6.0, 135.0, 170.0),
        None,
    );
    assert!(c.text.contains(" at the top"), "{}", c.text);
    assert!(cmp.text.contains("with 4H30 at the top"), "{}", cmp.text);
    // Info's first notes: the trial's answer, then the two tests'.
    let crown = super::super::lead_notes(Names::Crown, Some(&cmp), Some(&c));
    assert_eq!(crown.len(), 2);
    assert_eq!(crown[0], c.text);
    let down = super::super::lead_notes(Names::HourDown, Some(&cmp), Some(&c));
    for n in &down {
        assert!(!h_code(n) && !n.contains("at the top"), "{n}");
    }
    assert!(
        down[1].contains("Heavy spot hangs lowest in 10:30 Down"),
        "{}",
        down[1]
    );
    // The two-test facts box's place.
    let [(_, place), _] = super::super::compare_rows(&cmp, Names::HourDown);
    assert!(place.starts_with("10:30 Down, "), "{place}");
    let [(_, place), _] = super::super::compare_rows(&cmp, Names::Crown);
    assert!(place.starts_with("4H30 at the top, "), "{place}");
    // The Balance view's share hover.
    assert_eq!(share_words(Some(&c), Names::Crown), c.text);
    let hover = share_words(Some(&c), Names::HourDown);
    assert!(
        !h_code(&hover) && hover.contains("hangs lowest in 10:30 Down."),
        "{hover}"
    );
    // Record Trial…'s Where, as the dialog draws it.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    set_names(&ctx, Names::HourDown);
    let mut drawn = Vec::new();
    for f in 0..2 {
        app.bench.test.poise_trial.dialog = Some(TrialDialog {
            take: std::path::PathBuf::new(),
            balance: screwed(4),
            heavy_deg: 0.0,
            back_deg: 45.0,
            act: Act::TurnedOut,
        });
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 900.0),
            )),
            time: Some(f as f64),
            ..Default::default()
        };
        drawn = texts(&ctx.run(raw, |ctx| app.trial_dialog(ctx)).shapes);
    }
    assert!(drawn.iter().any(|t| t.0 == "10:30 Down"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| h_code(&t.0)), "{drawn:?}");
}

/// A click at `p`: the pointer moved there, then pressed and let go.
fn click(p: egui::Pos2) -> Vec<Vec<egui::Event>> {
    let button = |pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    // Pressed and let go in one frame: the frames here are a second
    // apart, longer than a click lasts.
    vec![
        vec![egui::Event::PointerMoved(p)],
        vec![button(true), button(false)],
    ]
}

/// Record Trial… where a trial can't be recorded yet: greyed, a press
/// asks for nothing, and its hover says why; where one can, a press asks
/// for the dialog (Vernon 208 on #2984).
#[test]
fn record_trial_in_the_toolbar_is_greyed_with_its_reason() {
    let waits = BalanceIn {
        can_trial: Err("Keep the test first".into()),
        ..input(Some(screwed(6)))
    };
    let (shapes, _) = tools(&waits, &[]);
    let at = text_at(&shapes, "Record Trial…");
    let (_, pressed) = tools(&waits, &click(at));
    assert_eq!(pressed, None, "greyed");
    let mut hover = vec![vec![egui::Event::PointerMoved(at)]];
    hover.extend((0..4).map(|_| Vec::new()));
    let (shapes, _) = tools(&waits, &hover);
    assert!(
        texts(&shapes)
            .iter()
            .any(|t| t.0.contains("Keep the test first")),
        "{:?}",
        texts(&shapes)
    );
    let ready = BalanceIn {
        can_trial: Ok(()),
        ..input(Some(screwed(6)))
    };
    let (_, pressed) = tools(&ready, &click(at));
    assert_eq!(pressed, Some(BalanceAction::RecordTrial));
}

/// A new count picked in the toolbar's Screw Count menu is what a press
/// asks for (Vernon 208 on #2984).
#[test]
fn a_count_picked_in_the_toolbar_is_asked_for() {
    let six = input(Some(screwed(6)));
    let ctx = themed();
    let mut frame = 0;
    // A frame a tenth of a second on, with `events`: its texts and what
    // a press asked for.
    let mut run = |events: Vec<egui::Event>| {
        frame += 1;
        let raw = egui::RawInput {
            events,
            time: Some(f64::from(frame) / 10.0),
            ..Default::default()
        };
        let mut action = None;
        let full = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                action = ui.horizontal(|ui| balance_tools(ui, &six)).inner;
            });
        });
        (texts(&full.shapes), action)
    };
    let press = |p: egui::Pos2, pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let (shown, _) = run(Vec::new());
    let menu = shown.iter().find(|t| t.0 == "6").expect("the count").1;
    run(vec![egui::Event::PointerMoved(menu)]);
    run(vec![press(menu, true)]);
    let (_, opened) = run(vec![press(menu, false)]);
    assert_eq!(opened, None, "opening picks nothing");
    let (shown, _) = run(Vec::new());
    let eight = shown
        .iter()
        .find(|t| t.0 == "8")
        .unwrap_or_else(|| panic!("8 in the menu: {shown:?}"))
        .1;
    run(vec![egui::Event::PointerMoved(eight)]);
    run(vec![press(eight, true)]);
    let (_, picked) = run(vec![press(eight, false)]);
    assert_eq!(picked, Some(BalanceAction::Count(8)));
}

/// With the Balance view off, the toolbar holds none of the balance's
/// controls, even with a watch; on, it does (Hugh 129's spec, Vernon 208
/// on #2984).
#[test]
fn the_balance_controls_leave_the_toolbar_with_the_view() {
    let (mut app, base, _) = with_library("toolbar");
    let ctx = themed();
    for on in [false, true] {
        app.bench.panes_view.poise_views.0 = [true, false, on];
        let mut shapes = Vec::new();
        for f in 0..2 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(2400.0, 200.0),
                )),
                time: Some(f64::from(f)),
                ..Default::default()
            };
            shapes = ctx
                .run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.horizontal(|ui| app.poise_settings(ui));
                    });
                })
                .shapes;
        }
        let t: Vec<String> = texts(&shapes).into_iter().map(|t| t.0).collect();
        let fields = t.iter().filter(|w| *w == "Balance").count();
        assert_eq!(t.contains(&"Record Trial…".to_string()), on, "{on}: {t:?}");
        // View's own Balance toggle, and the field while the view is on.
        assert_eq!(fields, 1 + usize::from(on), "{on}: {t:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A frame of the Dynamic Poise pane's toolbar over its body, the Balance
/// alone on, `events` in, a tenth of a second after the last: its shapes.
fn pane_frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    frame: &mut u32,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    *frame += 1;
    app.bench.panes_view.poise_views.0 = [false, false, true];
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1600.0, 900.0),
        )),
        events,
        time: Some(f64::from(*frame) / 10.0),
        ..Default::default()
    };
    ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.poise_settings(ui));
            app.poise_pane(ui);
        });
    })
    .shapes
}

/// The Balance's input is worked out once a frame, never kept into the
/// next: a count changed between two frames is drawn in the second
/// (Vernon 208 on #2984).
#[test]
fn the_balance_drawn_follows_a_change_by_the_next_frame() {
    let (mut app, base, _) = with_library("frames");
    app.apply_balance_action(BalanceAction::Kind(Kind::Screws), None);
    app.apply_balance_action(BalanceAction::Count(6), None);
    let ctx = themed();
    let mut frame = 0;
    pane_frame(&mut app, &ctx, &mut frame, Vec::new());
    let shapes = pane_frame(&mut app, &ctx, &mut frame, Vec::new());
    assert_eq!(screws(&shapes).len(), 6);
    app.apply_balance_action(BalanceAction::Count(8), None);
    let shapes = pane_frame(&mut app, &ctx, &mut frame, Vec::new());
    assert_eq!(screws(&shapes).len(), 8, "the next frame");
    let _ = std::fs::remove_dir_all(&base);
}

/// A count picked in the toolbar is drawn in the same frame: the toolbar
/// comes before the drawing, and its press clears what the frame worked
/// out (Vernon 208 on #2984).
#[test]
fn a_count_picked_in_the_toolbar_is_drawn_at_once() {
    let (mut app, base, _) = with_library("press");
    app.apply_balance_action(BalanceAction::Kind(Kind::Screws), None);
    app.apply_balance_action(BalanceAction::Count(6), None);
    let ctx = themed();
    let mut frame = 0;
    let press = |p: egui::Pos2, pressed| egui::Event::PointerButton {
        pos: p,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    pane_frame(&mut app, &ctx, &mut frame, Vec::new());
    let shapes = pane_frame(&mut app, &ctx, &mut frame, Vec::new());
    assert_eq!(screws(&shapes).len(), 6);
    let menu = text_at(&shapes, "6");
    pane_frame(
        &mut app,
        &ctx,
        &mut frame,
        vec![egui::Event::PointerMoved(menu)],
    );
    pane_frame(&mut app, &ctx, &mut frame, vec![press(menu, true)]);
    pane_frame(&mut app, &ctx, &mut frame, vec![press(menu, false)]);
    let shapes = pane_frame(&mut app, &ctx, &mut frame, Vec::new());
    // The open menu's 8, not the Stops menu's on the toolbar.
    let eight = last_text_at(&shapes, "8");
    pane_frame(
        &mut app,
        &ctx,
        &mut frame,
        vec![egui::Event::PointerMoved(eight)],
    );
    pane_frame(&mut app, &ctx, &mut frame, vec![press(eight, true)]);
    let shapes = pane_frame(&mut app, &ctx, &mut frame, vec![press(eight, false)]);
    assert_eq!(screws(&shapes).len(), 8, "the frame of the press");
    let _ = std::fs::remove_dir_all(&base);
}

/// Two kept tests, the older read as a clear heavy spot and the newer's
/// readings on show as a smaller one, so core's answer is a share to take
/// off; the readings, and that answer.
fn with_a_share(tag: &str, ctx: &egui::Context) -> (Kept, Vec<Reading>, Correction) {
    let mut k = two_kept_tests(tag);
    let rows = k.app.free_table(ctx).expect("the opened test").upright.0;
    answered(&mut k.app, ctx, &rows).correction.expect("read");
    let st = &mut k.app.bench.test.poise_trial;
    (st.read, st.answer) = (Some(Ok(vec![state(20.0, 0.0)])), None);
    let shown = with_wave(&rows, 6.0, 0.0);
    let c = answered(&mut k.app, ctx, &shown).correction.expect("shown");
    assert!(matches!(c.outcome, Outcome::Share(_)), "{c:?}");
    (k, shown, c)
}

fn older_of(k: &Kept) -> PathBuf {
    k.newer.parent().unwrap().join("2026-11-01 10.00")
}

fn cleared(k: Kept) {
    drop(k.app);
    let _ = (
        std::fs::remove_dir_all(&k.base),
        std::fs::remove_dir_all(&k.made),
    );
}

/// A change to the test on show that makes core refuse the correction
/// takes the old removal away at once: its wind edited, and only its
/// amplitude's ± changed; the change undone, the answer is back (#3427).
#[test]
fn the_answer_follows_the_wind_and_the_amplitudes_error_of_the_test_on_show() {
    use timegrapher_core::poise_correction::NoShare;
    let ctx = egui::Context::default();
    let (mut k, mut shown, first) = with_a_share("3427on", &ctx);
    let newer = k.newer.clone();
    let now = |app: &mut TimegrapherApp, shown: &[Reading]| {
        app.poise_balance_in(&ctx, shown, Some(180.0))
            .correction
            .expect("an answer at once")
            .outcome
    };
    k.app.set_take_wind(&newer, Some(24.0));
    let why = NoShare::WindStates;
    assert_eq!(now(&mut k.app, &shown), Outcome::NoShare { why });
    k.app.set_take_wind(&newer, None);
    assert_eq!(now(&mut k.app, &shown), first.outcome);
    let pm = &mut shown[0].measurement.confidence.as_mut().unwrap().amplitude;
    pm.se = Some(60.0);
    let got = now(&mut k.app, &shown);
    assert!(
        matches!(
            got,
            Outcome::NoShare {
                why: NoShare::NullBand { .. }
            }
        ),
        "{got:?}"
    );
    cleared(k);
}

/// A change to the kept test the trial was made after, to the trial, or
/// to the lift on show takes the answer away at once, and the kept test
/// is read again as it now is (#3427).
#[test]
fn a_change_to_the_kept_test_the_trial_or_the_lift_takes_the_answer_away() {
    let ctx = egui::Context::default();
    let (mut k, shown, first) = with_a_share("3427kept", &ctx);
    let older = older_of(&k);
    let file = older.join(MANIFEST);
    let masked = |_: &mut Kept| {
        // As another bench's save writes it.
        let text = std::fs::read_to_string(&file).unwrap();
        let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
        let first = doc["recording"].as_array_of_tables_mut().unwrap();
        let mut span = toml_edit::Array::new();
        span.push(toml_edit::Array::from_iter([0.0, 1.0]));
        first.get_mut(0).unwrap()["masked"] = toml_edit::value(span);
        std::fs::write(&file, doc.to_string()).unwrap();
    };
    let wind = |k: &mut Kept| k.app.set_take_wind(&older, Some(24.0));
    let trial = |k: &mut Kept| {
        // Another place, written over the first.
        let t = KeptTrial::new(90.5, Act::Removed, &k.rim).unwrap();
        match &k.app.library {
            Ok(Some(lib)) => lib.keep_trial(&older, &t).unwrap(),
            _ => panic!("no library"),
        }
    };
    let lift = |k: &mut Kept| k.app.bench.take.lift_deg += 1.0;
    type Edit<'a> = (&'a str, &'a dyn Fn(&mut Kept));
    // The second from one known lift to another: only its value differs.
    let known = |k: &mut Kept| {
        assert!(k.app.lift_known(), "known before");
        k.app.bench.take.lift_deg -= 2.0;
        assert!(k.app.lift_known(), "and after");
    };
    let edits: [Edit; 5] = [
        ("wind", &wind),
        ("masks", &masked),
        ("trial", &trial),
        ("lift", &lift),
        ("a known lift", &known),
    ];
    for (what, edit) in edits {
        // The share back on show, as before the edit.
        let st = &mut k.app.bench.test.poise_trial;
        (st.read, st.answer) = (Some(Ok(vec![state(20.0, 0.0)])), None);
        let got = answered(&mut k.app, &ctx, &shown).correction.unwrap();
        assert!(matches!(got.outcome, Outcome::Share(_)), "{what}: {got:?}");
        edit(&mut k);
        let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
        assert_eq!(got.correction, None, "{what}: the old answer is gone");
        let again = answered(&mut k.app, &ctx, &shown);
        assert_ne!(again.correction.expect(what).outcome, first.outcome);
        let read = k.app.bench.test.poise_trial.read.clone();
        let kept = read.expect("read").expect("the kept test read");
        assert_eq!(kept[0].wind_h, Some(24.0), "{what}: as its file now is");
        if what == "trial" {
            assert_ne!(again.trial.as_ref(), Some(&k.trial));
        }
    }
    cleared(k);
}

/// A trial recorded on one bench is looked for on every bench (#3427).
#[test]
fn a_trial_recorded_on_one_bench_is_looked_for_on_every_bench() {
    let (mut app, base, w) = with_library("3427bench");
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    let take = w.join(library::TAKES).join("2026-11-01 10.00");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(take.join(MANIFEST), "").unwrap();
    app.record_trial(&TrialDialog {
        take,
        balance: Balance::new(Kind::PlainRim),
        heavy_deg: 180.0,
        back_deg: 0.0,
        act: Act::Removed,
    });
    let revs: Vec<u64> = app.benches().map(|b| b.test.poise_trial.rev).collect();
    assert_eq!(revs, [1, 1]);
    let _ = std::fs::remove_dir_all(&base);
}

/// Give the take in `dir` upright positions at two winds, as a session
/// file written outside the app can.
fn two_winds(dir: &Path) {
    let file = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut doc: toml_edit::DocumentMut = text.parse().unwrap();
    let entries = doc["recording"].as_array_of_tables_mut().unwrap();
    for (i, e) in entries.iter_mut().enumerate() {
        e["wind_h"] = toml_edit::value(if i < 4 { 0.0 } else { 24.0 });
    }
    std::fs::write(&file, doc.to_string()).unwrap();
}

/// The status bar's message.
fn said(app: &TimegrapherApp) -> &str {
    app.message.as_ref().map_or("", |m| m.0.as_str())
}

/// A test whose upright positions were measured at two winds gives no
/// correction, on show or kept, in the words the command line gives; its
/// wind set, the answer comes (#3427, Norm 109 on #2760).
#[test]
fn a_test_at_two_winds_gives_no_answer_until_its_wind_is_set() {
    let ctx = egui::Context::default();
    let (mut k, shown, _) = with_a_share("3427mixed", &ctx);
    let (older, newer) = (older_of(&k), k.newer.clone());
    k.app.set_take_wind(&older, Some(0.0));
    k.app.set_take_wind(&newer, Some(0.0));
    answered(&mut k.app, &ctx, &shown)
        .correction
        .expect("one wind");
    for (dir, test) in [(&newer, "after"), (&older, "before")] {
        two_winds(dir);
        let t = std::time::Instant::now();
        while !said(&k.app).contains(&format!("the test {test} the trial")) {
            let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
            assert_eq!(got.correction, None, "{test}");
            assert!(t.elapsed().as_secs() < 120, "{test}: why is said");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(said(&k.app).starts_with("Can't say how much to correct"));
        k.app.set_take_wind(dir, Some(0.0));
        answered(&mut k.app, &ctx, &shown).correction.expect(test);
    }
    cleared(k);
}

/// A kept test whose session file can't be read takes the answer away and
/// says why, and a read of it already under way brings none back; the
/// file put back, the answer comes (#3427).
#[test]
fn a_kept_test_that_cant_be_read_says_so() {
    let ctx = egui::Context::default();
    let (mut k, shown, _) = with_a_share("3427unread", &ctx);
    let file = older_of(&k).join(MANIFEST);
    let text = std::fs::read_to_string(&file).unwrap();
    // Read again for another lift, and broken while that read is under way.
    k.app.bench.take.lift_deg += 1.0;
    k.app.poise_balance_in(&ctx, &shown, Some(180.0));
    assert!(k.app.bench.test.poise_trial.rx.is_some(), "under way");
    std::fs::write(&file, "not a session file").unwrap();
    k.app.message = None;
    let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
    assert_eq!(got.correction, None);
    let start = "Couldn't read the tests the trial rests on: ";
    assert!(said(&k.app).starts_with(start), "{}", said(&k.app));
    // Said once, not on every frame, and the old read's answer dropped.
    k.app.message = None;
    let t = std::time::Instant::now();
    while k.app.poise_reading_under(&k.base) && t.elapsed().as_secs() < 120 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
    assert_eq!((got.correction, said(&k.app)), (None, ""));
    std::fs::write(&file, text).unwrap();
    answered(&mut k.app, &ctx, &shown).correction.expect("back");
    cleared(k);
}

/// A trial file that can't be read, or is gone, takes the answer away, and
/// put back as it was brings it back with nothing else changed (#3495). No
/// sound: the kept test's figures are given, not read.
#[test]
fn a_trial_file_put_back_is_looked_at_again() {
    let ctx = egui::Context::default();
    let (mut app, base, w) = with_library("3495");
    let take = w.join(library::TAKES).join("2026-11-01 10.00");
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(take.join(MANIFEST), "").unwrap();
    let mark = timegrapher_core::poise_test::Mark::new(None, None, Path::new(""));
    std::fs::write(take.join(library::POISE_TEST_FILE), mark.text()).unwrap();
    let trial = KeptTrial::new(0.0, Act::Removed, &Balance::new(Kind::PlainRim)).unwrap();
    match &app.library {
        Ok(Some(lib)) => lib.keep_trial(&take, &trial).unwrap(),
        _ => panic!("no library"),
    }
    app.scan_library();
    let answer = |app: &mut TimegrapherApp| {
        // The trial looked for, then the kept test read.
        app.poise_balance_in(&ctx, &[], Some(180.0));
        let st = &mut app.bench.test.poise_trial;
        (st.rx, st.read) = (None, Some(Ok(vec![state(20.0, 0.0)])));
        app.poise_balance_in(&ctx, &[], Some(180.0)).trial
    };
    let file = take.join(balance_core::TRIAL_FILE);
    let text = std::fs::read_to_string(&file).unwrap();
    // The first unreadable from the start, before any trial was found.
    for bad in [Some("not a trial"), None] {
        match bad {
            Some(t) => std::fs::write(&file, t).unwrap(),
            None => std::fs::remove_file(&file).unwrap(),
        }
        app.message = None;
        assert_eq!(answer(&mut app), None, "{bad:?}");
        assert_eq!(said(&app).contains("can't be read"), bad.is_some());
        // Said once, not on every frame.
        app.message = None;
        assert_eq!((answer(&mut app), said(&app)), (None, ""), "{bad:?}");
        std::fs::write(&file, &text).unwrap();
        assert_eq!(answer(&mut app).as_ref(), Some(&trial), "{bad:?}: back");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The wind of the test on show written outside the app reaches the
/// answer when the Watches folder is next scanned, though its session
/// file was seen to change before that (#3427).
#[test]
fn a_wind_the_scan_brings_changes_the_answer() {
    use timegrapher_core::poise_correction::NoShare;
    let ctx = egui::Context::default();
    let (mut k, shown, first) = with_a_share("3427scan", &ctx);
    timegrapher_core::full_wind::set_take_wind_h(&k.newer, Some(24.0)).unwrap();
    let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
    assert_eq!(got.correction, Some(first), "not scanned yet");
    k.app.scan_library();
    let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
    let why = NoShare::WindStates;
    assert_eq!(got.correction.unwrap().outcome, Outcome::NoShare { why });
    cleared(k);
}

/// Three kept tests, the trial with the oldest: the middle one is the test
/// after it and the one on show the later. The answer is core's on the
/// three; at two winds each is refused by its own name; and a test newly
/// between takes the middle one's place, the count of takes unchanged
/// (#3427).
#[test]
fn three_kept_tests_are_each_taken_for_what_they_are() {
    let ctx = egui::Context::default();
    let (mut k, _, _) = with_a_share("3427three", &ctx);
    let takes = k.newer.parent().unwrap().to_path_buf();
    let middle = takes.join("2026-11-01 20.00");
    let other = takes.join("2026-10-01 10.00");
    copy_dir(&k.newer, &middle);
    copy_dir(&k.newer, &other);
    k.app.scan_library();
    let rows = k.app.free_table(&ctx).expect("the opened test").upright.0;
    answered(&mut k.app, &ctx, &rows).correction.expect("read");
    let st = &mut k.app.bench.test.poise_trial;
    let read = st.read.clone().unwrap().unwrap();
    assert_eq!(read.len(), 2, "the oldest and the middle one");
    let (before, after) = (state(20.0, 0.0), state(12.0, 0.0));
    (st.read, st.answer) = (Some(Ok(vec![before.clone(), after.clone()])), None);
    let shown = with_wave(&rows, 6.0, 0.0);
    let later = State::of(&shown, None);
    let t = k.trial.trial();
    let want = poise_correction::correct(&before, &after, Some(&later), &t, None, None);
    let got = answered(&mut k.app, &ctx, &shown).correction;
    assert_eq!(got, Some(want));
    for (dir, name) in [
        (&middle, "the test after the trial"),
        (&k.newer.clone(), "the later test"),
    ] {
        two_winds(dir);
        let t = std::time::Instant::now();
        while !said(&k.app).contains(&format!("{name} holds")) {
            let got = k.app.poise_balance_in(&ctx, &shown, Some(180.0));
            assert_eq!(got.correction, None, "{name}");
            assert!(t.elapsed().as_secs() < 120, "{name}: {}", said(&k.app));
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        k.app.set_take_wind(dir, None);
        answered(&mut k.app, &ctx, &shown).correction.expect(name);
    }
    let between = takes.join("2026-11-01 15.00");
    std::fs::remove_dir_all(&other).unwrap();
    copy_dir(&k.newer, &between);
    k.app.scan_library();
    k.app.poise_balance_in(&ctx, &shown, Some(180.0));
    let found = k.app.bench.test.poise_trial.found.as_ref().unwrap();
    assert_eq!(found.1.as_ref().unwrap().after, Tested::Kept(between));
    cleared(k);
}
