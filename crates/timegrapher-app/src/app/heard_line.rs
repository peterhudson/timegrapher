//! The beat rate heard under the Rate figure (#2223, Hugh 124 and Norm
//! 149): where a rate is set, `Heard 17570 bph · −430 bph`, its short
//! form, or in the figure's hover, by the card's room. Every word is
//! core's (`figure_text`); this places and draws it.

use super::*;
use crate::sparkline;
use timegrapher_core::figure_text::true_minus;
use timegrapher_core::measure;

/// The heard line's texts for reading `r` (Hugh 124 and Norm 149 on
/// #2223), each core's: the whole line, its short form and its hover.
/// Only where a rate is set and the reading has a beat rate heard: on
/// Auto the Beat Rate box already gives the rate found or heard.
pub(super) fn heard_texts(r: &LiveReading) -> Option<[String; 3]> {
    use timegrapher_core::figure_text::{heard_hover_text, heard_line_short, heard_line_text};
    let set = r.bph_set?;
    let m = r.measured()?;
    Some([
        true_minus(&heard_line_text(&m, set)),
        heard_line_short(&m),
        heard_hover_text(&m, set),
    ])
}

/// The line in its place on an opened take whose cards say "No Regular
/// Beat" at its end (#4758): the whole line, its short form and its hover.
const AT_END: [&str; 3] = [
    "At the end of the take",
    "Take's end",
    "The cards read the last beats of this take, not the whole of it. \
     Drag the Paper Strip to look back.",
];

impl TimegrapherApp {
    /// [`AT_END`]'s texts, where the cards say `status`, "No Regular Beat",
    /// for the end of an opened take: a watch that stopped before the take
    /// did leaves them so on a take that is fine. Not while listening or
    /// just stopped, nor where the cards read an earlier moment.
    pub(super) fn at_end_texts(&self, status: Option<&(String, String)>) -> Option<[String; 3]> {
        let no_beat = status?.0 == measure::NO_WATCH_TITLE;
        let opened = self.take_on_show().is_some() && !self.running();
        let at_end = !self.strip_looking_back(self.strip_end_s());
        let read_there = self.read_to_before_end().is_none();
        (no_beat && opened && at_end && read_there).then(|| AT_END.map(String::from))
    }
}

/// The heard line's size, pt: as the sparkline's labels.
const HEARD_PT: f32 = 11.0;

/// The heard line's band and the room left for the trend. With the
/// trend beside the figure (`place`), the controls row under the figure,
/// `fig`'s width, and the trend as it was. With the trend under, the
/// band is the top of the trend row, reaching into the gap above it, and
/// the trend takes the rest; where the trend row holds a limits chip
/// (`chipped` narrower than `spark`) there is no band, and the line goes
/// to the hover, as at the narrowest width.
pub(super) fn heard_band(
    fig: egui::Rect,
    controls: egui::Rect,
    chipped: egui::Rect,
    (place, spark): (sparkline::Place, egui::Rect),
) -> (Option<egui::Rect>, egui::Rect) {
    match place {
        sparkline::Place::Beside => (
            Some(egui::Rect::from_x_y_ranges(
                fig.x_range(),
                controls.y_range(),
            )),
            chipped,
        ),
        sparkline::Place::Under if chipped.width() < spark.width() => (None, chipped),
        sparkline::Place::Under => {
            let top = controls.top() - theme::ROW_GAP / 2.0;
            let band = egui::Rect::from_x_y_ranges(controls.x_range(), top..=top + HEARD_PT + 3.0);
            let rest = egui::Rect::from_x_y_ranges(spark.x_range(), band.bottom()..=spark.bottom());
            (Some(band), rest)
        }
    }
}

/// The heard line in `band`, its whole form where it fits, else its short
/// form, with its hover (Hugh 124 on #2223); with no room for either, or
/// no band, nothing drawn and the hover returned, for the figure's own.
pub(super) fn heard_line(
    ui: &mut egui::Ui,
    band: Option<egui::Rect>,
    texts: &[String; 3],
) -> Option<String> {
    let [whole, short, hover] = texts;
    let Some(band) = band else {
        return Some(hover.clone());
    };
    let pal = theme::pal(ui);
    let lay = |(t, pt): (&String, f32)| {
        ui.painter().layout_no_wrap(
            t.clone(),
            egui::FontId::proportional(pt),
            pal.text_secondary,
        )
    };
    // Never a smaller font to fit: the short form, then the hover.
    let Some(g) = [whole, short]
        .into_iter()
        .map(|t| lay((t, HEARD_PT)))
        .find(|g| g.size().x <= band.width())
    else {
        return Some(hover.clone());
    };
    let at = egui::pos2(band.left(), band.center().y - g.size().y / 2.0);
    let rect = egui::Rect::from_min_size(at, g.size());
    ui.painter().galley(at, g, pal.text_secondary);
    ui.interact(rect, ui.id().with("heard line"), egui::Sense::hover())
        .on_hover_text(hover.as_str());
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: (f32, f32), y: (f32, f32)) -> egui::Rect {
        egui::Rect::from_x_y_ranges(x.0..=x.1, y.0..=y.1)
    }

    /// Where the line goes, each way the trend sits: beside the figure,
    /// under the figure in the controls row, as wide as the figure's
    /// room; under it, at the top of the trend row, the trend below it;
    /// and under it with a limits chip on the trend row, nowhere, so the
    /// hover takes it.
    #[test]
    fn the_heard_band_by_where_the_trend_sits() {
        let fig = rect((0.0, 220.0), (26.0, 66.0));
        let controls = rect((0.0, 500.0), (74.0, 102.0));
        let spark = rect((232.0, 500.0), (26.0, 102.0));
        let (band, rest) = heard_band(fig, controls, spark, (sparkline::Place::Beside, spark));
        assert_eq!(band, Some(rect((0.0, 220.0), (74.0, 102.0))));
        assert_eq!(rest, spark);
        // Under: the trend row is the controls row.
        let (band, rest) = heard_band(fig, controls, controls, (sparkline::Place::Under, controls));
        let band = band.expect("a band");
        assert_eq!(band.x_range(), controls.x_range());
        assert_eq!(band.top(), controls.top() - theme::ROW_GAP / 2.0);
        assert_eq!(band.height(), HEARD_PT + 3.0);
        assert!(band.top() >= fig.bottom(), "{band:?} below the figure row");
        assert_eq!(rest, rect((0.0, 500.0), (band.bottom(), controls.bottom())));
        // A chip on the trend row: no band, and the trend keeps what the
        // chip left it.
        let chipped = rect((0.0, 400.0), (74.0, 102.0));
        let (band, rest) = heard_band(fig, controls, chipped, (sparkline::Place::Under, controls));
        assert_eq!((band, rest), (None, chipped));
    }
}
