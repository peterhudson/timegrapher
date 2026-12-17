//! The Dynamic Poise toolbar's Stops (#3062, step A2): how many stops
//! the next test measures, 8, 12 or 16, 8 the default, evenly round the
//! dial (core's [`Stop::poise`]). Kept in the settings; fixed while a
//! test runs, and a plan's Dynamic Poise step sets it to its own.

use super::*;
use timegrapher_core::plan::POISE_STOPS;
use timegrapher_core::stop::Stop;

/// What the Stops menu is.
pub(super) const STOPS_HINT: &str =
    "How many stops the next Dynamic Poise test measures, evenly round the dial";

/// A count's hover in the menu: its spacing and its stops in `names`, in
/// the order the test turns to them, "Every 30°, in this order: 9H, 8H,
/// …".
pub(super) fn stops_hint(count: u8, names: position::Names) -> String {
    let stops = Stop::poise(count.into()).unwrap_or_default();
    let codes: Vec<&str> = stops
        .iter()
        .filter_map(|s| s.position().and_then(position::Position::of_core))
        .map(|p| p.code_in(names))
        .collect();
    let step = crate::guided::poise_step(count.into());
    format!("Every {step}°, in this order: {}", codes.join(", "))
}

/// The Stops the next test measures, as the pane last set it in the
/// window's context each frame, so its words before a test say that
/// test's count: 8 until set.
pub(super) fn next(ctx: &egui::Context) -> usize {
    ctx.data(|d| d.get_temp::<u8>(next_id()))
        .map_or(POISE_STOPS[0].into(), usize::from)
}

/// Set the Stops [`next`] gives.
pub(super) fn set_next(ctx: &egui::Context, stops: u8) {
    ctx.data_mut(|d| d.insert_temp(next_id(), stops));
}

fn next_id() -> egui::Id {
    egui::Id::new("poise stops next")
}

impl TimegrapherApp {
    /// The toolbar's Stops: 8, 12 or 16 (#3062, step A2). Fixed while a
    /// test runs.
    pub(super) fn poise_stops_menu(&mut self, ui: &mut egui::Ui, running: bool) {
        let names = self.position_names;
        let mut pick = self.bench.test.poise_stops;
        let menu = |ui: &mut egui::Ui, pick: &mut u8| {
            egui::ComboBox::from_id_salt("poise stops")
                .selected_text(pick.to_string())
                .width(0.0)
                .wrap_mode(egui::TextWrapMode::Extend)
                .show_ui(ui, |ui| {
                    for n in POISE_STOPS {
                        ui.selectable_value(pick, n, n.to_string())
                            .on_hover_text(stops_hint(n, names));
                    }
                })
                .response
                .on_hover_text(STOPS_HINT);
        };
        ui.add_enabled_ui(!running, |ui| {
            theme::tool_field(ui, "Stops", STOPS_HINT, |ui| menu(ui, &mut pick));
        })
        .response
        .on_disabled_hover_text(FIXED_IN_TEST);
        self.bench.test.poise_stops = pick;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guided;
    use crate::settings::Settings;

    /// Stops is kept: 8 at first and where an older app kept none, 12 or
    /// 16 as kept, and 8 for a count no test has.
    #[test]
    fn the_stops_are_kept_and_8_at_first() {
        assert_eq!(Settings::default().poise_stops, 8);
        let read = |json: &str| serde_json::from_str::<Settings>(json).unwrap().poise_stops;
        assert_eq!(read("{}"), 8);
        assert_eq!(read(r#"{"poise_stops":12}"#), 12);
        assert_eq!(read(r#"{"poise_stops":16}"#), 16);
        assert_eq!(read(r#"{"poise_stops":10}"#), 8);
        assert_eq!(read(r#"{"poise_stops":"many"}"#), 8);
    }

    /// A test of 8, 12 or 16 stops turns to them evenly round the dial,
    /// 9H first, as the stand turns: 8 as before.
    #[test]
    fn a_test_of_12_or_16_runs_its_stops_round_the_dial() {
        let codes = |n| -> Vec<&'static str> {
            guided::Test::poise_of(n)
                .order()
                .iter()
                .map(|p| p.witschi())
                .collect()
        };
        assert_eq!(guided::Test::poise_of(8).order(), guided::POISE_ORDER);
        assert_eq!(
            codes(12),
            ["9H", "8H", "7H", "6H", "5H", "4H", "3H", "2H", "1H", "12H", "11H", "10H"]
        );
        let sixteen = codes(16);
        assert_eq!(sixteen.len(), 16);
        assert_eq!(&sixteen[..4], ["9H", "8H15", "7H30", "6H45"]);
        assert!(sixteen.contains(&"12H45"), "{sixteen:?}");
    }

    /// Each count's hover gives its spacing and its stops in the names
    /// chosen: Hour Down names 12H45 by the hour at the bottom, 6:45 Down.
    #[test]
    fn each_counts_hover_lists_its_stops_in_the_names_chosen() {
        assert_eq!(
            stops_hint(12, position::Names::Crown),
            "Every 30°, in this order: CD, 8H, 7H, CL, 5H, 4H, CU, 2H, 1H, CR, 11H, 10H"
        );
        let down = stops_hint(16, position::Names::HourDown);
        assert!(down.starts_with("Every 22.5°, in this order: "), "{down}");
        assert!(down.contains("6:45 Down"), "{down}");
        assert!(!down.contains('H'), "{down}");
    }

    /// A take's Dynamic Poise table is over the fewest stops that hold
    /// what it read: 8, else 12, else 16 (#3062, step A2).
    #[test]
    fn a_takes_table_is_over_the_stops_its_readings_need() {
        let s = timegrapher_core::scenarios::all().remove(0);
        let log = timegrapher_core::scenarios::beat_log(&s, 7);
        let m = timegrapher_core::session::measure(&log, None, 0.0, log.duration_s);
        let reading = |p: position::Position| timegrapher_core::session::Reading {
            label: String::new(),
            position: p.core(),
            wind_h: None,
            date: None,
            notes: None,
            duration_s: log.duration_s,
            bph: 28_800,
            bph_set: None,
            bph_set_from: None,
            measurement: m.clone(),
            cycles: Vec::new(),
            shape: None,
            reference: None,
        };
        let of = |ps: &[position::Position]| -> usize {
            let rs: Vec<_> = ps.iter().map(|&p| reading(p)).collect();
            guided::poise_order(&rs).len()
        };
        let twelve = guided::Test::poise_of(12).order().to_vec();
        let sixteen = guided::Test::poise_of(16).order().to_vec();
        assert_eq!(of(&guided::POISE_ORDER), 8);
        assert_eq!(of(&twelve), 12);
        assert_eq!(of(&twelve[..3]), 12);
        assert_eq!(of(&sixteen), 16);
        // 1H and 12H45 together are no one count's: the eight and both.
        assert_eq!(of(&[twelve[8], sixteen[13]]), 10);
    }
}
