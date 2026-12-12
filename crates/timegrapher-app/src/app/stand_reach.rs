//! Set Up's Reach step (#3099, Norm 201): the rotation is jogged slowly
//! each way until the tilt cable is just taut, and **Reach Here** keeps how
//! far it went from 6 down, with its full turns. Nobody turns a servo by hand:
//! on this step the rotation's jogs are guarded (Slow, steps of at most
//! 1°), and a step into a taut cable stops, its torque off, until it is
//! jogged back. The held state is drawn from behind on the right, where
//! the tilt cable shows, and read back in words (Hugh 177); **Next** goes
//! on once both ways are kept. Every move, the guard and the words read
//! back are core's ([`timegrapher_core::stand::setup`]); these only show
//! them and ask.

use super::stand_drawing::FROM_BEHIND_RIGHT;
use super::*;
use timegrapher_core::stand::wind;

const REACH_WORDS: &str = "Jog the rotation slowly clockwise, as seen from the front, until \
     the tilt cable is just taut, then press Reach Here. Then do the same anticlockwise. Here a \
     jog goes at Slow, at most 1° a step, and stops if the cable pulls.";

/// On a stand built differently the ways are − and +, as on Teach: the app
/// can't know which way it turns the watch (Hugh 178).
const REACH_WORDS_DIFFERENTLY: &str = "Jog the rotation slowly with + until the tilt cable is \
     just taut, then press Reach Here. Then do the same with −. Here a jog goes at Slow, at most \
     1° a step, and stops if the cable pulls.";

const HELD_HINT: &str = "The stand as the software holds it, seen from behind on your right. \
     Drag to turn the view; double-click to turn it back.";

const NEXT_HINT: &str = "Keep this reach and go on";

/// Reach: the held state drawn and read back, what to do while the cable
/// is wound a full turn, the rotation's jogs, the reach kept so far with
/// Reach Here, and Next once both ways are kept.
pub(super) fn reach_step(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    let pal = theme::pal(ui);
    let words = match s.differently {
        true => REACH_WORDS_DIFFERENTLY,
        false => REACH_WORDS,
    };
    let words = RichText::new(words).size(12.5).color(pal.text_secondary);
    ui.add(egui::Label::new(words).wrap());
    held_view(ui, s, names);
    wound_line(ui, s);
    if let Some(edge) = &s.edge {
        ui.add(egui::Label::new(RichText::new(edge).size(12.0)).wrap());
    }
    // The rotation only: the tilt winds no cable round a part (Norm 192).
    let jogs = match s.differently {
        true => teach_jogs(),
        false => jogs(names),
    };
    jog_controls(ui, s, &jogs[..1]);
    let idle = s.busy.is_none();
    let rest = from_words(s, names);
    ui.horizontal_wrapped(|ui| {
        reach_button(ui, s, idle);
        let words = RichText::new(reach_words(s, &rest))
            .size(12.0)
            .color(pal.text_secondary);
        ui.add(egui::Label::new(words).wrap());
    });
    let next = match s.differently {
        true => Step::Teach,
        false => Step::Limits,
    };
    if ui
        .add_enabled(idle && !s.reach.contains(&None), theme::primary(ui, "Next"))
        .on_hover_text(NEXT_HINT)
        .clicked()
    {
        s.enter(next);
    }
}

/// Where angles are from: 6 down in the user's names, or where teaching
/// started on a stand built differently.
fn from_words(s: &StandSetup, names: PositionNames) -> String {
    match s.differently {
        true => "where teaching started".into(),
        false => setup::rest_name(names),
    }
}

/// The held state, the one place it is drawn (Hugh 177): both servos at
/// the angles the software holds, from behind on the right, and the same
/// read back in words. Nothing while it isn't known.
pub(super) fn held_view(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    let Some([rotation_deg, tilt_deg]) = s.held_at else {
        return;
    };
    let drawing = (s.held_drawing)
        .get_or_insert_with(|| StandDrawing::from_view(ui.ctx(), FROM_BEHIND_RIGHT));
    let size = Vec2::new(SETUP_W, s.drawing_h);
    let pose = Pose {
        rotation_deg,
        tilt_deg,
    };
    drawing.show(ui, pose, size).on_hover_text(HELD_HINT);
    let read = setup::read_back_words([rotation_deg, tilt_deg], names);
    ui.add(egui::Label::new(RichText::new(read).size(12.5)).wrap());
}

/// What to do while the rotation is wound a full turn or more, if it is.
fn wound_line(ui: &mut egui::Ui, s: &StandSetup) {
    if let Some(w) = &s.wound {
        ui.add(egui::Label::new(RichText::new(w).size(12.0)).wrap());
    }
}

/// The reach recorded so far, from `rest`.
fn reach_words(s: &StandSetup, rest: &str) -> String {
    let way = |d: Option<f64>| {
        d.map_or("not yet".to_string(), |d| {
            format!("{:.0}°{}", d.round(), wind::turns_words(d))
        })
    };
    match s.differently {
        true => format!(
            "Reach from {rest}: with − {}, with + {}.",
            way(s.reach[0]),
            way(s.reach[1])
        ),
        false => format!(
            "Reach from {rest}, as seen from the front: anticlockwise {}, clockwise {}.",
            way(s.reach[0]),
            way(s.reach[1])
        ),
    }
}

/// Reach Here: keep where the rotation is now as its reach that way.
fn reach_button(ui: &mut egui::Ui, s: &mut StandSetup, idle: bool) {
    let b = theme::secondary(ui, "Reach Here");
    if ui
        .add_enabled(idle && s.angles.is_some(), b)
        .on_hover_text("Keep where the rotation is now as how far it reaches that way")
        .clicked()
    {
        s.ask(Ask::Reach, Busy::Reaching);
    }
}

/// On Limits: the reach kept on the Reach step, and what to do while the
/// cable is wound a full turn or more. `rest` is 6 down in the user's names.
pub(super) fn reach_summary(ui: &mut egui::Ui, s: &StandSetup, rest: &str) {
    let words = RichText::new(reach_words(s, rest))
        .size(12.0)
        .color(theme::pal(ui).text_secondary);
    ui.add(egui::Label::new(words).wrap());
    wound_line(ui, s);
}

#[cfg(test)]
#[path = "stand_reach_tests.rs"]
mod tests;
