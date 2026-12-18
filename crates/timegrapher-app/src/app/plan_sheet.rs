//! The Edit Plan sheet (#3062, pick 1A; A3): a plan's name and its steps,
//! each a step kind and its setting, moved with ↑ and ↓, taken out with
//! Remove, added with Add Step; Save Plan keeps it in core's store
//! ([`plan::store::PlanStore::save`]), refusing another plan's name.
//! Settle and Each Position are the Positions Test's own and are never
//! asked here.

use super::*;
use timegrapher_core::plan::{
    self,
    store::{same_name, PlanStore},
    words, Plan, RunDownPositions, Step, Until, Wind,
};
use timegrapher_core::session::Position as CorePosition;

/// The sheet's width, points.
const SHEET_W: f32 = 760.0;
/// The step kind menu's and the setting menus' widths, points.
const KIND_W: f32 = 160.0;
const SETTING_W: f32 = 250.0;
const HOLD_POSITION_W: f32 = 180.0;
const HOLD_FOR_W: f32 = 200.0;

/// Save Plan's hover, greyed, without a name or a step.
const NEEDS_NAME: &str = "Give the plan a name";
const NEEDS_STEP: &str = "Add a step first";

/// The Edit Plan sheet's plan as it is being changed.
pub(super) struct Sheet {
    /// The plan's name when the sheet opened; none for New Plan….
    pub(super) was: Option<String>,
    pub(super) name: String,
    pub(super) steps: Vec<Step>,
    /// Why Save Plan didn't keep it, the last time it was pressed.
    pub(super) error: Option<String>,
}

/// A step kind, as the step menu and Add Step offer them, with the step
/// it starts as: its Settle and Each Position the app's now, `timings`
/// (#3272).
pub(super) fn kinds(timings: (f64, f64)) -> [Step; 3] {
    let (settle_s, each_s) = timings;
    [
        Step::PositionsTest {
            wind: Wind::FullWind,
            settle_s,
            each_s,
        },
        Step::DynamicPoise {
            stops: plan::POISE_STOPS[0],
            settle_s,
            each_s,
        },
        Step::Cycle {
            positions: RunDownPositions::Current,
            until: Until::Stops,
            note: String::new(),
            settle_s,
            each_s,
        },
    ]
}

/// The settings a test step of `step`'s kind may take, as its setting
/// menu offers them, keeping its timings; a Cycle has two menus of its
/// own.
fn settings_of(step: &Step) -> Vec<Step> {
    let (settle_s, each_s) = step.timings();
    match step {
        Step::PositionsTest { .. } => [Wind::FullWind, Wind::DayAfter]
            .map(|wind| Step::PositionsTest {
                wind,
                settle_s,
                each_s,
            })
            .to_vec(),
        Step::DynamicPoise { .. } => plan::POISE_STOPS
            .map(|stops| Step::DynamicPoise {
                stops,
                settle_s,
                each_s,
            })
            .to_vec(),
        Step::Cycle { .. } => Vec::new(),
    }
}

/// What a row's buttons asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RowAsk {
    Up,
    Down,
    Remove,
}

impl Sheet {
    /// New Plan…: no name yet, one step, a Positions Test at full wind
    /// with the app's Settle and Each Position, `timings`.
    pub(super) fn new_plan(timings: (f64, f64)) -> Sheet {
        Sheet {
            was: None,
            name: String::new(),
            steps: vec![kinds(timings)[0].clone()],
            error: None,
        }
    }

    /// Edit Steps… on `p`.
    pub(super) fn edit(p: &Plan) -> Sheet {
        Sheet {
            was: Some(p.name.clone()),
            name: p.name.clone(),
            steps: p.steps.clone(),
            error: None,
        }
    }

    /// The plan as the sheet has it.
    pub(super) fn plan(&self) -> Plan {
        Plan {
            name: self.name.trim().to_string(),
            steps: self.steps.clone(),
        }
    }

    /// Why Save Plan is greyed, if it is.
    pub(super) fn save_why_not(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            Some(NEEDS_NAME)
        } else if self.steps.is_empty() {
            Some(NEEDS_STEP)
        } else {
            None
        }
    }

    /// Step `i` moved up, down or taken out.
    pub(super) fn ask_row(&mut self, i: usize, a: RowAsk) {
        ask_rows(&mut self.steps, i, a);
    }

    /// Save Plan: the plan kept in the store at `path` in place of the one
    /// it was, giving the store as written, or why it wasn't kept.
    pub(super) fn save(&self, path: Option<&std::path::Path>) -> Result<PlanStore, String> {
        let path = path.ok_or("There is no settings folder to keep plans in")?;
        let plan = self.plan();
        let was = self.was.clone();
        PlanStore::update_at(path, move |s| s.save(plan, was.as_deref())).map(|(_, s)| s)
    }
}

impl TimegrapherApp {
    /// The Edit Plan sheet, while it is open.
    pub(super) fn plan_sheet_dialog(&mut self, ctx: &egui::Context) {
        let names = self.position_names;
        let timings = self.plan_timings();
        let Some(sheet) = self.plans.sheet.as_mut() else {
            return;
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("edit plan")).show(ctx, |ui| {
            ui.set_width(SHEET_W);
            choice = sheet_body(ui, sheet, names, timings);
        });
        match choice {
            Some(0) => self.save_plan_pressed(),
            Some(_) => self.plans.sheet = None,
            None => {}
        }
    }

    /// Save Plan pressed: kept and picked, the sheet closed; or the sheet
    /// stays open saying why not. A plan renamed keeps its place on every
    /// bench that had it, not only the one on show.
    pub(super) fn save_plan_pressed(&mut self) {
        let Some(sheet) = self.plans.sheet.as_mut() else {
            return;
        };
        if sheet.save_why_not().is_some() {
            return;
        }
        match sheet.save(self.plans.path.as_deref()) {
            Ok(store) => {
                let name = sheet.plan().name;
                if let Some(was) = sheet.was.as_deref() {
                    let had = |p: &Option<String>| p.as_deref().is_some_and(|p| same_name(p, was));
                    for b in self.hidden.iter_mut().filter(|b| had(&b.test.plan)) {
                        b.test.plan = Some(name.clone());
                    }
                }
                self.bench.test.plan = Some(name);
                self.plans.kept = Ok(store);
                self.plans.sheet = None;
            }
            Err(e) => sheet.error = Some(e),
        }
    }
}

/// The sheet's title, Name, steps, Add Step, foot line and buttons; gives
/// the button pressed: 0 Save Plan, 1 Cancel.
fn sheet_body(
    ui: &mut egui::Ui,
    sheet: &mut Sheet,
    names: position::Names,
    timings: (f64, f64),
) -> Option<usize> {
    let pal = theme::pal(ui);
    let title = if sheet.was.is_some() {
        "Edit Plan"
    } else {
        "New Plan"
    };
    ui.label(RichText::new(title).font(theme::semibold(15.0)));
    ui.add_space(6.0);
    theme::row(
        ui,
        "Name",
        Some("The plan's name, as the Plan menu lists it"),
        |ui| {
            ui.add(egui::TextEdit::singleline(&mut sheet.name).desired_width(280.0));
        },
    );
    ui.add_space(8.0);
    let mut asked = None;
    let n = sheet.steps.len();
    // A 24 Hours After step the holds before it push later says so under
    // its row, in the foot line's colour (Hugh 155 on #3076).
    let plan = sheet.plan();
    let pushed: Vec<Option<String>> = (0..n).map(|i| words::holds_line(&plan, i)).collect();
    egui::Grid::new("edit plan steps")
        .num_columns(4)
        .striped(true)
        .spacing(egui::vec2(12.0, 8.0))
        .show(ui, |ui| {
            for (i, step) in sheet.steps.iter_mut().enumerate() {
                ui.label(RichText::new(format!("{}", i + 1)).color(pal.text_secondary));
                step_kind_menu(ui, i, step, timings);
                step_setting_menus(ui, i, step, names);
                if let Some(a) = row_buttons(ui, i, n, ("step", "plan")) {
                    asked = Some((i, a));
                }
                ui.end_row();
                if let Some(line) = &pushed[i] {
                    // Under the setting, wrapping there rather than
                    // widening the kind column.
                    ui.label("");
                    ui.label("");
                    ui.add(
                        egui::Label::new(RichText::new(line).small().color(pal.text_secondary))
                            .wrap(),
                    );
                    ui.end_row();
                }
            }
        });
    if let Some((i, a)) = asked {
        sheet.ask_row(i, a);
    }
    ui.add_space(6.0);
    let mut add = None;
    egui::ComboBox::from_id_salt("add step")
        .selected_text("Add Step")
        .width(KIND_W)
        .show_ui(ui, |ui| {
            for k in kinds(timings) {
                if ui.selectable_label(false, words::step_name(&k)).clicked() {
                    add = Some(k);
                }
            }
        })
        .response
        .on_hover_text("Add a step at the end of the plan");
    if let Some(k) = add {
        sheet.steps.push(k);
    }
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(words::AFTER_RUN_DOWN)
                .small()
                .color(pal.text_secondary),
        )
        .wrap(),
    );
    if let Some(e) = &sheet.error {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(e).color(pal.bad)).wrap());
    }
    ui.add_space(10.0);
    let why = sheet.save_why_not();
    theme::dialog_buttons(
        ui,
        &[
            theme::DialogButton::new(theme::Role::Default, "Save Plan", "Keep the plan")
                .enabled_unless(why.is_none(), why.unwrap_or_default()),
            theme::DialogButton::new(theme::Role::Cancel, "Cancel", "Leave the plan as it was"),
        ],
    )
}

/// Row `i`'s step kind menu: a kind picked anew starts as [`kinds`] has
/// it, with the app's Settle and Each Position, `timings`.
fn step_kind_menu(ui: &mut egui::Ui, i: usize, step: &mut Step, timings: (f64, f64)) {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan step kind", i))
        .selected_text(words::step_name(step))
        .width(KIND_W)
        .show_ui(ui, |ui| {
            for k in kinds(timings) {
                let same = std::mem::discriminant(&k) == std::mem::discriminant(step);
                if ui.selectable_label(same, words::step_name(&k)).clicked() && !same {
                    picked = Some(k);
                }
            }
        });
    if let Some(k) = picked {
        *step = k;
    }
}

/// Row `i`'s setting: one menu, or for a Cycle its positions and its
/// Until.
fn step_setting_menus(ui: &mut egui::Ui, i: usize, step: &mut Step, names: position::Names) {
    if let Step::Cycle {
        positions, until, ..
    } = step
    {
        ui.horizontal(|ui| {
            cycle_menus(ui, i, positions, until, names);
        });
        return;
    }
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan step setting", i))
        .selected_text(words::settings_line(step, names))
        .width(SETTING_W)
        .show_ui(ui, |ui| {
            for s in settings_of(step) {
                let words = words::settings_line(&s, names);
                if ui.selectable_label(s == *step, words).clicked() {
                    picked = Some(s);
                }
            }
        });
    if let Some(s) = picked {
        *step = s;
    }
}

/// The positions a Cycle's menu offers: the one held when it starts,
/// each of the six alone, the six in turn, and the Positions Test's list.
fn position_choices() -> Vec<RunDownPositions> {
    std::iter::once(RunDownPositions::Current)
        .chain(
            CorePosition::ALL
                .iter()
                .map(|p| RunDownPositions::One(p.code().to_string())),
        )
        .chain([RunDownPositions::CycleSix, RunDownPositions::CycleList])
        .collect()
}

/// A Cycle's two menus: its positions, and its Until.
fn cycle_menus(
    ui: &mut egui::Ui,
    i: usize,
    positions: &mut RunDownPositions,
    until: &mut Until,
    names: position::Names,
) {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan cycle positions", i))
        .selected_text(words::positions_line(positions, names))
        .width(HOLD_POSITION_W)
        .show_ui(ui, |ui| {
            for p in position_choices() {
                let w = words::positions_line(&p, names);
                if ui.selectable_label(p == *positions, w).clicked() {
                    picked = Some(p);
                }
            }
        });
    if let Some(p) = picked {
        *positions = p;
    }
    let choices = until_choices(*until);
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan cycle until", i))
        .selected_text(words::until_phrase(*until, true))
        .width(HOLD_FOR_W)
        .show_ui(ui, |ui| {
            for u in choices {
                if ui
                    .selectable_label(u == *until, words::until_phrase(u, true))
                    .clicked()
                {
                    picked = Some(u);
                }
            }
        });
    if let Some(u) = picked {
        *until = u;
    }
}

/// A Cycle's Until menu for a step ending `now`: each length the menu
/// offers, until 24 h after winding, until it stops; `now` too where it
/// is none of those.
pub(super) fn until_choices(now: Until) -> Vec<Until> {
    let mut out: Vec<Until> = plan::HOLD_FOR_H
        .iter()
        .map(|&h| Until::ForH { h })
        .chain([Until::HoursAfterWind { h: 24.0 }, Until::Stops])
        .collect();
    if !out.contains(&now) {
        out.push(now);
    }
    out
}

/// Row `i` of `rows` moved up, down or taken out, as a sheet's ↑, ↓ and
/// Remove ask: the Edit Plan sheet's steps, My List's stops.
pub(super) fn ask_rows<T>(rows: &mut Vec<T>, i: usize, a: RowAsk) {
    match a {
        RowAsk::Up if i > 0 => rows.swap(i, i - 1),
        RowAsk::Down if i + 1 < rows.len() => rows.swap(i, i + 1),
        RowAsk::Remove if i < rows.len() => {
            rows.remove(i);
        }
        _ => {}
    }
}

/// Row `i` of `n`'s ↑, ↓ and Remove, their hovers naming a row `what`
/// ("step") of `of` ("plan").
pub(super) fn row_buttons(
    ui: &mut egui::Ui,
    i: usize,
    n: usize,
    (what, of): (&str, &str),
) -> Option<RowAsk> {
    let mut asked = None;
    ui.horizontal(|ui| {
        let buttons = [
            (RowAsk::Up, "↑", format!("Move the {what} up"), i > 0),
            (
                RowAsk::Down,
                "↓",
                format!("Move the {what} down"),
                i + 1 < n,
            ),
            (
                RowAsk::Remove,
                "Remove",
                format!("Take the {what} out of the {of}"),
                true,
            ),
        ];
        for (a, label, hint, on) in buttons {
            if ui
                .add_enabled(on, egui::Button::new(label).small())
                .on_hover_text(hint)
                .clicked()
            {
                asked = Some(a);
            }
        }
    });
    asked
}
