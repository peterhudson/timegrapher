//! Set Up's first two pictures (Hugh 189's spec on #3219): **Which
//! Motor**, the stand drawn four times, each moving one servo one way,
//! for the person to tap the one that moved like the real stand; and
//! **Match**, the drawing filling the window, with hold-to-move handles on
//! it. The moves, the pictures' poses and their words are core's
//! ([`timegrapher_core::stand::setup`]); these only show them and ask.

use super::*;

/// How long a picture takes to swing out and back as the real servo
/// moves, seconds: about the length of the real move.
const SWING_S: f32 = 1.0;

/// The widest a Which Motor picture is drawn, points; it is 3 high for
/// every 4 wide.
const TILE_MAX_W: f32 = 320.0;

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
/// under it when `narrow`, else in a side column `column` wide. `under`
/// is the room the drawing leaves below it for a line of its own.
pub(super) struct Layout {
    pub(super) narrow: bool,
    pub(super) wide: bool,
    pub(super) column: f32,
    pub(super) size: Vec2,
}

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

const WHICH_WORDS: &str = "This stand moved one motor out and back. Which did it look like?";
const WATCH_WORDS: &str = "Watch the real stand: it moves again every few seconds until you pick.";
const OPENING_WORDS: &str = "Opening the stand's controller…";

const MATCH_HEADLINE: &str = "Make your stand look like this";
const MATCH_ITEMS: [&str; 3] = [
    "Silver tube upright",
    "Dial toward you, 12 at the top",
    "Lead not wrapped round anything",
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
    ui.label(RichText::new(WHICH_WORDS).font(theme::semibold(20.0)));
    ui.label(
        RichText::new(WATCH_WORDS)
            .size(14.0)
            .color(pal.text_secondary),
    );
    ui.add_space(8.0);
    let offered = s.offered(n);
    let gap = 16.0;
    let count = offered.len() as f32;
    let w = ((ui.available_width() - gap * (count - 1.0)) / count).min(TILE_MAX_W);
    let size = Vec2::new(w, w * 0.75).floor();
    let swing = swing(s);
    let ready = s.busy.is_none() && s.ways[n].is_some();
    let mut pick = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for saw in offered {
            if tile(ui, s, saw, size, swing, ready) {
                pick = Some(saw);
            }
        }
    });
    if let Some(saw) = pick {
        s.picked(n, saw);
    }
    ui.add_space(8.0);
    let idle = s.busy.is_none();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(idle, theme::secondary(ui, "Nothing Moved"))
            .on_hover_text("The stand didn't move: check the motor's cable and its power")
            .clicked()
        {
            let id = s.servos.map_or(0, |ids| ids[n]);
            s.fault = Some(format!(
                "The motor on bus ID {id} didn't move. Check its cable and power, then press \
                 Move It Again."
            ));
            s.shown_at = None;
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

/// How far the pictures are swung out now, 0 to 1: out and back once
/// while the real servo moves, still otherwise.
fn swing(s: &StandSetup) -> f64 {
    let Some(since) = s
        .showing_since
        .filter(|_| matches!(s.busy, Some(Busy::Showing(_))))
    else {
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
    let rest = setup::rest_pose();
    let to = saw.pose();
    let pose = Pose {
        rotation_deg: rest.rotation_deg + swing * (to.rotation_deg - rest.rotation_deg),
        tilt_deg: rest.tilt_deg + swing * (to.tilt_deg - rest.tilt_deg),
    };
    let pal = theme::pal(ui);
    let mut tapped = false;
    ui.vertical(|ui| {
        let resp = s.tiles[k].show(ui, pose, size);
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
        match_drawing(ui, s, at.size, false);
        match_words(ui, s, room, at.wide, copied);
        return;
    }
    let (size, column) = (at.size, at.column);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| match_drawing(ui, s, size, at.wide));
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.set_width(column);
            match_words(ui, s, column, at.wide, copied);
        });
    });
}

/// Match's drawing at 6D, `size`, with its four handles, and the line
/// about a phone level under it. `named`, the handles' words beside them.
fn match_drawing(ui: &mut egui::Ui, s: &mut StandSetup, size: Vec2, named: bool) {
    let rest = setup::rest_pose();
    let resp = drawing(ui, s, rest, size)
        .on_hover_text("The stand at rest. Drag to turn the view; double-click to turn it back.");
    // In a child, so the handles leave the cursor under the drawing.
    let mut on = ui.new_child(egui::UiBuilder::new().max_rect(resp.rect));
    handles(&mut on, s, resp.rect, named);
    let pal = theme::pal(ui);
    ui.label(
        RichText::new(LEVEL_WORDS)
            .size(13.0)
            .color(pal.text_secondary),
    );
}

/// The four handles on the drawing in `rect`: two turn handles left of
/// the middle, two tilt handles at the top right (Hugh 189 on #3219).
fn handles(ui: &mut egui::Ui, s: &mut StandSetup, rect: egui::Rect, named: bool) {
    let pal = theme::pal(ui);
    let d = Vec2::splat(HANDLE);
    let left = rect.left() + 20.0;
    let mid = rect.center().y - HANDLE / 2.0;
    let turns = [
        (Role::Rotation, -1.0, Glyph::Anticlockwise, ANTICLOCKWISE),
        (Role::Rotation, 1.0, Glyph::Clockwise, CLOCKWISE),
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
            hint,
        );
    }
    let words = |ui: &mut egui::Ui, at: egui::Pos2, align: egui::Align2, text: &str| {
        ui.painter().text(
            at,
            align,
            text,
            egui::FontId::proportional(13.0),
            pal.text_secondary,
        );
    };
    if named {
        let under = egui::pos2(left + HANDLE + 5.0, mid + HANDLE + 8.0);
        words(ui, under, egui::Align2::CENTER_TOP, "Turn on its dial");
    }
    let right = rect.right() - 20.0 - HANDLE;
    let tilts = [
        (Role::Tilt, -1.0, Glyph::Away, "Clamp away from you"),
        (Role::Tilt, 1.0, Glyph::Toward, "Clamp toward you"),
    ];
    for (k, (role, sign, glyph, name)) in tilts.into_iter().enumerate() {
        let at = egui::pos2(right, rect.top() + 20.0 + k as f32 * (HANDLE + 10.0));
        let r = egui::Rect::from_min_size(at, d);
        handle(ui, s, r, role, sign, glyph, name);
        if named {
            let beside = egui::pos2(r.left() - 10.0, r.center().y);
            words(ui, beside, egui::Align2::RIGHT_CENTER, name);
        }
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
    let button = egui::Button::new("")
        .corner_radius(egui::CornerRadius::same((HANDLE / 2.0) as u8))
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
            // An arc of three quarters, from the top round, then a head.
            let steps = 18;
            let pts: Vec<egui::Pos2> = (0..=steps)
                .map(|k| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + way * 1.5 * std::f32::consts::PI * k as f32 / steps as f32;
                    c + Vec2::new(a.cos(), a.sin()) * r
                })
                .collect();
            let end = *pts.last().unwrap_or(&c);
            p.add(egui::Shape::line(pts, stroke));
            // The head points along the arc's way at its end: up or down.
            let tip = end + Vec2::new(0.0, way * 6.0);
            p.line_segment([end + Vec2::new(-5.0, 0.0), tip], stroke);
            p.line_segment([end + Vec2::new(5.0, 0.0), tip], stroke);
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

/// Match's column: what to make the stand look like, how to move it, and
/// It Looks Like This, `w` wide in a window `window` wide.
fn match_words(ui: &mut egui::Ui, s: &mut StandSetup, w: f32, wide: bool, copied: Option<&str>) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(MATCH_HEADLINE).font(theme::semibold(20.0)));
    for (k, item) in MATCH_ITEMS.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}", k + 1))
                    .font(theme::semibold(15.0))
                    .color(pal.accent),
            );
            ui.label(RichText::new(*item).size(15.0));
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
        .on_hover_text("Keep where both motors are now as rest, then try it")
        .clicked()
    {
        s.ask(Ask::Match, Busy::Matching);
    }
}
