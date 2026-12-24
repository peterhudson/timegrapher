//! A guided test pane's body, as the Dynamic Poise and Complication panes
//! lay it out: the banner while the test runs, the table beside the
//! result (or the result over the table where the pane is narrow, or
//! under it where nothing is drawn beside it), and
//! the Info panel beside them or under them (#1499, #1576).

use super::*;

/// The gap between the table and the result, and round Info's rule.
pub(super) const GAP: f32 = 28.0;
/// The Info panel's width beside the rest.
pub(super) const INFO_W: f32 = 300.0;

/// How a pane's body is laid out: the table's widths to try beside the
/// result, widest first; the result's least width; the pane width Info
/// needs to sit beside the rest; and the height of the rule before it.
pub(super) struct Layout {
    pub table_ws: Vec<f32>,
    pub result_min_w: f32,
    pub info_beside_w: f32,
    pub rule_h: f32,
    /// A take just opened: the scroll areas start at the top (Hugh on
    /// #1799).
    pub top: bool,
    /// Nothing is drawn beside the table, only words: the result goes
    /// under the table, in its column (Dynamic Poise with every view
    /// off, Hugh on #1853, #1863).
    pub under: bool,
}

impl Layout {
    /// The table's width with nothing beside it: the first of its widths
    /// that `main_w` holds, else `main_w`.
    fn alone_w(&self, main_w: f32) -> f32 {
        self.table_ws
            .iter()
            .copied()
            .find(|w| main_w >= *w)
            .unwrap_or(main_w)
    }
}

/// What a pane's body draws besides the test's table: what the pane says
/// in its place before a test, its result, and its Info panel.
pub(super) struct Parts<'a> {
    pub about: String,
    /// With no test on the Bench, the take's own table read again, drawn
    /// in `about`'s place (#1619).
    pub kept: Option<&'a dyn Fn(&mut egui::Ui)>,
    /// Whether that table is an opened test's, stopped with nothing
    /// measured, which says so as it did after Stop (#3762).
    pub none_measured: bool,
    /// A table drawn in the test's table's place, a test running or not:
    /// two Dynamic Poise tests compared (#2672).
    pub table: Option<&'a dyn Fn(&mut egui::Ui)>,
    pub result: &'a dyn Fn(&mut egui::Ui),
    pub info: &'a dyn Fn(&mut egui::Ui),
}

/// The live test's state for the body: the test, its phase, the figures
/// so far of the step being measured, and the banner's extra line.
pub(super) type Live<'a> = (
    Option<&'a guided::Test>,
    Option<guided::Phase>,
    Option<&'a guided::FreeCell>,
    Option<&'a str>,
);

/// The body under the toolbar, the table in a scroll area named `id`
/// (all of it where the result goes over the table); what a banner
/// button asked for. `note` is the banner's extra line.
pub(super) fn test_body(
    ui: &mut egui::Ui,
    (id, layout): (&str, &Layout),
    (test, phase, live, note): Live<'_>,
    info: bool,
    parts: &Parts<'_>,
) -> Option<guided::Action> {
    let pal = theme::pal(ui);
    let mut action = None;
    let table = |ui: &mut egui::Ui| match (parts.table, test) {
        (Some(own), _) => own(ui),
        (None, Some(t)) => guided::test_table(ui, t, phase, live),
        (None, None) => match parts.kept {
            Some(kept) => kept(ui),
            None => {
                ui.label(RichText::new(&parts.about).color(pal.text_secondary));
            }
        },
    };
    let full = ui.available_rect_before_wrap();
    let beside = info && full.width() >= layout.info_beside_w;
    let main_w = if beside {
        // Less the spacing round the two gaps, so Info ends inside the pane.
        full.width() - INFO_W - GAP - 3.0 * ui.spacing().item_spacing.x
    } else {
        full.width()
    };
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(main_w);
            if let (Some(t), Some(ph)) = (test, phase) {
                if guided::shows_banner(t, ph) {
                    action = guided::banner(ui, t, ph, note);
                    ui.add_space(6.0);
                }
            }
            guided::saved_read_line(ui, test, phase);
            if parts.none_measured {
                guided::none_measured_line(ui);
            }
            // Beside the result at the first of the table's widths that
            // leaves the result its least width; else under it.
            let side = layout
                .table_ws
                .iter()
                .copied()
                .find(|w| main_w >= w + GAP + layout.result_min_w);
            let mut scroll = crate::theme::scroll(egui::ScrollArea::both())
                .id_salt(id)
                .auto_shrink([false, false]);
            if layout.top {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            if layout.under {
                // The result under the table, and all of it scrolls.
                ui.vertical(|ui| {
                    ui.set_width(layout.alone_w(main_w));
                    scroll.show(ui, |ui| {
                        stacked(ui, [&table, parts.result], parts, info && !beside)
                    });
                });
            } else if let Some(table_w) = side {
                // Only the table scrolls; the result stays put beside it
                // (#1729, rule 2).
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(table_w);
                        scroll.show(ui, |ui| {
                            table(ui);
                            if info && !beside {
                                ui.add_space(8.0);
                                (parts.info)(ui);
                            }
                        });
                    });
                    ui.add_space(GAP);
                    // Fitted to the height, down to its least; shorter than
                    // that, it scrolls on its own, never cut off (Hugh on
                    // #1794).
                    ui.vertical(|ui| {
                        let mut result = crate::theme::scroll(egui::ScrollArea::vertical())
                            .id_salt((id, "result"))
                            .auto_shrink([false, false]);
                        if layout.top {
                            result = result.vertical_scroll_offset(0.0);
                        }
                        result.show(ui, |ui| (parts.result)(ui));
                    });
                });
            } else {
                // The result first (Hugh, #1499), and all of it scrolls.
                scroll.show(ui, |ui| {
                    stacked(ui, [parts.result, &table], parts, info && !beside)
                });
            }
        });
        if beside {
            ui.add_space(GAP / 2.0);
            let top = ui.cursor().top();
            ui.painter().vline(
                ui.cursor().left(),
                egui::Rangef::new(top, top + layout.rule_h),
                egui::Stroke::new(1.0_f32, pal.separator),
            );
            ui.add_space(GAP / 2.0);
            ui.vertical(|ui| {
                ui.set_width(INFO_W);
                crate::theme::scroll(egui::ScrollArea::vertical())
                    .id_salt((id, "info"))
                    .auto_shrink([false, false])
                    .show(ui, |ui| (parts.info)(ui));
            });
        }
    });
    action
}

/// Two parts one over the other, then Info where it goes under too: the
/// result over the table on a narrow pane (Hugh, #1499), or the table
/// over the result where nothing is drawn beside it (#1863).
fn stacked(
    ui: &mut egui::Ui,
    [first, second]: [&dyn Fn(&mut egui::Ui); 2],
    parts: &Parts<'_>,
    info: bool,
) {
    first(ui);
    ui.add_space(8.0);
    second(ui);
    if info {
        ui.add_space(8.0);
        (parts.info)(ui);
    }
}
