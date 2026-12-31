//! Your Shop's card in Settings › Reports (#1866): what is printed of the
//! shop on every page of every report.

use super::report_cards::Card;
use super::report_page::Logo;
use super::settings_cards::{self, CARD_PAD, NAME_PT};
use super::*;
use timegrapher_core::watch_report::store::{self, Shop, FOOTER_MAX, LINE_MAX};
use timegrapher_core::watch_report::{Paper, PictureKind};

const CAPTION: &str = "Printed on every page of every report. An empty field is left out.";
/// The room a row's name has before its field, points.
const NAMES_W: f32 = 130.0;
/// The logo's most room in its row.
const LOGO_W: f32 = 96.0;
const LOGO_H: f32 = 34.0;

/// One of the shop's lines.
type Line = fn(&mut Shop) -> &mut String;

/// The rows of one line each: name, hover and which it is.
const LINES: &[(&str, &str, Line)] = &[
    ("Name", "Your shop's name", |s| &mut s.name),
    ("Address", "Your shop's address, on one line", |s| {
        &mut s.address
    }),
    ("Phone", "Your shop's phone number", |s| &mut s.phone),
    ("Email", "Your shop's email address", |s| &mut s.email),
    ("Website", "Your shop's website", |s| &mut s.website),
];

/// What the card asked for.
pub(super) enum ShopAsk {
    /// One of its texts typed.
    Text(Line, String),
    Paper(Paper),
    ChooseLogo,
    RemoveLogo,
}

impl TimegrapherApp {
    /// Your Shop's card, `w` wide.
    pub(super) fn shop_card(
        &mut self,
        ui: &mut egui::Ui,
        w: f32,
        shop: &Shop,
        logo: Option<&Result<Logo, String>>,
    ) {
        let mut asked = None;
        let region = self.reports.region;
        let error = self.reports.error_on(&Card::Shop);
        settings_cards::card_frame(ui, w, |ui| {
            let pal = theme::pal(ui);
            settings_cards::card_head(ui, w, pal.control, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    settings_cards::head_icon(ui, Icon::Shop);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(RichText::new("Your Shop").font(theme::display(NAME_PT)));
                        settings_cards::head_caption(ui, CAPTION);
                        if let Some(e) = error {
                            ui.add(egui::Label::new(RichText::new(e).color(pal.bad)).wrap());
                        }
                    });
                });
            });
            let pad = egui::Margin::symmetric(CARD_PAD as i8, 4);
            egui::Frame::new().inner_margin(pad).show(ui, |ui| {
                ui.set_width(w - 2.0 * CARD_PAD);
                theme::rows(ui, |g| asked = shop_rows(g, shop, logo, region));
            });
        });
        if let Some(a) = asked {
            self.shop_asked(a);
        }
    }

    pub(super) fn shop_asked(&mut self, a: ShopAsk) {
        match a {
            ShopAsk::Text(line, text) => {
                self.reports.change(Card::Shop, |s| {
                    *line(&mut s.shop) = text;
                    Ok(())
                });
            }
            ShopAsk::Paper(p) => {
                self.reports.change(Card::Shop, |s| {
                    s.shop.paper = Some(p);
                    Ok(())
                });
            }
            ShopAsk::ChooseLogo => {
                let dialog = rfd::FileDialog::new()
                    .set_title("Choose Your Logo")
                    .add_filter("PNG or JPEG", &["png", "jpg", "jpeg"]);
                let then = |a: &mut Self, from: PathBuf| a.logo_picked(&from);
                self.pick(Picker::one(dialog, Pick::File, then));
            }
            ShopAsk::RemoveLogo => {
                self.reports
                    .write(Card::Shop, |p| store::remove_logo(p).map(|s| ((), s)));
            }
        }
    }

    /// The picture `from` taken as the shop's logo, if it can be read.
    pub(super) fn logo_picked(&mut self, from: &Path) {
        self.reports.write(Card::Shop, |p| {
            crate::photos::for_report(from, PictureKind::Logo)
                .map_err(|e| format!("Couldn't read {}: {e}", file_name(from)))?;
            store::set_logo(p, from).map(|s| ((), s))
        });
    }
}

/// The card's rows; what they asked.
fn shop_rows(
    g: &mut theme::Group<'_>,
    shop: &Shop,
    logo: Option<&Result<Logo, String>>,
    region: Paper,
) -> Option<ShopAsk> {
    let mut asked = logo_row(g, logo);
    // On the card's grey a field is lighter, to be seen as one.
    let fill = theme::pal(g.ui).raised;
    let field_w = (g.ui.available_width() - NAMES_W).max(0.0);
    let mut typed = shop.clone();
    for &(name, hint, line) in LINES {
        let text = line(&mut typed);
        let changed = g.row(name, theme::Caption::None, hint, |ui| {
            ui.set_width(field_w);
            let field = egui::TextEdit::singleline(text)
                .id_salt(("shop", name))
                .background_color(fill)
                .char_limit(LINE_MAX)
                .desired_width(field_w);
            ui.add(field).on_hover_text(hint).changed()
        });
        if changed {
            asked = Some(ShopAsk::Text(line, text.replace(char::is_control, " ")));
        }
    }
    let hint = "At the foot of every page, such as your terms";
    let text = &mut typed.footer;
    let changed = g.row("Footer Text", theme::Caption::None, hint, |ui| {
        ui.vertical(|ui| {
            ui.set_width(field_w);
            ui.add_space(8.0);
            let field = egui::TextEdit::multiline(text)
                .id_salt(("shop", "footer"))
                .background_color(fill)
                .char_limit(FOOTER_MAX)
                .desired_rows(2)
                .desired_width(field_w);
            let changed = ui.add(field).on_hover_text(hint).changed();
            ui.add_space(8.0);
            changed
        })
        .inner
    });
    if changed {
        let odd = |c: char| c.is_control() && c != '\n';
        asked = Some(ShopAsk::Text(|s| &mut s.footer, text.replace(odd, " ")));
    }
    let hint = "The paper every report is made for";
    let mut paper = shop.paper.unwrap_or(region);
    g.row("Paper", theme::Caption::None, hint, |ui| {
        let papers = [
            (Paper::Letter, "Letter", "8.5 by 11 inches"),
            (Paper::A4, "A4", "210 by 297 mm"),
        ];
        if theme::segmented(ui, &mut paper, &papers) {
            asked = Some(ShopAsk::Paper(paper));
        }
    });
    asked
}

/// The logo's row: Choose… with none, else the logo with Replace… and
/// Remove.
fn logo_row(g: &mut theme::Group<'_>, logo: Option<&Result<Logo, String>>) -> Option<ShopAsk> {
    let mut asked = None;
    let hint = "A PNG or JPEG picture, copied into the app's settings folder";
    let unread = match logo {
        Some(Err(e)) => Some(format!("Couldn't read it: {e}")),
        _ => None,
    };
    let caption = unread.as_deref().map_or(theme::Caption::None, |e| {
        theme::Caption::Alert(theme::Alert::Warning, e)
    });
    g.row("Logo", caption, hint, |ui| {
        if let Some(Ok(l)) = logo {
            let r =
                ui.allocate_exact_size(l.fitted(Vec2::new(LOGO_W, LOGO_H)), egui::Sense::hover());
            l.paint(ui.painter(), r.0);
        }
        let choose = match logo {
            None => "Choose…",
            Some(_) => "Replace…",
        };
        if ui.button(choose).on_hover_text(hint).clicked() {
            asked = Some(ShopAsk::ChooseLogo);
        }
        if logo.is_some()
            && (ui.button("Remove"))
                .on_hover_text("Print no logo, and delete the app's copy of it")
                .clicked()
        {
            asked = Some(ShopAsk::RemoveLogo);
        }
    });
    asked
}
