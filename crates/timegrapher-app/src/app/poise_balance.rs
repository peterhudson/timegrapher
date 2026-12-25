//! The Dynamic Poise pane's Balance view (#2672; Hugh's spec, comments
//! 7265124985 and 7265677594 on that issue): the balance at rest, seen
//! from the back inside the case, Heavy and Light where a heavy spot is
//! named, the watch's balance kind and its numbered screws, which drag to
//! their real places, Record Trial…, and the trial correction's answer.
//! Every place comes from core (`poise_correction::back_view_deg`,
//! `poise_case::case_from_back`), and so does every word of fact and every
//! figure (`poise_balance`, `poise_correction`). This draws them.

use super::*;
use std::sync::mpsc::Receiver;
use timegrapher_core::poise_balance::{self as balance_core, Act, Balance, KeptTrial, Kind};
use timegrapher_core::poise_balance::{StartsFrom, Tested, TrialTests};
use timegrapher_core::poise_case;
use timegrapher_core::poise_compare::State;
use timegrapher_core::poise_correction::{self, back_view_deg, Correction, Outcome, Share, Test};
use timegrapher_core::position_names::{hour_at_top_in, hour_short_in};
use timegrapher_core::session::Reading;

/// The rim's radius over the bezel's: room outside it for the screws'
/// numbers and a correction's marks.
const RIM: f32 = 0.58;
/// The lines' widths: the rim, the arm across it.
const RIM_W: f32 = 3.0;
const ARM_W: f32 = 2.0;
/// The hub's, a screw's and a Heavy or Light mark's radius.
const HUB_R: f32 = 5.0;
const SCREW_R: f32 = 5.5;
const MARK_R: f32 = 6.0;
/// How far in from the rim the Heavy and Light marks sit.
const MARK_IN: f32 = 16.0;
/// The room kept between a name and its mark, or a line (spec section 7:
/// no text touches a line, Walter 96 on #2690).
const NAME_GAP: f32 = 4.0;
/// A name runs to one side of its point where the way out leans this far
/// (the sine of about 22°) that way, else is centred on it.
const ALONG: f32 = 0.38;
/// How far out past the rim a correction's arrow runs.
const ARROW_FROM: f32 = 22.0;
const ARROW_TO: f32 = 34.0;
/// A press this far from a screw picks it, points.
const PICK_PX: f32 = 12.0;
/// The title's row over the trial dialog's drawing.
const TITLE_H: f32 = 20.0;
/// The trial dialog's drawing, points square.
const DIALOG_DRAWING: f32 = 240.0;

/// What the drawing says over itself (Hugh's amendment): in the trial
/// dialog, and in the pane as the Balance's caption, on one line with the
/// Dial's (Hugh 129 on #2967).
pub(super) const TITLE: &str = "Seen from the back";

/// The trial correction for the test on show, found and read as needed.
#[derive(Default)]
pub(crate) struct TrialState {
    /// What the trial was looked for with, what was found, and the files
    /// that rests on, each as it was then ([`trial_files`]).
    found: Option<(TrialKey, Option<TrialTests>, Files)>,
    /// The kept tests the trial rests on being read, off the window's
    /// thread, then each one's upright positions.
    rx: Option<Receiver<Result<Vec<State>, String>>>,
    read: Option<Result<Vec<State>, String>>,
    /// The answer, none where core gives none, and all of the test on show
    /// it was worked out on: its positions and wind, and its session file.
    answer: Option<((State, Stamp), Option<Correction>)>,
    /// Bumped by each trial recorded, so the trial is looked for again.
    rev: u64,
    /// Record Trial…'s dialog, while open.
    pub(super) dialog: Option<TrialDialog>,
}

/// What the trial is looked for again on: the watch, the take on show,
/// the watch's takes, the trials recorded, and the lift on show, which
/// the kept tests are read at.
#[derive(Debug, Clone, PartialEq)]
struct TrialKey {
    watch: String,
    take: Option<PathBuf>,
    takes: Vec<String>,
    rev: u64,
    lift: (f64, bool),
}

/// A file as it was when read: when it was written and its length; none
/// where it can't be looked at.
pub(in crate::app) type Stamp = Option<(std::time::SystemTime, u64)>;

/// Files, each as it was when looked at.
type Files = Vec<(PathBuf, Stamp)>;

pub(in crate::app) fn stamp(file: &Path) -> Stamp {
    let m = std::fs::metadata(file).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Whether none of `files` was written since it was looked at.
fn as_they_were(files: &Files) -> bool {
    files.iter().all(|(file, was)| stamp(file) == *was)
}

/// The files the trial found among the takes of `e` rests on, each as it
/// is now: every Dynamic Poise take's trial, there or not, so one put back
/// or mended is found (#3495); each kept test's session file (its wind,
/// masks, positions and beat rate); and the user's calibres. Any of them
/// written since, from any bench or the command line, and the trial is
/// looked for and its tests read again (#3427).
fn trial_files(e: &library::WatchEntry, tests: Option<&TrialTests>) -> Files {
    let trials = e.takes.iter().map(|t| e.take_dir(t));
    let trials = trials
        .filter(|d| library::is_poise_test(d))
        .map(|d| d.join(balance_core::TRIAL_FILE));
    let manifests = tests
        .into_iter()
        .flat_map(kept_tests)
        .map(|(d, _)| d.join(timegrapher_core::take::MANIFEST));
    trials
        .chain(manifests)
        .chain(timegrapher_core::calibre_store::default_path())
        .map(|f| {
            let now = stamp(&f);
            (f, now)
        })
        .collect()
}

/// The kept tests among `tests`, in the order they are read: before,
/// then after where kept. The latest is always the test on show.
fn kept_tests(tests: &TrialTests) -> impl Iterator<Item = (&PathBuf, Test)> {
    let after = match &tests.after {
        Tested::Kept(d) => Some((d, Test::After)),
        Tested::OnShow => None,
    };
    std::iter::once((&tests.before, Test::Before)).chain(after)
}

/// Record Trial…'s dialog: the take the trial is kept with, the balance
/// it is made on, and where and what so far.
pub(super) struct TrialDialog {
    take: PathBuf,
    balance: Balance,
    heavy_deg: f64,
    back_deg: f64,
    act: Act,
}

/// What the pane needs to draw the Balance view: the watch's balance
/// (none with no watch, drawn as a plain rim with nothing to set), the
/// trial correction's answer, the balance its trial was made on and what
/// it did, and whether Record Trial… can be pressed.
#[derive(Clone)]
pub(super) struct BalanceIn {
    pub(super) balance: Option<Balance>,
    /// The calibre the balance is shown from, by name, until the watch
    /// keeps one of its own (core `poise_balance::of_watch`, #2704).
    pub(super) from_calibre: Option<String>,
    pub(super) correction: Option<Correction>,
    pub(super) trial: Option<KeptTrial>,
    pub(super) can_trial: Result<(), String>,
}

/// Where a frame keeps the Balance's input it worked out
/// ([`TimegrapherApp::poise_balance_now`]).
fn balance_now_id() -> egui::Id {
    egui::Id::new("poise balance now")
}

/// What a press on the view asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum BalanceAction {
    Kind(Kind),
    Count(usize),
    /// A screw (as kept) dragged to a place seen from the back.
    Screw(usize, f64),
    /// A screw (as kept) marked a timing screw, or a poising screw again.
    Timing(usize, bool),
    RecordTrial,
}

/// What the drawing draws.
struct Shown<'a> {
    balance: &'a Balance,
    /// The heavy spot's name: the hour at the top when it hangs lowest,
    /// degrees.
    heavy_deg: Option<f64>,
    /// The correction still needed, and what the trial did.
    share: Option<(&'a Share, Act)>,
    /// Core's whole answer: a level's hover, or the drawing's where
    /// there is no share.
    share_text: &'a str,
    /// A place picked for a trial, seen from the back.
    pick: Option<f64>,
}

/// The drawing's place in its rect.
struct Wheel {
    centre: egui::Pos2,
    rim: f32,
    case: poise_case::Case,
}

impl Wheel {
    /// The point `r` out from the middle at `back_deg`, clockwise from 12H
    /// seen from the back.
    fn at(&self, back_deg: f64, r: f32) -> egui::Pos2 {
        let a = back_deg.to_radians() as f32;
        self.centre + Vec2::new(a.sin(), -a.cos()) * r
    }

    /// How a name at `back_deg` is anchored so that it runs away from its
    /// point, out from the middle or in towards it, and so never over the
    /// mark or line at that point.
    fn away(&self, back_deg: f64, out: bool) -> egui::Align2 {
        toward(self.out(back_deg) * if out { 1.0 } else { -1.0 })
    }

    /// The way out from the middle at `back_deg`, of length one.
    fn out(&self, back_deg: f64) -> Vec2 {
        let a = back_deg.to_radians() as f32;
        Vec2::new(a.sin(), -a.cos())
    }

    /// The place round from 12H of a point, seen from the back.
    fn deg_of(&self, p: egui::Pos2) -> f64 {
        let d = p - self.centre;
        f64::from(d.x)
            .atan2(f64::from(-d.y))
            .to_degrees()
            .rem_euclid(360.0)
    }
}

/// How a name is anchored so that it runs from its point the way `d`.
fn toward(d: Vec2) -> egui::Align2 {
    let side = |v: f32| {
        if v > ALONG {
            egui::Align::Min
        } else if v < -ALONG {
            egui::Align::Max
        } else {
            egui::Align::Center
        }
    };
    egui::Align2([side(d.x), side(d.y)])
}

/// The case from the back as large as fits in `rect`, under the title:
/// the trial dialog's.
fn wheel_in(rect: egui::Rect) -> Wheel {
    let room = egui::Rect::from_min_max(rect.min + Vec2::new(0.0, TITLE_H), rect.max);
    wheel_at(room, None)
}

/// The outer ring's radius of the largest case from the back that fits
/// whole in `rect`, as the dial's case is sized by its ring.
pub(super) fn ring_in(rect: egui::Rect) -> f32 {
    let unit = poise_case::case_from_back(1.0);
    let pts = || unit.shapes.iter().flatten();
    let tall = pts().map(|p| p[1].abs()).fold(0.0, f64::max) as f32;
    let wide = pts().map(|p| p[0].abs()).fold(0.0, f64::max) as f32;
    (rect.height() / 2.0 / tall).min(rect.width() / 2.0 / wide) * 0.98
}

/// The case from the back centred in `rect`, its ring `ring` where given
/// (the one the pane's Dial shares, Hugh 129 on #2967), never larger than
/// fits.
fn wheel_at(rect: egui::Rect, ring: Option<f32>) -> Wheel {
    let fits = ring_in(rect);
    let ring = ring.map_or(fits, |r| r.min(fits));
    let case = poise_case::case_from_back(f64::from(ring.max(1.0)));
    Wheel {
        centre: rect.center(),
        rim: case.bezel_r as f32 * RIM,
        case,
    }
}

/// The Balance view in `rect`, its case's ring `ring` where the pane
/// shares one with the Dial; what a press asked for. Its caption and its
/// controls are the pane's, over it and in the toolbar (Hugh 129 on
/// #2967).
pub(super) fn balance_view(
    ui: &mut egui::Ui,
    (rect, ring): (egui::Rect, Option<f32>),
    input: &BalanceIn,
    heavy_deg: Option<f64>,
) -> Option<BalanceAction> {
    let plain = Balance::new(Kind::PlainRim);
    let trial_share = input.correction.as_ref().and_then(|c| match &c.outcome {
        Outcome::Share(s) => Some(s),
        _ => None,
    });
    // A share on screws is drawn on the screws the trial was made on.
    let (balance, share) = match (trial_share, &input.trial) {
        (Some(s), Some(t)) => (&t.balance, Some((s, t.act))),
        _ => (input.balance.as_ref().unwrap_or(&plain), None),
    };
    let share_text = share_words(input.correction.as_ref(), super::position::names(ui.ctx()));
    let shown = Shown {
        balance,
        heavy_deg,
        share,
        share_text: &share_text,
        pick: None,
    };
    let wheel = wheel_at(rect, ring);
    let drag = share.is_none();
    let pressed = draw_balance_at(ui, (rect, wheel, false), &shown, ("poise balance", drag));
    pressed.and_then(|p| match p {
        Pressed::Screw(i, deg) => Some(BalanceAction::Screw(i, deg)),
        Pressed::Timing(i, on) => Some(BalanceAction::Timing(i, on)),
        Pressed::At(_) => None,
    })
}

/// The share's words for the drawing's hover: core's whole answer on the
/// trial, its hours as the positions are named (#2940); none without one.
fn share_words(correction: Option<&Correction>, names: super::position::Names) -> String {
    correction.map_or_else(String::new, |c| names.poise_text(&c.text))
}

/// The balance's controls in the pane's toolbar, after View, with a watch
/// (Hugh 129 on #2967, option A): its kind, the count of its screws (or
/// nuts or weights), and Record Trial…; what a press asked for.
pub(super) fn balance_tools(ui: &mut egui::Ui, input: &BalanceIn) -> Option<BalanceAction> {
    let mut action = None;
    let b = input.balance.as_ref()?;
    let hint = kind_hint(b.kind, input.from_calibre.as_deref());
    // The field's name leads its own hover, so the hint without it.
    let field = |h: &str, name: &str| {
        let lead = format!("{name}: ");
        h.strip_prefix(lead.as_str()).unwrap_or(h).to_string()
    };
    theme::tool_field(ui, "Balance", &field(&hint, "Balance"), |ui| {
        let mut kind = b.kind;
        egui::ComboBox::from_id_salt("poise balance kind")
            .selected_text(kind.words())
            .show_ui(ui, |ui| {
                for k in Kind::ALL {
                    ui.selectable_value(&mut kind, k, k.words())
                        .on_hover_text(k.hint());
                }
            })
            .response
            .on_hover_text(&hint);
        if kind != b.kind {
            action = Some(BalanceAction::Kind(kind));
        }
    });
    if b.kind.has_screws() {
        let hint = count_hint(b.kind);
        let words = b.kind.count_words();
        theme::tool_field(ui, words, &field(&hint, words), |ui| {
            let mut n = b.screws_back_deg.len();
            egui::ComboBox::from_id_salt("poise screw count")
                .width(48.0)
                .selected_text(n.to_string())
                .show_ui(ui, |ui| {
                    for c in balance_core::SCREW_COUNTS {
                        ui.selectable_value(&mut n, c, c.to_string());
                    }
                })
                .response
                .on_hover_text(&hint);
            if n != b.screws_back_deg.len() {
                action = Some(BalanceAction::Count(n));
            }
        });
    }
    if theme::tool_words_button(
        ui,
        "Record Trial…",
        "Record a trial correction made after this test, so the next Dynamic Poise Test of \
         this watch is set against it",
        input.can_trial.as_ref().err().map(String::as_str),
    ) {
        action = Some(BalanceAction::RecordTrial);
    }
    action
}

/// The kind's hover: kept with the watch, or, until then, the calibre's
/// as its sources give it.
fn kind_hint(kind: Kind, from_calibre: Option<&str>) -> String {
    match from_calibre {
        Some(c) => format!(
            "Balance: the kind and count the sources give for the {c}, {} evenly \
             spaced; kept with the watch once changed here",
            kind.part().1
        ),
        None => "Balance: the kind of balance this watch has, kept with the watch".into(),
    }
}

/// The count's hover: what the parts are, and on screws how a timing
/// screw is marked.
fn count_hint(kind: Kind) -> String {
    let parts = kind.part().1;
    let timing = if kind.has_timing_screws() {
        "; right-click a screw to mark it a timing screw"
    } else {
        ""
    };
    format!(
        "{}: the {parts} round the rim, evenly spaced when set; drag each to its real \
         place{timing}",
        kind.count_words()
    )
}

/// What a timing screw's hover says.
const TIMING_HINT: &str = "Timing Screw: a correction never uses it.";

/// Where a press on the drawing went.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pressed {
    /// A screw (as kept) dragged to a place.
    Screw(usize, f64),
    /// A screw (as kept) marked a timing screw, or not, from its menu.
    Timing(usize, bool),
    /// A click at a place, on a screw if near one.
    At(f64),
}

/// The drawing: the title, the case from the back, the balance with its
/// screws, Heavy and Light, any correction, any place picked. Screws drag
/// where `drag` allows.
/// What the pointer did on the drawing: a press (a click, or a screw let
/// go), and the screw being dragged, kept between frames.
fn pointer(
    ui: &egui::Ui,
    response: &egui::Response,
    wheel: &Wheel,
    b: &Balance,
    (id, drag): (egui::Id, bool),
) -> (Option<Pressed>, Option<(usize, f64)>) {
    // A screw being dragged: which, and where it is now.
    let drag_id = id.with("drag");
    let reach = f64::from(PICK_PX / wheel.rim.max(1.0)).to_degrees();
    let mut pressed = None;
    let mut dragging: Option<(usize, f64)> = ui.data(|d| d.get_temp(drag_id));
    if let Some(p) = response.interact_pointer_pos() {
        let deg = wheel.deg_of(p);
        let near_rim = ((p - wheel.centre).length() - wheel.rim).abs() <= 2.0 * PICK_PX;
        if drag && response.drag_started() && near_rim {
            dragging = b.screw_near(deg, reach).map(|i| (i, deg));
        } else if let Some(d) = dragging.as_mut().filter(|_| response.dragged()) {
            d.1 = deg;
        }
        // A trial's place snaps to a poising screw only; a click nearer a
        // timing screw than any poising screw does nothing, as core
        // refuses a trial there (Walter 100, Hugh 79 on #2722).
        let on_timing = b.timing_at(deg).is_some();
        if response.clicked() && !on_timing {
            let at = b
                .poising_near(deg, reach)
                .map_or(deg, |i| b.screws_back_deg[i]);
            pressed = Some(Pressed::At(at));
        }
        if drag && response.secondary_clicked() {
            let menu = b.screw_near(deg, reach);
            ui.data_mut(|d| d.insert_temp(id.with("menu"), menu));
        }
    }
    if drag && b.kind.has_timing_screws() {
        if let Some(t) = timing_menu(ui, response, b, id) {
            pressed = Some(t);
        }
    }
    if response.drag_stopped() {
        pressed = dragging.take().map(|(i, deg)| Pressed::Screw(i, deg));
    }
    ui.data_mut(|d| match dragging {
        Some(v) => d.insert_temp(drag_id, v),
        None => d.remove::<(usize, f64)>(drag_id),
    });
    if dragging.is_some() || (drag && b.kind.has_screws() && response.hovered()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    (pressed, dragging)
}

/// A screw's menu, opened by a right-click on it: Timing Screw on or off.
fn timing_menu(
    ui: &egui::Ui,
    response: &egui::Response,
    b: &Balance,
    id: egui::Id,
) -> Option<Pressed> {
    let menu: Option<usize> = ui.data(|d| d.get_temp(id.with("menu"))).flatten();
    let mut pressed = None;
    response.context_menu(|ui| {
        let Some(i) = menu.filter(|&i| i < b.screws_back_deg.len()) else {
            ui.close();
            return;
        };
        ui.label(format!("Screw {}", b.numbers()[i]));
        let mut on = b.is_timing(i);
        if ui
            .checkbox(&mut on, "Timing Screw")
            .on_hover_text(TIMING_HINT)
            .clicked()
        {
            pressed = Some(Pressed::Timing(i, on));
            ui.close();
        }
    });
    pressed
}

fn draw_balance(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    shown: &Shown<'_>,
    salt: &str,
    drag: bool,
) -> Option<Pressed> {
    draw_balance_at(ui, (rect, wheel_in(rect), true), shown, (salt, drag))
}

/// [`draw_balance`] on `wheel` in `rect`, with the title over it where
/// `titled` (the trial dialog's; the pane's is its caption line).
fn draw_balance_at(
    ui: &mut egui::Ui,
    (rect, wheel, titled): (egui::Rect, Wheel, bool),
    shown: &Shown<'_>,
    (salt, drag): (&str, bool),
) -> Option<Pressed> {
    let pal = theme::pal(ui);
    let id = ui.id().with(salt);
    let response = ui.interact(rect, id, egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let small = egui::FontId::proportional(11.0);
    if titled {
        painter.text(
            egui::pos2(rect.center().x, rect.top() + 2.0),
            egui::Align2::CENTER_TOP,
            TITLE,
            small.clone(),
            pal.text_secondary,
        );
    }
    super::case_drawn(ui, &painter, wheel.centre, &wheel.case);
    let b = shown.balance;
    let (pressed, dragging) = pointer(ui, &response, &wheel, b, (id, drag));
    if shown.share.is_none() && !shown.share_text.is_empty() {
        response.clone().on_hover_text(shown.share_text);
    }
    let (_, line) = theme::case_colours(ui);
    // The stop with 12 at the top, named as the positions are (#2940).
    let top = hour_short_in(0.0, super::position::names(ui.ctx()));
    painter.text(
        wheel.at(0.0, wheel.case.bezel_r as f32 + NAME_GAP),
        egui::Align2::CENTER_BOTTOM,
        top,
        small.clone(),
        pal.text_secondary,
    );
    painter.circle_stroke(
        wheel.centre,
        wheel.rim,
        egui::Stroke::new(RIM_W, pal.text_secondary),
    );
    // The arm across the heavy spot's line, so its names stay clear of it.
    let arm = shown.heavy_deg.map_or(90.0, |h| back_view_deg(h) + 90.0);
    painter.line_segment(
        [wheel.at(arm, wheel.rim), wheel.at(arm + 180.0, wheel.rim)],
        egui::Stroke::new(ARM_W, pal.text_secondary),
    );
    painter.circle(
        wheel.centre,
        HUB_R,
        pal.card,
        egui::Stroke::new(ARM_W, pal.text_secondary),
    );
    let lit = lit_screws(shown);
    let numbers = b.numbers();
    // Each screw's number as drawn, so a correction's mark starts clear
    // of it (Walter 100 on #2722).
    let mut names = Vec::with_capacity(numbers.len());
    for (i, &kept) in b.screws_back_deg.iter().enumerate() {
        let deg = dragging.filter(|d| d.0 == i).map_or(kept, |d| d.1);
        let on = lit.iter().any(|l| l.0 == i);
        let fill = if on { pal.text } else { pal.card };
        let at = wheel.at(deg, wheel.rim);
        if b.is_timing(i) {
            // A timing screw is a square, never lit (#2704 item 3).
            let square = egui::Rect::from_center_size(at, Vec2::splat(2.0 * SCREW_R));
            painter.rect(
                square,
                0.0,
                pal.card,
                egui::Stroke::new(1.0_f32, line),
                egui::StrokeKind::Middle,
            );
            let hover = ui.id().with((salt, "timing", i));
            ui.interact(square, hover, egui::Sense::hover())
                .on_hover_text(TIMING_HINT);
        } else {
            painter.circle(at, SCREW_R, fill, egui::Stroke::new(1.0_f32, line));
        }
        // Clear of the pick ring round a screw, SCREW_R + 4 out.
        let name = painter.text(
            wheel.at(deg, wheel.rim + SCREW_R + 4.0 + NAME_GAP),
            wheel.away(deg, true),
            numbers[i].to_string(),
            small.clone(),
            if on { pal.text } else { pal.text_secondary },
        );
        names.push(name);
    }
    heavy_and_light(&painter, &wheel, shown.heavy_deg, pal);
    if let Some((share, act)) = shown.share {
        correction_marks(
            ui,
            &painter,
            &wheel,
            (share, act, shown.share_text),
            (&b.screws_back_deg, &lit, &names),
        );
    }
    if let Some(p) = shown.pick {
        painter.circle_stroke(
            wheel.at(p, wheel.rim),
            SCREW_R + 4.0,
            egui::Stroke::new(2.0_f32, pal.accent),
        );
    }
    pressed
}

/// The screws drawn picked out, each with its level: those the correction
/// splits onto, else those nearest a heavy spot named.
fn lit_screws(shown: &Shown<'_>) -> Vec<(usize, Option<poise_correction::Level>)> {
    let b = shown.balance;
    match shown.share {
        Some((share, _)) => share.screws.map_or_else(Vec::new, |w| {
            b.split_screws(&w)
                .into_iter()
                .map(|(i, l)| (i, Some(l)))
                .collect()
        }),
        None => shown
            .heavy_deg
            .map(|h| b.heavy_screws(h).into_iter().map(|i| (i, None)).collect())
            .unwrap_or_default(),
    }
}

/// Heavy filled where the heavy spot is named and Light hollow opposite,
/// inside the rim; else nothing: the Heavy spot row over the pictures
/// says none is named (Hugh 129 on #2967: one fact, one place).
fn heavy_and_light(
    painter: &egui::Painter,
    wheel: &Wheel,
    heavy_deg: Option<f64>,
    pal: &theme::Palette,
) {
    let small = egui::FontId::proportional(11.0);
    let Some(h) = heavy_deg else {
        return;
    };
    let heavy = back_view_deg(h);
    let light = heavy + 180.0;
    let stroke = egui::Stroke::new(1.5_f32, pal.text);
    painter.circle(
        wheel.at(heavy, wheel.rim - MARK_IN),
        MARK_R,
        pal.text,
        stroke,
    );
    painter.circle_stroke(wheel.at(light, wheel.rim - MARK_IN), MARK_R, stroke);
    // Each name beside its mark, round from it and in towards the
    // middle: clear of the mark, of the rim, and of the arm, which lies
    // across the heavy spot's line.
    for (deg, name) in [(heavy, "Heavy"), (light, "Light")] {
        let way = (wheel.out(deg).rot90() - wheel.out(deg)).normalized();
        painter.text(
            wheel.at(deg, wheel.rim - MARK_IN) + way * (MARK_R + NAME_GAP),
            toward(way),
            name,
            small.clone(),
            pal.text,
        );
    }
}

/// A screw picked out (as kept), with its level where it has one.
type Lit = (usize, Option<poise_correction::Level>);

/// Where the correction is still needed, outside the rim: on a plain rim
/// a mark at the place, on screws each screw to work on with an arrow the
/// trial's way; each with its level's name, whose hover gives core's
/// whole answer.
fn correction_marks(
    ui: &egui::Ui,
    painter: &egui::Painter,
    wheel: &Wheel,
    (share, act, text): (&Share, Act, &str),
    (places, lit, names): (&[f64], &[Lit], &[egui::Rect]),
) {
    let pal = theme::pal(ui);
    let small = egui::FontId::proportional(11.0);
    let stroke = egui::Stroke::new(2.0_f32, pal.text);
    let level_at = |deg: f64, level: Option<poise_correction::Level>, out: f32| {
        let Some(l) = level else { return };
        let at = wheel.at(deg, wheel.rim + out + ARROW_TO + NAME_GAP);
        let r = painter.text(
            at,
            wheel.away(deg, true),
            l.words(),
            small.clone(),
            pal.text,
        );
        let id = ui.id().with(("poise level", deg.to_bits()));
        ui.interact(r, id, egui::Sense::hover()).on_hover_text(text);
    };
    if share.screws.is_none() {
        // A plain rim: a wedge pointing in at the place, only with an
        // amount to take off there (Walter 96 on #2690).
        let Some(level) = share.level else { return };
        let deg = share.back_view_deg;
        let tip = wheel.at(deg, wheel.rim + 4.0);
        let side = |d: f64| wheel.at(deg + d, wheel.rim + ARROW_TO - 4.0);
        painter.add(egui::Shape::convex_polygon(
            vec![tip, side(4.0), side(-4.0)],
            pal.text,
            egui::Stroke::NONE,
        ));
        level_at(deg, Some(level), 0.0);
        return;
    }
    for &(i, level) in lit {
        let Some(&deg) = places.get(i) else { continue };
        // How much further out than usual the mark starts, so that it is
        // clear of the screw's number, which on a diagonal reaches past
        // ARROW_FROM.
        let out = names.get(i).map_or(0.0, |r| {
            let far = [
                r.left_top(),
                r.right_top(),
                r.left_bottom(),
                r.right_bottom(),
            ]
            .iter()
            .map(|p| (*p - wheel.centre).length())
            .fold(0.0, f32::max);
            (far - wheel.rim + NAME_GAP - ARROW_FROM).max(0.0)
        });
        // An arrow the way the weight moves: out where the trial added at
        // its place (a screw or nut out, a weight's mass out), else in.
        let (from, to) = if act.adds() {
            (ARROW_FROM + out, ARROW_TO + out)
        } else {
            (ARROW_TO + out, ARROW_FROM + out)
        };
        match act {
            Act::WasherAdded | Act::WasherRemoved => {
                let sign = if act == Act::WasherAdded { "+" } else { "−" };
                painter.text(
                    wheel.at(deg, wheel.rim + out + (ARROW_FROM + ARROW_TO) / 2.0),
                    egui::Align2::CENTER_CENTER,
                    sign,
                    egui::FontId::proportional(14.0),
                    pal.text,
                );
            }
            _ => {
                painter.arrow(
                    wheel.at(deg, wheel.rim + from),
                    wheel.at(deg, wheel.rim + to) - wheel.at(deg, wheel.rim + from),
                    stroke,
                );
            }
        }
        level_at(deg, level, out);
    }
}

/// A kept test to read: its take, its session file, the settings it is
/// read with and which of the trial's tests it is.
type Job = (
    PathBuf,
    timegrapher_core::session::Manifest,
    timegrapher_core::take::EntrySettings,
    Test,
);

/// Each kept take's upright positions, read as its own table reads them
/// ([`compare_take::table_of_take`]), at its hours since full wind; or
/// why there is no correction, in core's words.
fn read_states(takes: Vec<Job>) -> Result<Vec<State>, String> {
    takes
        .into_iter()
        .map(|(dir, m, settings, test)| {
            let table = compare_take::table_of_take(&dir, &m, settings)
                .map_err(|e| balance_core::tests_unread(&format!("{}: {e}", dir.display())))?;
            match balance_core::take_winds_mixed(&table.upright.0, &m, test) {
                Some(why) => Err(why),
                None => Ok(State::of(
                    &table.upright.0,
                    timegrapher_core::full_wind::take_wind_h(&m),
                )),
            }
        })
        .collect()
}

impl TimegrapherApp {
    /// The watch the Dynamic Poise pane's test is of: the take on show's,
    /// else the watch picked in Watches.
    fn poise_watch(&self) -> Option<&library::WatchEntry> {
        let lib = match &self.library {
            Ok(Some(l)) => Some(l),
            _ => None,
        };
        trial_watch(lib, self.poise_take().as_deref(), self.open_watch())
    }

    /// Where the test on show is kept: the take opened, or the take the
    /// test was kept in.
    pub(super) fn poise_take(&self) -> Option<PathBuf> {
        self.take_on_show().or_else(|| self.take_held())
    }

    /// The Balance view's input for the test on show, and its heavy spot,
    /// worked out once a frame and only while the Balance shows (#1830):
    /// the toolbar's controls and the pane's drawing both take it from
    /// here (Vernon 208 on #2984).
    pub(super) fn poise_balance_now(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<(BalanceIn, Option<f64>)> {
        if !self.bench.panes_view.poise_views.0[2] {
            return None;
        }
        let pass = ctx.cumulative_pass_nr();
        let id = balance_now_id();
        let kept = ctx.data(|d| d.get_temp::<(u64, BalanceIn, Option<f64>)>(id));
        if let Some((_, input, heavy)) = kept.filter(|k| k.0 == pass) {
            return Some((input, heavy));
        }
        let readings = match self.poise_test() {
            Some(t) => t.readings_so_far().to_vec(),
            None => self.poise_kept(ctx).unwrap_or_default(),
        };
        let heavy = heavy_deg(guided::poise_fit(&readings).as_ref());
        let input = self.poise_balance_in(ctx, &readings, heavy);
        ctx.data_mut(|d| d.insert_temp(id, (pass, input.clone(), heavy)));
        Some((input, heavy))
    }

    /// [`Self::apply_balance_action`] after a toolbar press. The toolbar
    /// is drawn before the pane in the same frame, so what the frame
    /// worked out no longer holds: cleared, the pane works it out again
    /// and draws the press at once.
    pub(super) fn poise_balance_pressed(
        &mut self,
        ctx: &egui::Context,
        action: BalanceAction,
        heavy_deg: Option<f64>,
    ) {
        ctx.data_mut(|d| d.remove::<(u64, BalanceIn, Option<f64>)>(balance_now_id()));
        self.apply_balance_action(action, heavy_deg);
    }

    /// What the Balance view draws for the test on show, whose upright
    /// positions are `readings` and whose heavy spot is named
    /// `heavy_deg`.
    pub(super) fn poise_balance_in(
        &mut self,
        ctx: &egui::Context,
        readings: &[Reading],
        heavy_deg: Option<f64>,
    ) -> BalanceIn {
        let (balance, from_calibre) = match self.poise_watch() {
            Some(e) => match balance_core::of_watch(&e.watch, &self.cal.user) {
                (b, StartsFrom::Calibre(name)) => (Some(b), Some(name)),
                (b, _) => (Some(b), None),
            },
            None => (None, None),
        };
        // A test ends as its last stop is read.
        let part_way = (self.poise_test()).is_some_and(|t| t.readings.is_none());
        let (correction, trial) = (self.trial_answer(ctx, readings))
            .filter(|(c, _)| !part_way || c.outcome.said_part_way())
            .unzip();
        let read_only = match &self.library {
            Ok(Some(l)) => l.read_only.clone(),
            _ => None,
        };
        let can_trial = match (heavy_deg, self.poise_take(), &balance) {
            (_, Some(_), None) => {
                Err("The test is not kept in a watch: move its take into the watch first".into())
            }
            (_, _, None) => Err("Pick the watch in Watches first".into()),
            (None, _, _) => Err("A trial is recorded after a test that names a heavy spot".into()),
            (_, None, _) => Err("Keep the test first: the trial is kept with its take".into()),
            _ if self.running() => Err("Stop listening first".into()),
            _ => read_only.map_or(Ok(()), Err),
        };
        BalanceIn {
            balance,
            from_calibre,
            correction,
            trial,
            can_trial,
        }
    }

    /// The trial correction for the test on show, and the trial it rests
    /// on: found when the watch, its takes or its trials change, its kept
    /// tests read in the background, and core's answer worked out again
    /// when the test's positions change.
    fn trial_answer(
        &mut self,
        ctx: &egui::Context,
        readings: &[Reading],
    ) -> Option<(Correction, KeptTrial)> {
        let take = self.poise_take();
        // The Bench's test isn't kept as one, newer than every take, until
        // its end marks its take: the trial is looked for again then
        // (#3903).
        let test = self.poise_test().is_some();
        let kept = (take.clone()).filter(|d| !test || library::is_poise_test(d));
        let (key, takes) = {
            let e = self.poise_watch()?;
            let key = TrialKey {
                watch: e.watch.id.clone(),
                take: kept.clone(),
                takes: e.takes.iter().map(|t| t.name.clone()).collect(),
                rev: self.bench.test.poise_trial.rev,
                lift: (self.bench.take.lift_deg, self.lift_known()),
            };
            let st = &self.bench.test.poise_trial;
            let found = st
                .found
                .as_ref()
                .is_some_and(|f| f.0 == key && as_they_were(&f.2));
            (key, (!found).then(|| e.clone()))
        };
        if let Some(e) = takes {
            // The newest trial unread: no answer, and why (Felix 121 on
            // #2690), said once each time it is looked for.
            let tests = balance_core::trial_tests(&e, kept.as_deref()).unwrap_or_else(|why| {
                self.error(why);
                None
            });
            let files = trial_files(&e, tests.as_ref());
            let st = &mut self.bench.test.poise_trial;
            // The same tests, their files as they were: what was read of
            // them stands, so the answer stays as a test's take is marked
            // at its end (Walter 297 on #3903). One unread is tried again.
            let stands = !matches!(st.read, Some(Err(_)))
                && (st.found.as_ref()).is_some_and(|(was, had, on)| {
                    was.lift == key.lift && *had == tests && as_they_were(on)
                });
            st.answer = None;
            st.found = Some((key, tests.clone(), files));
            if !stands {
                (st.rx, st.read) = (None, None);
            }
            let read = tests.filter(|_| !stands);
            if let Some(Err(why)) = read.map(|t| self.read_trial_tests(ctx, &e, &t)) {
                let why = balance_core::tests_unread(&why);
                self.bench.test.poise_trial.read = Some(Err(why.clone()));
                self.error(why);
            }
        }
        let st = &mut self.bench.test.poise_trial;
        if let Some(done) = st.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            st.rx = None;
            st.read = Some(done.clone());
            if let Err(e) = done {
                self.error(e);
            }
        }
        let st = &mut self.bench.test.poise_trial;
        let tests = st.found.as_ref()?.1.clone()?;
        let kept = st.read.as_ref()?.as_ref().ok()?.clone();
        let shown = self
            .take_on_show()
            .map(|d| d.join(timegrapher_core::take::MANIFEST));
        let on_show = State::of(readings, self.poise_wind_h(take.as_deref()));
        let on = (on_show.clone(), shown.as_deref().and_then(stamp));
        if let Some((p, c)) = &self.bench.test.poise_trial.answer {
            if *p == on {
                return Some((c.clone()?, tests.trial));
            }
        }
        if let Some(why) = shown.and_then(|file| shown_winds_mixed(&file, readings, &tests)) {
            self.bench.test.poise_trial.answer = Some((on, None));
            self.error(why);
            return None;
        }
        let mut kept = kept.into_iter();
        let mut state_of = |t: &Tested| match t {
            Tested::Kept(_) => kept.next(),
            Tested::OnShow => Some(on_show.clone()),
        };
        let before = state_of(&Tested::Kept(tests.before.clone()))?;
        let after = state_of(&tests.after)?;
        let later = match &tests.later {
            Some(t) => Some(state_of(t)?),
            None => None,
        };
        let c = poise_correction::correct(
            &before,
            &after,
            later.as_ref(),
            &tests.trial.trial(),
            None,
            None,
        );
        self.bench.test.poise_trial.answer = Some((on, Some(c.clone())));
        Some((c, tests.trial))
    }

    /// The test on show's hours since full wind, as its take keeps them,
    /// or as a take of it now would be kept.
    pub(super) fn poise_wind_h(&self, take: Option<&Path>) -> Option<f64> {
        match take {
            Some(t) => self
                .poise_watch()?
                .takes
                .iter()
                .find(|k| self.poise_watch().is_some_and(|e| e.take_dir(k) == t))
                .and_then(|k| k.wind_h),
            None => self.take_wind_h(),
        }
    }

    /// Read the kept tests among `tests` in the background, in order:
    /// before, then after and later where kept, each with its own beat
    /// rate, never the Bench's, at the lift on show, the takes being of
    /// the watch `e` (core `library::beside_settings`, #2879); or why one
    /// can't be.
    fn read_trial_tests(
        &mut self,
        ctx: &egui::Context,
        e: &library::WatchEntry,
        tests: &TrialTests,
    ) -> Result<(), String> {
        let mut jobs = Vec::new();
        for (dir, test) in kept_tests(tests) {
            let file = dir.join(timegrapher_core::take::MANIFEST);
            let m: timegrapher_core::session::Manifest = std::fs::read_to_string(&file)
                .map_err(|e| e.to_string())
                .and_then(|t| toml::from_str(&t).map_err(|e| e.to_string()))
                .map_err(|err| format!("{}: {err}", file.display()))?;
            // An error here is the user's calibres file's, which it names:
            // said as a read of the take is (Vernon 185).
            let settings = library::beside_settings(dir, &m, &self.on_show(Some(&e.dir)))
                .map_err(|err| format!("{}: {err}", dir.display()))?;
            jobs.push((dir.clone(), m, settings, test));
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let dirs = jobs.iter().map(|j| j.0.clone()).collect();
        let opened = self.bench.test.poise_compare.open.open(dirs);
        std::thread::spawn(move || {
            let states = read_states(jobs);
            // Let go before the answer goes back: once it is in, the
            // takes are free (a panic lets go as it unwinds).
            drop(opened);
            let _ = tx.send(states);
            ctx.request_repaint();
        });
        self.bench.test.poise_trial.rx = Some(rx);
        Ok(())
    }

    /// Do what a press on the Balance view asked for.
    pub(super) fn apply_balance_action(&mut self, action: BalanceAction, heavy_deg: Option<f64>) {
        let Some(mut b) = self
            .poise_watch()
            .map(|e| balance_core::of_watch(&e.watch, &self.cal.user).0)
        else {
            return;
        };
        match action {
            BalanceAction::Kind(k) => b.set_kind(k),
            BalanceAction::Count(n) => {
                if let Err(e) = b.set_count(n) {
                    return self.error(e);
                }
            }
            BalanceAction::Screw(i, deg) => b.move_screw(i, deg),
            BalanceAction::Timing(i, on) => {
                if let Err(e) = b.set_timing(i, on) {
                    return self.error(format!("Couldn't mark the screw: {e}"));
                }
            }
            BalanceAction::RecordTrial => return self.open_trial_dialog(b, heavy_deg),
        }
        self.set_watch_balance(b);
    }

    /// Keep `b` as the watch's balance.
    fn set_watch_balance(&mut self, b: Balance) {
        let Some(mut w) = self.poise_watch().map(|e| e.watch.clone()) else {
            return;
        };
        let saved = match &mut self.library {
            Ok(Some(lib)) => w.set_balance(&b).and_then(|()| lib.update(&w)),
            _ => Err("there is no Watches folder".into()),
        };
        if let Err(e) = saved {
            self.error(format!("Couldn't save the balance to {}: {e}", w.name));
        }
    }

    /// Open Record Trial…: at the heavy spot's place, on its nearest
    /// poising screw where the balance has screws.
    fn open_trial_dialog(&mut self, balance: Balance, heavy_deg: Option<f64>) {
        let (Some(take), Some(h)) = (self.poise_take(), heavy_deg) else {
            return;
        };
        let back_deg = first_place(&balance, h);
        let act = balance.kind.acts()[0];
        self.bench.test.poise_trial.dialog = Some(TrialDialog {
            take,
            balance,
            heavy_deg: h,
            back_deg,
            act,
        });
    }

    /// Record Trial…'s dialog, while open: where (a click on its drawing,
    /// on a screw where there are screws), what, then Record or Cancel.
    pub(super) fn trial_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.bench.test.poise_trial.dialog.take() else {
            return;
        };
        let mut choice = None;
        let modal = theme::sheet(egui::Id::new("record trial")).show(ctx, |ui| {
            ui.set_width(DIALOG_DRAWING + 60.0);
            ui.label(RichText::new("Record Trial").font(theme::semibold(15.0)));
            ui.add_space(4.0);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::splat(DIALOG_DRAWING), egui::Sense::hover());
            let shown = Shown {
                balance: &d.balance,
                heavy_deg: Some(d.heavy_deg),
                share: None,
                share_text: "",
                pick: Some(d.back_deg),
            };
            if let Some(Pressed::At(deg)) = draw_balance(ui, rect, &shown, "trial place", false) {
                d.back_deg = deg;
            }
            theme::row(ui, "Where", Some("Click the drawing to change it"), |ui| {
                ui.label(trial_place_in(&d, super::position::names(ui.ctx())));
            });
            theme::row(ui, "What", Some("What the trial did there"), |ui| {
                let acts: Vec<(Act, &str, &str)> = d
                    .balance
                    .kind
                    .acts()
                    .iter()
                    .map(|&a| (a, a.words(), a.hint()))
                    .collect();
                theme::segmented(ui, &mut d.act, &acts);
            });
            ui.add_space(8.0);
            let buttons = [
                DialogButton::new(Role::Default, "Record", ""),
                DialogButton::new(Role::Cancel, "Cancel", ""),
            ];
            choice = theme::dialog_buttons(ui, &buttons)
                .or_else(|| theme::dialog_keys(ui, &buttons))
                .map(|i| i == 0);
        });
        match dialogs::yes_no(choice, &modal) {
            Some(true) => self.record_trial(&d),
            Some(false) => {}
            None => self.bench.test.poise_trial.dialog = Some(d),
        }
    }

    /// Keep the trial beside its test's take, so the next test is set
    /// against it.
    fn record_trial(&mut self, d: &TrialDialog) {
        let done =
            KeptTrial::new(d.back_deg, d.act, &d.balance).and_then(|t| match &self.library {
                Ok(Some(lib)) => lib.keep_trial(&d.take, &t),
                _ => Err("there is no Watches folder".into()),
            });
        match done {
            Ok(()) => {
                // On every bench: another may show a later test of the watch.
                for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
                    b.test.poise_trial.rev += 1;
                }
                self.info_msg(
                    "Recorded the trial: the next Dynamic Poise Test is set against it".into(),
                );
            }
            Err(e) => self.error(format!("Couldn't record the trial: {e}")),
        }
    }
}

/// Why the test on show, its session file `file`, gives no correction
/// where its upright positions span more than one state of wind.
fn shown_winds_mixed(file: &Path, readings: &[Reading], tests: &TrialTests) -> Option<String> {
    let m = toml::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    let test = match tests.after {
        Tested::OnShow => Test::After,
        Tested::Kept(_) => Test::Later,
    };
    balance_core::take_winds_mixed(readings, &m, test)
}

/// The watch a test's trial and balance are of: a kept test's take's
/// watch, and none in Unsorted or outside the Watches folder, never the
/// watch `open` in Watches, which may be another (Felix 121 on #2690);
/// for a test not kept yet, the watch open.
fn trial_watch<'a>(
    lib: Option<&'a library::Library>,
    take: Option<&Path>,
    open: Option<&'a library::WatchEntry>,
) -> Option<&'a library::WatchEntry> {
    match take {
        Some(t) => lib?.watch_of(t),
        None => open,
    }
}

/// Where Record Trial… opens: the poising screw nearest the heavy spot
/// named `heavy_deg`, never a timing screw; on a plain rim the heavy
/// spot's place.
fn first_place(balance: &Balance, heavy_deg: f64) -> f64 {
    let heavy = back_view_deg(heavy_deg);
    balance
        .poising_near(heavy, 180.0)
        .map_or(heavy, |i| balance.screws_back_deg[i])
}

/// Where the trial dialog's place is, in words: Heavy, a screw (or nut,
/// or weight) by its number, or the place as a heavy spot is named, with
/// Crown's names ([`trial_place_in`]).
#[cfg(test)]
fn trial_place(d: &TrialDialog) -> String {
    trial_place_in(d, timegrapher_core::position_names::PositionNames::Crown)
}

/// [`trial_place`] with the place's hour as `names` names it: "4H30 at
/// the top", or "10:30 Down" in Hour Down (#2940).
fn trial_place_in(
    d: &TrialDialog,
    names: timegrapher_core::position_names::PositionNames,
) -> String {
    let b = &d.balance;
    if let Some(i) = b.screws_back_deg.iter().position(|&s| s == d.back_deg) {
        let part = b.kind.part().0;
        let mut title = part.chars();
        let title: String = title
            .next()
            .map_or_else(String::new, |c| c.to_uppercase().chain(title).collect());
        return format!("{title} {}", b.numbers()[i]);
    }
    if d.back_deg == back_view_deg(d.heavy_deg) {
        return "Heavy".into();
    }
    let named = poise_correction::from_back_view_deg(d.back_deg);
    hour_at_top_in(named, names)
}

#[cfg(test)]
#[path = "poise_balance_tests.rs"]
mod tests;
