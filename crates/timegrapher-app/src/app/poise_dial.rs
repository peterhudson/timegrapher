//! The Dynamic Poise pane's Dial (#1499, #1762, #1993): a rate round a
//! watch face, turned so the stop being read, or last read, is at the
//! top. Moved out of `poise_pane.rs` as it was (Vernon 214).

use super::*;

/// Where the dial puts a rate at an hour: the rate scale's ends at the
/// `inner` and `outer` rings round `centre`.
pub(super) struct Dial {
    pub(super) centre: egui::Pos2,
    pub(super) inner: f32,
    pub(super) outer: f32,
    pub(super) scale: (f64, f64, f64),
    /// The hour at the top, degrees from 12H: the stop being measured
    /// (#1993), 0 with 12H at the top.
    pub(super) top: f64,
    /// How far round from its hour at the top each stop is drawn, core's
    /// [`poise_picture::dial_from_top_in`]: half a turn in Hour Down, so a
    /// stop sits at the hour that names it (#3014).
    pub(super) from_top: f64,
}

impl Dial {
    pub(super) fn radius(&self, r: f64) -> f32 {
        let (lo, hi, _) = self.scale;
        self.inner + ((r - lo) / (hi - lo)) as f32 * (self.outer - self.inner)
    }

    /// The point `rad` out from the centre for the stop whose hour at the
    /// top is `deg`, the dial turned so the hour at [`Dial::top`] is at the
    /// top: at that hour, or [`Dial::from_top`] round from it.
    pub(super) fn at(&self, deg: f64, rad: f32) -> egui::Pos2 {
        let a = (deg + self.from_top - self.top).to_radians() as f32;
        self.centre + Vec2::new(a.sin(), -a.cos()) * rad
    }
}

/// The dial: the stop being measured at the top (#1993), else 12H, each
/// point at its hour, further out when faster; the mean as a dotted ring.
/// In Hour Down each stop is drawn at its hour at the bottom, so the stop
/// being measured is marked at the bottom (#3014).
/// The zero ring is not drawn, so the sign reads from the rings' numbers.
/// Gives the stop under the pointer: the point nearest it in bearing, the
/// pointer within the outer ring.
pub(super) fn draw_dial(ui: &egui::Ui, rect: egui::Rect, pic: &Picture<'_>) -> Option<Stop> {
    let pal = theme::pal(ui);
    let top = dial_top(ui, rect);
    let painter = ui.painter_at(rect);
    // The ring the Dial shares with the Balance, never larger than the
    // case turned to `top` fits.
    let fits = dial_ring_at(rect, top);
    let outer = pic.ring.map_or(fits, |r| r.min(fits));
    let dial = Dial {
        centre: rect.center(),
        inner: outer * 0.15,
        outer,
        scale: rate_scale(pic),
        top,
        from_top: poise_picture::dial_from_top_in(super::position::names(ui.ctx())),
    };
    // The slowest point's bearing once there is a wave; till then, between
    // two stops.
    let all = pic.all_points();
    let numbers = (!all.is_empty()).then(|| {
        let bearing = pic.fit.map_or(between(0.0), |f| f.slowest().0);
        let mean_r = pic.fit.and(pic.mean.as_ref()).map(|m| dial.radius(m.0));
        (bearing, mean_r)
    });
    // Each wave's mean named on its own slowest bearing (#2672: two,
    // each clear of the other's and both waves' lines, Walter 99).
    let (mut points, lines) = dial_lines(&dial, pic);
    let mut mean_labels: Vec<(egui::Rect, &str)> = Vec::new();
    for (f, (m, name)) in pic
        .waves()
        .into_iter()
        .filter_map(|(_, fit, mean, _)| Some((fit?, mean?)))
    {
        let label = mean_label_at(
            &painter,
            &dial,
            (f.slowest().0, *m, name),
            ((&points, &lines), pic.other.is_some()),
            pal,
        );
        if pic.other.is_some() {
            // The next name never covers this one: its box, in a grid.
            let r = label.0.expand(BACKING);
            let (nx, ny) = ((r.width() / ALONG).ceil(), (r.height() / ALONG).ceil());
            for i in 0..=nx as usize {
                for j in 0..=ny as usize {
                    let (u, v) = (i as f32 / nx, j as f32 / ny);
                    points.push(r.lerp_inside(Vec2::new(u, v)));
                }
            }
        }
        mean_labels.push(label);
    }
    let keep_off = ring_numbers_keep_off(&dial, &all, &mean_labels);
    dial_case(ui, &painter, &dial);
    // The stop being worked on now: its hour name lit (Hugh 129 on #2967).
    let lit = crate::position_lanes::now(ui.ctx()).and_then(Stop::top_deg);
    dial_grid(&painter, &dial, pal, (numbers, lit), &keep_off);
    let named = pic.other.is_none();
    for (_, fit, mean, hollow) in pic.waves() {
        if let Some(f) = fit {
            dial_wave(
                &painter,
                &dial,
                (f, mean.map(|m| m.0)),
                (pal, hollow, named),
            );
        }
    }
    // With two tests the names go under the points, so a crowded ring
    // never hides a point (Walter 99 on #2721).
    let names_under = pic.other.is_some();
    if names_under {
        mean_names(&painter, &mean_labels, pal);
    }
    for (points, _, _, hollow) in pic.waves() {
        for &(deg, r, se) in points {
            let p = dial.at(deg, dial.radius(r));
            // The ± along the spoke, out and in.
            if let Some(e) = se {
                let (a, b) = (
                    dial.at(deg, dial.radius(r + e)),
                    dial.at(deg, dial.radius(r - e)),
                );
                painter.line_segment([a, b], egui::Stroke::new(BAR_W, pal.trace_rate));
            }
            point_drawn(&painter, p, None, hollow, pal);
            ring_hovered(&painter, p, (deg, pic.hover), pal);
        }
    }
    if !names_under {
        mean_names(&painter, &mean_labels, pal);
    }
    dial_under(ui, (&dial, rect), &all)
}

/// The hour at the top the dial is drawn with in `rect` this frame, as
/// it eases to the stop being measured (#1993); its menu, on a
/// right-click, turns it back to 12H at the top.
pub(super) fn dial_top(ui: &egui::Ui, rect: egui::Rect) -> f64 {
    let ctx = ui.ctx();
    let now = ctx.input(|i| i.time);
    let mut turn = DialTurn::get(ctx);
    let names = super::position::names(ctx);
    // Back to 12H at the top, named where it is marked (#3014).
    let (back, back_hover) = poise_picture::dial_back_in(names);
    ui.interact(rect, ui.id().with("poise dial menu"), egui::Sense::click())
        .context_menu(|ui| {
            if ui.button(back).on_hover_text(back_hover).clicked() {
                turn.turn_to_twelve(now);
                turn.put(ui.ctx());
                ui.close();
            }
        });
    if turn.turning(now) {
        ctx.request_repaint();
    }
    turn.top(now)
}

/// The stop under the pointer on the dial: the point of `all` nearest it
/// in bearing, the pointer inside `whole` and the outer ring.
pub(super) fn dial_under(
    ui: &egui::Ui,
    (dial, whole): (&Dial, egui::Rect),
    all: &[(f64, f64, Option<f64>)],
) -> Option<Stop> {
    let pointer = ui.ctx().pointer_hover_pos()?;
    let off = pointer - dial.centre;
    let inside = off.length() <= dial.outer + RING_R;
    if !inside || !whole.contains(pointer) || !ui.clip_rect().contains(pointer) {
        return None;
    }
    // The pointer's bearing round from 12H, as [`Dial::at`] places them,
    // the dial turned, and each stop drawn `from_top` round (#3014).
    let bearing = f64::from(off.x.atan2(-off.y).to_degrees()) + dial.top - dial.from_top;
    let apart = |deg: f64| {
        let d = (deg - bearing).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    all.iter()
        .map(|p| p.0)
        .min_by(|a, b| apart(*a).total_cmp(&apart(*b)))
        .and_then(stop_at)
}

/// Each mean ring's name, on its backing, where it was placed.
pub(super) fn mean_names(
    painter: &egui::Painter,
    names: &[(egui::Rect, &str)],
    pal: &theme::Palette,
) {
    for (at, name) in names {
        backed(painter, at.center(), egui::Align2::CENTER_CENTER, name, pal);
    }
}

/// The room the hours' names keep round the dial's case, points.
pub(super) const LABEL_ROOM: f32 = 30.0;
/// The gap the lugs keep from the room's top and bottom, points: a
/// short pane's lugs set the dial's size, and never touch its edge.
pub(super) const CASE_CLEAR: f32 = 2.0;

/// The outer ring's radius of the largest dial whose case fits whole in
/// `rect` with 12H at the top: its lugs top and bottom, and the crown with
/// the 3H name past it at the right. The ring the Balance shares.
pub(super) fn dial_ring(rect: egui::Rect) -> f32 {
    dial_ring_at(rect, 0.0)
}

/// [`dial_ring`] with the case turned so the hour at `top` is at the top
/// (#1993).
pub(super) fn dial_ring_at(rect: egui::Rect, top: f64) -> f32 {
    let (tall, wide) = case_reach(top);
    // Turned, a name past the case can be the top or bottom: room for
    // its lit box, out along its spoke, too (Walter 174).
    let names_tall = names_reach(top).map(|p| p[1].abs()).fold(0.0, f64::max) as f32;
    (rect.height() / 2.0 - LABEL_ROOM)
        .min(rect.width() / 2.0 - LABEL_ROOM - 20.0)
        .min((rect.height() / 2.0 - CASE_CLEAR) / tall)
        .min((rect.width() / 2.0 - LABEL_ROOM) / wide)
        .min((rect.height() / 2.0 - LIT_ROOM) / names_tall.max(f32::EPSILON))
}

/// The room a lit hour's name past the case needs above or below its
/// middle, points: half its height, its box's margin, how far it is
/// drawn out and the case's own clear gap.
pub(super) const LIT_ROOM: f32 =
    LABEL_H / 2.0 + crate::position_lanes::LIT_PAD_Y + LIT_OUT + CASE_CLEAR;

/// The middle of each hour's name that the case moves past it, as a
/// share of the outer ring's radius, turned so the hour at `top` is at
/// the top (3H past the crown, the 45° stops past the lugs).
pub(super) fn names_reach(top: f64) -> impl Iterator<Item = [f64; 2]> + Clone {
    let (n, step) = hours();
    (0..n).filter_map(move |i| {
        let deg = i as f64 * step;
        let r = poise_case::label_r(deg, 1.0)?;
        let a = deg.to_radians();
        Some(poise_case::turned_point([r * a.sin(), -r * a.cos()], top))
    })
}

/// How far the case reaches over the outer ring's radius, turned so the
/// hour at `top` is at the top (#1993): up and down, and across, to the
/// furthest of its outline, its crown's end and the hour names it moves
/// ([`names_reach`]). With 12H at the top: down to its lugs' tips, and
/// out to 3H's name.
pub(super) fn case_reach(top: f64) -> (f32, f32) {
    let case = poise_case::case(1.0).turned(top);
    let names = names_reach(top);
    let crown = poise_case::turned_point([poise_case::reach(1.0), 0.0], top);
    let far = |i: usize| {
        case.shapes
            .iter()
            .flatten()
            .copied()
            .chain(names.clone())
            .chain([crown])
            .map(|p| p[i].abs())
            .fold(0.0, f64::max) as f32
    };
    (far(1), far(0))
}

/// The watch case behind the dial (#1762, Peter's version A), from core's
/// geometry: the shapes outlined, then filled over with the case's face so
/// only their union's outline shows, the crown's knurl, then the bezel
/// filled with the window, the colour behind the dial, and outlined
/// (Hugh on #1772).
pub(super) fn dial_case(ui: &egui::Ui, painter: &egui::Painter, dial: &Dial) {
    case_drawn(
        ui,
        painter,
        dial.centre,
        &poise_case::case(f64::from(dial.outer)).turned(dial.top),
    );
}

/// The watch case `case` drawn round `centre`, as [`dial_case`] draws it:
/// for the dial, and seen from the back round the Balance (#2672).
pub(super) fn case_drawn(
    ui: &egui::Ui,
    painter: &egui::Painter,
    centre: egui::Pos2,
    case: &poise_case::Case,
) {
    let pal = theme::pal(ui);
    let (face, line) = theme::case_colours(ui);
    let at = |p: &[f64; 2]| centre + Vec2::new(p[0] as f32, p[1] as f32);
    let outline = |s: &Vec<[f64; 2]>| s.iter().map(at).collect::<Vec<_>>();
    let width = |px: f64| px as f32;
    for s in &case.shapes {
        painter.add(egui::Shape::closed_line(
            outline(s),
            egui::Stroke::new(2.0 * width(poise_case::CASE_LINE_PX), line),
        ));
    }
    // Filled in core's convex pieces, as egui fills only convex shapes
    // (Max, #1773): the lugs are concave.
    for s in &case.convex_parts() {
        painter.add(egui::Shape::convex_polygon(
            outline(s),
            face,
            egui::Stroke::NONE,
        ));
    }
    for [a, b] in &case.knurl {
        painter.line_segment(
            [at(a), at(b)],
            egui::Stroke::new(width(poise_case::KNURL_LINE_PX), line),
        );
    }
    painter.circle(
        centre,
        case.bezel_r as f32,
        pal.window,
        egui::Stroke::new(width(poise_case::BEZEL_LINE_PX), line),
    );
}

/// What the dial's top right says.
pub(super) const DIAL_KEY: &str = poise_picture::DIAL_KEY;

/// What a ring number must keep off besides the hours' names: each
/// point's dot and the mean's name with its backing (Hugh, after Walter's
/// walk of #1546).
pub(super) fn ring_numbers_keep_off(
    dial: &Dial,
    points: &[(f64, f64, Option<f64>)],
    mean_label: &[(egui::Rect, &str)],
) -> Vec<egui::Rect> {
    let mut boxes: Vec<egui::Rect> = points
        .iter()
        .map(|&(d, r, _)| {
            egui::Rect::from_center_size(dial.at(d, dial.radius(r)), Vec2::splat(2.0 * DOT_R))
        })
        .collect();
    boxes.extend(mean_label.iter().map(|(at, _)| at.expand(BACKING)));
    boxes
}

/// Where the mean ring's name goes, and the name: on the slowest point's
/// bearing (Hugh, #1499); half a stop round, one way or the other, when a
/// point would sit under any part of it.
pub(super) fn mean_label_at<'n>(
    painter: &egui::Painter,
    dial: &Dial,
    (bearing, m, name): (f64, f64, &'n str),
    (keep_off, round): (KeepOff<'_>, bool),
    pal: &theme::Palette,
) -> (egui::Rect, &'n str) {
    let size = painter
        .layout_no_wrap(name.to_string(), egui::FontId::proportional(11.0), pal.text)
        .size();
    let deg = mean_name_off(dial, (bearing, m, size), keep_off, round);
    let at = egui::Align2::CENTER_CENTER.anchor_size(dial.at(deg, dial.radius(m)), size);
    (at, name)
}

/// What a mean's name keeps off on the dial, as drawn: each point, never
/// covered; and, with two tests, each wave's line and fastest line, a few
/// points apart along them (Walter 99 on #2721). One test's name keeps
/// off its points alone, as before.
pub(super) fn dial_lines(dial: &Dial, pic: &Picture<'_>) -> (Vec<egui::Pos2>, Vec<egui::Pos2>) {
    let points: Vec<egui::Pos2> = pic
        .all_points()
        .iter()
        .map(|&(d, r, _)| dial.at(d, dial.radius(r)))
        .collect();
    let mut at = Vec::new();
    if pic.other.is_none() {
        return (points, at);
    }
    for (_, fit, _, _) in pic.waves() {
        let Some(f) = fit else { continue };
        let curve: Vec<egui::Pos2> = f
            .curve(DIAL_STEPS as usize)
            .into_iter()
            .map(|(d, r)| dial.at(d, dial.radius(r)))
            .collect();
        at.extend(along(&curve));
        if f.wave_clear {
            let (peak, top) = f.fastest();
            at.extend(along(&[dial.centre, dial.at(peak, dial.radius(top))]));
        }
    }
    (points, at)
}

/// What a mean's name keeps off: points it must never cover, then lines
/// it had best not.
pub(super) type KeepOff<'a> = (&'a [egui::Pos2], &'a [egui::Pos2]);

/// Points along a line through `line`, never more than [`ALONG`] apart.
pub(super) fn along(line: &[egui::Pos2]) -> Vec<egui::Pos2> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / ALONG).ceil().max(1.0) as usize;
        out.extend((0..n).map(|i| w[0].lerp(w[1], i as f32 / n as f32)));
    }
    out.extend(line.last());
    out
}

/// How far apart [`along`] takes points on a line, points: under the
/// smallest a name's box is tall.
pub(super) const ALONG: f32 = 3.0;

/// Where the mean ring's name of `size` goes: the first of the slowest
/// `bearing` and half a stop either side of it whose whole box, backing
/// and a dot's radius round it, holds none of `keep_off`, as drawn
/// (Walter, #1499), else half a stop past the slowest. With `round` (two
/// tests, Walter 99 on #2721), all round the ring in quarter stops, the
/// nearest place that covers fewest points, then fewest of the lines.
pub(super) fn mean_name_off(
    dial: &Dial,
    (bearing, m, size): (f64, f64, Vec2),
    (points, lines): KeepOff<'_>,
    round: bool,
) -> f64 {
    let half = hours().1 / 2.0;
    let covered = |deg: f64| {
        // With two tests, a point's whole dot and a gap clear (Walter 99).
        let reach = BACKING + DOT_R + if round { DOT_R + BACKING } else { 0.0 };
        let label = egui::Align2::CENTER_CENTER
            .anchor_size(dial.at(deg, dial.radius(m)), size)
            .expand(reach);
        let under = |v: &[egui::Pos2]| v.iter().filter(|p| label.contains(**p)).count();
        (under(points), under(lines))
    };
    if !round {
        return [bearing, bearing + half, bearing - half]
            .into_iter()
            .find(|&d| covered(d) == (0, 0))
            .unwrap_or(bearing + half);
    }
    let step = half / 2.0;
    let steps = (360.0 / step) as i32 / 2;
    (0..=steps)
        .flat_map(|k| [bearing + f64::from(k) * step, bearing - f64::from(k) * step])
        .min_by_key(|&d| covered(d))
        .unwrap_or(bearing)
}

/// Core's fit round the dial: the mean as a dotted ring, the wave in
/// grey, and its fastest hour as a line from the centre, named, once the
/// wave is clear of the noise.
pub(super) fn dial_wave(
    painter: &egui::Painter,
    dial: &Dial,
    (f, mean): (&PoiseFit, Option<f64>),
    (pal, dashed, named): (&theme::Palette, bool, bool),
) {
    let steps = DIAL_STEPS as usize;
    let ring_r = dial.radius(mean.unwrap_or(f.wave.mean.value));
    let ring: Vec<egui::Pos2> = (0..=steps)
        .map(|i| dial.at(360.0 * i as f64 / f64::from(DIAL_STEPS), ring_r))
        .collect();
    let dotted = egui::Stroke::new(1.0_f32, pal.text_secondary);
    painter.extend(egui::Shape::dashed_line(&ring, dotted, 1.0, 3.0));
    let wave: Vec<egui::Pos2> = f
        .curve(steps)
        .into_iter()
        .map(|(d, r)| dial.at(d, dial.radius(r)))
        .collect();
    wave_line(painter, &wave, dashed, pal);
    if !f.wave_clear {
        return;
    }
    let (peak, top) = f.fastest();
    let tip = dial.at(peak, dial.radius(top));
    fastest_line(painter, [dial.centre, tip], dashed, pal);
    // Two tests: their lines name the fastest hours (spec 2.4).
    if !named {
        return;
    }
    // Named inside its point, beside the line, with a leader to the
    // point, on a plate of the window at 80%: clear of the hour's name
    // past the ring (Hugh on #1772).
    let out = (tip - dial.centre).normalized();
    let side = Vec2::new(-out.y, out.x);
    let align = egui::Align2([
        lean(side.x, egui::Align::Min, egui::Align::Max),
        lean(side.y, egui::Align::Min, egui::Align::Max),
    ]);
    let galley = painter.layout_no_wrap(
        poise_picture::fastest_name_in(peak, super::position::names(painter.ctx())),
        egui::FontId::proportional(11.0),
        pal.text,
    );
    let at = tip - out * (DOT_R + galley.size().y) + side * DOT_R * 2.0;
    let rect = align.anchor_size(at, galley.size());
    painter.line_segment(
        [tip - out * DOT_R, rect.expand(BACKING).clamp(tip)],
        egui::Stroke::new(1.0_f32, pal.text_secondary),
    );
    painter.rect_filled(
        rect.expand(BACKING),
        BACKING,
        pal.window.gamma_multiply(0.8),
    );
    painter.galley(rect.min, galley, pal.text);
}

/// Which way a label leans off a line pointing `d` along one axis: past
/// its end when the line leans that way, centred when it barely does.
pub(super) fn lean(d: f32, plus: egui::Align, minus: egui::Align) -> egui::Align {
    if d > LEAN {
        plus
    } else if d < -LEAN {
        minus
    } else {
        egui::Align::Center
    }
}

/// A measured point in the rate's colour, with its ± (`half`, points
/// from the dot to the bar's end) as a bar through it; `hollow` for the
/// fuller of two tests (#2672), a ring on the pane's colour.
pub(super) fn point_drawn(
    painter: &egui::Painter,
    p: egui::Pos2,
    half: Option<f32>,
    hollow: bool,
    pal: &theme::Palette,
) {
    if let Some(h) = half {
        painter.line_segment(
            [p - Vec2::new(0.0, h), p + Vec2::new(0.0, h)],
            egui::Stroke::new(BAR_W, pal.trace_rate),
        );
    }
    if hollow {
        painter.circle(
            p,
            DOT_R,
            pal.card,
            egui::Stroke::new(1.8_f32, pal.trace_rate),
        );
    } else {
        painter.circle(
            p,
            DOT_R,
            pal.trace_rate,
            egui::Stroke::new(1.5_f32, pal.card),
        );
    }
}

/// The line to a wave's fastest hour, grey, solid or dashed.
pub(super) fn fastest_line(
    painter: &egui::Painter,
    line: [egui::Pos2; 2],
    dashed: bool,
    pal: &theme::Palette,
) {
    let stroke = egui::Stroke::new(1.2_f32, pal.text_secondary);
    if dashed {
        painter.extend(egui::Shape::dashed_line(&line, stroke, WAVE_DASH, WAVE_GAP));
    } else {
        painter.line_segment(line, stroke);
    }
}

/// The dial's rings at the scale's round rates, with their numbers, and
/// a spoke and name for each upright hour.
/// `numbers`: the bearing the rings' rates go on, and the mean ring's
/// radius, whose name goes there too, so a rate that would sit on it is
/// left out.
pub(super) fn dial_grid(
    painter: &egui::Painter,
    dial: &Dial,
    pal: &theme::Palette,
    (numbers, lit): (Option<(f64, Option<f32>)>, Option<f64>),
    keep_off: &[egui::Rect],
) {
    let small = egui::FontId::proportional(11.0);
    let grid = egui::Stroke::new(1.0_f32, pal.separator);
    // The hours as the positions are named: "12H", or "6 Down" (#2940).
    let chosen = super::position::names(painter.ctx());
    let (n_hours, hour_step) = hours();
    let names: Vec<(f64, std::sync::Arc<egui::Galley>)> = (0..n_hours)
        .map(|i| {
            let deg = i as f64 * hour_step;
            let galley =
                painter.layout_no_wrap(hour_short_in(deg, chosen), small.clone(), pal.text);
            (deg, galley)
        })
        .collect();
    // Each name with its clear gap round it: turned, a number on a
    // level bearing would otherwise sit against one (Hugh 136).
    let mut name_boxes: Vec<egui::Rect> = names
        .iter()
        .map(|(deg, g)| hour_name_box(dial, *deg, g.size()).expand(NAME_CLEAR))
        .collect();
    name_boxes.extend_from_slice(keep_off);
    let (lo, hi, step) = dial.scale;
    let n = ((hi - lo) / step).round() as i64;
    for k in 0..=n {
        let v = lo + k as f64 * step;
        let r = dial.radius(v);
        painter.circle_stroke(dial.centre, r, grid);
        let Some((bearing, mean_r)) = numbers else {
            continue;
        };
        if mean_r.is_some_and(|m| (m - r).abs() < LABEL_H) {
            continue;
        }
        // Each ring's rate on the slowest point's bearing, inside the
        // wave, on the pane's background (Hugh, #1499); left out where it
        // would touch an hour's name (#1530), a point or the mean's name.
        let text = chart_scale::axis_number(v, step);
        let size = painter
            .layout_no_wrap(text.clone(), small.clone(), pal.text)
            .size();
        // Clear of the numbers placed too: turned, the bearing can run
        // near level, and each backing would cover the next (Walter 174).
        if !clear_of(dial.at(bearing, r), size, &name_boxes) {
            continue;
        }
        name_boxes.push(
            egui::Align2::CENTER_CENTER
                .anchor_size(dial.at(bearing, r), size)
                .expand(BACKING),
        );
        backed(
            painter,
            dial.at(bearing, r),
            egui::Align2::CENTER_CENTER,
            &text,
            pal,
        );
    }
    for (i, (deg, galley)) in names.into_iter().enumerate() {
        let half = i % 2 == 1;
        let ink = if half {
            pal.text_tertiary
        } else {
            pal.text_secondary
        };
        let spoke = [dial.centre, dial.at(deg, dial.outer)];
        let name_at = hour_name_box(dial, deg, galley.size()).min;
        if half {
            painter.extend(egui::Shape::dashed_line(&spoke, grid, 2.0, 3.0));
        } else {
            painter.line_segment(spoke, grid);
        }
        if lit == Some(deg) {
            // Out along its spoke by the lit box's margin and a little
            // more, so the box keeps clear of the crown (Walter 171).
            let out = (dial.at(deg, dial.outer) - dial.centre).normalized() * LIT_OUT;
            crate::position_lanes::lit_galley(painter, name_at + out, galley, pal);
        } else {
            painter.galley(name_at, galley, ink);
        }
    }
    // A dial stop being read, between the hours named: its own name, lit,
    // out along its bearing as a lit hour's is.
    if let Some((deg, name)) = lit.and_then(|d| Some((d, dial_stop_name(d, chosen)?))) {
        let galley = painter.layout_no_wrap(name.to_owned(), small, ON_TEAL);
        let name_at = hour_name_box(dial, deg, galley.size()).min;
        let out = (dial.at(deg, dial.outer) - dial.centre).normalized() * LIT_OUT;
        crate::position_lanes::lit_galley(painter, name_at + out, galley, pal);
    }
}

/// How far a lit hour name moves out along its spoke, points: past its
/// teal box's margin, so the box clears the crown and the lugs.
pub(super) const LIT_OUT: f32 = 5.0;

/// Where the name of the stop whose hour at the top is `deg`, of `size`,
/// sits round the dial: beside the hour it is drawn at ([`Dial::at`]).
pub(super) fn hour_name_box(dial: &Dial, deg: f64, size: Vec2) -> egui::Rect {
    // Past the case where it would cover the name (3H past the crown, the
    // 45° stops clear of the lugs and guards); else just out of the ring.
    let r = poise_case::label_r(deg + dial.from_top, f64::from(dial.outer))
        .map_or(dial.outer + HOUR_OUT, |r| r as f32);
    egui::Align2::CENTER_CENTER.anchor_size(dial.at(deg, r), size)
}

/// Whether a label of `size` centred `at`, with its backing, keeps off
/// every box in `others`.
pub(super) fn clear_of(at: egui::Pos2, size: Vec2, others: &[egui::Rect]) -> bool {
    let label = egui::Align2::CENTER_CENTER
        .anchor_size(at, size)
        .expand(BACKING);
    !others.iter().any(|o| o.intersects(label))
}
