//! The small page on a report's card (#1866): core lays it out as it lays
//! out a report saved ([`watch_report::example`]), and this paints it.

use super::*;
use std::sync::Arc;
use timegrapher_core::watch_report::store::{Shop, Template};
use timegrapher_core::watch_report::{
    self, Example, Mark, Paper, Picture, PictureKind, Pixels, Style,
};

const HINT: &str = "An example page, not one of your takes";

/// The shop's logo, for the page and for the screen.
#[derive(Clone)]
pub(super) struct Logo {
    picture: Arc<Picture>,
    texture: egui::TextureHandle,
}

impl Logo {
    /// The logo in the file `path`.
    pub(super) fn read(ctx: &egui::Context, path: &Path) -> Result<Logo, String> {
        let picture = crate::photos::for_report(path, PictureKind::Logo)?;
        let Pixels::Rgb(rgb) = &picture.pixels else {
            return Err("it isn't kept as pixels".into());
        };
        let image = egui::ColorImage::from_rgb(picture.size.map(|n| n as usize), rgb);
        // Drawn far smaller than it is.
        let options = egui::TextureOptions {
            mipmap_mode: Some(egui::TextureFilter::Linear),
            ..egui::TextureOptions::LINEAR
        };
        Ok(Logo {
            texture: ctx.load_texture("shop logo", image, options),
            picture: Arc::new(picture),
        })
    }

    /// Its size in `room`, its shape kept.
    pub(super) fn fitted(&self, room: Vec2) -> Vec2 {
        self.picture.fitted((room.x, room.y)).into()
    }

    pub(super) fn paint(&self, painter: &egui::Painter, rect: egui::Rect) {
        let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        painter.image(self.texture.id(), rect, whole, egui::Color32::WHITE);
    }
}

/// All a small page is drawn from.
#[derive(Clone, PartialEq)]
struct Of {
    report: Template,
    shop: Shop,
    /// Whether the logo was read.
    logo: bool,
    region: Paper,
    names: position::Names,
}

/// A report's small page as last laid out.
#[derive(Default)]
pub(super) struct Page {
    drawn: Option<(Of, Example)>,
}

impl Page {
    /// Lay the page out again if anything on it changed.
    pub(super) fn follow(
        &mut self,
        report: &Template,
        (shop, logo, region): (&Shop, Option<&Logo>, Paper),
        names: position::Names,
    ) {
        let of = Of {
            report: report.clone(),
            shop: shop.clone(),
            logo: logo.is_some(),
            region,
            names,
        };
        if self.drawn.as_ref().is_some_and(|(was, _)| *was == of) {
            return;
        }
        let logo = logo.map(|l| l.picture.clone());
        let page = watch_report::example(report, shop, logo, region, names);
        self.drawn = Some((of, page));
    }

    /// The size of the page laid out.
    #[cfg(test)]
    pub(super) fn size(&self) -> Option<(f32, f32)> {
        self.drawn.as_ref().map(|(_, page)| page.size)
    }

    /// The page `w` wide, as printed: on white, whatever the theme.
    pub(super) fn show(&self, ui: &mut egui::Ui, w: f32, logo: Option<&Logo>) {
        let Some((_, page)) = &self.drawn else {
            return;
        };
        let scale = w / page.size.0;
        let size = Vec2::new(w, page.size.1 * scale);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
        r.on_hover_text(HINT);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0.0, egui::Color32::WHITE);
        for mark in &page.marks {
            paint(&painter, rect.min, scale, mark, logo);
        }
        let edge = egui::Stroke::new(1.0_f32, theme::pal(ui).separator);
        let outside = egui::StrokeKind::Outside;
        ui.painter().rect_stroke(rect, 0.0, edge, outside);
    }
}

fn colour(rgb: u32) -> egui::Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    egui::Color32::from_rgb(r, g, b)
}

/// Paint `mark` of a page whose top left is at `o`, `scale` points to each
/// of its pixels.
fn paint(p: &egui::Painter, o: egui::Pos2, scale: f32, mark: &Mark, logo: Option<&Logo>) {
    let at = |x: f32, y: f32| o + Vec2::new(x, y) * scale;
    let within =
        |[x, y, w, h]: [f32; 4]| egui::Rect::from_min_size(at(x, y), Vec2::new(w, h) * scale);
    match mark {
        Mark::Text {
            at: (x, y),
            text,
            style,
        } => text_at(p, at(*x, *y), scale, text, *style),
        Mark::Line {
            from,
            to,
            width,
            colour: c,
        } => {
            let stroke = egui::Stroke::new(width * scale, colour(*c));
            p.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
        }
        Mark::Block { place, colour: c } => {
            p.rect_filled(within(*place), 0.0, colour(*c));
        }
        // The example's only picture is the logo.
        Mark::Picture { place, .. } => {
            if let Some(l) = logo {
                l.paint(p, within(*place));
            }
        }
    }
}

/// `text` with its baseline starting at `at`.
fn text_at(p: &egui::Painter, at: egui::Pos2, scale: f32, text: &str, style: Style) {
    let size = style.px * scale;
    let font = match style.semibold {
        true => theme::semibold(size),
        false => egui::FontId::proportional(size),
    };
    let ink = colour(style.colour);
    let galley = p.layout_no_wrap(text.to_string(), font, ink);
    let Some(row) = galley.rows.first() else {
        return;
    };
    let baseline = row.pos.y + row.glyphs.first().map_or(0.0, |g| g.pos.y);
    p.galley(at - Vec2::new(0.0, baseline), galley, ink);
}
