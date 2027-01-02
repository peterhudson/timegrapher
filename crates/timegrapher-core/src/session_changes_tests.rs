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

/// `readings` of each test of `list`, read at `lifts` on `cards`, compared.
fn of(
    readings: [&[Reading]; 2],
    list: &[Position],
    lifts: [Option<f64>; 2],
    cards: [Option<&InputId>; 2],
) -> TestChanges {
    let figures = readings.map(crate::text_report::figures);
    let table = figures.each_ref().map(|f| positions_figures(f, list, list));
    let averages = figures.each_ref().map(|f| averages(f, list, list).0);
    test_changes(&[0, 1].map(|i| TestRead {
        readings: readings[i],
        list,
        table: &table[i],
        averages: &averages[i],
        lift_deg: lifts[i],
        card: cards[i],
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
