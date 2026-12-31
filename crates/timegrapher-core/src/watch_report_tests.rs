use super::sheet::Mark;
use super::*;
use crate::library::{Field, FieldKind};
use crate::synth::{generate, SynthConfig};

/// A Positions Test's take of `stops`, each its code and rate, 25 s each;
/// one with no rate is silent. `kept` is its results file.
fn take(name: &str, stops: &[(&str, Option<f64>)], kept: &str) -> std::path::PathBuf {
    let top = std::env::temp_dir().join(format!("tg-report-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&top);
    let dir = top.join("2026-12-15 21.19 Positions Test");
    std::fs::create_dir_all(&dir).unwrap();
    let mut toml = String::from("bph = 28800\nlift = 52.0\nlift_known = true\n");
    let mut sound: Vec<f32> = Vec::new();
    let mut whole = None;
    for (i, &(code, rate)) in stops.iter().enumerate() {
        let cfg = SynthConfig {
            duration_s: 25.0,
            rate_s_per_day: rate.unwrap_or(0.0),
            seed: i as u64 + 1,
            ..Default::default()
        };
        let mut part = generate(&cfg, |_| 280.0, |_| 0.0);
        if rate.is_none() {
            part.samples.fill(0.0);
        }
        sound.extend(&part.samples);
        whole = Some(part);
        let (from, to) = (i as f64 * 25.0, (i + 1) as f64 * 25.0);
        toml += &format!(
            "\n[[recording]]\nfile = \"take.wav\"\nposition = \"{code}\"\n\
             start_s = {from:.1}\nend_s = {to:.1}\nsettle_s = 0.0\n"
        );
    }
    let mut whole = whole.unwrap();
    whole.samples = sound;
    crate::audio::write_wav(&dir.join("take.wav"), &whole).unwrap();
    std::fs::write(dir.join(crate::take::MANIFEST), toml).unwrap();
    std::fs::write(dir.join(crate::library::POSITIONS_TEST_FILE), kept).unwrap();
    dir
}

/// The texts drawn on each page, each with how far down it is.
fn texts(sheet: &Sheet) -> Vec<Vec<(f32, String)>> {
    let text = |m: &Mark| match m {
        Mark::Text { at, text, .. } => Some((at.1, text.clone())),
        _ => None,
    };
    let pages = sheet.marks();
    (pages.iter())
        .map(|p| p.iter().filter_map(text).collect())
        .collect()
}

/// The page of the take in `dir`, one text a line, and the text report's
/// table of the same readings.
fn page_and_table(dir: &Path, watch: Option<&Watch>) -> (String, String) {
    let about = About {
        watch,
        paper: Paper::Letter,
        names: PositionNames::Crown,
    };
    with_session(dir, about.names, |s| {
        let sheet = draw(
            &title(s, dir, &about),
            &parts(s, about.names),
            about.paper,
            &[],
        );
        let page: Vec<String> = (texts(&sheet).into_iter().flatten()).map(|t| t.1).collect();
        let (readings, _) = shown(s);
        let (order, list) = positions_over(s, &readings);
        let table = text_report::positions_listed(
            &Default::default(),
            &text_report::figures(&readings),
            None,
            (&order, list),
            &readings,
        );
        (page.join("\n"), table)
    })
    .unwrap()
}

/// The customer's page gives the averages the test's own table gives, a
/// position not read keeps its reason, and what the watch cost its owner
/// stays off it.
#[test]
fn the_page_has_the_tables_averages_and_only_the_customers_name() {
    let stops = [
        ("DU", Some(9.0)),
        ("DD", Some(4.0)),
        ("CD", Some(-6.0)),
        ("CL", None),
        ("CU", Some(-2.0)),
        ("CR", Some(1.0)),
    ];
    let dir = take("six", &stops, "{}");
    let field = |label: &str, value: &str| Field {
        label: label.into(),
        kind: FieldKind::Text,
        value: value.into(),
    };
    let mut watch = Watch::new("Explorer");
    watch.notes = Some("Bought cheap".into());
    watch.fields = vec![
        field("Purchase Price", "9100"),
        field("Customer", "A. Rossi"),
    ];
    let (page, table) = page_and_table(&dir, Some(&watch));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());

    let average = table.lines().find(|l| l.starts_with("Average")).unwrap();
    let average = true_minus(average);
    let lines: Vec<&str> = page.lines().collect();
    let after = |name: &str| {
        let i = lines.iter().position(|l| *l == name).expect(name);
        lines[i + 1].trim_end_matches('°')
    };
    for name in ["Average Rate", "Average Amplitude", "Average Beat Error"] {
        let figure = after(name);
        let given = average.split_whitespace().any(|w| w == figure);
        assert!(given, "{name} {figure}: {average}");
    }
    assert!(page.contains("the mean of 5 of the 6 positions"), "{page}");
    let left_out = lines
        .iter()
        .find(|l| l.starts_with("Crown Left: No regular beat"));
    assert!(left_out.is_some(), "{page}");
    for said in [
        "Explorer",
        "Customer: A. Rossi",
        "15 December 2026, 9:19 pm",
        "Not corrected for the sound card's clock",
        "Vertical minus horizontal, rate",
    ] {
        assert!(page.contains(said), "{said}: {page}");
    }
    for kept_back in ["9100", "Purchase", "Bought cheap"] {
        assert!(!page.contains(kept_back), "{kept_back}: {page}");
    }
}

/// A test of three positions has no line that compares vertical with
/// horizontal: that is of all six.
#[test]
fn a_test_of_three_has_no_vertical_minus_horizontal() {
    let stops = [("DU", Some(9.0)), ("CD", Some(-6.0)), ("1H30", Some(2.0))];
    let kept = r#"{"stops": ["DU", "CD", "1H30"]}"#;
    let dir = take("three", &stops, kept);
    let (page, _) = page_and_table(&dir, None);
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    assert!(!page.contains("Vertical minus horizontal"), "{page}");
    assert!(page.contains("Largest difference in rate"), "{page}");
    assert!(page.contains("Unnamed Watch"), "{page}");
}

/// The clock's correction is said with how well it is known, which the
/// average's own ± leaves out: only a clock log's has a ±. Positions
/// corrected in different ways are each named; and with none corrected
/// nothing claims to be.
#[test]
fn the_clock_line_says_what_was_corrected_and_how_well() {
    // Gains 1 s/d, so a watch read on it reads 1 s/d slow.
    let ppm = 1e6 / 86_400.0;
    let clock = |from, sd| Some(ClockApplied { from, ppm, sd });
    let usb = clock(ClockFrom::Usb, None);
    let log = clock(ClockFrom::Log, Some(0.3 * ppm));
    let kept = clock(ClockFrom::Correction, None);
    let named = |of: &[Option<ClockApplied>]| {
        let names = ["Dial Up", "Dial Down", "Crown Up"].map(String::from);
        clock_lines(
            &names
                .into_iter()
                .zip(of.iter().copied())
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        named(&[usb, usb]),
        [
            "The rate is corrected by +1.0 s/d for the sound card's clock, from the USB timing in \
          the recording. The computer's own clock sets that timing, and its error isn't known."
        ]
    );
    assert!(named(&[log])[0].contains("+1.0 ± 0.3 s/d"));
    assert!(named(&[kept])[0].ends_with("How well it is known isn't given here."));
    assert!(named(&[None, None]).is_empty());
    let mixed = named(&[usb, None, usb]);
    assert_eq!(mixed.len(), 2, "{mixed:?}");
    assert!(mixed[0].starts_with("Dial Up, Crown Up: "), "{mixed:?}");
    assert!(
        mixed[1].starts_with("Dial Down: The rate is not corrected"),
        "{mixed:?}"
    );
}

/// A page on `watch` of `positions` rows with `notes`.
fn made<'a>(
    watch: &str,
    positions: usize,
    notes: &str,
    paper: Paper,
    spare: &'a [SystemFont],
) -> Sheet<'a> {
    let title = Title {
        watch: watch.into(),
        details: vec!["Calibre 3285".into(), "Customer: A. Rossi".into()],
        test: "Positions Test".into(),
    };
    let bar = |i: usize| Bar {
        name: format!("Position {i}"),
        rate: Some(i as f64),
        pm: Some(0.3),
    };
    let row = |i: usize| {
        [
            format!("Position {i}"),
            "+1.0".into(),
            "280°".into(),
            "0.1".into(),
        ]
    };
    let figures = ["Average Rate", "Average Amplitude", "Average Beat Error"];
    let parts = [
        Part::Averages(Box::new(Averages {
            figures: figures.map(|f| [f.into(), "+1.0".into(), "s/d".into()]),
            beside_rate: None,
            under: vec!["Each average is of them all.".into(), "The clock.".into()],
        })),
        Part::Chart((0..positions).map(bar).collect()),
        Part::Table(Table {
            rows: (0..positions).map(row).collect(),
            left_out: Vec::new(),
        }),
        Part::Differences(vec![["A difference".into(), "1".into()]; 4]),
        Part::Notes(notes.into()),
    ];
    draw(&title, &parts, paper, spare)
}

/// Ten positions and a line of notes fit on one page of either paper.
#[test]
fn a_test_of_ten_is_one_page() {
    for paper in [Paper::Letter, Paper::A4] {
        assert_eq!(
            made("Explorer", 10, "Serviced.", paper, &[]).pages(),
            1,
            "{paper:?}"
        );
    }
}

/// Notes and a list of positions too long for the page run on to the
/// next, none of it lost, drawn twice, under the footer or past the side,
/// the watch's long name at the top of each page too.
#[test]
fn what_is_too_long_runs_on_to_the_next_page() {
    let notes: Vec<String> = (0..90).map(|i| format!("Note {i}.")).collect();
    let watch = "Explorer II of a rather long name with a reference 226570 and more words, \
                 on an Oyster bracelet, serviced 2025";
    for paper in [Paper::Letter, Paper::A4] {
        let sheet = made(watch, 45, &notes.join("\n"), paper, &[]);
        for m in sheet.marks().into_iter().flatten() {
            if let Mark::Text { at, text, style } = m {
                let right = at.0 + sheet.width(text, *style);
                assert!(right <= paper.size().0 - SIDE + 0.1, "{text}: {right}");
            }
        }
        let pages = texts(&sheet);
        assert!(pages.len() > 2, "{paper:?}");
        let foot = paper.size().1 - FOOTER;
        for (n, page) in pages.iter().enumerate() {
            let below = page.iter().filter(|t| t.0 > foot).map(|t| &t.1[..]);
            let number = format!("Page {} of {}", n + 1, pages.len());
            let footer = [
                "Made with Open Timegrapher · ",
                "opentimegrapher.org",
                &number,
            ];
            assert_eq!(below.collect::<Vec<_>>(), footer);
        }
        let all: Vec<&String> = pages.iter().flatten().map(|t| &t.1).collect();
        let times = |text: &str| all.iter().filter(|t| **t == text).count();
        for note in &notes {
            assert_eq!(times(note), 1, "{note}");
        }
        // Once in the chart and once in the table.
        for i in 0..45 {
            assert_eq!(times(&format!("Position {i}")), 2, "{i}");
        }
    }
}

/// A letter the font hasn't is reported, so it isn't found on the
/// customer's page; the accents of Latin names are there.
#[test]
fn a_letter_the_font_lacks_is_reported() {
    let missing = |notes| made("Explorer", 6, notes, Paper::A4, &[]).missing;
    assert!(missing("Müller, Łódź, Škoda, Ångström").is_empty());
    let japanese = missing("腕時計");
    assert_eq!(japanese.into_iter().collect::<String>().chars().count(), 3);
}

/// A watch's name the page's own font lacks is drawn with this computer's,
/// each letter as wide as that font has it, and the file carries the letters
/// used, not the whole font. A letter none has is still reported.
#[test]
fn a_letter_the_font_lacks_is_drawn_with_this_computers_font() {
    let cjk = include_bytes!("../../timegrapher-app/assets/fonts/NotoSansCJK-Subset.ttf");
    let spare = [SystemFont {
        family: "Someone's Chinese".into(),
        data: cjk.to_vec(),
        index: 0,
    }];
    let sheet = made("Seiko 日秒", 6, "日の", Paper::A4, &spare);
    assert_eq!(sheet.missing.iter().collect::<String>(), "の");
    let style = Style {
        px: 10.0,
        semibold: true,
        colour: 0,
    };
    let both = sheet.width("Seiko 日秒", style);
    assert!((both - sheet.width("Seiko ", style) - 20.0).abs() < 0.01);
    let pdf = sheet.pdf("t").unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("+Someone'sChinese"));
    assert!(pdf.len() < 100_000, "{}", pdf.len());
}

/// The file is named for the watch and the day of the test, and a name
/// with a character a file can't have, or a long one, is still one file's
/// name, a PDF's.
#[test]
fn the_file_is_named_for_the_watch_and_the_day() {
    let dir = Path::new("2026-12-15 21.19 Positions Test");
    assert_eq!(
        file_name("Explorer 2", dir),
        "Explorer 2 report 2026-12-15.pdf"
    );
    let long = file_name(&"Explorer ".repeat(20), dir);
    assert!(long.ends_with(" report 2026-12-15.pdf"), "{long}");
    let odd = file_name("5/8: \"Pepsi\"", dir);
    assert!(!odd.contains(['/', ':', '"']), "{odd}");
    assert!(odd.ends_with(" report 2026-12-15.pdf"), "{odd}");
}
