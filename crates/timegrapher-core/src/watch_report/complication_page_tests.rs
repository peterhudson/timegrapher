use super::*;
use list_tests::{add, after, edit, pages as all_pages};

/// The stretches of a whole test: On for longer than the Offs, and nearer to
/// the second, so that the Offs' mean isn't what On is set against.
const WHOLE: [(&str, f64, f64); 3] = [
    ("off", 0.0, 60.0),
    ("on", 75.0, 155.0),
    ("off", 160.0, 220.0),
];

/// A Complication Test's take of `stretches` in Dial Up, of a watch that runs
/// down from 290° by 3° a minute and is 20° lower and 6 s/d faster with the
/// complication on. With no `unlock` its beat error is the drop's, and it is
/// 6 s/d slower instead.
fn test(name: &str, stretches: &[(&str, f64, f64)], unlock: bool) -> PathBuf {
    let dir = take(&format!("complication-{name}"), &SIX[..1], "{}");
    std::fs::remove_file(dir.join(crate::library::POSITIONS_TEST_FILE)).unwrap();
    let mut cfg = SynthConfig {
        duration_s: 245.0,
        rate_s_per_day: 0.0,
        beat_error_ms: 0.4,
        ..Default::default()
    };
    if !unlock {
        cfg.sounds[0].gain = 0.0;
    }
    let on_rate = if unlock { 10.0 } else { -2.0 };
    let on = |t: f64| (65.0..157.0).contains(&t);
    let audio = generate(
        &cfg,
        move |t| 290.0 - t / 20.0 - if on(t) { 20.0 } else { 0.0 },
        move |t| if on(t) { on_rate } else { 4.0 },
    );
    crate::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    let mut toml = String::from("bph = 28800\nlift = 52.0\nlift_known = true\n");
    for (of, from, to) in stretches {
        toml += &entry("DU", *from, *to);
        toml += &format!("complication = \"{of}\"\n");
    }
    std::fs::write(dir.join(crate::take::MANIFEST), toml).unwrap();
    dir
}

fn entry(position: &str, from: f64, to: f64) -> String {
    format!(
        "\n[[recording]]\nfile = \"take.wav\"\nposition = \"{position}\"\n\
         start_s = {from:.1}\nend_s = {to:.1}\nsettle_s = 0.0\n"
    )
}

/// The report's pages on the take in `dir`, with pages for takes or not.
fn report(dir: &Path, take_pages: TakePages) -> Vec<Vec<String>> {
    let report = Template {
        take_pages,
        ..Template::new("Standard")
    };
    let shop = Shop::default();
    all_pages(&[dir.to_path_buf()], &about(None, &report, &shop))
}

/// The test's own page, and the same in one line.
fn own(dir: &Path) -> (Vec<String>, String) {
    let mut pages = report(dir, TakePages::Results);
    assert_eq!(pages.len(), 2, "{pages:#?}");
    let page = pages.remove(1);
    let all = page.join(" ");
    (page, all)
}

/// The table's rows, each its stretch and its three figures.
fn rows(page: &[String], n: usize) -> Vec<Vec<String>> {
    let cells = after(page, "Beat Error (ms)", 4 * n);
    cells.chunks(4).map(<[String]>::to_vec).collect()
}

/// The number a cell or a figure begins with.
fn number(text: &str) -> f64 {
    let text = text.replace('−', "-");
    let end = text.find([' ', '°']).unwrap_or(text.len());
    text[..end].parse().unwrap_or_else(|_| panic!("{text}"))
}

fn done(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// What the complication changes is at the head, amplitude first, as the app
/// finds it, and then in words.
#[test]
fn a_complication_test_has_a_page_of_its_own() {
    let dir = test("whole", &WHOLE, true);
    let (page, all) = own(&dir);
    assert!(page[1].starts_with("Complication Test · 15 December 2026"));

    let found = with_session(&dir, PositionNames::Crown, |s| {
        let found = s.report.complication.as_ref().unwrap();
        (found.on_less_off.clone().unwrap(), found.finding())
    });
    let (found, words) = found.unwrap();
    let heads = ["Amplitude", "Rate", "Beat Error"].map(|q| {
        let name = format!("{q}, On less Off");
        let at = page.iter().position(|t| *t == name).expect("a figure");
        (at, page[at + 1].clone(), page[at + 2].clone())
    });
    assert!(heads.is_sorted_by_key(|h| h.0), "{page:?}");
    // The run-down drops out: what is left is what was put in.
    for (head, (is, put)) in heads.iter().zip([
        (found.amplitude_deg.unwrap(), -20.0),
        (found.rate_s_per_day.unwrap(), 6.0),
        (found.beat_error_ms.unwrap(), 0.0),
    ]) {
        assert!((number(&head.1) - is.value).abs() < 0.51, "{head:?}");
        assert!((is.value - put).abs() < 1.0, "{head:?}");
        assert_eq!(head.2.contains('±'), is.se.is_some(), "{head:?}");
    }
    assert!(heads[0].1.starts_with('−') && heads[0].1.ends_with('°'));
    assert!(heads[1].1.starts_with('+'), "{heads:?}");
    assert!(heads[0].2.starts_with("± "), "{heads:?}");
    assert!(all.contains(&crate::figure_text::figure_minus(&words)));
    assert!(all.contains("lower with the complication on"), "{all}");
    assert!(all.contains("On less Off is the On stretch less"), "{all}");
    let said = "Measured in Dial Up with the complication off, on, then off again.";
    assert!(all.contains(said), "{all}");
    assert!(all.contains(UNCORRECTED), "{all}");
    assert!(!all.contains("from the drop") && !all.contains("average"));

    let alone = report(&dir, TakePages::None);
    assert_eq!(alone.len(), 1, "no page where the report asks for none");
    let first = alone[0].join(" ");
    assert!(first.contains(&crate::figure_text::figure_minus(&words)));
    done(&dir);
}

/// Under that are both charts with each stretch named over them, and each
/// stretch's own figures.
#[test]
fn each_stretch_is_named_over_the_charts_and_has_its_row() {
    let dir = test("rows", &WHOLE, true);
    let (page, _) = own(&dir);
    for chart in ["Rate over the take", "Amplitude over the take"] {
        assert_eq!(after(&page, chart, 3), ["Off", "On", "Off"]);
    }
    let rows = rows(&page, 3);
    assert_eq!(after(&page, "Stretch", 1), ["Amplitude (°)"]);
    let names: Vec<&str> = rows.iter().map(|r| &r[0][..]).collect();
    assert_eq!(names, ["Off", "On", "Off"]);
    // At each stretch's middle.
    for (row, [amplitude, rate]) in rows
        .iter()
        .zip([[288.5, 4.0], [264.25, 10.0], [280.5, 4.0]])
    {
        assert!((number(&row[1]) - amplitude).abs() < 1.1, "{row:?}");
        assert!((number(&row[2]) - rate).abs() < 0.5, "{row:?}");
        assert!(row[1].contains('±'), "{row:?}");
    }
    assert!(rows[0][2].starts_with('+'), "{rows:?}");
    done(&dir);
}

/// A test stopped after On has its two rows, no change, and why; one of which
/// nothing was heard has no page.
#[test]
fn a_test_stopped_early_has_what_it_measured() {
    let dir = test("part", &WHOLE[..2], true);
    let (page, all) = own(&dir);
    assert_eq!(after(&page, "Amplitude, On less Off", 1), [NONE]);
    let names: Vec<_> = rows(&page, 2).into_iter().map(|r| r[0].clone()).collect();
    assert_eq!(names, ["Off", "On"]);
    assert!(
        all.contains("no On less Off, which needs the complication off, on"),
        "{all}"
    );
    assert!(all.contains("Measured in Dial Up."), "{all}");
    assert!(!all.contains("is the On stretch less"), "{all}");

    let mut audio = crate::audio::load(&dir.join("take.wav")).unwrap();
    audio.samples.fill(0.0);
    crate::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    let pages = report(&dir, TakePages::Results);
    assert_eq!(pages.len(), 1, "{pages:#?}");
    done(&dir);
}

/// A stretch with nothing to read is named on the first page, with its time
/// and the reason, as the results only say that one was left out.
#[test]
fn a_stretch_left_out_is_said_with_why() {
    let mut stretches = WHOLE;
    stretches[2] = ("off", 300.0, 360.0);
    let dir = test("left-out", &stretches, true);
    let pages = report(&dir, TakePages::Results);
    let first = pages[0].join(" ");
    assert!(first.contains("as a stretch was left out"), "{first}");
    let why = with_session(&dir, PositionNames::Crown, |s| s.left_out[0].why.clone());
    let line = format!("Dial Up (DU), 300–360 s: {}", why.unwrap());
    assert!(first.contains(&line), "{line}: {first}");
    assert_eq!(rows(&pages[1], 2).len(), 2);
    done(&dir);
}

/// Beat errors from the drop are said to be; a correction for the clock is
/// said as elsewhere; and a position added by hand beside the test isn't on
/// its page, nor in its temperature.
#[test]
fn what_the_stretches_were_read_with_is_said() {
    let dir = test("drop", &WHOLE, false);
    add(&dir, "card_ppm_fast = 100.0");
    edit(&dir, |t| format!("{t}{}", entry("DD", 222.0, 245.0)));
    let log: String = (0..25)
        .map(|i| {
            let c = if i < 22 { 21.0 } else { 30.0 };
            format!("{}.00,{c:.2}\n", i * 10)
        })
        .collect();
    let log = format!("take_s,temperature_c\n{log}");
    std::fs::write(dir.join("temperature.csv"), log).unwrap();
    let first = report(&dir, TakePages::None)[0].join(" ");
    let (page, all) = own(&dir);
    for said in [&first, &all] {
        // Too short for a rate's ±; and with a true minus.
        assert!(
            said.contains("rate −6.") || said.contains("rate −5."),
            "{said}"
        );
    }
    assert!(all.contains("Each stretch's beat error is from the drop."));
    assert!(all.contains("The rate is corrected by"), "{all}");
    assert!(!all.contains(UNCORRECTED), "{all}");
    assert!(!all.contains("Dial Down"), "{all}");
    assert!(page[2].ends_with(" · 21.0 °C"), "{page:?}");
    assert_eq!(after(&page, "Rate over the take", 3), ["Off", "On", "Off"]);
    done(&dir);
}

/// Stretches a hand has put in two positions are named by them.
#[test]
fn stretches_in_two_positions_are_named_by_them() {
    let dir = test("two", &WHOLE[..2], true);
    edit(&dir, |t| {
        let (first, on) = t.rsplit_once("\"DU\"").unwrap();
        format!("{first}\"DD\"{on}")
    });
    let (page, all) = own(&dir);
    let names: Vec<_> = rows(&page, 2).into_iter().map(|r| r[0].clone()).collect();
    assert_eq!(names, ["Dial Up, Off", "Dial Down, On"]);
    assert!(!all.contains("Measured in"), "{all}");
    done(&dir);
}

/// A co-axial's amplitudes are said to be estimates on the first page, as
/// On less Off is given there too, and on the test's own.
#[test]
fn a_coaxials_amplitudes_are_said_to_be_estimates() {
    let dir = test("coaxial", &WHOLE[..2], true);
    add(&dir, "calibre = \"Omega 8500\"");
    let first = report(&dir, TakePages::None)[0].join(" ");
    let says = crate::measure::COAXIAL_ESTIMATE_LONG;
    assert!(first.contains(says), "{first}");
    let (_, all) = own(&dir);
    assert!(all.contains(says), "{all}");
    done(&dir);
}

/// With the unlock heard in On and the second Off alone, every row's beat
/// error is the drop's, as On less Off's is and as the page says.
#[test]
fn the_rows_beat_errors_are_all_from_one_source() {
    let dir = test("one-source", &WHOLE, true);
    let quiet = test("one-source-quiet", &WHOLE, false);
    let mut audio = crate::audio::load(&dir.join("take.wav")).unwrap();
    let first = crate::audio::load(&quiet.join("take.wav")).unwrap();
    let to = 65 * audio.sample_rate as usize;
    audio.samples[..to].copy_from_slice(&first.samples[..to]);
    crate::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    let (page, all) = own(&dir);
    assert!(all.contains("Each stretch's beat error is from the drop."));
    // The drop's has no ±; the unlock's would have one.
    for row in rows(&page, 3) {
        assert!(row[3] != NONE && !row[3].contains('±'), "{row:?}");
    }
    // A losing rate has a true minus in the table too.
    let losing = rows(&own(&quiet).0, 3);
    assert_eq!(losing[1][2], "−2.0", "{losing:?}");
    done(&dir);
    done(&quiet);
}

/// The positions have the names picked in Settings, on both pages.
#[test]
fn its_positions_have_the_names_picked() {
    let mut stretches = WHOLE;
    stretches[2] = ("off", 300.0, 360.0);
    let dir = test("names", &stretches, true);
    let pages = |n: usize| {
        edit(&dir, |t| t.replacen("\"DU\"", "\"CD\"", n));
        let report = Template {
            take_pages: TakePages::Results,
            ..Template::new("Standard")
        };
        let shop = Shop::default();
        let mut about = about(None, &report, &shop);
        about.names = PositionNames::HourDown;
        all_pages(std::slice::from_ref(&dir), &about)
    };
    // The first Off alone in another position, then all three.
    let two = pages(1);
    let names: Vec<_> = (rows(&two[1], 2).into_iter().map(|r| r[0].clone())).collect();
    assert_eq!(names, ["3 Down, Off", "Dial Up, On"]);
    let one: Vec<_> = pages(2).iter().map(|p| p.join(" ")).collect();
    assert!(one[0].contains("3 Down, 300–360 s: "), "{}", one[0]);
    assert!(one[1].contains("Measured in 3 Down with"), "{}", one[1]);
    done(&dir);
}
