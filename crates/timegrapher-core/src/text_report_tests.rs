use super::*;

/// A sentence wraps at [`WIDTH`] columns at a space, and a figure with
/// its ± is never split across lines (Hugh, 2026-11-14).
#[test]
fn a_sentence_wraps_at_72_columns_and_keeps_each_figure_whole() {
    let text = "Once-round wave over 8 upright positions: 6.4 ± 0.6 s/d each way from \
                the mean, fastest at 12 ± 4° (nearest 12H30 at the top). Twice-round \
                terms: cos 2α -1.2 ± 0.6 s/d, sin 2α -1.9 ± 0.6 s/d.";
    let out = wrap(text, "");
    for line in out.lines() {
        assert!(line.chars().count() <= WIDTH, "{line:?}");
        assert!(!line.ends_with('±') && !line.starts_with('±'), "{line:?}");
    }
    // Nothing is lost or reordered.
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    assert_eq!(
        joined,
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    assert!(out.lines().count() >= 3);
}

/// Where a "±" would fall at the end of a line, the figure goes whole to
/// the next one.
#[test]
fn a_figure_at_the_break_moves_whole_to_the_next_line() {
    // 66 columns of words, then a figure that would straddle column 72.
    let text = format!("{} 6.4 ± 0.6 s/d", "word ".repeat(13).trim_end());
    let out = wrap(&text, "");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    assert!(lines[1].starts_with("6.4 ± 0.6"), "{out}");
}

/// A bullet's later lines are indented under its first word.
#[test]
fn a_bullet_wraps_under_its_first_word() {
    let out = wrap(&"long ".repeat(30), "- ");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("- long"));
    assert!(lines[1..].iter().all(|l| l.starts_with("  long")), "{out}");
}

/// The Date line comes from the take folder's name, the start in its
/// recording computer's time; a folder not so named gives none.
#[test]
fn the_date_is_the_take_folders_start() {
    assert_eq!(
        take_date("2026-11-13 19.17 Dynamic Poise").as_deref(),
        Some("2026-11-13 19:17")
    );
    assert_eq!(take_date("ym42 copied"), None);
}

/// The heading with no readings to give a beat rate.
fn heading(title: &str, h: &Header) -> String {
    heading_of(title, h, &[])
}

/// A missing fact's line is left out of the heading, never filled in.
#[test]
fn a_heading_leaves_out_what_is_not_known() {
    let h = Header {
        watch: Some("Test Watch".into()),
        bph: Some(28800),
        ..Default::default()
    };
    let text = heading("Positions Test", &h);
    assert!(text.starts_with("Positions Test\n\n"));
    assert!(text.contains("Watch      Test Watch\n"), "{text}");
    assert!(text.contains("Beat Rate  28,800 bph\n"), "{text}");
    assert!(
        text.contains(&format!("Software   {}\n", software())),
        "{text}"
    );
    for absent in ["Date", "Calibre", "Lift Angle", "Settling", "Measured"] {
        assert!(!text.contains(absent), "{absent} in {text}");
    }
}

/// The software line names the build and core's source, as the Watches
/// list's hover does (#1588).
#[test]
fn the_software_line_names_the_engine() {
    let (version, source) = crate::library::engine();
    assert_eq!(
        software(),
        format!("Open Timegrapher {version}, engine {source}")
    );
}

/// A table puts the names left and the figures right, with a rule under
/// its two header rows and above its summary rows.
#[test]
fn a_table_lines_up_its_columns() {
    let rows: Vec<Vec<String>> = [
        ["Position", "Rate"],
        ["", "s/d"],
        ["Dial Up (DU)", "+5.0"],
        ["Crown Up (CU, 3H)", "-12.5"],
        ["Average", "-3.8"],
    ]
    .iter()
    .map(|r| r.iter().map(|s| s.to_string()).collect())
    .collect();
    assert_eq!(
        table(&rows, 2, 1),
        "Position            Rate\n\
         \x20                    s/d\n\
         ------------------------\n\
         Dial Up (DU)        +5.0\n\
         Crown Up (CU, 3H)  -12.5\n\
         ------------------------\n\
         Average             -3.8\n"
    );
}

/// Moved from the app's guided tests with `caveat_condition`.
#[test]
fn a_position_says_how_its_beat_error_was_given() {
    assert_eq!(
        caveat_condition("Dial Up", &Caveat::BeatErrorAsSize).as_deref(),
        Some("Dial Up: beat error given as a size, its sign differs either side of a cut")
    );
    assert_eq!(
        caveat_condition("Dial Up", &Caveat::SidesByCount { count: 1 }).as_deref(),
        Some(
            "Dial Up: Tick and Tock named by the beat count across 1 break, not told \
             apart by their sound"
        )
    );
    assert_eq!(caveat_condition("Dial Up", &Caveat::LiftUnknown), None);
}

/// A position with another watch in part of it says how much was left out
/// and at which rate; with that watch alone, only the rate heard (#3723).
#[test]
fn a_position_says_how_much_was_another_watchs() {
    let other = Caveat::OtherRateHeard {
        heard: 28_800,
        from_s: 100.2,
        to_s: 140.0,
    };
    let mut m = Measurement {
        watch_heard: true,
        caveats: vec![other],
        other_rates_s: vec![(28_800, 39.8), (18_000, 0.2)],
        ..at_rate(Position::CB, 0.0).measurement
    };
    let said = |m: &Measurement| conditions("Dial Down", Some(21_600), m);
    assert_eq!(said(&m), ["Dial Down: 40 s heard at 28800 bph left out"]);
    m.watch_heard = false;
    assert_eq!(
        said(&m),
        ["Dial Down: Heard at 28800 bph, not at the test's beat rate"]
    );
}

/// Each report names a position in its notes as its table names it
/// (Hugh 102 on #2128): Dynamic Poise by the hour, "Crown Down (9H)",
/// the Positions Test with both codes, "Crown Up (CU, 3H)".
#[test]
fn a_reports_notes_name_a_stop_as_its_table_does() {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let clipped = |position| {
        let mut m = session::measure(&log, None, 0.0, log.duration_s);
        m.clipped_beats = 10;
        m.clipped_fraction = 0.1;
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
    };
    let h = Header::default();
    let text = poise(&h, &[clipped(Position::H9)]);
    assert!(
        text.contains("\n- Crown Down (9H): clipping on 10% of beats\n"),
        "{text}"
    );
    assert!(!text.contains("(CD"), "{text}");
    let text = positions(&h, &[clipped(Position::H3)], None);
    assert!(
        text.contains("\n- Crown Up (CU, 3H): clipping on 10% of beats\n"),
        "{text}"
    );
}

/// No Notes heading when there is nothing under it: positions read with
/// no beat error and no condition; one line when the source is known
/// (Trevor on #2834).
#[test]
fn notes_have_no_heading_with_nothing_under_it() {
    let no_be = session::sourced_indices(
        None,
        &[
            (
                Position::CH,
                Some(1.0),
                Some(270.0),
                None,
                None,
                session::FigureSes::NONE,
            ),
            (
                Position::CB,
                Some(2.0),
                Some(260.0),
                None,
                None,
                session::FigureSes::NONE,
            ),
        ],
    );
    assert_eq!(
        notes((&[], &[]), &no_be, None, &Position::display_label),
        ""
    );
    let unlock = session::sourced_indices(
        None,
        &[(
            Position::CH,
            Some(1.0),
            Some(270.0),
            Some(0.2),
            Some(session::BeatErrorSource::Unlock),
            session::FigureSes::NONE,
        )],
    );
    assert_eq!(
        notes((&[], &[]), &unlock, None, &Position::display_label),
        format!("\nNotes\n{}", wrap("Beat Error from the Unlock.", "- "))
    );
}

/// Norm 138's case on #2887: three positions from the unlock and a larger
/// figure from the drop. The report's largest beat error and Largest
/// Difference leave the drop row out, and the note under them says the
/// Beat Error figures across positions do, not only the average.
#[test]
fn the_note_covers_every_beat_error_figure_that_leaves_a_row_out() {
    use crate::session::BeatErrorSource::{Drop as D, Unlock as U};
    let f = |p, be, s| {
        (
            p,
            Some(4.0),
            Some(285.0),
            Some(be),
            Some(s),
            crate::session::FigureSes::NONE,
        )
    };
    let figures = [
        f(Position::CH, 0.20, U),
        f(Position::H6, 0.70, U),
        f(Position::H3, 0.50, U),
        f(Position::CB, 0.90, D),
    ];
    let text = positions_listed(
        &Header::default(),
        &figures,
        None,
        (&Position::ALL, &Position::ALL),
        &[],
    );
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let largest = "Largest beat error 0.70 ms in Crown Left (CL, 6H)";
    let note = "The Beat Error figures across positions use only the 3 positions read \
                from the unlock; Dial Down (DD), read from the drop, is left out.";
    let at = |s: &str| flat.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
    assert!(at(largest) < at(note), "{text}");
    // 0.70 − 0.20 from the unlock, never 0.90 − 0.20.
    let d = text.lines().find(|l| l.starts_with("Largest Difference"));
    assert!(d.is_some_and(|l| l.ends_with(" 0.50")), "{text}");
}

/// The Dynamic Poise report's fit words name each hour as its header's
/// names do: in Hour Down by the hour at the bottom, with no H anywhere
/// in the report (#2940); in Crown by the hour at the top, as before.
#[test]
fn the_poise_reports_words_name_hours_as_chosen() {
    use crate::position_names::PositionNames::{Crown, HourDown};
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let readings: Vec<Reading> = Position::UPRIGHT
        .iter()
        .map(|&position| {
            let mut m = session::measure(&log, None, 0.0, log.duration_s);
            // Fastest with 6H at the top, so slowest at 12H.
            let deg = position.top_deg().unwrap();
            m.rate_s_per_day = Some(30.0 * (deg - 180.0).to_radians().cos());
            Reading {
                label: format!("{}.wav", position.code()),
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
        })
        .collect();
    let report = |names| {
        let h = Header {
            names,
            ..Default::default()
        };
        poise(&h, &readings)
    };
    let crown = report(Crown);
    assert!(crown.contains("6H at the top"), "{crown}");
    let down = report(HourDown);
    let h_code = |t: &str| {
        t.as_bytes().windows(2).any(|w| {
            (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit())
        })
    };
    assert!(!h_code(&down), "{down}");
    assert!(!down.contains("at the top"), "{down}");
    assert!(
        down.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .contains("(nearest 12 Down)"),
        "6H at the top is 12 Down: {down}"
    );
}

/// Each position's figures carry their ± in the Positions Test report as
/// the app's table writes its cells, rounded up at the figure's place,
/// and the largest beat error carries its position's (Norm 138 on #2885,
/// #2893). A figure with no ± stands alone; From Average has none.
#[test]
fn a_positions_figures_and_the_largest_carry_their_pms() {
    use crate::session::{BeatErrorSource::Unlock as U, FigureSes};
    let f = |p, rate, be, ses| (p, Some(rate), Some(285.0), Some(be), Some(U), ses);
    let pms = FigureSes {
        rate: Some(0.31),
        amplitude: Some(1.2),
        beat_error: Some(0.034),
    };
    let figures = [
        f(Position::CH, 4.0, 0.20, FigureSes::NONE),
        f(Position::H6, -2.0, 0.70, pms),
    ];
    let text = positions_listed(
        &Header::default(),
        &figures,
        None,
        (&Position::ALL, &Position::ALL),
        &[],
    );
    let row = |name: &str| {
        text.lines()
            .find(|l| l.starts_with(name))
            .unwrap_or_else(|| panic!("{name} in {text}"))
            .split("  ")
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        row("Crown Left"),
        [
            "Crown Left (CL, 6H)",
            "-2.0 ± 0.4",
            "-3.0",
            "285 ± 2",
            "0.70 ± 0.04"
        ],
        "{text}"
    );
    assert_eq!(
        row("Dial Up"),
        ["Dial Up (DU)", "+4.0", "+3.0", "285", "0.20"],
        "{text}"
    );
    let largest = text.lines().find(|l| l.starts_with("Largest beat error"));
    assert!(
        largest.is_some_and(|l| l.ends_with("0.70 ± 0.04 ms in Crown Left (CL, 6H)")),
        "{text}"
    );
}

/// An upright reading at `position` at `rate` s/d.
fn at_rate(position: Position, rate: f64) -> Reading {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let mut m = session::measure(&log, None, 0.0, log.duration_s);
    m.rate_s_per_day = Some(rate);
    Reading {
        label: format!("{}.wav", position.code()),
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

/// Both reports, as text and as CSV, say a co-axial's amplitudes are
/// estimates: once however many positions it was read in, in the
/// Amplitude card's words; a lever's say nothing (Walter 303, #4226).
#[test]
fn a_co_axials_amplitudes_are_said_to_be_estimates() {
    use crate::csv_report::{self, Head};
    let mut readings = [Position::H9, Position::H3].map(|p| at_rate(p, 4.0));
    let order = readings.clone().map(|r| r.position);
    let said = |readings: &[Reading]| {
        let f = figures(readings);
        let texts = [
            positions(&Header::default(), readings, None),
            poise(&Header::default(), readings),
            csv_report::positions(&Head::default(), &f, readings, None, &order, ','),
            csv_report::poise(&Head::default(), readings, &order, ','),
        ];
        texts.map(|t| {
            let flat = t.split_whitespace().collect::<Vec<_>>().join(" ");
            flat.matches(crate::measure::COAXIAL_ESTIMATE_LONG).count()
        })
    };
    assert_eq!(said(&readings), [0; 4]);
    for r in &mut readings {
        r.measurement.caveats.push(Caveat::CoaxialEstimate);
    }
    assert_eq!(said(&readings), [1; 4]);
}

/// Every report, as text and as CSV, says once why each rate it leaves
/// blank is blank: no beat, no run long enough, and a watch off every
/// standard rate on Auto (#4580).
#[test]
fn every_report_says_why_a_rate_is_blank() {
    use crate::csv_report::{self, Head};
    let mut readings = [Position::H9, Position::H3, Position::H12].map(|p| at_rate(p, 4.0));
    let [silent, pieces, off] = &mut readings;
    silent.measurement.watch_heard = false;
    silent.measurement.rate_s_per_day = None;
    pieces.measurement.beats = 88;
    pieces.measurement.beats_fitted = 0;
    pieces.measurement.rate_s_per_day = None;
    off.measurement.rate_s_per_day = Some(-2_063.9);
    off.measurement.read_off_standard(18_000);
    let order = readings.clone().map(|r| r.position);
    let f = figures(&readings);
    let reports = [
        positions(&Header::default(), &readings, None),
        poise(&Header::default(), &readings),
        csv_report::positions(&Head::default(), &f, &readings, None, &order, ','),
        csv_report::poise(&Head::default(), &readings, &order, ','),
    ];
    for report in reports {
        let flat = report.split_whitespace().collect::<Vec<_>>().join(" ");
        for why in [
            "): No regular beat",
            "): beats were heard, but no run of them lasted 10 s without a mask or a break",
            "): no rate in s/d, as the watch was not near a standard rate when Auto locked on \
             (17570 bph heard here)",
        ] {
            assert_eq!(flat.matches(why).count(), 1, "{why}: {report}");
        }
    }
}

/// A done poise take of fewer than five angles keeps the pending line
/// whole, as on main (Hugh 171 on #3062; Vernon 280 on #3128): not the
/// count words a take of five or more with a gap would get.
#[test]
fn a_poise_report_under_five_angles_says_how_a_test_fits() {
    let readings: Vec<Reading> = [Position::H1h30, Position::H3, Position::H9]
        .into_iter()
        .map(|p| at_rate(p, 2.0))
        .collect();
    let text = poise(&Header::default(), &readings);
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("Fitted once 5 positions are measured."),
        "{text}"
    );
    assert!(!flat.contains("Needs "), "{text}");
}

/// One position's own figures are no average, in either report: no Average
/// row and a dash From Average (#3598). With two positions both are there;
/// with their rates withheld, the row keeps the amplitude alone.
#[test]
fn an_average_row_comes_with_the_second_position() {
    let h = Header::default();
    let one = at_rate(Position::H9, 4.0);
    let two = [one.clone(), at_rate(Position::H3, 6.0)];
    let average = |text: &str| -> Option<Vec<String>> {
        let row = text.lines().find(|l| l.starts_with("Average"))?;
        Some(row.split_whitespace().map(String::from).collect())
    };
    let reports: [fn(&Header, &[Reading]) -> String; 2] =
        [|h, r| positions(h, r, None), |h, r| poise(h, r)];
    for report in reports {
        let text = report(&h, std::slice::from_ref(&one));
        assert_eq!(average(&text), None, "{text}");
        let row = text.lines().find(|l| l.starts_with("Crown Down")).unwrap();
        assert!(!row.contains("0.0 "), "no From Average: {row}");
        let text = report(&h, &two);
        assert_eq!(average(&text).expect("a row")[1], "+5.0", "{text}");
        let mut withheld = two.clone();
        for r in &mut withheld {
            r.measurement.rate_s_per_day = None;
        }
        let text = report(&h, &withheld);
        let row = average(&text).expect("the amplitudes' row");
        assert_eq!(row[1], MISSING, "{text}");
        assert_ne!(row[2], MISSING, "{text}");
    }
}

/// A position whose beats have no run long enough for a rate says so (#4323),
/// unless its line gives the short stretch.
#[test]
fn a_position_with_no_run_for_a_rate_says_so() {
    let mut m = Measurement {
        watch_heard: true,
        beats: 88,
        beats_fitted: 0,
        ..at_rate(Position::H9, 0.0).measurement
    };
    let said = |m: &Measurement| conditions("Crown Down", None, m);
    let no_run = "Crown Down: beats were heard, but no run of them lasted 10 s without a mask \
                  or a break";
    assert_eq!(said(&m), [no_run]);
    m.caveats = vec![Caveat::ShortSpan { span_s: 7.0 }];
    assert_eq!(said(&m), ["Crown Down: 7 s of beats"]);
    m.caveats.clear();
    m.beats_fitted = 88;
    assert!(said(&m).is_empty());
}

/// A position read at a set rate its watch does not beat at says so in
/// core's sentence (#2906); with no watch heard, its one line says it.
#[test]
fn a_position_says_its_set_rate_disagrees() {
    let mut m = Measurement {
        watch_heard: true,
        caveats: vec![Caveat::SetRateDisagrees { heard: 17_571 }],
        ..at_rate(Position::CH, 0.0).measurement
    };
    let said = |m: &Measurement| conditions("Dial Up", Some(18_000), m);
    let differs = "Dial Up: The beat rate set differs from the 17571 bph heard.";
    assert_eq!(said(&m), [differs]);
    m.watch_heard = false;
    assert_eq!(said(&m).len(), 1);
    assert_ne!(said(&m), [differs]);
}
