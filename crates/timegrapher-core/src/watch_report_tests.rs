use super::sheet::Mark;
use super::*;
use crate::library::{Field, FieldKind};
use crate::synth::{generate, SynthConfig};

const SIX: [(&str, Option<f64>); 6] = [
    ("DU", Some(9.0)),
    ("DD", Some(4.0)),
    ("CD", Some(-6.0)),
    ("CL", None),
    ("CU", Some(-2.0)),
    ("CR", Some(1.0)),
];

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

/// A report as the app starts with, with no photos and no logo.
fn about<'a>(watch: Option<&'a Watch>, report: &'a Template, shop: &'a Shop) -> About<'a> {
    About {
        watch,
        photos: &[],
        take_photos: &[],
        report,
        shop,
        logo: None,
        paper: Paper::Letter,
        names: PositionNames::Crown,
        read: &|_, _| Err("no picture is asked for".into()),
    }
}

/// The report on the Positions Test in `dir`.
fn positions_test(dir: &Path, about: &About) -> Result<Report, String> {
    report(&[dir.to_path_buf()], 0, about)
}

/// `make` of the take in `dir`, as its report reads it.
fn with_session<T>(
    dir: &Path,
    names: PositionNames,
    make: impl FnOnce(&Session) -> T,
) -> Result<T, String> {
    with_take(dir, names, |s, _| Ok(make(s)))
}

/// The page of the take in `dir`, one text a line, and the text report's
/// table of the same readings.
fn page_and_table(dir: &Path, watch: Option<&Watch>, report: &Template) -> (String, String) {
    with_session(dir, PositionNames::Crown, |s| {
        let page = page_lines(s, dir, watch, report);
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

/// Every text of `report`'s page on the test `s`, in `dir`.
fn page_lines(s: &Session, dir: &Path, watch: Option<&Watch>, report: &Template) -> Vec<String> {
    let shop = Shop::default();
    let about = about(watch, report, &shop);
    let (title, parts) = (title(s, dir, &about), parts(s, about.names, report));
    let sheet = draw(&title, &parts, &[], (&shop, None), about.paper, &[]);
    (texts(&sheet).into_iter().flatten()).map(|t| t.1).collect()
}

/// A watch with every field, and notes, filled in.
fn full_watch() -> Watch {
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
        field("Job Number", " "),
    ];
    watch
}

/// The customer's page gives the averages the test's own table gives, a
/// position not read keeps its reason, and what the watch cost its owner
/// stays off a report that hasn't it ticked.
#[test]
fn the_page_has_the_tables_averages_and_only_the_customers_name() {
    let dir = take("six", &SIX, "{}");
    let summary = Template::new("Summary");
    let (page, table) = page_and_table(&dir, Some(&full_watch()), &summary);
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
    let (page, _) = page_and_table(&dir, None, &Template::new("Summary"));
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
        temperature: None,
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
    draw(&title, &parts, &[], (&Shop::default(), None), paper, spare)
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

    // The shop's lines are laid out with its widths too.
    let shop = Shop {
        name: "日秒".into(),
        address: "日秒 ".repeat(20),
        footer: "秒日 ".repeat(60),
        ..Shop::default()
    };
    let (title, parts) = (example::title(&Template::new("")), []);
    let sheet = draw(&title, &parts, &[], (&shop, None), Paper::A4, &spare);
    assert!(sheet.missing.is_empty());
    inside(&sheet, FOOTER);
    // The small page in Settings has no such font and the same places.
    let small = draw(&title, &parts, &[], (&shop, None), Paper::A4, &[]);
    assert_eq!(small.marks(), sheet.marks());
    // And the watch's name on the take's page.
    let title = Title {
        watch: "Seiko 日秒".into(),
        ..example::title(&Template::new(""))
    };
    let page = take_page::TakePage::new(&title, example::averages());
    let parts = [Part::Take(Box::new(page))];
    let sheet = draw(
        &title,
        &parts,
        &[],
        (&Shop::default(), None),
        Paper::A4,
        &spare,
    );
    assert!(sheet.missing.is_empty());
    assert!(texts(&sheet)[1].iter().any(|t| t.1 == title.watch));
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

/// Each tick and switch of a report adds its own part, heading included,
/// and changes nothing else; with every one off, the averages and every
/// caveat still print, a position's left out by the table with them.
#[test]
fn each_tick_adds_its_part_and_no_other_and_no_caveat_goes() {
    let dir = take("ticks", &SIX, "{}");
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    // A position with no sound kept, beside the one that had no beat.
    let none = "[[recording]]\nfile = \"take.wav\"\nposition = \"1H30\"\n\
                start_s = 9.0\nend_s = 9.0\n";
    let text = format!("notes = \"Cleaned and oiled\"\n{text}\n{none}");
    std::fs::write(&toml, text).unwrap();
    with_session(&dir, PositionNames::Crown, |s| each_tick(s, &dir)).unwrap();
}

/// [`each_tick_adds_its_part_and_no_other_and_no_caveat_goes`] of the test
/// `s`, read once.
fn each_tick(s: &Session, dir: &Path) {
    let watch = full_watch();
    let lines = |report: &Template| page_lines(s, dir, Some(&watch), report);
    let off = Template {
        fields: Vec::new(),
        take_note: false,
        table: false,
        differences: false,
        ..Template::new("Bare")
    };
    let bare = lines(&off);
    let left_out = "Crown Left: No regular beat";
    let caveat = |l: &[String]| l.iter().filter(|l| l.starts_with(left_out)).count();
    assert_eq!(caveat(&bare), 1, "{bare:?}");
    assert!(bare.contains(&"Average Rate".to_string()), "{bare:?}");
    let ticked = |report: Template, first: &str, last: &str| {
        let mut with = lines(&report);
        assert_eq!(caveat(&with), 1, "{with:?}");
        let from = with.iter().position(|l| l.starts_with(first)).expect(first);
        let to = with.iter().rposition(|l| l.starts_with(last)).expect(last);
        with.drain(from..=to);
        with
    };
    let field = |label: &str| {
        let mut r = off.clone();
        r.tick(label, true);
        r
    };
    let price = "Purchase Price: 9100";
    assert_eq!(ticked(field("purchase price"), price, price), bare);
    // Nothing is in it, so nothing is printed.
    assert_eq!(lines(&field("Job Number")), bare);
    let watch_notes = Template {
        watch_notes: true,
        ..off.clone()
    };
    let said = "Notes on this watch: Bought cheap";
    assert_eq!(ticked(watch_notes, said, said), bare);
    let take_note = Template {
        take_note: true,
        ..off.clone()
    };
    assert_eq!(ticked(take_note, "Notes", "Cleaned and oiled"), bare);
    let differences = Template {
        differences: true,
        ..off.clone()
    };
    let (first, last) = ("Largest difference in rate", "0.");
    let with = lines(&differences);
    let from = with.iter().position(|l| l.starts_with(first)).expect(first);
    let to = with
        .iter()
        .rposition(|l| l.contains(" ms in "))
        .expect(last);
    assert_eq!([&with[..from], &with[to + 1..]].concat(), bare);
    // The table takes the reasons of the positions it hasn't, out of About
    // the readings.
    let mut table = lines(&Template {
        table: true,
        ..off.clone()
    });
    let find = |all: &[String], t: &str| all.iter().position(|l| l.starts_with(t)).expect(t);
    let about = find(&table, "About the readings");
    // Its head is Position, then Rate (s/d).
    let mut parts = table.drain(find(&table, "Rate (s/d)") - 1..about);
    let reason = parts.next_back().unwrap();
    assert!(reason.starts_with("1:30 Up"), "{reason}");
    drop(parts);
    let mut bare = bare;
    let moved = bare.remove(find(&bare, "1:30 Up"));
    assert_eq!((moved, bare), (reason, table));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

fn shop() -> Shop {
    Shop {
        name: "Example Watch Repair".into(),
        address: "101 Example Street, Vancouver BC".into(),
        phone: "604 555 0142".into(),
        website: "example.com".into(),
        footer: "Repairs are guaranteed for 12 months.".into(),
        ..Shop::default()
    }
}

fn picture(w: u32, h: u32) -> Arc<Picture> {
    Arc::new(Picture {
        size: [w, h],
        pixels: Pixels::Rgb(vec![0x40; (w * h * 3) as usize]),
    })
}

/// Everything drawn on each page is inside it, clear of the footer.
fn inside(sheet: &Sheet, footer: f32) {
    let (w, h) = sheet.size();
    for (n, page) in sheet.marks().into_iter().enumerate() {
        for m in page {
            let (right, foot) = match m {
                Mark::Text { at, text, style } => (at.0 + sheet.width(text, *style), at.1),
                Mark::Picture { place: p, .. } => (p[0] + p[2], p[1] + p[3]),
                _ => continue,
            };
            assert!(right <= w - SIDE + 0.1, "page {n}, {m:?}");
            let ours = matches!(m, Mark::Text { style, .. } if style.px == FOOT.px);
            assert!(ours || foot <= h - footer, "page {n}, {m:?}");
        }
    }
}

/// The shop is at the top and foot of every page, the photos' too, and a
/// page with it still keeps everything off its footer; a shop with nothing
/// in it leaves the page as it was, and an empty field leaves no gap.
#[test]
fn the_shop_is_on_every_page_and_an_empty_one_on_none() {
    let title = Title {
        watch: "Explorer".into(),
        details: Vec::new(),
        test: "Positions Test".into(),
        temperature: None,
    };
    let notes: Vec<String> = (0..60).map(|i| format!("Note {i}.")).collect();
    let parts = [Part::Notes(notes.join("\n"))];
    // Uprights, a wide one, and an odd one at the end.
    let photos = [
        (30, 40),
        (30, 40),
        (90, 20),
        (30, 40),
        (30, 40),
        (30, 40),
        (20, 90),
    ];
    let photos = photos.map(|(w, h)| picture(w, h));
    let made = |shop: &Shop, logo| draw(&title, &parts, &photos, (shop, logo), Paper::A4, &[]);
    let sheet = made(&shop(), Some(picture(300, 100)));
    inside(&sheet, FOOTER + 6.0 + SHOP_FOOT_LINE);
    let pages = texts(&sheet);
    assert!(pages.len() > 3, "{}", pages.len());
    for (n, page) in pages.iter().enumerate() {
        let said: Vec<&str> = page.iter().map(|t| &t.1[..]).collect();
        for t in [
            "Example Watch Repair",
            "101 Example Street, Vancouver BC",
            "604 555 0142 · example.com",
            "Repairs are guaranteed for 12 months.",
            "opentimegrapher.org",
        ] {
            assert!(said.contains(&t), "page {n}: {t}: {said:?}");
        }
    }
    let count = |sheet: &Sheet, of: usize| {
        let marks = sheet.marks().into_iter().flatten();
        let is = |m: &&Mark| matches!(m, Mark::Picture { picture, .. } if *picture == of);
        marks.filter(is).count()
    };
    assert_eq!(count(&sheet, 0), pages.len(), "its logo");
    for photo in 1..=photos.len() {
        assert_eq!(count(&sheet, photo), 1, "photo {photo}");
    }
    let empty = Shop {
        name: " ".into(),
        ..Shop::default()
    };
    let first = |sheet: &Sheet| sheet.marks()[0].to_vec();
    let plain = draw(
        &title,
        &parts,
        &[],
        (&Shop::default(), None),
        Paper::A4,
        &[],
    );
    assert_eq!(first(&plain)[0], first(&made(&empty, None))[0]);
    assert!(matches!(&plain.marks()[0][0], Mark::Text { text, .. } if text == "Explorer"));
}

/// The longest lines the shop's card takes stay on the page and off each
/// other.
#[test]
fn the_longest_shop_stays_inside_the_page() {
    let long = |n: usize| "Watchmakers and repairers ".repeat(20)[..n].to_string();
    let line = || long(store::LINE_MAX);
    let shop = Shop {
        name: line(),
        address: line(),
        phone: line(),
        email: line(),
        website: line(),
        footer: long(store::FOOTER_MAX),
        ..Shop::default()
    };
    for paper in [Paper::Letter, Paper::A4] {
        let sheet = Sheet::new(paper, &[]);
        let head = Letterhead::new(&sheet, &shop, Some(picture(400, 40)));
        let logo = head.logo.as_ref().unwrap().fitted(LOGO).0 + 16.0;
        let widest = |t: &[String], style| {
            let w = t.iter().map(|t| sheet.width(t, style));
            w.fold(0.0, f32::max)
        };
        let across = logo + widest(&head.name, SHOP_NAME) + widest(&head.lines, SMALL);
        assert!(across < sheet.size().0 - 2.0 * SIDE, "{across}");
        let footer = head.footer();
        let report = Template::new("Summary");
        let logo = Some(picture(400, 40));
        let parts = [Part::Notes("A note.".into())];
        let title = Title {
            watch: report.name,
            details: Vec::new(),
            test: "Positions Test".into(),
            temperature: None,
        };
        inside(
            &draw(&title, &parts, &[], (&shop, logo), paper, &[]),
            footer,
        );
    }
    // As many lines as the letters allow, the widest one the card takes, and
    // a file changed by hand.
    let foot = |footer: String| {
        let shop = Shop {
            footer,
            ..Shop::default()
        };
        Letterhead::new(&Sheet::new(Paper::Letter, &[]), &shop, None).foot
    };
    // Five as typed; the rest run on, over three.
    assert_eq!(foot("Term.\n".repeat(60)).len(), 8);
    let wide = format!("1\n2\n3\n4\n5\n{}END", "W".repeat(store::FOOTER_MAX - 13));
    assert!(foot(wide).last().unwrap().ends_with("END"), "nothing cut");
    assert_eq!(foot("Watchmakers ".repeat(900)).len(), FOOT_LINES);
}

/// Photos are read only for a report that has them ticked; one that can't
/// be read, or a logo, is named and the report made without it; and a JPEG
/// goes into the file as it is.
#[test]
fn photos_print_when_ticked_and_one_unread_is_named() {
    let dir = take("photos", &SIX[..3], r#"{"stops": ["DU", "DD", "CD"]}"#);
    let watch = full_watch();
    let photos = ["dial.jpg", "back.heic"].map(PathBuf::from);
    let shop = shop();
    let read = |path: &Path, kind: PictureKind| match kind {
        PictureKind::Photo if path.ends_with("dial.jpg") => Ok(Picture {
            size: [4, 3],
            pixels: Pixels::Jpeg(b"a photo as it is".to_vec()),
        }),
        _ => Err("it is damaged".to_string()),
    };
    let made = |report: &Template| {
        let about = About {
            photos: &photos,
            logo: Some("logo.png".into()),
            read: &read,
            ..about(Some(&watch), report, &shop)
        };
        positions_test(&dir, &about).unwrap()
    };
    let has = |r: &Report| r.pdf.windows(16).any(|w| w == b"a photo as it is");
    let said = |r: &Report, t: &str| String::from_utf8_lossy(&r.pdf).contains(t);
    let mut report = Template::new("Summary");
    let plain = made(&report);
    assert_eq!(plain.unread, ["the logo: it is damaged"]);
    assert!(!has(&plain));
    report.watch_photos = true;
    let with = made(&report);
    let unread = ["the logo: it is damaged", "back.heic: it is damaged"];
    assert_eq!(with.unread, unread);
    assert!(has(&with));
    assert!(said(&with, "/Width 4") && said(&with, "/Height 3"));
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The picture on a report's card is the page a take's would be: the same
/// parts for the same ticks, on one page of either paper with a shop.
#[test]
fn the_example_follows_the_reports_ticks_and_the_shop() {
    let mut report = Template::new("Summary");
    let said = |report: &Template, paper| {
        let made = example(report, &shop(), None, paper, PositionNames::Crown);
        assert_eq!(made.size, paper.size());
        let text = |m: &Mark| match m {
            Mark::Text { text, .. } => Some(text.clone()),
            _ => None,
        };
        made.marks.iter().filter_map(text).collect::<Vec<_>>()
    };
    let has = |all: &[String], t: &str| all.iter().any(|l| l.contains(t));
    for paper in [Paper::Letter, Paper::A4] {
        let all = said(&report, paper);
        for t in [
            "Example Watch Repair",
            "Customer: Example",
            "Beat Error (ms)",
            "Vertical minus horizontal, rate",
            "Example note",
            "Page 1 of 1",
        ] {
            assert!(has(&all, t), "{t}: {all:?}");
        }
        assert!(!has(&all, "Notes on this watch"), "{all:?}");
    }
    report.take_pages = TakePages::Everything;
    assert!(has(&said(&report, Paper::A4), "Page 1 of 3"));
    report.take_pages = TakePages::Results;
    assert!(has(&said(&report, Paper::A4), "Page 1 of 2"));
    // The shop's own paper over the region's.
    let a4 = Shop {
        paper: Some(Paper::A4),
        ..shop()
    };
    let made = example(&report, &a4, None, Paper::Letter, PositionNames::Crown);
    assert_eq!(made.size, Paper::A4.size());
    report.tick("Customer", false);
    report.tick("Strap", true);
    report.watch_notes = true;
    (report.table, report.differences, report.take_note) = (false, false, false);
    let all = said(&report, Paper::Letter);
    assert!(has(&all, "Strap: Example") && has(&all, "Notes on this watch"));
    for t in [
        "Customer",
        "Beat Error (ms)",
        "Vertical minus",
        "Example note",
    ] {
        assert!(!has(&all, t), "{t}: {all:?}");
    }
}

/// The report the app starts with is one page with a shop's details on it
/// and something said about the readings, on either paper: its rows close up
/// for it, and stay apart where there is room.
#[test]
fn six_positions_and_a_shop_are_one_page() {
    let mut report = Template::new("Summary");
    report.tick("Job Number", true);
    report.watch_notes = true;
    let mut parts = example::parts(&report, PositionNames::Crown);
    parts.push(Part::AboutReadings(vec!["A line of it.".into(); 2]));
    let title = example::title(&report);
    let none = Shop::default();
    for paper in [Paper::Letter, Paper::A4] {
        let shop = shop();
        let sheet = draw(
            &title,
            &parts,
            &[],
            (&shop, Some(picture(60, 60))),
            paper,
            &[],
        );
        assert_eq!(sheet.pages(), 1, "{paper:?}");
        inside(&sheet, FOOTER + 6.0 + SHOP_FOOT_LINE);
        let rows = |sheet: &Sheet| {
            let page = &texts(sheet)[0];
            let at = |t: &str| page.iter().rfind(|(_, l)| l == t).unwrap().0;
            at("Dial Down") - at("Dial Up")
        };
        let short = draw(&title, &parts[..3], &[], (&none, None), paper, &[]);
        assert!((rows(&short) - ROW).abs() < 0.1, "{paper:?}");
    }
}

#[path = "watch_report/take_page_tests.rs"]
mod take_page_tests;

#[path = "watch_report/list_tests.rs"]
mod list_tests;

#[path = "watch_report/two_tests_tests.rs"]
mod two_tests_tests;

#[path = "watch_report/reserve_page_tests.rs"]
mod reserve_page_tests;

#[path = "watch_report/complication_page_tests.rs"]
mod complication_page_tests;

#[path = "watch_report/everything_page_tests.rs"]
mod everything_page_tests;

#[path = "watch_report/temperature_tests.rs"]
mod temperature_tests;
