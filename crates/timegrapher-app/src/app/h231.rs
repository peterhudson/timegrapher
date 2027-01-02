//! Throwaway design drawing (#3064), never merged.
use crate::{guided, theme};
use eframe::egui;
use egui::{pos2, vec2, Color32, Rect, RichText, Vec2};

pub(crate) fn on(k: &str) -> bool {
    std::env::var("OTG_H231").is_ok_and(|v| v.split(',').any(|w| w == k))
}
pub(crate) fn any() -> bool {
    std::env::var("OTG_H231").is_ok_and(|v| !v.is_empty())
}
#[derive(Clone)]
struct P { name: String, u: [f32; 3], v: f32, w: f32, amp: f32, has: bool, order: usize }

const SIX: [&str; 6] = ["Dial Up", "Dial Down", "6 Down", "9 Down", "12 Down", "3 Down"];
fn points() -> Vec<P> {
    let run = (1..50).find(|n| on(&format!("run{n}")));
    let mut ps: Vec<P> = include_str!("h231.txt").lines().map(|l| {
        let f: Vec<&str> = l.split('|').collect();
        let g = |i: usize| f[i].parse::<f32>().unwrap();
        P { name: f[0].into(), u: [g(1), g(2), g(3)], v: g(4), w: g(5), amp: g(6), has: true, order: 0 }
    }).collect();
    if let Some(n) = run {
        // A short walk from tile to tile, as the animation went.
        let (mut at, mut left) = (0usize, (0..ps.len()).collect::<Vec<_>>());
        for k in 0..ps.len() {
            left.retain(|&i| i != at);
            ps[at].order = k;
            ps[at].has = k + 1 < n;
            if let Some(&i) = left.iter().max_by(|&&a, &&b| dot(ps[a].u, ps[at].u).total_cmp(&dot(ps[b].u, ps[at].u))) { at = i; }
        }
        ps.sort_by_key(|p| p.order);
    } else {
        let six = |p: &P| SIX.iter().position(|s| *s == p.name).unwrap_or(9);
        ps.sort_by(|a, b| six(a).cmp(&six(b)).then(b.v.total_cmp(&a.v)));
    }
    if on("six") { ps.retain(|p| SIX.contains(&p.name.as_str())); }
    ps
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }

const MEAN: f32 = 9.31;
const SPAN: f32 = 8.0;
const STOPS: [[f32; 3]; 7] = [[24., 79., 160.], [70., 140., 222.], [158., 194., 236.], [239., 239., 239.], [244., 172., 164.], [230., 80., 78.], [166., 26., 36.]];
fn colour(v: f32) -> [f32; 3] {
    let t = (((v - MEAN) / SPAN + 1.0) / 2.0).clamp(0.0, 1.0) * 6.0;
    let i = (t as usize).min(5);
    let f = t - i as f32;
    std::array::from_fn(|k| STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * f)
}
fn smooth(ps: &[P], u: [f32; 3]) -> f32 {
    let s: f32 = 2.2 / (50f32).sqrt();
    MEAN + ps.iter().map(|p| { let d2 = 2.0 - 2.0 * dot(u, p.u); p.w * (-d2 / (2.0 * s * s)).exp() }).sum::<f32>()
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind { Ball, Globe, Map }

/// Right, up and toward the viewer, in the watch's axes.
type View = [[f32; 3]; 3];
fn view(yaw: f32, pitch: f32) -> View {
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    // Yaw 0: 6 Down toward the viewer, Dial Up at the top, 9 Down left.
    let d0 = [-sy, cy, 0.0];
    let right = [-cy, -sy, 0.0];
    let d = [d0[0] * cp, d0[1] * cp, sp];
    let up = [-d0[0] * sp, -d0[1] * sp, cp];
    [right, up, d]
}
fn back(v: &View, x: f32, y: f32) -> Option<[f32; 3]> {
    let r2 = x * x + y * y;
    (r2 <= 1.0).then(|| { let z = (1.0 - r2).sqrt(); std::array::from_fn(|k| x * v[0][k] + y * v[1][k] + z * v[2][k]) })
}
fn moll(u: [f32; 3]) -> (f32, f32) {
    let lat = u[2].clamp(-1.0, 1.0).asin();
    let lon = -u[0].atan2(u[1]);
    let mut t = lat;
    for _ in 0..30 { let f = 2.0 * t + (2.0 * t).sin() - std::f32::consts::PI * lat.sin(); let g = 2.0 + 2.0 * (2.0 * t).cos(); if g.abs() < 1e-5 { break; } t -= f / g; }
    (lon / std::f32::consts::PI * t.cos(), t.sin())
}
fn unmoll(x: f32, y: f32) -> Option<[f32; 3]> {
    if x * x + y * y > 1.0 { return None; }
    let t = y.asin();
    let lat = ((2.0 * t + (2.0 * t).sin()) / std::f32::consts::PI).clamp(-1.0, 1.0).asin();
    let lon = std::f32::consts::PI * x / t.cos().max(1e-4);
    Some([-lon.sin() * lat.cos(), lon.cos() * lat.cos(), lat.sin()])
}

fn paint(kind: Kind, ps: &[P], v: &View, w: usize, h: usize, grey: [f32; 3], seam: [f32; 3], picked: Option<usize>) -> egui::ColorImage {
    let mut px = vec![Color32::TRANSPARENT; w * h];
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let spots = ps.len() < 20;
    for j in 0..h {
        for i in 0..w {
            let (x, y) = ((i as f32 + 0.5 - hw) / (hw - 1.0), -(j as f32 + 0.5 - hh) / (hh - 1.0));
            let r = (x * x + y * y).sqrt();
            let edge = ((1.0 - r) * hh + 0.5).clamp(0.0, 1.0);
            if edge <= 0.0 { continue; }
            let k = if r > 0.9995 { 0.9995 / r } else { 1.0 };
            let (x, y) = (x * k, y * k);
            let u = if kind == Kind::Map { unmoll(x, y) } else { back(v, x, y) };
            let Some(u) = u else { continue };
            let mut c = if kind != Kind::Ball { colour(smooth(ps, u)) } else {
                let (mut a, mut b) = ((usize::MAX, -2.0f32), (usize::MAX, -2.0f32));
                for (n, p) in ps.iter().enumerate() {
                    let d = dot(u, p.u);
                    if d > a.1 { b = a; a = (n, d); } else if d > b.1 { b = (n, d); }
                }
                let p = &ps[a.0];
                if spots {
                    let ang = a.1.clamp(-1.0, 1.0).acos();
                    let e = ((0.244 - ang) * hh * 0.9 + 0.5).clamp(0.0, 1.0);
                    let c = colour(p.v);
                    std::array::from_fn(|k| grey[k] + (c[k] - grey[k]) * e)
                } else {
                    let q = &ps[b.0];
                    let gap = ((p.u[0] - q.u[0]).powi(2) + (p.u[1] - q.u[1]).powi(2) + (p.u[2] - q.u[2]).powi(2)).sqrt();
                    let px_d = (a.1 - b.1) / gap * hh;
                    let hot = picked == Some(a.0);
                    let wide = if hot { 3.5 } else { 1.3 };
                    let e = (px_d - wide + 0.5).clamp(0.0, 1.0);
                    let c = if p.has { colour(p.v) } else { grey };
                    let s = if hot { [20.0; 3] } else { seam };
                    std::array::from_fn(|k| s[k] + (c[k] - s[k]) * e)
                }
            };
            if kind != Kind::Map {
                // A little darker toward the edge, so it looks round.
                let z = (1.0 - (x * x + y * y)).max(0.0).sqrt();
                let m = 0.80 + 0.20 * z.powf(0.6);
                for k in &mut c { *k *= m; }
            }
            px[j * w + i] = Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, (edge * 255.0) as u8);
        }
    }
    egui::ColorImage::new([w, h], px)
}

fn tag(ui: &egui::Ui, at: egui::Pos2, words: &str, strong: bool, keep: Rect, taken: &mut Vec<Rect>) {
    let pal = theme::pal(ui);
    let font = if strong { theme::semibold(12.5) } else { egui::FontId::proportional(12.5) };
    let g = ui.fonts_mut(|f| f.layout_no_wrap(words.into(), font, pal.text));
    let size = g.size() + vec2(8.0, 2.0);
    for dy in [-16.0, 16.0, -34.0, 34.0] {
        let mut r = Rect::from_center_size(at + vec2(0.0, dy), size);
        r = r.translate(vec2((keep.left() - r.left()).max(0.0) - (r.right() - keep.right()).max(0.0), (keep.top() - r.top()).max(0.0) - (r.bottom() - keep.bottom()).max(0.0)));
        if taken.iter().any(|t| t.intersects(r)) { continue; }
        ui.painter().rect_filled(r, 3.0, pal.raised.gamma_multiply(0.88));
        ui.painter().galley(r.min + vec2(4.0, 1.0), g, pal.text);
        taken.push(r);
        return;
    }
}
fn mark(ui: &egui::Ui, at: egui::Pos2, big: bool) {
    let p = ui.painter();
    if big { p.circle(at, 4.5, Color32::from_gray(30), egui::Stroke::new(1.8_f32, Color32::WHITE)); } else { p.circle_filled(at, 1.8, Color32::from_gray(40)); }
}
fn sd(v: f32) -> String { format!("{v:+.1}").replace('-', "\u{2212}") }

fn picture(ui: &mut egui::Ui, kind: Kind, ps: &[P], side: f32, yawp: (f32, f32), hot: &mut Option<usize>) {
    let pal = theme::pal(ui);
    let size = if kind == Kind::Map { vec2(side, side / 2.0) } else { Vec2::splat(side) };
    let (outer, resp) = ui.allocate_exact_size(size + vec2(8.0, 44.0), egui::Sense::click_and_drag());
    let rect = Rect::from_min_size(outer.min + vec2(4.0, 22.0), size);
    let id = ui.id().with(("h231", kind as u8, yawp.0 as i32, yawp.1 as i32));
    let (mut yaw, mut pitch) = ui.data(|d| d.get_temp(id)).unwrap_or(yawp);
    if kind != Kind::Map && resp.dragged() {
        let d = resp.drag_delta() / side * 115.0;
        yaw += d.x; pitch = (pitch + d.y).clamp(-90.0, 90.0);
        ui.data_mut(|m| m.insert_temp(id, (yaw, pitch)));
    }
    let v = view(yaw, pitch);
    let c = |c: Color32| [c.r() as f32, c.g() as f32, c.b() as f32];
    let dark = ui.visuals().dark_mode;
    let (grey, seam) = if dark { ([70.0, 73.0, 79.0], [44.0, 46.0, 52.0]) } else { ([205.0, 208.0, 214.0], [120.0, 124.0, 132.0]) };
    let _ = c;
    if let Some(at) = resp.hover_pos() {
        let (x, y) = ((at.x - rect.center().x) / size.x * 2.0, -(at.y - rect.center().y) / size.y * 2.0);
        let u = if kind == Kind::Map { unmoll(x, y) } else { back(&v, x, y) };
        if let Some(u) = u {
            let near = ps.iter().enumerate().max_by(|a, b| dot(u, a.1.u).total_cmp(&dot(u, b.1.u))).map(|(i, _)| i);
            if let Some(i) = near {
                *hot = Some(i);
                let p = &ps[i];
                let words = if kind == Kind::Ball || dot(u, p.u) > 0.995 {
                    if p.has { format!("{}\n{} s/d, {:.0}°", p.name, sd(p.v), p.amp) } else { format!("{}\nNot measured yet", p.name) }
                } else { format!("About {} s/d, between measured positions\nNearest: {}, {} s/d", sd(smooth(ps, u)), p.name, sd(p.v)) };
                resp.clone().on_hover_text_at_pointer(words);
            }
        }
    }
    let now = hot.or(ps.iter().position(|p| !p.has));
    let img = paint(kind, ps, &v, size.x as usize, size.y as usize, grey, seam, now);
    let tex = ui.ctx().load_texture(format!("{id:?}"), img, egui::TextureOptions::LINEAR);
    ui.painter().image(tex.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    ui.data_mut(|d| d.insert_temp(id.with("tex"), tex));
    let at = |u: [f32; 3]| -> Option<egui::Pos2> {
        let (x, y) = if kind == Kind::Map { moll(u) } else {
            if dot(u, v[2]) < 0.06 { return None; }
            (dot(u, v[0]), dot(u, v[1]))
        };
        Some(rect.center() + vec2(x * size.x / 2.0, -y * size.y / 2.0))
    };
    let mut taken = vec![];
    let six = on("six");
    let done: Vec<&P> = ps.iter().filter(|p| p.has).collect();
    let fast = done.iter().max_by(|a, b| a.v.total_cmp(&b.v));
    let slow = done.iter().min_by(|a, b| a.v.total_cmp(&b.v));
    if kind == Kind::Map { for p in ps { if let Some(a) = at(p.u) { mark(ui, a, false); } } }
    if !six && done.len() == ps.len() {
        for (w, p) in [("Fastest", fast), ("Slowest", slow)] {
            if let Some((p, a)) = p.and_then(|p| at(p.u).map(|a| (p, a))) { mark(ui, a, true); tag(ui, a, &format!("{w} {}", sd(p.v)), true, outer, &mut taken); }
        }
    }
    for p in ps.iter().filter(|p| SIX.contains(&p.name.as_str())) {
        if let Some(a) = at(p.u) {
            if kind != Kind::Map && !six { mark(ui, a, false); }
            let words = if six { format!("{} {}", p.name, sd(p.v)) } else { p.name.clone() };
            tag(ui, a, &words, false, outer, &mut taken);
            if kind == Kind::Map && p.name == "12 Down" { tag(ui, pos2(if a.x < rect.center().x { rect.right() } else { rect.left() }, a.y), &words, false, outer, &mut taken); }
        }
    }
    let _ = pal;
}

fn key(ui: &mut egui::Ui, w: f32, whole: f32) {
    let pal = theme::pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(whole, 34.0), egui::Sense::hover());
    let bar = Rect::from_min_size(pos2(r.center().x - w / 2.0, r.top() + 2.0), vec2(w, 12.0));
    let n = 120;
    for i in 0..n {
        let c = colour(MEAN - SPAN + 2.0 * SPAN * (i as f32 + 0.5) / n as f32);
        let x0 = bar.left() + w * i as f32 / n as f32;
        ui.painter().rect_filled(Rect::from_min_max(pos2(x0, bar.top()), pos2(x0 + w / n as f32 + 0.6, bar.bottom())), 0.0, Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8));
    }
    let f = egui::FontId::proportional(12.5);
    use egui::Align2 as A;
    let p = ui.painter();
    p.text(pos2(bar.left() - 8.0, bar.center().y), A::RIGHT_CENTER, "Slower", f.clone(), pal.text_secondary);
    p.text(pos2(bar.right() + 8.0, bar.center().y), A::LEFT_CENTER, "Faster", f.clone(), pal.text_secondary);
    for (t, v) in [(0.0, MEAN - SPAN), (0.5, MEAN), (1.0, MEAN + SPAN)] {
        let s = if t == 0.5 { format!("{} s/d", sd(v)) } else { sd(v) };
        p.text(pos2(bar.left() + w * t, bar.bottom() + 3.0), A::CENTER_TOP, s, f.clone(), pal.text_secondary);
    }
}

const NAME_W: f32 = 200.0;
fn name_cell(ui: &mut egui::Ui, words: &str, strong: bool, c: Color32) {
    let size = vec2(NAME_W, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        let t = RichText::new(words).color(c);
        ui.label(if strong { t.strong() } else { t });
    });
}
fn table(ui: &mut egui::Ui, ps: &[P], hot: Option<usize>) {
    let pal = theme::pal(ui);
    let six = on("six");
    let running = ps.iter().any(|p| !p.has);
    let n = ps.len();
    ui.label(RichText::new("This Test").strong().color(pal.text));
    let rate_ink = pal.text;
    egui::Grid::new("h231 table").spacing([guided::GAP, 2.0]).show(ui, |ui| {
        name_cell(ui, "Position", false, pal.text_secondary);
        for (h, u) in [("Rate", "s/d"), ("From Average", "s/d"), ("Amplitude", "°")] { guided::column_head(ui, 88.0, h, u, ""); }
        ui.end_row();
        let done: Vec<&P> = ps.iter().filter(|p| p.has).collect();
        let avg = if six { 10.57 } else { MEAN };
        let row = |ui: &mut egui::Ui, a: &str, b: String, c: String, d: String, s: bool, ink: Color32| {
            name_cell(ui, a, s, ink);
            for t in [b, c, d] { guided::right_in(ui, 88.0, t, s, ink); }
            ui.end_row();
        };
        let mean_amp = done.iter().map(|p| p.amp).sum::<f32>() / done.len() as f32;
        let big = done.iter().map(|p| p.v).fold(f32::MIN, f32::max) - done.iter().map(|p| p.v).fold(f32::MAX, f32::min);
        let sums = |ui: &mut egui::Ui| {
            if running { return; }
            row(ui, if six { "Average" } else { "Average Over the Sphere" }, sd(avg), String::new(), format!("{mean_amp:.0}"), true, rate_ink);
            if !six { row(ui, "Average of the Usual Six", "+10.6".into(), "+1.3".into(), String::new(), true, rate_ink); }
            row(ui, "Largest Difference", format!("{big:.1}"), String::new(), String::new(), true, rate_ink);
        };
        if !six { sums(ui); }
        for (i, p) in ps.iter().enumerate() {
            if hot == Some(i) {
                let r = Rect::from_min_size(ui.cursor().min - vec2(4.0, 1.0), vec2(NAME_W + 3.0 * (88.0 + guided::GAP) + 8.0, ui.spacing().interact_size.y + 2.0));
                ui.painter().rect_filled(r, 3.0, pal.accent.gamma_multiply(0.16));
            }
            if p.has { row(ui, &p.name, sd(p.v), sd(p.v - avg), format!("{:.0}", p.amp), false, pal.text); }
            else { row(ui, &p.name, "—".into(), "—".into(), "—".into(), false, pal.text_tertiary); }
        }
        if six { sums(ui); }
    });
    let _ = n;
}

pub(crate) fn pane(ui: &mut egui::Ui) {
    let pal = theme::pal(ui);
    let ps = points();
    let six = on("six");
    let mut kind = ui.data(|d| d.get_temp(egui::Id::new("h231k"))).unwrap_or(if on("map") { Kind::Map } else if on("globe") { Kind::Globe } else { Kind::Ball });
    let hid = egui::Id::new("h231hot");
    let mut hot: Option<usize> = ui.data(|d| d.get_temp(hid)).flatten();
    let was = hot;
    hot = None;
    let running = ps.iter().filter(|p| p.has).count() < ps.len();
    let was = if running { was.or(ps.iter().position(|p| !p.has)) } else { was };
    let run = ps.iter().filter(|p| p.has).count() + 1;
    if running {
        ui.horizontal(|ui| {
            let p = &ps[run - 1];
            ui.label(RichText::new(format!("{}", p.name)).font(theme::semibold(16.0)).color(pal.text));
            ui.label(RichText::new("Measuring, 42 s").color(pal.text_secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("First visits: {run} of {}    About 2 h 30 min left", ps.len())).color(pal.text_secondary));
            });
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 3.0, pal.control);
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * run as f32 / 2.0 / ps.len() as f32, 6.0)), 3.0, pal.accent);
        ui.add_space(8.0);
    }
    let avail = ui.available_size();
    let tw = NAME_W + 3.0 * (88.0 + guided::GAP) + 16.0;
    let views = |ui: &mut egui::Ui, kind: &mut Kind| {
        ui.add_enabled_ui(true, |ui| {
            theme::segmented(ui, kind, &[
                (Kind::Ball, "Ball", "Every position its own tile, in its measured rate"),
                (Kind::Globe, "Globe", "The rate worked out between the measured positions. Drag to turn it."),
                (Kind::Map, "Map", "The whole globe laid flat, every part at its true size"),
            ]);
        });
    };
    if on("B") && avail.x > tw + 900.0 {
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(tw, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                theme::scroll(egui::ScrollArea::vertical()).auto_shrink([false, false]).show(ui, |ui| table(ui, &ps, was));
            });
            ui.add_space(16.0);
            let room = vec2(avail.x - tw - 32.0, avail.y);
            // The map beside the ball over the globe, as large as both ways allow.
            let s = ((room.y - 60.0 - 88.0) / 2.0).min((room.x - 40.0) / 3.4).floor();
            let m = (room.x - s - 40.0).min((room.y - 110.0) * 2.0).floor();
            ui.vertical(|ui| {
                ui.set_width(room.x);
                ui.horizontal_top(|ui| {
                    ui.add_space(((room.x - s - m - 40.0) / 2.0).max(0.0));
                    ui.vertical(|ui| {
                        picture(ui, Kind::Ball, &ps, s, (-30.0, 22.0), &mut hot);
                        picture(ui, Kind::Globe, &ps, s, (-30.0, 22.0), &mut hot);
                    });
                    ui.add_space(16.0);
                    ui.vertical(|ui| {
                        ui.add_space(((2.0 * s + 88.0 - m / 2.0 - 78.0) / 2.0).max(0.0));
                        picture(ui, Kind::Map, &ps, m, (0.0, 0.0), &mut hot);
                        key(ui, 320.0, m);
                    });
                });
            });
        });
    } else {
        let wide = avail.x > tw + 340.0;
        let right = |ui: &mut egui::Ui, room: Vec2, kind: &mut Kind, hot: &mut Option<usize>| {
            ui.vertical(|ui| {
                ui.set_width(room.x);
                ui.horizontal(|ui| {
                    if !six { views(ui, kind); }
                });
                let k = if six { Kind::Ball } else { *kind };
                let side = if k == Kind::Map { (room.x - 8.0).min((room.y - 120.0) * 2.0) } else { (room.x - 8.0).min(room.y - 120.0) };
                let yp = if on("run22") { (20.0, 25.0) } else { (-30.0, 22.0) };
                ui.vertical_centered(|ui| picture(ui, k, &ps, side.max(200.0).floor(), yp, hot));
                key(ui, (room.x - 130.0).min(320.0), room.x);
            });
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(tw, avail.y), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    theme::scroll(egui::ScrollArea::vertical()).auto_shrink([false, false]).show(ui, |ui| table(ui, &ps, was));
                });
                ui.add_space(16.0);
                let room = vec2(avail.x - tw - 32.0, avail.y);
                right(ui, room, &mut kind, &mut hot);
            });
        } else {
            theme::scroll(egui::ScrollArea::vertical()).auto_shrink([false, false]).show(ui, |ui| {
                right(ui, vec2(avail.x - 16.0, avail.y.clamp(320.0, 460.0)), &mut kind, &mut hot);
                table(ui, &ps, was);
            });
        }
    }
    ui.data_mut(|d| { d.insert_temp(hid, hot); d.insert_temp(egui::Id::new("h231k"), kind); });
    if hot != was { ui.ctx().request_repaint(); }
}
