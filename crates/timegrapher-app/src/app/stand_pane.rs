//! The Stand pane (Hugh 200's spec on #3286): the servo stand of the
//! station on show, drawn as the app believes it is, at the position
//! the Current Position card shows, by Set Up's settings (core's
//! [`Turner::pose_at`]); where it is in words, Set Up…, and what to do
//! when the real stand looks different. Status only: the card moves the
//! stand. A station with no servo stand has the pane greyed.

use super::*;
use timegrapher_core::stand::setup::{angle_words, Pose as StandPose};
use timegrapher_core::stand::turn::Turner;
use timegrapher_core::stop::Stop;

/// Why the pane is greyed in the pane menus and the icon bar.
pub(super) const PANE_OFF: &str = "Only for a station with a servo stand";
/// The pane's last line.
pub(super) const LOOKS_DIFFERENT: &str = "Real stand looks different? Stop, then Set Up again.";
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
    "- Stop Esc is the E-STOP, as Esc: every stand stops where it is. Held, it opens All \
     Clear.",
    "- Set Up… opens the stand's Set Up, as on its station's card.",
    "- Only for a station with a servo stand: otherwise the pane is greyed.",
];

/// The drawing's side at most, points.
const DRAWING_MAX: f32 = 360.0;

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

    /// The Stand pane: the drawing at the left, and beside it the
    /// station's stand, where it is, how it holds, Set Up… and the last
    /// line, which goes first where the pane is narrow.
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
        let side = (ui.available_height().min(ui.available_width() / 2.0)).clamp(1.0, DRAWING_MAX);
        let title = format!("{}'s stand", self.station_title(i));
        let (mut set_up, mut stop) = (false, false);
        ui.horizontal_top(|ui| {
            if let Some(p) = pose {
                let d = self
                    .stands
                    .pane_drawing
                    .get_or_insert_with(|| super::stand_drawing::StandDrawing::new(ui.ctx()));
                let at = super::stand_drawing::Pose {
                    rotation_deg: p.rotation_deg,
                    tilt_deg: p.tilt_deg,
                };
                d.show(ui, at, Vec2::splat(side));
            }
            ui.vertical(|ui| {
                ui.label(RichText::new(title).color(pal.text_secondary));
                ui.label(
                    RichText::new(here.name_in(self.position_names))
                        .font(theme::semibold(20.0))
                        .color(pal.text),
                );
                ui.label(RichText::new(status).color(pal.text_secondary));
                ui.horizontal(|ui| {
                    // The E-STOP, or All Clear while it holds (#3285).
                    let held = doing == Some(StandDoing::EStopped);
                    let words = match held {
                        true => e_stop::HELD_BUTTON,
                        false => position_card::STOP_BUTTON,
                    };
                    let red = egui::Button::new(RichText::new(words).color(egui::Color32::WHITE))
                        .fill(pal.bad)
                        .corner_radius(theme::CONTROL_RADIUS);
                    if ui.add(red).clicked() {
                        match held {
                            true => ui.data_mut(|d| d.insert_temp(e_stop::open_id(), true)),
                            false => stop = true,
                        }
                    }
                    let off = self.set_up_refused(i);
                    let r = ui
                        .add_enabled(off.is_none(), egui::Button::new("Set Up…"))
                        .on_disabled_hover_text(off.as_deref().unwrap_or_default());
                    set_up = r.clicked();
                });
                // The last line goes first where it doesn't fit whole.
                let wide = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        LOOKS_DIFFERENT.into(),
                        egui::TextStyle::Body.resolve(ui.style()),
                        pal.text,
                    )
                    .size()
                    .x
                });
                if wide <= ui.available_width() {
                    ui.label(RichText::new(LOOKS_DIFFERENT).color(pal.text_secondary));
                }
            });
        });
        if stop {
            self.stop_pressed();
        }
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
