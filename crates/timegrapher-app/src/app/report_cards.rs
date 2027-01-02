//! Settings › Reports (#1866): Your Shop's card ([`super::report_shop`]),
//! then a card for each watch report kept, then New Report's tile, in the
//! grid of `settings_cards`. A report's card has its name, how long it is,
//! a small picture of its page ([`super::report_page`]), and what it prints
//! beside what every report does. Every change is kept at once in core's
//! store ([`ReportStore`]).

use super::report_page::{Logo, Page};
use super::settings_cards::{self, CARD_GAP, CARD_PAD};
use super::*;
use timegrapher_core::watch_report::store::{
    self, ReportStore, TakePages, Template, KEEP_ONE, NEW_REPORT_NAME,
};
use timegrapher_core::watch_report::Paper;

/// A card's least width, points: a station's.
const REPORT_CARD_W: f32 = 440.0;
/// Between a card's small page and its rows.
const PAGE_GAP: f32 = 16.0;
/// Choose…'s sheet, points: its width, and the room its title, its button
/// and the window's edges take of the window's height.
const CHOOSE_W: f32 = 380.0;
const CHOOSE_ROUND: f32 = 220.0;

const NAME_HINT: &str = "The report's name, as Save Watch Report lists it";
const NEEDS_NAME: &str = "Give the report a name";
const NO_SETTINGS_FOLDER: &str = "There is no settings folder to keep reports in";
/// The row that says what is ticked, and Choose…'s sheet's title.
const PRINTED: &str = "Fields, Notes and Photos";

/// A card under the first is narrow, one over the second wide, points.
const NARROW: f32 = 500.0;
const ROOMY: f32 = 640.0;

/// How wide the small page is on a card `w` wide.
fn page_w(w: f32) -> f32 {
    match w {
        w if w < NARROW => 140.0,
        w if w > ROOMY => 200.0,
        _ => 170.0,
    }
}

/// Which card of the page: Your Shop's, the one of the report named, or New
/// Report's tile.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Card {
    Shop,
    Report(String),
    New,
}

/// The reports and the shop kept, app-wide, and what their page asks.
pub(super) struct Reports {
    /// Where they are kept (`reports.json` in the settings folder); none
    /// where there is no settings folder, and in tests until one is given.
    pub(super) path: Option<PathBuf>,
    /// As last read or written.
    pub(super) kept: Result<ReportStore, String>,
    /// Why the last change on a card wasn't kept, shown on it.
    pub(super) error: Option<(Card, String)>,
    /// The report Delete Report… asks about, while it asks.
    pub(super) deleting: Option<String>,
    /// The report whose list Choose… shows, while it does.
    pub(super) choosing: Option<String>,
    /// The paper of this computer's region.
    pub(super) region: Paper,
    /// The logo as last read, by the name of its file: a new logo is a new
    /// file.
    logo: Option<(String, Result<Logo, String>)>,
    /// Each card's small page, drawn again when what it shows changes.
    pages: Vec<Page>,
    /// The reports opened once saved.
    #[cfg(test)]
    pub(super) opened: Vec<PathBuf>,
}

impl Default for Reports {
    fn default() -> Self {
        Reports {
            path: None,
            kept: Ok(ReportStore::default()),
            error: None,
            deleting: None,
            choosing: None,
            region: crate::paper_region::paper(),
            logo: None,
            pages: Vec::new(),
            #[cfg(test)]
            opened: Vec::new(),
        }
    }
}

impl Reports {
    /// The reports at `path`, read now.
    pub(super) fn at(path: Option<PathBuf>) -> Reports {
        let kept =
            (path.as_deref()).map_or_else(|| Ok(ReportStore::default()), ReportStore::load_from);
        Reports {
            path,
            kept,
            ..Reports::default()
        }
    }

    /// The names of the reports, in the order of their cards; none where
    /// they couldn't be read.
    pub(super) fn names(&self) -> Vec<String> {
        let kept = self.kept.as_ref();
        kept.map_or_else(
            |_| Vec::new(),
            |s| s.reports.iter().map(|r| r.name.clone()).collect(),
        )
    }

    /// `change` made to what is kept; the error, on `card`, where it
    /// wasn't.
    pub(super) fn change<T>(
        &mut self,
        card: Card,
        change: impl FnOnce(&mut ReportStore) -> Result<T, String>,
    ) -> Option<T> {
        self.write(card, |p| ReportStore::update_at(p, change))
    }

    /// `write` made to the store file, and the store as written kept; the
    /// error, on `card`, where it wasn't.
    pub(super) fn write<T>(
        &mut self,
        card: Card,
        write: impl FnOnce(&Path) -> Result<(T, ReportStore), String>,
    ) -> Option<T> {
        let written = match &self.path {
            Some(p) => write(p),
            None => Err(NO_SETTINGS_FOLDER.into()),
        };
        match written {
            Ok((out, store)) => {
                self.error = None;
                self.kept = Ok(store);
                Some(out)
            }
            Err(e) => {
                self.error = Some((card, e));
                None
            }
        }
    }

    /// Why the last change on `card` wasn't kept.
    pub(super) fn error_on(&self, card: &Card) -> Option<&str> {
        let on = self.error.as_ref().filter(|(c, _)| c == card);
        on.map(|(_, e)| e.as_str())
    }

    /// Where the shop's logo is.
    pub(super) fn logo_path(&self) -> Option<PathBuf> {
        store::logo_path(self.path.as_deref()?, &self.kept.as_ref().ok()?.shop)
    }

    /// The shop's logo, read once; or why it can't be.
    pub(super) fn logo(&mut self, ctx: &egui::Context) -> Option<&Result<Logo, String>> {
        let path = self.logo_path()?;
        let name = file_name(&path);
        if self.logo.as_ref().is_none_or(|(n, _)| *n != name) {
            self.logo = Some((name, Logo::read(ctx, &path)));
        }
        self.logo.as_ref().map(|(_, l)| l)
    }
}

/// What a report's card asked for.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum ReportAsk {
    /// The report as changed, its name as it was.
    Changed(Template),
    /// Its name typed anew.
    Rename(String),
    /// The list of what it can print.
    Choose,
    Duplicate,
    Delete,
}

impl TimegrapherApp {
    /// Settings › Reports: Your Shop, the reports, then New Report's tile.
    pub(super) fn reports_page(&mut self, ui: &mut egui::Ui) {
        let store = match &self.reports.kept {
            Ok(s) => s.clone(),
            Err(e) => {
                let words = format!("Couldn't read the reports kept: {e}");
                let c = theme::pal(ui).text_secondary;
                ui.add(egui::Label::new(RichText::new(words).color(c)).wrap());
                return;
            }
        };
        let reports = &store.reports;
        self.reports.pages.resize_with(reports.len(), Page::default);
        let logo = self.reports.logo(ui.ctx()).cloned();
        let mut asked = None;
        let mut new_report = false;
        let id = egui::Id::new("report cards");
        settings_cards::card_grid(ui, id, REPORT_CARD_W, reports.len() + 2, |ui, c, w| {
            if c == 0 {
                self.shop_card(ui, w, &store.shop, logo.as_ref());
                return;
            }
            let Some(report) = reports.get(c - 1) else {
                let hint = "Make a report, then choose what it prints";
                let error = self.reports.error_on(&Card::New);
                new_report = settings_cards::new_tile(ui, w, (NEW_REPORT_NAME, hint), error);
                return;
            };
            let read = logo.as_ref().and_then(|l| l.as_ref().ok());
            let region = self.reports.region;
            let page = &mut self.reports.pages[c - 1];
            let prints = report.printing(&listed(&self.library));
            page.follow(&prints, (&store.shop, read, region), self.position_names);
            let card = CardIn {
                page: &self.reports.pages[c - 1],
                logo: read,
                error: self.reports.error_on(&Card::Report(report.name.clone())),
                last: reports.len() == 1,
                ticked: prints.ticked_words(),
            };
            if let Some(a) = report_card(ui, c - 1, report, w, &card) {
                asked = Some((c - 1, a));
            }
        });
        ui.add_space(CARD_GAP);
        if let Some((c, a)) = asked {
            self.report_asked(&reports[c].name, a);
        }
        if new_report {
            self.new_report_pressed(ui.ctx());
        }
    }

    /// The card of the report `name` asked `a`.
    pub(super) fn report_asked(&mut self, name: &str, a: ReportAsk) {
        let card = Card::Report(name.to_string());
        match a {
            ReportAsk::Changed(r) => {
                let was = self.reports.kept.as_ref().ok().and_then(|s| s.get(name));
                let was = was.unwrap_or(&r).clone();
                self.reports
                    .change(card, |s| s.change(&was, &r).ok_or(GONE.to_string()));
            }
            ReportAsk::Rename(to) => {
                self.reports.change(card, |s| {
                    let to = to.trim();
                    if to.is_empty() {
                        return Err(NEEDS_NAME.into());
                    }
                    let mut r = s.get(name).cloned().ok_or(GONE)?;
                    r.name = to.to_string();
                    s.save(r, Some(name))
                });
            }
            ReportAsk::Choose => self.reports.choosing = Some(name.to_string()),
            ReportAsk::Duplicate => {
                self.reports
                    .change(card, |s| s.duplicate(name).ok_or(GONE.to_string()));
            }
            ReportAsk::Delete => self.reports.deleting = Some(name.to_string()),
        }
    }

    /// New Report: one named as core names a new one, its name selected to
    /// type over.
    pub(super) fn new_report_pressed(&mut self, ctx: &egui::Context) {
        let made = self.reports.change(Card::New, |s| Ok(s.add()));
        if let Some(name) = made {
            let id = name_id(self.reports.names().len() - 1, &name);
            settings_cards::edit_name(ctx, settings_cards::name_field_id(id));
        }
    }

    /// Delete Report…'s question, asked once.
    pub(super) fn delete_report_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = self.reports.deleting.clone() else {
            return;
        };
        let question = format!("Delete the report \"{name}\"? Reports already saved are kept.");
        let delete = ("Delete Report", "Delete it");
        let answer = settings_cards::delete_sheet(
            (ctx, "delete report"),
            &question,
            delete,
            "Keep the report",
        );
        if answer.is_some() {
            self.reports.deleting = None;
        }
        if answer == Some(true) {
            let card = Card::Report(name.clone());
            self.reports.change(card, |s| s.remove(&name));
        }
    }

    /// Choose…'s sheet: what the report prints of the watch and of the
    /// take, each ticked or not.
    pub(super) fn choose_printed_dialog(&mut self, ctx: &egui::Context) {
        let Some(name) = self.reports.choosing.clone() else {
            return;
        };
        let kept = self.reports.kept.as_ref().ok();
        let Some(mut report) = kept.and_then(|s| s.get(&name)).cloned() else {
            self.reports.choosing = None;
            return;
        };
        let was = report.clone();
        let offered = listed(&self.library);
        let error = self.reports.error_on(&Card::Report(name.clone()));
        let mut done = false;
        let modal = theme::sheet(egui::Id::new("choose printed")).show(ctx, |ui| {
            ui.set_width(CHOOSE_W);
            ui.label(RichText::new(PRINTED).font(theme::semibold(15.0)));
            settings_cards::head_caption(ui, &name);
            ui.add_space(8.0);
            let most = (ctx.content_rect().height() - CHOOSE_ROUND).max(0.0);
            theme::scroll(egui::ScrollArea::vertical())
                .id_salt("choose printed")
                .max_height(most)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    printed_list(ui, &offered, &mut report);
                });
            if let Some(e) = error {
                ui.add(egui::Label::new(RichText::new(e).color(theme::pal(ui).bad)).wrap());
            }
            ui.add_space(12.0);
            let button = theme::DialogButton::new(theme::Role::Default, "Done", "");
            done = theme::dialog_buttons(ui, &[button]).is_some();
        });
        if report != was {
            self.report_asked(&name, ReportAsk::Changed(report));
        }
        if done || modal.should_close() {
            self.reports.choosing = None;
        }
    }
}

/// The fields every watch has; before the first watch, those it will have.
fn listed(library: &Result<Option<library::Library>, String>) -> Vec<String> {
    match library {
        Ok(Some(l)) => l.fields().to_vec(),
        _ => library::FIRST_FIELDS.map(String::from).to_vec(),
    }
}

/// Another copy of the app deleted it.
const GONE: &str = "This report isn't kept any more";

/// Choose…'s ticks: the `offered` fields, then the notes and photos.
fn printed_list(ui: &mut egui::Ui, offered: &[String], report: &mut Template) {
    let head = |ui: &mut egui::Ui, words: &str| {
        let c = theme::pal(ui).text_secondary;
        ui.label(RichText::new(words).font(theme::semibold(13.0)).color(c));
    };
    let filled = "Printed for a watch that has it filled in";
    head(ui, "On the Watch");
    for field in offered {
        let mut on = report.ticks(field);
        if ui.checkbox(&mut on, field).on_hover_text(filled).changed() {
            report.tick(field, on);
        }
    }
    ui.checkbox(&mut report.watch_notes, "Notes")
        .on_hover_text("The watch's own notes");
    ui.checkbox(&mut report.watch_photos, "Photos")
        .on_hover_text("The watch's photos, on pages of their own after the report");
    ui.add_space(10.0);
    head(ui, "On Each Take");
    ui.checkbox(&mut report.take_note, "Note")
        .on_hover_text("The take's note");
    ui.checkbox(&mut report.take_photos, "Photos")
        .on_hover_text("The take's photos, on pages of their own after the report");
}

/// What a report's card draws besides the report.
struct CardIn<'a> {
    page: &'a Page,
    logo: Option<&'a Logo>,
    error: Option<&'a str>,
    /// The only report, which can't be deleted.
    last: bool,
    /// What it prints of what is ticked with Choose….
    ticked: String,
}

/// What the name of report `c`, `name` as kept, is typed as.
fn name_id(c: usize, name: &str) -> egui::Id {
    egui::Id::new(("report card name", c, name))
}

/// Report `c`'s card, `w` wide; what it asked.
fn report_card(
    ui: &mut egui::Ui,
    c: usize,
    report: &Template,
    w: f32,
    card: &CardIn,
) -> Option<ReportAsk> {
    let mut asked = None;
    settings_cards::card_frame(ui, w, |ui| {
        let name = (name_id(c, &report.name), &report.name[..], NAME_HINT);
        let words = [
            Some(report.pages_words()),
            report.later_words().map(Into::into),
        ];
        let caption = words.into_iter().flatten().collect::<Vec<_>>().join("\n");
        asked = settings_cards::named_head(ui, w, Icon::Document, name, &caption, card.error)
            .map(ReportAsk::Rename);
        let pad = egui::Margin::symmetric(CARD_PAD as i8, 12);
        egui::Frame::new().inner_margin(pad).show(ui, |ui| {
            let w = w - 2.0 * CARD_PAD;
            ui.set_width(w);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = PAGE_GAP;
                card.page.show(ui, page_w(w + 2.0 * CARD_PAD), card.logo);
                ui.vertical(|ui| {
                    if let Some(a) = theme::rows(ui, |g| report_rows(g, report, &card.ticked)) {
                        asked = Some(a);
                    }
                });
            });
            ui.add_space(12.0);
            if let Some(a) = card_foot(ui, card.last) {
                asked = Some(a);
            }
        });
    });
    asked
}

/// The rows beside a report's page: what is ticked with Choose…, and its
/// switches.
fn report_rows(g: &mut theme::Group<'_>, report: &Template, ticked: &str) -> Option<ReportAsk> {
    let mut asked = None;
    let hint = "What this report prints of the watch and the take, where it is filled in";
    g.row(PRINTED, theme::Caption::Text(ticked), hint, |ui| {
        if ui.button("Choose…").on_hover_text(hint).clicked() {
            asked = Some(ReportAsk::Choose);
        }
    });
    let mut changed = report.clone();
    for (on, words, hint) in [
        (
            &mut changed.table,
            "Table of Positions",
            "Rate, amplitude and beat error in each position",
        ),
        (
            &mut changed.differences,
            "Differences Between Positions",
            "The largest difference in rate, the vertical positions less the horizontal, and \
             the largest beat error",
        ),
    ] {
        g.row(words, theme::Caption::None, hint, |ui| {
            theme::switch(ui, on).on_hover_text(hint);
        });
    }
    pages_row(g, &mut changed.take_pages);
    if changed != *report {
        asked = Some(ReportAsk::Changed(changed));
    }
    asked
}

/// The narrowest rows with Pages for Each Take's name and its three choices
/// on one line, points.
const CHOICES_BESIDE: f32 = 380.0;

/// What the report has of each take: its choices beside the name, or under it
/// on a narrow card.
fn pages_row(g: &mut theme::Group<'_>, pages: &mut TakePages) {
    let choices = [
        (&TakePages::None, "None", "The first page alone"),
        (
            &TakePages::Results,
            "Results",
            "A page with the take's averages, its rate and amplitude over the take, and \
             the results that aren't on the first page",
        ),
        (
            &TakePages::Everything,
            "Everything",
            "The same, then the steadiness, the isochronism and the cycles in each \
             position with 5 minutes of beats",
        ),
    ];
    let was = pages.clone();
    let pick = |ui: &mut egui::Ui| {
        let mut picked = &was;
        if theme::segmented(ui, &mut picked, &choices) {
            *pages = picked.clone();
        }
    };
    let (name, hint) = (
        "Pages for Each Take",
        "What the report has of each take after its first page",
    );
    match g.ui.available_width() < CHOICES_BESIDE {
        true => g.row_under(name, theme::Caption::None, hint, pick),
        false => g.row(name, theme::Caption::None, hint, pick),
    }
}

/// A card's foot: Duplicate and Delete Report… at the right, the last
/// report's greyed.
fn card_foot(ui: &mut egui::Ui, last: bool) -> Option<ReportAsk> {
    let mut asked = None;
    let size = Vec2::new(ui.available_width(), theme::CONTROL_H);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        if ui
            .add_enabled(!last, egui::Button::new("Delete Report…"))
            .on_hover_text("Delete the report. It asks first.")
            .on_disabled_hover_text(KEEP_ONE)
            .clicked()
        {
            asked = Some(ReportAsk::Delete);
        }
        if ui
            .button("Duplicate")
            .on_hover_text("Keep a copy of the report, to change")
            .clicked()
        {
            asked = Some(ReportAsk::Duplicate);
        }
    });
    asked
}

#[cfg(test)]
#[path = "report_cards_tests.rs"]
mod tests;
