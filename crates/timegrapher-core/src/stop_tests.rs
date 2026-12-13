use super::table::{
    is_the_six, largest_difference_label, largest_difference_name, list_figures, positions_figures,
    stop_table, StopFigures, StopTable,
};
use super::*;
use crate::session::{positions_table, FigureSes, Measurement, HOUR_CODES, POSITION_MIN_S};
use crate::stream::BeatLog;
use crate::test_marks::{Test, TestMarks};
use PositionNames::{Crown, HourDown, HourUp, Pendant};

/// Hugh 151's new stops of 16 and of 12, then eight other quarter hours a
/// dial angle can give, by quarter hours from 12 at the top: the label in
/// Crown, Hour Up and Pendant, and the label in Hour Down.
const NEW: [(usize, &str, &str); 24] = [
    // 16 stops: 22.5° apart.
    (3, "12:45 Up (12H45)", "6:45 Down (6:45D)"),
    (9, "2:15 Up (2H15)", "8:15 Down (8:15D)"),
    (15, "3:45 Up (3H45)", "9:45 Down (9:45D)"),
    (21, "5:15 Up (5H15)", "11:15 Down (11:15D)"),
    (27, "6:45 Up (6H45)", "12:45 Down (12:45D)"),
    (33, "8:15 Up (8H15)", "2:15 Down (2:15D)"),
    (39, "9:45 Up (9H45)", "3:45 Down (3:45D)"),
    (45, "11:15 Up (11H15)", "5:15 Down (5:15D)"),
    // 12 stops: 30° apart.
    (4, "1 Up (1H)", "7 Down (7D)"),
    (8, "2 Up (2H)", "8 Down (8D)"),
    (16, "4 Up (4H)", "10 Down (10D)"),
    (20, "5 Up (5H)", "11 Down (11D)"),
    (28, "7 Up (7H)", "1 Down (1D)"),
    (32, "8 Up (8H)", "2 Down (2D)"),
    (40, "10 Up (10H)", "4 Down (4D)"),
    (44, "11 Up (11H)", "5 Down (5D)"),
    // Other quarter hours, on and off the half hours:
    (1, "12:15 Up (12H15)", "6:15 Down (6:15D)"),
    (2, "12:30 Up (12H30)", "6:30 Down (6:30D)"),
    (5, "1:15 Up (1H15)", "7:15 Down (7:15D)"),
    (7, "1:45 Up (1H45)", "7:45 Down (7:45D)"),
    (10, "2:30 Up (2H30)", "8:30 Down (8:30D)"),
    (11, "2:45 Up (2H45)", "8:45 Down (8:45D)"),
    (13, "3:15 Up (3H15)", "9:15 Down (9:15D)"),
    (14, "3:30 Up (3H30)", "9:30 Down (9:30D)"),
];

/// On the half hours the quarter-hour code is exactly Witschi's
/// [`HOUR_CODES`], so the two can't drift (Hugh 151).
#[test]
fn the_quarter_code_on_each_half_hour_is_the_hour_code() {
    for (half, code) in HOUR_CODES.iter().enumerate() {
        assert_eq!(position_names::quarter_code(half * 2), *code, "{half}");
    }
}

/// Each new stop is named as Hugh 151's table does, in all four choices,
/// whole strings; Hour Down has no H.
#[test]
fn each_new_stop_is_named_in_all_four_choices() {
    for (q, up, down) in NEW {
        let s = Stop::Position(Position::at_quarters(q));
        for n in [Crown, HourUp, Pendant] {
            assert_eq!(s.label_in(n), up, "{q} {n:?}");
            assert_eq!(s.poise_label_in(n), up, "{q} {n:?}");
        }
        assert_eq!(s.label_in(HourDown), down, "{q}");
        assert!(!s.label_in(HourDown).contains('H'), "{q}");
    }
    let s = Stop::Position(Position::at_quarters(3));
    assert_eq!(s.short_in(Crown), "12H45");
    assert_eq!(s.short_in(HourDown), "6:45D");
    assert_eq!(s.words_in(HourUp), "12:45 Up");
    assert_eq!(s.code().as_deref(), Some("12H45"));
}

/// The hover gives the other choices' names once each, never one the
/// label already holds.
#[test]
fn a_dial_stops_hover_names_the_other_choices_once() {
    let s = Stop::Position(Position::at_quarters(3));
    assert_eq!(s.also_in(Crown).as_deref(), Some("Also: 6:45 Down, 6:45D"));
    assert_eq!(s.also_in(HourUp).as_deref(), Some("Also: 6:45 Down, 6:45D"));
    assert_eq!(
        s.also_in(HourDown).as_deref(),
        Some("Also: 12:45 Up, 12H45")
    );
    // A named stop's hover is its position's.
    assert_eq!(
        Stop::Position(Position::H3).also_in(Crown),
        Position::H3.also_in(Crown)
    );
}

/// 8 stops are today's eight, in order; 12 and 16 go round the same way
/// from 9H, a stop on a 45° multiple being its named position.
#[test]
fn the_poise_stops_go_round_from_9h() {
    let eight = Stop::poise(8).unwrap();
    assert_eq!(eight, Position::UPRIGHT.map(Stop::Position).to_vec());
    let shorts = |n| -> Vec<String> {
        Stop::poise(n)
            .unwrap()
            .iter()
            .map(|s| s.short_in(HourUp))
            .collect()
    };
    assert_eq!(
        shorts(12),
        ["9H", "8H", "7H", "6H", "5H", "4H", "3H", "2H", "1H", "12H", "11H", "10H"]
    );
    assert_eq!(
        shorts(16),
        [
            "9H", "8H15", "7H30", "6H45", "6H", "5H15", "4H30", "3H45", "3H", "2H15", "1H30",
            "12H45", "12H", "11H15", "10H30", "9H45"
        ]
    );
    // Every 45° stop of 16 is the named position, as an 8-stop take's.
    let sixteen = Stop::poise(16).unwrap();
    for p in Position::UPRIGHT {
        assert!(sixteen.contains(&Stop::Position(p)), "{p:?}");
    }
    assert_eq!(Stop::poise(10), None);
    assert_eq!(POISE_STOPS[0], 8);
}

/// An angle on the quarter-hour grid is a stop; a multiple of 45° is the
/// named position; off the grid, none.
#[test]
fn a_dial_angle_is_named_on_the_quarter_hours_only() {
    assert_eq!(Stop::dial(90.0), Some(Stop::Position(Position::H3)));
    assert_eq!(Stop::dial(-90.0), Some(Stop::Position(Position::H9)));
    assert_eq!(
        Stop::dial(22.5),
        Some(Stop::Position(Position::at_quarters(3)))
    );
    assert_eq!(
        Stop::dial(30.0),
        Some(Stop::Position(Position::at_quarters(4)))
    );
    assert_eq!(
        Stop::dial(382.5),
        Some(Stop::Position(Position::at_quarters(3)))
    );
    assert_eq!(Stop::dial(10.0), None);
    assert_eq!(Stop::dial(22.6), None);
    assert_eq!(
        Stop::Position(Position::at_quarters(3)).top_deg(),
        Some(22.5)
    );
    assert_eq!(Stop::Position(Position::CH).top_deg(), None);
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
        Stop::typed("Wrist Out", 30.0, 90.0).unwrap().kind_line(),
        "Typed: tilt 30°, rotation 90°"
    );
    assert_eq!(
        Stop::typed("Wrist Out", -22.5, 180.0).unwrap().kind_line(),
        "Typed: tilt -22.5°, rotation 180°"
    );
    assert_eq!(Stop::Position(Position::CH).kind_line(), "Position");
    assert_eq!(
        Stop::Position(Position::at_quarters(3)).kind_line(),
        "Position"
    );
    assert_eq!(
        Stop::typed("  ", 0.0, 0.0),
        Err("A typed stop needs a name".into())
    );
    assert_eq!(
        Stop::typed("Wrist Out", f64::NAN, 0.0),
        Err("Wrist Out: tilt and rotation must be numbers".into())
    );
    // "inf" typed in a box reads as infinity: refused the same way.
    for (t, r) in [(f64::INFINITY, 0.0), (0.0, f64::NEG_INFINITY)] {
        assert_eq!(
            Stop::typed("Wrist Out", t, r),
            Err("Wrist Out: tilt and rotation must be numbers".into())
        );
    }
    // A position's or a dial stop's name is refused: it would sit beside
    // that position's row under the same name.
    assert_eq!(
        Stop::typed("Crown Up", 0.0, 0.0),
        Err("\u{201c}Crown Up\u{201d} names a position: give the typed angles another name".into())
    );
    assert_eq!(
        Stop::typed("12h45", 22.5, 0.0),
        Err("\u{201c}12h45\u{201d} names a position: give the typed angles another name".into())
    );
    assert!(Stop::typed("CU", 0.0, 0.0).is_err());
}

/// The new names are taken as `parse_hour` takes "7:30D"; the old ones
/// are still the positions.
#[test]
fn the_new_names_are_parsed() {
    let q3 = Some(Stop::Position(Position::at_quarters(3)));
    for s in [
        "12h45",
        "12H45",
        "12:45up",
        "12:45 Up",
        "6:45d",
        "6:45 down",
    ] {
        assert_eq!(Stop::parse(s), q3, "{s}");
    }
    for s in ["1H", "1 up", "7D", "7 down"] {
        assert_eq!(
            Stop::parse(s),
            Some(Stop::Position(Position::at_quarters(4))),
            "{s}"
        );
    }
    assert_eq!(Stop::parse("CU"), Some(Stop::Position(Position::H3)));
    assert_eq!(Stop::parse("7:30D"), Some(Stop::Position(Position::H1h30)));
    assert_eq!(Stop::parse("1H30"), Some(Stop::Position(Position::H1h30)));
    for s in ["13h", "12h50", "wrist out", ""] {
        assert_eq!(Stop::parse(s), None, "{s}");
    }
}

/// A position is stored as today; a dial stop as its angle with its
/// code; typed angles with their name. Each reads back the same; a bad
/// one is refused, saying why.
#[test]
fn stops_are_stored_and_read_back() {
    let cases = [
        (Stop::Position(Position::H3), r#""3H""#),
        (Stop::Position(Position::CH), r#""CH""#),
        (
            Stop::Position(Position::at_quarters(3)),
            r#"{"dial_deg":22.5,"code":"12H45"}"#,
        ),
        (
            Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
            r#"{"name":"Wrist Out","tilt_deg":30.0,"rotation_deg":90.0}"#,
        ),
    ];
    for (stop, json) in cases {
        assert_eq!(serde_json::to_string(&stop).unwrap(), json);
        assert_eq!(serde_json::from_str::<Stop>(json).unwrap(), stop, "{json}");
    }
    // The angle is the identity: one on a named position reads as it.
    assert_eq!(
        serde_json::from_str::<Stop>(r#"{"dial_deg":90.0}"#).unwrap(),
        Stop::Position(Position::H3)
    );
    let refused = |json: &str| serde_json::from_str::<Stop>(json).unwrap_err().to_string();
    assert!(refused(r#""12H40""#).contains("names no position"));
    assert!(refused(r#"{"dial_deg":10.0}"#).contains("not on a quarter hour"));
    assert!(refused(r#"{"dial_deg":22.5,"code":"12H30"}"#).contains("is not 22.5°'s 12H45"));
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

/// Six stretches of 19 s, 22 s apart, the k-th at +4k s/d.
const STRETCHES: [(f64, f64); 6] = [
    (2.0, 21.0),
    (24.0, 43.0),
    (46.0, 65.0),
    (68.0, 87.0),
    (90.0, 109.0),
    (112.0, 131.0),
];

fn six_rates_log() -> &'static BeatLog {
    static LOG: std::sync::OnceLock<BeatLog> = std::sync::OnceLock::new();
    LOG.get_or_init(|| {
        let cfg = crate::synth::SynthConfig {
            duration_s: 134.0,
            rate_s_per_day: 5.0,
            snr_db: 26.0,
            ..Default::default()
        };
        let path = std::env::temp_dir().join(format!("otg-stop-table-{}.wav", std::process::id()));
        let step = |t: f64| 4.0 * (t / 22.0).floor().min(5.0);
        crate::audio::write_wav(&path, &crate::synth::generate(&cfg, |_| 280.0, step)).unwrap();
        let log =
            crate::stream::analyze_file(&path, &crate::stream::StreamConfig::default(), |_| {})
                .unwrap();
        std::fs::remove_file(&path).ok();
        log
    })
}

fn table(list: &[Stop]) -> StopTable {
    let stretches: Vec<(usize, f64, f64)> = STRETCHES
        .iter()
        .enumerate()
        .take(list.len())
        .map(|(i, &(a, b))| (i, a, b))
        .collect();
    stop_table(
        list,
        (six_rates_log(), None, &[], &[]),
        &stretches,
        POSITION_MIN_S,
    )
}

fn rate(t: &StopTable, i: usize) -> f64 {
    t.rows[i]
        .measurement
        .as_ref()
        .unwrap()
        .rate_s_per_day
        .unwrap()
}

/// A list of the six reads as today's Positions Test table on the same
/// stretches: the same Average, largest difference and group figures.
#[test]
fn a_list_of_the_six_reads_as_the_positions_table() {
    let t = table(&Position::ALL.map(Stop::Position));
    let stretches: Vec<(Position, f64, f64)> = Position::ALL
        .iter()
        .zip(STRETCHES)
        .map(|(&p, (a, b))| (p, a, b))
        .collect();
    let log = six_rates_log();
    let today = positions_table(log, None, &[], &[], &stretches, POSITION_MIN_S);
    let ix = &today.indices;
    assert_eq!(t.rate.mean, ix.x);
    assert_eq!(t.rate.largest_difference, ix.d_rate);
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
    // The rows climb 4 s/d a stretch, so the difference is about 20.
    let d = t.rate.largest_difference.unwrap();
    assert!((d - 20.0).abs() < 4.0, "{d}");
}

/// A repeated stop is its own row; typed angles where a named position
/// would be leave out the figures of that position's group, never taken
/// for it; Average and largest difference are over every stop read, named
/// with their count.
#[test]
fn a_list_is_read_stop_by_stop() {
    let wrist = Stop::typed("Wrist", 0.0, 0.0).unwrap();
    let list = [
        Stop::Position(Position::CH),
        wrist.clone(),
        Stop::Position(Position::H9),
        Stop::Position(Position::H6),
        Stop::Position(Position::H3),
        Stop::Position(Position::CH),
    ];
    let t = table(&list);
    assert_eq!(t.rows.len(), 6);
    assert_eq!(t.rows[1].stop, wrist);
    // DU twice: two rows, each its own stretch's rate (+5 then +25 s/d).
    let (first, again) = (rate(&t, 0), rate(&t, 5));
    assert!(
        (first - 5.0).abs() < 3.0 && (again - 25.0).abs() < 3.0,
        "{first} {again}"
    );
    let rates: Vec<f64> = (0..6).map(|i| rate(&t, i)).collect();
    let mean = rates.iter().sum::<f64>() / 6.0;
    assert!((t.rate.mean.unwrap() - mean).abs() < 1e-9);
    let (lo, hi) = rates
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &r| {
            (l.min(r), h.max(r))
        });
    assert!((t.rate.largest_difference.unwrap() - (hi - lo)).abs() < 1e-9);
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
    // Di is CL − DU, both in the list; DU's two rows averaged, as today.
    let di = g.di.unwrap();
    let cl = rate(&t, 3);
    assert!((di - (cl - (first + again) / 2.0)).abs() < 1e-9, "{di}");
}

/// The vertical figures need all four crown positions; a typed stop on
/// DD's angles never stands in for DD.
#[test]
fn a_group_shows_only_with_all_its_positions() {
    let list = [
        Stop::Position(Position::CH),
        Stop::typed("Wrist on Desk", 180.0, 0.0).unwrap(),
        Stop::Position(Position::H9),
        Stop::Position(Position::H6),
        Stop::Position(Position::H3),
        Stop::Position(Position::H12),
    ];
    let t = table(&list);
    let g = t.groups;
    assert!(g.xv.is_some() && g.dv_rate.is_some());
    // Both horizontals and only some verticals: vertical minus
    // horizontal needs both groups whole (Vernon 248).
    let some = table(&[
        Stop::Position(Position::CH),
        Stop::Position(Position::CB),
        Stop::Position(Position::H9),
    ])
    .groups;
    assert!(some.xh.is_some());
    assert_eq!([some.xv, some.dvh_rate, some.dvh_amplitude], [None; 3]);
    assert_eq!([g.xh, g.dh_rate, g.dvh_rate, g.dvh_amplitude], [None; 4]);
    assert!(g.di.is_some());
    // Too short to read: no row reading, and it counts in no figure.
    let short = stop_table(
        &list[..2],
        (six_rates_log(), None, &[], &[]),
        &[(0, 2.0, 21.0), (1, 24.0, 30.0)],
        POSITION_MIN_S,
    );
    assert!(short.rows[1].measurement.is_none());
    assert_eq!(short.rows[1].duration_s, 6.0);
    assert_eq!(short.rate.stops, 1);
    assert_eq!(short.rate.mean, None);
    assert_eq!(short.rate.largest_difference, None);
}

/// In a lock off every standard rate, a list judged reads every row off
/// and its figures again, exactly as the judged Positions Test table of
/// the same take (#2253, Norm 178 on #3067); a set rate is never read off.
#[test]
fn a_list_off_standard_is_judged_as_the_positions_table() {
    let cfg = crate::synth::SynthConfig {
        bph: 17_570,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0);
    let log = crate::stream::analyze_samples(
        &audio.samples,
        audio.sample_rate,
        &crate::stream::StreamConfig::default(),
    );
    let list = Position::ALL.map(Stop::Position);
    let stretches = [(0, 0.0, 30.0), (3, 30.0, 60.0)];
    let named = [(Position::CH, 0.0, 30.0), (Position::H6, 30.0, 60.0)];
    let mut t = stop_table(&list, (&log, None, &[], &[]), &stretches, 10.0);
    let mut today = positions_table(&log, None, &[], &[], &named, 10.0);
    assert!(t.rate.largest_difference.is_some(), "read at the guess");
    t.judge_lock(Some(log.bph), &log);
    assert!(
        t.rate.largest_difference.is_some(),
        "a set rate is never read off"
    );
    t.judge_lock(None, &log);
    today.judge_lock(None, &log);
    for (i, p) in [(0, Position::CH), (3, Position::H6)] {
        let (m, want) = (
            t.rows[i].measurement.as_ref().unwrap(),
            today.rows.iter().find(|r| r.position == p).unwrap(),
        );
        let want = want.measurement.as_ref().unwrap();
        assert_eq!(m.rate_s_per_day, None, "{p:?}");
        assert_eq!(m.amplitude_deg, want.amplitude_deg, "{p:?}");
        assert_eq!(m.caveats.len(), want.caveats.len(), "{p:?}");
    }
    let ix = &today.indices;
    assert_eq!((t.rate.mean, t.rate.largest_difference), (ix.x, ix.d_rate));
    assert_eq!((t.rate.mean, t.rate.stops), (None, 0));
    assert_eq!(t.amplitude.mean, ix.amplitude_mean);
    assert!(t.amplitude.mean.is_some());
    assert_eq!(t.groups.di, ix.di);
    assert_eq!(t.groups.di, None);
}

/// A list row too short for its own ± borrows its noise from the list's
/// other stops, as a Positions Test row does (#1624): the same ± as the
/// `position_rows` row on the same stretches. Each Average's ± is core's
/// √(Σ se²)/n of its rows' own ±; the beat error's of the rows of the one
/// source chosen (Vernon 248).
#[test]
fn a_short_list_row_borrows_noise_and_the_average_takes_each_rows_pm() {
    let cfg = crate::synth::SynthConfig {
        duration_s: 400.0,
        snr_db: 26.0,
        seed: 1624,
        ..Default::default()
    };
    let audio = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0);
    let log = crate::stream::analyze_samples(
        &audio.samples,
        audio.sample_rate,
        &crate::stream::StreamConfig::default(),
    );
    // 60, 110 and 160 s: each under the 300 s of its own rate ±, the
    // three together over it.
    let named = [
        (Position::CH, 5.0, 65.0),
        (Position::H6, 95.0, 205.0),
        (Position::H3, 235.0, 395.0),
    ];
    let list = named.map(|(p, _, _)| Stop::Position(p));
    let stretches: Vec<(usize, f64, f64)> = named
        .iter()
        .enumerate()
        .map(|(i, &(_, a, b))| (i, a, b))
        .collect();
    let take = (&log, None, &[][..], &[][..]);
    let t = stop_table(&list, take, &stretches, 30.0);
    let rows = crate::session::position_rows(&[Position::H6], take, &named, 30.0);
    let ses = |m: &Measurement| {
        let c = m.confidence.expect("a watch heard");
        (c.rate.se, c.amplitude.se)
    };
    let row = ses(t.rows[1].measurement.as_ref().unwrap());
    assert!(row.0.is_some() && row.1.is_some(), "{row:?}");
    assert_eq!(row, ses(rows[0].measurement.as_ref().unwrap()));
    // Borrowing only from itself, the row's ± is not that: the other
    // stops' noise went into it.
    let own = [(95.0, 205.0)];
    let (_, alone) = crate::session::read_row(take, &own, own.into_iter(), 30.0);
    assert_ne!(ses(alone.as_ref().unwrap()), row);

    let ms: Vec<&Measurement> = t
        .rows
        .iter()
        .filter_map(|r| r.measurement.as_ref())
        .collect();
    let ses = |f: fn(&FigureSes) -> Option<f64>| -> Vec<Option<f64>> {
        ms.iter().map(|m| f(&FigureSes::of(m))).collect()
    };
    let want = |v: Vec<Option<f64>>| crate::session::mean_se(v);
    assert!(t.rate.mean_se.is_some() && t.amplitude.mean_se.is_some());
    assert_eq!(t.rate.mean_se, want(ses(|f| f.rate)));
    assert_eq!(t.amplitude.mean_se, want(ses(|f| f.amplitude)));
    let picked = crate::session::select_beat_errors(
        ms.iter().map(|m| m.beat_error().zip(m.beat_error_source)),
    );
    let be: Vec<Option<f64>> = picked
        .values
        .iter()
        .map(|&(i, _)| FigureSes::of(ms[i]).beat_error)
        .collect();
    let distinct = be.iter().flatten().any(|v| Some(*v) != be[0]);
    assert!(distinct, "the rows' beat error ± differ: {be:?}");
    assert!(t.beat_error.mean_se.is_some());
    assert_eq!(t.beat_error.mean_se, want(be));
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
