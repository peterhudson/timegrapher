//! The calibre selected in Settings > Calibres, the parts it only shows:
//! its Specs, the maker's documents, and its sources and notes (#3240).
//! What can be typed in (its wheels, a custom calibre's boxes) stays in
//! `calibre_ui`.

use crate::theme;
use eframe::egui::{self, RichText};
use timegrapher_core::calibre_page::{self, figure_words, source_parts};
use timegrapher_core::calibre_specs::{self, SpecPart, SPECS_SEPARATOR};
use timegrapher_core::calibres::Calibre;

/// The Specs' figures.
const SPECS_SIZE: f32 = 15.0;
/// A caption in the full-window pages (Hugh on #3242).
const CAPTION_SIZE: f32 = 13.0;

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
        for d in &documents {
            g.whole(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let r = ui.link(&d.file);
                ui.label(
                    RichText::new(calibre_page::document_caption(d))
                        .size(CAPTION_SIZE)
                        .color(pal.text_secondary),
                );
                let r = r.on_hover_text(format!("Open in your browser: {}", d.url));
                if r.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&d.url));
                }
            });
        }
    });
}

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
        ui.add(egui::Label::new(RichText::new(n).small().color(pal.text_tertiary)).wrap());
    }
}
