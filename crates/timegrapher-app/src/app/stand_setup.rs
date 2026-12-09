//! Set Up a motorised stand (#3030, S7a), from its station's Stand row: a
//! sheet with the steps Motors · Match · Check · Limits. This step builds
//! the first two. **Motors** moves each servo a few degrees each way in
//! turn and asks what it did, which gives the servos' roles. **Match**
//! shows the reference stand drawn at its rest pose (6D) and jogs the
//! real one until it matches; It Matches keeps both zeros. Check and
//! Limits come with S7b.
//!
//! The stand's controller is opened by the press of Set Up and held by a
//! thread of the sheet's own until the sheet closes, when the torque goes
//! off where the stand is. Every move is core's
//! ([`timegrapher_core::stand::setup`]); the sheet only asks for them and
//! shows what is running. A jog button or arrow key held keeps the stand
//! moving at the speed chosen until it is let go; Space or Escape stops it.

use super::stand_drawing::{Pose, StandDrawing};
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stand::setup::{
    self, Did, Role, Roles, RolesFault, SetUp, Speed, JOG_STEPS_DEG,
};

/// What the sheet asks its thread to do.
#[derive(Debug, PartialEq)]
enum Ask {
    Show(u8),
    KeepRoles(Roles),
    Hold {
        role: Role,
        step_deg: f64,
        speed: Speed,
    },
    Match,
}

/// What the thread answers: the stand opened (its two servos), or the
/// last ask done.
enum Answer {
    Opened(Result<[u8; 2], String>),
    Done(Result<(), String>),
}

/// What the thread is doing now.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Busy {
    Opening,
    Showing(u8),
    Keeping,
    Jogging,
    Matching,
}

/// The sheet's step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Showing the servo at this index of the two, and asking what it did.
    Motors(usize),
    Match,
    /// Both zeros kept: Check and Limits come next.
    Matched,
}

/// The steps as the sheet's header names them.
const STEPS: [&str; 4] = ["Motors", "Match", "Check", "Limits"];

/// What holds a jog: a button (by role and way) or an arrow key.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Button,
    Key(egui::Key),
}

/// A jog held.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    role: Role,
    sign: f64,
    by: By,
}

/// One stand's Set Up sheet.
pub(crate) struct StandSetup {
    title: String,
    servos: Option<[u8; 2]>,
    step: Step,
    did: [Option<Did>; 2],
    asks: Sender<Ask>,
    answers: Receiver<Answer>,
    /// Set to stop a held jog.
    stop: Arc<AtomicBool>,
    busy: Option<Busy>,
    fault: Option<String>,
    jog_step: f64,
    speed: Speed,
    held: Option<Held>,
    drawing: Option<StandDrawing>,
    /// The drawing's height now: stepped down to fit a short window.
    drawing_h: f32,
}

/// The sheet's width, and the drawing's heights in it: the tallest that
/// lets the whole sheet fit the window, else the shortest.
const SETUP_W: f32 = 460.0;
const DRAWING_H: [f32; 4] = [340.0, 280.0, 220.0, 160.0];
/// Room kept between the sheet and the window's top and bottom edges.
const SHEET_ROOM: f32 = 12.0;

/// The words of the Motors answers, as #3030 gives them.
const DIDS: [(Did, &str); 3] = [
    (Did::Tilted, "Tilted the Watch"),
    (Did::Turned, "Turned It on Its Dial"),
    (Did::Nothing, "Nothing Moved"),
];

const MATCH_WORDS: &str = "Jog the stand until it looks like the drawing: the silver tube \
     upright, the cradle level below it, the crown in the clamp, the dial toward you with 12 at \
     the top.";

const MATCHED_WORDS: &str = "The stand's rest pose, 6D, is kept. Check and Limits come next.";

const KEYS_WORDS: &str = "Arrow keys jog too. Space stops.";

const CLOSE_HINT: &str = "Stop setting up this stand. What it has kept stays kept.";
const DONE_HINT: &str = "Close Set Up. Check and Limits come next.";

/// The thread that holds the stand's controller while the sheet is open.
fn run(
    id: StandId,
    asks: Receiver<Ask>,
    answers: Sender<Answer>,
    stop: Arc<AtomicBool>,
    ctx: egui::Context,
) {
    let mut s = match SetUp::open(&id) {
        Ok(s) => s,
        Err(e) => {
            let _ = answers.send(Answer::Opened(Err(e)));
            ctx.request_repaint();
            return;
        }
    };
    let _ = answers.send(Answer::Opened(Ok(s.servos())));
    ctx.request_repaint();
    for ask in asks {
        let done = match ask {
            Ask::Show(bus_id) => s.show(bus_id),
            Ask::KeepRoles(r) => s.keep_roles(r),
            Ask::Hold {
                role,
                step_deg,
                speed,
            } => s.hold(role, step_deg, speed, &stop),
            Ask::Match => s.matched(),
        };
        if answers.send(Answer::Done(done)).is_err() {
            break;
        }
        ctx.request_repaint();
    }
    // Dropping `s` switches the torque off where the stand is.
}

/// The words for a Motors answer that gives no roles.
fn roles_fault_words(f: RolesFault) -> String {
    match f {
        RolesFault::NothingMoved(id) => format!(
            "The servo on bus ID {id} didn't move. Check its cable and power, then move them \
             again."
        ),
        RolesFault::Same => "Both servos did the same, but one should tilt the watch and the \
                             other turn it on its dial. Move them again and watch each."
            .into(),
    }
}

impl StandSetup {
    /// Open stand `id`, titled `title`: the thread opens its controller
    /// now.
    fn open(ctx: &egui::Context, id: StandId, title: String) -> StandSetup {
        let (sheet, asked, answered) = StandSetup::new(title);
        let (stop, ctx) = (Arc::clone(&sheet.stop), ctx.clone());
        std::thread::Builder::new()
            .name("stand set up".into())
            .spawn(move || run(id, asked, answered, stop, ctx))
            .ok();
        sheet
    }

    /// A sheet opening, and the thread's ends of its two channels.
    fn new(title: String) -> (StandSetup, Receiver<Ask>, Sender<Answer>) {
        let (asks, asked) = mpsc::channel();
        let (answered, answers) = mpsc::channel();
        let sheet = StandSetup {
            title,
            servos: None,
            step: Step::Motors(0),
            did: [None, None],
            asks,
            answers,
            stop: Arc::new(AtomicBool::new(false)),
            busy: Some(Busy::Opening),
            fault: None,
            jog_step: JOG_STEPS_DEG[1],
            speed: Speed::Medium,
            held: None,
            drawing: None,
            drawing_h: DRAWING_H[0],
        };
        (sheet, asked, answered)
    }

    fn ask(&mut self, ask: Ask, busy: Busy) {
        self.fault = None;
        match self.asks.send(ask) {
            Ok(()) => self.busy = Some(busy),
            Err(_) => self.fault = Some("The stand's controller closed.".into()),
        }
    }

    /// Show servo `n` of the two.
    fn show(&mut self, n: usize) {
        self.step = Step::Motors(n);
        if let Some(ids) = self.servos {
            self.ask(Ask::Show(ids[n]), Busy::Showing(ids[n]));
        }
    }

    /// Take in what the thread answered.
    fn poll(&mut self) {
        while let Ok(a) = self.answers.try_recv() {
            let was = self.busy.take();
            match a {
                Answer::Opened(Ok(ids)) => {
                    self.servos = Some(ids);
                    self.show(0);
                }
                Answer::Opened(Err(e)) => {
                    self.fault = Some(format!("Couldn't open the stand: {e}."))
                }
                Answer::Done(Err(e)) => {
                    applog::info(&format!("stand set up: {e}"));
                    self.fault = Some(format!("{}.", capital(&e)));
                }
                Answer::Done(Ok(())) => match was {
                    Some(Busy::Keeping) => self.step = Step::Match,
                    Some(Busy::Matching) => self.step = Step::Matched,
                    _ => {}
                },
            }
        }
    }

    /// What the user saw servo `n` do.
    fn answered(&mut self, n: usize, did: Did) {
        if self.refused() {
            return;
        }
        self.did[n] = Some(did);
        let Some(ids) = self.servos else { return };
        if n == 0 {
            self.show(1);
            return;
        }
        let answers = [0, 1].map(|k| (ids[k], self.did[k].unwrap_or(Did::Nothing)));
        match setup::roles(answers) {
            Ok(r) => self.ask(Ask::KeepRoles(r), Busy::Keeping),
            Err(f) => {
                self.did = [None, None];
                self.fault = Some(roles_fault_words(f));
            }
        }
    }

    /// Start a jog of `role` the `sign` way, held by `by`.
    fn press(&mut self, role: Role, sign: f64, by: By) {
        if self.busy.is_some() || self.held.is_some() {
            return;
        }
        self.stop.store(false, Ordering::Relaxed);
        let step_deg = sign * self.jog_step;
        let speed = self.speed;
        self.ask(
            Ask::Hold {
                role,
                step_deg,
                speed,
            },
            Busy::Jogging,
        );
        self.held = Some(Held { role, sign, by });
    }

    /// Let go of a held jog, or stop one (Space, Escape).
    fn let_go(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.held = None;
    }

    /// Motors' answers gave no roles (or a servo couldn't move): only
    /// Move Them Again goes on, from the first servo.
    fn refused(&self) -> bool {
        self.fault.is_some() && self.did.iter().all(Option::is_none)
    }

    fn moving(&self) -> bool {
        self.busy == Some(Busy::Jogging)
    }
}

/// However the sheet goes (Settings closing too), a held jog stops.
impl Drop for StandSetup {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// `words` with a capital first letter.
fn capital(words: &str) -> String {
    let mut c = words.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// An arrow key's jog: Left and Right turn the rotation, Up and Down the
/// tilt.
fn key_jog(key: egui::Key) -> Option<(Role, f64)> {
    match key {
        egui::Key::ArrowLeft => Some((Role::Rotation, -1.0)),
        egui::Key::ArrowRight => Some((Role::Rotation, 1.0)),
        egui::Key::ArrowUp => Some((Role::Tilt, 1.0)),
        egui::Key::ArrowDown => Some((Role::Tilt, -1.0)),
        _ => None,
    }
}

/// A jog button's words and its hint.
type JogWay = (&'static str, &'static str);

/// The jog buttons: each role's two ways, as the user sees them at rest
/// (#3030, Jog; Norm 166: at 6D the tilt's + turns the dial to face your
/// left, and dial up and down are where 3D is).
const JOGS: [(Role, &str, [JogWay; 2]); 2] = [
    (
        Role::Rotation,
        "Rotation",
        [
            (
                "Anticlockwise",
                "Turn the watch anticlockwise as you look at the dial (←)",
            ),
            (
                "Clockwise",
                "Turn the watch clockwise as you look at the dial (→)",
            ),
        ],
    ),
    (
        Role::Tilt,
        "Tilt",
        [
            (
                "Dial Right",
                "Tilt the dial to face your right (↓). From 3D this tilts it dial down.",
            ),
            (
                "Dial Left",
                "Tilt the dial to face your left (↑). From 3D this tilts it dial up.",
            ),
        ],
    ),
];

impl TimegrapherApp {
    /// Why station `i`'s stand can't be set up now, if it can't: as for a
    /// wiggle, and one Set Up at a time.
    pub(super) fn set_up_refused(&self, i: usize) -> Option<&'static str> {
        match &self.stands.setup {
            Some(_) => Some("Another stand is being set up"),
            None => self.wiggle_refused(i),
        }
    }

    /// Open Set Up for station `i`'s stand, unless refused.
    pub(super) fn set_up_stand(&mut self, ctx: &egui::Context, i: usize) {
        if self.set_up_refused(i).is_some() {
            return;
        }
        let Some(id) = self.stations[i].stand.clone() else {
            return;
        };
        // A stand a look has named goes by that name; one only kept,
        // named by no look yet, is just "Stand" (#3044 keeps names).
        let named = (self.stands.found.iter())
            .flat_map(|f| f.stands.iter())
            .find(|s| s.id == id)
            .map_or_else(|| "Stand".to_string(), |s| s.name.clone());
        let title = format!("Set Up {named} · {}", self.station_title(i));
        applog::info(&format!("{title}: {}", id.detail()));
        self.stands.setup = Some(StandSetup::open(ctx, id, title));
    }

    /// The Set Up sheet, over Settings, while open.
    pub(super) fn stand_setup_dialog(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.stands.setup else {
            return;
        };
        s.poll();
        if s.busy.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let mut close = false;
        let modal = theme::sheet(egui::Id::new("set up a stand")).show(ctx, |ui| {
            ui.set_width(SETUP_W);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(&s.title).font(theme::semibold(16.0)));
            steps_line(ui, s.step);
            ui.add_space(4.0);
            match s.step {
                Step::Motors(n) => motors(ui, s, n),
                Step::Match => match_step(ui, s),
                Step::Matched => matched(ui),
            }
            if let Some(f) = &s.fault {
                let words = RichText::new(f)
                    .size(12.0)
                    .color(theme::pal(ui).text_secondary);
                ui.add(egui::Label::new(words).wrap());
            }
            ui.add_space(6.0);
            close = setup_buttons(ui, s);
        });
        // A short window: the drawing steps down until the sheet fits.
        if s.step == Step::Match {
            let chrome = modal.response.rect.height() - s.drawing_h;
            let room = ctx.content_rect().height() - 2.0 * SHEET_ROOM - chrome;
            s.drawing_h = (DRAWING_H.into_iter())
                .find(|h| *h <= room)
                .unwrap_or(DRAWING_H[DRAWING_H.len() - 1]);
        }
        // The press on Set Up… lifts Settings to the top on the frame the
        // sheet first shows, so the sheet is kept above it.
        ctx.move_to_top(modal.response.layer_id);
        // Escape (or a click outside) stops a moving stand first.
        let s = self.stands.setup.as_mut().expect("shown above");
        if modal.should_close() {
            match s.moving() {
                true => s.let_go(),
                false => close = true,
            }
        }
        if close {
            s.let_go();
            self.stands.setup = None;
        }
    }
}

/// The steps across the top, the one shown in the text colour, those
/// done in the secondary, those to come faint. After Match, Check is
/// still to come (S7b): none is current.
fn steps_line(ui: &mut egui::Ui, step: Step) {
    let pal = theme::pal(ui);
    let (at, current) = match step {
        Step::Motors(_) => (0, true),
        Step::Match => (1, true),
        Step::Matched => (2, false),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (k, name) in STEPS.iter().enumerate() {
            if k > 0 {
                ui.label(RichText::new("·").color(pal.text_tertiary));
            }
            let text = RichText::new(*name).size(12.5);
            let text = match k.cmp(&at) {
                std::cmp::Ordering::Less => text.color(pal.text_secondary),
                std::cmp::Ordering::Equal if current => {
                    text.font(theme::semibold(12.5)).color(pal.text)
                }
                _ => text.color(pal.text_tertiary),
            };
            ui.label(text);
        }
    });
}

/// Motors: servo `n` moving, or what did it do.
fn motors(ui: &mut egui::Ui, s: &mut StandSetup, n: usize) {
    let Some(ids) = s.servos else {
        let words = match s.busy {
            Some(Busy::Opening) => "Opening the stand's controller…",
            _ => "The stand's controller didn't open.",
        };
        ui.label(words);
        return;
    };
    let id = ids[n];
    match s.busy {
        Some(Busy::Showing(_)) => {
            ui.label(format!(
                "Servo on bus ID {id} is moving now, a few degrees each way."
            ));
        }
        Some(Busy::Keeping) => {
            ui.label("Keeping which servo does what…");
        }
        _ if s.refused() => {}
        _ => {
            ui.label(format!(
                "Servo on bus ID {id} moved a few degrees each way. What did it do?"
            ));
        }
    }
    let idle = s.busy.is_none();
    let answerable = idle && !s.refused();
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        for (did, words) in DIDS {
            if ui
                .add_enabled(answerable, egui::Button::new(words))
                .clicked()
            {
                pick = Some(did);
            }
        }
    });
    if let Some(did) = pick {
        s.answered(n, did);
    }
    let (again, hint) = match s.refused() {
        true => (
            "Move Them Again",
            "Move both servos again, one at a time, a few degrees each way",
        ),
        false => (
            "Move It Again",
            "Move the servo again, a few degrees each way",
        ),
    };
    if ui
        .add_enabled(idle, theme::secondary(ui, again))
        .on_hover_text(hint)
        .clicked()
    {
        s.show(if s.refused() { 0 } else { n });
    }
}

/// Match: the drawing, the jog controls and It Matches.
fn match_step(ui: &mut egui::Ui, s: &mut StandSetup) {
    let pal = theme::pal(ui);
    let words = RichText::new(MATCH_WORDS)
        .size(12.5)
        .color(pal.text_secondary);
    ui.add(egui::Label::new(words).wrap());
    let rest = setup::rest_pose();
    let pose = Pose {
        rotation_deg: rest.rotation_deg,
        tilt_deg: rest.tilt_deg,
    };
    let drawing = s.drawing.get_or_insert_with(|| StandDrawing::new(ui.ctx()));
    let size = Vec2::new(SETUP_W, s.drawing_h);
    drawing.show(ui, pose, size).on_hover_text(
        "The stand at rest, 6D. Drag to turn the view; double-click to turn it back.",
    );
    jog_keys(ui, s);
    for (role, name, ways) in JOGS {
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 20.0], egui::Label::new(name));
            for (k, (words, hint)) in ways.iter().enumerate() {
                let sign = if k == 0 { -1.0 } else { 1.0 };
                jog_button(ui, s, role, sign, words, hint);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 20.0], egui::Label::new("Step"));
        let steps: Vec<(u32, String)> = (JOG_STEPS_DEG.iter())
            .map(|d| ((d * 10.0).round() as u32, format!("{d}°")))
            .collect();
        let mut tenths = (s.jog_step * 10.0).round() as u32;
        let choices: Vec<(u32, &str, &str)> = (steps.iter())
            .map(|(t, w)| (*t, w.as_str(), "How far one press turns the servo"))
            .collect();
        if theme::segmented(ui, &mut tenths, &choices) {
            s.jog_step = f64::from(tenths) / 10.0;
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 20.0], egui::Label::new("Speed"));
        let hint = "How fast a held button or arrow key keeps it moving";
        theme::segmented(
            ui,
            &mut s.speed,
            &[
                (Speed::Slow, "Slow", hint),
                (Speed::Medium, "Medium", hint),
                (Speed::Fast, "Fast", hint),
            ],
        );
    });
    let keys = RichText::new(KEYS_WORDS)
        .size(12.0)
        .color(pal.text_secondary);
    ui.label(keys);
    let idle = s.busy.is_none();
    if ui
        .add_enabled(idle, theme::primary(ui, "It Matches"))
        .on_hover_text("Keep where both servos are now as the stand's rest pose, 6D")
        .clicked()
    {
        s.ask(Ask::Match, Busy::Matching);
    }
}

/// A jog button: pressed, the stand moves a step; held, it keeps moving
/// until let go.
fn jog_button(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    role: Role,
    sign: f64,
    words: &str,
    hint: &str,
) {
    // Marked while this role and way moves, whether a button or a key
    // holds it; let go here only when the button holds it.
    let marked = s.held.is_some_and(|h| h.role == role && h.sign == sign);
    let holding = s.held.is_some_and(|h| marked && h.by == By::Button);
    let free = s.busy.is_none() || marked;
    // Sensed as a drag too: a press held past egui's longest click
    // (0.8 s) is still down on the button (Walter 183).
    let button = egui::Button::new(words)
        .selected(marked)
        .sense(egui::Sense::click_and_drag());
    let resp = ui.add_enabled(free, button).on_hover_text(hint);
    let down = resp.is_pointer_button_down_on();
    // A tap whose press and release land in one frame is never down: it
    // still makes its one step.
    let tapped = resp.clicked() && ui.input(|i| i.pointer.any_pressed());
    if (down || tapped) && !holding {
        s.press(role, sign, By::Button);
    }
    if s.held
        .is_some_and(|h| h.by == By::Button && h.role == role && h.sign == sign)
        && !down
    {
        s.let_go();
    }
}

/// The arrow keys jog while held; Space stops.
fn jog_keys(ui: &mut egui::Ui, s: &mut StandSetup) {
    let events = ui.input(|i| i.events.clone());
    for e in events {
        let egui::Event::Key {
            key,
            pressed,
            repeat,
            ..
        } = e
        else {
            continue;
        };
        if key == egui::Key::Space && pressed {
            s.let_go();
            continue;
        }
        let Some((role, sign)) = key_jog(key) else {
            continue;
        };
        match (pressed, repeat) {
            (true, false) => s.press(role, sign, By::Key(key)),
            (false, _) if s.held.is_some_and(|h| h.by == By::Key(key)) => s.let_go(),
            _ => {}
        }
    }
}

/// After It Matches.
fn matched(ui: &mut egui::Ui) {
    ui.label(MATCHED_WORDS);
}

/// Close, at the bottom right. True when pressed.
fn setup_buttons(ui: &mut egui::Ui, s: &StandSetup) -> bool {
    let words = match s.step {
        Step::Matched => "Done",
        _ => "Close",
    };
    let w = ui.available_width();
    let row = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(Vec2::new(w, 34.0), row, |ui| {
        let b = match s.step {
            Step::Matched => theme::primary(ui, words),
            _ => theme::secondary(ui, words),
        };
        let hint = match s.step {
            Step::Matched => DONE_HINT,
            _ => CLOSE_HINT,
        };
        ui.add(b).on_hover_text(hint).clicked()
    })
    .inner
}

#[cfg(test)]
#[path = "stand_setup_tests.rs"]
mod tests;
