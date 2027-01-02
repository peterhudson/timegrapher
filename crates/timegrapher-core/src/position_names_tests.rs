use super::*;
use Position as P;
use PositionNames::{Crown, HourDown, HourUp, Pendant};

/// Each convention names the ten positions as #1994's table does, short
/// and in words.
#[test]
fn each_convention_names_the_ten_as_the_issue_does() {
    let short = |n: PositionNames| P::TEN.map(|p| p.short_in(n));
    assert_eq!(
        short(Crown),
        ["DU", "DD", "CD", "CL", "CU", "CR", "1H30", "4H30", "7H30", "10H30"]
    );
    assert_eq!(
        short(HourUp),
        ["CH", "CB", "9H", "6H", "3H", "12H", "1H30", "4H30", "7H30", "10H30"]
    );
    assert_eq!(
        short(HourDown),
        [
            "DU",
            "DD",
            "3 Down",
            "12 Down",
            "9 Down",
            "6 Down",
            "7:30 Down",
            "10:30 Down",
            "1:30 Down",
            "4:30 Down"
        ]
    );
    assert_eq!(
        short(Pendant),
        ["DU", "DD", "PD", "PL", "PU", "PR", "1H30", "4H30", "7H30", "10H30"]
    );
    let words = |n: PositionNames| P::TEN.map(|p| p.words_in(n));
    assert_eq!(words(Crown)[4], "Crown Up");
    assert_eq!(words(HourUp)[4], "3 Up");
    assert_eq!(words(HourUp)[6], "1:30 Up");
    assert_eq!(words(HourUp)[0], "Dial Up");
    assert_eq!(
        words(HourDown),
        [
            "Dial Up",
            "Dial Down",
            "3 Down",
            "12 Down",
            "9 Down",
            "6 Down",
            "7:30 Down",
            "10:30 Down",
            "1:30 Down",
            "4:30 Down"
        ]
    );
    assert_eq!(
        words(Pendant)[2..6],
        [
            "Pendant Down",
            "Pendant Left",
            "Pendant Up",
            "Pendant Right"
        ]
    );
    assert_eq!(words(Pendant)[6], "1:30 Up");
}

/// Hour Down has no H anywhere (Peter's ruling on #1994).
#[test]
fn hour_down_has_no_h() {
    for p in P::TEN {
        assert!(!p.short_in(HourDown).contains('H'), "{p:?}");
        assert!(!p.label_in(HourDown).contains('H'), "{p:?}");
    }
}

/// No name shown in any choice is an hour code with a D ("3D", "7:30D"),
/// which reads as the 3D model: Hour Down's are in words, "3 Down",
/// short or long, for the positions and every dial stop (Peter, 11 Dec
/// 2026, #3137). The codes are still taken as typed input.
#[test]
fn no_name_shown_is_a_d_code() {
    let has_d_code = |s: &str| {
        s.as_bytes()
            .windows(2)
            .any(|w| w[0].is_ascii_digit() && w[1] == b'D')
    };
    for p in P::TEN {
        for n in PositionNames::ALL {
            let mut shown = vec![p.short_in(n), p.words_in(n), p.label_in(n)];
            shown.extend([p.poise_label_in(n), p.tag_in(n)]);
            shown.extend(p.also_in(n));
            for s in shown {
                assert!(!has_d_code(&s), "{p:?} in {n:?}: {s}");
            }
        }
    }
    for h in 0..24 {
        let deg = h as f64 * 15.0;
        assert!(!has_d_code(&hour_at_top_in(deg, HourDown)), "{deg}");
        assert!(!has_d_code(&hour_short_in(deg, HourDown)), "{deg}");
    }
    assert_eq!(P::H6.short_in(HourDown), "12 Down");
    assert_eq!(P::parse("12D"), Some(P::H6));
    assert_eq!(P::H6.label_as_typed("12D"), "12 Down");
}

/// A strip stretch too narrow for its name is tagged with the hour alone
/// in Hour Down upright, and with the short name everywhere else (Hugh
/// 197 on #3254).
#[test]
fn a_narrow_stretch_is_tagged_by_the_hour_alone_in_hour_down() {
    assert_eq!(P::H3.tag_in(HourDown), "9");
    assert_eq!(P::H6.tag_in(HourDown), "12");
    assert_eq!(P::H1h30.tag_in(HourDown), "7:30");
    assert_eq!(P::CH.tag_in(HourDown), "DU");
    assert_eq!(P::CB.tag_in(HourDown), "DD");
    for p in P::TEN {
        for n in [Crown, HourUp, Pendant] {
            assert_eq!(p.tag_in(n), p.short_in(n), "{p:?} in {n:?}");
        }
    }
    // The Dynamic Poise axis's hours, the same form (Hugh 197 on #3254).
    assert_eq!(hour_tag_in(0.0, HourDown), "6");
    assert_eq!(hour_tag_in(45.0, HourDown), "7:30");
    assert_eq!(hour_tag_in(90.0, Crown), "3H");
}

/// The label is the words with the short name, or the words alone where
/// they are the short name (Hour Down); Crown keeps today's.
#[test]
fn a_label_is_its_words_and_short_name() {
    assert_eq!(P::H3.label_in(HourDown), "9 Down");
    assert_eq!(P::H1h30.label_in(HourDown), "7:30 Down");
    assert_eq!(P::H3.label_in(HourUp), "3 Up (3H)");
    assert_eq!(P::CH.label_in(HourUp), "Dial Up (CH)");
    assert_eq!(P::H3.label_in(Pendant), "Pendant Up (PU)");
    for p in P::TEN {
        assert_eq!(p.label_in(Crown), p.display_label(), "{p:?}");
    }
}

/// A hover gives the other names once each, never the ones shown.
#[test]
fn the_other_names_are_each_given_once() {
    assert_eq!(
        P::H3.also_in(HourDown).as_deref(),
        Some("Also: Crown Up, 3 Up, Pendant Up, CU, 3H, PU")
    );
    assert_eq!(P::H1h30.also_in(Crown).as_deref(), Some("Also: 7:30 Down"));
    assert_eq!(P::CH.also_in(Crown).as_deref(), Some("Also: CH"));
    assert_eq!(P::CB.also_in(HourUp).as_deref(), Some("Also: DD"));
    assert_eq!(
        P::H3.also_in(Crown).as_deref(),
        Some("Also: 3 Up, 9 Down, Pendant Up, PU")
    );
}

/// No name a hover gives is one its label already shows (Hugh on #1994).
#[test]
fn a_hover_repeats_no_name_its_label_shows() {
    for n in PositionNames::ALL {
        for p in P::TEN {
            let Some(also) = p.also_in(n) else { continue };
            let names = also.trim_start_matches("Also: ").split(", ");
            for name in names {
                for label in p.labels_in(n) {
                    assert!(!holds(&label, name), "{n:?} {p:?}: {name} in {label}");
                }
            }
        }
    }
}

/// The parser takes every name each convention shows, short and in
/// words, so a name read off the screen can be typed back.
#[test]
fn the_parser_takes_every_name_shown() {
    for n in PositionNames::ALL {
        for p in P::TEN {
            assert_eq!(P::parse(&p.short_in(n)), Some(p), "{n:?} {p:?}");
            assert_eq!(P::parse(&p.words_in(n)), Some(p), "{n:?} {p:?}");
        }
    }
    assert_eq!(P::parse("9 down"), Some(P::H3));
    assert_eq!(P::parse("7:30d"), Some(P::H1h30));
    assert_eq!(P::parse("12D"), Some(P::H6));
    assert_eq!(P::parse("3 up"), Some(P::H3));
    // An hour no position has at the top is none (#3284).
    assert_eq!(P::parse("1d"), None);
    assert_eq!(P::parse("2up"), None);
    assert_eq!(P::parse("1:10d"), None);
    assert_eq!(P::parse("2:20up"), None);
}

/// A choice reads back from its flag or its title.
#[test]
fn a_choice_reads_from_its_flag_or_title() {
    for n in PositionNames::ALL {
        assert_eq!(PositionNames::parse(n.flag()), Some(n));
        assert_eq!(PositionNames::parse(n.title()), Some(n));
    }
    assert_eq!(PositionNames::parse("hour_down"), Some(HourDown));
    assert_eq!(PositionNames::parse("witschi"), None);
    assert_eq!(PositionNames::default(), Crown);
}

/// Six positions' figures, one each, for a report or a line.
fn six() -> Vec<crate::session::SourcedFigures> {
    P::ALL
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            (
                p,
                Some(i as f64),
                Some(280.0),
                Some(0.2 + 0.1 * i as f64),
                Some(crate::session::BeatErrorSource::Unlock),
                crate::session::FigureSes::NONE,
            )
        })
        .collect()
}

/// The text report names its rows, its largest beat error and its notes
/// in the names its header gives; Crown as before.
#[test]
fn the_text_report_names_positions_as_chosen() {
    use crate::text_report::{positions_listed, Header};
    let report = |names| {
        let header = Header {
            names,
            ..Default::default()
        };
        positions_listed(&header, &six(), None, (&P::ALL, &P::ALL), &[])
    };
    let down = report(HourDown);
    assert!(down.contains("9 Down"), "{down}");
    assert!(
        down.contains("0.70 ms in 6 Down"),
        "the largest beat error: {down}"
    );
    assert!(!down.contains("Crown Up"), "{down}");
    let crown = report(Crown);
    assert!(crown.contains("Crown Up (CU, 3H)"), "{crown}");
    assert!(!crown.contains("9 Down"), "{crown}");
}

/// A lane named in a choice keeps its stable code to be matched by, and
/// its name and hover give the choice's label.
#[test]
fn a_lane_keeps_its_code_and_shows_the_names_chosen() {
    let ix = crate::session::sourced_indices(Some(0.0), &six());
    let lines = crate::position_line::state_lines(&[ix]);
    let shown = lines[0].named_in(HourDown);
    let up = |l: &crate::position_line::PositionLine| {
        l.lanes
            .iter()
            .find(|l| l.position == "CU")
            .cloned()
            .unwrap()
    };
    let lane = up(&shown.rate);
    assert_eq!(lane.name, "9 Down");
    assert!(lane.hover.starts_with("9 Down "), "{}", lane.hover);
    assert_eq!(up(&shown.beat_error).name, "9 Down");
    assert_eq!(lines[0].named_in(Crown), lines[0]);
}

/// A finding names its recording's position in the names chosen; Crown's
/// as before (Max on #1994).
#[test]
fn a_finding_names_its_position_as_chosen() {
    use crate::session::{Finding, Reading};
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let reading = Reading {
        label: "w_1H30.wav".into(),
        position: P::H1h30,
        wind_h: None,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: 28_800,
        bph_set: None,
        bph_set_from: None,
        run: None,
        complication: None,
        measurement: crate::session::measure(&log, None, 0.0, log.duration_s),
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    };
    let f = Finding {
        code: "measurement_short",
        recording: Some(0),
        title: "15 s measured".into(),
        evidence: "15 s measured after settling in 1:30 Up (1H30) (w_1H30.wav)".into(),
    };
    let down = f.named_in(std::slice::from_ref(&reading), HourDown);
    assert_eq!(
        down.evidence,
        "15 s measured after settling in 7:30 Down (w_1H30.wav)"
    );
    assert_eq!(down.title, f.title);
    assert_eq!(f.named_in(&[reading], Crown).evidence, f.evidence);
}

/// A line core wrote in Crown's labels reads in the names chosen; a
/// Dynamic Poise line's labels too; Crown's as it is (Vernon on #1994).
#[test]
fn a_line_under_a_table_is_renamed_as_chosen() {
    let note = "Crown Down (CD, 9H), read from the drop, is left out of the average.";
    assert_eq!(
        HourDown.rename(note),
        "3 Down, read from the drop, is left out of the average."
    );
    assert_eq!(
        HourDown.rename("Crown Down (9H) and 1:30 Up (1H30)"),
        "3 Down and 7:30 Down"
    );
    assert_eq!(
        Pendant.rename(note),
        "Pendant Down (PD), read from the drop, is left out of the average."
    );
    assert_eq!(Crown.rename(note), note);
    for n in PositionNames::ALL {
        for p in P::TEN {
            let line = format!("{} and {}.", p.display_label(), p.label());
            let shown = p.label_in(n);
            let want = format!("{shown} and {shown}.");
            if n != Crown {
                assert_eq!(n.rename(&line), want, "{n:?} {p:?}");
            }
        }
    }
}

/// The largest beat error's sentence names its position as chosen.
#[test]
fn the_largest_beat_error_sentence_names_its_position_as_chosen() {
    let ix = crate::session::sourced_indices(Some(0.0), &six());
    let down = ix.beat_error_max_sentence(HourDown).unwrap();
    assert!(down.ends_with("in 6 Down."), "{down}");
    let crown = ix.beat_error_max_sentence(Crown).unwrap();
    assert!(crown.contains("Crown Right (CR, 12H)"), "{crown}");
}

/// Whether `s` holds an hour code's H: a digit then H, or H then a digit
/// ("3H", "7H30"), read apart from the code that writes or renames them.
fn has_h_code(s: &str) -> bool {
    s.as_bytes()
        .windows(2)
        .any(|w| (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit()))
}

/// Each hour at the top a Dynamic Poise line can name, on the half hour,
/// is Witschi's code in Crown, Hour Up and Pendant, and in Hour Down the
/// hour at the bottom with no H (#2940). At each of the eight stops it is
/// the same stop's own Hour Down name (Norm on #2940: the same stop).
#[test]
fn an_hour_at_the_top_is_named_as_chosen() {
    for half in 0..24 {
        let deg = half as f64 * 15.0;
        let code = crate::session::HOUR_CODES[half];
        for n in [Crown, HourUp, Pendant] {
            assert_eq!(hour_short_in(deg, n), code);
            assert_eq!(hour_at_top_in(deg, n), format!("{code} at the top"));
        }
        let (short, at) = (hour_short_in(deg, HourDown), hour_at_top_in(deg, HourDown));
        assert!(!has_h_code(&short) && !short.contains('H'), "{short}");
        assert!(!at.contains('H') && !at.contains("at the"), "{at}");
        assert_eq!(at, short);
    }
    for p in Position::UPRIGHT {
        let deg = p.top_deg().unwrap();
        assert_eq!(hour_short_in(deg, HourDown), p.short_in(HourDown), "{p:?}");
        assert_eq!(hour_at_top_in(deg, HourDown), p.label_in(HourDown), "{p:?}");
        assert_eq!(hour_short_in(deg, HourUp), p.short_in(HourUp), "{p:?}");
    }
    assert_eq!(hour_at_top_in(15.0, HourDown), "6:30 Down");
    assert_eq!(
        hour_short_in(359.0, HourDown),
        "6 Down",
        "rounds to 12H, as hour_code"
    );
    assert_eq!(hour_at_top_in(135.0, HourDown), "10:30 Down");
}

/// A four-stop fit with a clear wave and a named heavy spot: the fit's own
/// words, on rates that lie on a once-round wave (poise_tests'
/// `four_positions_give_the_closed_form_and_its_se`).
fn clear_fit(amplitude_deg: f64) -> crate::poise::PoiseFit {
    let pts: Vec<crate::poise::Point> = [
        (-282.1, 0.0),
        (98.05, 90.0),
        (486.0, 180.0),
        (105.85, 270.0),
    ]
    .iter()
    .map(|&(r, a)| crate::poise::Point {
        angle_deg: a,
        rate_s_per_day: r,
        rate_se: Some(2.0),
        amplitude_deg: Some(amplitude_deg),
        amplitude_se: Some(1.0),
    })
    .collect();
    crate::poise::fit(&pts, None).unwrap()
}

/// A fit whose stop at 7H30 has a ± that reaches the band, so its heavy
/// spot is withheld with "At 7H30 the amplitude is …" (Norm 150 on #1994).
fn band_fit() -> crate::poise::PoiseFit {
    let pts: Vec<crate::poise::Point> = [
        (0.0, 280.0, 1.0),
        (90.0, 285.0, 1.0),
        (225.0, 174.0, 23.5),
        (270.0, 278.0, 1.0),
    ]
    .iter()
    .map(|&(a, am, ams)| crate::poise::Point {
        angle_deg: a,
        rate_s_per_day: 20.0 * f64::to_radians(a).cos(),
        rate_se: Some(0.8),
        amplitude_deg: Some(am),
        amplitude_se: Some(ams),
    })
    .collect();
    crate::poise::fit(&pts, None).unwrap()
}

/// In Hour Down the fit's words name each hour by the hour at the bottom,
/// as Hugh ruled on #2940, word for word.
#[test]
fn the_fits_words_name_hours_as_hour_down_does() {
    let f = clear_fit(180.0);
    assert_eq!(
        HourDown.poise_text(&f.text),
        "Once-round wave over 4 upright positions: 384.1 ± 1.5 s/d each way, \
         fastest at 1 ± 1° (nearest 12 Down). Twice-round terms: cos 2α 0.0 ± \
         1.0 s/d. Amplitude 180°. Heavy spot hangs lowest in 12 Down (1 ± 1°). The \
         heavy spot is from the fit at each position's own amplitude, so it rests on the lift \
         angle."
    );
    assert_eq!(
        HourDown.poise_text(&f.short_text),
        "Once-round wave: 384.1 ± 1.5 s/d each way, fastest near 12 Down · at 180°"
    );
    assert_eq!(
        HourDown.poise_text(&f.wave_line()),
        "At 180°: 384.1 ± 1.5 s/d each way, fastest near 12 Down"
    );
    let above = clear_fit(260.0);
    let (name, value) = above.heavy_spot_row();
    assert_eq!(
        (name.as_str(), HourDown.poise_text(&value).as_str()),
        ("Heavy spot", "6 Down, 181 ± 1°")
    );
    assert_eq!(
        HourDown.poise_text(&band_fit().heavy_spot_line()),
        "At 1:30 Down the amplitude is 174 ± 24°, so it may be near 219.5°, where \
         poise barely moves the rate. Heavy spot not stated."
    );
    assert_eq!(
        HourDown.poise_text("Fastest 12H"),
        "Fastest 6 Down",
        "the picture's fastest name"
    );
    assert_eq!(
        HourDown.poise_text(
            "Still needed: 0.5 to 1.5 times the trial, 40 ± 10° clockwise from the trial's \
             place, seen from the back. That place hangs lowest with 4H30 at the top."
        ),
        "Still needed: 0.5 to 1.5 times the trial, 40 ± 10° clockwise from the trial's \
         place, seen from the back. That place hangs lowest in 10:30 Down.",
        "a trial correction's place"
    );
}

/// The place on the dial an hour's name gives, whole degrees clockwise
/// from 12, read from the name alone: "1H30 at the top" and "1:30 Down"
/// are both 45.
fn named_deg(name: &str) -> u32 {
    let hour = name.split(' ').next().unwrap();
    let mut parts = hour.split([':', 'H']);
    let h: u32 = parts.next().unwrap().parse().expect(name);
    (h % 12) * 30 + if parts.next() == Some("30") { 15 } else { 0 }
}

/// The degrees printed beside an hour are that hour's, at each of the 24
/// half hours and in each of the four names, in every line of a fit that
/// prints them (#4515): a watchmaker who follows either comes to the same
/// place.
#[test]
fn the_degrees_are_those_of_the_hour_beside_them() {
    let mut f = clear_fit(180.0);
    for half in 0..24 {
        let deg = f64::from(half) * 15.0;
        f.wave.peak_deg.value = deg;
        f.heavy_spot.as_mut().unwrap().peak_deg.value = deg;
        for n in PositionNames::ALL {
            let hour = hour_at_top_in(deg, n);
            let d = named_deg(&hour);
            let (with, said) = (if n == HourDown { "in" } else { "with" }, |t: &str| {
                n.poise_text(t)
            });
            let words = said(&f.sentence());
            let fastest = format!("fastest at {d} ± 1° (nearest {hour}).");
            assert!(words.contains(&fastest), "{fastest}: {words}");
            let heavy = format!("Heavy spot hangs lowest {with} {hour} ({d} ± 1°).");
            assert!(words.contains(&heavy), "{heavy}: {words}");
            assert_eq!(said(&f.heavy_spot_line()), heavy);
            assert_eq!(said(&f.heavy_spot_row().1), format!("{hour}, {d} ± 1°"));
        }
    }
}

/// In Hour Down 12 Down is 0°, never 360°, from a bearing just under 180°
/// too, and a figure with no ± turns as well (#4515).
#[test]
fn twelve_down_is_0_degrees() {
    let mut f = clear_fit(180.0);
    for (deg, shown) in [
        (179.4, 359),
        (179.6, 0),
        (180.0, 0),
        (180.4, 0),
        (359.6, 180),
    ] {
        f.heavy_spot.as_mut().unwrap().peak_deg.value = deg;
        let row = HourDown.poise_text(&f.heavy_spot_row().1);
        assert!(
            row.ends_with(&format!(" Down, {shown} ± 1°")),
            "{deg}: {row}"
        );
    }
    f.heavy_spot.as_mut().unwrap().peak_deg = crate::poise::Term {
        value: 225.0,
        se: None,
        no_pm: None,
    };
    assert_eq!(
        HourDown.poise_text(&f.heavy_spot_line()),
        "Heavy spot hangs lowest in 1:30 Down (45°)."
    );
}

/// Only the bearing turns: an amplitude beside an hour, and a trial's
/// places on the balance, stay as they are (#4515).
#[test]
fn other_degrees_stay_as_they_are_in_hour_down() {
    assert_eq!(
        HourDown.poise_text(
            "Fastest near 6H at the top · at 180°. That place hangs lowest with 4H30 at the \
             top. On the screws at 90° and 135°: 2 and 3 times the trial."
        ),
        "Fastest near 12 Down · at 180°. That place hangs lowest in 10:30 Down. On the screws \
         at 90° and 135°: 2 and 3 times the trial."
    );
}

/// Every Dynamic Poise line core writes holds no H code in Hour Down, and
/// is as it was in the other three choices (Hugh's tests on #2940).
#[test]
fn no_poise_line_has_an_h_in_hour_down() {
    let fits = [clear_fit(180.0), clear_fit(260.0), band_fit()];
    let mut lines: Vec<String> = Vec::new();
    for f in &fits {
        lines.extend([
            f.text.clone(),
            f.short_text.clone(),
            f.heavy_text.clone(),
            f.sentence_beside_note(),
            f.wave_line(),
            f.heavy_spot_row().1,
        ]);
    }
    lines.extend((0..24).map(|h| crate::poise_picture::fastest_name(h as f64 * 15.0)));
    assert!(
        lines.iter().any(|l| has_h_code(l)),
        "the lines do name hours"
    );
    for l in &lines {
        let down = HourDown.poise_text(l);
        assert!(!has_h_code(&down), "{down}");
        assert!(!down.contains("at the top"), "{down}");
        for n in [Crown, HourUp, Pendant] {
            assert_eq!(&n.poise_text(l), l);
        }
    }
}

/// Only a whole hour code is renamed: not the "2H" in "12H", nor letters
/// and figures that are not an hour, nor "at the top" without a code.
#[test]
fn only_a_whole_hour_code_is_renamed() {
    let text = "12H, 12H30 and 2H; not 13H, 0H, 3HZ, A3H, 24 h, H30 or CH. The hour at the top.";
    assert_eq!(
        HourDown.poise_text(text),
        "6 Down, 6:30 Down and 8 Down; not 13H, 0H, 3HZ, A3H, 24 h, H30 or CH. The hour at the top."
    );
}

/// A line that answers a typed position names it in the names it was
/// typed in (stand vocabulary, section 4): `stand move 6D` says "6 Down",
/// never Witschi's 12H; a name in no convention keeps the Crown
/// label.
#[test]
fn a_position_is_labelled_as_it_was_typed() {
    let p = Position::H12;
    assert_eq!(p.label_as_typed("6D"), "6 Down");
    assert_eq!(p.label_as_typed("6 down"), "6 Down");
    assert_eq!(p.label_as_typed("12h"), p.label_in(HourUp));
    assert_eq!(p.label_as_typed("PR"), p.label_in(Pendant));
    assert_eq!(p.label_as_typed("cr"), "Crown Right (CR, 12H)");
    assert_eq!(p.label_as_typed("crown right"), "Crown Right (CR, 12H)");
    assert_eq!(Position::H1h30.label_as_typed("7:30D"), "7:30 Down");
    assert_eq!(
        Position::CH.label_as_typed("DU"),
        Position::CH.display_label()
    );
    assert_eq!(p.label_as_typed("something else"), p.display_label());
}

/// A whole-sphere test's leaning position follows the names chosen: the
/// hour on top in Hour Up, the hour at the bottom in the other three
/// (#3064). Angles a user named keep that name.
#[test]
fn a_leaning_position_follows_the_names_chosen() {
    use crate::stop::Stop;
    let typed = |name: &str| {
        let stop = Stop::Typed {
            name: name.into(),
            tilt_deg: 26.9,
            rotation_deg: 125.0,
        };
        stop.key().unwrap()
    };
    let p = typed("1:30 Down, dial 22° up");
    for (names, said) in [
        (Crown, "1:30 Down, dial 22° up"),
        (HourUp, "7:30 Up, dial 22° up"),
        (HourDown, "1:30 Down, dial 22° up"),
        (Pendant, "1:30 Down, dial 22° up"),
    ] {
        assert_eq!(p.words_in(names), said);
        assert_eq!(p.short_in(names), said);
        assert_eq!(p.label_in(names), said);
    }
    let named = typed("Wrist Out");
    assert!(PositionNames::ALL
        .iter()
        .all(|&n| named.label_in(n) == "Wrist Out"));
}
