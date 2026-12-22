//! Set Up's first two pictures (Hugh 189's spec on #3219): **Which
//! Motor**, the stand drawn four times, each moving one servo one way,
//! for the person to tap the one that moved like the real stand; and
//! **Match**, the drawing filling the window, and the jog pad beside it
//! (#3308). The moves, the pictures' poses and their words are core's
//! ([`timegrapher_core::stand::setup`]); these only show them and ask.

use super::*;

/// How long a picture takes to swing out and back as the real servo
/// moves, seconds: about the length of the real move.
pub(super) const SWING_S: f32 = 1.0;

/// Room Which Motor keeps under its pictures for their words, the
/// buttons and the link, points; the pictures take the rest, 3 high for
/// every 4 wide at most (Hugh 193 on #3234).
const BELOW_TILES: f32 = 120.0;

/// Match's side column at 1400 pt and over, and below.
const COLUMN_WIDE: f32 = 520.0;
const COLUMN: f32 = 280.0;
/// Below [`NARROW`], the share of the room the drawing takes above the
/// words, and the least it is, points.
const NARROW_SHARE: f32 = 0.55;
const NARROW_MIN_H: f32 = 160.0;
/// The gap between the drawing and the side column, points.
const GAP: f32 = 24.0;

/// How Match and Try It lay out: the drawing `size`, then the words
/// under it when `narrow`, else in a side column `column` wide.
pub(super) struct Layout {
    pub(super) narrow: bool,
    pub(super) column: f32,
    pub(super) size: Vec2,
}

/// The [`Layout`] for the room left in `ui`, the drawing leaving `under`
/// points below it for a line of its own.
pub(super) fn layout(ui: &egui::Ui, under: f32) -> Layout {
    let window = ui.ctx().content_rect().width();
    let room = ui.available_size();
    let narrow = window < NARROW;
    let column = match window >= WIDE {
        true => COLUMN_WIDE,
        false => COLUMN,
    };
    let size = match narrow {
        true => Vec2::new(room.x, (room.y * NARROW_SHARE - under).max(NARROW_MIN_H)),
        false => Vec2::new(room.x - column - GAP, room.y - under),
    };
    Layout {
        narrow,
        column,
        size: size.floor(),
    }
}

const WHICH_WORDS: &str = "This stand moved one motor out and back. Which did it look like?";
/// For the second servo, so the first pick shows as taken (Hugh 193).
const WHICH_AGAIN_WORDS: &str = "Now the other motor moved out and back. Which did it look like?";
const WATCH_WORDS: &str =
    "Watch the real stand from the front: it moves again every few seconds until you pick.";
/// While the E-STOP holds Which Motor's moves (Hugh 211 on #3386).
const STOPPED_WORDS: &str =
    "The E-STOP stopped the moves. Click Move It Again, then watch the real stand from the front.";
const NOTHING_HINT: &str = "Check the controller cable, the tilt cable and the controller's power";
const OPENING_WORDS: &str = "Opening the stand's controller…";

const MATCH_HEADLINE: &str = "Make your stand look like this";
const MATCH_ITEMS: [&str; 3] = [
    "Silver tube upright",
    "Dial toward you, 12 at the top",
    "Tilt cable not wrapped round anything",
];
/// What Match says while the stand turns to the pose it draws (Hugh 211
/// on #3357): "Turning to 6 Down…".
pub(super) fn turning_words(names: PositionNames) -> String {
    timegrapher_core::stand::turning_to(&setup::rest_words(names))
}

/// Hugh 189's addendum on #3219, from the bench: Match by eye was about
/// 1° off; with a phone level, spot on.
const LEVEL_WORDS: &str = "For a perfect match, lay a phone level on the cradle.";

/// Which Motor: the pictures of the role left for servo `n`, and what
/// else the person can do.
pub(super) fn which_motor(ui: &mut egui::Ui, s: &mut StandSetup, n: usize) {
    let pal = theme::pal(ui);
    if s.servos.is_none() {
        let words = match s.busy {
            Some(Busy::Opening) | Some(Busy::Copying) => OPENING_WORDS,
            _ => "The stand's controller didn't open.",
        };
        ui.label(RichText::new(words).size(16.0));
        return;
    }
    let headline = match n {
        0 => WHICH_WORDS,
        _ => WHICH_AGAIN_WORDS,
    };
    ui.label(RichText::new(headline).font(theme::semibold(20.0)));
    let watch = match s.e_stopped {
        true => STOPPED_WORDS,
        false => WATCH_WORDS,
    };
    ui.label(RichText::new(watch).size(14.0).color(pal.text_secondary));
    ui.add_space(8.0);
    let offered = s.offered(n);
    let narrow = ui.ctx().content_rect().width() < NARROW;
    let (rows, size) = tiles_size(ui.available_size(), offered.len(), narrow);
    let swing = swing(s);
    let ready = s.busy.is_none() && s.ways[n].is_some();
    let mut pick = None;
    for row in offered.chunks(offered.len() / rows) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for saw in row {
                if tile(ui, s, *saw, size, swing, ready) {
                    pick = Some(*saw);
                }
            }
        });
    }
    if let Some(saw) = pick {
        s.picked(n, saw);
    }
    ui.add_space(8.0);
    let idle = s.busy.is_none();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(idle, theme::secondary(ui, "Nothing Moved"))
            .on_hover_text(NOTHING_HINT)
            .clicked()
        {
            let id = s.servos.map_or(0, |ids| ids[n]);
            s.fault = Some(format!(
                "The motor on bus ID {id} didn't move. Check the controller cable, the tilt \
                 cable and the controller's power, then press Move It Again."
            ));
        }
        if ui
            .add_enabled(idle, theme::secondary(ui, "Move It Again"))
            .on_hover_text("Move this motor out and back again now")
            .clicked()
        {
            s.move_again(n);
        }
    });
    differently_link(ui, s);
}

/// The gap between Which Motor's pictures, points.
const TILE_GAP: f32 = 16.0;

/// How Which Motor lays out `count` pictures in `room`: in how many rows,
/// and each picture's size. One row sharing the whole width, or below
/// [`NARROW`] four in two rows of two; never taller than 3 for 4 wide,
/// nor than the room under them leaves (Hugh 193 on #3234).
pub(super) fn tiles_size(room: Vec2, count: usize, narrow: bool) -> (usize, Vec2) {
    let rows = match narrow && count == Saw::ALL.len() {
        true => 2,
        false => 1,
    };
    let across = (count / rows) as f32;
    let w = (room.x - TILE_GAP * (across - 1.0)) / across;
    let label = 26.0;
    let high = (room.y - BELOW_TILES) / rows as f32 - label;
    (rows, Vec2::new(w, (w * 0.75).min(high)).floor())
}

/// How far the pictures are swung out now, 0 to 1: out and back once over
/// [`SWING_S`] from each Which Motor move's start, however soon the real
/// move ends (Hugh 193 on #3234), still otherwise.
pub(super) fn swing(s: &StandSetup) -> f64 {
    let Some(since) = s.showing_since else {
        return 0.0;
    };
    let t = since.elapsed().as_secs_f32() / SWING_S;
    let f = match t < 1.0 {
        true => 1.0 - (2.0 * t - 1.0).abs(),
        false => 0.0,
    };
    // In twentieths, so the drawing thread isn't asked for every frame.
    (f64::from(f) * 20.0).round() / 20.0
}

/// The move Which Motor's picture `saw` shows: from 6 down to its pose.
pub(super) fn which_swing(saw: Saw) -> Swing {
    let pose = |p: setup::Pose| Pose {
        rotation_deg: p.rotation_deg,
        tilt_deg: p.tilt_deg,
    };
    Swing {
        from: pose(setup::rest_pose()),
        to: pose(saw.pose()),
    }
}

/// One Which Motor picture: the stand swung `swing` of the way to the
/// pose `saw` shows, its words under it. True when tapped.
fn tile(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    saw: Saw,
    size: Vec2,
    swing: f64,
    ready: bool,
) -> bool {
    let k = Saw::ALL.iter().position(|a| *a == saw).unwrap_or(0);
    while s.tiles.len() < Saw::ALL.len() {
        s.tiles.push(StandDrawing::new(ui.ctx()));
    }
    let path = which_swing(saw);
    let pal = theme::pal(ui);
    let mut tapped = false;
    ui.vertical(|ui| {
        let resp = s.tiles[k].show(ui, path.at(swing), size);
        let resp = resp.interact(egui::Sense::click());
        let hovered = ready && resp.hovered();
        let stroke = match hovered {
            true => egui::Stroke::new(2.0_f32, pal.accent),
            false => egui::Stroke::new(1.0_f32, pal.text_tertiary),
        };
        ui.painter()
            .rect_stroke(resp.rect, 8.0, stroke, egui::StrokeKind::Inside);
        tapped = ready && resp.clicked();
        let words = RichText::new(saw.words()).size(15.0);
        let words = match ready {
            true => words.color(pal.text),
            false => words.color(pal.text_tertiary),
        };
        ui.add_sized([size.x, 22.0], egui::Label::new(words));
    });
    tapped
}

/// Match: the drawing as large as the window lets it be, and the side
/// column with the jog pad. `copied` names the stand whose motors were
/// copied, if they were.
pub(super) fn match_step(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    names: PositionNames,
    copied: Option<&str>,
) {
    let room = ui.available_width();
    // Room under the drawing for the line about a phone level.
    let at = layout(ui, GAP);
    if at.narrow {
        // The words go under the drawing, the pad beside them.
        match_drawing(ui, s, at.size, names);
        match_words(ui, s, (room, true), copied, names);
        return;
    }
    let (size, column) = (at.size, at.column);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| match_drawing(ui, s, size, names));
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.set_width(column);
            match_words(ui, s, (column, false), copied, names);
        });
    });
}

/// Match's drawing at 6 Down, `size`, and the line about a phone level
/// under it; 6 Down named in `names`.
fn match_drawing(ui: &mut egui::Ui, s: &mut StandSetup, size: Vec2, names: PositionNames) {
    let rest = setup::rest_pose();
    let at = setup::rest_words(names);
    drawing(ui, s, rest, size).on_hover_text(format!(
        "The stand at {at}. Drag to turn the view; double-click to turn it back."
    ));
    let pal = theme::pal(ui);
    ui.label(
        RichText::new(LEVEL_WORDS)
            .size(13.0)
            .color(pal.text_secondary),
    );
}

/// Match's words, `w` wide: what to make the stand look like, the jog
/// pad, and It Looks Like This; `split`, the pad in a column of its own
/// beside the rest (under the drawing in a narrow window, #3308). 6 Down
/// named in `names`.
fn match_words(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    (w, split): (f32, bool),
    copied: Option<&str>,
    names: PositionNames,
) {
    if !split {
        match_look(ui);
        ui.add_space(8.0);
        jog_controls(ui, s, &jogs(names));
        match_keep(ui, s, w, copied, names);
        return;
    }
    let half = ((w - GAP - 2.0 * ui.spacing().item_spacing.x) / 2.0).floor();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(half);
            match_look(ui);
            match_keep(ui, s, half, copied, names);
        });
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.set_width(half);
            jog_controls(ui, s, &jogs(names));
        });
    });
}

/// What to make the stand look like.
fn match_look(ui: &mut egui::Ui) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(MATCH_HEADLINE).font(theme::semibold(20.0)));
    for (k, item) in MATCH_ITEMS.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}", k + 1))
                    .font(theme::semibold(15.0))
                    .color(pal.accent),
            );
            ui.add(egui::Label::new(RichText::new(*item).size(15.0)).wrap());
        });
    }
}

/// Whose motors were copied, if they were, and It Looks Like This, `w`
/// wide.
fn match_keep(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    w: f32,
    copied: Option<&str>,
    names: PositionNames,
) {
    let pal = theme::pal(ui);
    if let Some(from) = copied {
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Motors copied from {from}."))
                .size(13.0)
                .color(pal.text_secondary),
        );
        if ui.link("Ask me instead").clicked() && s.busy.is_none() {
            s.ask_again();
        }
    }
    ui.add_space(12.0);
    // Until a stand whose position is known reaches 6 Down (#3357).
    if s.busy == Some(Busy::Turning) {
        ui.label(RichText::new(turning_words(names)).size(15.0));
    }
    let idle = s.busy.is_none();
    let b = theme::primary(ui, "It Looks Like This").min_size(Vec2::new(w, 36.0));
    if ui
        .add_enabled(idle, b)
        .on_hover_text(format!(
            "Keep where both motors are now as {}, then try it",
            setup::rest_words(names)
        ))
        .clicked()
    {
        s.e_stopped = false;
        s.ask(Ask::Match, Busy::Matching);
    }
}
