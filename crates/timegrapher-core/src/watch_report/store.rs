//! The user's own watch reports, and the shop printed on them (#1866): one
//! file, `reports.json` in the settings folder, kept as
//! [`crate::named_store`] keeps a list. The shop's logo is a copy of its
//! own beside it. The file holds the names of the fields a report prints,
//! never what a watch has in them.
//!
//! What a later version of the app adds to it is kept as it was: a key this
//! one doesn't know in `later`, a level of pages in [`TakePages::Later`].

use super::Paper;
use crate::library::{self, same_field};
use crate::named_store::{self, Named};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA: &str = "timegrapher.reports/1";
const STORE_FILE: &str = "reports.json";

/// What the logo's copy is called, before an id of its own and its ending.
const LOGO: &str = "report-logo-";
/// The largest picture taken as a logo: a photo is under it, and it is
/// read whole for each report.
const LOGO_MAX_BYTES: u64 = 20_000_000;

/// The most letters in one of the shop's lines, and in its footer: about
/// two lines of the header, and four of the footer.
pub const LINE_MAX: usize = 120;
pub const FOOTER_MAX: usize = 400;
/// The most lines typed into the footer: it is on every page, and the
/// report needs the room.
const FOOTER_LINES: usize = 6;

/// A report New Report makes is called this (then "New Report 2"…).
pub const NEW_REPORT_NAME: &str = "New Report";

/// The field every report starts with.
const CUSTOMER: &str = "Customer";

/// The shop, printed on every page of every report. An empty one is left
/// out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shop {
    /// Its logo's file in the settings folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    pub name: String,
    pub address: String,
    pub phone: String,
    pub email: String,
    pub website: String,
    pub footer: String,
    /// None until it is chosen: the paper of the computer's region.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<Paper>,
    #[serde(flatten)]
    pub(super) later: Map<String, Value>,
}

/// The footer as typed or kept: past its most lines a new one goes on along the
/// last.
pub fn footer_text(typed: &str) -> String {
    let mut lines = 1;
    let mut keep = |c: char| match c {
        '\n' if lines < FOOTER_LINES => {
            lines += 1;
            c
        }
        c if c.is_control() => ' ',
        c => c,
    };
    typed.chars().map(&mut keep).collect()
}

/// What a report has of each take after its first page.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TakePages {
    #[default]
    None,
    /// A page with its figures, its rate and amplitude through the take and
    /// its test's results.
    Results,
    /// The same, then the steadiness, the isochronism and the cycles in each
    /// position.
    Everything,
    /// One of a later version of the app, by its word in the file: prints
    /// none here.
    #[serde(untagged)]
    Later(String),
}

impl TakePages {
    /// Whether each take has pages.
    pub(super) fn printed(&self) -> bool {
        matches!(self, TakePages::Results | TakePages::Everything)
    }
}

/// One of the user's reports: what it prints beside what every report
/// does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    /// The fields of the watch's that are ticked, by label.
    pub fields: Vec<String>,
    #[serde(default)]
    pub watch_notes: bool,
    #[serde(default)]
    pub watch_photos: bool,
    #[serde(default)]
    pub take_note: bool,
    #[serde(default)]
    pub take_photos: bool,
    #[serde(default)]
    pub table: bool,
    #[serde(default)]
    pub differences: bool,
    #[serde(default)]
    pub take_pages: TakePages,
    #[serde(flatten)]
    pub(super) later: Map<String, Value>,
}

impl Template {
    /// A new report called `name`: the customer, the take's note and every
    /// part of the first page. Everything else is the user's to tick.
    pub fn new(name: &str) -> Template {
        Template {
            name: name.to_string(),
            fields: vec![CUSTOMER.to_string()],
            watch_notes: false,
            watch_photos: false,
            take_note: true,
            take_photos: false,
            table: true,
            differences: true,
            take_pages: TakePages::None,
            later: Map::new(),
        }
    }

    /// The reports the app starts with.
    fn first() -> Vec<Template> {
        let standard = Template {
            take_pages: TakePages::Results,
            ..Template::new("Standard")
        };
        let full = Template {
            take_pages: TakePages::Everything,
            ..Template::new("Full")
        };
        vec![Template::new("Summary"), standard, full]
    }

    pub fn ticks(&self, label: &str) -> bool {
        self.fields.iter().any(|f| same_field(f, label))
    }

    /// Tick or untick the field `label`.
    pub fn tick(&mut self, label: &str, on: bool) {
        self.fields.retain(|f| !same_field(f, label));
        if on {
            self.fields.push(label.to_string());
        }
    }

    /// The report as it prints: its ticks among the fields every watch has
    /// (`listed`, [`library::Library::fields`]), in their order. One removed
    /// from every watch keeps its tick for when it is added again.
    pub fn printing(&self, listed: &[String]) -> Template {
        let fields = listed.iter().filter(|f| self.ticks(f)).cloned();
        Template {
            fields: fields.collect(),
            ..self.clone()
        }
    }

    /// What is ticked, as the report's card lists it: "Customer, Take Note".
    pub fn ticked_words(&self) -> String {
        let mut all: Vec<&str> = self.fields.iter().map(String::as_str).collect();
        let rest = [
            (self.watch_notes, "Watch Notes"),
            (self.watch_photos, "Watch Photos"),
            (self.take_note, "Take Note"),
            (self.take_photos, "Take Photos"),
        ];
        all.extend(rest.iter().filter(|r| r.0).map(|r| r.1));
        match all.is_empty() {
            true => "None".into(),
            false => all.join(", "),
        }
    }

    /// How long the report is: "1 page, then 1 for each take".
    pub fn pages_words(&self) -> String {
        let photos = match (self.watch_photos, self.take_photos) {
            (true, true) => Some("the photos"),
            (true, false) => Some("the watch's photos"),
            (false, true) => Some("the take's photos"),
            (false, false) => None,
        };
        let takes = match self.take_pages {
            TakePages::None | TakePages::Later(_) => None,
            TakePages::Results => Some("1 for each take"),
            TakePages::Everything => Some("several for each take"),
        };
        let then = [takes, photos].into_iter().flatten();
        (std::iter::once("1 page").chain(then).collect::<Vec<_>>()).join(", then ")
    }

    /// Said of a report with a part this version of the app doesn't know.
    pub fn later_words(&self) -> Option<&'static str> {
        let later = !self.later.is_empty() || matches!(self.take_pages, TakePages::Later(_));
        later.then_some("Part of this report needs a newer version of Open Timegrapher")
    }
}

impl Named for Template {
    const WHAT: &'static str = "report";

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }
}

/// The shop and every report kept, in the order of their cards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReportStore {
    schema: String,
    #[serde(default)]
    pub shop: Shop,
    pub reports: Vec<Template>,
    #[serde(flatten)]
    later: Map<String, Value>,
}

impl Default for ReportStore {
    fn default() -> Self {
        ReportStore {
            schema: SCHEMA.to_string(),
            shop: Shop::default(),
            reports: Template::first(),
            later: Map::new(),
        }
    }
}

/// Where the user's reports live, beside their test plans.
pub fn path() -> Option<PathBuf> {
    crate::clockstore::config_dir().map(|d| d.join(STORE_FILE))
}

impl ReportStore {
    /// The store file `p`; the reports the app starts with if it does
    /// not exist.
    pub fn load_from(p: &Path) -> Result<ReportStore, String> {
        named_store::load(p, ReportStore::check)
    }

    /// Change the store file `p` under its lock; an error leaves it as it
    /// was. Gives `change`'s result and the store as written.
    pub fn update_at<T>(
        p: &Path,
        change: impl FnOnce(&mut ReportStore) -> Result<T, String>,
    ) -> Result<(T, ReportStore), String> {
        named_store::update("reports", p, ReportStore::check, change)
    }

    fn check(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!("schema \"{}\", expected \"{SCHEMA}\"", self.schema));
        }
        if self.reports.is_empty() {
            return Err("there is no report in it".into());
        }
        // A file a user can edit: no path in it leads out of the folder.
        let ours = |l: &String| {
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
            l.starts_with(LOGO) && l.chars().all(plain)
        };
        if let Some(l) = self.shop.logo.as_ref().filter(|l| !ours(l)) {
            return Err(format!("\"{l}\" is not a logo's file"));
        }
        named_store::check(&self.reports)
    }

    pub fn get(&self, name: &str) -> Option<&Template> {
        named_store::get(&self.reports, name)
    }

    /// Keep `report` in place of the one called `was`, or at the end
    /// ([`named_store::save`]).
    pub fn save(&mut self, report: Template, was: Option<&str>) -> Result<(), String> {
        named_store::save(&mut self.reports, report, was)
    }

    /// Make to the report called `was.name` what changed from `was`, as its
    /// card showed it, to `now`, and nothing else: another copy of the app
    /// may have changed the rest since. None where it isn't kept any more.
    pub fn change(&mut self, was: &Template, now: &Template) -> Option<()> {
        let kept = named_store::get_mut(&mut self.reports, &was.name)?;
        for label in was.fields.iter().chain(&now.fields) {
            if was.ticks(label) != now.ticks(label) {
                kept.tick(label, now.ticks(label));
            }
        }
        for (kept, was, now) in [
            (&mut kept.watch_notes, was.watch_notes, now.watch_notes),
            (&mut kept.watch_photos, was.watch_photos, now.watch_photos),
            (&mut kept.take_note, was.take_note, now.take_note),
            (&mut kept.take_photos, was.take_photos, now.take_photos),
            (&mut kept.table, was.table, now.table),
            (&mut kept.differences, was.differences, now.differences),
        ] {
            if was != now {
                *kept = now;
            }
        }
        if was.take_pages != now.take_pages {
            kept.take_pages = now.take_pages.clone();
        }
        Some(())
    }

    /// New Report: one with every start of its own; its name.
    pub fn add(&mut self) -> String {
        let name = named_store::free_name(&self.reports, NEW_REPORT_NAME);
        self.reports.push(Template::new(&name));
        name
    }

    /// Duplicate ([`named_store::duplicate`]).
    pub fn duplicate(&mut self, name: &str) -> Option<String> {
        named_store::duplicate(&mut self.reports, name)
    }

    /// Forget the report called `name`, unless it is the last.
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        if self.reports.len() < 2 {
            return Err(KEEP_ONE.into());
        }
        named_store::remove(&mut self.reports, name);
        Ok(())
    }
}

/// Why the last report can't be deleted.
pub const KEEP_ONE: &str = "Keep at least one report";

/// Take a copy of the picture `from` as the shop's logo, beside the store
/// file `p`; the copy it had goes.
pub fn set_logo(p: &Path, from: &Path) -> Result<ReportStore, String> {
    let failed = |e: std::io::Error| format!("{}: {e}", from.display());
    if fs::metadata(from).map_err(failed)?.len() > LOGO_MAX_BYTES {
        return Err(format!(
            "The logo's file is larger than {} MB",
            LOGO_MAX_BYTES / 1_000_000
        ));
    }
    let bytes = fs::read(from).map_err(failed)?;
    let ending = match &bytes[..] {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xff, 0xd8, 0xff, ..] => "jpg",
        _ => return Err("A logo is a PNG or JPEG picture".into()),
    };
    let name = format!("{LOGO}{}.{ending}", library::new_id());
    // A store that can't be read keeps its logo, and takes no copy.
    ReportStore::load_from(p)?;
    let copy = p.with_file_name(&name);
    if let Some(dir) = p.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    library::write_atomic(&copy, &bytes)?;
    let changed = change_logo(p, Some(name));
    if changed.is_err() {
        let _ = fs::remove_file(copy);
    }
    changed
}

/// Where the logo of `shop`, kept in the store file `p`, is.
pub fn logo_path(p: &Path, shop: &Shop) -> Option<PathBuf> {
    shop.logo.as_ref().map(|l| p.with_file_name(l))
}

/// The shop without its logo, whose copy goes.
pub fn remove_logo(p: &Path) -> Result<ReportStore, String> {
    change_logo(p, None)
}

fn change_logo(p: &Path, to: Option<String>) -> Result<ReportStore, String> {
    let (was, store) = ReportStore::update_at(p, |s| Ok(std::mem::replace(&mut s.shop.logo, to)))?;
    // One left behind is only a file too many.
    if let Some(was) = was {
        let _ = fs::remove_file(p.with_file_name(was));
    }
    Ok(store)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
