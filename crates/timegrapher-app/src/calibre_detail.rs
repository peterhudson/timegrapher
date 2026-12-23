//! The calibre selected in Settings > Calibres, the parts it only shows:
//! its Specs, the maker's documents, and its sources and notes (#3240).
//! What can be typed in (its wheels, a custom calibre's boxes) stays in
//! `calibre_ui`.

use super::photos::{CalibrePhotos, Photo};
use crate::theme;
use eframe::egui::{self, RichText, Vec2};
use timegrapher_core::calibre_page::{self, figure_words, source_parts, without_pointers};
use timegrapher_core::calibre_specs::{self, SpecPart, SPECS_SEPARATOR};
use timegrapher_core::calibres::{self, Asset, Calibre};

/// The Specs' figures.
const SPECS_SIZE: f32 = 15.0;
/// A caption in the full-window pages (Hugh on #3242).
const CAPTION_SIZE: f32 = 13.0;
/// The large photo's width in a wide window and a narrower one (#3240).
const PHOTO_BIG_W: f32 = 420.0;
const PHOTO_BIG_NARROW_W: f32 = 200.0;
/// A photo tile's height to its width.
const PHOTO_RATIO: f32 = 0.75;
/// The room between photos.
const PHOTO_GAP: f32 = 8.0;
/// The large photo and up to four small ones beside it.
const PHOTOS_SHOWN: usize = 5;
/// In place of the photos when none can be had (Hugh on #3240).
pub(super) const PHOTOS_OFFLINE: &str = "Photos need an internet connection.";

/// The maker's photos of `c`: the first large, up to four more small
/// beside it, each fetched the first time it is shown and kept. Grey tiles
/// of the same size while they come, so nothing moves; one line in their
/// place when there is no network and no copy. Left out when `c` has no
/// photo (#3240).
pub(super) fn photos_part(ui: &mut egui::Ui, photos: &mut CalibrePhotos, c: &Calibre, wide: bool) {
    let assets: Vec<&Asset> = c
        .assets
        .iter()
        .filter(|a| calibres::is_picture(a))
        .take(PHOTOS_SHOWN)
        .collect();
    if assets.is_empty() {
        return;
    }
    // Core's pictures, in the same order: their kinds as the site words them.
    let (pictures, _) = calibre_page::files(c, &calibre_page::title(c));
    // The large photo at its wide size where the column has room for it
    // and the small ones beside it, else at its narrow size.
    let room = |big: f32| big * 1.5 + PHOTO_GAP;
    let big = if wide && ui.available_width() >= room(PHOTO_BIG_W) {
        PHOTO_BIG_W
    } else {
        PHOTO_BIG_NARROW_W
    };
    let small = (big / 2.0 - PHOTO_GAP) / 2.0;
    let (area, _) = ui.allocate_exact_size(
        Vec2::new(room(big), big * PHOTO_RATIO),
        egui::Sense::hover(),
    );
    let ctx = ui.ctx().clone();
    let offline = assets
        .iter()
        .all(|a| matches!(photos.photo(&ctx, a), Photo::Offline));
    let pal = theme::pal(ui);
    if offline {
        ui.painter().text(
            area.left_center(),
            egui::Align2::LEFT_CENTER,
            PHOTOS_OFFLINE,
            egui::FontId::proportional(CAPTION_SIZE),
            pal.text_secondary,
        );
    } else {
        for (i, (a, p)) in assets.iter().zip(&pictures).enumerate() {
            let rect = if i == 0 {
                egui::Rect::from_min_size(area.min, Vec2::new(big, big * PHOTO_RATIO))
            } else {
                let (col, row) = ((i - 1) % 2, (i - 1) / 2);
                let at = Vec2::new(
                    big + PHOTO_GAP + col as f32 * (small + PHOTO_GAP),
                    row as f32 * (small * PHOTO_RATIO + PHOTO_GAP),
                );
                egui::Rect::from_min_size(area.min + at, Vec2::new(small, small * PHOTO_RATIO))
            };
            photo_tile(ui, photos, a, p, rect);
        }
    }
    ui.add_space(14.0);
}

/// One photo in `rect`: grey until it comes, then the photo whole inside
/// it; its kind and whose copyright it is in the hover, and a click opens
/// the full picture in the browser.
fn photo_tile(
    ui: &mut egui::Ui,
    photos: &mut CalibrePhotos,
    a: &Asset,
    p: &calibre_page::Picture,
    rect: egui::Rect,
) {
    let pal = theme::pal(ui);
    let ctx = ui.ctx().clone();
    let mut why = None;
    let photo = photos.photo(&ctx, a);
    if !matches!(photo, Photo::Ready(_)) {
        // Grey while it comes, so nothing moves; none behind it once here.
        ui.painter().rect_filled(rect, 6.0, pal.control);
    }
    match photo {
        Photo::Ready(tex) => {
            let size = tex.size_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            let shown = egui::Rect::from_center_size(rect.center(), size * scale);
            ui.painter().image(
                tex.id(),
                shown,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        Photo::Failed(e) => why = Some(e.clone()),
        Photo::Loading | Photo::Offline => {}
    }
    let mut hover = photo_hover(&p.kind, photos.copyright(&ctx, a).as_deref());
    if let Some(e) = why {
        hover += &format!("\nIt couldn't be fetched: {e}");
    }
    let r = ui
        .interact(
            rect,
            ui.id().with(("calibre photo", &a.path)),
            egui::Sense::click(),
        )
        .on_hover_text(hover);
    if r.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(&p.url));
    }
}

/// The list's Specs for `c`: beat rate, lift angle and escape wheel, then
/// jewels, size and power reserve, when it was made and what it does,
/// each figure's source in its hover, and its summary (#3240). Left out
/// when the row states none of them.
pub(super) fn specs_part(ui: &mut egui::Ui, c: &Calibre) {
    let pal = theme::pal(ui);
    let figures = figure_words(c.bph, c.lift_angle_deg, c.escape_teeth).join(SPECS_SEPARATOR);
    let parts = calibre_specs::spec_parts(c);
    let more: Vec<SpecPart> = calibre_specs::made_part(c)
        .into_iter()
        .chain(calibre_specs::functions_line(c))
        .collect();
    theme::group(ui, "Specs", None, |g| {
        g.whole(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(egui::Label::new(RichText::new(figures).size(SPECS_SIZE)).wrap());
            if !parts.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (i, p) in parts.iter().enumerate() {
                        if i > 0 {
                            ui.label(RichText::new(SPECS_SEPARATOR).size(SPECS_SIZE));
                        }
                        ui.label(RichText::new(&p.text).size(SPECS_SIZE))
                            .on_hover_text(&p.hover);
                    }
                });
            }
            for p in &more {
                ui.add(egui::Label::new(RichText::new(&p.text).color(pal.text_secondary)).wrap())
                    .on_hover_text(&p.hover);
            }
            for s in &c.summary {
                ui.add(egui::Label::new(RichText::new(&s.text).color(pal.text_secondary)).wrap())
                    .on_hover_text(source_parts(&s.source).0);
            }
        });
    });
}

/// The maker's spec sheets and drawings for `c`, mirrored in the calibre
/// files repository, each opened in the browser; left out when it has none
/// (#3240).
pub(super) fn documents_part(ui: &mut egui::Ui, c: &Calibre) {
    let pal = theme::pal(ui);
    let (_, documents) = calibre_page::files(c, &calibre_page::title(c));
    if documents.is_empty() {
        return;
    }
    theme::group(ui, calibre_page::HEADINGS.documents, None, |g| {
        let titles = calibre_page::document_titles(&documents, c);
        for (d, title) in documents.iter().zip(titles) {
            g.whole(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let r = ui.link(title);
                if let Some(format) = calibre_page::document_format(d) {
                    ui.label(
                        RichText::new(format)
                            .size(CAPTION_SIZE)
                            .color(pal.text_secondary),
                    );
                }
                let r = r.on_hover_text(format!("{}: open in your browser\n{}", d.file, d.url));
                if r.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&d.url));
                }
            });
        }
    });
}

/// The table's sources for a calibre, each linked where it can be, and
/// its notes.
pub(super) fn sources_and_notes(ui: &mut egui::Ui, c: &Calibre) {
    let pal = theme::pal(ui);
    if !c.sources.is_empty() {
        let title = calibre_page::sources_heading(&c.confidence);
        theme::group(ui, &title, None, |g| {
            for s in &c.sources {
                let (name, url, says) = source_parts(s);
                g.whole(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    match &url {
                        Some(u) => {
                            ui.hyperlink_to(format!("{name} ↗"), u).on_hover_text(u);
                        }
                        None => {
                            ui.add(egui::Label::new(name.as_str()).wrap());
                        }
                    }
                    if !says.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(says.as_str())
                                    .size(11.5)
                                    .color(pal.text_secondary),
                            )
                            .wrap(),
                        );
                    }
                });
            }
        });
    }
    if let Some(n) = &c.notes {
        ui.add(
            egui::Label::new(
                RichText::new(without_pointers(n))
                    .small()
                    .color(pal.text_tertiary),
            )
            .wrap(),
        );
    }
}

/// A photo's hover: what it shows and whose it is.
fn photo_hover(kind: &str, holder: Option<&str>) -> String {
    let rights = holder.map_or(calibre_page::HEADINGS.picture_caption.to_string(), |c| {
        format!("© {c}")
    });
    // A holder such as "Co." already ends its sentence.
    let rights = rights.trim_end_matches('.');
    format!("{kind}. {rights}. Click to open the full picture.")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_holder_ending_in_a_full_stop_gets_no_second_one() {
        let h = super::photo_hover("Movement", Some("Hangzhou Watch Co."));
        assert_eq!(
            h,
            "Movement. © Hangzhou Watch Co. Click to open the full picture."
        );
    }
}
