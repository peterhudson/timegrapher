//! The first page a report of the user's makes, for the small picture on
//! its card in Settings (#1866): drawn as a take's is, from the same parts,
//! of a made-up watch.

use super::*;

/// The page, for the app to paint.
#[derive(Debug, Clone, PartialEq)]
pub struct Example {
    /// Design pixels.
    pub size: (f32, f32),
    pub marks: Vec<Mark>,
}

/// Rate, amplitude and beat error in each position, each with its ±.
const FIGURES: [(Position, [(f64, f64); 3]); 6] = [
    (Position::CH, [(3.7, 0.4), (254.0, 12.0), (0.08, 0.01)]),
    (Position::CB, [(6.4, 0.4), (261.0, 1.0), (0.12, 0.02)]),
    (Position::H3, [(0.3, 0.4), (213.0, 8.0), (0.15, 0.01)]),
    (Position::H9, [(-9.4, 0.4), (205.0, 1.0), (0.17, 0.03)]),
    (Position::H6, [(-10.7, 0.4), (193.0, 16.0), (0.49, 0.03)]),
    (Position::H12, [(0.4, 0.4), (209.0, 8.0), (0.17, 0.01)]),
];

/// The first page of `report` for `shop`, of an example watch. Its only
/// picture is the shop's `logo`.
pub fn example(
    report: &Template,
    shop: &Shop,
    logo: Option<Arc<Picture>>,
    paper: Paper,
    names: PositionNames,
) -> Example {
    let paper = shop.paper.unwrap_or(paper);
    let sheet = draw(
        &title(report),
        &parts(report, names),
        &[],
        (shop, logo),
        paper,
        &[],
    );
    Example {
        size: sheet.size(),
        marks: sheet.marks()[0].to_vec(),
    }
}

pub(super) fn title(report: &Template) -> Title {
    let mut watch = Watch::new("Example Watch");
    for label in &report.fields {
        // A label is never empty, which is all it can be refused for.
        let _ = watch.set_field(label, "Example");
    }
    let mut details = vec!["Calibre 4130 · 28,800 bph · lift angle 52°".to_string()];
    details.extend(fields_line(&watch, report));
    if report.watch_notes {
        details.push(watch_notes("Example, on a leather strap."));
    }
    Title {
        watch: watch.name,
        details,
        test: "Positions Test at full wind · 15 December 2026, 9:19 pm".into(),
        temperature: None,
    }
}

pub(super) fn parts(report: &Template, names: PositionNames) -> Vec<Part> {
    let name = |p: Position| p.words_in(names);
    let text = |(v, pm): (f64, f64), digits, signed| {
        true_minus(&figure_with_pm(v, Some(pm), digits, signed))
    };
    let bar = |(p, f): &(Position, [(f64, f64); 3])| Bar {
        name: name(*p),
        rate: Some(f[0].0),
        pm: Some(f[0].1),
    };
    let row = |(p, f): &(Position, [(f64, f64); 3])| {
        [
            name(*p),
            text(f[0], base_digits::RATE, true),
            format!("{:.0}° ± {:.0}°", f[1].0, f[1].1),
            text(f[2], base_digits::BEAT_ERROR, false),
        ]
    };
    let mut parts = vec![
        Part::Averages(Box::new(averages())),
        Part::Chart(FIGURES.iter().map(bar).collect()),
    ];
    if report.table {
        parts.push(Part::Table(Table {
            rows: FIGURES.iter().map(row).collect(),
            left_out: Vec::new(),
        }));
    }
    if report.differences {
        let row = |what: &str, value: &str| [what.to_string(), value.to_string()];
        parts.push(Part::Differences(vec![
            row("Largest difference in rate between positions", "17.1 s/d"),
            row("Vertical minus horizontal, rate", "−9.9 s/d"),
            row("Vertical minus horizontal, amplitude", "−53°"),
            row(
                "Largest beat error",
                &format!("0.49 ± 0.03 ms in {}", name(Position::H6)),
            ),
        ]));
    }
    if report.take_note {
        let note = "Example note: cleaned, oiled and regulated. New mainspring and gaskets.";
        parts.push(Part::Notes(note.into()));
    }
    // Only counted, in the foot of the first.
    let pages = match report.take_pages {
        TakePages::None | TakePages::Later(_) => 0,
        TakePages::Results => 1,
        TakePages::Everything => 2,
    };
    for _ in 0..pages {
        let page = take_page::TakePage::new(&title(report), averages());
        parts.push(Part::Take(Box::new(page)));
    }
    parts
}

pub(super) fn averages() -> Averages {
    let average = |a: [&str; 3]| a.map(String::from);
    Averages {
        figures: [
            average(["Average Rate", "−1.6", "± 0.2 s/d"]),
            average(["Average Amplitude", "223°", "± 4°"]),
            average(["Average Beat Error", "0.20", "± 0.01 ms"]),
        ],
        beside_rate: None,
        under: vec![format!("Each average is {}.", mean_of_words(6, 6, true))],
    }
}
