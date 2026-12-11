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
    words, Plan, RunDownPositions, Step, Wind,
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
/// it starts as.
pub(super) fn kinds() -> [Step; 4] {
    [
        Step::PositionsTest {
            wind: Wind::FullWind,
        },
        Step::DynamicPoise {
            stops: plan::POISE_STOPS[0],
        },
        Step::HoldAPosition {
            position: CorePosition::ALL[0].code().to_string(),
            for_s: None,
        },
        Step::RunDown {
            positions: RunDownPositions::Current,
        },
    ]
}

/// The settings a step of `step`'s kind may take, as its setting menu
/// offers them; a Hold a Position step has two menus of its own.
fn settings_of(step: &Step) -> Vec<Step> {
    match step {
        Step::PositionsTest { .. } => [Wind::FullWind, Wind::DayAfter]
            .map(|wind| Step::PositionsTest { wind })
            .to_vec(),
        Step::DynamicPoise { .. } => plan::POISE_STOPS
            .map(|stops| Step::DynamicPoise { stops })
            .to_vec(),
        Step::HoldAPosition { .. } => Vec::new(),
        Step::RunDown { .. } => [
            RunDownPositions::Current,
            RunDownPositions::CycleSix,
            RunDownPositions::CycleList,
        ]
        .map(|positions| Step::RunDown { positions })
        .to_vec(),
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
    /// New Plan…: no name yet, one step, a Positions Test at full wind.
    pub(super) fn new_plan() -> Sheet {
        Sheet {
            was: None,
            name: String::new(),
            steps: vec![kinds()[0].clone()],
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
        let Some(sheet) = self.plans.sheet.as_mut() else {
            return;
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("edit plan")).show(ctx, |ui| {
            ui.set_width(SHEET_W);
            choice = sheet_body(ui, sheet, names);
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
fn sheet_body(ui: &mut egui::Ui, sheet: &mut Sheet, names: position::Names) -> Option<usize> {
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
                step_kind_menu(ui, i, step);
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
            for k in kinds() {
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
/// it.
fn step_kind_menu(ui: &mut egui::Ui, i: usize, step: &mut Step) {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan step kind", i))
        .selected_text(words::step_name(step))
        .width(KIND_W)
        .show_ui(ui, |ui| {
            for k in kinds() {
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

/// Row `i`'s setting: one menu, or for Hold a Position its position and
/// how long.
fn step_setting_menus(ui: &mut egui::Ui, i: usize, step: &mut Step, names: position::Names) {
    if let Step::HoldAPosition { position, for_s } = step {
        ui.horizontal(|ui| {
            hold_menus(ui, i, position, for_s, names);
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

/// A Hold a Position step's two menus: the position held, and how long.
fn hold_menus(
    ui: &mut egui::Ui,
    i: usize,
    position: &mut String,
    for_s: &mut Option<f64>,
    names: position::Names,
) {
    let held = CorePosition::parse(position);
    egui::ComboBox::from_id_salt(("plan hold position", i))
        .selected_text(held.map_or_else(|| position.clone(), |p| p.label_in(names)))
        .width(HOLD_POSITION_W)
        .show_ui(ui, |ui| {
            for p in CorePosition::ALL {
                if ui
                    .selectable_label(held == Some(p), p.label_in(names))
                    .clicked()
                {
                    *position = p.code().to_string();
                }
            }
        });
    let choices = hold_choices(position, *for_s, names);
    let shown = choices
        .iter()
        .find(|(c, _)| *c == *for_s)
        .map_or_else(String::new, |(_, w)| w.clone());
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan hold for", i))
        .selected_text(shown)
        .width(HOLD_FOR_W)
        .show_ui(ui, |ui| {
            for (c, w) in &choices {
                if ui.selectable_label(*for_s == *c, w).clicked() {
                    picked = Some(*c);
                }
            }
        });
    if let Some(c) = picked {
        *for_s = c;
    }
}

/// The Hold a Position step's length menu for a step holding `position`
/// with its length `now`: each length the menu offers, then until 24 h
/// after winding, with the words after the position on the step's
/// settings line ("for 2 h"); `now` too where it is none of those.
pub(super) fn hold_choices(
    position: &str,
    now: Option<f64>,
    names: position::Names,
) -> Vec<(Option<f64>, String)> {
    let short =
        CorePosition::parse(position).map_or_else(|| position.to_string(), |p| p.short_in(names));
    let words = |s: Option<f64>| {
        let full = words::settings_line(
            &Step::HoldAPosition {
                position: position.to_string(),
                for_s: s,
            },
            names,
        );
        full.strip_prefix(&format!("{short} "))
            .map_or_else(|| full.clone(), str::to_string)
    };
    let mut lengths: Vec<Option<f64>> = plan::HOLD_FOR_H
        .iter()
        .map(|h| Some(h * 3600.0))
        .chain(std::iter::once(None))
        .collect();
    if !lengths.contains(&now) {
        lengths.push(now);
    }
    lengths.into_iter().map(|s| (s, words(s))).collect()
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
