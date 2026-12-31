use super::table::{
    is_the_six, kept_list, largest_difference_label, largest_difference_name, list_figures,
    positions_figures, StopFigures, LARGEST_DIFFERENCE,
};
use super::*;
use crate::session::FigureSes;
use crate::test_marks::{Test, TestMarks};
use PositionNames::{Crown, HourDown, HourUp, Pendant};

/// A Dynamic Poise test's stops are the eight upright positions in the
/// order it runs them, 9H first: half way round, then 45° clockwise, in
/// turn (#4359). Each is run once.
#[test]
fn the_poise_stops_go_half_way_round_then_45_clockwise() {
    let stops = Stop::poise();
    let hours: Vec<String> = stops.iter().map(|s| s.code().unwrap()).collect();
    let run = ["9H", "3H", "1H30", "7H30", "6H", "12H", "10H30", "4H30"];
    assert_eq!(hours, run);
    let at: Vec<Position> = stops.iter().map(|s| s.position().unwrap()).collect();
    for (i, w) in at.windows(2).enumerate() {
        let deg = if i.is_multiple_of(2) { 180.0 } else { 45.0 };
        let turned = crate::pose::turn(w[0], w[1]);
        assert_eq!(turned, Some(crate::pose::Turn::Rotate { deg }), "{w:?}");
    }
    assert!(Position::UPRIGHT.iter().all(|p| at.contains(p)));
}

/// Typed angles are never a named position, even on one's angles (no
/// snapping, Norm 175 Q6a), and need a name and numbers.
#[test]
fn typed_angles_are_never_a_named_position() {
    let s = Stop::typed(" Wrist Out ", 0.0, 0.0).unwrap();
    assert_eq!(s.position(), None);
    assert_eq!(s.top_deg(), None);
    assert_eq!(s.code(), None);
    assert_eq!(s.label_in(Crown), "Wrist Out");
    assert_eq!(s.label_in(HourDown), "Wrist Out");
    assert_eq!(s.also_in(Crown), None);
    assert_eq!(
        Stop::typed("  ", 0.0, 0.0),
        Err("A typed stop needs a name".into())
    );
    assert_eq!(
        Stop::typed("Wrist Out", f64::NAN, 0.0),
        Err("Wrist Out: tilt and rotation must be numbers".into())
    );
    for (t, r) in [(f64::INFINITY, 0.0), (0.0, f64::NEG_INFINITY)] {
        assert_eq!(
            Stop::typed("Wrist Out", t, r),
            Err("Wrist Out: tilt and rotation must be numbers".into())
        );
    }
}

/// A position's names are parsed; an hour no position has at the top,
/// such as a dial stop's of the 12 and 16 stop tests that went in #3284,
/// is none.
#[test]
fn only_the_positions_names_are_parsed() {
    assert_eq!(Stop::parse("CU"), Some(Stop::Position(Position::H3)));
    assert_eq!(Stop::parse("7:30D"), Some(Stop::Position(Position::H1h30)));
    assert_eq!(Stop::parse("1H30"), Some(Stop::Position(Position::H1h30)));
    for s in [
        "13h",
        "12h50",
        "wrist out",
        "",
        "12h45",
        "6:45d",
        "1H",
        "1 up",
        "7D",
    ] {
        assert_eq!(Stop::parse(s), None, "{s}");
    }
}

/// A position is stored as today; typed angles with their name. Each reads back the same; a bad
/// one is refused, saying why.
#[test]
fn stops_are_stored_and_read_back() {
    let cases = [
        (Stop::Position(Position::H3), r#""3H""#),
        (Stop::Position(Position::CH), r#""CH""#),
        (
            Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
            r#"{"name":"Wrist Out","tilt_deg":30.0,"rotation_deg":90.0}"#,
        ),
    ];
    for (stop, json) in cases {
        assert_eq!(serde_json::to_string(&stop).unwrap(), json);
        assert_eq!(serde_json::from_str::<Stop>(json).unwrap(), stop, "{json}");
    }
    let refused = |json: &str| serde_json::from_str::<Stop>(json).unwrap_err().to_string();
    assert!(refused(r#""12H40""#).contains("names no position"));
    assert!(refused(r#"{"name":"","tilt_deg":1.0,"rotation_deg":2.0}"#).contains("needs a name"));
    // A name entry now refuses still reads back from a file, so a take
    // kept under it keeps every mark (Felix 40 on #3067).
    let kept = r#"{"name":"Crown Up","tilt_deg":30.0,"rotation_deg":90.0}"#;
    assert_eq!(
        serde_json::from_str::<Stop>(kept).unwrap(),
        Stop::Typed {
            name: "Crown Up".into(),
            tilt_deg: 30.0,
            rotation_deg: 90.0
        }
    );
}

/// Test marks keep the stops only where one is not a named position, so
/// a take of named positions is written as before; a count that doesn't
/// match what was measured is refused.
#[test]
fn test_marks_keep_stops_only_beyond_the_positions() {
    let dir = std::env::temp_dir().join(format!("otg-stop-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let measured = vec![(10.0, 70.0), (90.0, 150.0)];
    let plain = TestMarks::new(Test::Positions, Vec::new(), measured.clone());
    let named = plain
        .clone()
        .with_stops(vec![
            Stop::Position(Position::CH),
            Stop::Position(Position::CB),
        ])
        .unwrap();
    assert_eq!(named.to_json(), plain.to_json());
    assert_eq!(named.stops(), None);
    let list = vec![
        Stop::Position(Position::CH),
        Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
    ];
    let typed = plain.clone().with_stops(list.clone()).unwrap();
    assert!(typed.to_json().contains(r#""name": "Wrist Out""#));
    std::fs::write(dir.join(crate::test_marks::FILE), typed.to_json()).unwrap();
    let back = TestMarks::read(&dir).unwrap().unwrap();
    assert_eq!(back.stops(), Some(list.as_slice()));
    // Not one stop for each measured: refused when kept, and when read.
    let one = TestMarks::new(Test::Positions, Vec::new(), vec![(10.0, 70.0)]);
    let refused = "test-marks.json: 2 stops for 1 measured";
    assert_eq!(one.with_stops(list), Err(refused.into()));
    let mut short = typed.clone();
    short.measured.truncate(1);
    std::fs::write(dir.join(crate::test_marks::FILE), short.to_json()).unwrap();
    assert_eq!(TestMarks::read(&dir), Err(refused.into()));
    // A hand-written file with a typed stop under a position's name reads
    // back, every mark with it.
    let text = typed
        .to_json()
        .replace(r#""name": "Wrist Out""#, r#""name": "Crown Up""#);
    std::fs::write(dir.join(crate::test_marks::FILE), text).unwrap();
    let back = TestMarks::read(&dir).unwrap().unwrap();
    assert_eq!(back.stops().unwrap()[1].label_in(Crown), "Crown Up");
    assert_eq!(back.stops().unwrap()[1].position(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A list of the six gives the figures the session's own table gives for
/// the same readings: the same Average, largest difference and group
/// figures.
#[test]
fn a_list_of_the_six_reads_as_the_positions_table() {
    let list = Position::ALL.map(Stop::Position);
    let figures: Vec<crate::session::SourcedFigures> = Position::ALL
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let i = i as f64;
            let (_, rate, amp, be, source, ses) = read_at(Some(p), 4.0 * i, Some(280.0 - i * i));
            (p, rate, amp, be, source, ses)
        })
        .collect();
    let read: Vec<StopFigures> = figures
        .iter()
        .map(|&(p, r, a, b, s, e)| (Some(p), r, a, b, s, e))
        .collect();
    let t = list_figures(&list, &read);
    let ix = crate::session::sourced_indices_over(None, &figures, &Position::ALL);
    assert_eq!(t.rate.mean, ix.x);
    assert_eq!(t.rate.largest_difference, ix.d_rate);
    assert_eq!(t.rate.largest_difference, Some(20.0));
    assert_eq!(t.amplitude.mean, ix.amplitude_mean);
    assert_eq!(t.amplitude.largest_difference, ix.d_amplitude);
    assert_eq!(t.beat_error.mean, ix.beat_error_mean);
    assert_eq!(t.beat_error.largest_difference, ix.d_beat_error);
    assert_eq!(t.beat_error_source, ix.beat_error_source);
    assert_eq!(t.rate.stops, 6);
    let g = t.groups;
    assert!(g.xh.is_some() && g.xv.is_some() && g.di.is_some());
    assert_eq!(
        [
            g.xh,
            g.xv,
            g.dh_rate,
            g.dv_rate,
            g.dvh_rate,
            g.dvh_amplitude,
            g.di
        ],
        [
            ix.xh,
            ix.xv,
            ix.dh_rate,
            ix.dv_rate,
            ix.dvh_rate,
            ix.dvh_amplitude,
            ix.di
        ]
    );
}

/// A repeated stop counts each time it is read; typed angles where a
/// named position would be leave out the figures of that position's group,
/// never taken for it; Average and largest difference are over every stop
/// read, named with their count.
#[test]
fn a_list_is_read_stop_by_stop() {
    let list = [
        Stop::Position(Position::CH),
        Stop::typed("Wrist", 0.0, 0.0).unwrap(),
        Stop::Position(Position::H9),
        Stop::Position(Position::H6),
        Stop::Position(Position::H3),
        Stop::Position(Position::CH),
    ];
    // DU twice, at +5 and +25 s/d.
    let read: Vec<StopFigures> = list
        .iter()
        .zip([5.0, 9.0, 13.0, 17.0, 21.0, 25.0])
        .map(|(s, rate)| read_at(s.position(), rate, Some(280.0)))
        .collect();
    let t = list_figures(&list, &read);
    assert_eq!(t.rate.mean, Some(15.0));
    assert_eq!(t.rate.largest_difference, Some(20.0));
    assert_eq!(t.rate.stops, 6);
    assert_eq!(
        largest_difference_name(t.rate.stops),
        "Largest Difference over 6 stops"
    );
    // The mean row is every table's Average row (Hugh 151 on #3067).
    assert_eq!(crate::position_line::AVERAGE, "Average");
    // No DD, and CR's place is held by CH again: neither group is whole.
    let g = t.groups;
    assert_eq!([g.xh, g.xv, g.dh_rate, g.dv_rate, g.dvh_rate], [None; 5]);
    // Di is CL − DU, both in the list; DU's two readings averaged.
    assert_eq!(g.di, Some(17.0 - 15.0));
}

/// The vertical figures need all four crown positions; a typed stop on
/// DD's angles never stands in for DD.
#[test]
fn a_group_shows_only_with_all_its_positions() {
    let figures = |list: &[Stop]| {
        let read: Vec<StopFigures> = list
            .iter()
            .enumerate()
            .map(|(i, s)| read_at(s.position(), i as f64, Some(280.0)))
            .collect();
        list_figures(list, &read)
    };
    let list = [
        Stop::Position(Position::CH),
        Stop::typed("Wrist on Desk", 180.0, 0.0).unwrap(),
        Stop::Position(Position::H9),
        Stop::Position(Position::H6),
        Stop::Position(Position::H3),
        Stop::Position(Position::H12),
    ];
    let g = figures(&list).groups;
    assert!(g.xv.is_some() && g.dv_rate.is_some());
    // Both horizontals and only some verticals: vertical minus
    // horizontal needs both groups whole (Vernon 248).
    let some = figures(&[
        Stop::Position(Position::CH),
        Stop::Position(Position::CB),
        Stop::Position(Position::H9),
    ])
    .groups;
    assert!(some.xh.is_some());
    assert_eq!([some.xv, some.dvh_rate, some.dvh_amplitude], [None; 3]);
    assert_eq!([g.xh, g.dh_rate, g.dvh_rate, g.dvh_amplitude], [None; 4]);
    assert!(g.di.is_some());
    // One of the list's stops read: it alone is counted, and one stop has
    // no Average or largest difference.
    let short = list_figures(&list[..2], &[read_at(Some(Position::CH), 5.0, Some(280.0))]);
    assert_eq!(short.rate.stops, 1);
    assert_eq!(short.rate.mean, None);
    assert_eq!(short.rate.largest_difference, None);
}

/// Each Average's ± is core's √(Σ se²)/n of its stops' own ±; the beat
/// error's of the stops of the one source chosen (Vernon 248).
#[test]
fn an_average_takes_each_stops_pm() {
    use crate::session::{mean_se, BeatErrorSource};
    let positions = [Position::CH, Position::H6, Position::H3];
    let read: Vec<StopFigures> = positions
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let ses = FigureSes {
                rate: Some(0.1 + i as f64),
                amplitude: Some(1.0 + i as f64),
                beat_error: Some(0.01 * (1 + i) as f64),
            };
            // The last stop's beat error is from the drop: left out.
            let source = if i < 2 {
                BeatErrorSource::Unlock
            } else {
                BeatErrorSource::Drop
            };
            (
                Some(p),
                Some(5.0),
                Some(280.0),
                Some(0.2),
                Some(source),
                ses,
            )
        })
        .collect();
    let t = list_figures(&positions.map(Stop::Position), &read);
    assert_eq!(t.rate.mean_se, mean_se([Some(0.1), Some(1.1), Some(2.1)]));
    assert_eq!(
        t.amplitude.mean_se,
        mean_se([Some(1.0), Some(2.0), Some(3.0)])
    );
    assert_eq!(t.beat_error.stops, 2);
    assert_eq!(t.beat_error.mean_se, mean_se([Some(0.01), Some(0.02)]));
    assert!(t.rate.mean_se.is_some() && t.beat_error.mean_se.is_some());
}

/// A read stop's figures for [`list_figures`]: rate, amplitude and an
/// unlock beat error, each with a ±.
fn read_at(p: Option<Position>, rate: f64, amp: Option<f64>) -> StopFigures {
    let ses = FigureSes {
        rate: Some(0.5),
        amplitude: amp.map(|_| 2.0),
        beat_error: Some(0.01),
    };
    let unlock = Some(crate::session::BeatErrorSource::Unlock);
    (p, Some(rate), amp, Some(0.1 + rate / 100.0), unlock, ses)
}

/// A list's figures are over the stops read, each with its own count,
/// and its largest difference row names that count, but for the six,
/// whose row keeps the name every Positions Test has given it (#3062,
/// step A1b).
#[test]
fn a_lists_figures_name_their_count_but_the_sixs() {
    let ten: Vec<Stop> = Position::TEN.into_iter().map(Stop::from).collect();
    let read: Vec<StopFigures> = Position::TEN
        .into_iter()
        .enumerate()
        .map(|(i, p)| read_at(Some(p), i as f64, Some(280.0 - i as f64)))
        .collect();
    let f = list_figures(&ten, &read);
    assert_eq!(f.rate.mean, Some(4.5));
    assert_eq!(f.rate.largest_difference, Some(9.0));
    assert_eq!(
        (f.rate.stops, f.amplitude.stops, f.beat_error.stops),
        (10, 10, 10)
    );
    assert_eq!(f.counts_hover(), None);
    assert_eq!(
        largest_difference_label(&ten, &f),
        "Largest Difference over 10 stops"
    );
    // The group figures: every one of their positions is in the ten.
    assert!(f.groups.dvh_rate.is_some() && f.groups.di.is_some());

    // The six, in any order, keep the row's name.
    let mut six: Vec<Stop> = Position::ALL.into_iter().map(Stop::from).collect();
    six.reverse();
    assert!(is_the_six(&six));
    let f6 = list_figures(&six, &read[..6]);
    assert_eq!(largest_difference_label(&six, &f6), "Largest Difference");
    // Five of them, or the six with one again, are another list.
    assert!(!is_the_six(&six[..5]));
    let mut seven = six.clone();
    seven.push(Stop::from(Position::CH));
    assert!(!is_the_six(&seven));
    assert_eq!(
        largest_difference_label(&seven, &list_figures(&seven, &read[..7])),
        largest_difference_name(7)
    );
}

/// A list's row is plain "Largest Difference" until two of its stops
/// have a rate, then names its count (Hugh 159 on #3091).
#[test]
fn a_list_names_its_count_from_two_rates_read() {
    let ten: Vec<Stop> = Position::TEN.into_iter().map(Stop::from).collect();
    let read: Vec<StopFigures> = Position::TEN
        .into_iter()
        .enumerate()
        .map(|(i, p)| read_at(Some(p), i as f64, Some(280.0)))
        .collect();
    let label = |n: usize| largest_difference_label(&ten, &list_figures(&ten, &read[..n]));
    assert_eq!(label(0), "Largest Difference");
    assert_eq!(label(1), "Largest Difference");
    assert_eq!(label(2), "Largest Difference over 2 stops");
    assert_eq!(label(10), "Largest Difference over 10 stops");
}

/// Where a figure is read at fewer stops than another, the row's hover
/// gives each its count (Norm 178 on #3067: the count is each figure's).
#[test]
fn a_figure_read_at_fewer_stops_gives_each_count() {
    let ten: Vec<Stop> = Position::TEN.into_iter().map(Stop::from).collect();
    let read: Vec<StopFigures> = Position::TEN
        .into_iter()
        .enumerate()
        .map(|(i, p)| read_at(Some(p), i as f64, (i > 0).then_some(280.0)))
        .collect();
    let f = list_figures(&ten, &read);
    assert_eq!((f.rate.stops, f.amplitude.stops), (10, 9));
    assert_eq!(
        f.counts_hover().as_deref(),
        Some("Rate over 10 stops, amplitude over 9, beat error over 10.")
    );
}

/// A read stop that is no named position counts in the list's figures
/// but in no group figure.
#[test]
fn a_stop_of_no_position_counts_in_no_group() {
    let list = vec![
        Stop::from(Position::CH),
        Stop::from(Position::CB),
        Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
    ];
    let read = vec![
        read_at(Some(Position::CH), 1.0, Some(280.0)),
        read_at(Some(Position::CB), 3.0, Some(270.0)),
        read_at(None, 8.0, Some(250.0)),
    ];
    let f = list_figures(&list, &read);
    assert_eq!(f.rate.mean, Some(4.0));
    assert_eq!(f.rate.stops, 3);
    // The horizontal figure is over the two horizontals alone.
    assert_eq!(f.groups.xh, Some(2.0));
    assert_eq!(f.groups.xv, None);
}

/// A Positions Test's figures as its pane, report and CSV give them: the
/// six's are the session's, any other list's its own (Norm 189 on #3091).
#[test]
fn a_tests_figures_are_its_lists() {
    let figures: Vec<crate::session::SourcedFigures> = Position::TEN
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let (_, rate, amp, be, source, ses) = read_at(Some(p), i as f64, Some(280.0));
            (p, rate, amp, be, source, ses)
        })
        .collect();
    let six = positions_figures(&figures[..6], &Position::ALL, &Position::ALL);
    let session = crate::session::sourced_indices_over(None, &figures[..6], &Position::ALL);
    assert_eq!((six.ix.x, six.ix.d_rate), (session.x, session.d_rate));
    assert_eq!(six.ix.dvh_rate, session.dvh_rate);
    assert_eq!(
        (six.largest_label.as_str(), six.counts),
        ("Largest Difference", None)
    );
    let ten = positions_figures(&figures, &Position::TEN, &Position::TEN);
    let stops: Vec<Stop> = Position::TEN.into_iter().map(Stop::from).collect();
    let read: Vec<StopFigures> = figures
        .iter()
        .map(|&(p, r, a, b, s, e)| (Some(p), r, a, b, s, e))
        .collect();
    let f = list_figures(&stops, &read);
    assert_eq!(
        (ten.ix.x, ten.ix.d_rate),
        (f.rate.mean, f.rate.largest_difference)
    );
    assert_eq!(ten.ix.dvh_rate, f.groups.dvh_rate);
    assert_eq!(ten.largest_label, "Largest Difference over 10 stops");
}

/// What a test of `list` gives over the positions it picked, by Norm
/// 262's table on #3705: Average, Largest Difference and its name, then
/// Horizontal, Vertical, vertical less horizontal and Di.
type Given = (Option<f64>, Option<f64>, String, [Option<f64>; 4]);

fn given(list: &[Position], rates: &[(Position, f64)]) -> Given {
    let sourced = |&(p, rate): &(Position, f64)| {
        let (_, r, a, b, s, e) = read_at(Some(p), rate, Some(280.0));
        (p, r, a, b, s, e)
    };
    let figures: Vec<_> = rates.iter().map(sourced).collect();
    let pf = positions_figures(&figures, list, list);
    let ix = pf.ix;
    let groups = [ix.xh, ix.xv, ix.dvh_rate, ix.di];
    (ix.x, ix.d_rate, pf.largest_label, groups)
}

/// Every figure of a test is over the positions it was of, and one over
/// positions it wasn't of isn't given (Norm 262's table on #3705, #3727).
#[test]
fn a_chosen_sets_figures_are_over_its_own_positions() {
    use Position::*;
    let over = |n: usize| format!("Largest Difference over {n} stops");
    let two = [CB, H1h30];
    assert_eq!(
        given(&two, &[(CB, 3.0), (H1h30, -1.0)]),
        (Some(1.0), Some(4.0), over(2), [None; 4])
    );
    assert_eq!(
        given(&two, &[(CB, 1.0), (H1h30, -4.0)]),
        (Some(-1.5), Some(5.0), over(2), [None; 4])
    );
    assert_eq!(
        given(&[CH, CB], &[(CH, 2.0), (CB, 4.0)]),
        (Some(3.0), Some(2.0), over(2), [Some(3.0), None, None, None])
    );
    let four = [H9, H6, H3, H12];
    let rates = [(H9, 1.0), (H6, 2.0), (H3, 3.0), (H12, 6.0)];
    assert_eq!(
        given(&four, &rates),
        (Some(3.0), Some(5.0), over(4), [None, Some(3.0), None, None])
    );
    // The 45° stops are no Vertical.
    let six = [CH, CB, H1h30, H4h30, H7h30, H10h30];
    let rates = six.map(|p| (p, if p.is_horizontal() { 6.0 } else { 0.0 }));
    assert_eq!(
        given(&six, &rates),
        (Some(2.0), Some(6.0), over(6), [Some(6.0), None, None, None])
    );
    // The ten: Vertical is of the four, the 45° stops staying out of it.
    let rates = Position::TEN.map(|p| (p, if p.is_poise_only() { 9.0 } else { 1.0 }));
    let (x, _, _, groups) = given(&Position::TEN, &rates);
    assert_eq!(x, Some(4.2));
    assert_eq!(groups, [Some(1.0), Some(1.0), Some(0.0), Some(0.0)]);
    // One position has its row and nothing over it.
    assert_eq!(
        given(&[CB], &[(CB, 3.0)]),
        (None, None, LARGEST_DIFFERENCE.into(), [None; 4])
    );
}

/// DV and DH, like the means, need every position of theirs in the list:
/// 3 Down and 6 Down give no DV, though both are vertical.
#[test]
fn a_list_without_its_whole_group_gives_no_dv_or_dh() {
    use Position::*;
    let spreads = |list: &[Position]| {
        let (_, r, a, b, s, e) = read_at(None, 0.0, Some(280.0));
        let at = |(i, &p): (usize, &Position)| (p, r.map(|r| r + i as f64), a, b, s, e);
        let figures: Vec<_> = list.iter().enumerate().map(at).collect();
        let ix = positions_figures(&figures, list, list).ix;
        (ix.d_rate, ix.dv_rate, ix.dh_rate)
    };
    assert_eq!(spreads(&[H9, H12]), (Some(1.0), None, None));
    assert_eq!(spreads(&[CH, H12]), (Some(1.0), None, None));
    assert_eq!(spreads(&[H9, H6, H3, H12]).1, Some(3.0));
    assert_eq!(spreads(&[CH, CB]).2, Some(1.0));
}

/// A position read again counts once, as the mean of its readings, and
/// one the test wasn't of counts nowhere (#3727).
#[test]
fn a_position_counts_once_and_only_where_picked() {
    use Position::*;
    let rates = [(CB, 2.0), (CB, 4.0), (H1h30, -1.0), (H12, 50.0)];
    let (x, d, label, _) = given(&[CB, H1h30], &rates);
    assert_eq!((x, d), (Some(1.0), Some(4.0)));
    assert_eq!(label, "Largest Difference over 2 stops");
}

/// The positions a kept test was of: the stops it kept, else the six, or
/// the ten in the test's order where a 45° stop was read.
#[test]
fn a_kept_tests_positions_are_its_stops_or_the_six_or_ten() {
    use Position::*;
    let picked = [Stop::from(H1h30), Stop::from(CB)];
    assert_eq!(kept_list(&picked, &[CB]), [H1h30, CB]);
    assert_eq!(kept_list(&[], &[CB, H12]), Position::ALL);
    let ten = [CH, CB, H9, H7h30, H6, H4h30, H3, H1h30, H12, H10h30];
    assert_eq!(kept_list(&[], &[CB, H1h30]), ten);
}

/// A list's Average needs two stops read, as its largest difference
/// does: a Ten test after its first stop gives none, where the session's
/// own Average of the one reading would give it (Vernon 263 on #3091,
/// mutants 1 and 2).
#[test]
fn a_lists_average_waits_for_two_stops() {
    let sourced = |p: Position, rate: f64| {
        let (_, r, a, b, s, e) = read_at(Some(p), rate, Some(280.0));
        (p, r, a, b, s, e)
    };
    let one = [sourced(Position::CH, 5.0)];
    let f = positions_figures(&one, &Position::TEN, &Position::TEN);
    assert_eq!((f.ix.x, f.ix.amplitude_mean), (None, None));
    let two = [one[0], sourced(Position::CB, 7.0)];
    let f = positions_figures(&two, &Position::TEN, &Position::TEN);
    assert_eq!(f.ix.x, Some(6.0));
    assert!(f.ix.amplitude_mean.is_some());
}

/// A figure read at no stop has no largest difference, so it never
/// makes the counts differ: no hover (Vernon 263 on #3091, mutant 9).
#[test]
fn a_figure_read_nowhere_gives_no_counts_hover() {
    let ten: Vec<Stop> = Position::TEN.into_iter().map(Stop::from).collect();
    let read: Vec<StopFigures> = Position::TEN
        .into_iter()
        .enumerate()
        .map(|(i, p)| read_at(Some(p), i as f64, None))
        .collect();
    let f = list_figures(&ten, &read);
    assert_eq!((f.rate.stops, f.amplitude.stops), (10, 0));
    assert_eq!(f.amplitude.largest_difference, None);
    assert_eq!(f.counts_hover(), None);
}

/// Typed angles' key (#3062, step A1d2): one per name and angles, written
/// with them, and read back to the same key with nothing else to look up;
/// text not in the written form is no typed stop.
#[test]
fn typed_angles_are_a_key_of_their_own() {
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let key = wrist.key().expect("typed angles have a key");
    assert!(key.is_typed());
    assert_eq!(key.code(), "Wrist Out (tilt 30°, rotation 90°)");
    assert_eq!(key.file_code(), "Wrist Out (tilt 30°, rotation 90°)");
    assert_eq!(Position::parse(key.code()), Some(key));
    assert_eq!(Stop::from(key), wrist);
    assert_eq!(wrist.position(), None);
    assert_eq!(Stop::Position(key).position(), None);
    // The same name and angles are one key, −0 and 0 alike; another angle
    // or name is another.
    let again = Stop::typed(" Wrist Out ", 30.0, 90.0).unwrap();
    assert_eq!(again.key(), Some(key));
    let zero = |deg: f64| Stop::typed("Level", deg, 0.0).unwrap().key();
    assert_eq!(zero(-0.0), zero(0.0));
    assert_ne!(
        Stop::typed("Wrist Out", 30.5, 90.0).unwrap().key(),
        Some(key)
    );
    assert_ne!(
        Stop::typed("Wrist In", 30.0, 90.0).unwrap().key(),
        Some(key)
    );
    // Angles that aren't whole read back exactly.
    let odd = Stop::typed("Odd", 22.25, -0.1).unwrap().key().unwrap();
    assert_eq!(odd.code(), "Odd (tilt 22.25°, rotation -0.1°)");
    assert_eq!(Position::parse(odd.code()), Some(odd));
}

/// −0 and 0 are one stop whichever comes first: a name first kept at 0
/// then typed at −0 reads back to the same key and written form (Vernon
/// 293).
#[test]
fn typed_angles_at_minus_zero_after_zero_are_one_key() {
    let key = |tilt: f64, rotation: f64| {
        Stop::typed("Zero Then Minus Zero", tilt, rotation)
            .ok()
            .and_then(|s| s.key())
    };
    let zero = key(0.0, 0.0).expect("a key");
    assert_eq!(key(-0.0, -0.0), Some(zero));
    assert_eq!(key(0.0, -0.0), Some(zero));
    assert_eq!(zero.code(), "Zero Then Minus Zero (tilt 0°, rotation 0°)");
}

/// Typed angles' angles alone, as the Current Position card gives them
/// under the name (Hugh 180).
#[test]
fn typed_angles_give_their_angles_alone() {
    let words = |tilt: f64, rotation: f64| match Stop::typed("Wrist Out", tilt, rotation)
        .ok()
        .and_then(|s| s.key())
    {
        Some(Position::Typed(t)) => t.angle_words(),
        _ => String::new(),
    };
    assert_eq!(words(30.0, 90.0), "tilt 30°, rotation 90°");
    assert_eq!(words(22.25, -0.0), "tilt 22.25°, rotation 0°");
}

/// Typed angles are never a named position, even on one's angles; in
/// neither group; named by their own name in every choice; and held by a
/// stand as typed (#3062, step A1d2).
#[test]
fn typed_angles_are_named_and_held_as_their_own() {
    let key = Stop::typed("Wrist Out", 30.0, 90.0).unwrap().key().unwrap();
    // On dial up's angles (rotation +90°, tilt +90°), never dial up.
    let flat = Stop::typed("Flat", 90.0, 90.0).unwrap().key().unwrap();
    assert_ne!(flat, Position::CH);
    assert_ne!(Stop::from(flat), Position::CH);
    assert!(!key.is_vertical() && !key.is_horizontal());
    assert!(!crate::session::PositionGroup::Vertical.holds(key));
    assert!(!crate::session::PositionGroup::Horizontal.holds(key));
    assert_eq!(key.top_deg(), None);
    assert!(!key.is_poise_only());
    for names in [Crown, HourUp, HourDown, Pendant] {
        assert_eq!(key.short_in(names), "Wrist Out");
        assert_eq!(key.words_in(names), "Wrist Out");
        assert_eq!(key.label_in(names), "Wrist Out");
        assert_eq!(key.poise_label_in(names), "Wrist Out");
        assert_eq!(key.also_in(names), None);
    }
    assert_eq!(key.display_label(), "Wrist Out");
    // A position's name, or text not in the written form, is no typed stop.
    for text in [
        "Crown Up",
        "Wrist Out",
        "Wrist Out (tilt 30°)",
        "Wrist Out (tilt x°, rotation 90°)",
        " (tilt 30°, rotation 90°)",
    ] {
        assert!(
            Position::parse(text).is_none_or(|p| !p.is_typed()),
            "{text}"
        );
    }
    // A stand holds them as typed, never as lying flat.
    let ways = crate::stand::geometry::ways(key);
    assert_eq!(
        (ways.len(), ways[0].tilt_deg, ways[0].rotation_deg),
        (1, 30.0, 90.0)
    );
}

/// A session file's entry for typed angles reads back to their key, so
/// a take of them is read by the same rows as a position's (#3062, step
/// A1d2).
#[test]
fn a_session_entry_of_typed_angles_reads_back() {
    let key = Stop::typed("Wrist Out", 30.0, 90.0).unwrap().key().unwrap();
    let text = format!(
        "[[recording]]\nfile = \".\"\nposition = \"{}\"\nstart_s = 10.0\nend_s = 70.0\n",
        key.file_code()
    );
    let m: crate::session::Manifest = toml::from_str(&text).unwrap();
    let entry = &m.recordings[0];
    assert_eq!(
        entry.position.as_deref().and_then(Position::parse),
        Some(key)
    );
    let written = toml::to_string(&m).unwrap();
    assert!(
        written.contains("Wrist Out (tilt 30°, rotation 90°)"),
        "{written}"
    );
}

/// The six's figures leave typed angles out of every group, as a list's
/// do: a take of dial up, dial down and typed angles has its horizontal
/// figures over the two and no vertical one (#3062, step A1d2).
#[test]
fn typed_angles_count_in_no_group_of_the_six() {
    let key = Stop::typed("Wrist Out", 30.0, 90.0).unwrap().key().unwrap();
    let at = |p: Position, rate: f64| {
        let (_, r, a, b, s, e) = read_at(Some(p), rate, Some(280.0));
        (p, r, a, b, s, e)
    };
    let figures = vec![at(Position::CH, 2.0), at(Position::CB, 4.0), at(key, 30.0)];
    let ix =
        crate::session::sourced_indices_over(None, &figures, &[Position::CH, Position::CB, key]);
    assert_eq!(ix.xh, Some(3.0));
    assert_eq!(ix.xv, None);
    let listed = positions_figures(
        &figures,
        &[Position::CH, Position::CB, key],
        &[Position::CH, Position::CB, key],
    );
    assert_eq!(listed.ix.x, Some(12.0));
    assert_eq!(listed.largest_label, "Largest Difference over 3 stops");
}

/// A chosen set's figures, each group's given only where all its
/// positions are picked, and the known answer for Dial Down and 4:30 Down
/// (Norm 262 on #3705).
#[test]
fn a_chosen_set_gives_the_figures_its_positions_make() {
    use Position::{H10h30, H1h30, H4h30, H7h30, CB, CH, H12, H3, H6, H9};
    let sourced = |p: Position, rate: f64| {
        let (_, r, a, b, s, e) = read_at(Some(p), rate, Some(280.0));
        (p, r, a, b, s, e)
    };
    let of = |read: &[(Position, f64)]| {
        let list: Vec<Position> = read.iter().map(|r| r.0).collect();
        let figures: Vec<_> = read.iter().map(|&(p, r)| sourced(p, r)).collect();
        positions_figures(&figures, &list, &list)
    };
    let lines = |f: &crate::stop::table::PositionsFigures| {
        use crate::session::PositionGroup::{Horizontal, Vertical};
        let list: Vec<Stop> = f.ix.positions.iter().map(|p| p.position.into()).collect();
        [Horizontal, Vertical].map(|g| crate::stop::table::group_in(&list, g))
    };
    for (rates, average, from, largest) in [
        ([3.0, -1.0], 1.0, [2.0, -2.0], 4.0),
        ([1.0, -4.0], -1.5, [2.5, -2.5], 5.0),
    ] {
        let f = of(&[(CB, rates[0]), (H1h30, rates[1])]);
        assert_eq!(f.ix.x, Some(average));
        let rate = |p| rates[usize::from(p != CB)];
        assert_eq!([CB, H1h30].map(|p| rate(p) - average), from);
        assert_eq!(f.ix.d_rate, Some(largest));
        assert_eq!(f.largest_label, "Largest Difference over 2 stops");
        assert_eq!((f.six, f.ix.dvh_rate, lines(&f)), (false, None, [false; 2]));
    }
    let flat = [(CH, 1.0), (CB, 3.0)];
    let upright = [H9, H6, H3, H12].map(|p| (p, 5.0));
    let slant = [H1h30, H4h30, H7h30, H10h30].map(|p| (p, 9.0));
    let with_slant = [&flat[..], &slant].concat();
    for (read, groups) in [
        (&flat[..], [true, false]),
        (&upright[..], [false, true]),
        (&with_slant[..], [true, false]),
    ] {
        let f = of(read);
        assert_eq!((lines(&f), f.six, f.ix.dvh_rate), (groups, false, None));
    }
    let one = of(&[(CB, 3.0)]);
    assert_eq!(one.ix.positions.len(), 1);
    assert_eq!((one.ix.x, one.ix.d_rate), (None, None));
    let six = of(&[&flat[..], &upright].concat());
    assert!(six.six);
    assert_eq!((lines(&six), six.ix.dvh_rate), ([true; 2], Some(3.0)));
}
