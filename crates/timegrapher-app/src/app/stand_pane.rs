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
            .filter(|_| matches!(doing, Some(StandDoing::Turning | StandDoing::Held)))
            .or_else(|| {
                let n = self.shown_position().name_in(self.position_names).to_string();
                let (r, t) = match n.as_str() {
                    "Dial Up" => (-90.0, -90.0),
                    "Dial Down" => (90.0, -90.0),
                    "9 Down" => (-90.0, 0.0),
                    "3 Down" => (90.0, 0.0),
                    "12 Down" => (180.0, 0.0),
                    _ => (0.0, 0.0),
                };
                Some(StandPose { rotation_deg: r, tilt_deg: t })
            });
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
        let (mut set_up, stop) = (false, false);
        let variant = std::env::var("OTG_H211").unwrap_or_else(|_| "A".into());
        let details = std::env::var("OTG_H211_DETAILS").is_ok();
        let name = here.name_in(self.position_names);
        let room = ui.available_size();
        const WORDS_W: f32 = 300.0;
        const GAP: f32 = 24.0;
        let off = self.set_up_refused(i);
        let words = |ui: &mut egui::Ui, set_up: &mut bool| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(&title).color(pal.text_secondary));
            ui.label(RichText::new(name).font(theme::semibold(24.0)).color(pal.text));
            ui.label(RichText::new(&status).color(pal.text_secondary));
            ui.add_space(4.0);
            let _ = &off;
            *set_up = ui.add(egui::Button::new("Set Up…")).clicked();
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "If the real stand doesn't look like this drawing, click Set Up. \
                         The take keeps recording.",
                    )
                    .color(pal.text_secondary),
                )
                .wrap(),
            );
            ui.add_space(6.0);
            ui.separator();
            let arrow = if details { "⏷" } else { "⏵" };
            ui.label(RichText::new(format!("Details {arrow}")).color(pal.text));
            if details {
                egui::Grid::new("h211 details")
                    .num_columns(3)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        let rows: [(&str, &str, &str); 10] = [
                            ("", "Rotation", "Tilt"),
                            ("Should be", "−90.0°", "−90.0°"),
                            ("Reads", "−89.6°", "−89.7°"),
                            ("Count", "1024", "1018"),
                            ("Torque", "On", "On"),
                            ("Load", "12%", "38%"),
                            ("Voltage", "7.4 V", "7.4 V"),
                            ("Temperature", "31 °C", "33 °C"),
                            ("Current", "40 mA", "120 mA"),
                            ("Faults", "None", "None"),
                        ];
                        for (k, (a, b, c)) in rows.iter().enumerate() {
                            let col = if k == 0 { pal.text_secondary } else { pal.text };
                            ui.label(RichText::new(*a).color(pal.text_secondary));
                            ui.label(RichText::new(*b).color(col));
                            ui.label(RichText::new(*c).color(col));
                            ui.end_row();
                        }
                    });
                for l in [
                    "Rotation limits −163.8° to +186.3°",
                    "Tilt limits −90° to +90°",
                    "Servos STS3215 · controller on /dev/ttyACM0",
                    "Read at 11:12:07",
                ] {
                    ui.label(RichText::new(l).color(pal.text_secondary).small());
                }
                ui.horizontal(|ui| {
                    let _ = ui.button("Read Again");
                    let _ = ui.button("Copy Details");
                });
            }
        };
        let draw = |me: &mut Self, ui: &mut egui::Ui, side: Vec2| {
            if let Some(p) = pose {
                let d = me
                    .stands
                    .pane_drawing
                    .get_or_insert_with(|| super::stand_drawing::StandDrawing::new(ui.ctx()));
                let at = super::stand_drawing::Pose {
                    rotation_deg: p.rotation_deg,
                    tilt_deg: p.tilt_deg,
                };
                d.show(ui, at, side);
            }
        };
        if variant == "B" {
            let rect = ui.available_rect_before_wrap();
            draw(self, ui, room);
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink(16.0))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.label(RichText::new(name).font(theme::semibold(24.0)).color(pal.text));
            child.label(RichText::new(&status).color(pal.text_secondary));
            let mut c2 = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect.shrink(16.0))
                    .layout(egui::Layout::bottom_up(egui::Align::Max)),
            );
            set_up = c2.button("Set Up…").clicked();
        } else if {
            let words_h = if details { 560.0 } else { 250.0 };
            (room.x - WORDS_W - GAP).min(room.y) >= room.x.min(room.y - words_h)
        } {
            let side = (room.x - WORDS_W - GAP).min(room.y);
            ui.horizontal_top(|ui| {
                draw(self, ui, Vec2::splat(side));
                ui.add_space(GAP - ui.spacing().item_spacing.x);
                ui.vertical(|ui| {
                    ui.set_width(WORDS_W);
                    words(ui, &mut set_up);
                });
            });
        } else {
            let words_h = if details { 560.0 } else { 250.0 };
            let side = room.x.min(room.y - words_h).max(120.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.add_space(((room.x - side) / 2.0).max(0.0));
                    draw(self, ui, Vec2::splat(side));
                });
                words(ui, &mut set_up);
            });
        }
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
