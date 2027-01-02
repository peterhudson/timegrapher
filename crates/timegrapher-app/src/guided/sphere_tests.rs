use super::*;
use crate::guided::tests::{drawn_with, six_readings};
use timegrapher_core::sphere::SphereSize;

const SIZE: SphereSize = SphereSize::P26;

/// A test of [`SIZE`] with `visits` done, each position's rate its place
/// in the list, as round 1 visits it, and `step` under way.
fn test_at(visits: usize) -> Test {
    let mut test = Test::sphere(SIZE).timed(20.0, 60.0);
    let order = test.order().to_vec();
    let list = &order[..26];
    let one = &six_readings()[0];
    for (i, p) in order[..visits].iter().copied().enumerate() {
        let place = list.iter().position(|q| *q == p).unwrap();
        let from = i as f64 * 90.0 + 20.0;
        test.spans.push((p, from, from + 60.0));
        let mut r = one.clone();
        (r.position, r.label) = (p.core(), p.code().into());
        r.measurement.rate_s_per_day = Some(place as f64);
        test.done.push(r);
    }
    test.step = visits.min(test.order().len() - 1);
    test
}

/// The banner says the position, what is done there, which visit of which
/// round it is and the time left, in every phase; while the stand turns
/// on it is the position turned to.
#[test]
fn the_banner_says_where_the_test_is() {
    let words = |visits: usize, step: usize, phase| {
        let mut test = test_at(visits);
        test.step = step;
        let w = banner_words(&test, phase).unwrap();
        (w.title, format!("{}. {}", w.doing, w.place), w.far)
    };
    let name = |i: usize| test_at(0).step_name(i);
    let (title, said, far) = words(21, 21, Phase::Measuring(42.0));
    assert_eq!(title, name(21));
    let want = "Measuring, 42 s. Round 1: 22 of 26. About 50 min left";
    assert_eq!(said, want.replace("50 min", &left(18.0, 30)));
    assert_eq!(far, 21.0 / 52.0);
    let (title, said, _) = words(26, 25, Phase::Moving);
    assert_eq!(title, name(26), "turning on");
    assert!(
        said.starts_with("The stand is turning. Round 2: 1 of 26"),
        "{said}"
    );
    let (title, said, _) = words(25, 25, Phase::Settling(7.4));
    assert_eq!(title, name(25));
    assert!(
        said.starts_with("Settling, 8 s. Round 1: 26 of 26"),
        "{said}"
    );
    assert!(words(3, 3, Phase::Paused)
        .1
        .starts_with("Paused. Round 1: 4"));
    assert!(words(3, 3, Phase::Held)
        .1
        .starts_with("Held by E-STOP. Round 1: 4"));

    // The third visits, once asked.
    let mut test = test_at(52);
    test.done[30].measurement.rate_s_per_day = Some(90.0);
    assert!(test.add_third_visits() && !test.add_third_visits());
    test.step = 52;
    let w = banner_words(&test, Phase::Measuring(0.0)).unwrap();
    assert!(w.place.starts_with("Third visits: 1 of 1. "), "{}", w.place);
    assert!(banner_words(&test, Phase::Finished).is_none());
    assert!(banner_words(&Test::new(), Phase::Turn).is_none());
}

/// The banner's buttons keep their place and stay inside the pane while
/// the words beside them change, in the narrowest pane as in a wide one,
/// and the words stay clear of them.
#[test]
fn the_banners_buttons_stay_where_they_are() {
    let say = |title: &str, doing: &str, place: &str| BannerWords {
        title: title.into(),
        doing: doing.into(),
        place: place.into(),
        far: 0.5,
    };
    let said = [
        say(
            "Dial Up",
            "Settling, 9 s",
            "Round 1: 2 of 50. About 1 h left",
        ),
        say(
            "11:30 Down, dial 49° down",
            "Measuring, 10 s",
            "Round 2: 22 of 50. About 50 min left",
        ),
        say("Crown Right", "The stand waits here.", ""),
    ];
    for w in [300.0, 448.0, 1000.0, 1800.0] {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut at = Vec::new();
        for words in said.iter().flat_map(|w| [w, w]) {
            let size = egui::Vec2::new(w, 400.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut buttons = Vec::new();
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    buttons.clear();
                    plain_banner(ui, words, |ui| {
                        for b in ["Restart", "Pause"] {
                            buttons.push(ui.add(theme::secondary(ui, b)).rect);
                        }
                    });
                });
            });
            let left = buttons[1].left();
            assert!(buttons[0].right() <= w && left < buttons[0].left());
            for s in &out.shapes {
                let egui::Shape::Text(t) = &s.shape else {
                    continue;
                };
                let text = t.galley.text();
                let drawn = t.visual_bounding_rect();
                let button = matches!(text, "Restart" | "Pause");
                assert!(button || drawn.right() <= left, "{text} at {w}");
                let beside = drawn.top() < buttons[0].center().y;
                assert!(text != words.title || beside, "{text} at {w}: {drawn}");
            }
            at.push(buttons);
        }
        assert!(at.iter().all(|b| *b == at[0]), "{w}: {at:?}");
    }
}

/// A finished whole-sphere test offers no measuring of its last position
/// again, which its rounds couldn't take in; the six positions' does.
#[test]
fn no_last_position_is_measured_again() {
    let ended = |mut test: Test| {
        test.step = test.order().len();
        test.readings = Some(test.done.clone());
        test.take_carries_on = true;
        assert!(test.ended_whole());
        test.last_again()
    };
    assert_eq!(ended(test_at(52)), None);
    let mut six = Test::new();
    six.done = six_readings();
    six.spans = (six.order().iter().enumerate())
        .map(|(i, p)| (*p, i as f64 * 90.0, i as f64 * 90.0 + 60.0))
        .collect();
    assert_eq!(ended(six), Some(5));
}

/// Core's words for the time left, without theirs around it.
fn left(left_s: f64, visits: usize) -> String {
    let words = left_words(left_s, visits, 20.0, 60.0);
    words
        .trim_start_matches("About ")
        .trim_end_matches(" left")
        .into()
}

/// The texts of a pane, each with where it was drawn.
fn texts(
    test: Option<&Test>,
    phase: Option<Phase>,
    saved: Option<&FullWind>,
) -> Vec<(String, f32)> {
    let drawn = drawn_with(test, phase, saved, None);
    drawn.into_iter().map(|(t, r)| (t, r.top())).collect()
}

/// The rows' names of a pane, top to bottom.
fn rows(drawn: &[(String, f32)]) -> Vec<String> {
    let named: Vec<String> = (SIZE.stops().iter())
        .filter_map(|s| Some(s.key()?.label_in(Names::default())))
        .collect();
    let from = drawn
        .iter()
        .find(|d| d.0 == "Largest Difference")
        .unwrap()
        .1;
    let mut rows: Vec<_> = drawn
        .iter()
        .filter(|d| named.contains(&d.0) && d.1 > from)
        .collect();
    rows.sort_by(|a, b| a.1.total_cmp(&b.1));
    rows.iter().map(|d| d.0.clone()).collect()
}

/// While it runs the pane has every position in the order round 1 visits
/// them, under the three figures over them; done, and opened again from
/// its file, the usual six and then the fastest first. Nothing offers the
/// test 24 hours later.
#[test]
fn the_pane_lists_the_positions_as_visited_then_fastest_first() {
    let has = |drawn: &[(String, f32)], t: &str| drawn.iter().any(|d| d.0 == t);
    let label = |p: &session::Position| p.label_in(Names::default());
    let list: Vec<session::Position> = SIZE.stops().iter().filter_map(|s| s.key()).collect();
    let running = test_at(5);
    let drawn = texts(Some(&running), Some(Phase::Measuring(3.0)), None);
    assert_eq!(rows(&drawn), list.iter().map(label).collect::<Vec<_>>());
    for t in [
        "Average Over the Sphere",
        "Average of the Usual Six",
        "Needs 24 of 26 positions",
    ] {
        assert!(has(&drawn, t), "{t}: {drawn:?}");
    }
    assert!(has(&drawn, "Pause") && has(&drawn, "Restart"));

    let mut done = test_at(52);
    done.readings = Some(done.done.clone());
    let about = About {
        watch: String::new(),
        ..Default::default()
    };
    let kept = done.kept_so_far(&about).unwrap();
    assert_eq!((kept.positions.len(), kept.stops.len()), (26, 26));
    let six = session::Position::ALL;
    let mut rest: Vec<_> = list.iter().filter(|p| !six.contains(p)).collect();
    rest.reverse();
    let want: Vec<String> = six.iter().chain(rest).map(label).collect();
    for drawn in [
        texts(Some(&done), Some(Phase::Finished), None),
        texts(None, None, Some(&kept)),
    ] {
        assert_eq!(rows(&drawn), want);
        assert!(!has(&drawn, "Needs 24 of 26 positions"));
        assert!(!drawn.iter().any(|d| d.0.contains("24 Hours")), "{drawn:?}");
        let drift = "Corrected for a drift of 0.0 s/d per hour.";
        assert!(has(&drawn, drift), "{drawn:?}");
    }
}

/// A visit that gave no rate is said under the table until another visit to
/// its position gives one.
#[test]
fn a_visit_with_no_rate_is_said_until_another_has_one() {
    let notes = |visits: usize| {
        let mut test = test_at(visits);
        let m = &mut test.done[4].measurement;
        (m.watch_heard, m.rate_s_per_day) = (false, None);
        let mut notes = test.sphere_notes(Names::default());
        // The fixture's readings are all said to be short.
        notes.retain(|n| n.contains("No regular beat found"));
        notes
    };
    let name = test_at(0).order()[4].core().label_in(Names::default());
    let said = notes(5);
    assert!(said.len() == 1 && said[0].starts_with(&name), "{said:?}");
    // Round 2 begins with that position.
    assert_eq!(notes(27), Vec::<String>::new());
}

/// A visit the saved take left out takes no word from the position's other
/// visit, and is said itself only until that one has a rate.
#[test]
fn a_visit_left_out_keeps_what_is_said_of_the_other() {
    let names = Names::default();
    let mut test = test_at(52);
    let p = test.order()[4].core();
    let other = (5..52).find(|i| test.order()[*i].core() == p).unwrap();
    let whole = test.sphere_notes(names);
    let of = |notes: Vec<String>| -> Vec<String> {
        let name = p.label_in(names);
        notes.into_iter().filter(|n| n.starts_with(&name)).collect()
    };
    assert!(!of(whole.clone()).is_empty(), "the fixture's: {whole:?}");
    let blank = |test: &mut Test, i: usize| {
        let m = &mut test.done[i].measurement;
        (m.rate_s_per_day, m.amplitude_deg) = (None, None);
        (m.beat_error_ms, m.beat_error_unlock_ms) = (None, None);
    };
    blank(&mut test, 4);
    test.saved_read = SavedRead::Read;
    test.left_out = vec![(p, "too short".into())];
    assert_eq!(of(test.sphere_notes(names)), of(whole));
    blank(&mut test, other);
    let said = of(test.sphere_notes(names));
    assert!(said.len() == 1 && said[0].contains("too short"), "{said:?}");
}
