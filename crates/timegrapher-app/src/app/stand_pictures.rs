//! Set Up's first two pictures (Hugh 189's spec on #3219): **Which
//! Motor**, the stand drawn four times, each moving one servo one way,
//! for the person to tap the one that moved like the real stand; and
//! **Match**, the drawing filling the window, with hold-to-move handles on
//! it. The moves, the pictures' poses and their words are core's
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
    pub(super) wide: bool,
    pub(super) column: f32,
    pub(super) size: Vec2,
}

/// The [`Layout`] for the room left in `ui`, the drawing leaving `under`
/// points below it for a line of its own.
pub(super) fn layout(ui: &egui::Ui, under: f32) -> Layout {
    let window = ui.ctx().content_rect().width();
    let room = ui.available_size();
    let narrow = window < NARROW;
    let wide = window >= WIDE;
    let column = match wide {
        true => COLUMN_WIDE,
        false => COLUMN,
    };
    let size = match narrow {
        true => Vec2::new(room.x, (room.y * NARROW_SHARE - under).max(NARROW_MIN_H)),
        false => Vec2::new(room.x - column - GAP, room.y - under),
    };
    Layout {
        narrow,
        wide,
        column,
        size: size.floor(),
    }
}

/// A handle's diameter on the drawing, points.
const HANDLE: f32 = 44.0;
/// The words under the turn handles, and beside the tilt handles.
const TURN_WORDS: &str = "Turn on its dial";
const TILT_WORDS: [&str; 2] = ["Clamp away from you", "Clamp toward you"];

const WHICH_WORDS: &str = "This stand moved one motor out and back. Which did it look like?";
/// For the second servo, so the first pick shows as taken (Hugh 193).
const WHICH_AGAIN_WORDS: &str = "Now the other motor moved out and back. Which did it look like?";
const WATCH_WORDS: &str =
    "Watch the real stand from the front: it moves again every few seconds until you pick.";
const NOTHING_HINT: &str = "Check the controller cable, the tilt cable and the controller's power";
const OPENING_WORDS: &str = "Opening the stand's controller…";

const MATCH_HEADLINE: &str = "Make your stand look like this";
const MATCH_ITEMS: [&str; 3] = [
    "Silver tube upright",
    "Dial toward you, 12 at the top",
    "Tilt cable not wrapped round anything",
];
const HOLD_WORDS: &str = "Hold an arrow to move it. Let go to stop.";
const KEYS_WORDS: &str = "Keys:  ← →  turn    ↑ ↓  tilt";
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
    ui.label(
        RichText::new(WATCH_WORDS)
            .size(14.0)
            .color(pal.text_secondary),
    );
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
            s.show(n);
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
        let resp = s.tiles[k].show_swing(ui, path, swing, size);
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

/// Match: the drawing as large as the window lets it be, the handles on
/// it, and the side column. `copied` names the stand whose motors were
/// copied, if they were.
pub(super) fn match_step(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    names: PositionNames,
    copied: Option<&str>,
) {
    jog_keys(ui, s, &jogs(names));
    let room = ui.available_width();
    // Room under the drawing for the line about a phone level.
    let at = layout(ui, GAP);
    if at.narrow {
        // The words go under the drawing.
        match_drawing(ui, s, at.size, names);
        match_words(ui, s, room, at.wide, copied, names);
        return;
    }
    let (size, column) = (at.size, at.column);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| match_drawing(ui, s, size, names));
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.set_width(column);
            match_words(ui, s, column, at.wide, copied, names);
        });
    });
}

/// Match's drawing at 6 Down, `size`, with its four handles and their words,
/// and the line about a phone level under it; 6 Down named in `names`.
fn match_drawing(ui: &mut egui::Ui, s: &mut StandSetup, size: Vec2, names: PositionNames) {
    let rest = setup::rest_pose();
    let at = setup::rest_words(names);
    let resp = drawing(ui, s, rest, size).on_hover_text(format!(
        "The stand at {at}. Drag to turn the view; double-click to turn it back."
    ));
    // In a child, so the handles leave the cursor under the drawing.
    let mut on = ui.new_child(egui::UiBuilder::new().max_rect(resp.rect));
    handles(&mut on, s, resp.rect, names);
    let pal = theme::pal(ui);
    ui.label(
        RichText::new(LEVEL_WORDS)
            .size(13.0)
            .color(pal.text_secondary),
    );
}

/// The four handles on the drawing in `rect`: two turn handles left of
/// the middle, two tilt handles at the top right (Hugh 189 on #3219),
/// each with its words at every width and its jog's hint, in `names`
/// (Hugh 193 on #3234).
fn handles(ui: &mut egui::Ui, s: &mut StandSetup, rect: egui::Rect, names: PositionNames) {
    let pal = theme::pal(ui);
    let d = Vec2::splat(HANDLE);
    let left = rect.left() + 20.0;
    let mid = rect.center().y - HANDLE / 2.0;
    let [(_, _, [(_, acw), (_, cw)]), (_, _, [(_, away), (_, toward)])] = jogs(names);
    let turns = [
        (Role::Rotation, -1.0, Glyph::Anticlockwise, acw),
        (Role::Rotation, 1.0, Glyph::Clockwise, cw),
    ];
    for (k, (role, sign, glyph, hint)) in turns.into_iter().enumerate() {
        let at = egui::pos2(left + k as f32 * (HANDLE + 10.0), mid);
        handle(
            ui,
            s,
            egui::Rect::from_min_size(at, d),
            role,
            sign,
            glyph,
            &hint,
        );
    }
    // On a backing of the drawing's own grey, so the words stay readable
    // where they cross the stand in a small window.
    let words = |ui: &mut egui::Ui, at: egui::Pos2, align: egui::Align2, text: &str| {
        let p = ui.painter();
        let font = egui::FontId::proportional(13.0);
        let galley = p.layout_no_wrap(text.to_string(), font, pal.text_secondary);
        let r = align.anchor_size(at, galley.size());
        p.rect_filled(r.expand(3.0), 4.0, pal.control.gamma_multiply(0.85));
        p.galley(r.min, galley, pal.text_secondary);
    };
    let under = egui::pos2(left + HANDLE + 5.0, mid + HANDLE + 8.0);
    words(ui, under, egui::Align2::CENTER_TOP, TURN_WORDS);
    let right = rect.right() - 20.0 - HANDLE;
    let tilts = [
        (Role::Tilt, -1.0, Glyph::Away, TILT_WORDS[0], away),
        (Role::Tilt, 1.0, Glyph::Toward, TILT_WORDS[1], toward),
    ];
    for (k, (role, sign, glyph, name, hint)) in tilts.into_iter().enumerate() {
        let at = egui::pos2(right, rect.top() + 20.0 + k as f32 * (HANDLE + 10.0));
        let r = egui::Rect::from_min_size(at, d);
        handle(ui, s, r, role, sign, glyph, &hint);
        let beside = egui::pos2(r.left() - 10.0, r.center().y);
        words(ui, beside, egui::Align2::RIGHT_CENTER, name);
    }
}

/// What a handle shows.
#[derive(Clone, Copy)]
enum Glyph {
    Anticlockwise,
    Clockwise,
    Away,
    Toward,
}

/// One round handle in `rect`: a tap nudges [`TAP_DEG`], a hold keeps the
/// stand moving until let go.
fn handle(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    rect: egui::Rect,
    role: Role,
    sign: f64,
    glyph: Glyph,
    hint: &str,
) {
    // A round fill and a border at rest, so it reads as something to
    // press and hold on the drawing's grey (Hugh 193 on #3234).
    let pal = theme::pal(ui);
    let button = egui::Button::new("")
        .corner_radius(egui::CornerRadius::same((HANDLE / 2.0) as u8))
        .fill(pal.window)
        .stroke(egui::Stroke::new(1.0_f32, pal.separator))
        .min_size(rect.size());
    let resp = ui
        .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            jog_held(ui, s, role, sign, button, hint)
        })
        .inner;
    paint_glyph(ui, resp.rect, glyph);
}

/// Paint `glyph` in `rect`: a turning arrow, or an arrow up or down.
fn paint_glyph(ui: &egui::Ui, rect: egui::Rect, glyph: Glyph) {
    let pal = theme::pal(ui);
    let stroke = egui::Stroke::new(2.5_f32, pal.text);
    let p = ui.painter();
    let c = rect.center();
    let r = rect.width() * 0.26;
    match glyph {
        Glyph::Anticlockwise | Glyph::Clockwise => {
            let way = match glyph {
                Glyph::Clockwise => 1.0,
                _ => -1.0,
            };
            let (arc, [a, tip, b]) = turn_arrow(c, r, way);
            p.add(egui::Shape::line(arc, stroke));
            p.line_segment([a, tip], stroke);
            p.line_segment([b, tip], stroke);
        }
        Glyph::Away | Glyph::Toward => {
            let way = match glyph {
                Glyph::Toward => -1.0,
                _ => 1.0,
            };
            let tip = c + Vec2::new(0.0, way * r);
            let tail = c - Vec2::new(0.0, way * r);
            p.line_segment([tail, tip], stroke);
            let back = Vec2::new(0.0, -way * 7.0);
            p.line_segment([tip, tip + back + Vec2::new(-6.0, 0.0)], stroke);
            p.line_segment([tip, tip + back + Vec2::new(6.0, 0.0)], stroke);
        }
    }
}

/// A turning arrow round `c`, radius `r`, as seen on the screen: an arc
/// of three quarters from the top, clockwise for `way` 1 and
/// anticlockwise for −1, and its head (a barb, the tip, a barb), the tip
/// a step on along the way the arc ends moving (Hugh 193 on #3234).
pub(super) fn turn_arrow(c: egui::Pos2, r: f32, way: f32) -> (Vec<egui::Pos2>, [egui::Pos2; 3]) {
    let steps = 18;
    let arc: Vec<egui::Pos2> = (0..=steps)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2
                + way * 1.5 * std::f32::consts::PI * k as f32 / steps as f32;
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect();
    let end = arc[steps];
    let along = (end - arc[steps - 1]).normalized();
    let across = along.rot90();
    let head = [end + across * 5.0, end + along * 6.0, end - across * 5.0];
    (arc, head)
}

/// Match's column: what to make the stand look like, how to move it, and
/// It Looks Like This, `w` wide; the keys only in a `wide` window; 6 Down
/// named in `names`.
fn match_words(
    ui: &mut egui::Ui,
    s: &mut StandSetup,
    w: f32,
    wide: bool,
    copied: Option<&str>,
    names: PositionNames,
) {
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
    ui.add_space(6.0);
    ui.add(egui::Label::new(RichText::new(HOLD_WORDS).size(14.0)).wrap());
    if wide {
        ui.label(
            RichText::new(KEYS_WORDS)
                .size(13.0)
                .color(pal.text_secondary),
        );
    }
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
        s.ask(Ask::Match, Busy::Matching);
    }
}
