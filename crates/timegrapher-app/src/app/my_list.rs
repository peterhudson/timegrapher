//! My List (#3062, pick 3A; step A1c): the stops a Positions Test of
//! the user's own measures, in their order, kept in the settings. The
//! Edit My List sheet lists them, each with its name and under it
//! "Position" or "Typed: tilt <t>°, rotation <r>°"; ↑, ↓ and Remove move
//! and take them out; Add a Position and Add Angles… add them; Save List
//! keeps them. Typed angles are core's [`Stop::typed`], refused as they
//! are entered when the station's stand can't reach them, in the words a
//! turn to them would refuse them with ([`Turner::reaches`]). A test of
//! a list holding typed angles needs a stand on the station, which turns
//! the watch to them (step A1d2).

use super::plan_cards::{ask_rows, row_buttons, RowAsk};
use super::*;
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::stop::Stop;

/// The sheet's first line (the spec's words).
pub(super) const FIRST_LINE: &str =
    "The stops a Positions Test measures, in this order. Typed angles need a stand.";
/// Add Angles…'s hover, greyed, with no stand on the station.
pub(super) const NEEDS_STAND: &str = "Typed angles need a stand: set one up on this station first";
/// The hover on a position Add a Position offers that the list holds.
pub(super) const ALREADY_IN: &str = "Already in the list";
/// The My List choice's hover, greyed, with no stops in the list.
pub(super) const EMPTY: &str = "My List has no stops yet: Edit My List… adds them";
/// The My List choice's hover and the sheet's second line, where the
/// settings hold a list this build can't read (Felix 49).
pub(super) const UNREAD: &str =
    "My List was saved by a later version of the app and can't be read \
     here. Saving a list here replaces it.";

/// The sheet's width, points.
const SHEET_W: f32 = 520.0;
/// The width of a row's name and kind, points: the sheet's less the
/// number and the ↑, ↓ and Remove buttons (Hugh 168).
pub(super) const ROW_TEXT_W: f32 = 320.0;
/// Add Angles…'s fields' widths, points.
const NAME_W: f32 = 180.0;
const ANGLE_W: f32 = 60.0;

/// My List, and its sheet while it is open.
#[derive(Default)]
pub(super) struct MyList {
    /// The stops, as kept in the settings.
    pub(super) stops: Vec<Stop>,
    /// The list as the settings kept it, where this build can't read it:
    /// written back as it was until a list is saved here, so a later
    /// build's list is never lost (Felix 49).
    unread: Option<serde_json::Value>,
    pub(super) sheet: Option<Sheet>,
}

impl MyList {
    /// My List as the settings keep it: its stops, or, where this build
    /// can't read them, none, the list kept as it was.
    pub(super) fn of_kept(kept: serde_json::Value) -> MyList {
        if kept.is_null() {
            return MyList::default();
        }
        match serde_json::from_value(kept.clone()) {
            Ok(stops) => MyList {
                stops,
                ..MyList::default()
            },
            Err(_) => MyList {
                unread: Some(kept),
                ..MyList::default()
            },
        }
    }

    /// My List for the settings: as it was kept where this build couldn't
    /// read it and no list was saved here since, else its stops.
    pub(super) fn kept(&self) -> serde_json::Value {
        self.unread.clone().unwrap_or_else(|| {
            serde_json::to_value(&self.stops).unwrap_or(serde_json::Value::Array(Vec::new()))
        })
    }

    /// Whether the settings hold a list this build can't read.
    pub(super) fn unread(&self) -> bool {
        self.unread.is_some()
    }

    /// What keeps a Positions Test of My List from running, if anything:
    /// a list this build can't read, no stops, or typed angles with no
    /// stand on the station (`stand`) to turn the watch to them.
    pub(super) fn lack(&self, stand: bool) -> Option<Lack> {
        if self.unread() {
            Some(Lack::Unread)
        } else if self.stops.is_empty() || guided::Test::of_stops(&self.stops).is_none() {
            Some(Lack::Empty)
        } else if !stand && self.stops.iter().any(|s| matches!(s, Stop::Typed { .. })) {
            Some(Lack::Stand)
        } else {
            None
        }
    }

    /// Why My List is greyed in the Positions menu, its hover, if it is,
    /// with or without a `stand` on the station.
    pub(super) fn why_not(&self, stand: bool) -> Option<&'static str> {
        self.lack(stand).map(|l| match l {
            Lack::Unread => UNREAD,
            Lack::Empty => EMPTY,
            Lack::Stand => NEEDS_STAND,
        })
    }

    /// Its hover in the Positions choice: its stops in `names`, in order,
    /// as the six's and ten's hovers list their codes.
    pub(super) fn hint(&self, names: position::Names, stand: bool) -> String {
        if let Some(why) = self.why_not(stand) {
            return why.to_string();
        }
        let shown: Vec<String> = self.stops.iter().map(|s| short_of(s, names)).collect();
        format!("The stops of My List, in this order: {}", shown.join(", "))
    }
}

/// What keeps a Positions Test of My List from running.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Lack {
    /// The settings hold a list this build can't read.
    Unread,
    Empty,
    /// It holds typed angles, and the station has no stand to turn the
    /// watch to them.
    Stand,
}

impl Lack {
    /// The status line when a list saved while picked can't run, and
    /// the menu goes back to Six (Hugh 168).
    pub(super) fn set_six(self) -> &'static str {
        match self {
            Lack::Stand => {
                "My List holds typed angles, which need a stand, so the Positions Test is set to Six"
            }
            Lack::Empty | Lack::Unread => "My List is empty, so the Positions Test is set to Six",
        }
    }

    /// The status line when a test of My List didn't start (Hugh 168).
    pub(super) fn not_started(self) -> &'static str {
        match self {
            Lack::Stand => "The test didn't start: typed angles need a stand on this station",
            Lack::Empty | Lack::Unread => "The test didn't start: My List is empty",
        }
    }
}

/// Its name in the Positions menu, for a list of `n` stops: "My List
/// (5)".
pub(super) fn name_of(n: usize) -> String {
    format!("My List ({n})")
}

/// A stop's short name in `names`: a position's code, typed angles' own
/// name.
fn short_of(stop: &Stop, names: position::Names) -> String {
    match stop.position().and_then(position::Position::of_core) {
        Some(p) => p.code_in(names).to_string(),
        None => stop.label_in(names),
    }
}

/// The Edit My List sheet's list as it is being changed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Sheet {
    pub(super) stops: Vec<Stop>,
    /// Add Angles…'s fields, while they are open.
    pub(super) angles: Option<Angles>,
}

/// Add Angles…'s fields as typed, and why the last Add didn't add them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Angles {
    pub(super) name: String,
    pub(super) tilt: String,
    pub(super) rotation: String,
    pub(super) error: Option<String>,
}

impl Sheet {
    /// The sheet on `stops`, as kept.
    pub(super) fn of(stops: &[Stop]) -> Sheet {
        Sheet {
            stops: stops.to_vec(),
            angles: None,
        }
    }

    /// Whether the list holds named position `p`: Add a Position offers
    /// each once.
    pub(super) fn holds(&self, p: position::Position) -> bool {
        self.stops.iter().any(|s| *s == p.core())
    }

    /// Add a Position: `p` at the end, where the list doesn't hold it.
    pub(super) fn add_position(&mut self, p: position::Position) {
        if !self.holds(p) {
            self.stops.push(p.core().into());
        }
    }

    /// Add Angles…'s Add: the typed angles, named and trimmed, at the
    /// end, once core takes them ([`Stop::typed`]), no other row has
    /// their name, and `reach` (the station's stand's limits) reaches
    /// them; or why not, kept under the fields.
    pub(super) fn add_angles(&mut self, reach: impl Fn(&Stop) -> Result<(), String>) {
        let Some(a) = self.angles.as_mut() else {
            return;
        };
        let stop =
            Stop::typed(a.name.trim(), angle_of(&a.tilt), angle_of(&a.rotation)).and_then(|stop| {
                match &stop {
                    Stop::Typed { name, .. }
                        if self.stops.iter().any(|s| same_typed_name(s, name)) =>
                    {
                        Err(format!(
                            "\u{201c}{name}\u{201d} is in the list already: give the typed angles \
                         another name"
                        ))
                    }
                    _ => reach(&stop).map(|()| stop),
                }
            });
        match stop {
            Ok(stop) => {
                self.stops.push(stop);
                self.angles = None;
            }
            Err(e) => a.error = Some(capitalised(&e)),
        }
    }

    /// Row `i` moved up, down or taken out.
    pub(super) fn ask_row(&mut self, i: usize, a: RowAsk) {
        ask_rows(&mut self.stops, i, a);
    }
}

/// Core's refusal as the sheet shows it alone under the fields, its first
/// letter capitalised (Hugh 168).
fn capitalised(words: &str) -> String {
    let mut c = words.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Whether `stop` is typed angles named `name`, case and spaces aside.
fn same_typed_name(stop: &Stop, name: &str) -> bool {
    matches!(stop, Stop::Typed { name: n, .. } if n.trim().eq_ignore_ascii_case(name.trim()))
}

/// An angle as typed, "30", "-12.5", "−12.5°": NaN where it is no
/// number, which core refuses in its own words.
pub(super) fn angle_of(typed: &str) -> f64 {
    let t = typed
        .trim()
        .trim_end_matches('°')
        .trim()
        .replace('\u{2212}', "-");
    t.parse().unwrap_or(f64::NAN)
}

impl TimegrapherApp {
    /// Edit My List… pressed: the sheet on the list as kept.
    pub(super) fn edit_my_list(&mut self) {
        self.my_list.sheet = Some(Sheet::of(&self.my_list.stops));
    }

    /// The Edit My List sheet, while it is open.
    pub(super) fn my_list_dialog(&mut self, ctx: &egui::Context) {
        let names = self.position_names;
        let stand = self.station().stand.clone();
        let unread = self.my_list.unread();
        let Some(sheet) = self.my_list.sheet.as_mut() else {
            return;
        };
        let mut choice = None;
        let mut fields = Fields::None;
        theme::sheet(egui::Id::new("edit my list")).show(ctx, |ui| {
            ui.set_width(SHEET_W);
            (choice, fields) = sheet_body(ui, sheet, names, (stand.is_some(), unread));
        });
        if fields == Fields::Cancel {
            sheet.angles = None;
        }
        if fields == Fields::Add {
            let reach = |stop: &Stop| match &stand {
                Some(id) => Turner::reaches(id, stop, names),
                None => Err(NEEDS_STAND.to_string()),
            };
            sheet.add_angles(reach);
        }
        match choice {
            Some(0) => self.save_my_list(),
            Some(_) => self.my_list.sheet = None,
            None => {}
        }
    }

    /// My List kept picked but unable to run on this station opens on
    /// Six: empty, or a later build's stops this one can't read, as
    /// before; or typed angles with no stand here, saying so in the
    /// status bar (Walter 214, Vernon 293 on #3152), so New Test never
    /// offers to throw away sound for a test that can't start. Its
    /// stations must be in place first.
    pub(super) fn my_list_runs_here(&mut self) {
        if self.bench.test.positions_list != guided::List::Mine {
            return;
        }
        if let Some(lack) = self.my_list.lack(self.station().stand.is_some()) {
            self.bench.test.positions_list = guided::List::Six;
            if lack == Lack::Stand {
                self.info_msg(lack.set_six().to_string());
            }
        }
    }

    /// Save List: the sheet's stops kept as My List, the sheet closed.
    pub(super) fn save_my_list(&mut self) {
        if let Some(sheet) = self.my_list.sheet.take() {
            self.my_list.stops = sheet.stops;
            // A list saved here takes the place of one this build
            // couldn't read.
            self.my_list.unread = None;
        }
        // My List picked, then left unable to run, goes back to Six, and
        // says so.
        if self.bench.test.positions_list == guided::List::Mine {
            if let Some(lack) = self.my_list.lack(self.station().stand.is_some()) {
                self.bench.test.positions_list = guided::List::Six;
                self.info_msg(lack.set_six().to_string());
            }
        }
    }
}

/// What Add Angles…'s own buttons asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fields {
    None,
    Add,
    Cancel,
}

/// The sheet's title, first line, rows, Add a Position, Add Angles…, and
/// buttons; gives the button pressed (0 Save List, 1 Cancel) and what
/// Add Angles…'s fields asked for.
fn sheet_body(
    ui: &mut egui::Ui,
    sheet: &mut Sheet,
    names: position::Names,
    (stand, unread): (bool, bool),
) -> (Option<usize>, Fields) {
    let pal = theme::pal(ui);
    ui.label(RichText::new("Edit My List").font(theme::semibold(15.0)));
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(FIRST_LINE).color(pal.text_secondary)).wrap());
    if unread {
        ui.add(egui::Label::new(RichText::new(UNREAD).color(pal.text_secondary)).wrap());
    }
    ui.add_space(8.0);
    let mut asked = None;
    let n = sheet.stops.len();
    egui::Grid::new("my list stops")
        .num_columns(3)
        .striped(true)
        .spacing(egui::vec2(12.0, 6.0))
        .show(ui, |ui| {
            for (i, stop) in sheet.stops.iter().enumerate() {
                ui.label(RichText::new(format!("{}", i + 1)).color(pal.text_secondary));
                // A width of their own, as a cell of the grid has none to
                // wrap to (Walter 204): a name that fits on one line, a
                // long typed one wrapped inside the sheet (Hugh 168).
                ui.vertical(|ui| {
                    ui.set_width(ROW_TEXT_W);
                    ui.add(egui::Label::new(stop.label_in(names)).wrap());
                    ui.add(
                        egui::Label::new(
                            RichText::new(stop.kind_line())
                                .small()
                                .color(pal.text_secondary),
                        )
                        .wrap(),
                    );
                });
                if let Some(a) = row_buttons(ui, (i, n, 0), ("stop", "list"), "Remove") {
                    asked = Some((i, a));
                }
                ui.end_row();
            }
        });
    if let Some((i, a)) = asked {
        sheet.ask_row(i, a);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        add_position_menu(ui, sheet, names);
        let open = sheet.angles.is_none();
        let button = ui
            .add_enabled(stand && open, egui::Button::new("Add Angles\u{2026}"))
            .on_hover_text("Add a stop at tilt and rotation angles you type");
        // Greyed while its fields are open, it needs no hover then.
        let button = if stand {
            button
        } else {
            button.on_disabled_hover_text(NEEDS_STAND)
        };
        if button.clicked() {
            sheet.angles = Some(Angles::default());
        }
    });
    let fields = sheet
        .angles
        .as_mut()
        .map_or(Fields::None, |a| angles_fields(ui, a, stand));
    ui.add_space(10.0);
    let choice = theme::dialog_buttons(
        ui,
        &[
            theme::DialogButton::new(
                theme::Role::Default,
                "Save List",
                "Keep these stops as My List",
            ),
            theme::DialogButton::new(theme::Role::Cancel, "Cancel", "Leave My List as it was"),
        ],
    );
    (choice, fields)
}

/// Add a Position: a menu of the ten named positions, in the Ten list's
/// order, those the list holds greyed.
fn add_position_menu(ui: &mut egui::Ui, sheet: &mut Sheet, names: position::Names) {
    let mut picked = None;
    egui::ComboBox::from_id_salt("my list add position")
        .selected_text("Add a Position")
        .show_ui(ui, |ui| {
            for &p in guided::List::Ten.order() {
                let held = sheet.holds(p);
                if ui
                    .add_enabled(!held, egui::Button::selectable(false, p.label_in(names)))
                    .on_disabled_hover_text(ALREADY_IN)
                    .clicked()
                {
                    picked = Some(p);
                }
            }
        })
        .response
        .on_hover_text("Add a named position at the end of the list");
    if let Some(p) = picked {
        sheet.add_position(p);
    }
}

/// Add Angles…'s fields: Name, Tilt and Rotation in degrees, Add and
/// Cancel (which closes only the fields), and why the last Add didn't add
/// them. Gives what its buttons asked for.
fn angles_fields(ui: &mut egui::Ui, a: &mut Angles, stand: bool) -> Fields {
    let pal = theme::pal(ui);
    let mut asked = Fields::None;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.add(
            egui::TextEdit::singleline(&mut a.name)
                .char_limit(timegrapher_core::stop::typed::NAME_MAX_CHARS)
                .desired_width(NAME_W),
        );
        ui.label("Tilt");
        ui.add(egui::TextEdit::singleline(&mut a.tilt).desired_width(ANGLE_W));
        ui.label("°  Rotation");
        ui.add(egui::TextEdit::singleline(&mut a.rotation).desired_width(ANGLE_W));
        ui.label("°");
    });
    // Its buttons on a line of their own: with them, the fields' line
    // was wider than the sheet (Hugh 168).
    ui.horizontal(|ui| {
        if ui
            .add_enabled(stand, egui::Button::new("Add"))
            .on_hover_text("Add these angles at the end of the list")
            .clicked()
        {
            asked = Fields::Add;
        }
        // Not "Cancel": the sheet's Cancel, below, drops every change to
        // the list (Hugh 168).
        if ui
            .button("Don't Add")
            .on_hover_text("Close these fields and add nothing")
            .clicked()
        {
            asked = Fields::Cancel;
        }
    });
    if let Some(e) = &a.error {
        ui.add(egui::Label::new(RichText::new(e).color(pal.text_secondary)).wrap());
    }
    asked
}

#[cfg(test)]
#[path = "my_list_tests.rs"]
mod tests;
