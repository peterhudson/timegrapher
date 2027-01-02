//! The page of its own a report gives a Complication Test (#1866): what the
//! complication changes, the rate and the amplitude through the take, and
//! the figures of each stretch, as the app's pane has them
//! ([`crate::complication`]).

use super::take_page::TakePage;
use super::*;
use crate::complication::{
    figure, figures_of, named, unit_head, Found, Saved, TakeResults, DIFFERENCE_NAME, SHOWN,
};
use crate::confidence::CLEAR_SE;
use crate::figure_text::figure_minus;
use crate::session::{BeatErrorSource, Measurement};
use crate::steadiness::SeriesKind;

/// The page `title` heads, of the test the take `s`, read in `ctx`, was made
/// by and found `results` in; none where no stretch has a figure.
pub(super) fn page(
    title: &Title,
    (s, ctx): (&Session, &Ctx),
    results: &TakeResults,
    names: PositionNames,
) -> Result<Option<TakePage>, String> {
    let stretches: Vec<&Reading> = (s.readings.iter())
        .filter(|r| r.complication.is_some())
        .collect();
    let figures = figures_of(stretches.iter().map(|r| &r.measurement));
    if !(figures.iter()).any(|f| SHOWN.iter().any(|&q| figure(q, f).is_some())) {
        return Ok(None);
    }
    let first = stretches[0].position;
    // A session file changed by hand can have them in several positions.
    let one = stretches.iter().all(|r| r.position == first);
    let name = |r: &Reading| match r.complication {
        Some(stretch) if one => stretch.name().to_string(),
        stretch => named(r.position.words_in(names), stretch),
    };
    let rows = stretches.iter().zip(&figures).map(|(r, f)| {
        let [a, b, c] = SHOWN.map(|q| {
            figure(q, f).map_or_else(
                || NONE.into(),
                |f| {
                    let signed = q == SeriesKind::Rate;
                    true_minus(&figure_with_pm(f.value, f.se, q.digits(), signed))
                },
            )
        });
        [name(r), a, b, c]
    });
    let [a, b, c] = SHOWN.map(|q| format!("{} ({})", q.title(), unit_head(q)));
    let head = ["Stretch".into(), a, b, c];
    let table = Table {
        rows: rows.collect(),
        // Said on the first page.
        left_out: Vec::new(),
    };

    let mut under = Vec::new();
    if one {
        let order = match results.test {
            Saved::Whole => " with the complication off, on, then off again",
            Saved::Part => "",
        };
        under.push(format!("Measured in {}{order}.", first.words_in(names)));
    }
    under.push(figure_minus(&results.finding()));
    if results.on_less_off.is_some() {
        under.push(method());
    }
    under.extend(text_report::estimate_note(&s.readings).map(String::from));
    let drop = Some(BeatErrorSource::Drop);
    if figures.iter().any(|f| f.beat_error_source == drop) {
        under.push("Each stretch's beat error is from the drop.".into());
    }
    if figures.iter().any(|f| f.rate.is_some()) {
        under.extend(clock(&stretches, &name));
    }
    let averages = Averages {
        figures: heads(results),
        // The clock's error is the same in each stretch, so On less Off
        // has none of it.
        beside_rate: None,
        under,
    };
    let over = crate::session_doc::over_time(ctx, &s.readings)?;
    let over = s.readings.iter().zip(over);
    let over = over.filter(|(r, _)| r.complication.is_some());
    let mut page = TakePage::new(title, averages).stretches(over.map(|(r, o)| (name(r), o)));
    page.table = Some((head, table));
    Ok(Some(page))
}

/// On less Off for each of [`SHOWN`], at the head of the page.
fn heads(results: &TakeResults) -> [[String; 3]; 3] {
    let found = |q: SeriesKind| -> Option<&Found> {
        let d = results.on_less_off.as_ref()?;
        match q {
            SeriesKind::Amplitude => d.amplitude_deg.as_ref(),
            SeriesKind::Rate => d.rate_s_per_day.as_ref(),
            SeriesKind::BeatError => d.beat_error_ms.as_ref(),
        }
    };
    SHOWN.map(|q| {
        let d = found(q);
        let of = (d.map(|d| d.value), d.and_then(|d| d.se));
        let [value, after] = large(of, q.digits(), true, unit_head(q));
        [format!("{}, {DIFFERENCE_NAME}", q.title()), value, after]
    })
}

/// How On less Off is worked out, and when it is called a change, for the
/// watch's owner: [`crate::complication::method_note`] in short.
fn method() -> String {
    format!(
        "{DIFFERENCE_NAME} is the On stretch less the two Offs, joined in a straight line and \
         read at the On stretch's middle, so that a steady run-down of the mainspring drops \
         out. It is no clear change within {CLEAR_SE:.0} times its ± of zero, or where it \
         rounds to 0."
    )
}

/// How the rates of `stretches` are corrected for the sound card's clock.
fn clock(stretches: &[&Reading], name: &dyn Fn(&Reading) -> String) -> Vec<String> {
    let of = |m: &Measurement| m.clock_applied;
    if stretches.iter().all(|r| of(&r.measurement).is_none()) {
        return vec![UNCORRECTED.into()];
    }
    let each = stretches.iter().map(|r| (name(r), of(&r.measurement)));
    clock_lines(&each.collect::<Vec<_>>())
}
