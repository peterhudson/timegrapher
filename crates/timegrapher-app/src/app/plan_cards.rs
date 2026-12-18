//! Settings › Test Plans (#3272, Hugh 199's spec, pick A): a card per
//! plan kept, 700 pt wide, up to three across, then New Plan's dashed
//! tile. A card's header holds the plan's name as a field and its caption;
//! then a row per step: its number, kind, settings, Until and the number
//! it needs, its own Settle and Each Position (a Dynamic Poise's Each
//! Stop), and ↑ ↓ ×; then Add Step, Duplicate and Delete Plan…. Every
//! change is kept at once in core's store ([`PlanStore`]); every word of
//! fact is core's ([`words`]).

use super::station_card::{dashed_outline, CARD_PAD};
use super::test_plan_pane::Plans;
use super::*;
use timegrapher_core::plan::{
    self,
    store::{same_name, PlanStore},
    words, Plan, RunDownPositions, Step, Until, Wind,
};
use timegrapher_core::session::Position as CorePosition;

/// A plan card's width, points, and the most across (Hugh 199).
const PLAN_CARD_W: f32 = 700.0;
const MOST_COLUMNS: usize = 3;
/// Between cards, across and down.
const CARD_GAP: f32 = 20.0;
/// New Plan's tile's height.
const NEW_TILE_H: f32 = 140.0;
/// The header's icon and the name's size.
const HEAD_ICON: f32 = 28.0;
const NAME_PT: f32 = 19.0;
/// A row's menus' and fields' widths, points.
const KIND_W: f32 = 130.0;
const SETTING_W: f32 = 120.0;
const POSITIONS_W: f32 = 150.0;
/// A step's number, and line 2's indent under the kind menu.
const ROW_NUMBER_W: f32 = 12.0;
const NUMBER_W: f32 = 40.0;
const NOTE_W: f32 = 170.0;
const TIMING_W: f32 = 48.0;

/// The plan name field's hover, and why an empty one isn't kept.
const NAME_HINT: &str = "The plan's name, as the Test Plan pane's Plan menu lists it";
const NEEDS_NAME: &str = "Give the plan a name";

/// Delete Plan…'s question's width, points.
const DELETE_W: f32 = 360.0;

/// What a card asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum CardAsk {
    /// The plan as changed, its name as it was.
    Changed(Plan),
    /// Its name typed anew.
    Rename(String),
    Duplicate,
    Delete,
}

impl Plans {
    /// `change` made to the plans kept, and the store as written kept; the
    /// error, under the card of the plan `name`, where it wasn't.
    pub(super) fn change<T>(
        &mut self,
        name: &str,
        change: impl FnOnce(&mut PlanStore) -> Result<T, String>,
    ) -> Option<T> {
        let Some(path) = self.path.clone() else {
            self.error = Some((name.to_string(), NO_SETTINGS_FOLDER.into()));
            return None;
        };
        match PlanStore::update_at(&path, change) {
            Ok((out, store)) => {
                self.error = None;
                self.keep(Ok(store));
                Some(out)
            }
            Err(e) => {
                self.error = Some((name.to_string(), e));
                None
            }
        }
    }
}

/// Why nothing can be kept: there is no settings folder.
const NO_SETTINGS_FOLDER: &str = "There is no settings folder to keep plans in";

impl TimegrapherApp {
    /// Settings › Test Plans: the cards, then New Plan's tile.
    pub(super) fn plans_page(&mut self, ui: &mut egui::Ui) {
        self.plans_follow_timings();
        if let Err(e) = &self.plans.kept {
            let pal = theme::pal(ui);
            let words = format!("Couldn't read the plans kept: {e}");
            ui.add(egui::Label::new(RichText::new(words).color(pal.text_secondary)).wrap());
            return;
        }
        let plans = self.plans.list().to_vec();
        let ctx = CardCtx {
            names: self.position_names,
            timings: self.plan_timings(),
            list: self.reserve_cycle_positions(&RunDownPositions::CycleList),
        };
        let room = ui.available_width();
        let cols = plan_columns(room);
        let w = card_width(room, cols);
        let lead = ((room - cols as f32 * w - CARD_GAP * (cols - 1) as f32) / 2.0).max(0.0);
        let cells: Vec<Option<&Plan>> = plans.iter().map(Some).chain([None]).collect();
        let mut asked = None;
        let mut new_plan = false;
        for (row, cells) in cells.chunks(cols).enumerate() {
            ui.horizontal_top(|ui| {
                ui.add_space(lead);
                ui.spacing_mut().item_spacing.x = CARD_GAP;
                for (k, cell) in cells.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        let Some(plan) = cell else {
                            new_plan = new_plan_tile(ui, w);
                            return;
                        };
                        let c = row * cols + k;
                        let error = (self.plans.error.as_ref())
                            .filter(|(p, _)| same_name(p, &plan.name))
                            .map(|(_, e)| e.as_str());
                        if let Some(a) = plan_card(ui, c, plan, w, &ctx, error) {
                            asked = Some((c, a));
                        }
                    });
                }
            });
            ui.add_space(CARD_GAP);
        }
        if let Some((c, a)) = asked {
            self.card_asked(&plans[c].name, a);
        }
        if new_plan {
            self.new_plan_pressed();
        }
    }

    /// The card of the plan `name` asked `a`.
    pub(super) fn card_asked(&mut self, name: &str, a: CardAsk) {
        match a {
            CardAsk::Changed(p) => {
                self.plans.change(name, |s| s.save(p, Some(name)));
            }
            CardAsk::Rename(to) => self.rename_plan(name, &to),
            CardAsk::Duplicate => {
                self.plans.change(name, |s| {
                    s.duplicate(name).ok_or("No such plan".to_string())
                });
            }
            CardAsk::Delete => self.plans.deleting = Some(name.to_string()),
        }
    }

    /// New Plan: a plan of one Positions Test at full wind with the app's
    /// Settle and Each Position, named as core names a new one.
    pub(super) fn new_plan_pressed(&mut self) {
        let step = kinds(self.plan_timings())[0].clone();
        let made = self.plans.change(words::NEW_PLAN_NAME, |s| {
            let name = s.free_name(words::NEW_PLAN_NAME);
            let plan = Plan {
                name: name.clone(),
                steps: vec![step],
            };
            s.save(plan, None).map(|()| name)
        });
        if made.is_some() && self.bench.test.plan.is_none() {
            self.bench.test.plan = made;
        }
    }

    /// The plan `was` renamed `to`: kept under its new name, and every
    /// bench that had it picked keeps it; or why not, under its card.
    pub(super) fn rename_plan(&mut self, was: &str, to: &str) {
        let to = to.trim().to_string();
        if to.is_empty() {
            self.plans.error = Some((was.to_string(), NEEDS_NAME.into()));
            return;
        }
        let named = to.clone();
        let kept = self.plans.change(was, |s| {
            let mut p = s.get(was).cloned().ok_or("No such plan")?;
            p.name = named;
            s.save(p, Some(was))
        });
        if kept.is_none() {
            return;
        }
        let had = |p: &Option<String>| p.as_deref().is_some_and(|p| same_name(p, was));
        for b in self.hidden.iter_mut().filter(|b| had(&b.test.plan)) {
            b.test.plan = Some(to.clone());
        }
        if had(&self.bench.test.plan) {
            self.bench.test.plan = Some(to);
        }
    }

    /// Delete Plan…'s question, asked once: the plan goes from the store,
    /// and its runs keep their own copy.
    pub(super) fn delete_plan_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = self.plans.deleting.clone() else {
            return;
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("delete plan")).show(ctx, |ui| {
            ui.set_max_width(DELETE_W);
            ui.add(egui::Label::new(words::delete_question(&name)).wrap());
            ui.add_space(12.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    theme::DialogButton::new(theme::Role::Destructive, "Delete Plan", "Delete it"),
                    theme::DialogButton::new(theme::Role::Cancel, "Cancel", "Keep the plan"),
                ],
            );
        });
        match choice {
            Some(0) => self.delete_plan_confirmed(),
            Some(_) => self.plans.deleting = None,
            None => {}
        }
    }

    /// Delete Plan answered: the plan asked about goes from the store.
    pub(super) fn delete_plan_confirmed(&mut self) {
        if let Some(name) = self.plans.deleting.take() {
            self.plans.change(&name, |s| Ok(s.remove(&name)));
        }
    }
}

/// How many plan cards fit across `room`: up to three of 700 pt.
pub(super) fn plan_columns(room: f32) -> usize {
    let fit = ((room + CARD_GAP) / (PLAN_CARD_W + CARD_GAP)).floor() as usize;
    fit.clamp(1, MOST_COLUMNS)
}

/// A card's width across `room` in `cols` columns: one card takes the
/// width; side by side, each is 700 pt and the row is centred (Hugh 199).
pub(super) fn card_width(room: f32, cols: usize) -> f32 {
    if cols <= 1 {
        return room;
    }
    PLAN_CARD_W.min((room - CARD_GAP * (cols - 1) as f32) / cols as f32)
}

/// What every card reads: position names, the app's timings for a step
/// added, and the Positions Test's list.
pub(super) struct CardCtx {
    pub(super) names: position::Names,
    pub(super) timings: (f64, f64),
    pub(super) list: Vec<CorePosition>,
}

/// New Plan's dashed tile; whether it was pressed.
fn new_plan_tile(ui: &mut egui::Ui, w: f32) -> bool {
    let pal = theme::pal(ui);
    let top = ui.cursor().min;
    let pressed = ui
        .vertical_centered(|ui| {
            ui.set_width(w);
            ui.set_min_height(NEW_TILE_H);
            ui.add_space(30.0);
            ui.label(RichText::new("+").size(32.0).color(pal.accent));
            ui.add_space(6.0);
            let r = ui
                .add(theme::secondary(ui, words::NEW_PLAN_NAME))
                .on_hover_text("Make a plan of one Positions Test, then change its steps");
            ui.add_space(30.0);
            r.clicked()
        })
        .inner;
    let rect = egui::Rect::from_min_max(top, egui::pos2(top.x + w, ui.min_rect().bottom()));
    dashed_outline(ui.painter(), rect, pal.text_tertiary);
    pressed
}

/// Plan `c`'s card, `w` wide, with `error` under its name; what it asked.
fn plan_card(
    ui: &mut egui::Ui,
    c: usize,
    plan: &Plan,
    w: f32,
    ctx: &CardCtx,
    error: Option<&str>,
) -> Option<CardAsk> {
    let mut asked = None;
    egui::Frame::new()
        .fill(theme::panel_fill(ui))
        .corner_radius(egui::CornerRadius::same(theme::CARD_RADIUS))
        .show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(a) = card_header(ui, c, plan, w, error) {
                asked = Some(a);
            }
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(CARD_PAD as i8, 8))
                .show(ui, |ui| {
                    ui.set_width(w - 2.0 * CARD_PAD);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let mut steps = plan.steps.clone();
                    let mut moved = None;
                    for (i, step) in steps.iter_mut().enumerate() {
                        if let Some(a) = step_row(ui, (c, i), step, plan, ctx) {
                            moved = Some((i, a));
                        }
                        ui.separator();
                    }
                    if let Some((i, a)) = moved {
                        ask_rows(&mut steps, i, a);
                    }
                    let foot = card_foot(ui, c, ctx.timings, &mut steps);
                    if steps != plan.steps {
                        let mut p = plan.clone();
                        p.steps = steps;
                        asked = Some(CardAsk::Changed(p));
                    }
                    if let Some(a) = foot {
                        asked = Some(a);
                    }
                });
        });
    asked
}

/// A card's grey header: the plan's icon, its name as a field (kept when
/// it loses focus), and its caption; `error` under them.
fn card_header(
    ui: &mut egui::Ui,
    c: usize,
    plan: &Plan,
    w: f32,
    error: Option<&str>,
) -> Option<CardAsk> {
    let pal = theme::pal(ui);
    let top = egui::CornerRadius {
        nw: theme::CARD_RADIUS,
        ne: theme::CARD_RADIUS,
        sw: 0,
        se: 0,
    };
    let mut asked = None;
    egui::Frame::new()
        .fill(pal.control)
        .corner_radius(top)
        .inner_margin(egui::Margin::symmetric(CARD_PAD as i8, 10))
        .show(ui, |ui| {
            ui.set_width(w - 2.0 * CARD_PAD);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::splat(HEAD_ICON), egui::Sense::hover());
                crate::icons::draw(ui.painter(), rect, Icon::Plan, pal.text_secondary);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    asked = name_field(ui, c, &plan.name);
                    ui.label(
                        RichText::new(words::plan_caption(plan))
                            .size(theme::CAPTION_PT)
                            .color(pal.text_secondary),
                    );
                    if let Some(e) = error {
                        ui.add(egui::Label::new(RichText::new(e).color(pal.bad)).wrap());
                    }
                });
            });
        });
    asked
}

/// Plan `c`'s name as a field: what is typed is kept when the field loses
/// focus or Return is pressed.
fn name_field(ui: &mut egui::Ui, c: usize, name: &str) -> Option<CardAsk> {
    let id = egui::Id::new(("plan card name", c, name));
    let mut typed: String = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| name.to_string());
    let r = ui
        .add(
            egui::TextEdit::singleline(&mut typed)
                .id(id.with("field"))
                .font(theme::display(NAME_PT))
                .frame(false)
                .margin(egui::Margin::ZERO)
                .desired_width(f32::INFINITY),
        )
        .on_hover_text(NAME_HINT);
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        return (typed.trim() != name).then_some(CardAsk::Rename(typed));
    }
    ui.data_mut(|d| d.insert_temp(id, typed));
    None
}

/// A card's foot: Add Step at the left (adding to `steps`), Duplicate and
/// Delete Plan… at the right.
fn card_foot(
    ui: &mut egui::Ui,
    c: usize,
    timings: (f64, f64),
    steps: &mut Vec<Step>,
) -> Option<CardAsk> {
    let mut asked = None;
    ui.horizontal(|ui| {
        let mut add = None;
        egui::ComboBox::from_id_salt(("plan card add step", c))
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
            steps.push(k);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Delete Plan…")
                .on_hover_text("Delete the plan; runs already made keep their copy")
                .clicked()
            {
                asked = Some(CardAsk::Delete);
            }
            if ui
                .button("Duplicate")
                .on_hover_text("Keep a copy of the plan, to change")
                .clicked()
            {
                asked = Some(CardAsk::Duplicate);
            }
        });
    });
    asked
}

/// Step row `(c, i)`, two lines (Hugh 199): its number, kind and setting
/// with ↑ ↓ × at the right; then, under the kind, a Cycle's Until and
/// its number or note, Settle and Each Position, wrapping only between
/// them on a card too narrow. Then any line core has for it. Gives the
/// button pressed.
fn step_row(
    ui: &mut egui::Ui,
    (c, i): (usize, usize),
    step: &mut Step,
    plan: &Plan,
    ctx: &CardCtx,
) -> Option<RowAsk> {
    let pal = theme::pal(ui);
    let n = plan.steps.len();
    let mut asked = None;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            asked = row_buttons(ui, (i, n, 1), ("step", "plan"), "×");
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let number = RichText::new(format!("{}", i + 1)).color(pal.text_secondary);
                ui.add_sized(
                    [ROW_NUMBER_W, ui.spacing().interact_size.y],
                    egui::Label::new(number),
                );
                step_kind_menu(ui, (c, i), step, ctx.timings);
                step_setting_menu(ui, (c, i), step, ctx.names);
            });
        });
    });
    // Line 2 is one line where Settle and Each Position fit after the
    // Until; else they go under it, together. Their width is the one
    // drawn last frame (a first guess before that).
    let timings_id = egui::Id::new(("plan step timings width", c, i));
    let timings_w =
        (ui.data(|d| d.get_temp::<f32>(timings_id))).unwrap_or_else(|| timings_width(ui, step));
    let verticals = verticals_of(step, &ctx.list);
    let mut under = false;
    ui.horizontal(|ui| {
        ui.add_space(ROW_NUMBER_W + ui.spacing().item_spacing.x);
        if let Step::Cycle { until, note, .. } = step {
            until_group(ui, (c, i), until, note, verticals);
        }
        under = ui.available_width() < timings_w;
        if !under {
            drawn_timings(ui, (c, i), step, timings_id);
        }
    });
    if under {
        ui.horizontal(|ui| {
            ui.add_space(ROW_NUMBER_W + ui.spacing().item_spacing.x);
            drawn_timings(ui, (c, i), step, timings_id);
        });
    }
    for line in row_lines(plan, i, ctx) {
        ui.add(
            egui::Label::new(
                RichText::new(line)
                    .size(theme::CAPTION_PT)
                    .color(pal.text_secondary),
            )
            .wrap(),
        );
    }
    asked
}

/// [`timing_fields`], its drawn width kept under `id` for the next frame.
fn drawn_timings(ui: &mut egui::Ui, (c, i): (usize, usize), step: &mut Step, id: egui::Id) {
    let from = ui.cursor().min.x;
    timing_fields(ui, (c, i), step);
    let w = ui.cursor().min.x - from;
    ui.data_mut(|d| d.insert_temp(id, w));
}

/// Whether a Cycle `step`'s Until reads verticals (its menu's words),
/// its positions read with the Positions Test's `list` (Vernon 357).
pub(super) fn verticals_of(step: &Step, list: &[CorePosition]) -> bool {
    let Step::Cycle { positions, .. } = step else {
        return false;
    };
    plan::until::reads_verticals(&positions.positions(CorePosition::CH, list))
}

/// The lines core has under step `i`: a 24 Hours After step's, and a
/// fall's that has no full-wind visit before it.
fn row_lines(plan: &Plan, i: usize, ctx: &CardCtx) -> Vec<String> {
    let holds = words::holds_line(plan, i);
    let reference =
        plan::needs_reference(plan, i, &ctx.list).map(|p| words::needs_reference(p, ctx.names));
    holds.into_iter().chain(reference).collect()
}

/// Row `(c, i)`'s Settle and Each Position (a Dynamic Poise's Each Stop)
/// fields, seconds.
fn timing_fields(ui: &mut egui::Ui, (c, i): (usize, usize), step: &mut Step) {
    let (mut settle, mut each) = step.timings();
    let each_name = each_name(step);
    ui.label("Settle");
    let a = fields::entry(
        ui,
        &format!("plan {c} step {i} settle"),
        &mut settle,
        guided::SETTLE_RANGE,
        &DURATION,
        TIMING_W,
    );
    ui.label(each_name);
    let b = fields::entry(
        ui,
        &format!("plan {c} step {i} each"),
        &mut each,
        guided::MEASURE_RANGE,
        &DURATION,
        TIMING_W,
    );
    if a || b {
        *step = step.clone().timed(settle, each);
    }
}

/// The name of a step's time in each position: Each Stop for a Dynamic
/// Poise.
fn each_name(step: &Step) -> &'static str {
    match step {
        Step::DynamicPoise { .. } => "Each Stop",
        _ => "Each Position",
    }
}

/// How wide Settle and Each Position are drawn, with their fields.
fn timings_width(ui: &mut egui::Ui, step: &Step) -> f32 {
    let field = TIMING_W + 2.0 * ui.spacing().button_padding.x;
    let gap = ui.spacing().item_spacing.x;
    text_width(ui, "Settle") + text_width(ui, each_name(step)) + 2.0 * field + 4.0 * gap
}

/// Row `(c, i)`'s step kind menu: a kind picked anew starts as [`kinds`]
/// has it, keeping the step's own Settle and Each Position.
fn step_kind_menu(ui: &mut egui::Ui, (c, i): (usize, usize), step: &mut Step, app: (f64, f64)) {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan step kind", c, i))
        .selected_text(words::step_name(step))
        .width(KIND_W)
        .show_ui(ui, |ui| {
            for k in kinds(app) {
                let same = std::mem::discriminant(&k) == std::mem::discriminant(step);
                if ui.selectable_label(same, words::step_name(&k)).clicked() && !same {
                    picked = Some(k);
                }
            }
        });
    if let Some(k) = picked {
        let (settle, each) = step.timings();
        *step = k.timed(settle, each);
    }
}

/// The step kinds, as the kind menu and Add Step offer them, each as it
/// starts: with the app's Settle and Each Position now, `timings`.
pub(super) fn kinds(timings: (f64, f64)) -> [Step; 3] {
    let (settle_s, each_s) = timings;
    [
        Step::positions_test(Wind::FullWind),
        Step::dynamic_poise(plan::POISE_STOPS[0]),
        Step::cycle(RunDownPositions::Current, Until::Stops),
    ]
    .map(|s| s.timed(settle_s, each_s))
}

/// The settings a test step of `step`'s kind may take, as its setting
/// menu offers them, keeping its timings; a Cycle has menus of its own.
fn settings_of(step: &Step) -> Vec<Step> {
    let (settle_s, each_s) = step.timings();
    let steps: Vec<Step> = match step {
        Step::PositionsTest { .. } => [Wind::FullWind, Wind::DayAfter]
            .map(Step::positions_test)
            .to_vec(),
        Step::DynamicPoise { .. } => plan::POISE_STOPS.map(Step::dynamic_poise).to_vec(),
        Step::Cycle { .. } => Vec::new(),
    };
    steps
        .into_iter()
        .map(|s| s.timed(settle_s, each_s))
        .collect()
}

/// Row `(c, i)`'s setting menu: a test's wind or stops, or a Cycle's
/// positions.
fn step_setting_menu(
    ui: &mut egui::Ui,
    (c, i): (usize, usize),
    step: &mut Step,
    names: position::Names,
) {
    if let Step::Cycle { positions, .. } = step {
        return positions_menu(ui, (c, i), positions, names);
    }
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan step setting", c, i))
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

/// A Cycle's positions menu, in core's words for a Cycle row, as wide
/// as its widest item so none is cut (Hugh 199).
fn positions_menu(
    ui: &mut egui::Ui,
    (c, i): (usize, usize),
    positions: &mut RunDownPositions,
    names: position::Names,
) {
    let choices = position_choices();
    let widest = (choices.iter().chain([&*positions]))
        .map(|p| text_width(ui, &words::cycle_positions(p, names)))
        .fold(POSITIONS_W, f32::max);
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan cycle positions", c, i))
        .selected_text(words::cycle_positions(positions, names))
        .width(widest + ui.spacing().icon_width + ui.spacing().item_spacing.x)
        .show_ui(ui, |ui| {
            for p in choices {
                let w = words::cycle_positions(&p, names);
                if ui.selectable_label(p == *positions, w).clicked() {
                    picked = Some(p);
                }
            }
        });
    if let Some(p) = picked {
        *positions = p;
    }
}

/// A Cycle's Until menu, then its number and unit or Continue's note.
fn until_group(
    ui: &mut egui::Ui,
    (c, i): (usize, usize),
    until: &mut Until,
    note: &mut String,
    verticals: bool,
) {
    let menu_w = until_menu_width(ui, *until, verticals);
    until_menu(ui, (c, i), until, verticals, menu_w);
    until_value(ui, (c, i), until, note);
}

/// The Until menu's width: its words and its arrow, so line 2 keeps
/// room for Settle and Each Position.
fn until_menu_width(ui: &mut egui::Ui, until: Until, verticals: bool) -> f32 {
    let words = words::until_kind(until, verticals);
    text_width(ui, words) + ui.spacing().icon_width + ui.spacing().item_spacing.x
}

/// A Cycle's Until menu, `w` wide, core's items in core's order.
fn until_menu(
    ui: &mut egui::Ui,
    (c, i): (usize, usize),
    until: &mut Until,
    verticals: bool,
    w: f32,
) {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("plan cycle until", c, i))
        .selected_text(words::until_kind(*until, verticals))
        .width(w)
        .show_ui(ui, |ui| {
            for item in words::until_items(*until, verticals) {
                let Some((u, w)) = item else {
                    ui.separator();
                    continue;
                };
                if ui.selectable_label(u.same_kind(*until), w).clicked() {
                    picked = Some(u);
                }
            }
        });
    if let Some(u) = picked {
        *until = u;
    }
}

/// The number an Until takes, and its unit; or Continue's note.
fn until_value(ui: &mut egui::Ui, (c, i): (usize, usize), until: &mut Until, note: &mut String) {
    if *until == Until::Continue {
        ui.add(
            egui::TextEdit::singleline(note)
                .id_salt(("plan cycle note", c, i))
                .hint_text("Rewind it fully")
                .desired_width(NOTE_W),
        )
        .on_hover_text("What the plan shows while it waits for Continue");
        return;
    }
    let (Some(mut v), Some(unit), Some(range)) = (
        until.value(),
        words::until_unit(*until),
        until.value_range(),
    ) else {
        return;
    };
    if fields::entry(
        ui,
        &format!("plan {c} step {i} until"),
        &mut v,
        range,
        &MS,
        NUMBER_W,
    ) {
        *until = until.with_value(v);
    }
    ui.label(unit);
}

/// How wide `text` is drawn in the body font.
fn text_width(ui: &mut egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.into(), font, egui::Color32::WHITE)
            .size()
            .x
    })
}

/// Whether a row of `n` may be taken out, where `least` must stay: a
/// plan keeps one step, as core's check asks (Vernon 357).
pub(super) fn row_can_go(n: usize, least: usize) -> bool {
    n > least
}

/// What a row's buttons asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RowAsk {
    Up,
    Down,
    Remove,
}

/// Row `i` of `rows` moved up, down or taken out, as a row's ↑, ↓ and
/// Remove ask: a plan's steps, My List's stops.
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

/// Row `i` of `n`'s ↑, ↓ and Remove (labelled `remove`), their hovers
/// naming a row `what` ("step") of `of` ("plan").
pub(super) fn row_buttons(
    ui: &mut egui::Ui,
    (i, n, least): (usize, usize, usize),
    (what, of): (&str, &str),
    remove: &str,
) -> Option<RowAsk> {
    let mut asked = None;
    let removable = row_can_go(n, least);
    let remove_hint = if removable {
        format!("Take the {what} out of the {of}")
    } else {
        format!("A {of} keeps at least one {what}")
    };
    // Drawn right to left on a card, left to right in a list.
    let mut buttons = vec![
        (RowAsk::Up, "↑", format!("Move the {what} up"), i > 0),
        (
            RowAsk::Down,
            "↓",
            format!("Move the {what} down"),
            i + 1 < n,
        ),
        (RowAsk::Remove, remove, remove_hint, removable),
    ];
    if ui.layout().prefer_right_to_left() {
        buttons.reverse();
    }
    ui.horizontal(|ui| {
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
