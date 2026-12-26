//! The STFT Map and Wavelet Map panes' maps: a series' size at each period
//! (up, on a log scale, longest at the top) and time of the take
//! (across), from core `timefreq`, as a heatmap in viridis. A cell nothing
//! was read for (a gap, a window with a missing reading, the wavelet's
//! cone at a stretch's ends) is left empty: the card shows through.

use crate::export;
use crate::marks::{self, Rank};
use crate::steady::{wheel_lines, Marks, Turn, WheelLine};
use crate::strength;
use crate::theme;
use eframe::egui::{self, Color32, RichText, Vec2};
use egui_plot::{LineStyle, Plot};
use std::sync::Arc;
use timegrapher_core::library::length_text;
use timegrapher_core::steadiness::unit_after;
use timegrapher_core::timefreq::{size_number, TimeFrequency};

pub use timegrapher_core::timefreq::Scale;

/// Viridis at `t`, 0 to 1 (clamped), from the core's table.
pub fn viridis(t: f32) -> Color32 {
    let c = timegrapher_core::palette::viridis(t);
    Color32::from_rgb(c.r, c.g, c.b)
}

/// The time colour map at `t`, 0 to 1, in the dark theme or the light:
/// core's [`time_colour`](timegrapher_core::palette::time_colour), for
/// every mark coloured by its time.
pub fn time_colour(dark: bool, t: f32) -> Color32 {
    let c = timegrapher_core::palette::time_colour(t, dark);
    Color32::from_rgb(c.r, c.g, c.b)
}

/// The map's cells, one column per slot of time `dt` from the first
/// column's: `(t0, dt, columns)`. Columns that aren't there (a window
/// left out) leave their slot empty.
fn slots(m: &TimeFrequency) -> Option<(f64, f64, usize)> {
    let t = &m.t_s;
    let t0 = *t.first()?;
    let dt = m.hop_s.unwrap_or_else(|| {
        let mut d: Vec<f64> = t
            .windows(2)
            .map(|w| w[1] - w[0])
            .filter(|d| *d > 0.0)
            .collect();
        d.sort_by(f64::total_cmp);
        d.first().copied().unwrap_or(1.0)
    });
    if dt.is_nan() || dt <= 0.0 {
        return None;
    }
    let last = *t.last()?;
    Some((t0, dt, ((last - t0) / dt).round() as usize + 1))
}

/// The map's picture, a pixel a cell, the longest period on the top row;
/// an empty cell is clear.
pub fn image(m: &TimeFrequency, scale: Scale) -> Option<egui::ColorImage> {
    let (t0, dt, w) = slots(m)?;
    let h = m.period_s.len();
    if h == 0 || w == 0 {
        return None;
    }
    let mut px = vec![Color32::TRANSPARENT; w * h];
    for (t, col) in m.t_s.iter().zip(&m.values) {
        let x = ((t - t0) / dt).round() as usize;
        if x >= w {
            continue;
        }
        for (y, v) in col.iter().enumerate().take(h) {
            if v.is_finite() {
                px[y * w + x] = viridis(scale.at(*v));
            }
        }
    }
    Some(egui::ColorImage::new([w, h], px))
}

/// The value under the plot point `(t, log10 period)`: its column's time,
/// its row's period and its size (`None` where nothing was read).
fn cell(m: &TimeFrequency, t: f64, lp: f64) -> Option<(f64, f64, Option<f64>)> {
    let (t0, dt, _) = slots(m)?;
    let (j, &tc) = m
        .t_s
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - t).abs().total_cmp(&(b.1 - t).abs()))?;
    if (tc - t).abs() > dt / 2.0 + 1e-9 || t < t0 - dt / 2.0 {
        return None;
    }
    let half = row_half(m)?;
    let (i, &p) = m.period_s.iter().enumerate().min_by(|a, b| {
        (a.1.log10() - lp)
            .abs()
            .total_cmp(&(b.1.log10() - lp).abs())
    })?;
    if (p.log10() - lp).abs() > half + 1e-9 {
        return None;
    }
    let v = m.values.get(j)?.get(i).copied().filter(|v| v.is_finite());
    Some((tc, p, v))
}

/// Half a row's height, in log10 seconds.
fn row_half(m: &TimeFrequency) -> Option<f64> {
    let p = &m.period_s;
    let (a, b) = (p.first()?, p.last()?);
    if p.len() < 2 {
        return Some(0.05);
    }
    Some((a.log10() - b.log10()).abs() / (p.len() - 1) as f64 / 2.0)
}

/// A size in the map's unit: "0.12 ms", "3.1°".
pub fn size_text(m: &TimeFrequency, v: f64) -> String {
    let (gap, unit) = unit_after(m.unit);
    format!("{}{gap}{unit}", size_number(v))
}

/// What the map's colour measures: the swing of the series at each
/// period. The rate's map holds the timing's swing, in ms.
fn measure_name(m: &TimeFrequency) -> &'static str {
    match m.series {
        "rate" => "Timing Swing",
        "amplitude" => "Amplitude Swing",
        "beat_error" => "Beat Error Swing",
        _ => "Swing",
    }
}

/// The key's title, with the unit its numbers are in: "Timing Swing (ms)",
/// or "(dB)" on the dB scale, whose top end then gives its size with its
/// unit (Walter's walk of #1152).
pub fn key_title(m: &TimeFrequency, log: bool) -> String {
    let unit = if log { "dB" } else { unit_after(m.unit).1 };
    format!("{} ({unit})", measure_name(m))
}

/// The map's picture as a texture, made again only when the map or its
/// scale changes, its cells kept for an SVG of the pane
/// ([`export::with_cells`]).
fn texture(
    ui: &egui::Ui,
    id: egui::Id,
    m: &TimeFrequency,
    scale: Scale,
) -> Option<egui::TextureHandle> {
    let key = egui::Id::new((id, "tf texture"));
    let stamp = (
        m.t_s.len(),
        m.t_s.last().map(|t| t.to_bits()),
        scale.hi.to_bits(),
        scale.lo.to_bits(),
        scale.log,
    );
    let stamp = format!("{stamp:?}");
    let cached = ui.data(|d| d.get_temp::<(String, egui::TextureHandle)>(key));
    let replaced = match cached {
        Some((s, t)) if s == stamp => return Some(t),
        replaced => replaced,
    };
    let img = Arc::new(image(m, scale)?);
    let t = ui.ctx().load_texture(
        format!("{key:?}"),
        img.clone(),
        egui::TextureOptions::NEAREST,
    );
    ui.data_mut(|d| {
        if let Some((_, old)) = replaced {
            d.remove::<Arc<egui::ColorImage>>(export::picture_id(old.id()));
        }
        d.insert_temp(export::picture_id(t.id()), img);
        d.insert_temp(key, (stamp, t.clone()));
    });
    Some(t)
}

/// Draw map `m` with `base` (the pane's plot, its axes still to set),
/// over the session's `0..upto_s`, with the wheels' turns and meshes marked across
/// it and a key under it.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut egui::Ui,
    base: Plot<'_>,
    id: egui::Id,
    m: &TimeFrequency,
    upto_s: f64,
    log: bool,
    wheels: Option<Marks<'_>>,
    time_label: impl Fn(f64) -> String + 'static,
    period_label: impl Fn(f64) -> String + Clone + 'static,
) {
    let pal = theme::pal(ui);
    let Some(scale) = Scale::of(&m.values, log) else {
        return note(ui, "Nothing in this stretch could be read for the map.");
    };
    let Some((t0, dt, w)) = slots(m) else {
        return note(ui, "Nothing in this stretch could be read for the map.");
    };
    let Some(half) = row_half(m) else {
        return;
    };
    let Some(tex) = texture(ui, id, m, scale) else {
        return;
    };
    let top = m.period_s.first().map_or(1.0, |p| p.log10()) + half;
    let bottom = m.period_s.last().map_or(0.0, |p| p.log10()) - half;
    let left = t0 - dt / 2.0;
    let width = dt * w as f64;
    let plot_h = (ui.available_height() - KEY_H).max(40.0);
    // The wheels' lines, named in a narrow lane right of the map; a
    // wheel's ×2 isn't marked on a map.
    let lines: Vec<WheelLine> = wheel_lines(wheels, (bottom, top))
        .into_iter()
        .filter(|l| l.turn != Turn::Twice)
        .collect();
    let named: Vec<(String, Rank)> = lines.iter().map(|l| (l.side.clone(), l.rank())).collect();
    let side = marks::side_width(ui, &named);
    let plot_w = (ui.available_width() - side).max(80.0);
    let x_hi = upto_s.max(left + width);
    let plot_w64 = plot_w as f64;
    let grid = map_grid(plot_h);
    let resp = grid
        .on(base)
        .height(plot_h)
        .width(plot_w)
        .x_axis_formatter(move |g, r| {
            // A mark too near the right edge for its label to show whole
            // goes unlabelled, rather than cut to "10:0".
            if (r.end() - g.value) / (r.end() - r.start()) * plot_w64 < 18.0 {
                return String::new();
            }
            time_label(g.value)
        })
        .y_axis_formatter(|g, _| crate::steady::period_label(g.value))
        .default_x_bounds(0.0f64.min(left), x_hi)
        .default_y_bounds(bottom, top)
        .show(ui, |p| {
            grid.draw_map(
                p,
                pal,
                strength::Picture {
                    texture: tex.id(),
                    min: [left, bottom],
                    max: [left + width, top],
                },
            );
            wheel_rows(p, &lines, pal);
            // The map fills the plot, so only its axes are drawn, over it.
            grid.draw_axes(p, pal);
            p.pointer_coordinate().and_then(|at| cell(m, at.x, at.y))
        });
    let t = resp.transform;
    let across: Vec<marks::Across> = lines
        .iter()
        .map(|l| marks::Across {
            y: t.position_from_point_y(l.x),
            name: l.side.clone(),
            rank: l.rank(),
            ink: l.ink(pal),
            hover: l.hover.clone(),
        })
        .collect();
    // On a wheel's line its own hover speaks, not the cell's.
    let on_line = marks::lane_right(ui, *t.frame(), &across, id.with("wheel names"));
    if let Some((t, per, v)) = resp.inner.filter(|_| !on_line) {
        let what = match v {
            Some(v) => size_text(m, v),
            None => "not read".into(),
        };
        resp.response.on_hover_text_at_pointer(format!(
            "{} {what} · period {} · at {}",
            measure_name(m),
            period_label(per),
            length_text(t)
        ));
    }
    key_row(ui, m, scale, pal);
}

/// A map's grid: time across, period up, `plot_h` points tall.
fn map_grid(plot_h: f32) -> crate::strength::Grid {
    crate::strength::Grid::new(crate::steady::time_grid, crate::steady::period_grid(plot_h))
}

/// The wheels' turns across the map, dotted; their names are in the lane
/// beside it ([`marks::lane_right`]), so nothing else is drawn over the
/// colour.
fn wheel_rows(p: &mut egui_plot::PlotUi<'_>, lines: &[WheelLine], pal: &theme::Palette) {
    for l in lines {
        p.hline(
            egui_plot::HLine::new(l.name.clone(), l.x)
                .color(l.ink(pal))
                .style(match l.turn {
                    Turn::Mesh => LineStyle::dashed_loose(),
                    _ => LineStyle::dotted_dense(),
                })
                .width(l.width()),
        );
    }
}

/// The height of the key under the map.
pub const KEY_H: f32 = 22.0;

/// The words at the key's two ends. In dB the darkest is its level below
/// the brightest, 0 dB: a swing is a size, so twenty times its log; the
/// brightest says its size with its unit, which the title no longer gives.
fn key_ends(m: &TimeFrequency, s: Scale) -> (String, String) {
    if s.log {
        let db = 20.0 * (s.lo / s.hi).log10();
        (
            crate::steady::db_label(db),
            format!(
                "{}, {} and above",
                crate::steady::db_label(0.0),
                size_text(m, s.hi)
            ),
        )
    } else {
        (
            size_number(s.lo),
            format!("{} and above", size_number(s.hi)),
        )
    }
}

/// A colour key's bar, `width` wide: `map` from its start to its end.
pub fn ramp(ui: &mut egui::Ui, width: f32, map: impl Fn(f32) -> Color32) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), egui::Sense::hover());
    let n = 60;
    for i in 0..n {
        let x0 = r.left() + r.width() * i as f32 / n as f32;
        let x1 = r.left() + r.width() * (i + 1) as f32 / n as f32;
        ui.painter().rect_filled(
            egui::Rect::from_x_y_ranges(x0..=x1 + 0.5, r.y_range()),
            0.0,
            map(i as f32 / (n - 1) as f32),
        );
    }
}

/// Under the map: the colours from the smallest size to the largest, and
/// an empty swatch for cells not read.
fn key_row(ui: &mut egui::Ui, m: &TimeFrequency, s: Scale, pal: &theme::Palette) {
    ui.horizontal(|ui| {
        let small = |t: String| RichText::new(t).small().color(pal.text_secondary);
        ui.label(RichText::new(key_title(m, s.log)).small().color(pal.text));
        ui.add_space(6.0);
        let (lo, hi) = key_ends(m, s);
        ui.label(small(lo));
        ramp(ui, 120.0, viridis);
        ui.label(small(hi));
        ui.add_space(12.0);
        let (e, _) = ui.allocate_exact_size(Vec2::new(14.0, 10.0), egui::Sense::hover());
        ui.painter().rect_stroke(
            e,
            2.0,
            egui::Stroke::new(1.0_f32, pal.text_tertiary),
            egui::StrokeKind::Inside,
        );
        ui.label(small("not read".into()));
    })
    .response
    .on_hover_text(
        "The colour gives the size at each period and time; the brightest also stands for \
         every size above it. Empty cells weren't read: a gap, a window with a reading \
         missing, or the edges of a stretch, which the wavelet map can't reach.",
    );
}

fn note(ui: &mut egui::Ui, text: &str) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(text).color(pal.text_secondary));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The plot a test draws a map on: `draw` puts it on its Grid, and
    /// `no_plot_draws_the_library_grid` counts one of each in this file.
    fn base() -> Plot<'static> {
        Plot::new("map")
    }

    fn map(values: Vec<Vec<f64>>, t: Vec<f64>, hop: Option<f64>) -> TimeFrequency {
        TimeFrequency {
            series: "amplitude",
            method: if hop.is_some() { "stft" } else { "sst" },
            unit: "deg",
            step_s: 2.0,
            window_s: hop.map(|_| 1200.0),
            hop_s: hop,
            period_s: vec![100.0, 10.0, 1.0],
            t_s: t,
            values,
        }
    }

    #[test]
    fn viridis_runs_from_purple_to_yellow() {
        assert_eq!(viridis(0.0), Color32::from_rgb(68, 1, 84));
        assert_eq!(viridis(1.0), Color32::from_rgb(253, 231, 37));
        assert_eq!(viridis(-1.0), viridis(0.0));
        let mid = viridis(0.5);
        assert!(mid.g() > mid.r() && mid.b() > 100, "{mid:?}");
    }

    #[test]
    fn empty_cells_stay_clear_and_a_missing_window_leaves_its_slot() {
        let nan = f64::NAN;
        // Windows at 600, 900 and 1500 s: the one at 1200 s was left out.
        let m = map(
            vec![
                vec![1.0, 2.0, nan],
                vec![0.0, 4.0, 4.0],
                vec![nan, nan, 2.0],
            ],
            vec![600.0, 900.0, 1500.0],
            Some(300.0),
        );
        let s = Scale::of(&m.values, false).unwrap();
        assert_eq!((s.lo, s.hi), (0.0, 4.0));
        let img = image(&m, s).unwrap();
        assert_eq!(img.size, [4, 3]);
        let at = |x: usize, y: usize| img.pixels[y * 4 + x];
        assert_eq!(at(0, 2), Color32::TRANSPARENT, "not read");
        assert_eq!(at(2, 0), Color32::TRANSPARENT, "the window left out");
        assert_eq!(at(1, 0), viridis(0.0));
        assert_eq!(at(1, 1), viridis(1.0));
        assert_eq!(at(3, 2), viridis(0.5));
        // Under the pointer: the cell's time, period and size.
        assert_eq!(cell(&m, 910.0, 1.0), Some((900.0, 10.0, Some(4.0))));
        assert_eq!(cell(&m, 600.0, 0.0), Some((600.0, 1.0, None)));
        assert_eq!(cell(&m, 1200.0, 1.0), None, "between windows");
        assert_eq!(cell(&m, 600.0, 2.9), None, "above the longest period");
    }

    #[test]
    fn a_log_scale_spans_at_most_300_to_1() {
        let m = map(
            vec![vec![0.001, 1.0, 3.0], vec![0.0, 0.5, 3.0]],
            vec![10.0, 20.0],
            None,
        );
        let s = Scale::of(&m.values, true).unwrap();
        assert_eq!(s.hi, 3.0);
        assert!((s.lo - 0.01).abs() < 1e-12, "{s:?}");
        assert_eq!(s.at(0.0), 0.0);
        assert_eq!(s.at(3.0), 1.0);
        assert!((s.at((0.01f64 * 3.0).sqrt()) - 0.5).abs() < 1e-6);
        assert!(Scale::of(&[vec![f64::NAN]], false).is_none());
        assert_eq!(size_text(&m, 3.04), "3.0°");
    }

    /// In dB the key reads from the floor below the brightest to 0 dB: a
    /// swing is a size, so a 300 to 1 range is about −50 dB.
    #[test]
    fn the_keys_db_scale_reads_down_from_0_db() {
        let s = Scale {
            lo: 0.01,
            hi: 3.0,
            log: true,
        };
        let m = map(vec![vec![1.0]], vec![10.0], None);
        assert_eq!(
            key_ends(&m, s),
            ("−50 dB".to_string(), "0 dB, 3.0° and above".to_string())
        );
        // The title says dB, not the swing's unit, beside dB ends (Walter).
        assert_eq!(key_title(&m, true), "Amplitude Swing (dB)");
        let s = Scale { log: false, ..s };
        assert_eq!(key_ends(&m, s).1, "3.0 and above");
    }

    /// The key says what its colour measures, with the unit: the rate's
    /// map holds the timing's swing in ms, not a rate in s/d.
    #[test]
    fn the_key_names_what_its_colour_measures() {
        let mut m = map(vec![vec![1.0]], vec![10.0], None);
        assert_eq!(key_title(&m, false), "Amplitude Swing (°)");
        m.series = "rate";
        m.unit = "ms";
        assert_eq!(key_title(&m, false), "Timing Swing (ms)");
        assert_eq!(size_text(&m, 1.83), "1.8 ms");
        assert_eq!(size_number(0.123), "0.12");
        m.series = "beat_error";
        assert_eq!(key_title(&m, false), "Beat Error Swing (ms)");
    }

    /// The map's picture is painted over the plot's background, not under
    /// it: egui_plot's own image item paints first of all, so the opaque
    /// background hid every cell (Walter, 11-05).
    #[test]
    fn the_map_is_drawn_over_its_background() {
        let m = map(
            vec![vec![1.0, 2.0, 3.0]; 3],
            vec![600.0, 900.0, 1200.0],
            Some(300.0),
        );
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let bg = ctx.style().visuals.extreme_bg_color;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 400.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let label = |v: f64| format!("{v}");
                draw(
                    ui,
                    base(),
                    egui::Id::new("map"),
                    &m,
                    3600.0,
                    false,
                    None,
                    label,
                    label,
                );
            });
        });
        let at =
            |want: &dyn Fn(&egui::Shape) -> bool| out.shapes.iter().position(|c| want(&c.shape));
        let background = at(&|s| matches!(s, egui::Shape::Rect(r) if r.fill == bg))
            .expect("the plot's background");
        let picture = at(
            &|s| matches!(s, egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default()),
        )
        .expect("the map's picture");
        assert!(
            picture > background,
            "picture {picture}, background {background}"
        );
    }

    /// Each name beside a map is whole, however short the pane, clear of
    /// the next: where they don't all fit, the meshes' are left out before
    /// a wheel's, and in a tall pane none is (#4347).
    #[test]
    fn the_names_beside_a_short_map_are_whole() {
        use timegrapher_core::periodicity::Wheel;
        use timegrapher_core::train::MeshLine;
        let m = map(
            vec![vec![1.0, 2.0, 3.0]; 3],
            vec![600.0, 900.0, 1200.0],
            Some(300.0),
        );
        let wheels = [
            ("third wheel", 60.0),
            ("fourth wheel", 20.0),
            ("escape wheel", 5.0),
        ]
        .map(|(name, period_s)| Wheel {
            name: name.into(),
            period_s,
        });
        let meshes = [
            ("centre pinion", 100.0),
            ("third pinion", 12.0),
            ("escape pinion", 1.0),
        ]
        .map(|(name, period_s)| MeshLine {
            name: name.into(),
            wheel: String::new(),
            period_s,
            about: String::new(),
        });
        let marks = Marks {
            wheels: &wheels,
            meshes: &meshes,
            wheels_on: true,
            meshes_on: true,
        };
        let names = |height: f32| -> Vec<String> {
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, height));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut pane = egui::Rect::NOTHING;
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane = ui.max_rect();
                    let label = |v: f64| format!("{v}");
                    let id = egui::Id::new("map");
                    draw(ui, base(), id, &m, 3600.0, false, Some(marks), label, label);
                });
            });
            let mut shown: Vec<(String, egui::Rect)> = Vec::new();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    let (words, r) = (t.galley.text(), t.visual_bounding_rect());
                    if words.contains("Wheel") || words.contains("Mesh") {
                        assert!(
                            c.clip_rect.intersect(pane).contains_rect(r),
                            "{height}: {words:?} is cut"
                        );
                        shown.push((words.replace('\n', " "), r));
                    }
                }
            }
            shown.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
            for w in shown.windows(2) {
                assert!(w[0].1.bottom() < w[1].1.top(), "{height}: {w:?}");
            }
            shown.into_iter().map(|(words, _)| words).collect()
        };
        let all = [
            "Centre Pinion Mesh",
            "Third Wheel",
            "Fourth Wheel",
            "Third Pinion Mesh",
            "Escape Wheel",
            "Escape Pinion Mesh",
        ];
        assert_eq!(names(400.0), all);
        for height in (90..400).step_by(10) {
            let got = names(height as f32);
            let count = |what: &str| got.iter().filter(|n| n.ends_with(what)).count();
            assert!(!got.is_empty(), "{height}: none");
            assert!(
                count("Mesh") == 0 || count("Wheel") == 3,
                "{height}: {got:?}"
            );
        }
        assert_eq!(
            names(180.0),
            ["Third Wheel", "Fourth Wheel", "Escape Wheel"]
        );
    }
}
