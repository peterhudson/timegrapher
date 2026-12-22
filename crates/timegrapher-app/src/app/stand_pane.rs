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
    /// How many of the stand's turns had ended when the last read began
    /// ([`super::stand_turn::Motion::turns`]): a turn that ended while
    /// the pane was hidden is read after too (#3384).
    turns_read: usize,
    /// When Copy Details was pressed, egui time.
    copied_at: Option<f64>,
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

/// The Details grid: a column per servo in `cols`, what the app believes
/// it should read at `pose`, what it reads, its limits, then every fact
/// core read from it.
fn details_grid(ui: &mut egui::Ui, cols: &[&ServoRow], pose: Option<StandPose>) {
    let pal = theme::pal(ui);
    let should = |role: Option<&str>| -> String {
        match (pose, role) {
            (Some(p), Some("rotation")) => angle_words(p.rotation_deg),
            (Some(p), Some("tilt")) => angle_words(p.tilt_deg),
            _ => "Not known".into(),
        }
    };
    egui::Grid::new("stand pane details grid")
        .num_columns(cols.len() + 1)
        .spacing([16.0, 2.0])
        .show(ui, |ui| {
            let name = |ui: &mut egui::Ui, t: &str| {
                ui.label(RichText::new(t).color(pal.text_secondary));
            };
            ui.label("");
            for s in cols {
                let head = match s.role() {
                    Some("rotation") => "Rotation".to_string(),
                    Some("tilt") => "Tilt".to_string(),
                    _ => "Servo".to_string(),
                };
                ui.label(RichText::new(head).strong());
            }
            ui.end_row();
            name(ui, SHOULD_BE);
            for s in cols {
                ui.label(should(s.role()));
            }
            ui.end_row();
            name(ui, READS);
            for s in cols {
                ui.label(s.reads());
            }
            ui.end_row();
            name(ui, LIMITS);
            for s in cols {
                ui.label(s.limits().unwrap_or_else(|| "—".into()));
            }
            ui.end_row();
            let facts: Vec<_> = cols.iter().map(|s| s.facts()).collect();
            let names = facts.first().map(Vec::as_slice).unwrap_or_default();
            for (k, (n, _)) in names.iter().enumerate() {
                name(ui, n);
                for f in &facts {
                    ui.label(&f[k].1);
                }
                ui.end_row();
            }
        });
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
        self.stands.details.turns_read = self.stand_turns(&id);
        let asked = self.bench_stands().into_iter().any(|s| s.ask_details());
        self.stands.details.reading = Some(match asked {
            true => Reading::Asked,
            false => Reading::Own(read_alone(id)),
        });
    }

    /// Take in a Details read that has come, and start one where the fold
    /// is open and nothing of this stand's was read yet, or a turn just
    /// ended. Only while the fold is open.
    fn follow_stand_details(&mut self) {
        let id = self.station().stand.clone();
        let turning = (id.as_ref())
            .is_some_and(|id| (self.stands.motions.get(id)).is_some_and(|m| m.moving()));
        let turns = id.as_ref().map_or(0, |id| self.stand_turns(id));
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
        // A turn ended now, or since the last read began while the pane
        // was hidden.
        let edge = std::mem::replace(&mut d.was_turning, turning) && !turning;
        let ended = edge || (!turning && d.turns_read != turns);
        let other = d.of != id;
        if (ended || other) && d.reading.is_none() {
            self.read_stand_details();
        }
    }

    /// How many of stand `id`'s turns have ended.
    fn stand_turns(&self, id: &StandId) -> usize {
        (self.stands.motions.get(id)).map_or(0, |m| m.turns())
    }

    /// The Details fold: closed, its heading; open, the stand's two
    /// servos as read, side by side, then the controller, Read Again and
    /// Copy Details.
    fn stand_details(&mut self, ui: &mut egui::Ui, pose: Option<StandPose>) {
        let open = self.stands.details_open;
        let r = egui::CollapsingHeader::new(DETAILS_HEADING)
            .id_salt("stand pane details")
            .open(Some(open))
            .show(ui, |ui| {
                self.follow_stand_details();
                self.stand_details_body(ui, pose);
            });
        if r.header_response.clicked() {
            self.stands.details_open = !open;
            if !open {
                self.read_stand_details();
            }
        }
    }

    fn stand_details_body(&mut self, ui: &mut egui::Ui, pose: Option<StandPose>) {
        let pal = theme::pal(ui);
        let reading = self.stands.details.reading.is_some();
        match &self.stands.details.got {
            None => {
                ui.label(RichText::new(READING).color(pal.text_secondary));
            }
            Some((Err(e), at)) => {
                ui.label(
                    RichText::new(format!("Couldn't read the stand ({at}): {e}")).color(pal.bad),
                );
            }
            Some((Ok(d), at)) => {
                let read = d.read();
                let servos = read.servos();
                // Rotation first, then tilt, as the stand is named.
                let mut cols: Vec<_> = servos.iter().collect();
                cols.sort_by_key(|s| match s.role() {
                    Some("rotation") => 0,
                    Some("tilt") => 1,
                    _ => 2,
                });
                details_grid(ui, &cols, pose);
                ui.label(
                    RichText::new(format!("Controller {} · read at {at}", read.controller()))
                        .color(pal.text_secondary),
                );
            }
        }
        let now = ui.input(|i| i.time);
        let copied = (self.stands.details.copied_at).is_some_and(|t| now - t < COPIED_S);
        let mut again = false;
        ui.horizontal(|ui| {
            let held = self.stands.setup.is_some();
            let r = ui
                .add_enabled(!held && !reading, egui::Button::new(READ_AGAIN))
                .on_disabled_hover_text(if held { SET_UP_HOLDS } else { READING });
            again = r.clicked();
            let ok = matches!(&self.stands.details.got, Some((Ok(_), _)));
            let words = if copied { COPIED } else { COPY_DETAILS };
            if ui.add_enabled(ok, egui::Button::new(words)).clicked() {
                if let Some((Ok(d), _)) = &self.stands.details.got {
                    ui.ctx()
                        .copy_text(d.text(&timegrapher_core::text_report::software()));
                    self.stands.details.copied_at = Some(now);
                    // Copied shows from the next frame, not the next input.
                    ui.ctx().request_repaint();
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_secs_f64(COPIED_S));
                }
            }
        });
        if copied {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        if again {
            self.read_stand_details();
        }
        if self.stands.details.reading.is_some() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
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
            (Some(StandDoing::NotConnected), _) => NOT_CONNECTED.to_string(),
            (Some(StandDoing::EStopped), _) => e_stop::HELD_LINE.to_string(),
            (Some(StandDoing::Turning), _) => position_card::TURNING_LINE.to_string(),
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
        let off = self.set_up_refused(i);
        let mut set_up = false;
        let room = ui.available_size();
        // The words' height as last drawn: it settles where they go.
        let words_id = ui.id().with("stand pane words");
        let words_h: f32 = ui.data(|d| d.get_temp(words_id)).unwrap_or(0.0);
        // The words' and Details' width as last drawn, likewise.
        let column_id = ui.id().with("stand pane column");
        let column_w: f32 = ui.data(|d| d.get_temp(column_id)).unwrap_or(WORDS_W);
        let names = self.position_names;
        let words = |ui: &mut egui::Ui, set_up: &mut bool| {
            ui.set_width(WORDS_W.min(room.x));
            let top = ui.cursor().top();
            ui.label(RichText::new(&title).color(pal.text_secondary));
            ui.label(
                RichText::new(here.name_in(names))
                    .font(theme::semibold(24.0))
                    .color(pal.text),
            );
            ui.label(RichText::new(&status).color(pal.text_secondary));
            let r = ui
                .add_enabled(off.is_none(), egui::Button::new("Set Up…"))
                .on_disabled_hover_text(off.as_deref().unwrap_or_default());
            *set_up = r.clicked();
            // Only with a drawing (Hugh 211 on #3358).
            let line = egui::Label::new(RichText::new(&line).color(pal.text_secondary));
            if pose.is_some() {
                ui.add(line.wrap());
            }
            let h = ui.cursor().top() - top;
            if h != words_h {
                // Laid out on a stale height: draw again before showing it.
                ui.data_mut(|d| d.insert_temp(words_id, h));
                ui.ctx()
                    .request_discard("the Stand pane's words changed height");
            }
        };
        // Out of `self` while drawn, so Details below can take `self`.
        let mut drawing = self.stands.pane_drawing.take();
        let mut draw = |ui: &mut egui::Ui, side: f32| {
            if let Some(p) = pose {
                let d = drawing
                    .get_or_insert_with(|| super::stand_drawing::StandDrawing::new(ui.ctx()));
                let at = super::stand_drawing::Pose {
                    rotation_deg: p.rotation_deg,
                    tilt_deg: p.tilt_deg,
                };
                d.show(ui, at, Vec2::splat(side));
            }
        };
        // The words, then Details at their foot: their width.
        let mut column = |ui: &mut egui::Ui, set_up: &mut bool| {
            let r = ui.vertical(|ui| {
                words(ui, set_up);
                self.stand_details(ui, pose);
            });
            r.response.rect.width()
        };
        let w = theme::scroll(egui::ScrollArea::vertical())
            .auto_shrink(false)
            .show(ui, |ui| match (pose, layout(room, column_w, words_h)) {
                (None, _) => column(ui, &mut set_up),
                (Some(_), Layout::Beside(side)) => {
                    ui.horizontal_top(|ui| {
                        draw(ui, side);
                        ui.add_space(GAP - ui.spacing().item_spacing.x);
                        column(ui, &mut set_up)
                    })
                    .inner
                }
                (Some(_), Layout::Under(side)) => {
                    ui.horizontal(|ui| {
                        ui.add_space(((room.x - side) / 2.0).max(0.0));
                        draw(ui, side);
                    });
                    column(ui, &mut set_up)
                }
            })
            .inner;
        let w = w.max(WORDS_W);
        if w != column_w {
            // Laid out on a stale width: draw again before showing it.
            ui.data_mut(|d| d.insert_temp(column_id, w));
            ui.ctx()
                .request_discard("the Stand pane's Details changed width");
        }
        self.stands.pane_drawing = drawing;
        if set_up {
            // Set Up shows over Settings (Walter 254 on #3290).
            let ctx = ui.ctx().clone();
            self.open_settings(crate::settings_window::Tab::Stations);
            self.set_up_stand(&ctx, i);
        }
    }
}

#[cfg(test)]
#[path = "stand_pane_tests.rs"]
mod tests;
