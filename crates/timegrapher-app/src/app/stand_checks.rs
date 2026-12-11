//! Set Up's Check and Limits steps, the step after Finish, and the prompt
//! for a stand that stands outside its limits (#3030, S7b). Every move,
//! the reach check and its words are core's
//! ([`timegrapher_core::stand::setup`]); these only show them and ask.

use super::*;
use timegrapher_core::stand::setup::{angle_words, reach, JOG_NAMES};
use timegrapher_core::stand::wind;

/// The limits as the sheet holds them, as typed: rotation then tilt, each
/// low then high.
#[derive(Debug, Default)]
pub(super) struct Ends {
    text: [[String; 2]; 2],
}

impl From<StandLimits> for Ends {
    fn from(l: StandLimits) -> Self {
        Ends {
            text: [l.rotation, l.tilt].map(|ends| ends.map(typed)),
        }
    }
}

/// An angle as the sheet types it into a field: tenths, without a
/// trailing ".0".
fn typed(deg: f64) -> String {
    // Adding 0.0 turns a -0.0 into 0.0.
    let tenths = (deg * 10.0).round() / 10.0 + 0.0;
    // Written with the minus sign, as Now writes it (Walter 187).
    format!("{tenths}").replace('-', "−")
}

/// A typed angle: "-135", "−135.0", "+180°".
fn parse_deg(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('°').replace('−', "-");
    t.trim().parse::<f64>().ok().filter(|d| d.is_finite())
}

impl Ends {
    /// The limits, once all four are numbers.
    pub(super) fn limits(&self) -> Option<StandLimits> {
        let [r, t] = &self.text;
        let pair = |e: &[String; 2]| Some([parse_deg(&e[0])?, parse_deg(&e[1])?]);
        Some(StandLimits {
            rotation: pair(r)?,
            tilt: pair(t)?,
        })
    }

    /// Set end `end` (0 low, 1 high) of the servo at index `k` of
    /// [`CHECKS`] to `deg`.
    pub(super) fn set(&mut self, k: usize, end: usize, deg: f64) {
        self.text[k][end] = typed(deg);
    }
}

/// Check's words for each servo of [`CHECKS`]: while it moves, then the
/// question, in the words of docs/reference/stand-vocabulary.md.
const CHECK_WORDS: [(&str, &str); 2] = [
    (
        "Rotating the watch 45° clockwise, as seen from the front…",
        "Did the watch rotate 45° clockwise, as seen from the front, as the drawing shows?",
    ),
    (
        "Tilting the watch 45°, the clamp toward you…",
        "Did the clamp come 45° toward you, the dial turning to face your left, as the drawing \
         shows?",
    ),
];

/// Check's answers (#3030, Set Up step 3) and their hints.
const SEENS: [(Seen, &str, &str); 3] = [
    (Seen::Yes, "Yes", "It went as the drawing shows"),
    (
        Seen::OtherWay,
        "It Went the Other Way",
        "Turn it back, take that as this servo's way, and move it again",
    ),
    (
        Seen::SomethingElse,
        "Something Else",
        "Turn it back and tell again which servo does what",
    ),
];

/// Limits' words, 6D named as the user names positions (Hugh 149).
fn limits_words(zero: &str) -> String {
    format!(
        "Jog each servo to each end its cables allow and press Set Here, or type the angles. \
         Angles are from {zero}: rotation + clockwise, as seen from the front; tilt + with the \
         clamp toward you."
    )
}

/// A limit's field: wide enough for "−135.3".
const LIMIT_W: f32 = 58.0;

const SET_HERE_HINT: &str = "Take where this servo is now as this limit";

fn finish_hint(zero: &str) -> String {
    format!("Keep these limits and move the stand back to {zero}")
}

/// The words after Finish.
pub(super) fn finished_words(zero: &str) -> String {
    format!("The limits are kept and the stand is back at {zero}. It is set up.")
}

const BACK_WORDS: &str = "It is back between its limits.";

/// Check: the drawing at the pose the move should reach, and, once it
/// stops there, what did it do.
pub(super) fn check_step(ui: &mut egui::Ui, s: &mut StandSetup, n: usize, names: PositionNames) {
    let role = CHECKS[n];
    let to = setup::check_pose(role);
    let pose = Pose {
        rotation_deg: to.rotation_deg,
        tilt_deg: to.tilt_deg,
    };
    let drawing = s.drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
    let size = Vec2::new(SETUP_W, s.drawing_h);
    drawing.show(ui, pose, size).on_hover_text(
        "Where the stand should be now. Drag to turn the view; double-click to turn it back.",
    );
    let (moving, question) = CHECK_WORDS[n];
    match s.busy {
        Some(Busy::Checking(_)) => {
            ui.label(moving);
            return;
        }
        Some(Busy::Returning(..)) => {
            ui.label(format!("Moving it back to {}…", setup::rest_name(names)));
            return;
        }
        _ => {}
    }
    ui.add(egui::Label::new(question).wrap());
    let idle = s.busy.is_none();
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        for (seen, words, hint) in SEENS {
            if ui
                .add_enabled(idle, egui::Button::new(words))
                .on_hover_text(hint)
                .clicked()
            {
                pick = Some(seen);
            }
        }
    });
    if let Some(seen) = pick {
        s.seen(role, seen);
    }
}

/// Limits: each servo's two ends, set here or typed; the jog controls;
/// what the limits miss; Finish.
pub(super) fn limits_step(ui: &mut egui::Ui, s: &mut StandSetup, names: PositionNames) {
    let pal = theme::pal(ui);
    let rest = setup::rest_name(names);
    let words = RichText::new(limits_words(&rest))
        .size(12.5)
        .color(pal.text_secondary);
    ui.add(egui::Label::new(words).wrap());
    let idle = s.busy.is_none();
    egui::Grid::new("stand limits")
        .num_columns(6)
        .spacing([6.0, 6.0])
        .show(ui, |ui| {
            for (k, role) in CHECKS.into_iter().enumerate() {
                let name = match role {
                    Role::Rotation => "Rotation",
                    Role::Tilt => "Tilt",
                };
                ui.label(name);
                // Each end named as its jog button is: the rotation's
                // anticlockwise and clockwise limits, the tilt's clamp
                // away from you and toward you (stand vocabulary, 5b).
                for (end, label) in JOG_NAMES[k].into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).color(pal.text_secondary));
                        ui.add(
                            egui::TextEdit::singleline(&mut s.ends.text[k][end])
                                .desired_width(LIMIT_W)
                                .min_size(Vec2::new(LIMIT_W, 0.0)),
                        );
                    });
                    let here = s.angles.map(|a| a[k]);
                    let b = ui
                        .add_enabled(idle && here.is_some(), egui::Button::new("Set Here"))
                        .on_hover_text(SET_HERE_HINT);
                    if let (true, Some(deg)) = (b.clicked(), here) {
                        s.ends.set(k, end, deg);
                    }
                }
                // Labelled as each end is (Hugh 149).
                ui.horizontal(|ui| {
                    if let Some(a) = s.angles {
                        ui.label(RichText::new("Now").color(pal.text_secondary));
                        ui.label(angle_words(a[k]));
                    }
                })
                .response
                .on_hover_text(format!("Where this servo is now, from {rest}"));
                ui.end_row();
            }
        });
    jog_controls(ui, s, &jogs(names));
    reach_line(ui, s, idle, &rest);
    let limits = s.ends.limits();
    let said = match limits.map(|l| reach(&l, names)) {
        None => vec!["Type a number of degrees for each limit.".to_string()],
        Some(Ok(missed)) if missed.is_empty() => {
            vec!["These limits reach every position and poise stop.".to_string()]
        }
        Some(Ok(missed)) => missed,
        Some(Err(e)) => vec![e],
    };
    for line in said {
        let words = RichText::new(line).size(12.0).color(pal.text_secondary);
        ui.add(egui::Label::new(words).wrap());
    }
    if s.busy == Some(Busy::Finishing) {
        ui.label(format!(
            "Keeping the limits and moving the stand back to {rest}…"
        ));
    }
    let ok = limits.filter(|l| reach(l, names).is_ok());
    if ui
        .add_enabled(idle && ok.is_some(), theme::primary(ui, "Finish"))
        .on_hover_text(finish_hint(&rest))
        .clicked()
    {
        if let Some(l) = ok {
            s.ask(Ask::Finish(l, names), Busy::Finishing);
        }
    }
}

/// Reach (#3099, Norm 192 section 2): the person turns the rotation by
/// hand each way until the tilt cable is just taut and presses Reach
/// Here; Finish needs both. The words say what is kept so far, and how,
/// while an end is missing (Hugh 169). `rest` is 6D in the user's names.
pub(super) fn reach_line(ui: &mut egui::Ui, s: &mut StandSetup, idle: bool, rest: &str) {
    let pal = theme::pal(ui);
    let words = RichText::new(reach_words(s, rest))
        .size(12.0)
        .color(pal.text_secondary);
    ui.add(egui::Label::new(words).wrap());
    if s.reach.contains(&None) {
        let how = RichText::new(REACH_HOW)
            .size(12.0)
            .color(pal.text_secondary);
        ui.add(egui::Label::new(how).wrap());
    }
    reach_button(ui, s, idle);
}

/// How to record the reach, while an end is missing (Hugh 169).
const REACH_HOW: &str = "Rotate the head by hand until the tilt cable is just taut, then press \
                         Reach Here. Do it clockwise and anticlockwise.";

/// The reach recorded so far, from `rest`.
fn reach_words(s: &StandSetup, rest: &str) -> String {
    let way = |d: Option<f64>| {
        d.map_or("not yet".to_string(), |d| {
            format!("{:.0}°{}", d.round(), wind::turns_words(d))
        })
    };
    format!(
        "Reach from {rest}, as seen from the front: anticlockwise {}, clockwise {}.",
        way(s.reach[0]),
        way(s.reach[1])
    )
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

/// [`reach_line`] in one row, where the sheet is short of room (Teach):
/// the button, then what is recorded, how in its hover.
pub(super) fn reach_row(ui: &mut egui::Ui, s: &mut StandSetup, idle: bool, rest: &str) {
    let pal = theme::pal(ui);
    ui.horizontal_wrapped(|ui| {
        reach_button(ui, s, idle);
        let words = RichText::new(reach_words(s, rest))
            .size(12.0)
            .color(pal.text_secondary);
        ui.add(egui::Label::new(words).wrap())
            .on_hover_text(REACH_HOW);
    });
}

/// After Finish: set up, and anything the limits miss.
pub(super) fn finished_step(ui: &mut egui::Ui, s: &StandSetup, names: PositionNames) {
    let rest = setup::rest_name(names);
    finished_lines(ui, &finished_words(&rest), &s.missed);
}

/// The words after Finish, then each line of what it left out.
pub(super) fn finished_lines(ui: &mut egui::Ui, words: &str, missed: &[String]) {
    ui.add(egui::Label::new(words).wrap());
    let pal = theme::pal(ui);
    for line in missed {
        let words = RichText::new(line).size(12.0).color(pal.text_secondary);
        ui.add(egui::Label::new(words).wrap());
    }
}

/// A stand outside its limits: why, and the jog controls until it is
/// back between them; then Motors goes on at a press.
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
                .add_enabled(idle, theme::primary(ui, "Go On to Motors"))
                .on_hover_text("Set the stand up again from its first step")
                .clicked()
            {
                s.show(0);
            }
        }
    }
}

#[cfg(test)]
#[path = "stand_checks_tests.rs"]
mod tests;
