//! Set Up's last picture, **Try It** (Hugh 189's spec on #3219), the
//! words once set up, and the prompt for a stand that stands outside its
//! limits (#3030). Every move, pose and word of fact is core's
//! ([`timegrapher_core::stand::setup`]); these only show them and ask.

use super::*;

const TRY_HEADLINE: &str = "Watch it move";
const TRY_QUESTION: &str = "Did your stand move the same way?";

/// The words after Finish.
pub(super) const FINISHED_WORDS: &str = "This stand is set up.";

const BACK_WORDS: &str = "It is back between its limits.";

/// Try It's words: where it turns, named in `names`.
fn try_text(names: PositionNames) -> String {
    format!(
        "It turns to {}, tilts the clamp toward you, then comes back. The picture moves with it.",
        setup::try_turn_name(names)
    )
}

/// Try It: the drawing following the stand, captioned with the move
/// running, then the question once it is back (`n` 3).
pub(super) fn try_step(ui: &mut egui::Ui, s: &mut StandSetup, n: usize, names: PositionNames) {
    let room = ui.available_width();
    let at = layout(ui, 0.0);
    let (size, column) = (at.size, at.column);
    let pose = match s.angles {
        Some([rotation_deg, tilt_deg]) => setup::Pose {
            rotation_deg,
            tilt_deg,
        },
        None => setup::rest_pose(),
    };
    let caption = (n < setup::TRY_MOVES).then(|| setup::try_words(n, names));
    let answer = |ui: &mut egui::Ui, s: &mut StandSetup, w: f32| {
        try_words_column(ui, s, n, w, names);
    };
    if at.narrow {
        try_drawing(ui, s, pose, size, caption.as_deref());
        answer(ui, s, room);
        return;
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| try_drawing(ui, s, pose, size, caption.as_deref()));
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.set_width(column);
            answer(ui, s, column);
        });
    });
}

/// The drawing at `pose`, `size`, its `caption` on it at the top left.
fn try_drawing(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    pose: setup::Pose,
    size: Vec2,
    caption: Option<&str>,
) {
    let resp = drawing(ui, s, pose, size)
        .on_hover_text("The stand as it reads now. Drag to turn the view.");
    if let Some(words) = caption {
        let at = resp.rect.left_top() + Vec2::new(16.0, 14.0);
        ui.painter().text(
            at,
            egui::Align2::LEFT_TOP,
            words,
            theme::semibold(16.0),
            theme::pal(ui).text,
        );
    }
}

/// Try It's column, `w` wide: what it does, then Yes or No once the
/// stand is back (`n` 3).
fn try_words_column(ui: &mut egui::Ui, s: &mut StandSetup, n: usize, w: f32, names: PositionNames) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(TRY_HEADLINE).font(theme::semibold(20.0)));
    ui.add(egui::Label::new(RichText::new(try_text(names)).size(14.0)).wrap());
    ui.add_space(8.0);
    let asking = n >= setup::TRY_MOVES;
    let question = RichText::new(TRY_QUESTION).font(theme::semibold(15.0));
    ui.label(match asking {
        true => question.color(pal.text),
        false => question.color(pal.text_tertiary),
    });
    let idle = asking && s.busy.is_none();
    let yes = theme::primary(ui, "Yes, the Same Way").min_size(Vec2::new(w, 36.0));
    if ui
        .add_enabled(idle, yes)
        .on_hover_text(format!(
            "Keep the stand's limits and bring it back to {}",
            setup::rest_words(names)
        ))
        .clicked()
    {
        s.ask(Ask::Finish(names), Busy::Finishing);
    }
    let no = theme::secondary(ui, "No").min_size(Vec2::new(w, 32.0));
    if ui
        .add_enabled(idle, no)
        .on_hover_text("Go back and pick which motor did what again")
        .clicked()
    {
        s.ask_again();
    }
}

/// After Finish: set up, and anything the limits miss.
pub(super) fn finished_step(ui: &mut egui::Ui, s: &StandSetup) {
    finished_lines(ui, FINISHED_WORDS, &s.missed);
}

/// The words after Finish, then each line of what it left out.
pub(super) fn finished_lines(ui: &mut egui::Ui, words: &str, missed: &[String]) {
    ui.add(egui::Label::new(RichText::new(words).font(theme::semibold(20.0))).wrap());
    let pal = theme::pal(ui);
    for line in missed {
        let words = RichText::new(line).size(13.0).color(pal.text_secondary);
        ui.add(egui::Label::new(words).wrap());
    }
}

/// A stand outside its limits: why, and the jog controls until it is
/// back between them; then Which Motor goes on at a press.
pub(super) fn outside_step(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    if s.busy == Some(Busy::Looking) {
        ui.label("Reading the stand…");
    }
    match s.outside.clone() {
        Some(words) => {
            ui.add(egui::Label::new(words).wrap());
            // A stand taught position by position names its jogs as
            // Teach does, and the words above name those (Felix 43).
            let jogs = match s.differently {
                true => teach_jogs(),
                false => jogs(names),
            };
            jog_controls(ui, s, &jogs);
        }
        None => {
            ui.label(BACK_WORDS);
            let idle = s.busy.is_none() && s.servos.is_some();
            if ui
                .add_enabled(idle, theme::primary(ui, "Go On to Which Motor"))
                .on_hover_text("Set the stand up again from its first step")
                .clicked()
            {
                s.ask_again();
            }
        }
    }
}

#[cfg(test)]
#[path = "stand_checks_tests.rs"]
mod tests;
