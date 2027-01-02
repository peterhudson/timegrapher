use super::*;
use crate::stop::table::{averages, positions_figures};
use crate::take::{ClockApplied, ClockFrom};

const SIX: [Position; 6] = Position::ALL;

/// A reading in `position`: its rate, amplitude and beat error from the
/// unlock, with no ± and no clock.
fn reading(position: Position, [rate, amplitude, beat_error]: [f64; 3]) -> Reading {
    let s = crate::scenarios::steady_red(40.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let mut m = measure(&log, None, 0.0, log.duration_s);
    m.rate_s_per_day = Some(rate);
    m.amplitude_deg = Some(amplitude);
    m.beat_error_unlock_ms = Some(beat_error);
    m.beat_error_source = Some(BeatErrorSource::Unlock);
    (m.beat_error_ms, m.confidence) = (None, None);
    Reading {
        label: String::new(),
        position,
        wind_h: None,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: 28_800,
        bph_set: None,
        bph_set_from: None,
        run: None,
        complication: None,
        measurement: m,
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    }
}

/// The six, each `i`th read `by` further on than the first.
fn six(first: [f64; 3], by: [f64; 3]) -> Vec<Reading> {
    let at = |i: usize| [0, 1, 2].map(|k| first[k] + by[k] * i as f64);
    (SIX.into_iter().enumerate())
        .map(|(i, p)| reading(p, at(i)))
        .collect()
}

/// `reading` with a ± on its rate.
fn pm(reading: &mut Reading, se: f64) {
    let of = |se| crate::confidence::Reading { se, no_pm: None };
    reading.measurement.confidence = Some(crate::confidence::Confidence {
        rate: of(Some(se)),
        amplitude: of(None),
        beat_error: of(None),
        rate_pool_values: 0,
    });
}

/// `reading` with its beat error from the drop.
fn from_drop(reading: &mut Reading) {
    let m = &mut reading.measurement;
    (m.beat_error_ms, m.beat_error_source) = (Some(0.3), Some(BeatErrorSource::Drop));
}

fn clock(readings: &mut [Reading]) {
    for r in readings {
        r.measurement.clock_applied = Some(ClockApplied {
            from: ClockFrom::Usb,
            ppm: 50.0,
            sd: None,
        });
    }
}

fn card(name: &str) -> InputId {
    InputId {
        name: name.into(),
        ..InputId::default()
    }
}

/// `readings` of each test, recorded on `cards`.
fn on_cards(readings: [&[Reading]; 2], cards: [Option<&InputId>; 2]) -> [Vec<Reading>; 2] {
    let mut on = readings.map(<[Reading]>::to_vec);
    for (readings, card) in on.iter_mut().zip(cards) {
        for r in readings {
            r.measurement.recorded_on = card.cloned();
        }
    }
    on
}

/// `readings` of each test of `list`, read at `lifts` on `cards`, compared.
fn of(
    readings: [&[Reading]; 2],
    list: &[Position],
    lifts: [Option<f64>; 2],
    cards: [Option<&InputId>; 2],
) -> TestChanges {
    let on = on_cards(readings, cards);
    let figures = readings.map(crate::text_report::figures);
    let table = figures.each_ref().map(|f| positions_figures(f, list, list));
    let averages = figures.each_ref().map(|f| averages(f, list, list).0);
    test_changes(&[0, 1].map(|i| TestRead {
        readings: &on[i],
        list,
        table: &table[i],
        averages: &averages[i],
        lift_deg: lifts[i],
    }))
}

/// Of the six, at one lift on one card.
fn plain(a: &[Reading], b: &[Reading]) -> TestChanges {
    let one = card("USB Audio");
    of([a, b], &SIX, [Some(52.0); 2], [Some(&one); 2])
}

fn text(change: Option<f64>, kind: usize) -> Option<String> {
    change.map(|c| crate::figure_text::signed_text(c, DIGITS[kind]))
}

fn given(changes: &[Change]) -> Vec<bool> {
    changes.iter().map(|c| c.change.is_some()).collect()
}

/// A change is the difference of the two figures as printed, where that of
/// the figures themselves would print otherwise, and its ± is √(a² + b²) of
/// theirs before rounding; with no ± on either it has none.
#[test]
fn a_change_is_of_the_printed_figures_and_its_pm_of_both() {
    // 1.04 and 2.06 print as 1.0 and 2.1: 1.1 by the page, 1.02 by themselves.
    let (mut a, mut b) = (
        six([1.04, 270.4, 0.104], [0.0; 3]),
        six([2.06, 249.6, 0.096], [0.0; 3]),
    );
    let c = plain(&a, &b);
    assert_eq!(c.averages.map(|c| c.se), [None; 3]);
    for (_, changes) in &c.positions {
        let printed = [0, 1, 2].map(|k| text(changes[k].change, k).unwrap());
        assert_eq!(printed, ["+1.1", "-20", "0.00"]);
    }
    assert_eq!(text(c.averages[RATE].change, RATE).unwrap(), "+1.1");
    for r in &mut a {
        pm(r, 0.3);
    }
    assert_eq!(plain(&a, &b).averages[RATE].se, None);
    for r in &mut b {
        pm(r, 0.4);
    }
    let c = plain(&a, &b);
    assert!((c.positions[0].1[RATE].se.unwrap() - 0.5).abs() < 1e-9);
    // An average of six independent readings, each test's.
    let want = 0.5 / 6f64.sqrt();
    assert!((c.averages[RATE].se.unwrap() - want).abs() < 1e-9);
    assert_eq!(c.differences.map(|c| c.se), [None; 4]);
    assert!(c.why.is_empty() && !c.other_positions);
}

/// The other order gives each change the other way.
#[test]
fn the_later_less_the_earlier() {
    let (a, b) = (
        six([1.0, 270.0, 0.1], [1.0, 2.0, 0.1]),
        six([3.0, 250.0, 0.4], [2.0, 3.0, 0.0]),
    );
    let (on, back) = (plain(&a, &b), plain(&b, &a));
    let all = |c: &TestChanges| {
        let positions = c.positions.iter().flat_map(|p| p.1);
        let of = positions.chain(c.averages).chain(c.differences);
        of.map(|c| c.change.unwrap()).collect::<Vec<_>>()
    };
    for (on, back) in all(&on).into_iter().zip(all(&back)) {
        assert!((on + back).abs() < 1e-9, "{on} {back}");
    }
    assert_eq!(text(on.positions[0].1[0].change, 0).unwrap(), "+2.0");
    // The largest differences are 5 and 10 s/d, the largest beat errors
    // 0.6 and 0.4 ms.
    assert_eq!(text(on.differences[0].change, 0).unwrap(), "+5.0");
    assert_eq!(text(on.differences[3].change, 2).unwrap(), "-0.20");
}

/// Each reason keeps back its own figures, in the positions it is for, and
/// every average and difference over one of them; the figures stand.
#[test]
fn what_doesnt_compare_has_no_change_and_says_why() {
    let first = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.1]);
    let later = six([3.0, 250.0, 0.4], [2.0, 3.0, 0.0]);
    let (usb, other) = (card("USB Audio"), card("Line In"));
    let one = [Some(&usb); 2];
    let lift = [Some(52.0); 2];
    let corrected = |mut r: Vec<Reading>| {
        clock(&mut r);
        r
    };
    let with = |f: &dyn Fn(&mut Reading)| {
        let mut r = later.clone();
        r.iter_mut().for_each(f);
        r
    };
    let drop = with(&from_drop);
    let slower = with(&|r| r.bph = 21_600);
    // Rate, amplitude, beat error: whether each has a change.
    type Case<'a> = (
        Vec<Reading>,
        Vec<Reading>,
        [Option<f64>; 2],
        [Option<&'a InputId>; 2],
    );
    let (a, b) = (first.clone(), later.clone());
    let cases: [(Case, [bool; 3], Option<NoChange>); 9] = [
        ((a.clone(), b.clone(), lift, one), [true; 3], None),
        (
            (corrected(a.clone()), corrected(b.clone()), lift, [None; 2]),
            [true; 3],
            None,
        ),
        (
            (corrected(a.clone()), b.clone(), lift, one),
            [false, true, true],
            Some(NoChange::OneCorrected),
        ),
        (
            (a.clone(), b.clone(), lift, [Some(&usb), Some(&other)]),
            [false, true, true],
            Some(NoChange::OtherCard),
        ),
        (
            (a.clone(), b.clone(), lift, [Some(&usb), None]),
            [false, true, true],
            Some(NoChange::CardNotKnown),
        ),
        (
            (a.clone(), b.clone(), [Some(52.0), Some(50.0)], one),
            [true, false, true],
            Some(NoChange::Lifts(LiftGap::Differ(52.0, 50.0))),
        ),
        (
            (a.clone(), b.clone(), [Some(52.0), None], one),
            [true, false, true],
            Some(NoChange::Lifts(LiftGap::NotRecorded(false, true))),
        ),
        (
            (a.clone(), drop, lift, one),
            [true, true, false],
            Some(NoChange::BeatErrorSources),
        ),
        (
            (a, slower, [Some(52.0), Some(50.0)], [None; 2]),
            [false; 3],
            Some(NoChange::BeatRates),
        ),
    ];
    for ((a, b, lifts, cards), change, why) in cases {
        let c = of([&a, &b], &SIX, lifts, cards);
        for (p, changes) in &c.positions {
            assert_eq!(given(changes), change, "{why:?} {p:?}");
            assert!(changes.iter().all(|c| c.of.iter().all(Option::is_some)));
        }
        assert_eq!(given(&c.averages), change, "{why:?}");
        let [rate, amplitude, beat_error] = change;
        assert_eq!(
            given(&c.differences),
            [rate, rate, amplitude, beat_error],
            "{why:?}"
        );
        let said: Vec<_> = why.into_iter().map(|w| (w, Vec::new())).collect();
        assert_eq!(c.why, said);
        assert!(!c.other_positions, "{why:?}");
    }

    // One position alone: its own change goes, with every figure over it.
    let mut b = corrected(later);
    b[2].measurement.clock_applied = None;
    let c = of([&corrected(first), &b], &SIX, lift, one);
    let rates: Vec<Change> = c.positions.iter().map(|p| p.1[RATE]).collect();
    assert_eq!(given(&rates), [true, true, false, true, true, true]);
    assert_eq!(given(&c.averages), [false, true, true]);
    assert_eq!(c.why, [(NoChange::OneCorrected, vec![SIX[2]])]);
}

/// A position one test lacks has its row and no change, and no average or
/// difference over it has one: only of the figure that is missing.
#[test]
fn figures_of_other_positions_have_no_change() {
    let a = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.1]);
    let mut b = six([3.0, 250.0, 0.4], [2.0, 3.0, 0.0]);
    b[3].measurement.amplitude_deg = None;
    let c = plain(&a, &b);
    assert_eq!(given(&c.positions[3].1), [true, false, true]);
    assert_eq!(c.positions[3].1[AMPLITUDE].of, [Some(276.0), None]);
    assert_eq!(given(&c.averages), [true, false, true]);
    assert_eq!(given(&c.differences), [true, true, false, true]);
    assert!(c.other_positions && c.why.is_empty());

    // One whose beat error is from the drop is in no average of beat error
    // from the unlock, so that the other test has none there takes nothing.
    let (mut none, mut drop) = (a.clone(), a.clone());
    none[3].measurement.beat_error_unlock_ms = None;
    none[3].measurement.beat_error_source = None;
    from_drop(&mut drop[3]);
    let c = plain(&none, &drop);
    assert_eq!(given(&c.positions[3].1), [true, true, false]);
    assert_eq!(given(&c.averages), [true; 3]);
    assert!(!c.other_positions && c.why.is_empty());

    // A position on the half hour that one test lacks is in its averages and
    // not in vertical minus horizontal.
    let half = [&a[..], &[reading(Position::H1h30, [9.0, 280.0, 0.9])]].concat();
    let list = [&SIX[..], &[Position::H1h30]].concat();
    let one = card("USB Audio");
    let c = of([&half, &a], &list, [Some(52.0); 2], [Some(&one); 2]);
    assert_eq!(given(&c.averages), [false; 3]);
    assert_eq!(given(&c.differences), [false, true, true, false]);

    // As many positions in each, but not the same: the first lacks the
    // second of them and keeps its place in the order.
    let (mut a, mut b) = (a, b);
    a.remove(1);
    b.remove(3);
    let c = plain(&a, &b);
    let order: Vec<Position> = c.positions.iter().map(|p| p.0).collect();
    assert_eq!(order, SIX);
    assert_eq!(given(&c.averages), [false; 3]);
    assert_eq!(given(&c.differences), [false; 4]);
}

/// Only what a figure is over keeps back its change: the later test's further
/// position too, one reading of two that isn't corrected, and not a position
/// that was read again.
#[test]
fn only_what_a_figure_is_over_keeps_back_its_change() {
    let one = card("USB Audio");
    let half = Position::H1h30;
    let list = [&SIX[..], &[half]].concat();
    let over = |a: &[Reading], b: &[Reading], lifts: [f64; 2]| {
        of([a, b], &list, lifts.map(Some), [Some(&one); 2])
    };
    let a = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.1]);
    let more = [&a[..], &[reading(half, [9.0, 280.0, 0.9])]].concat();
    let c = over(&a, &more, [52.0; 2]);
    assert_eq!(given(&c.averages), [false; 3]);
    assert!(c.other_positions);

    let (mut one_clock, mut both) = (more.clone(), more.clone());
    clock(&mut both);
    clock(&mut one_clock[..6]);
    let c = over(&both, &one_clock, [52.0; 2]);
    assert_eq!(given(&c.differences), [false, true, true, true]);
    assert_eq!(c.why, [(NoChange::OneCorrected, [half].to_vec())]);

    let again = [&a[..], &a[..1]].concat();
    assert_eq!(given(&over(&a, &again, [52.0; 2]).averages), [true; 3]);
    let corrected = [&both[..6], &a[..1]].concat();
    let c = over(&both[..6], &corrected, [52.0; 2]);
    assert_eq!(given(&c.positions[0].1), [false, true, true]);

    // A beat rate that differs is said once, of its one position.
    let mut slower = a.clone();
    slower[2].bph = 21_600;
    let why = [(NoChange::BeatRates, [SIX[2]].to_vec())];
    assert_eq!(over(&a, &slower, [52.0; 2]).why, why);

    // With a reason given, or no average in one test, it isn't also said
    // that the positions are others.
    slower.iter_mut().for_each(|r| r.bph = 21_600);
    assert!(!over(&a, &slower[..5], [52.0; 2]).other_positions);
    assert!(!over(&a, &a[..1], [52.0; 2]).other_positions);

    // A position with a rate alone isn't one the amplitude's reason is of.
    let mut no_amplitude = a.clone();
    no_amplitude[3].measurement.amplitude_deg = None;
    let c = over(&a, &no_amplitude, [52.0, 50.0]);
    let lifts = NoChange::Lifts(LiftGap::Differ(52.0, 50.0));
    assert_eq!(c.why, [(lifts, Vec::new())]);
}

/// A list that has one position twice is another average than one that has
/// another twice, and the same one compares.
#[test]
fn an_average_counts_a_position_as_often_as_its_list_has_it() {
    let [x, y, ..] = SIX;
    let list = [x, x, y, y];
    let at = |ps: &[Position]| -> Vec<Reading> {
        ps.iter().map(|p| reading(*p, [1.0, 270.0, 0.1])).collect()
    };
    let one = card("USB Audio");
    let c = |a: &[Position], b: &[Position]| {
        of([&at(a), &at(b)], &list, [Some(52.0); 2], [Some(&one); 2]).averages
    };
    assert_eq!(given(&c(&[x, x, y], &[x, x, y])), [true; 3]);
    assert_eq!(given(&c(&[x, x, y], &[x, y, y])), [false; 3]);
}

/// A lift angle that differs, or is missing, is said of the test by the name
/// the page has for it.
#[test]
fn a_lift_gap_names_the_two_tests() {
    let text = |why: NoChange| why.text(["15 Dec", "16 Dec"], ["on 15 Dec", "on 16 Dec"]);
    assert_eq!(
        text(NoChange::Lifts(LiftGap::Differ(52.0, 50.5))),
        "No amplitude change is given: the two tests used different lift angles \
         (52° on 15 Dec, 50.5° on 16 Dec)."
    );
    assert_eq!(
        text(NoChange::Lifts(LiftGap::NotRecorded(false, true))),
        "No amplitude change is given: the 16 Dec test's lift angle wasn't recorded."
    );
}

/// The same as a full-wind test and the half 24 hours later, of the six.
fn halves(
    readings: [&[Reading]; 2],
    lifts: [Option<f64>; 2],
    cards: [Option<&InputId>; 2],
) -> Comparison {
    let readings = on_cards(readings, cards);
    let [full, later] = readings.each_ref().map(|r| crate::text_report::figures(r));
    let on = [0, 1].map(|i| ReadOn::of(&readings[i], lifts[i]));
    comparison(&full, 24.0, &later, on.each_ref(), [&SIX; 2]).unwrap()
}

/// The rate and amplitude changes of `c` by position.
fn changes_of(c: &Comparison) -> Vec<(Position, [Option<f64>; 2])> {
    c.rows.iter().map(|(p, v)| (*p, [v[2], v[5]])).collect()
}

/// A full-wind test and its later half have the changes any two tests have,
/// each the difference of its printed figures, and no change for the same
/// reasons (Norm 268 on #4878).
#[test]
fn two_halves_change_as_any_two_tests_do() {
    // Each 1.02 apart and, as printed, 1.1.
    let full = six([1.04, 270.4, 0.1], [1.0, 2.0, 0.0]);
    let later = six([2.06, 249.6, 0.1], [1.0, 2.0, 0.0]);
    let (usb, other) = (card("USB Audio"), card("Line In"));
    let (one, lift) = ([Some(&usb); 2], [Some(52.0); 2]);
    let (mut clocked, mut half_clocked, mut slower) = (later.clone(), later.clone(), later.clone());
    clock(&mut clocked);
    clock(&mut half_clocked[2..4]);
    slower[1].bph = 21_600;
    let none = [None; 2];
    let cases = [
        ([&full, &later], lift, one),
        ([&full, &clocked], lift, one),
        ([&clocked, &clocked], lift, none),
        ([&full, &half_clocked], lift, one),
        ([&full, &later], lift, [Some(&usb), Some(&other)]),
        ([&full, &later], lift, [Some(&usb), None]),
        ([&full, &later], [Some(52.0), Some(50.0)], one),
        ([&full, &clocked], [None, Some(50.0)], one),
        ([&full, &slower], lift, one),
    ];
    for (i, (readings, lifts, cards)) in cases.into_iter().enumerate() {
        let readings = readings.map(|r| &r[..]);
        let any = of(readings, &SIX, lifts, cards);
        let want: Vec<_> = (any.positions.iter())
            .map(|(p, c)| (*p, [c[RATE].change, c[AMPLITUDE].change]))
            .collect();
        let c = halves(readings, lifts, cards);
        assert_eq!(changes_of(&c), want, "{i}");
        assert_eq!(c.why, any.why, "{i}");
    }

    let c = halves([&full, &later], lift, one);
    let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
    assert!(changes_of(&c)
        .iter()
        .all(|(_, v)| near(v[0], 1.1) && near(v[1], -20.0)));
    // The means are 3.54 and 4.56, which print as 3.5 and 4.6.
    assert!(near(c.im, 1.1) && near(c.ie, 1.1));
}

/// The charts of a later half draw the full-wind figure, and so its arrow,
/// where the two tests' figures have a change and nowhere else, whatever
/// the reason there is none (Norm 268 on #4890).
#[test]
fn the_charts_draw_the_full_wind_figures_that_compare() {
    use crate::position_line::test_lines;
    let full = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.0]);
    let later = six([2.0, 250.0, 0.1], [1.0, 2.0, 0.0]);
    let (usb, other) = (card("USB Audio"), card("Line In"));
    let (one, lift) = ([Some(&usb); 2], [Some(52.0); 2]);
    let with = |f: &dyn Fn(&mut [Reading])| {
        let mut r = later.clone();
        f(&mut r);
        r
    };
    let clocked = with(&|r| clock(r));
    let half_clocked = with(&|r| clock(&mut r[2..4]));
    let slower = with(&|r| r[1].bph = 21_600);
    let dropped = with(&|r| from_drop(&mut r[5]));
    // How many of the six have a rate, an amplitude and a beat error drawn.
    let cases = [
        (&later, lift, one, [6, 6, 6]),
        (&clocked, lift, one, [0, 6, 6]),
        (&half_clocked, lift, one, [4, 6, 6]),
        (&later, lift, [Some(&usb), Some(&other)], [0, 6, 6]),
        (&later, lift, [Some(&usb), None], [0, 6, 6]),
        (&later, [Some(52.0), Some(50.0)], one, [6, 0, 6]),
        (&later, [Some(52.0), None], one, [6, 0, 6]),
        (&slower, lift, one, [5, 5, 5]),
        (&dropped, lift, one, [6, 6, 5]),
    ];
    for (i, (later, lifts, cards, want)) in cases.into_iter().enumerate() {
        let changes = of([&full, later], &SIX, lifts, cards);
        let readings = on_cards([&full, later], cards);
        let [f, l] = readings.each_ref().map(|r| crate::text_report::figures(r));
        let on = [0, 1].map(|i| ReadOn::of(&readings[i], lifts[i]));
        let lines = test_lines(Some(24.0), (&l, &SIX), &[], Some((&f, &SIX, &on)));
        for (kind, line) in [&lines.rate, &lines.amplitude, &lines.beat_error]
            .into_iter()
            .enumerate()
        {
            for lane in &line.lanes {
                let p = Position::parse(lane.position).unwrap();
                let row = changes.positions.iter().find(|c| c.0 == p).unwrap();
                let Change { of, change, .. } = row.1[kind];
                assert_eq!(lane.value, of[1], "{i} {kind} {p:?}");
                let drawn = of[0].filter(|_| change.is_some());
                assert_eq!(lane.full_wind, drawn, "{i} {kind} {p:?}");
                assert_eq!(lane.hover.contains("Full wind test"), drawn.is_some());
            }
            let drawn = line.lanes.iter().filter(|l| l.full_wind.is_some()).count();
            assert_eq!(drawn, want[kind], "{i} {kind}");
            assert_eq!(line.key.is_some(), drawn > 0, "{i} {kind}");
        }
    }
}

/// Where the later half has no figure there is no change to hold back: the
/// full-wind one is still given, but not an amplitude at another lift.
#[test]
fn a_full_wind_figure_stands_where_the_later_half_has_none() {
    use crate::position_line::test_lines;
    let full = six([1.0, 270.0, 0.1], [0.0; 3]);
    let mut later = full.clone();
    let m = &mut later[0].measurement;
    (m.rate_s_per_day, m.amplitude_deg) = (None, None);
    let [f, l] = [&full, &later].map(|r| crate::text_report::figures(r));
    for (lift, amplitude) in [(52.0, Some(270.0)), (50.0, None)] {
        // No sound card named: no rate has a change.
        let on = [
            ReadOn::of(&full, Some(52.0)),
            ReadOn::of(&later, Some(lift)),
        ];
        let lines = test_lines(Some(24.0), (&l, &SIX), &[], Some((&f, &SIX, &on)));
        let at = |line: &crate::position_line::PositionLine, p: Position| {
            let lane = line.lanes.iter().find(|l| l.position == p.common());
            lane.unwrap().full_wind
        };
        let p = later[0].position;
        assert_eq!(at(&lines.rate, p), Some(1.0));
        assert_eq!(at(&lines.rate, later[1].position), None);
        assert_eq!(at(&lines.amplitude, p), amplitude, "{lift}");
    }
}

/// Ie is the difference of the two means as they print, not the mean of the
/// printed changes.
#[test]
fn ie_is_of_the_means_as_printed() {
    let one = card("USB Audio");
    let c = |by: [f64; 6]| {
        let full = six([1.04, 270.0, 0.1], [0.0; 3]);
        let mut later = full.clone();
        for (r, by) in later.iter_mut().zip(by) {
            r.measurement.rate_s_per_day = Some(1.04 + by);
        }
        let c = halves([&full, &later], [Some(52.0); 2], [Some(&one); 2]);
        [c.im, c.ie].map(|v| text(v, RATE).unwrap())
    };
    // One changes from 1.0 to 1.1 and the mean stays at 1.0.
    assert_eq!(c([0.02, 0.0, 0.0, 0.0, 0.0, 0.0]), ["+0.1", "0.0"]);
}

/// Im and Ie are given only where every rate each is over compares: crown
/// right is not in Im, so alone it keeps back Ie.
#[test]
fn a_rate_that_doesnt_compare_keeps_back_what_is_over_it() {
    let full = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.0]);
    let mut later = six([3.0, 250.0, 0.1], [1.0, 2.0, 0.0]);
    clock(&mut later);
    let mut corrected = full.clone();
    clock(&mut corrected);
    let given = |full: &[Reading]| {
        let c = halves([full, &later], [Some(52.0); 2], [None; 2]);
        [c.im.is_some(), c.ie.is_some()]
    };
    assert_eq!(given(&corrected), [true; 2]);
    assert_eq!(given(&full), [false; 2]);
    for (i, p) in SIX.into_iter().enumerate() {
        let mut one = corrected.clone();
        one[i].measurement.clock_applied = None;
        assert_eq!(given(&one), [p == Position::H12, false], "{p:?}");
        // One that wasn't read in both is in neither.
        one[i].measurement.rate_s_per_day = None;
        assert_eq!(given(&one), [true; 2], "{p:?}");
    }
}

/// Results an older build kept don't say whether their rates are corrected:
/// not known, and so no rate change, whichever half they are, on one card or
/// not; nor does a test that says nothing of the position.
#[test]
fn a_correction_not_known_gives_no_rate_change() {
    let mut readings = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.0]);
    clock(&mut readings);
    let figures = crate::text_report::figures(&readings);
    let known = ReadOn::of(&readings, Some(52.0));
    let mut not = known.clone();
    for r in &mut not.rates {
        (r.corrected, r.card) = (None, Some(card("USB Audio")));
    }
    let silent = ReadOn {
        rates: Vec::new(),
        ..known.clone()
    };
    for on in [[&known, &not], [&not, &known], [&not; 2], [&known, &silent]] {
        let c = comparison(&figures, 24.0, &figures, on, [&SIX; 2]).unwrap();
        assert!(changes_of(&c).iter().all(|(_, v)| *v == [None, Some(0.0)]));
        assert_eq!((c.im, c.ie), (None, None));
        assert_eq!(c.why, [(NoChange::CorrectionNotKnown, Vec::new())]);
        let notes = c.notes(crate::reading_text::WindHours::measured(24.0), &|_| {
            unreachable!("of all")
        });
        assert_eq!(
            notes,
            [
                "No rate change is given: it isn't known whether both rates are corrected for \
                 the sound card's clock."
            ]
        );
    }
    let c = comparison(&figures, 24.0, &figures, [&known; 2], [&SIX; 2]).unwrap();
    assert!(c.why.is_empty() && c.im.is_some() && c.ie.is_some());
}

/// A list with a position twice counts only the readings that give the
/// average its figure, from the average's source.
#[test]
fn an_average_counts_only_the_readings_that_give_its_figure() {
    let [x, y, ..] = SIX;
    let list = [x, x, y, y];
    let at = |ps: &[Position]| -> Vec<Reading> {
        ps.iter().map(|p| reading(*p, [1.0, 270.0, 0.1])).collect()
    };
    let one = card("USB Audio");
    let c =
        |a: &[Reading], b: &[Reading]| of([a, b], &list, [Some(52.0); 2], [Some(&one); 2]).averages;
    let (once, mut twice) = (at(&[x, y]), at(&[x, x, y]));
    assert_eq!(given(&c(&once, &twice)), [false; 3]);
    twice[1].measurement.amplitude_deg = None;
    assert_eq!(given(&c(&once, &twice)), [false, true, false]);
    from_drop(&mut twice[1]);
    assert_eq!(given(&c(&once, &twice)), [false, true, true]);
}

/// Why a position has no change holds back no average that leaves the
/// position out: its beat error is from the drop in both tests, and the
/// averages are from the unlock.
#[test]
fn a_reason_holds_back_only_the_averages_over_its_position() {
    let mut a = six([1.0, 270.0, 0.1], [1.0, 2.0, 0.1]);
    from_drop(&mut a[3]);
    let mut b = a.clone();
    b[3].bph = 21_600;
    let c = plain(&a, &b);
    assert_eq!(given(&c.positions[3].1), [false; 3]);
    assert_eq!(given(&c.averages), [false, false, true]);
}
