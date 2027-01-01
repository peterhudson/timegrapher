//! Names and notes in scripts the app's own fonts lack (#4267). When text
//! with such a letter is first drawn, the computer's own font for it is found
//! on another thread and joins the app's; until then the letter is a box.
//! Someone who writes none pays only for the look at each new letter.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use eframe::egui::mutex::Mutex;
use eframe::egui::{self, Context, FontData, FontDefinitions, FullOutput, Shape};
use timegrapher_core::system_fonts::{self, SystemFont};

use crate::theme;

/// The computer's fonts in use, each with a name of its own.
pub type Found = Vec<(String, Arc<FontData>)>;

/// Watches what is drawn for letters the fonts lack.
pub struct NameFonts {
    /// The app's own fonts.
    own: FontDefinitions,
    /// Letters looked at once: each is looked for on the computer once.
    seen: HashSet<char>,
    /// Those of them the app's fonts lack, not yet looked for.
    lacking: BTreeSet<char>,
    found: Arc<Mutex<Found>>,
}

impl NameFonts {
    pub fn new() -> Self {
        Self {
            own: theme::fonts(&[]),
            seen: HashSet::new(),
            lacking: BTreeSet::new(),
            found: Arc::default(),
        }
    }

    fn look(&mut self, shape: &Shape) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|s| self.look(s)),
            Shape::Text(t) if !t.galley.text().is_ascii() => {
                for c in t.galley.text().chars() {
                    if !c.is_ascii()
                        && self.seen.insert(c)
                        && !self.own.font_data.values().any(|f| has(f, c))
                    {
                        self.lacking.insert(c);
                    }
                }
            }
            _ => {}
        }
    }
}

impl egui::Plugin for NameFonts {
    fn debug_name(&self) -> &'static str {
        "name fonts"
    }

    fn output_hook(&mut self, output: &mut FullOutput) {
        for s in &output.shapes {
            self.look(&s.shape);
        }
        if !self.lacking.is_empty() {
            // The search needs the context, which only a pass's start has.
            for v in output.viewport_output.values_mut() {
                v.repaint_delay = std::time::Duration::ZERO;
            }
        }
    }

    fn on_begin_pass(&mut self, ctx: &Context) {
        if self.lacking.is_empty() {
            return;
        }
        let lacking = std::mem::take(&mut self.lacking);
        let (ctx, found) = (ctx.clone(), self.found.clone());
        // With no thread to be had, the boxes stay.
        let _ = std::thread::Builder::new()
            .name("name-fonts".into())
            .spawn(move || find(&ctx, &found, lacking));
    }
}

/// Find the computer's fonts for `lacking` and draw with them from now on.
/// Holding `found` throughout makes a second search wait for the first, whose
/// font often has its letters too.
fn find(ctx: &Context, found: &Mutex<Found>, mut lacking: BTreeSet<char>) {
    let mut found = found.lock();
    lacking.retain(|&c| !found.iter().any(|(_, f)| has(f, c)));
    let fonts = system_fonts::covering(&lacking);
    if !fonts.is_empty() {
        draw_with(ctx, &mut found, fonts);
    }
}

/// Draw with `fonts` too from now on.
fn draw_with(ctx: &Context, found: &mut Found, fonts: Vec<SystemFont>) {
    for f in fonts {
        // Kept until the app closes: egui copies a font it is lent for less.
        let mut data = FontData::from_static(Box::leak(f.data.into_boxed_slice()));
        data.index = f.index;
        let name = format!("system {} {}", found.len(), f.family);
        found.push((name, Arc::new(data)));
    }
    ctx.set_fonts(theme::fonts(found));
    ctx.request_repaint();
}

fn has(font: &FontData, c: char) -> bool {
    system_fonts::has(&font.font, font.index, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One pass that draws `text`, and how long until the next.
    fn draw(ctx: &Context, text: &str) -> std::time::Duration {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| ui.label(text));
        });
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    fn lacking(ctx: &Context) -> String {
        ctx.with_plugin(|p: &mut NameFonts| p.lacking.iter().collect())
            .unwrap()
    }

    /// Only a letter no font of the app's has is looked for, and only once:
    /// a search for every name drawn would run without end.
    #[test]
    fn a_letter_the_fonts_lack_is_looked_for_once() {
        let ctx = Context::default();
        theme::install(&ctx);
        while draw(&ctx, "").is_zero() {}
        assert!(!draw(&ctx, "Ćwikła ±0.5 ms 日 → Часы").is_zero());
        assert_eq!(lacking(&ctx), "");
        assert!(draw(&ctx, "時計 King Seiko 시계").is_zero());
        assert_eq!(lacking(&ctx), "時計계시");
        // The next pass starts the search, and the same letters start none.
        draw(&ctx, "時計 King Seiko 시계");
        assert_eq!(lacking(&ctx), "");
    }

    /// The next pass draws with a font found, beside one found before it.
    #[test]
    fn the_app_draws_with_a_font_found() {
        let ctx = Context::default();
        theme::install(&ctx);
        draw(&ctx, "");
        let mut found = Found::new();
        for family in ["Yu Gothic", "Malgun Gothic"] {
            let font = SystemFont {
                family: family.into(),
                data: theme::fonts(&[]).font_data["noto-cjk"].font.to_vec(),
                index: 0,
            };
            draw_with(&ctx, &mut found, vec![font]);
        }
        assert!(draw(&ctx, "").is_zero(), "drawn again at once");
        let used = ctx.fonts(|f| f.definitions().families.clone());
        for (family, names) in used {
            for name in ["system 0 Yu Gothic", "system 1 Malgun Gothic"] {
                assert!(names.iter().any(|n| n == name), "{family:?}: {names:?}");
            }
        }
    }

    /// A font found is in every family, and leaves the app's own letters,
    /// digits and marks to the app's fonts.
    #[test]
    fn a_font_found_is_in_every_family_behind_the_apps() {
        let kept = theme::fonts(&[]);
        let found = theme::fonts(&[("system".into(), kept.font_data["noto-cjk"].clone())]);
        for (family, own) in &kept.families {
            let now = &found.families[family];
            let at = now.iter().position(|n| n == "system").unwrap();
            let before = own.iter().take_while(|n| *n != "noto-cjk").count();
            assert_eq!((at, &now[..at]), (before, &own[..before]), "{family:?}");
        }
    }
}
