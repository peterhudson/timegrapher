//! The Stand pane (Hugh 200's spec on #3286): the servo stand of the
//! station on show, drawn as the app believes it is, at the position
//! the Current Position card shows, by Set Up's settings (core's
//! [`Turner::pose_at`]), as large as the pane allows (#3347); where it
//! is in words, Set Up…, and what to do when the real stand looks
//! different. Status only: the card moves the stand, and Esc or the
//! card's red button is the E-STOP. A station with no servo stand has
//! the pane greyed.

use super::*;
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
/// pane `room` across whose words stand `words_h` tall. The drawing is
/// never less than [`DRAWING_MIN`], the pane scrolling; where neither
/// gives that, the words go beside it if the pane is wide enough.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Layout {
    Beside(f32),
    Under(f32),
}

pub(super) fn layout(room: Vec2, words_h: f32) -> Layout {
    let beside = room.y.min(room.x - WORDS_W - GAP);
    let under = room.x.min(room.y - words_h);
    if beside >= under && beside >= DRAWING_MIN {
        Layout::Beside(beside)
    } else if under >= DRAWING_MIN || room.x - WORDS_W - GAP < DRAWING_MIN {
        Layout::Under(under.max(DRAWING_MIN))
    } else {
        // Too short for either, but wide: the words stay in view beside
        // the least drawing (Walter 281 on #3358).
        Layout::Beside(DRAWING_MIN)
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
        let status = match (doing, pose) {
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
        };
        let title = format!("{}'s stand", self.station_title(i));
        let line = self.looks_different(i);
        let off = self.set_up_refused(i);
        let mut set_up = false;
        let room = ui.available_size();
        // The words' height as last drawn: it settles where they go.
        let words_id = ui.id().with("stand pane words");
        let words_h: f32 = ui.data(|d| d.get_temp(words_id)).unwrap_or(0.0);
        let words = |ui: &mut egui::Ui, set_up: &mut bool| {
            ui.set_width(WORDS_W.min(room.x));
            let top = ui.cursor().top();
            ui.label(RichText::new(&title).color(pal.text_secondary));
            ui.label(
                RichText::new(here.name_in(self.position_names))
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
        let drawing = &mut self.stands.pane_drawing;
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
        theme::scroll(egui::ScrollArea::vertical())
            .auto_shrink(false)
            .show(ui, |ui| match (pose, layout(room, words_h)) {
                (None, _) => words(ui, &mut set_up),
                (Some(_), Layout::Beside(side)) => {
                    ui.horizontal_top(|ui| {
                        draw(ui, side);
                        ui.add_space(GAP - ui.spacing().item_spacing.x);
                        ui.vertical(|ui| words(ui, &mut set_up));
                    });
                }
                (Some(_), Layout::Under(side)) => {
                    ui.horizontal(|ui| {
                        ui.add_space(((room.x - side) / 2.0).max(0.0));
                        draw(ui, side);
                    });
                    words(ui, &mut set_up);
                }
            });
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
