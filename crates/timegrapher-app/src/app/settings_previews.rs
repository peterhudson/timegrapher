//! Settings' Appearance pictures (#3240): the app in miniature, painted
//! with each theme's own palette ([`theme::palette`]), so a picture never
//! goes stale as the app's colours change.

use crate::theme::{self, Palette};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Vec2};

/// The app in miniature in `rect` as `t` shows it: Light, Dark, or Auto,
/// split corner to corner, light over dark.
pub(super) fn appearance(painter: &egui::Painter, rect: Rect, t: egui::ThemePreference) {
    match t {
        egui::ThemePreference::Light => app(painter, rect, theme::palette(false)),
        egui::ThemePreference::Dark => app(painter, rect, theme::palette(true)),
        egui::ThemePreference::System => {
            app(painter, rect, theme::palette(true));
            // The light one over the corner above the diagonal from the
            // bottom left to the top right, in thin upright strips.
            let step = 1.0;
            let mut x = rect.left();
            while x < rect.right() {
                let right = (x + step).min(rect.right());
                let along = (right - rect.left()) / rect.width();
                let y = rect.bottom() - along * rect.height();
                let strip = Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new(right, y));
                app(&painter.with_clip_rect(strip), rect, theme::palette(false));
                x = right;
            }
        }
    }
}

/// The window in `rect` painted with `p`: the menu bar, a row of reading
/// cards, the paper strip with its position band, and the profile.
fn app(painter: &egui::Painter, rect: Rect, p: &Palette) {
    let w = rect.width();
    let h = rect.height();
    let at = |x: f32, y: f32| rect.min + Vec2::new(x * w, y * h);
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let r = CornerRadius::same(2);
    painter.rect_filled(rect, CornerRadius::same(4), p.window);
    // The menu bar, a hairline under it.
    painter.hline(
        rect.x_range(),
        at(0.0, 0.07).y,
        egui::Stroke::new(0.5_f32, p.separator),
    );
    // The reading cards, each with a figure.
    for i in 0..5 {
        let x0 = 0.02 + i as f32 * 0.196;
        let card = part(x0, 0.10, x0 + 0.186, 0.27);
        painter.rect_filled(card, r, p.card);
        let figure = part(x0 + 0.02, 0.17, x0 + 0.12, 0.22);
        painter.rect_filled(figure, CornerRadius::ZERO, p.text_tertiary);
    }
    // The paper strip, its band of the position at the right and the
    // beats across it.
    let strip = part(0.02, 0.30, 0.98, 0.62);
    painter.rect_filled(strip, r, p.card);
    let band = part(0.55, 0.30, 0.98, 0.62);
    painter.rect_filled(
        band,
        CornerRadius::ZERO,
        p.positions.gamma_multiply(p.track[1]),
    );
    for i in 0..48 {
        let x = 0.04 + i as f32 * 0.0195;
        let y = 0.44 + 0.04 * ((i as f32) * 0.7).sin();
        painter.circle_filled(at(x, y), 0.6, p.tick);
        painter.circle_filled(at(x, y + 0.06), 0.6, p.tock);
    }
    // The profile: a burst decaying after each of its three sounds.
    let profile = part(0.02, 0.65, 0.98, 0.97);
    painter.rect_filled(profile, r, p.card);
    let base = profile.top() + profile.height() * 0.8;
    let points: Vec<Pos2> = (0..=160)
        .map(|i| {
            let f = i as f32 / 160.0;
            let lift = [0.22, 0.48, 0.70]
                .iter()
                .zip([0.35, 1.0, 0.55])
                .map(|(at, size)| {
                    let d = f - at;
                    if d < 0.0 {
                        0.0
                    } else {
                        size * (-d * 28.0).exp()
                    }
                })
                .sum::<f32>();
            let wiggle = 0.5 + 0.5 * (f * 220.0).sin();
            Pos2::new(
                profile.left() + f * profile.width(),
                base - lift * wiggle * profile.height() * 0.65,
            )
        })
        .collect();
    painter.add(egui::Shape::line(
        points,
        egui::Stroke::new(0.8_f32, p.sound),
    ));
    painter.hline(
        profile.x_range(),
        base,
        egui::Stroke::new(0.5_f32, faint(p)),
    );
}

/// A plot's faint baseline in `p`.
fn faint(p: &Palette) -> Color32 {
    p.text_tertiary.gamma_multiply(p.axis_opacity)
}
