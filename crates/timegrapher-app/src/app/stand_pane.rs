//! The Stand pane (Hugh 200's spec on #3286): the servo stand of the
//! station on show, drawn as the app believes it is, at the position
//! the Current Position card shows, by Set Up's settings (core's
//! [`Turner::pose_at`]), as large as the pane allows (#3347); where it
//! is in words, and what to do when the real stand looks different.
//! Status only: the card moves the stand, and Esc or the card's red
//! button is the E-STOP. A station with no servo stand has the pane
//! greyed. Its controls are in its toolbar, information alone below
//! (#3510).
//!
//! While the stand turns, the drawing follows the angles its servos
//! report, as each of the turn's own checks reads them
//! ([`timegrapher_core::stand::live::Live`]), and stays at the last ones
//! where a turn doesn't arrive.
//!
//! **Details** (#3342 and #3510, Hugh 211 and 212): everything core reads
//! from the stand's two servos ([`timegrapher_core::stand::bench::Details`])
//! and what the app believes each should read, beside or under the
//! drawing; or, On Drawing, a column of the values that change at each of
//! its edges. A value whose words change sits on blue until
//! [`MARKED_S`] after. While the stand turns they come from the turn's
//! checks too; still, they are read as Details opens, after each turn
//! ends, and as often as Read Every says; never while Details is off or
//! the pane hidden. A stand a test, a plan or the card holds open is read
//! by that one's thread ([`stand_turn::TestStand::ask_details`]); one no
//! one holds is opened, read and closed on a thread of its own; while Set
//! Up holds it, nothing reads it.

use super::stand_drawing::StandDrawing;
use super::stand_turn::TestStand;
use super::*;
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;
use timegrapher_core::stand::bench::{Details, ServoRow};
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::position_not_known::{self, PICK_TURNS_IT};
use timegrapher_core::stand::setup::{angle_words, Pose as StandPose};
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::stand::turning_to;
use timegrapher_core::stop::Stop;

/// Why the pane is greyed in the pane menus and the icon bar.
pub(super) const PANE_OFF: &str = "Only for a station with a servo stand";
/// The line under the pane's words, or its drawing (Hugh 211 on #3347).
pub(super) const LOOKS_DIFFERENT: &str =
    "If the real stand doesn't look like this drawing, click Set Up.";
/// After [`LOOKS_DIFFERENT`] while the station listens: Set Up holds only
/// the stand, and the take goes on (#3348, Hugh 211 on #3347).
pub(super) const KEEPS_RECORDING: &str = "The take keeps recording.";
/// The stand still, before its angles.
const STILL: &str = "Still";
/// Why a Details read has no answer: the thread reading it ended.
const NO_ANSWER: &str = "it stopped answering";
/// Where Set Up hasn't matched the stand yet, or it can't reach the
/// position shown.
const NOT_KNOWN: &str = "Not known until Set Up";
/// Set up, but not turned anywhere this run, or its last turn didn't get
/// there (Hugh 200 on #3290), where no pick can turn it now: with a take
/// opened, or in a test. Else [`waiting_square`] says how.
const NOT_TURNED: &str = "Not known until it turns";
/// Its controller isn't plugged in: before Set Up (greyed), plug it in
/// (Hugh 200 on #3290).
const NOT_CONNECTED: &str = "Not connected";
/// The pane's name in its toolbar.
pub(super) const TITLE: &str = "Stand";
/// What the pane shows, for its icon and the View menu.
pub(super) const HINT: &str = "The servo stand of the station on show, drawn as the app believes \
     it is: check it against the real stand";

/// The pane's help.
pub(crate) const HELP: &[&str] = &[
    "The servo stand of the station on show, drawn as the app believes it is, so you can \
     check it against the real one at a glance.",
    "## What It Shows",
    "- The stand at the position on the Current Position card, by its Set Up: drag to turn \
     the view, double-click for the front.",
    "- While the stand turns, the drawing turns with it.",
    "- Where it is in words, and its two angles while it is still.",
    "- Details: what its two servos report. A value on blue has just changed.",
    "- Only for a station with a servo stand: otherwise the pane is greyed.",
    "## Controls",
    "- Set Up… opens the stand's Set Up, as on its station's card.",
    "- On Drawing puts Details over the drawing, for a small pane: hover over a value for its \
     name.",
    "- Read Every: how often Details reads the servos while the stand is still. They are \
     always read as it turns, and after.",
    "- Copy Details copies them for a bug report.",
    "- Details, the “i”, shows them.",
    "- The Current Position card moves the stand. Esc stops every stand (E-STOP).",
];

/// The words' column, points (Hugh 211 on #3347).
const WORDS_W: f32 = 300.0;
/// Between the drawing and the words beside it, points.
const GAP: f32 = 24.0;
/// The drawing's side at least, under the words: the pane scrolls below
/// it.
const DRAWING_MIN: f32 = 120.0;

/// Where the words go, and the drawing's side: beside the drawing or
/// under it, whichever gives the larger drawing (beside on a tie), in a
/// pane `room` across whose words stand `words_w` wide (at least
/// [`WORDS_W`]: an open Details is wider) and `words_h` tall. The drawing is
/// never less than [`DRAWING_MIN`], the pane scrolling; where neither
/// gives that, the words go beside it if the pane is wide enough.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Layout {
    Beside(f32),
    Under(f32),
}

pub(super) fn layout(room: Vec2, words_w: f32, words_h: f32) -> Layout {
    let words_w = words_w.max(WORDS_W);
    let beside = room.y.min(room.x - words_w - GAP);
    let under = room.x.min(room.y - words_h);
    if beside >= under && beside >= DRAWING_MIN {
        Layout::Beside(beside)
    } else if under >= DRAWING_MIN || room.x - words_w - GAP < DRAWING_MIN {
        Layout::Under(under.max(DRAWING_MIN))
    } else {
        // Too short for either, but wide: the words stay in view beside
        // the least drawing (Walter 281 on #3358).
        Layout::Beside(DRAWING_MIN)
    }
}

/// The drawing's square, `side` wide, while nobody knows where the stand
/// is: how to have it drawn, in the middle (Hugh 211 on #3449).
fn waiting_square(ui: &mut egui::Ui, side: f32) {
    let pal = theme::pal(ui);
    let (r, _) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, pal.control);
    let words = egui::WidgetText::from(position_not_known::PANE);
    let across = (side - 12.0).min(WORDS_W);
    let font = egui::TextStyle::Body;
    let g = words.into_galley(ui, Some(egui::TextWrapMode::Wrap), across, font);
    let at = r.center() - g.size() / 2.0;
    ui.painter()
        .galley_with_override_text_color(at, g, pal.text_secondary);
}

/// The toolbar's controls.
pub(super) const SET_UP: &str = "Set Up…";
const ON_DRAWING: &str = "On Drawing";
const READ_EVERY: &str = "Read Every";
pub(super) const COPY_DETAILS: &str = "Copy Details";
/// Copy Details' word once pressed, for [`MARKED_S`].
pub(super) const COPIED: &str = "Copied";
/// How long the pane marks what just happened, seconds: a value lit after
/// its words last changed, and [`COPIED`].
const MARKED_S: f64 = 1.0;
/// Why On Drawing waits while Details is off.
const DETAILS_OFF: &str = "Show Details first";
/// Why Copy Details waits.
const NOTHING_READ: &str = "The servos haven't been read";

/// How often Details reads the servos while the stand is still (#3510).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadEvery {
    /// Only as Details opens and after each turn.
    AfterTurns,
    OneSecond,
    #[default]
    FiveSeconds,
    ThirtySeconds,
    OneMinute,
}

impl ReadEvery {
    const ALL: [ReadEvery; 5] = [
        ReadEvery::AfterTurns,
        ReadEvery::OneSecond,
        ReadEvery::FiveSeconds,
        ReadEvery::ThirtySeconds,
        ReadEvery::OneMinute,
    ];

    fn words(self) -> &'static str {
        match self {
            ReadEvery::AfterTurns => "After Turns",
            ReadEvery::OneSecond => "1 s",
            ReadEvery::FiveSeconds => "5 s",
            ReadEvery::ThirtySeconds => "30 s",
            ReadEvery::OneMinute => "1 min",
        }
    }

    /// The seconds from one read to the next; None for no timer.
    fn seconds(self) -> Option<f64> {
        match self {
            ReadEvery::AfterTurns => None,
            ReadEvery::OneSecond => Some(1.0),
            ReadEvery::FiveSeconds => Some(5.0),
            ReadEvery::ThirtySeconds => Some(30.0),
            ReadEvery::OneMinute => Some(60.0),
        }
    }
}

/// While a read is under way.
const READING: &str = "Reading…";
/// The rows the app's own belief adds above core's.
const SHOULD_BE: &str = "Should be";
const READS: &str = "Reads";
const LIMITS: &str = "Limits";
/// Core's facts that can change as the stand is used, in the order shown,
/// before the ones that can't.
const CHANGING: [&str; 10] = [
    "Count",
    "Torque",
    "Moving",
    FAULTS,
    "Speed",
    "Load",
    "Heaviest load",
    "Current",
    "Voltage",
    "Temperature",
];
/// The ones of them on the drawing, under the angle; faults too, last,
/// when there are any.
const ON_THE_DRAWING: [&str; 5] = ["Speed", "Load", "Current", "Voltage", "Temperature"];
const FAULTS: &str = "Faults";
const NO_FAULTS: &str = "none";

/// The Stand pane's Details: what was read last, and a read under way.
#[derive(Default)]
pub(crate) struct PaneDetails {
    /// The stand the last read was of.
    pub(super) of: Option<StandId>,
    /// The last read, and when (local time, "14:32:05"), or why it failed.
    pub(super) got: Option<(Result<Details, String>, String)>,
    /// A read under way on a thread of its own, or asked of the thread
    /// that holds the stand (`Asked`).
    pub(super) reading: Option<Reading>,
    /// Whether the stand was turning when last looked at: a read follows
    /// the end of each turn.
    was_turning: bool,
    /// How many of the stand's turns had ended when the last read began
    /// ([`super::stand_turn::Motion::turns`]): a turn that ended while
    /// the pane was hidden is read after too (#3384).
    turns_read: usize,
    /// The same count when `got` was read, one more if as it turned: once
    /// still, values from before its last turn say nothing.
    got_turns: usize,
    /// When Copy Details was pressed, egui time.
    copied_at: Option<f64>,
    /// When the last read began, egui time: the next is due
    /// [`ReadEvery::seconds`] after it.
    read_at: Option<f64>,
    /// The number of the last read of a turn's taken in
    /// ([`timegrapher_core::stand::live::Live::last`]).
    live_read: u64,
    lit: Lit,
}

/// The values shown of a stand, by servo and name: each one's words, and
/// when they last changed (egui time), None since they were first shown.
#[derive(Default)]
struct Lit(HashMap<(String, &'static str), (String, Option<f64>)>);

impl Lit {
    /// `words` are what servo `role`'s value `name` reads at `now`: whether
    /// it is lit, for how long yet.
    fn left(&mut self, role: &str, name: &'static str, words: &str, now: f64) -> Option<f64> {
        let key = (role.to_string(), name);
        let (was, changed) = (self.0.entry(key)).or_insert_with(|| (words.to_string(), None));
        if was != words {
            (*was, *changed) = (words.to_string(), Some(now));
        }
        changed
            .map(|t| MARKED_S - (now - t))
            .filter(|left| *left > 0.0)
    }
}

/// A Details read under way.
pub(crate) enum Reading {
    /// On a thread of its own.
    Own(Receiver<Result<Details, String>>),
    /// Asked of the thread that holds the stand open.
    Asked,
}

/// Read stand `id`'s Details on a thread of its own, opening its
/// controller: no one holds it open. In tests, [`tests::DETAILS`] answers.
fn read_alone(id: StandId) -> Receiver<Result<Details, String>> {
    let (tx, rx) = mpsc::channel();
    #[cfg(test)]
    if let Some(read) = tests::DETAILS.with(|d| *d.borrow()) {
        let _ = tx.send(read(&id));
        return rx;
    }
    let _ = std::thread::Builder::new()
        .name("stand details".into())
        .spawn(move || {
            let _ = tx.send(timegrapher_core::stand::bench::details(&id));
        });
    rx
}

/// Now, local time, as Details says when it read.
fn local_now() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// One servo's column of Details, in the order shown: its heading, the
/// values that can change, then the ones that can't.
struct Column {
    head: &'static str,
    changing: Vec<(&'static str, String)>,
    fixed: Vec<(&'static str, String)>,
}

impl Column {
    /// The columns of the servos `d` read, Rotation first, as the stand is
    /// named; each what it should read with the stand at `pose`, where the
    /// app believes it is.
    fn all(d: &Details, pose: Option<StandPose>) -> Vec<Column> {
        let mut cols: Vec<_> = (d.read().servos().iter())
            .map(|s| Column::of(s, pose))
            .collect();
        cols.sort_by_key(|c| c.head);
        cols
    }

    fn of(s: &ServoRow, pose: Option<StandPose>) -> Column {
        let (head, should) = match s.role() {
            Some("rotation") => ("Rotation", pose.map(|p| p.rotation_deg)),
            Some("tilt") => ("Tilt", pose.map(|p| p.tilt_deg)),
            _ => ("Servo", None),
        };
        let mut changing = vec![
            (
                SHOULD_BE,
                should.map_or_else(|| "Not known".into(), angle_words),
            ),
            (READS, s.reads()),
        ];
        let facts = s.facts();
        let fact = |n: &str| facts.iter().find(|f| f.0 == n).cloned();
        changing.extend(CHANGING.iter().filter_map(|n| fact(n)));
        let limits = s.limits().unwrap_or_else(|| "—".into());
        let mut fixed = vec![(LIMITS, limits)];
        fixed.extend(facts.into_iter().filter(|f| !CHANGING.contains(&f.0)));
        Column {
            head,
            changing,
            fixed,
        }
    }

    /// What of it goes on the drawing: the angle, the values that change,
    /// then faults, only when there are any.
    fn on_the_drawing(&self) -> Vec<(&'static str, &str)> {
        let value = |n: &str| self.changing.iter().find(|v| v.0 == n);
        let faults = value(FAULTS).filter(|v| v.1 != NO_FAULTS);
        std::iter::once(READS)
            .chain(ON_THE_DRAWING)
            .filter_map(value)
            .chain(faults)
            .map(|(n, v)| (*n, v.as_str()))
            .collect()
    }
}

/// A value's words laid out to be drawn: the room it takes, the same lit
/// or not, so nothing moves as it lights.
struct Value {
    words: Arc<egui::Galley>,
    size: Vec2,
    lit: bool,
}

impl Value {
    /// `words`, `lit` or not, wrapped to `width`.
    fn new(ui: &egui::Ui, words: &str, lit: bool, width: f32) -> Value {
        let body = egui::TextStyle::Body.resolve(ui.style());
        let bold = theme::semibold(body.size);
        let ink = theme::pal(ui).text;
        let lay = |font| ui.painter().layout(words.to_string(), font, ink, width);
        let (wide, plain) = (lay(bold), lay(body));
        let size = wide.size().max(plain.size());
        let words = if lit { wide } else { plain };
        Value { words, size, lit }
    }

    fn draw(self, ui: &egui::Ui, at: egui::Pos2) {
        let pal = theme::pal(ui);
        if self.lit {
            let words = egui::Rect::from_min_size(at, self.words.size());
            let plate = words.expand2(Vec2::new(4.0, 1.0));
            let blue = pal.accent.gamma_multiply(0.45);
            ui.painter().rect_filled(plate, 4.0, blue);
        }
        ui.painter().galley(at, self.words, pal.text);
    }
}

/// The Details grid: a column per servo in `cols`, the values that can
/// change first.
fn details_grid(ui: &mut egui::Ui, cols: &[Column], lit: &mut Lit) {
    let pal = theme::pal(ui);
    let now = ui.input(|i| i.time);
    let Some(first) = cols.first() else {
        return;
    };
    egui::Grid::new("stand pane details grid")
        .num_columns(cols.len() + 1)
        .spacing([16.0, 2.0])
        .show(ui, |ui| {
            ui.label("");
            for c in cols {
                ui.label(RichText::new(c.head).strong());
            }
            ui.end_row();
            for (group, fixed) in [(&first.changing, false), (&first.fixed, true)] {
                if fixed {
                    // The gap between them.
                    ui.end_row();
                }
                for (k, (name, _)) in group.iter().enumerate() {
                    ui.label(RichText::new(*name).color(pal.text_secondary));
                    for c in cols {
                        let of = if fixed { &c.fixed } else { &c.changing };
                        let words = of.get(k).map_or("", |v| v.1.as_str());
                        let left = lit.left(c.head, name, words, now);
                        light_until(ui, left);
                        let v = Value::new(ui, words, left.is_some(), f32::INFINITY);
                        let (rect, _) = ui.allocate_exact_size(v.size, egui::Sense::hover());
                        v.draw(ui, rect.min);
                    }
                    ui.end_row();
                }
            }
        });
}

/// Draw again once a value lit for `left` seconds yet goes out.
fn light_until(ui: &egui::Ui, left: Option<f64>) {
    if let Some(s) = left {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(s));
    }
}

/// Between the edge of the drawing and what is over it, and between any
/// two things over it, points.
const OVER_GAP: f32 = 10.0;
/// Round the words on a plate, points.
const PLATE_MARGIN: f32 = 8.0;
/// A column's words wrap at this, as a fault's or a servo outside its
/// limits do.
const COLUMN_MAX: f32 = 170.0;

/// Where Details go over a drawing: how tall it is, and where the name's
/// top left and each plate's are, from its own top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Over {
    pub(super) height: f32,
    pub(super) name: Vec2,
    pub(super) plates: [Vec2; 2],
}

/// Lay a `name` block and two `plates` out over a drawing `size`: the
/// plates at the foot, one at each edge; the name at the top left, beside
/// the left plate where it doesn't fit above. The drawing is taller than
/// `size`, the pane scrolling, only where neither fits.
pub(super) fn over(size: Vec2, name: Vec2, plates: [Vec2; 2]) -> Over {
    let [left, right] = plates;
    let g = OVER_GAP;
    // Above both plates, or the left alone where the name ends short of
    // the right one.
    let under_name = match g + name.x + g <= size.x - g - right.x {
        true => left.y,
        false => left.y.max(right.y),
    };
    let above = g + name.y + g + under_name + g;
    let between = size.x - 2.0 * g - left.x - right.x - 2.0 * g;
    let foot = left.y.max(right.y) + 2.0 * g;
    let beside = size.y < above && name.x <= between;
    let height = match beside {
        true => size.y.max(foot).max(name.y + 2.0 * g),
        false => size.y.max(above).max(foot),
    };
    let x = if beside { g + left.x + g } else { g };
    Over {
        height,
        name: Vec2::new(x, g),
        plates: [
            Vec2::new(g, height - g - left.y),
            Vec2::new(size.x - g - right.x, height - g - right.y),
        ],
    }
}

/// A plate over the drawing: a heading, then values one under another,
/// each named as the pointer rests on it.
struct Plate {
    head: Option<Arc<egui::Galley>>,
    values: Vec<(&'static str, Value)>,
}

/// Between a plate's lines, points.
const PLATE_LINE: f32 = 4.0;

impl Plate {
    fn of(ui: &egui::Ui, c: &Column, lit: &mut Lit, width: f32) -> Plate {
        let now = ui.input(|i| i.time);
        let body = egui::TextStyle::Body.resolve(ui.style()).size;
        let ink = theme::pal(ui).text;
        let head = (ui.painter()).layout_no_wrap(c.head.into(), theme::semibold(body), ink);
        let values = (c.on_the_drawing().into_iter())
            .map(|(name, words)| {
                let left = lit.left(c.head, name, words, now);
                light_until(ui, left);
                (name, Value::new(ui, words, left.is_some(), width))
            })
            .collect();
        Plate {
            head: Some(head),
            values,
        }
    }

    /// Its size, as large as its words.
    fn size(&self) -> Vec2 {
        let head = self.head.iter().map(|h| h.size());
        let lines: Vec<Vec2> = head.chain(self.values.iter().map(|v| v.1.size)).collect();
        if lines.is_empty() {
            return Vec2::ZERO;
        }
        let w = lines.iter().map(|l| l.x).fold(0.0, f32::max);
        let h: f32 = lines.iter().map(|l| l.y).sum();
        let between = PLATE_LINE * (lines.len() - 1) as f32;
        Vec2::new(w, h + between) + Vec2::splat(2.0 * PLATE_MARGIN)
    }

    fn draw(self, ui: &egui::Ui, at: egui::Pos2) {
        let pal = theme::pal(ui);
        let plate = egui::Rect::from_min_size(at, self.size());
        ui.painter()
            .rect_filled(plate, 6.0, pal.card.gamma_multiply(0.72));
        let mut p = at + Vec2::splat(PLATE_MARGIN);
        if let Some(h) = self.head {
            let down = h.size().y + PLATE_LINE;
            ui.painter().galley(p, h, pal.text);
            p.y += down;
        }
        for (name, v) in self.values {
            let row = egui::Rect::from_min_size(p, v.size);
            let id = ui.id().with(("stand pane value", at.x as i32, name));
            ui.interact(row, id, egui::Sense::hover())
                .on_hover_text(name);
            v.draw(ui, p);
            p.y += row.height() + PLATE_LINE;
        }
    }
}

impl TimegrapherApp {
    /// Whether the Stand pane is greyed: the station on show has no
    /// servo stand.
    pub(super) fn stand_pane_off(&self) -> bool {
        self.station().stand.is_none()
    }

    /// Where the station on show's stand is believed to be: at the
    /// position shown, by its Set Up, read once for each position; or,
    /// while the app asks whether it matches its drawing, where that
    /// drawing has it.
    fn stand_pane_pose(&mut self) -> Option<StandPose> {
        let id = self.station().stand.clone()?;
        // Its turn waits for the answer (#4799).
        if let Some(asked) = self.stand_holders(|s| s.asked_pose()) {
            return Some(asked);
        }
        // As it turns, where it goes: a cycled run's shown position is the
        // one it leaves (Norm 262 on #3567).
        let motion = self.stands.motions.get(&id);
        let here = match motion.filter(|m| m.moving()) {
            Some(m) => Position::of_core(m.to()?.key()?)?,
            None => self.shown_position(),
        };
        let kept = &self.stands.pane_pose;
        if let Some((kid, kp, pose)) = kept {
            if *kid == id && *kp == here {
                return *pose;
            }
        }
        let pose = Turner::pose_at(&id, &Stop::Position(here.core()));
        self.stands.pane_pose = Some((id, here, pose));
        pose
    }

    /// `f` of each stand held open of the station on show, on any bench of
    /// it, until one gives an answer.
    fn stand_holders<R>(&mut self, mut f: impl FnMut(&mut TestStand) -> Option<R>) -> Option<R> {
        let i = self.bench.station;
        (0..self.bench_count()).find_map(|b| {
            self.with_bench(b, |a| match a.bench.station == i {
                true => a.bench_stands().into_iter().find_map(&mut f),
                false => None,
            })
            .flatten()
        })
    }

    /// Start a Details read of the station on show's stand, unless one is
    /// under way, the stand is just being let go, or Set Up or Find Stands
    /// has the controllers.
    pub(super) fn read_stand_details(&mut self, now: f64) {
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        // Another stand's values go at once, though this one's wait.
        let d = &mut self.stands.details;
        if d.of.as_ref() != Some(&id) {
            d.got = None;
            d.lit = Lit::default();
        }
        if self.stands.setup.is_some()
            || self.stands.find.running()
            || self.stands.details.reading.is_some()
        {
            return;
        }
        let turns = self.stand_turns(&id);
        self.stands.details.of = Some(id.clone());
        let asked = self.stand_holders(|s| s.ask_details().then_some(()));
        if asked.is_none() && self.stand_holders(|s| s.closing().then_some(())).is_some() {
            return;
        }
        let d = &mut self.stands.details;
        d.turns_read = turns;
        d.read_at = Some(now);
        d.reading = Some(match asked {
            Some(()) => Reading::Asked,
            None => Reading::Own(read_alone(id)),
        });
    }

    /// The answer of the Details read under way, once it has come.
    fn stand_details_came(&mut self) -> Option<Result<Details, String>> {
        match self.stands.details.reading.take()? {
            Reading::Own(rx) => match rx.try_recv() {
                Ok(d) => Some(d),
                Err(mpsc::TryRecvError::Empty) => {
                    self.stands.details.reading = Some(Reading::Own(rx));
                    None
                }
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(NO_ANSWER.into())),
            },
            Reading::Asked => {
                let got = self.stand_holders(|s| s.take_details());
                if got.is_none() {
                    // Its holder let it go before the pane took the answer
                    // (a card turn's end, a test's end): read it alone
                    // (Vernon 395 on #3364).
                    self.stands.details.reading = match (
                        self.stand_holders(|_| Some(())),
                        self.station().stand.clone(),
                    ) {
                        (None, Some(id)) => Some(Reading::Own(read_alone(id))),
                        (None, None) => return Some(Err(NO_ANSWER.into())),
                        (Some(()), _) => Some(Reading::Asked),
                    };
                }
                got
            }
        }
    }

    /// Whether the last Details read failed.
    pub(super) fn stand_details_failed(&self) -> bool {
        matches!(self.stands.details.got, Some((Err(_), _)))
    }

    /// Whether stand `id` is turning now, its thread's checks reading it:
    /// a turn the E-STOP holds part way isn't.
    fn stand_turning(&self, id: &StandId) -> bool {
        !self.held_still() && (self.stands.motions.get(id)).is_some_and(|m| m.moving())
    }

    /// Keep Details up to date, once a frame while the pane shows them:
    /// take in what a turn under way read, or a read that has come; and
    /// start one where nothing of this stand's was read yet, a turn ended,
    /// or [`ReadEvery`] says it is due.
    fn follow_stand_details(&mut self, ctx: &egui::Context) {
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let turning = self.stand_turning(&id);
        let turns = self.stand_turns(&id);
        // One that failed as a turn began is nothing to say: the turn's
        // own reads follow. One of another stand's goes again below.
        let came = (self.stand_details_came()).filter(|d| d.is_ok() || !turning);
        let came = came.map(|d| match self.stands.motions.get(&id) {
            Some(m) => d.map(|d| m.live.with_loads(d)),
            None => d,
        });
        let live = (self.stands.motions.get(&id)).and_then(|m| m.live.last());
        let arrived = (self.stands.motions.get(&id)).is_some_and(|m| m.unheard());
        let d = &mut self.stands.details;
        let of_this = d.of.as_ref() == Some(&id);
        let edge = std::mem::replace(&mut d.was_turning, turning) && !turning;
        // Nor one a turn ended during: it is of neither place.
        let came = came.filter(|_| turning || d.turns_read == turns);
        let read_now = came.is_some() && !turning;
        if let Some(got) = came {
            d.got = Some((got, local_now()));
            d.got_turns = d.turns_read;
        }
        if let Some((n, read)) = live {
            // Read as it turned, the last of them as it arrived; else
            // older than what Details read since.
            if n != d.live_read && (turning || edge) && !read_now {
                d.got = Some((Ok(read), local_now()));
                d.got_turns = turns + usize::from(turning && !arrived);
            }
            d.live_read = n;
        }
        if !turning && d.got_turns != turns {
            d.got = None;
        }
        // A turn ended now, or since the last read began while the pane
        // was hidden.
        let ended = edge || (!turning && d.turns_read != turns);
        let every = self.stands.read_every.seconds();
        let since = d.read_at.map_or(f64::INFINITY, |t| now - t);
        let due = !turning && every.is_some_and(|s| since >= s);
        let wanted = ended || due || !of_this;
        if wanted {
            self.read_stand_details(now);
        }
        if read_now {
            self.notice_a_knock(&id);
        }
        if turning || wanted || self.stands.details.reading.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if let Some(s) = every {
            ctx.request_repaint_after(Duration::from_secs_f64((s - since).max(0.0)));
        }
    }

    /// Stand `id`, still, was just read for Details: resting away from where
    /// a test or a run holds it, its position isn't known until it next
    /// turns, so the pane doesn't name one its values deny. Where the card
    /// sets the position, that is the card's to notice (#3658).
    fn notice_a_knock(&mut self, id: &StandId) {
        let Some((Ok(read), _)) = &self.stands.details.got else {
            return;
        };
        let at = read.pose();
        let here = self.shown_position().core().into();
        let motion = self.stand_motion(id);
        if self.position_editable() || motion.last_stop() != Some(here) {
            return;
        }
        let Some(goal) = self.stand_pane_pose() else {
            return;
        };
        // Said once.
        if !motion.lost() && !timegrapher_core::stand::turn::rests_at(at, goal) {
            applog::warn("the stand no longer holds the watch where its test turned it");
            motion.set_lost(true);
        }
    }

    /// How many of stand `id`'s turns have ended.
    fn stand_turns(&self, id: &StandId) -> usize {
        (self.stands.motions.get(id)).map_or(0, |m| m.turns())
    }

    /// The pane's toolbar (#3510): Set Up…, On Drawing, Read Every and Copy
    /// Details, with Details beside the "?".
    pub(super) fn stand_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        let i = self.bench.station;
        let off = match self.stand_pane_off() {
            true => Some(PANE_OFF.into()),
            false => self.set_up_refused(i),
        };
        let now = ui.input(|t| t.time);
        let was = self.stands.details_open;
        let (mut open, mut over) = (was, self.stands.details_on_drawing);
        let mut every = self.stands.read_every;
        let copied = (self.stands.details.copied_at).is_some_and(|t| now - t < MARKED_S);
        let ok = matches!(&self.stands.details.got, Some((Ok(_), _)));
        let (mut set_up, mut copy) = (false, false);
        let help = HELP;
        let details = (&mut open, "Details: what the stand's two servos report");
        theme::pane_toolbar_info(ui, title, help, details, |ui| {
            let hint = "Match the stand to its drawing again, or set it up afresh";
            set_up |= theme::tool_words_button(ui, SET_UP, hint, off.as_deref());
            theme::bar_gap(ui);
            let accent = theme::pal(ui).accent;
            theme::tool_switch_unless(
                ui,
                theme::Icon::OnDrawing,
                accent,
                ON_DRAWING,
                &mut over,
                "Details over the drawing, not beside or under it",
                (!was).then_some(DETAILS_OFF),
            );
            let hint = "How often Details reads the servos while the stand is still. They are \
                        always read as it turns, and after.";
            theme::tool_field(ui, READ_EVERY, hint, |ui| {
                egui::ComboBox::from_id_salt("stand read every")
                    .selected_text(every.words())
                    .show_ui(ui, |ui| {
                        for e in ReadEvery::ALL {
                            ui.selectable_value(&mut every, e, e.words());
                        }
                    });
            });
            theme::bar_gap(ui);
            // Its word beside it once pressed: the last of the row, so
            // nothing else moves.
            copy |= match copied {
                true => theme::tool_word_button(ui, theme::Icon::Copy, COPIED, "", false, None),
                false => theme::tool_button(
                    ui,
                    theme::Icon::Copy,
                    COPY_DETAILS,
                    "All the servos report, for a bug report",
                    (!ok).then_some(NOTHING_READ),
                ),
            };
        });
        self.stands.details_open = open;
        self.stands.details_on_drawing = over;
        self.stands.read_every = every;
        if open && !was {
            // What changed while Details was off isn't changing now.
            self.stands.details.lit = Lit::default();
            self.read_stand_details(now);
        }
        if copy {
            self.copy_stand_details(ui.ctx(), now);
        }
        if copied {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if set_up {
            // Set Up shows over Settings (Walter 254 on #3290).
            let ctx = ui.ctx().clone();
            self.open_settings(crate::settings_window::Tab::Stations);
            self.set_up_stand(&ctx, i);
        }
    }

    /// Copy core's text of the Details last read, for a bug report.
    fn copy_stand_details(&mut self, ctx: &egui::Context, now: f64) {
        if let Some((Ok(d), _)) = &self.stands.details.got {
            ctx.copy_text(d.text(&timegrapher_core::text_report::software()));
            self.stands.details.copied_at = Some(now);
            // Copied shows from the next frame, not the next input.
            ctx.request_repaint();
        }
    }

    /// Why there are no values to show, and whether it is a failure: none
    /// read yet, or the last read failed. None with values.
    fn stand_details_wait(&self) -> Option<(String, bool)> {
        match &self.stands.details.got {
            None => Some((READING.into(), false)),
            Some((Err(e), at)) => Some((format!("Couldn't read the stand ({at}): {e}"), true)),
            Some((Ok(_), _)) => None,
        }
    }

    /// Details beside or under the drawing: the stand's two servos as
    /// read, side by side, then the controller and when.
    fn stand_details_body(&mut self, ui: &mut egui::Ui, pose: Option<StandPose>) {
        let pal = theme::pal(ui);
        if let Some((words, failed)) = self.stand_details_wait() {
            let ink = if failed { pal.bad } else { pal.text_secondary };
            ui.label(RichText::new(words).color(ink));
        }
        let PaneDetails { got, lit, .. } = &mut self.stands.details;
        if let Some((Ok(d), at)) = got {
            details_grid(ui, &Column::all(d, pose), lit);
            ui.label(
                RichText::new(format!(
                    "Controller {} · read at {at}",
                    d.read().controller()
                ))
                .color(pal.text_secondary),
            );
        }
    }

    /// Where the stand on show is drawn, and nowhere where that isn't
    /// known: where the app holds it to be, still; while it turns, or
    /// since a turn that didn't arrive or the E-STOP, where its servos
    /// last said they were: a turn's checks, or a Details read since.
    fn stand_drawn_at(
        &mut self,
        doing: Option<position_card::StandDoing>,
        believed: Option<StandPose>,
    ) -> Option<StandPose> {
        use position_card::StandDoing;
        let id = self.station().stand.clone()?;
        let live = (self.stands.motions.get(&id)).and_then(|m| m.live.last());
        let turned = live.as_ref().and_then(|(_, d)| d.pose());
        let read = || {
            let d = &self.stands.details;
            let got = d.got.as_ref().filter(|_| d.of.as_ref() == Some(&id));
            got.and_then(|(d, _)| d.as_ref().ok()?.pose())
        };
        let at = match doing? {
            StandDoing::Held => believed,
            // Its servos not read yet: where it was drawn before.
            StandDoing::Turning => turned.or_else(|| {
                let drawn = self.stands.pane_drawn.as_ref();
                drawn.filter(|d| d.0 == id).map(|d| d.1)
            }),
            StandDoing::EStopped | StandDoing::NotKnown => {
                let open = self.stands.details_open;
                turned.map(|p| read().filter(|_| open).unwrap_or(p))
            }
            StandDoing::NotConnected => None,
        };
        self.stands.pane_drawn = at.map(|p| (id, p));
        at
    }

    /// Whether the stand on show is listed and set up.
    fn shown_stand_set_up(&self) -> bool {
        let id = self.station().stand.as_ref();
        id.and_then(|id| self.found_stand(id))
            .is_some_and(|s| s.set_up)
    }

    /// Whether nobody knows the position of the stand on show, set up and
    /// connected: until its first turn this run arrives, and since one
    /// that stopped short, by itself or by the E-STOP (Hugh 211 on #3449).
    fn stand_position_lost(&self, doing: Option<position_card::StandDoing>) -> bool {
        use position_card::StandDoing;
        match doing {
            Some(StandDoing::NotKnown) => self.stand_turns_picks(),
            Some(StandDoing::Turning) => self.stand_lost(),
            Some(StandDoing::EStopped) => self.stand_lost() || self.held_part_way(),
            _ => false,
        }
    }

    /// The pane's line under the position: how the stand holds.
    fn stand_pane_status(
        &self,
        doing: Option<position_card::StandDoing>,
        pose: Option<StandPose>,
    ) -> String {
        use position_card::StandDoing;
        match (doing, pose) {
            // Details has the angles.
            (Some(StandDoing::Held), Some(_)) if self.stands.details_open => STILL.to_string(),
            (Some(StandDoing::NotConnected), _) => NOT_CONNECTED.to_string(),
            (Some(StandDoing::EStopped), _) => e_stop::HELD_LINE.to_string(),
            // Under "Not known", where it is going (Hugh 211 on #3567);
            // under a position's name, that alone.
            (Some(StandDoing::Turning), _) => {
                let id = self.station().stand.as_ref();
                let to = id.and_then(|id| self.stands.motions.get(id)?.to());
                match to.filter(|_| self.stand_position_lost(doing)) {
                    Some(to) => turning_to(&to.words_in(self.position_names)),
                    None => self.turning_line().to_string(),
                }
            }
            (_, Some(p)) => format!(
                "{STILL} · rotation {}, tilt {}",
                angle_words(p.rotation_deg),
                angle_words(p.tilt_deg)
            ),
            _ => {
                let drawn = self.stands.pane_drawn.is_some();
                match self.shown_stand_set_up() {
                    true if drawn && self.position_editable() => PICK_TURNS_IT.to_string(),
                    true => NOT_TURNED.to_string(),
                    false => NOT_KNOWN.to_string(),
                }
            }
        }
    }

    /// The line under the drawing for station `i`: the take goes on while it
    /// listens.
    fn looks_different(&self, i: usize) -> String {
        match self.station_listening(i) {
            true => format!("{LOOKS_DIFFERENT} {KEEPS_RECORDING}"),
            false => LOOKS_DIFFERENT.to_string(),
        }
    }

    /// The Stand pane: the drawing, as large as the pane allows, and
    /// beside it or under it the station's stand, where it is, how it
    /// holds, the line under it (#3347) and Details; or, On Drawing, all
    /// but the line over it.
    pub(super) fn stand_pane(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        if self.stand_pane_off() {
            ui.label(RichText::new(PANE_OFF).color(pal.text_secondary));
            return;
        }
        if self.stands.details_open {
            self.follow_stand_details(ui.ctx());
        }
        use position_card::StandDoing;
        let doing = self.stand_doing();
        // Believed only where the app holds where it is, or turns it to;
        // so too stopped by the E-STOP at rest in a position (#3661).
        let believed = match doing {
            Some(StandDoing::Turning | StandDoing::Held) => true,
            Some(StandDoing::EStopped) => !self.stand_position_lost(doing),
            _ => false,
        };
        let pose = self.stand_pane_pose().filter(|_| believed);
        let drawn = self.stand_drawn_at(doing, pose);
        if doing == Some(StandDoing::Turning) {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        // Nothing to draw until a pick turns it (#3449).
        let waits = drawn.is_none()
            && doing == Some(StandDoing::NotKnown)
            && self.position_not_known()
            && self.stand_turns_picks();
        let status = (!waits).then(|| self.stand_pane_status(doing, pose));
        let name = match self.stand_position_lost(doing) {
            true => position_not_known::PICKER,
            false => self.known_position_name(),
        };
        let words = Words {
            title: format!("{}'s stand", self.station_title(self.bench.station)),
            name: name.to_string(),
            status,
            line: self.looks_different(self.bench.station),
        };
        // Out of `self` while drawn, so Details can take `self`.
        let mut drawing = self.stands.pane_drawing.take();
        let on_drawing = self.stands.details_open && self.stands.details_on_drawing;
        let room = ui.available_size();
        theme::scroll(egui::ScrollArea::vertical())
            .auto_shrink(false)
            .show(ui, |ui| match drawn {
                Some(at) if on_drawing => self.stand_pane_over(ui, room, &mut drawing, at, &words),
                _ => self.stand_pane_beside(ui, room, &mut drawing, (drawn, pose), &words),
            });
        self.stands.pane_drawing = drawing;
    }

    /// The pane with its words, and Details at their foot, beside the
    /// drawing at `drawn` or under it ([`layout`]).
    fn stand_pane_beside(
        &mut self,
        ui: &mut egui::Ui,
        room: Vec2,
        drawing: &mut Option<StandDrawing>,
        (drawn, pose): (Option<StandPose>, Option<StandPose>),
        words: &Words,
    ) {
        // The words' height as last drawn: it settles where they go.
        let words_id = ui.id().with("stand pane words");
        let words_h: f32 = ui.data(|d| d.get_temp(words_id)).unwrap_or(0.0);
        // The words' and Details' width as last drawn, likewise.
        let column_id = ui.id().with("stand pane column");
        let column_w: f32 = ui.data(|d| d.get_temp(column_id)).unwrap_or(WORDS_W);
        let mut column = |ui: &mut egui::Ui| {
            let r = ui.vertical(|ui| {
                ui.set_width(WORDS_W.min(room.x));
                let h = words.show(ui, drawn.is_some());
                if h != words_h {
                    // Laid out on a stale height: draw again before showing it.
                    ui.data_mut(|d| d.insert_temp(words_id, h));
                    ui.ctx()
                        .request_discard("the Stand pane's words changed height");
                }
                if self.stands.details_open {
                    ui.add_space(8.0);
                    self.stand_details_body(ui, pose);
                }
            });
            r.response.rect.width()
        };
        // With no status the square says how to have the stand drawn.
        let waits = words.status.is_none();
        let mut square = |ui: &mut egui::Ui, side: f32| match drawn {
            Some(at) => _ = draw_stand(ui, drawing, at, Vec2::splat(side)),
            None => waiting_square(ui, side),
        };
        let w = match (drawn.is_some() || waits, layout(room, column_w, words_h)) {
            (false, _) => column(ui),
            (true, Layout::Beside(side)) => {
                ui.horizontal_top(|ui| {
                    square(ui, side);
                    ui.add_space(GAP - ui.spacing().item_spacing.x);
                    column(ui)
                })
                .inner
            }
            (true, Layout::Under(side)) => {
                ui.horizontal(|ui| {
                    ui.add_space(((room.x - side) / 2.0).max(0.0));
                    square(ui, side);
                });
                column(ui)
            }
        };
        let w = w.max(WORDS_W);
        if w != column_w {
            // Laid out on a stale width: draw again before showing it.
            ui.data_mut(|d| d.insert_temp(column_id, w));
            ui.ctx()
                .request_discard("the Stand pane's Details changed width");
        }
    }

    /// The pane with Details on the drawing (#3510): a plate of each
    /// servo's values at its foot, Rotation at the left edge and Tilt at
    /// the right; the position and state at its top left; and the line
    /// under it.
    fn stand_pane_over(
        &mut self,
        ui: &mut egui::Ui,
        room: Vec2,
        drawing: &mut Option<StandDrawing>,
        at: StandPose,
        words: &Words,
    ) {
        let pal = theme::pal(ui);
        let body = egui::TextStyle::Body.resolve(ui.style());
        let lay = |t: &str, font: egui::FontId, ink, w: f32| {
            ui.painter().layout(t.to_string(), font, ink, w)
        };
        let inside = (room.x - 2.0 * OVER_GAP).max(0.0);
        let line = lay(&words.line, body.clone(), pal.text_secondary, room.x);
        // Drawn, it always has one.
        let status = words.status.as_deref().unwrap_or_default();
        let name = [
            lay(&words.name, theme::semibold(24.0), pal.text, inside),
            lay(status, body.clone(), pal.text_secondary, inside),
        ];
        let name_size = name.iter().fold(Vec2::ZERO, |s, g| {
            Vec2::new(s.x.max(g.size().x), s.y + g.size().y)
        });
        // Both in the pane, the gap between them kept.
        let widest = ((inside - OVER_GAP) / 2.0 - 2.0 * PLATE_MARGIN).clamp(1.0, COLUMN_MAX);
        let none = || Plate {
            head: None,
            values: Vec::new(),
        };
        let mut plates = [none(), none()];
        if let Some((why, _)) = self.stand_details_wait() {
            plates[0].values = vec![("Details", Value::new(ui, &why, false, widest))];
        }
        let PaneDetails { got, lit, .. } = &mut self.stands.details;
        if let Some((Ok(d), _)) = got {
            for (p, c) in plates.iter_mut().zip(Column::all(d, None)) {
                *p = Plate::of(ui, &c, lit, widest);
            }
        }
        let gap = ui.spacing().item_spacing.y;
        let size = Vec2::new(room.x, (room.y - line.size().y - gap).max(DRAWING_MIN));
        let to = over(size, name_size, [plates[0].size(), plates[1].size()]);
        let r = draw_stand(ui, drawing, at, Vec2::new(size.x, to.height));
        let top = r.rect.min;
        let mut p = top + to.name;
        for g in name {
            let down = g.size().y;
            ui.painter().galley(p, g, pal.text);
            p.y += down;
        }
        for (plate, at) in plates.into_iter().zip(to.plates) {
            if !plate.values.is_empty() {
                plate.draw(ui, top + at);
            }
        }
        ui.label(line);
    }
}

/// The pane's words: the station's stand, its position or "Not known", how
/// it holds, and what to do where the real one looks different.
struct Words {
    title: String,
    name: String,
    /// None where the drawing's square says what to do instead
    /// ([`waiting_square`]).
    status: Option<String>,
    line: String,
}

impl Words {
    /// Show them one under another, the line only with a drawing `drawn`
    /// (Hugh 211 on #3358): how tall they stand.
    fn show(&self, ui: &mut egui::Ui, drawn: bool) -> f32 {
        let pal = theme::pal(ui);
        let top = ui.cursor().top();
        ui.label(RichText::new(&self.title).color(pal.text_secondary));
        let big = RichText::new(&self.name).font(theme::semibold(24.0));
        ui.label(big.color(pal.text));
        if let Some(status) = &self.status {
            ui.label(RichText::new(status).color(pal.text_secondary));
        }
        if drawn {
            let line = RichText::new(&self.line).color(pal.text_secondary);
            ui.add(egui::Label::new(line).wrap());
        }
        ui.cursor().top() - top
    }
}

/// The stand drawn at `at`, `size` large.
fn draw_stand(
    ui: &mut egui::Ui,
    drawing: &mut Option<StandDrawing>,
    at: StandPose,
    size: Vec2,
) -> egui::Response {
    let d = drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
    let pose = super::stand_drawing::Pose {
        rotation_deg: at.rotation_deg,
        tilt_deg: at.tilt_deg,
    };
    d.show(ui, pose, size)
}

#[cfg(test)]
#[path = "stand_pane_tests.rs"]
mod tests;
