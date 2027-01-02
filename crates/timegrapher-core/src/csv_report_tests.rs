use super::*;
use crate::reading_text::WindHours;
use crate::session::{BeatErrorSource, FigureSes};

fn ses(rate: Option<f64>, amplitude: Option<f64>, beat_error: Option<f64>) -> FigureSes {
    FigureSes {
        rate,
        amplitude,
        beat_error,
    }
}

/// Six positions as a test reads them, where some figures have a ± and
/// some don't (Hugh 123 and Norm 146 on #2851): Crown Down's rate has
/// under 30 values and its beat error is from the drop, so neither has
/// one; Crown Up read nothing, though its ±s are given; Dial Down's rate
/// ± is 0.04 s/d and Crown Left's 0.1.
fn six() -> Vec<SourcedFigures> {
    use BeatErrorSource::{Drop, Unlock};
    vec![
        (
            Position::CH,
            Some(2.1),
            Some(281.0),
            Some(0.30),
            Some(Unlock),
            ses(Some(0.3), Some(1.2), Some(0.02)),
        ),
        (
            Position::CB,
            Some(4.0),
            Some(279.0),
            Some(0.25),
            Some(Unlock),
            ses(Some(0.04), Some(0.9), Some(0.01)),
        ),
        (
            Position::H9,
            Some(-1.5),
            Some(262.0),
            Some(0.40),
            Some(Drop),
            ses(None, Some(1.0), None),
        ),
        (
            Position::H6,
            Some(-3.0),
            Some(260.0),
            Some(0.35),
            Some(Unlock),
            ses(Some(0.1), Some(2.01), Some(0.026)),
        ),
        (
            Position::H3,
            None,
            None,
            None,
            None,
            ses(Some(0.5), Some(0.5), Some(0.5)),
        ),
        (
            Position::H12,
            Some(1.0),
            Some(265.0),
            Some(0.50),
            Some(Unlock),
            ses(Some(0.25), Some(1.5), Some(0.05)),
        ),
    ]
}

fn test_head() -> Head {
    Head {
        watch: "Pepsi, 1972".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        began_utc: Some("2026-12-03T17:26:43.000Z".into()),
        full_wind: None,
        settle_s: Some(20.0),
        measure_s: Some(60.0),
        names: Default::default(),
        unread: Vec::new(),
        temperature: Given::default(),
    }
}

/// The whole CSV of a six-position test: the head with units in
/// brackets, each figure at its place with its standard error beside it
/// (core `pm_text`, rounded up, never below one unit of the place), an
/// empty standard error wherever the figure or its ± is not given, no
/// standard error on the summary rows, then the notes one to a line.
#[test]
fn a_six_position_test_is_written_whole() {
    let figures = six();
    let text = positions(&test_head(), &figures, &[], None, &order_of(&figures), ',');
    let expected = "\
Watch,\"Pepsi, 1972\"
Calibre,ETA 2824-2
Beat Rate (bph),28800
Lift Angle (°),52
Test Began (UTC),2026-12-03T17:26:43.000Z
Settling (s),20
Measured (s),60

Position,Rate (s/d),Rate Standard Error (s/d),From Average (s/d),Amplitude (°),Amplitude Standard Error (°),Beat Error (ms),Beat Error Standard Error (ms)
Dial Up (DU),2.1,0.3,1.6,281,2,0.30,0.02
Dial Down (DD),4.0,0.1,3.5,279,1,0.25,0.01
\"Crown Down (CD, 9H)\",-1.5,,-2.0,262,1,0.40,
\"Crown Left (CL, 6H)\",-3.0,0.1,-3.5,260,3,0.35,0.03
\"Crown Up (CU, 3H)\",,,,,,,
\"Crown Right (CR, 12H)\",1.0,0.3,0.5,265,2,0.50,0.05
Average,0.5,,,269,,0.35,
Largest Difference,7.0,,,21,,0.25,

Vertical less horizontal rate (s/d),-4.2
Vertical less horizontal amplitude (°),-18
\"Largest beat error: 0.50 ± 0.05 ms in Crown Right (CR, 12H).\"
";
    assert!(text.starts_with(expected), "{text}");
    // Then the Beat Error average's note on the position left out, and
    // nothing else.
    let rest = &text[expected.len()..];
    let mut ix = session::sourced_indices_over(None, &figures, &order_of(&figures));
    let note = ix.beat_error_note(Position::display_label).expect("a note");
    assert_eq!(rest, line(&[note], ','));
    // The largest beat error's ± is that position's own.
    ix.beat_error_max = None;
    assert_eq!(ix.beat_error_max_sentence(Default::default()), None);
}

/// Every standard error cell is core `pm_text` at its figure's place,
/// with no second rounding (Norm 146): a ± already at the place stays,
/// one below it reads one unit of the place, and none is ever `0`.
#[test]
fn a_standard_error_cell_is_the_tables_own_text() {
    use base_digits::{AMPLITUDE, BEAT_ERROR, RATE};
    assert_eq!(se_cell(Some(2.1), Some(0.1), RATE), "0.1");
    assert_eq!(se_cell(Some(2.1), Some(0.04), RATE), "0.1");
    assert_eq!(se_cell(Some(2.1), Some(0.11), RATE), "0.2");
    assert_eq!(se_cell(Some(281.0), Some(0.2), AMPLITUDE), "1");
    assert_eq!(se_cell(Some(0.3), Some(0.021), BEAT_ERROR), "0.03");
    // No figure, or no ±: an empty cell, never "0".
    assert_eq!(se_cell(None, Some(0.3), RATE), "");
    assert_eq!(se_cell(Some(f64::NAN), Some(0.3), RATE), "");
    assert_eq!(se_cell(Some(2.1), None, RATE), "");
    assert_eq!(se_cell(Some(2.1), Some(0.0), RATE), "");
    for se in [0.001, 0.04, 0.1, 0.26, 3.0] {
        let cell = se_cell(Some(1.0), Some(se), RATE);
        assert_eq!(Some(cell), pm_text(se, RATE));
    }
}

/// On every row of the table, an empty figure cell has an empty standard
/// error cell beside it (Norm 146).
#[test]
fn an_empty_figure_has_an_empty_standard_error() {
    let figures = six();
    let text = positions(
        &Head::default(),
        &figures,
        &[],
        None,
        &order_of(&figures),
        '\t',
    );
    let table: Vec<Vec<&str>> = text
        .lines()
        .skip_while(|l| !l.starts_with("Position\t"))
        .take_while(|l| !l.is_empty())
        .map(|l| l.split('\t').collect())
        .collect();
    assert_eq!(table.len(), 1 + 6 + 2, "{text}");
    for row in &table[1..] {
        assert_eq!(row.len(), 8, "{row:?}");
        for (figure, se) in [(1, 2), (4, 5), (6, 7)] {
            assert!(!row[figure].is_empty() || row[se].is_empty(), "{row:?}");
        }
    }
}

/// The clipboard's text splits by tabs, quotes nothing it needn't and
/// has no byte-order mark; the file's text is the same after one.
#[test]
fn a_file_opens_with_a_byte_order_mark_and_the_clipboard_has_none() {
    let figures = six();
    let tsv = positions(&test_head(), &figures, &[], None, &order_of(&figures), '\t');
    assert!(tsv.starts_with("Watch\tPepsi, 1972\n"), "{tsv}");
    assert!(
        tsv.contains("\nCrown Down (CD, 9H)\t-1.5\t\t-2.0\t"),
        "{tsv}"
    );
    assert!(!tsv.starts_with(BOM) && !tsv.contains('"'), "{tsv}");
    let csv = positions(&test_head(), &figures, &[], None, &order_of(&figures), ',');
    let file = file_text(&csv);
    assert_eq!(&file.as_bytes()[..3], [0xEF, 0xBB, 0xBF]);
    assert_eq!(&file[BOM.len()..], csv);
    assert!(!csv.contains('−'), "a plain minus: {csv}");
}

/// An opened take has no test of its own: the head stops at the lift,
/// and a beat rate or lift not known is an empty cell.
#[test]
fn an_opened_take_gives_no_test_lines() {
    let figures = six();
    let head = Head {
        watch: " Test Watch ".into(),
        ..Default::default()
    };
    let text = positions(&head, &figures, &[], None, &order_of(&figures), ',');
    assert!(
        text.starts_with(
            "Watch,Test Watch\nCalibre,\nBeat Rate (bph),\nLift Angle (°),\n\nPosition,"
        ),
        "{text}"
    );
    for absent in ["Test Began", "Settling", "Measured", "Full-Wind"] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
}

/// What `figures` were read on: a corrected clock, at one lift.
fn read_on(figures: &[SourcedFigures]) -> session::ReadOn {
    let rate = |f: &SourcedFigures| session::RateOn {
        position: f.0,
        bph: Some(28_800),
        corrected: Some(true),
        card: None,
        file: None,
    };
    session::ReadOn {
        rates: figures.iter().map(rate).collect(),
        lift_deg: Some(52.0),
    }
}

/// A 24 hour half: the full-wind lines in the head, and after the table
/// the full-wind test against it, with units in brackets on every head
/// and Im and Ie, which carry no standard error.
#[test]
fn a_24_hour_half_gives_the_full_wind_test_against_it() {
    let later = six();
    let full: Vec<SourcedFigures> = later
        .iter()
        .map(|f| {
            (
                f.0,
                f.1.map(|r| r - 2.0),
                f.2.map(|a| a + 20.0),
                f.3,
                f.4,
                f.5,
            )
        })
        .collect();
    let head = Head {
        full_wind: Some(("2026-12-02T17:00:00.000Z".into(), 24.43)),
        ..test_head()
    };
    let on = [&full, &later].map(|f| read_on(f));
    let e = Earlier {
        figures: &full,
        hours: WindHours::measured(24.43),
        on: on.each_ref(),
        picked: &Position::ALL,
    };
    let text = positions(&head, &later, &[], Some(e), &order_of(&later), ',');
    assert!(
        text.contains(
            "Test Began (UTC),2026-12-03T17:26:43.000Z\n\
             Full-Wind Test Began (UTC),2026-12-02T17:00:00.000Z\n\
             Hours After Full Wind,24.4\n\
             Settling (s),20\n"
        ),
        "{text}"
    );
    let c = comparison(e, (&later, &Position::ALL), Default::default(), ',').unwrap();
    assert!(text.ends_with(&format!("\n\n{c}")), "{text}");
    assert!(
        c.starts_with(
            "Position,Rate at Full Wind (s/d),Rate at 24.4 h (s/d),Rate Change (s/d),\
             Amplitude at Full Wind (°),Amplitude at 24.4 h (°),Amplitude Change (°)\n\
             Dial Up (DU),0.1,2.1,2.0,301,281,-20\n"
        ),
        "{c}"
    );
    assert!(
        c.ends_with(&format!(
            "\n\n{}{}",
            line(&[format!("{}, s/d", session::IM_NAME), "2.0".into()], ','),
            line(&[format!("{}, s/d", session::IE_NAME), "2.0".into()], ',')
        )),
        "{c}"
    );
    assert!(!c.contains("Standard Error"), "{c}");
}

/// Each change is the difference of the two figures beside it, as the table
/// and the text report have it, so the reader's sum agrees (Norm 268 on
/// #4884): 1.04 and 2.06 are 1.02 apart, and print as 1.0 and 2.1.
#[test]
fn a_change_is_of_the_figures_beside_it() {
    let at = |rate: f64, amplitude: f64| -> Vec<SourcedFigures> {
        let of = |f: &SourcedFigures| (f.0, Some(rate), Some(amplitude), f.3, f.4, f.5);
        six().iter().map(of).collect()
    };
    let (full, later) = (at(1.04, 270.4), at(2.06, 249.6));
    let on = [&full, &later].map(|f| read_on(f));
    let e = Earlier {
        figures: &full,
        hours: WindHours::measured(24.0),
        on: on.each_ref(),
        picked: &Position::ALL,
    };
    let c = comparison(e, (&later, &Position::ALL), Default::default(), ',').unwrap();
    assert!(
        c.contains("\nDial Up (DU),1.0,2.1,1.1,270,250,-20\n"),
        "{c}"
    );
    for name in [session::IM_NAME, session::IE_NAME] {
        let said = line(&[format!("{name}, s/d"), "1.1".into()], ',');
        assert!(c.contains(&said), "{c}");
    }
}

/// The Dynamic Poise table: the same columns, each stop named by the
/// hour, no Average row before two are read (#2924) and nothing after it
/// but the fit's words.
#[test]
fn a_dynamic_poise_table_has_the_same_columns() {
    let text = poise(&Head::default(), &[], &Position::UPRIGHT, ',');
    assert!(
        text.ends_with(
            "\nPosition,Rate (s/d),Rate Standard Error (s/d),From Average (s/d),Amplitude (°),\
             Amplitude Standard Error (°),Beat Error (ms),Beat Error Standard Error (ms)\n"
        ),
        "{text}"
    );
}

/// A mean of one position is that position: the Average row, with every
/// figure in it, comes with the second read, as in the pane (#2924).
#[test]
fn an_average_row_comes_with_the_second_position() {
    let of = |n: usize| {
        let figures = &six()[..n];
        positions(&test_head(), figures, &[], None, &order_of(figures), ',')
    };
    let row = |text: &str| text.lines().any(|l| l.starts_with("Average,"));
    assert!(!row(&of(1)), "{}", of(1));
    let text = of(1);
    let read = text.lines().find(|l| l.starts_with("Dial Up")).unwrap();
    assert_eq!(read.split(',').nth(3), Some(""), "no From Average: {read}");
    assert!(row(&of(2)), "{}", of(2));
}

/// Rates withheld at every position (Auto, off every standard rate): the
/// Average row still gives the amplitude and the beat error, and no rate
/// (#3598). With an amplitude at one position alone, it gives none.
#[test]
fn the_average_row_gives_each_figure_two_positions_give() {
    let mut figures = six();
    for f in &mut figures {
        f.1 = None;
    }
    let of = |figures: &[SourcedFigures]| {
        let text = positions(&test_head(), figures, &[], None, &order_of(figures), ',');
        let row = text.lines().find(|l| l.starts_with("Average,"));
        row.map(str::to_string)
    };
    let row = of(&figures).expect("an Average row");
    let cells: Vec<&str> = row.split(',').collect();
    assert_eq!([cells[1], cells[3]], ["", ""], "no rate: {row}");
    assert!(!cells[4].is_empty() && !cells[6].is_empty(), "{row}");
    for f in &mut figures[1..] {
        f.2 = None;
    }
    let row = of(&figures).expect("its beat error is still averaged");
    let cells: Vec<&str> = row.split(',').collect();
    assert_eq!(
        cells[4], "",
        "one position's amplitude is no average: {row}"
    );
    assert!(!cells[6].is_empty(), "{row}");
}

/// A reading at `p`, for a table of readings.
fn read_at(p: Position) -> crate::session::Reading {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    crate::session::Reading {
        label: format!("{}.wav", p.code()),
        position: p,
        wind_h: None,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: 28_800,
        bph_set: None,
        bph_set_from: None,
        run: None,
        complication: None,
        measurement: session::measure(&log, None, 0.0, log.duration_s),
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    }
}

/// In Hour Down the CSV's position rows, its comparison and its Dynamic
/// Poise rows read "3 Down", with no crown name and no H; Crown's
/// as before (Vernon on #1994).
#[test]
fn the_csv_names_positions_as_chosen() {
    use crate::position_names::PositionNames::{Crown, HourDown};
    let later = six();
    let full: Vec<SourcedFigures> = later
        .iter()
        .map(|f| (f.0, f.1, f.2, f.3, f.4, f.5))
        .collect();
    let on = [&full, &later].map(|f| read_on(f));
    let e = Earlier {
        figures: &full,
        hours: WindHours::measured(24.0),
        on: on.each_ref(),
        picked: &Position::ALL,
    };
    let head = Head {
        names: HourDown,
        ..test_head()
    };
    let text = positions(&head, &later, &[], Some(e), &order_of(&later), ',');
    let poise_text = poise(
        &head,
        &[read_at(Position::H9), read_at(Position::H1h30)],
        &Position::UPRIGHT,
        ',',
    );
    let rows = |t: &str| -> Vec<String> {
        t.lines()
            .filter_map(|l| l.split(',').next())
            .filter(|c| c.ends_with(" Down") || c.contains(" Up ("))
            .map(str::to_string)
            .collect()
    };
    let (down, poise_rows) = (rows(&text), rows(&poise_text));
    assert!(down.iter().any(|r| r == "3 Down"), "{text}");
    // Each position twice: its table row and its comparison row.
    assert_eq!(down.iter().filter(|r| *r == "9 Down").count(), 2, "{text}");
    assert_eq!(poise_rows, ["3 Down", "7:30 Down"], "{poise_text}");
    for (r, t) in down.iter().chain(&poise_rows).map(|r| (r, &text)) {
        assert!(!r.contains("Crown") && !r.contains('H'), "{r}: {t}");
    }
    let crown = Head {
        names: Crown,
        ..test_head()
    };
    let as_before = positions(&crown, &later, &[], Some(e), &order_of(&later), ',');
    assert!(
        as_before.contains("\n\"Crown Up (CU, 3H)\","),
        "{as_before}"
    );
    assert!(
        poise(&crown, &[read_at(Position::H9)], &Position::UPRIGHT, ',')
            .contains("\nCrown Down (9H),")
    );
}

/// A watch or calibre named as a formula is written as text (#3808).
#[test]
fn a_name_that_starts_as_a_formula_is_written_as_text() {
    let h = Head {
        watch: "=1+1".into(),
        calibre: "@SUM(1,2)".into(),
        ..Default::default()
    };
    assert!(head(&h, &[], ',').starts_with("Watch,'=1+1\nCalibre,\"'@SUM(1,2)\"\n"));
}

/// Where a temperature was given, a last column has each position's, empty
/// on the summary rows and where a position has none, and a note says it
/// was typed in; with none, the table is as it was (#739).
#[test]
fn a_typed_temperature_is_the_last_column() {
    let given = crate::temperature::Temperature::typed;
    let mut readings = [read_at(Position::CH), read_at(Position::CB)];
    let write = |h: &Head, r: &[crate::session::Reading]| {
        let figures = text_report::figures(r);
        positions(h, &figures, r, None, &order_of(&figures), ',')
    };
    let without = write(&test_head(), &readings);
    assert!(!without.contains("Temperature"), "{without}");
    readings[0].temperature = given(22.5);
    let text = write(&test_head(), &readings);
    let ends = |text: &str, start: &str, end: &str| {
        let l = text.lines().find(|l| l.starts_with(start)).unwrap();
        assert!(l.ends_with(end), "{l}");
    };
    ends(&text, "Position,", ",Temperature (°C)");
    ends(&text, "Dial Up", ",22.5");
    ends(&text, "Dial Down", ",");
    ends(&text, "Average", ",");
    ends(&text, "Largest", ",");
    ends(&text, "\"Temperature:", "for 1 of 2 readings.\"");
    let rows = text.lines().skip_while(|l| !l.starts_with("Position,"));
    let cells = |l: &str| l.replace(", ", "").matches(',').count();
    let table: Vec<usize> = rows.take_while(|l| !l.is_empty()).map(cells).collect();
    assert_eq!(table.len(), 5, "{text}");
    assert!(table.iter().all(|n| *n == 8), "{text}");
    // The app's one take gives it to readings that don't say their own.
    let head = Head {
        temperature: crate::temperature::Given::one(given(21.0)),
        ..test_head()
    };
    readings[0].temperature = None;
    let text = write(&head, &readings);
    ends(&text, "Dial Down", ",21.0");
    ends(&text, "\"Temperature:", "Temperature: 21.0 °C, typed in.\"");
}
