//! Settings › Test Plans (#3272, Hugh 199's spec, pick A): a card per
//! plan kept, at least 700 pt wide, in the shared masonry grid of
//! `settings_cards` (up to three across), then New Plan's dashed
//! tile. A card's header holds the plan's name as a field and its caption;
//! then a row per step: its number, kind, settings (a Pause's message
//! under them, #4789), Until and the number
//! it needs, its own Settle and Each Position (a Dynamic Poise's Each
//! Stop), and ↑ ↓ ×; then Add Step, Duplicate and Delete Plan…. Every
//! change is kept at once in core's store ([`PlanStore`]); every word of
//! fact is core's ([`words`]).

use super::settings_cards::{self, CARD_GAP, CARD_PAD};
use super::station_card::dashed_outline;
use super::test_plan_pane::Plans;
use super::*;
use timegrapher_core::plan::{
    self, picks,
    store::{same_name, PlanStore},
    words, Plan, RunDownPositions, Step, Until, Wind,
};
use timegrapher_core::session::Position as CorePosition;

/// A plan card's least width, points (Hugh 199): the grid has as many
/// columns as fit at this ([`settings_cards::card_grid`]).
const PLAN_CARD_W: f32 = 700.0;
/// New Plan's tile's height.
const NEW_TILE_H: f32 = 140.0;
/// A row's menus' and fields' widths, points.
const KIND_W: f32 = 130.0;
const SETTING_W: f32 = 120.0;
/// The gap within line 2's groups, label to field; twice it between groups
/// (Hugh 199).
const LINE_2_GAP: f32 = 8.0;
/// A step's number, and line 2's indent under the kind menu.
const ROW_NUMBER_W: f32 = 12.0;
const NUMBER_W: f32 = 48.0;
const NOTE_W: f32 = 120.0;
const PAUSE_W: f32 = 160.0;
/// A time typed or picked: as much room for its text as a number's box, and
/// the ⏷.
const TIME_W: f32 = NUMBER_W + fields::COMBO_CHROME_W;

/// A Cycle's Each Position times offered, seconds: it turns the watch for
/// hours or days, so longer ones than a test's ([`MEASURES`]).
const CYCLE_EACHES: [f64; 7] = [60.0, 120.0, 300.0, 600.0, 1200.0, 1800.0, 3600.0];
/// Hours offered for a Cycle's Until.
const CYCLE_HOURS: [f64; 9] = [1.0, 2.0, 4.0, 8.0, 12.0, 24.0, 36.0, 48.0, 72.0];

const TIME_HINT: &str = "Type a time, such as 90 s or 5 min, or pick one with ⏷";
const HOURS_HINT: &str = "Type a time, such as 36 h or 30 min, or pick one with ⏷";

/// The picker's hover on a step with no positions yet.
const PICK_HINT: &str = "The positions the stand turns the watch through in this step";
/// A Pause's message with nothing typed, and its Full Wind's hover.
const PAUSE_NOTE_HINT: &str = "Your message, shown when the plan pauses";
const FULL_WIND_HINT: &str =
    "The plan asks for a full wind, and the hours after winding start again at Resume";
/// The plan name field's hover, and why an empty one isn't kept.
const NAME_HINT: &str = "The plan's name, as the Test Plan pane's Plan menu lists it";
const NEEDS_NAME: &str = "Give the plan a name";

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
        match PlanStore::update_filled(&path, &self.test_positions, change) {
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
        };
        let mut asked = None;
        let mut new_plan = false;
        let id = egui::Id::new("plan cards");
        settings_cards::card_grid(ui, id, PLAN_CARD_W, plans.len() + 1, |ui, c, w| {
            let Some(plan) = plans.get(c) else {
                new_plan = new_plan_tile(ui, w);
                return;
            };
            let error = (self.plans.error.as_ref())
                .filter(|(p, _)| same_name(p, &plan.name))
                .map(|(_, e)| e.as_str());
            if let Some(a) = plan_card(ui, c, plan, w, &ctx, error) {
                asked = Some((c, a));
            }
        });
        ui.add_space(CARD_GAP);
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
            ui.set_max_width(theme::DELETE_W);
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

/// What every card reads: position names, and the app's timings for a step
/// added.
pub(super) struct CardCtx {
    pub(super) names: position::Names,
    pub(super) timings: (f64, f64),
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
    settings_cards::card_frame(ui, w, |ui| {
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
                    p.settle_pauses();
                    asked = Some(CardAsk::Changed(p));
                }
                if let Some(a) = foot {
                    asked = Some(a);
                }
            });
    });
    asked
}

/// A card's header, grey (a plan has no colour shown elsewhere, Hugh
/// 211): the plan's icon, its name to edit with a pencil after it (kept
/// when it loses focus), and its caption; `error` under them.
fn card_header(
    ui: &mut egui::Ui,
    c: usize,
    plan: &Plan,
    w: f32,
    error: Option<&str>,
) -> Option<CardAsk> {
    let pal = theme::pal(ui);
    settings_cards::card_head(ui, w, pal.control, |ui| {
        let mut asked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            settings_cards::head_icon(ui, Icon::Plan);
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
        asked
    })
}

/// Plan `c`'s name to edit, with a pencil after it
/// ([`settings_cards::name_field`]): what is typed is kept when the field
/// loses focus or Return is pressed.
fn name_field(ui: &mut egui::Ui, c: usize, name: &str) -> Option<CardAsk> {
    let id = egui::Id::new(("plan card name", c, name));
    let mut typed: String = ui
        .data(|d| d.get_temp(id))
        .unwrap_or_else(|| name.to_string());
    let w = ui.available_width();
    let r = settings_cards::name_field(ui, id.with("field"), &mut typed, "", NAME_HINT, w);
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
/// its number or note, Settle and Each Position. Then any line core has
/// for it. Gives the button pressed.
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
                step_setting_menu(ui, (c, i), step, plan, ctx.names);
            });
        });
    });
    // Line 2, one line under the kind: a Cycle's Until, then Settle and
    // Each Position.
    let verticals = verticals_of(step);
    // Under the kind: line 1's own spacing, taken before line 2's.
    let indent = ROW_NUMBER_W + ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = LINE_2_GAP;
        // As tall as its time fields from the start, so the menu and labels
        // before one are centred on it.
        ui.set_min_height(theme::CONTROL_H);
        ui.add_space(indent);
        match step {
            Step::Pause { note, .. } => return pause_note(ui, (c, i), note),
            Step::Cycle { until, note, .. } => until_group(ui, (c, i), until, note, verticals),
            _ => {}
        }
        // One position is held throughout, so its times say nothing (#3706):
        // each of a Cycle's paused before each is.
        if plan.paused_each(i) {
            ui.label(words::IN_EACH_POSITION);
        } else if !step.one_position() {
            timing_fields(ui, (c, i), step);
        }
    });
    for line in words::card_lines(plan, i, ctx.names) {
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

/// Whether a Cycle `step`'s Until reads verticals (its menu's words).
pub(super) fn verticals_of(step: &Step) -> bool {
    let Step::Cycle { positions, .. } = step else {
        return false;
    };
    plan::until::reads_verticals(&positions.positions(CorePosition::CH))
}

/// Pause row `(c, i)`'s message, across the card. Kept as it is typed, so
/// never longer than core takes, and a tab pasted in is a space.
pub(super) fn pause_note(ui: &mut egui::Ui, (c, i): (usize, usize), note: &mut String) {
    let field = ui.add(
        egui::TextEdit::singleline(note)
            .id_salt(("plan pause note", c, i))
            .hint_text(PAUSE_NOTE_HINT)
            .char_limit(plan::pause::NOTE_MAX)
            .desired_width(ui.available_width()),
    );
    if field.changed() {
        *note = note.replace(char::is_control, " ");
    }
}

/// Pause row `(c, i)`'s settings: when it pauses, to choose where a Cycle
/// through several positions comes next, and Full Wind.
fn pause_settings(ui: &mut egui::Ui, (c, i): (usize, usize), step: &mut Step, plan: &Plan) {
    let Step::Pause {
        full_wind, each, ..
    } = step
    else {
        return;
    };
    if plan.can_pause_each(i) {
        egui::ComboBox::from_id_salt(("plan pause each", c, i))
            .selected_text(words::pause_kind(*each))
            .width(PAUSE_W)
            .show_ui(ui, |ui| {
                for e in [false, true] {
                    ui.selectable_value(each, e, words::pause_kind(e));
                }
            });
    }
    ui.checkbox(full_wind, words::wind_name(Wind::FullWind))
        .on_hover_text(FULL_WIND_HINT);
}

/// Row `(c, i)`'s Settle and Each Position (a Dynamic Poise's Each Stop)
/// fields, seconds.
fn timing_fields(ui: &mut egui::Ui, (c, i): (usize, usize), step: &mut Step) {
    let (mut settle, mut each) = step.timings();
    let each_name = each_name(step);
    let eaches: &[f64] = match step {
        Step::Cycle { .. } => &CYCLE_EACHES,
        _ => &MEASURES,
    };
    // 8 within a group, 16 between groups (Hugh 199): none before
    // Settle where it starts the line.
    if matches!(step, Step::Cycle { .. }) {
        ui.add_space(LINE_2_GAP);
    }
    ui.label("Settle");
    let id = format!("plan {c} step {i} settle");
    let times = (&DURATION, &SETTLES[..], TIME_HINT);
    let a = time_field(ui, &id, &mut settle, guided::SETTLE_RANGE, times);
    ui.add_space(LINE_2_GAP);
    ui.label(each_name);
    let id = format!("plan {c} step {i} each");
    let times = (&DURATION, eaches, TIME_HINT);
    let b = time_field(ui, &id, &mut each, guided::MEASURE_RANGE, times);
    if a || b {
        *step = step.clone().timed(settle, each);
    }
}

/// A time typed, or picked from the common ones its ⏷ lists, as the Paper
/// Strip's Length is ([`fields::combo`]); whether it changed.
fn time_field(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    (format, options, hint): (&Format, &[f64], &str),
) -> bool {
    let show = format.show;
    let (field, changed) = fields::combo(ui, id, value, range, format, options, show, "", TIME_W);
    field.on_hover_text(hint);
    changed
}

/// The name of a step's time in each position: Each Stop for a Dynamic
/// Poise.
fn each_name(step: &Step) -> &'static str {
    match step {
        Step::DynamicPoise { .. } => "Each Stop",
        _ => "Each Position",
    }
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
    // A Pause has none to keep.
    if let Some(k) = picked {
        let timings = if step.is_pause() { app } else { step.timings() };
        *step = k.timed(timings.0, timings.1);
    }
}

/// The step kinds, as the kind menu and Add Step offer them, each as it
/// starts: with the app's Settle and Each Position now, `timings`.
pub(super) fn kinds(timings: (f64, f64)) -> [Step; 4] {
    let (settle_s, each_s) = timings;
    [
        Step::positions_test(Wind::FullWind),
        Step::dynamic_poise(),
        Step::cycle(RunDownPositions::CycleSix, Until::Stops),
        Step::pause(),
    ]
    .map(|s| s.timed(settle_s, each_s))
}

/// Row `(c, i)`'s settings on line 1: a Positions Test's wind, then the
/// picker of its positions, or for 24 Hours After whose they are; a
/// Cycle's picker. A Dynamic Poise has no choice: its eight stops, as
/// words (#3284).
fn step_setting_menu(
    ui: &mut egui::Ui,
    (c, i): (usize, usize),
    step: &mut Step,
    plan: &Plan,
    names: position::Names,
) {
    match step {
        Step::DynamicPoise { .. } => {
            // At the menus' left, its words where a menu's would start
            // (Hugh 199 and Walter on #3287).
            let size = egui::vec2(SETTING_W, ui.spacing().interact_size.y);
            let layout = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(size, layout, |ui| {
                ui.add_space(ui.spacing().button_padding.x);
                ui.label(words::settings_line(step, names));
            });
            return;
        }
        Step::Pause { .. } => return pause_settings(ui, (c, i), step, plan),
        Step::PositionsTest { .. } => wind_menu(ui, (c, i), step),
        Step::Cycle { .. } => {}
    }
    if let Some(line) = words::positions_of_step(plan, i) {
        let pal = theme::pal(ui);
        ui.label(RichText::new(line).color(pal.text_secondary));
        return;
    }
    let Some(ps) = step.own_positions().map(RunDownPositions::picked) else {
        return;
    };
    let id = egui::Id::new(("plan step positions", c, i));
    let shown = picks::button(&ps, names);
    let hover = if ps.is_empty() {
        PICK_HINT.into()
    } else {
        picks::hover(&ps, names)
    };
    if let Some(ps) = position_picker::picker(ui, id, (&shown, &hover), (&ps, names), |_| {}) {
        step.set_positions(picks::kept(&ps));
    }
}

/// Row `(c, i)`'s wind menu, a Positions Test's: picked anew, the step
/// keeps its timings.
fn wind_menu(ui: &mut egui::Ui, (c, i): (usize, usize), step: &mut Step) {
    let Step::PositionsTest { wind, .. } = *step else {
        return;
    };
    let mut picked = wind;
    egui::ComboBox::from_id_salt(("plan step setting", c, i))
        .selected_text(words::wind_name(wind))
        .width(SETTING_W)
        .show_ui(ui, |ui| {
            for w in [Wind::FullWind, Wind::DayAfter] {
                ui.selectable_value(&mut picked, w, words::wind_name(w));
            }
        });
    if picked != wind {
        let (settle_s, each_s) = step.timings();
        *step = Step::positions_test(picked).timed(settle_s, each_s);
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

/// The number an Until takes, its unit in its box so the two read as one
/// (#3706), and any words after it; or Continue's note.
fn until_value(ui: &mut egui::Ui, (c, i): (usize, usize), until: &mut Until, note: &mut String) {
    if *until == Until::Continue {
        ui.add(
            egui::TextEdit::singleline(note)
                .id_salt(("plan cycle note", c, i))
                .hint_text("Note the dial time")
                .desired_width(NOTE_W),
        )
        .on_hover_text(if note.is_empty() {
            "What the plan shows while it waits for Continue"
        } else {
            note.as_str()
        });
        return;
    }
    let (Some(mut v), Some(range)) = (until.value(), until.value_range()) else {
        return;
    };
    let id = format!("plan {c} step {i} until");
    let changed = match until {
        Until::ForH { .. } | Until::HoursAfterWind { .. } => {
            let times = (&HOURS, &CYCLE_HOURS[..], HOURS_HINT);
            time_field(ui, &id, &mut v, range, times)
        }
        _ => fields::entry(ui, &id, &mut v, range, &DEGREES, NUMBER_W),
    };
    if changed {
        *until = until.with_value(v);
    }
    if let Some(after) = words::until_after(*until) {
        ui.label(after);
    }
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
/// Remove ask: a plan's steps.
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
