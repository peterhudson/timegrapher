//! The Stand pane (Hugh 200's spec on #3286): the servo stand of the
//! station on show, drawn as the app believes it is, at the position
//! the Current Position card shows, by Set Up's settings (core's
//! [`Turner::pose_at`]), as large as the pane allows (#3347); where it
//! is in words, Set Up…, and what to do when the real stand looks
//! different. Status only: the card moves the stand, and Esc or the
//! card's red button is the E-STOP. A station with no servo stand has
//! the pane greyed.
//!
//! **Details** (#3342, Hugh 211's spec): a fold at the foot of the words,
//! closed by default and remembered, with everything core reads from the
//! stand's two servos ([`timegrapher_core::stand::bench::Details`]), what
//! the app believes each should read, each servo's limits, the
//! controller's port and when it was read; Read Again, and Copy Details,
//! which copies core's text for a bug report. It reads as the fold opens,
//! after each turn ends, and on Read Again; never while closed, and
//! never on a timer. A stand a test, a plan or the card holds open is read
//! by that one's thread ([`stand_turn::TestStand::ask_details`]); one no
//! one holds is opened, read and closed on a thread of its own; while Set
//! Up holds it, nothing reads it.

use super::*;
use std::sync::mpsc::{self, Receiver};
use timegrapher_core::stand::bench::{Details, ServoRow};
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::setup::{angle_words, Pose as StandPose};
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::stop::Stop;

/// Why the pane is greyed in the pane menus and the icon bar.
pub(super) const PANE_OFF: &str = "Only for a station with a servo stand";
/// The line under Set Up… (Hugh 211 on #3347).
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
/// there (Hugh 200 on #3290).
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
    "- Where it is in words, and its two angles while it is still.",
    "- Details: what its two servos report, read as it opens, after each turn and on Read \
     Again. Copy Details copies it for a bug report.",
    "## Controls",
    "- The pane only shows the stand. The Current Position card moves it.",
    "- Esc stops every stand (E-STOP).",
    "- Set Up… opens the stand's Set Up, as on its station's card.",
    "- Only for a station with a servo stand: otherwise the pane is greyed.",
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

/// The Details fold's heading.
pub(super) const DETAILS_HEADING: &str = "Details";
/// Its buttons.
pub(super) const READ_AGAIN: &str = "Read Again";
pub(super) const COPY_DETAILS: &str = "Copy Details";
/// Copy Details' word once pressed, for [`COPIED_S`].
pub(super) const COPIED: &str = "Copied";
const COPIED_S: f64 = 1.5;
/// While a read is under way.
const READING: &str = "Reading…";
/// Why Read Again waits while Set Up holds the controller.
pub(super) const SET_UP_HOLDS: &str = "Set Up has the stand's controller open";
/// The rows the app's own belief adds above core's.
const SHOULD_BE: &str = "Should be";
const READS: &str = "Reads";
const LIMITS: &str = "Limits";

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
    /// When Copy Details was pressed, egui time.
    copied_at: Option<f64>,
    /// h212: each value as last shown, and when it last changed.
    seen: std::collections::HashMap<String, (String, f64)>,
    last_read: f64,
    every: Option<f64>,
    pub(super) over: Option<bool>,
}

/// h212: how often Details reads, seconds; 0 after each turn.
const EVERY: [(f64, &str); 5] = [
    (0.0, "After Turns"),
    (1.0, "1 s"),
    (5.0, "5 s"),
    (30.0, "30 s"),
    (60.0, "1 min"),
];
const LIT_S: f64 = 1.0;

fn env(k: &str) -> String {
    std::env::var(k).unwrap_or_default()
}

/// h212: `text`, lit while it changes.
fn value(
    ui: &mut egui::Ui,
    seen: &mut std::collections::HashMap<String, (String, f64)>,
    key: String,
    text: &str,
    track: bool,
) {
    let pal = theme::pal(ui);
    let now = ui.input(|i| i.time);
    let e = seen.entry(key).or_insert_with(|| (text.to_string(), -9.0));
    if e.0 != text {
        *e = (text.to_string(), now);
    }
    let lit = track && now - e.1 < LIT_S;
    if lit {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
    }
    let tint = env("OTG_H212_HI") == "tint";
    let quiet = !tint && track;
    let mut t = RichText::new(text).color(if quiet { pal.text_secondary } else { pal.text });
    if lit {
        t = t.font(theme::semibold(13.0)).color(pal.text);
    }
    let at = ui.painter().add(egui::Shape::Noop);
    let r = ui.label(t);
    if lit && tint {
        ui.painter().set(
            at,
            egui::Shape::rect_filled(
                r.rect.expand2(Vec2::new(5.0, 1.0)),
                4.0,
                pal.accent.gamma_multiply(0.45),
            ),
        );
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

/// The rows that can change while it runs, for Details on the drawing.
const LIVE_ROWS: [&str; 9] = [
    "Count", "Torque", "Moving", "Faults", "Speed", "Load", "Current", "Voltage", "Temperature",
];
/// The ones of them on the drawing; Faults too while there is one.
const SHORT_ROWS: [&str; 5] = ["Speed", "Load", "Current", "Voltage", "Temperature"];

fn details_grid(
    ui: &mut egui::Ui,
    cols: &[&ServoRow],
    pose: Option<StandPose>,
    seen: &mut std::collections::HashMap<String, (String, f64)>,
    short: bool,
) {
    let pal = theme::pal(ui);
    let should = |role: Option<&str>| -> String {
        match (pose, role) {
            (Some(p), Some("rotation")) => angle_words(p.rotation_deg),
            (Some(p), Some("tilt")) => angle_words(p.tilt_deg),
            _ => "Not known".into(),
        }
    };
    let mut rows: Vec<(&str, Vec<String>)> = vec![
        (SHOULD_BE, cols.iter().map(|s| should(s.role())).collect()),
        (READS, cols.iter().map(|s| s.reads()).collect()),
    ];
    let facts: Vec<_> = cols.iter().map(|s| s.facts()).collect();
    let names: Vec<&str> = facts.first().map(|f| f.iter().map(|x| x.0).collect()).unwrap_or_default();
    let of = |n: &str| -> Vec<String> {
        facts
            .iter()
            .map(|f| f.iter().find(|x| x.0 == n).map(|x| x.1.clone()).unwrap_or_default())
            .collect()
    };
    if short {
        rows.remove(0);
    }
    for n in LIVE_ROWS {
        let v = of(n);
        if !short || SHORT_ROWS.contains(&n) || (n == "Faults" && v.iter().any(|x| x != "none")) {
            rows.push((n, v));
        }
    }
    let live = rows.len();
    if !short {
        rows.push((LIMITS, cols.iter().map(|s| s.limits().unwrap_or_else(|| "—".into())).collect()));
        for n in names {
            if !LIVE_ROWS.contains(&n) {
                rows.push((n, of(n)));
            }
        }
    }
    let grid = |ui: &mut egui::Ui, id: &str, rows: &[(&str, Vec<String>)], head: bool,
                seen: &mut std::collections::HashMap<String, (String, f64)>, live: usize| {
        egui::Grid::new(id)
            .num_columns(cols.len() + 1)
            .spacing([16.0, 2.0])
            .min_col_width(if short { 62.0 } else { 84.0 })
            .show(ui, |ui| {
                if head {
                    ui.label("");
                    for s in cols {
                        let h = match s.role() {
                            Some("rotation") => "Rotation",
                            Some("tilt") => "Tilt",
                            _ => "Servo",
                        };
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                }
                for (k, (n, vals)) in rows.iter().enumerate() {
                    let track = k < live;
                    if k == live {
                        ui.add_space(6.0);
                        ui.end_row();
                    }
                    ui.label(RichText::new(*n).color(pal.text_secondary));
                    for (k, v) in vals.iter().enumerate() {
                        value(ui, seen, format!("{n}{k}"), v, track && *n != SHOULD_BE);
                    }
                    ui.end_row();
                }
            });
    };
    grid(ui, "stand live", &rows, true, seen, live);
}

/// h212: one servo's live values, one under another, their units naming them.
fn servo_column(
    ui: &mut egui::Ui,
    s: &ServoRow,
    seen: &mut std::collections::HashMap<String, (String, f64)>,
) {
    let head = match s.role() {
        Some("rotation") => "Rotation",
        Some("tilt") => "Tilt",
        _ => "Servo",
    };
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(RichText::new(head).strong());
    value(ui, seen, format!("e{head}reads"), &s.reads(), true);
    let facts = s.facts();
    for n in SHORT_ROWS.iter().chain(&["Faults"]) {
        if let Some((_, v)) = facts.iter().find(|f| f.0 == *n) {
            if *n != "Faults" || v != "none" {
                value(ui, seen, format!("e{head}{n}"), v, true);
            }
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
    /// position shown, by its Set Up, read once for each position.
    fn stand_pane_pose(&mut self) -> Option<StandPose> {
        let id = self.station().stand.clone()?;
        let here = self.shown_position();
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

    /// Start a Details read of the station on show's stand, unless one is
    /// under way or Set Up holds the controller.
    pub(super) fn read_stand_details(&mut self) {
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        if self.stands.setup.is_some() || self.stands.details.reading.is_some() {
            return;
        }
        if self.stands.details.of.as_ref() != Some(&id) {
            self.stands.details.got = None;
        }
        self.stands.details.of = Some(id.clone());
        let asked = self.bench_stands().into_iter().any(|s| s.ask_details());
        self.stands.details.reading = Some(match asked {
            true => Reading::Asked,
            false => Reading::Own(read_alone(id)),
        });
    }

    /// Take in a Details read that has come, and start one where the fold
    /// is open and nothing of this stand's was read yet, or a turn just
    /// ended. Only while the fold is open.
    fn follow_stand_details(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let id = self.station().stand.clone();
        let turning = (id.as_ref())
            .is_some_and(|id| (self.stands.motions.get(id)).is_some_and(|m| m.moving()));
        let came = match self.stands.details.reading.take() {
            Some(Reading::Own(rx)) => match rx.try_recv() {
                Ok(d) => Some(d),
                Err(mpsc::TryRecvError::Empty) => {
                    self.stands.details.reading = Some(Reading::Own(rx));
                    None
                }
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(NO_ANSWER.into())),
            },
            Some(Reading::Asked) => {
                let mut got = None;
                for s in self.bench_stands() {
                    got = got.or_else(|| s.take_details());
                }
                let open = !self.bench_stands().is_empty();
                match (got, open, &id) {
                    (Some(d), _, _) => Some(d),
                    (None, true, _) => {
                        self.stands.details.reading = Some(Reading::Asked);
                        None
                    }
                    // Its holder let it go before the pane took the answer
                    // (a card turn's end, a test's end): read it alone
                    // (Vernon 395 on #3364).
                    (None, false, Some(id)) => {
                        self.stands.details.reading = Some(Reading::Own(read_alone(id.clone())));
                        None
                    }
                    (None, false, None) => Some(Err(NO_ANSWER.into())),
                }
            }
            None => None,
        };
        if let Some(d) = came {
            self.stands.details.got = Some((d, local_now()));
        }
        let d = &mut self.stands.details;
        if turning {
            if let Some((Ok(x), at)) = &mut d.got {
                x.take_live();
                *at = local_now();
            }
        }
        let ended = std::mem::replace(&mut d.was_turning, turning) && !turning;
        let other = d.of != id;
        let every = d.every.unwrap_or(5.0);
        let due = every > 0.0 && !turning && now - d.last_read >= every && d.reading.is_none();
        if ended || (other && d.reading.is_none()) || due {
            self.stands.details.last_read = now;
            self.read_stand_details();
        }
        if every > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(every.min(1.0)));
        }
        if turning {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    /// h212: the pane's toolbar.
    pub(super) fn stand_tools(&mut self, ui: &mut egui::Ui, title: &str) {
        let mut open = self.stands.details_open;
        let was = open;
        let i = self.bench.station;
        let off = if self.stand_pane_off() {
            Some(PANE_OFF.to_string())
        } else {
            self.set_up_refused(i).map(|c| c.into_owned())
        };
        let over0 = !env("OTG_H212_OVER").is_empty();
        let mut over = self.stands.details.over.unwrap_or(over0);
        let mut every = self.stands.details.every.unwrap_or(5.0);
        let got = matches!(&self.stands.details.got, Some((Ok(_), _)));
        let (mut set_up, mut copy) = (false, false);
        theme::pane_toolbar_info(
            ui,
            title,
            HELP,
            (&mut open, "Details: what the stand's two servos report"),
            |ui| {
                theme::keep_next(ui);
                set_up |= theme::tool_words_button(
                    ui,
                    "Set Up…",
                    "Set up this stand, or match it to its drawing again",
                    off.as_deref(),
                );
                theme::bar_gap(ui);
                let accent = theme::pal(ui).accent;
                theme::tool_switch_unless(
                    ui,
                    Icon::OnDrawing,
                    accent,
                    "On Drawing",
                    &mut over,
                    "Details laid over the drawing",
                    (!was).then_some("Show Details first"),
                );
                theme::tool_field(
                    ui,
                    "Read Every",
                    "How often Details reads the servos while the stand is still. While it \
                     turns, they follow it.",
                    |ui| {
                        egui::ComboBox::from_id_salt("stand read every")
                            .width(84.0)
                            .selected_text(EVERY.iter().find(|e| e.0 == every).map_or("", |e| e.1))
                            .show_ui(ui, |ui| {
                                for (v, n) in EVERY {
                                    ui.selectable_value(&mut every, v, n);
                                }
                            });
                    },
                );
                theme::bar_gap(ui);
                copy |= theme::tool_button(
                    ui,
                    Icon::Copy,
                    COPY_DETAILS,
                    "for a bug report",
                    (!got).then_some("Show Details first"),
                );
            },
        );
        self.stands.details.over = Some(over);
        self.stands.details.every = Some(every);
        self.stands.details_open = open;
        if open && !was {
            self.read_stand_details();
        }
        if copy {
            if let Some((Ok(d), _)) = &self.stands.details.got {
                ui.ctx()
                    .copy_text(d.text(&timegrapher_core::text_report::software()));
            }
        }
        if set_up {
            let ctx = ui.ctx().clone();
            self.open_settings(crate::settings_window::Tab::Stations);
            self.set_up_stand(&ctx, i);
        }
    }

    /// h212: where the servos say the stand is, while it turns.
    fn live_pose(&self) -> Option<StandPose> {
        let Some((Ok(d), _)) = &self.stands.details.got else {
            return None;
        };
        let at = |r: &str| {
            let s = d.read().servos().iter().find(|s| s.role() == Some(r))?;
            s.angle()
        };
        Some(StandPose {
            rotation_deg: at("rotation")?,
            tilt_deg: at("tilt")?,
        })
    }

    fn stand_details_body(&mut self, ui: &mut egui::Ui, pose: Option<StandPose>, short: bool) {
        let pal = theme::pal(ui);
        let mut seen = std::mem::take(&mut self.stands.details.seen);
        match &self.stands.details.got {
            None => {
                ui.label(RichText::new(READING).color(pal.text_secondary));
            }
            Some((Err(e), at)) => {
                ui.label(
                    RichText::new(format!("Couldn't read the stand ({at}): {e}")).color(pal.text),
                );
            }
            Some((Ok(d), at)) => {
                let read = d.read();
                let mut cols: Vec<_> = read.servos().iter().collect();
                cols.sort_by_key(|s| match s.role() {
                    Some("rotation") => 0,
                    Some("tilt") => 1,
                    _ => 2,
                });
                details_grid(ui, &cols, pose, &mut seen, short);
                if !short {
                    let foot = format!("Controller {} · read at {at}", read.controller());
                    ui.label(RichText::new(foot).color(pal.text_secondary));
                }
            }
        }
        self.stands.details.seen = seen;
    }

    /// The pane's line under the position: how the stand holds.
    fn stand_pane_status(
        &self,
        doing: Option<position_card::StandDoing>,
        pose: Option<StandPose>,
    ) -> String {
        use position_card::StandDoing;
        // Details has the angles: one fact, one place.
        let shown = self.stands.details_open;
        match (doing, pose) {
            (Some(StandDoing::Turning), _) if shown => position_card::TURNING_LINE.to_string(),
            (Some(StandDoing::Held), Some(_)) if shown => STILL.to_string(),
            (Some(StandDoing::NotConnected), _) => NOT_CONNECTED.to_string(),
            (Some(StandDoing::EStopped), _) => e_stop::HELD_LINE.to_string(),
            (Some(StandDoing::Turning), _) => match self.live_pose() {
                Some(p) => format!(
                    "Turning · rotation {}, tilt {}",
                    angle_words(p.rotation_deg),
                    angle_words(p.tilt_deg)
                ),
                None => position_card::TURNING_LINE.to_string(),
            },
            (_, Some(p)) => format!(
                "{STILL} · rotation {}, tilt {}",
                angle_words(p.rotation_deg),
                angle_words(p.tilt_deg)
            ),
            _ => {
                let id = self.station().stand.as_ref();
                match id
                    .and_then(|id| self.found_stand(id))
                    .is_some_and(|s| s.set_up)
                {
                    true => NOT_TURNED.to_string(),
                    false => NOT_KNOWN.to_string(),
                }
            }
        }
    }

    /// The line under Set Up… for station `i`: the take goes on while it
    /// listens.
    fn looks_different(&self, i: usize) -> String {
        match self.station_listening(i) {
            true => format!("{LOOKS_DIFFERENT} {KEEPS_RECORDING}"),
            false => LOOKS_DIFFERENT.to_string(),
        }
    }

    /// The Stand pane: the drawing, as large as the pane allows, and
    /// beside it or under it the station's stand, where it is, how it
    /// holds, Set Up… and the line under it (#3347).
    pub(super) fn stand_pane(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        if self.stand_pane_off() {
            ui.label(RichText::new(PANE_OFF).color(pal.text_secondary));
            return;
        }
        let i = self.bench.station;
        use position_card::StandDoing;
        let doing = self.stand_doing();
        // Drawn only where the app holds where it is, or where it turns to.
        let pose = self
            .stand_pane_pose()
            .filter(|_| matches!(doing, Some(StandDoing::Turning | StandDoing::Held)));
        let here = self.shown_position();
        let status = self.stand_pane_status(doing, pose);
        let title = format!("{}'s stand", self.station_title(i));
        let line = self.looks_different(i);
        let room = ui.available_size();
        let ctx = ui.ctx().clone();
        let open = self.stands.details_open;
        if open {
            self.follow_stand_details(&ctx);
        }
        let turning = matches!(doing, Some(StandDoing::Turning));
        let drawn = match (turning && open, self.live_pose()) {
            (true, Some(p)) => Some(p),
            _ => pose,
        };
        let names = self.position_names;
        let mut drawing = self.stands.pane_drawing.take();
        let mut draw = |ui: &mut egui::Ui, size: Vec2| {
            if let Some(p) = drawn {
                let d = drawing
                    .get_or_insert_with(|| super::stand_drawing::StandDrawing::new(ui.ctx()));
                let at = super::stand_drawing::Pose {
                    rotation_deg: p.rotation_deg,
                    tilt_deg: p.tilt_deg,
                };
                d.show(ui, at, size);
            }
        };
        let words = |ui: &mut egui::Ui| {
            ui.label(RichText::new(&title).color(pal.text_secondary));
            ui.label(
                RichText::new(here.name_in(names))
                    .font(theme::semibold(24.0))
                    .color(pal.text),
            );
            ui.label(RichText::new(&status).color(pal.text_secondary));
        };
        let line = egui::Label::new(RichText::new(&line).color(pal.text_secondary)).wrap();
        let over = open && self.stands.details.over.unwrap_or(false) && pose.is_some();
        if over {
            let top = ui.cursor().min;
            let line_h = if room.x < 560.0 { 40.0 } else { 22.0 };
            let size = Vec2::new(room.x, (room.y - line_h).max(120.0));
            let table = env("OTG_H212_OVER") == "table";
            draw(ui, size);
            let at = egui::Rect::from_min_size(top, size).shrink(10.0);
            // Too short for the name over Rotation's column: beside it.
            let beside = if size.y < 240.0 && !table { 90.0 } else { 0.0 };
            let name_at = at.with_min_x(at.left() + beside);
            ui.scope_builder(egui::UiBuilder::new().max_rect(name_at), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    RichText::new(here.name_in(names))
                        .font(theme::semibold(24.0))
                        .color(pal.text),
                );
                ui.label(RichText::new(&status).color(pal.text_secondary));
            });
            let plate = |ui: &mut egui::Ui, id: &str, left: bool, add: &mut dyn FnMut(&mut egui::Ui)| {
                let pid = ui.id().with(id);
                let ph: Vec2 = ui.data(|d| d.get_temp(pid)).unwrap_or(Vec2::new(90.0, 160.0));
                let at = at.expand(4.0);
                let x = if left { at.left() } else { at.right() - ph.x };
                let spot = egui::Rect::from_min_size(egui::pos2(x, at.bottom() - ph.y), ph);
                let r = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(spot), |ui| {
                        egui::Frame::new()
                            .fill(pal.card.gamma_multiply(0.72))
                            .corner_radius(6.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| add(ui))
                            .response
                            .rect
                            .size()
                    })
                    .inner;
                ui.data_mut(|d| d.insert_temp(pid, r));
            };
            if table {
                plate(ui, "table", true, &mut |ui| self.stand_details_body(ui, pose, true));
            } else {
                let mut seen = std::mem::take(&mut self.stands.details.seen);
                if let Some((Ok(d), _)) = &self.stands.details.got {
                    for s in d.read().servos() {
                        let left = s.role() == Some("rotation");
                        let id = if left { "edge l" } else { "edge r" };
                        plate(ui, id, left, &mut |ui| {
                            ui.set_min_width(62.0);
                            servo_column(ui, s, &mut seen)
                        });
                    }
                }
                self.stands.details.seen = seen;
            }
            ui.advance_cursor_after_rect(egui::Rect::from_min_size(top, size));
            ui.add(line);
        } else {
            let col_id = ui.id().with("stand pane column");
            let (cw, ch): (f32, f32) = ui.data(|d| d.get_temp(col_id)).unwrap_or((WORDS_W, 0.0));
            let mut column = |ui: &mut egui::Ui, w: f32| {
                let r = ui.vertical(|ui| {
                    ui.set_max_width(w);
                    words(ui);
                    if pose.is_some() {
                        ui.add(line);
                    }
                    if open {
                        ui.add_space(10.0);
                        self.stand_details_body(ui, pose, false);
                    }
                });
                r.response.rect.size()
            };
            let got = theme::scroll(egui::ScrollArea::vertical())
                .auto_shrink(false)
                .show(ui, |ui| match (pose, layout(room, cw, ch)) {
                    (None, _) => column(ui, room.x),
                    (Some(_), Layout::Beside(side)) => {
                        ui.horizontal_top(|ui| {
                            draw(ui, Vec2::splat(side));
                            ui.add_space(GAP - ui.spacing().item_spacing.x);
                            column(ui, room.x - side - GAP)
                        })
                        .inner
                    }
                    (Some(_), Layout::Under(side)) => {
                        ui.horizontal(|ui| {
                            ui.add_space(((room.x - side) / 2.0).max(0.0));
                            draw(ui, Vec2::splat(side));
                        });
                        column(ui, room.x)
                    }
                })
                .inner;
            ui.data_mut(|d| d.insert_temp(col_id, (got.x.clamp(WORDS_W, 440.0), got.y)));
        }
        self.stands.pane_drawing = drawing;
    }
}

#[cfg(test)]
#[path = "stand_pane_tests.rs"]
mod tests;
