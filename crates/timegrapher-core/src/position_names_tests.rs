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
        ["DU", "DD", "3D", "12D", "9D", "6D", "7:30D", "10:30D", "1:30D", "4:30D"]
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

/// The label is the words with the short name; Crown keeps today's.
#[test]
fn a_label_is_its_words_and_short_name() {
    assert_eq!(P::H3.label_in(HourDown), "9 Down (9D)");
    assert_eq!(P::H1h30.label_in(HourDown), "7:30 Down (7:30D)");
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
    assert_eq!(
        P::H1h30.also_in(Crown).as_deref(),
        Some("Also: 7:30 Down, 7:30D")
    );
    assert_eq!(P::CH.also_in(Crown).as_deref(), Some("Also: CH"));
    assert_eq!(P::CB.also_in(HourUp).as_deref(), Some("Also: DD"));
    assert_eq!(
        P::H3.also_in(Crown).as_deref(),
        Some("Also: 3 Up, 9 Down, Pendant Up, 9D, PU")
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
    assert_eq!(P::parse("1d"), None);
    assert_eq!(P::parse("2up"), None);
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
    use crate::text_report::{positions_of, Header};
    let report = |names| {
        let header = Header {
            names,
            ..Default::default()
        };
        positions_of(&header, &six(), None, &P::ALL, &[])
    };
    let down = report(HourDown);
    assert!(down.contains("9 Down (9D)"), "{down}");
    assert!(
        down.contains("0.70 ms in 6 Down (6D)"),
        "the largest beat error: {down}"
    );
    assert!(!down.contains("Crown Up"), "{down}");
    let crown = report(Crown);
    assert!(crown.contains("Crown Up (CU, 3H)"), "{crown}");
    assert!(!crown.contains("9D"), "{crown}");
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
    assert_eq!(lane.name, "9 Down (9D)");
    assert!(lane.hover.starts_with("9 Down (9D) "), "{}", lane.hover);
    assert_eq!(up(&shown.beat_error).name, "9 Down (9D)");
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
        measurement: crate::session::measure(&log, None, 0.0, log.duration_s),
        cycles: Vec::new(),
        shape: None,
        reference: None,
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
        "15 s measured after settling in 7:30 Down (7:30D) (w_1H30.wav)"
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
        "3 Down (3D), read from the drop, is left out of the average."
    );
    assert_eq!(
        HourDown.rename("Crown Down (9H) and 1:30 Up (1H30)"),
        "3 Down (3D) and 7:30 Down (7:30D)"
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
    assert!(down.ends_with("in 6 Down (6D)."), "{down}");
    let crown = ix.beat_error_max_sentence(Crown).unwrap();
    assert!(crown.contains("Crown Right (CR, 12H)"), "{crown}");
}
