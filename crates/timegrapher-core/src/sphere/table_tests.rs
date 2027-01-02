use super::*;
use crate::position_names::PositionNames;
use crate::session::BeatErrorSource;
use crate::sphere::figures::Reading;
use crate::stop::Stop;

/// A visit to `stop` at `at_s` that read `rate`, and an amplitude.
fn visit(stop: &Stop, at_s: f64, rate: Option<f64>, amplitude: Option<f64>) -> Visit {
    let beat_error = rate.map(|_| 0.2);
    let source = rate.map(|_| BeatErrorSource::Unlock);
    let ses = FigureSes {
        rate: rate.map(|_| 0.3),
        amplitude: amplitude.map(|_| 3.0),
        beat_error: rate.map(|_| 0.02),
    };
    let key = stop.key().unwrap();
    Visit {
        figures: (key, rate, amplitude, beat_error, source, ses),
        at_s,
    }
}

/// `size`'s two rounds on a watch gaining 0.8 s/d an hour, its positions 5
/// s/d and 0 to 2 s/d more; those of `unread` gave nothing.
fn rounds(size: SphereSize, unread: &[usize]) -> Vec<Visit> {
    let keys = size.keys();
    (size.two_rounds().iter().enumerate())
        .map(|(k, stop)| {
            let i = keys.iter().position(|p| Some(*p) == stop.key()).unwrap();
            let at_s = 91.0 * k as f64;
            let noise = if (k / 2).is_multiple_of(2) { 0.1 } else { -0.1 };
            let rate = 5.0 + (i % 5) as f64 / 2.0 + 0.8 * at_s / 3600.0 + noise;
            let amplitude = 280.0 - (i % 7) as f64 + (k / size.positions()) as f64;
            let read = !unread.contains(&i);
            visit(stop, at_s, read.then_some(rate), read.then_some(amplitude))
        })
        .collect()
}

/// Each position's rate and ± are [`SphereList::figures`]', the drift off;
/// its amplitude, which nothing is taken off, is the mean of its visits.
#[test]
fn a_position_has_its_visits_figures_and_the_tests_drift_off() {
    let visits = rounds(SphereSize::P26, &[]);
    let (positions, whole) = SphereSize::P26.read(&visits);
    let keys = SphereSize::P26.keys();
    let readings: Vec<Reading> = (visits.iter())
        .map(|v| Reading {
            position: keys.iter().position(|k| *k == v.figures.0).unwrap(),
            at_s: v.at_s,
            rate_s_per_day: v.figures.1.unwrap(),
        })
        .collect();
    let want = SphereSize::P26.list().figures(&readings);
    assert_eq!(positions.len(), 26);
    for (i, (p, rate, amplitude, beat_error, source, ses)) in positions.iter().enumerate() {
        let w = want.positions[i].unwrap();
        assert_eq!(*p, keys[i]);
        assert_eq!((*rate, ses.rate), (Some(w.rate_s_per_day), w.se));
        assert_eq!(*amplitude, Some(280.5 - (i % 7) as f64));
        assert!((beat_error.unwrap() - 0.2).abs() < 1e-9);
        assert_eq!(*source, Some(BeatErrorSource::Unlock));
        assert!((ses.amplitude.unwrap() - 3.0 / 2f64.sqrt()).abs() < 1e-9);
    }
    let drift = want.drift.unwrap();
    assert_eq!(whole.drift_s_per_day_per_hour, Some(drift.per_hour));
    assert_eq!(whole.drift_se_s_per_day_per_hour, Some(drift.se));
    assert!((drift.per_hour - 0.8).abs() < 0.2, "{}", drift.per_hour);
    assert_eq!(whole.sphere_average_s_per_day, want.sphere);
    assert_eq!(whole.usual_six_average_s_per_day, want.usual_six);
}

/// The table lists the six as every table does, then the rest from the
/// fastest; while the test runs, its rows stay in the order visited.
#[test]
fn the_table_puts_the_usual_six_first_then_the_fastest() {
    let (positions, whole) = SphereSize::P50.read(&rounds(SphereSize::P50, &[7, 8]));
    let t = whole.table(&positions, Rows::Fastest);
    assert_eq!(t.rows.len(), 50);
    let first: Vec<Position> = t.rows[..6].iter().map(|r| r.position).collect();
    assert_eq!(first, Position::ALL);
    let rest: Vec<Option<f64>> = t.rows[6..].iter().map(SphereRow::rate).collect();
    assert!(rest[..42].is_sorted_by(|a, b| a.unwrap() >= b.unwrap()));
    assert_eq!(rest[42..], [None, None]);
    for r in &t.rows {
        let from = r
            .rate()
            .map(|x| x - whole.sphere_average_s_per_day.unwrap());
        assert_eq!(r.from_average, from);
    }
    let order: Vec<Position> = (whole.table(&positions, Rows::Visited).rows.iter())
        .map(|r| r.position)
        .collect();
    assert_eq!(order, SphereSize::P50.keys());
}

/// The sphere average waits for nine positions in ten and says what it is
/// from; the usual six's for all six; a position's amplitude counts by its
/// share as its rate does.
#[test]
fn the_averages_say_how_many_positions_they_are_from() {
    let table = |unread: &[usize]| {
        let (positions, whole) = SphereSize::P50.read(&rounds(SphereSize::P50, unread));
        whole.table(&positions, Rows::Fastest)
    };
    let all = table(&[]);
    assert!(all.sphere_average.iter().all(Option::is_some) && all.sphere_note.is_none());
    let amplitude = all.sphere_average[1].unwrap();
    let shares = SphereSize::P50.list().shares();
    let want: f64 = (shares.iter().enumerate())
        .map(|(i, s)| s * (280.5 - (i % 7) as f64))
        .sum();
    assert!((amplitude - want).abs() < 1e-6, "{amplitude} for {want}");

    let some = table(&[7, 8]);
    assert!(some.sphere_average[0].is_some());
    assert_eq!(some.sphere_note.as_deref(), Some("From 48 of 50 positions"));
    let few = table(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(few.sphere_average, [None, None]);
    assert_eq!(few.sphere_note.as_deref(), Some("Needs 45 of 50 positions"));
    assert!(few.usual_six[0].is_some() && few.usual_six[1].is_none());
    assert!(few.rows.iter().all(|r| r.from_average.is_none()));
    assert!(few.largest_difference.is_some());
    // 6 Down is one of the six.
    assert_eq!(table(&[0]).usual_six, [None, None]);
}

/// Where fewer positions gave an amplitude than a rate, the note beside
/// the sphere average says how many, or how many its amplitude needs.
#[test]
fn the_average_amplitude_says_its_own_count() {
    let note = |unread: &[usize], quiet: std::ops::Range<usize>| {
        let mut visits = rounds(SphereSize::P50, unread);
        let keys = SphereSize::P50.keys();
        for v in &mut visits {
            if keys[quiet.clone()].contains(&v.figures.0) {
                v.figures.2 = None;
            }
        }
        let (positions, whole) = SphereSize::P50.read(&visits);
        let t = whole.table(&positions, Rows::Fastest);
        (t.sphere_average[1].is_some(), t.sphere_note)
    };
    let said = |s: &str| Some(s.to_string());
    let from = said("Amplitude from 46 of 50 positions");
    assert_eq!(note(&[], 10..14), (true, from));
    let needs = said("Amplitude needs 45 of 50 positions");
    assert_eq!(note(&[], 10..16), (false, needs));
    let both = said("From 48 of 50 positions, amplitude from 46");
    assert_eq!(note(&[7, 8], 10..12), (true, both));
    let none = said("From 48 of 50 positions, amplitude needs 45");
    assert_eq!(note(&[7, 8], 10..14), (false, none));
    let few = said("Needs 45 of 50 positions");
    assert_eq!(note(&[1, 2, 3, 4, 5, 6], 10..14), (false, few));
}

#[test]
fn the_table_says_what_it_did_about_drift() {
    let visits = rounds(SphereSize::P26, &[]);
    let drift = |visits: &[Visit]| {
        let (positions, whole) = SphereSize::P26.read(visits);
        whole.table(&positions, Rows::Fastest).drift
    };
    assert_eq!(
        drift(&visits),
        "Corrected for a drift of +0.8 s/d per hour."
    );
    let one = "Not corrected for drift, and no ± given: both need 10 positions read twice.";
    assert_eq!(drift(&visits[..26]), one);
    let (positions, _) = SphereSize::P26.read(&visits[..26]);
    assert!(positions.iter().all(|f| f.5.rate.is_none()));
}

/// The kept figures are written under their own names and give the same
/// table back.
#[test]
fn the_kept_figures_give_the_table_back() {
    let (positions, whole) = SphereSize::P100.read(&rounds(SphereSize::P100, &[3]));
    let kept = serde_json::to_value(whole).unwrap();
    assert_eq!(kept["positions"], 100);
    let back: WholeSphere = serde_json::from_value(kept).unwrap();
    assert_eq!(back, whole);
    let table = |w: &WholeSphere| w.table(&positions, Rows::Fastest);
    assert_eq!(table(&back), table(&whole));
}

/// The copies and the report give the pane's rows, in its order, and
/// end with the notes.
#[test]
fn the_csv_and_the_report_give_the_table() {
    let (positions, whole) = SphereSize::P26.read(&rounds(SphereSize::P26, &[2]));
    let t = whole.table(&positions, Rows::Fastest);
    let notes = ["A note.".to_string()];
    let head = crate::csv_report::Head {
        watch: "Test watch".into(),
        names: PositionNames::HourUp,
        ..Default::default()
    };
    let csv = crate::csv_report::sphere(&head, &t, &notes, ',');
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "Watch,Test watch");
    let at = lines
        .iter()
        .position(|l| l.starts_with("Position,"))
        .unwrap();
    let cells = |i: usize| lines[at + i].split(',').collect::<Vec<_>>();
    let rate = |v: Option<f64>| format!("{:.1}", v.unwrap());
    assert_eq!(cells(1)[..2], [SPHERE_AVERAGE, &rate(t.sphere_average[0])]);
    assert_eq!(cells(2)[..2], [USUAL_SIX_AVERAGE, &rate(t.usual_six[0])]);
    assert_eq!(cells(2)[3], rate(t.usual_six[1]));
    assert_eq!(
        cells(3)[..2],
        [LARGEST_DIFFERENCE, &rate(t.largest_difference)]
    );
    assert_eq!(cells(4)[..2], ["Dial Up (CH)", &rate(t.rows[0].rate())]);
    assert_eq!(lines.len(), at + 4 + 26 + 4);
    assert_eq!(
        lines[at + 31],
        "Average Over the Sphere: From 25 of 26 positions."
    );
    // Its dial leans up or down: in Hour Up, by the hour on top.
    assert!(lines[at + 29].contains(" Up, dial "), "{}", lines[at + 29]);
    assert!(lines[at + 29].ends_with(",,,,,,,"), "{}", lines[at + 29]);
    assert_eq!(*lines.last().unwrap(), "A note.");

    let header = crate::text_report::Header::default();
    let text = crate::text_report::sphere(&header, &t, &notes);
    assert!(text.starts_with("Positions Test over the Whole Sphere\n"));
    for name in [
        SPHERE_AVERAGE,
        USUAL_SIX_AVERAGE,
        LARGEST_DIFFERENCE,
        "Dial Up (DU)",
    ] {
        assert!(text.contains(&format!("\n{name} ")), "{name} in\n{text}");
    }
    assert!(
        text.contains("\nNotes\n- Average") && text.ends_with("- A note.\n"),
        "{text}"
    );
}
