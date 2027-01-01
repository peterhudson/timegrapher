//! The Watches view's parts: the library's watches as a list, one watch's
//! details and takes, and the form for a watch's details. The app owns
//! the library and acts on what these return.

use crate::app::position::Names;
use crate::app::read_progress;
use crate::app::DEFAULT_LIFT_DEG;
use crate::calibre_ui::Calibres;
use crate::fields;
use crate::photos::{Thumb, Thumbs};
use crate::theme::{self, DialogButton, Role};
use eframe::egui::{self, RichText, Sense, Vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use timegrapher_core::complication::Saved;
use timegrapher_core::figure_text::true_minus;
use timegrapher_core::library::{length_text, size_text, Reading, TakeTest};
use timegrapher_core::library::{
    Field, FieldKind, FromCalibre, Library, Take, Unread, Watch, WatchEntry,
};
use timegrapher_core::plan::takes::TakesRow;
use timegrapher_core::plan::words;
use timegrapher_core::session::Position;

pub const HELP: &[&str] = &[
    "Your watches, each with its details and every take made of it, kept in the Watches \
     folder (Settings > General says where).",
    "## Getting There",
    "- Watches is the window's second view: the switch in the top row, or View > Watches \
     (Ctrl+2, Cmd+2 on a Mac), shows it. Bench (Ctrl+1) goes back.",
    "- A take keeps running behind it. Open on a take, or starting one from a watch, goes to \
     the Bench.",
    "## Watches",
    "- Pick a watch to see its takes and to start a new one. Save then saves the take into \
     that watch, named by when it started.",
    "- New Watch… adds a watch: only its name is needed.",
    "- Its calibre, lift angle and beat rate set up each new take of it, and can be changed \
     for one take without changing the watch.",
    "- Pick a watch, then Listen, Positions Test, Dynamic Poise Test, Power Reserve Test or \
     Complication Test: each is a new take on the microphone, saved into the watch when it stops.",
    "- Test Plan runs a saved plan's steps one after another, on a stand or by hand, each step its \
     own take.",
    "## Photos",
    "- Add Photos… copies photos of the picked watch into its folder, each kept as it is \
     (JPEG, PNG, TIFF, or HEIC as an iPhone takes them).",
    "- They show as a strip under its details, and the first by name leads its row in the \
     list.",
    "- Click one to open it in your photo viewer, or right-click it to show its folder or \
     delete it.",
    "## Takes",
    "- Each take is a row of the Takes table: when it started, its positions, its length, its \
     own reading as the command line reads it, and the space it uses.",
    "- A test plan's takes sit under one row with its start time, name and steps done: click it \
     to show or hide them. With that row picked, Open reads an ended plan's Cycle takes as one \
     run-down.",
    "- The reading is worked out the first time it is shown, then kept.",
    "- Clicking a row picks it. Open, at the right of the Takes title, or a double click opens \
     it in a tab of its own, or goes to the tab that already has it.",
    "- Right-clicking it, or …, offers Keep Analysis Only… (keeping what was measured and \
     deleting the sound, to save space), Move To, Set Wind, Note… and Delete….",
    "- Note… keeps a note of your own with the take, such as work done on the watch. It shows \
     under the take's figures; saving it empty removes it.",
    "## Adding a Recording",
    "- Open Recording… and Open Folder… in the File menu ask whether to add a recording from \
     outside your watches to one of them, or just to open it.",
    "- Adding one asks for anything its files don't say.",
    "## Quick Listen",
    "- Quick Listen (the Listen button on the Listen card, with no watch picked) keeps \
     nothing until you Save it: into a watch, or into a folder.",
    "- Its sound goes without a question when you quit or start another take, unless it has a \
     note or photos.",
    "- A take saved into Unsorted is listed at the top of the watches until you file it under \
     a watch (right-click it, then File Under a Watch) or delete it.",
    "- Keep in a Watch works while Quick Listen still listens: the take is that watch's from \
     then, and Stop saves it into the watch.",
];

/// How the list is sorted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Name,
    LastTake,
    Size,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Name, Sort::LastTake, Sort::Size];

    pub fn words(self) -> &'static str {
        match self {
            Sort::Name => "Name",
            Sort::LastTake => "Last Take",
            Sort::Size => "Size",
        }
    }
}

/// The time `utc` (RFC 3339) names, in this computer's time zone, as a
/// take folder is named: `2026-10-20 14.32`.
pub fn local_minute(utc: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(utc).ok()?;
    Some(
        t.with_timezone(&chrono::Local)
            .format(timegrapher_core::library::TAKE_NAME_TIME)
            .to_string(),
    )
}

/// The watches to list: those matching `search` (in the name, the calibre,
/// the notes or a field's value, ignoring case), in `sort`'s order. A
/// watch an older version marked Archived is listed like any other.
pub fn shown<'a>(lib: &'a Library, search: &str, sort: Sort) -> Vec<&'a WatchEntry> {
    let key = search.trim().to_lowercase();
    let mut v: Vec<&WatchEntry> = lib
        .watches
        .iter()
        .filter(|e| {
            let w = &e.watch;
            key.is_empty()
                || std::iter::once(w.name.as_str())
                    .chain(w.calibre.as_deref())
                    .chain(w.notes.as_deref())
                    .chain(w.fields.iter().map(|f| f.value.as_str()))
                    .any(|s| s.to_lowercase().contains(&key))
        })
        .collect();
    match sort {
        // The library keeps them by name.
        Sort::Name => {}
        Sort::LastTake => v.sort_by_cached_key(|e| std::cmp::Reverse(e.last_start())),
        Sort::Size => v.sort_by_key(|e| std::cmp::Reverse(e.bytes())),
    }
    v
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What leads a row in the list: nothing, when no watch listed has a
/// photo; else the watch's first photo, or a tile with its initial while
/// there is none (or it is still being read, or can't be).
#[derive(Clone, Copy)]
pub enum Lead<'a> {
    None,
    Photo(Option<&'a egui::TextureHandle>, &'a str),
}

/// A square tile `rect` holding `tex` cropped to a square, or the
/// initial of `name` on a plain tile.
fn tile(ui: &egui::Ui, rect: egui::Rect, tex: Option<&egui::TextureHandle>, name: &str) {
    let pal = theme::pal(ui);
    let p = ui.painter_at(rect);
    match tex {
        Some(t) => {
            let [w, h] = t.size().map(|v| v as f32);
            let (cw, ch) = if w > h { (h / w, 1.0) } else { (1.0, w / h) };
            let uv = egui::Rect::from_center_size(egui::pos2(0.5, 0.5), Vec2::new(cw, ch));
            egui::Image::new((t.id(), rect.size()))
                .uv(uv)
                .corner_radius(rect.width().min(rect.height()) * 0.15)
                .paint_at(ui, rect);
        }
        None => {
            p.rect_filled(rect, rect.width() * 0.15, pal.control);
            let initial: String = name.trim().chars().take(1).collect();
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                initial.to_uppercase(),
                theme::semibold(rect.height() * 0.45),
                pal.text_secondary,
            );
        }
    }
}

/// A row that can be clicked: `top` and its `right` on one line, `below`
/// in small grey type under it, after its `lead`.
fn row(
    ui: &mut egui::Ui,
    picked: bool,
    lead: Lead,
    top: &str,
    right: &str,
    below: &[String],
    hint: &str,
) -> egui::Response {
    found_row(ui, picked, lead, top, right, below, hint, "")
}

/// Where `key` is found in `text`, ignoring case, as byte ranges of
/// `text`, in order and not overlapping. Nothing for an empty key.
pub fn found_in(text: &str, key: &str) -> Vec<std::ops::Range<usize>> {
    let key: Vec<char> = key.chars().flat_map(char::to_lowercase).collect();
    if key.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        // Match char by char, each lowered, so the ranges stay on
        // `text`'s own boundaries.
        let mut lowered = Vec::new();
        let mut j = i;
        while j < chars.len() && lowered.len() < key.len() {
            lowered.extend(chars[j].1.to_lowercase());
            j += 1;
        }
        if lowered == key {
            let end = chars.get(j).map_or(text.len(), |c| c.0);
            found.push(chars[i].0..end);
            i = j;
        } else {
            i += 1;
        }
    }
    found
}

/// `text` in `font` and `color`, with what `key` finds in it in `accent`.
fn found_job(
    text: &str,
    key: &str,
    font: egui::FontId,
    color: egui::Color32,
    accent: egui::Color32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut at = 0;
    let add = |job: &mut egui::text::LayoutJob, s: &str, c| {
        job.append(s, 0.0, egui::TextFormat::simple(font.clone(), c));
    };
    for r in found_in(text, key) {
        add(&mut job, &text[at..r.start], color);
        add(&mut job, &text[r.clone()], accent);
        at = r.end;
    }
    add(&mut job, &text[at..], color);
    job
}

/// A list row, what the search found in its name and the line under it
/// in the accent colour.
#[allow(clippy::too_many_arguments)]
fn found_row(
    ui: &mut egui::Ui,
    picked: bool,
    lead: Lead,
    top: &str,
    right: &str,
    below: &[String],
    hint: &str,
    key: &str,
) -> egui::Response {
    let pal = theme::pal(ui);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::click());
    if picked {
        ui.painter().rect_filled(rect, 6.0, pal.control_active);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, pal.control_hover);
    }
    let mut left = rect.left() + 8.0;
    if let Lead::Photo(tex, name) = lead {
        let r = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, rect.top() + 4.0),
            Vec2::splat(32.0),
        );
        tile(ui, r, tex, name);
        left = r.right() + 8.0;
    }
    let p = ui.painter_at(rect);
    let size = p.text(
        egui::pos2(rect.right() - 8.0, rect.top() + 12.0),
        egui::Align2::RIGHT_CENTER,
        right,
        egui::FontId::proportional(12.0),
        pal.text_secondary,
    );
    // Nothing runs off the row: the name stops short of the size, cut with
    // "…", and the line under it keeps only the parts that fit, in order.
    let name_room = (size.left() - 8.0 - left).max(0.0);
    let name = cut(
        ui,
        found_job(top, key, theme::semibold(13.0), pal.text, pal.accent),
        name_room,
    );
    p.galley(
        egui::pos2(left, rect.top() + 12.0 - name.size().y / 2.0),
        name,
        pal.text,
    );
    let room = (rect.right() - 8.0 - left).max(0.0);
    let small = egui::FontId::proportional(11.5);
    let line = fitted(ui, below, &small, room);
    let line = cut(
        ui,
        found_job(&line, key, small, pal.text_secondary, pal.accent),
        room,
    );
    p.galley(
        egui::pos2(left, rect.top() + 29.0 - line.size().y / 2.0),
        line,
        pal.text_secondary,
    );
    resp.on_hover_text(hint)
}

/// `job` on one line no wider than `width`, cut short with "…".
fn cut(ui: &egui::Ui, mut job: egui::text::LayoutJob, width: f32) -> std::sync::Arc<egui::Galley> {
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// `parts` joined by " · ", keeping as many from the first as fit in
/// `width` whole; the first is kept always, to be cut short if need be.
fn fitted(ui: &egui::Ui, parts: &[String], font: &egui::FontId, width: f32) -> String {
    let wide = |t: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_owned(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    let mut line = String::new();
    for (i, part) in parts.iter().enumerate() {
        let next = if i == 0 {
            part.clone()
        } else {
            format!("{line} · {part}")
        };
        if i > 0 && wide(&next) > width {
            break;
        }
        line = next;
    }
    line
}

/// A watch's size in the list, once it is a megabyte or more: an empty
/// folder's "0 bytes" says nothing.
fn list_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        size_text(bytes)
    } else {
        String::new()
    }
}

/// The list: one row per watch, led by its first photo when any watch
/// listed has one. The id of the watch clicked, if any. `writing` is
/// the takes being recorded.
pub fn list(
    ui: &mut egui::Ui,
    watches: &[&WatchEntry],
    marked: Option<&str>,
    thumbs: &mut Thumbs,
    shows: Option<&str>,
    search: &str,
    writing: &[Recording],
) -> Option<String> {
    let key = search.trim();
    let mut picked = None;
    let photos = watches.iter().any(|e| !e.photos.is_empty());
    for e in watches {
        let w = &e.watch;
        let tex = e
            .photos
            .first()
            .and_then(|p| match thumbs.get(ui.ctx(), p) {
                Thumb::Ready(t) => Some(t.clone()),
                _ => None,
            });
        let lead = if photos {
            Lead::Photo(tex.as_ref(), &w.name)
        } else {
            Lead::None
        };
        let mut below = Vec::new();
        let shown = match shows {
            Some(label) => w
                .fields
                .iter()
                .find(|f| f.label == label && !f.value.trim().is_empty())
                .map(|f| format!("{label}: {}", f.value)),
            None => w.calibre.clone().filter(|c| !c.is_empty()),
        };
        if let Some(c) = shown {
            below.push(c);
        }
        below.push(count(e.takes.len(), "take", "takes"));
        let last = e.last_start().map(|t| t.to_rfc3339());
        if let Some(t) = last.and_then(|t| timegrapher_core::library::date_text(&t)) {
            below.push(format!("last {t}"));
        }
        let (size, hover) = crate::size_wait::size_or_wait(
            &e.dir,
            writing,
            "Show this watch's details and takes.",
            || list_size(e.bytes()),
        );
        if found_row(
            ui,
            marked == Some(w.id.as_str()),
            lead,
            &w.name,
            &size,
            &below,
            &hover,
            key,
        )
        .clicked()
        {
            picked = Some(w.id.clone());
        }
    }
    picked
}

/// A line for each folder that can't be read, under the watches, as its
/// watch or take is not listed (#4038): its folder, when one was clicked.
pub fn unread_lines(ui: &mut egui::Ui, unread: &[Unread]) -> Option<PathBuf> {
    let mut picked = None;
    for u in unread {
        let words = format!("{} can't be read", u.name);
        let line = theme::alert_label(ui, theme::Alert::Warning, &words, false);
        // Over the words too, which would take the pointer to be selected.
        let line = ui
            .interact(line.rect, line.id.with("folder"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "It is left as it is. Click to show its folder.\n\n{}",
                u.why.trim_end()
            ));
        if line.clicked() {
            picked = Some(u.dir.clone());
        }
    }
    picked
}

/// Unsorted's row, at the top of the list (led by a tile when the
/// watches' rows have photos): whether it was clicked. `writing` is
/// the takes being recorded.
pub fn unsorted_row(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    tiled: bool,
    marked: bool,
    writing: &[Recording],
) -> bool {
    let (size, hover) = crate::size_wait::size_or_wait(
        &e.dir,
        writing,
        "Quick Listen again: no watch, no calibre, the default lift angle and the beat rate \
         found from the beats. Shows the takes not yet filed under a watch.",
        || list_size(e.bytes()),
    );
    row(
        ui,
        marked,
        if tiled {
            Lead::Photo(None, UNSORTED_TAKES)
        } else {
            Lead::None
        },
        UNSORTED_TAKES,
        &size,
        &[
            "Quick Listen, no watch".to_string(),
            count(e.takes.len(), "take", "takes"),
        ],
        &hover,
    )
    .clicked()
}

/// The list's row for Quick Listen and the takes it kept.
pub const UNSORTED_TAKES: &str = "Unsorted Takes";

/// What stands for a watch's details above Unsorted's takes.
pub fn unsorted_details(ui: &mut egui::Ui) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(UNSORTED_TAKES).font(theme::semibold(16.0)));
    ui.label(
        RichText::new(
            "Quick Listen: no watch, no calibre, the default lift angle and the beat rate \
             found from the beats. Its takes are kept here until you file each under a \
             watch or delete it.",
        )
        .color(pal.text_secondary),
    );
}

/// What to do with one of a watch's photos.
#[derive(Debug, Clone, PartialEq)]
pub enum PhotoAction {
    /// In the computer's own viewer.
    Open(PathBuf),
    /// Its folder, in the file manager.
    Show(PathBuf),
    Delete(PathBuf),
}

/// How tall a photo's tile in [`photo_strip`] is, points.
pub const PHOTO_H: f32 = 88.0;

/// Why nothing in the watches can be changed here.
pub const ONLY_READS: &str = "This copy of the app can only read your watches";

/// The photos [`photo_strip`] shows.
pub struct Strip<'a> {
    pub photos: &'a [PathBuf],
    /// Whose they are, "watch" or "take", as the hovers say it.
    pub of: &'a str,
    /// Why none can be deleted, if none can.
    pub refused: Option<&'a str>,
    /// Those of them not copied in yet: the person's own files, which are
    /// only taken off, never deleted.
    pub not_copied: &'a [PathBuf],
}

/// Photos as a row of tiles, in name order (a watch's first leads its row
/// in the list); one that can't be read says so, with its name, instead of
/// a picture.
pub fn photo_strip(ui: &mut egui::Ui, strip: &Strip, thumbs: &mut Thumbs) -> Option<PhotoAction> {
    let mut act = None;
    let pal = theme::pal(ui);
    crate::theme::scroll(egui::ScrollArea::horizontal())
        .id_salt("photo strip")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for p in strip.photos {
                    let name = folder_label(p);
                    let (tex, failed) = match thumbs.get(ui.ctx(), p) {
                        Thumb::Ready(t) => (Some(t.clone()), None),
                        Thumb::Loading => (None, None),
                        Thumb::Failed(why) => (None, Some(why.clone())),
                    };
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(PHOTO_H), Sense::click());
                    let hint = match (&tex, &failed) {
                        (Some(_), _) => format!("{name}. Click to open it in your photo viewer."),
                        (None, Some(why)) => format!(
                            "{name} can't be shown here ({why}). Click to open it in your \
                             photo viewer."
                        ),
                        (None, None) => format!("{name}, being read"),
                    };
                    if tex.is_some() {
                        tile(ui, rect, tex.as_ref(), &name);
                    } else {
                        ui.painter().rect_filled(rect, PHOTO_H * 0.15, pal.control);
                        if failed.is_some() {
                            let galley = ui.painter().layout(
                                format!("{name}\nCan't be shown"),
                                egui::FontId::proportional(11.0),
                                pal.text_secondary,
                                rect.width() - 12.0,
                            );
                            let at = rect.center() - galley.size() / 2.0;
                            ui.painter().galley(at, galley, pal.text_secondary);
                        } else {
                            let r = egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0));
                            ui.put(r, egui::Spinner::new().size(16.0).color(pal.text_secondary));
                        }
                    }
                    let resp = resp.on_hover_text(hint);
                    if resp.clicked() {
                        act = Some(PhotoAction::Open(p.clone()));
                    }
                    resp.context_menu(|ui| act = photo_menu(ui, p, strip).or(act.take()));
                }
            });
        });
    act
}

/// The menu of the photo `p` in `strip`.
fn photo_menu(ui: &mut egui::Ui, p: &Path, strip: &Strip) -> Option<PhotoAction> {
    let mut act = None;
    if ui
        .button("Open")
        .on_hover_text("Open this photo in your photo viewer")
        .clicked()
    {
        act = Some(PhotoAction::Open(p.into()));
    }
    if ui
        .button(crate::settings_window::show_in_words())
        .on_hover_text(format!(
            "Open the folder holding this {}'s photos",
            strip.of
        ))
        .clicked()
    {
        act = Some(PhotoAction::Show(p.into()));
    }
    ui.separator();
    let (name, hint) = match strip.not_copied.iter().any(|n| n == p) {
        true => (
            "Remove",
            "Take this photo off the note. The file stays where it is.",
        ),
        false => ("Delete…", "Delete this photo for good. It asks first."),
    };
    if ui
        .add_enabled(strip.refused.is_none(), egui::Button::new(name))
        .on_hover_text(hint)
        .on_disabled_hover_text(strip.refused.unwrap_or_default())
        .clicked()
    {
        act = Some(PhotoAction::Delete(p.into()));
    }
    act
}

/// What to do with a take.
#[derive(Debug, Clone, PartialEq)]
pub enum TakeAction {
    /// Picked in the list, not opened.
    Pick(PathBuf),
    /// Open it in a tab of its own (#4685).
    Open(PathBuf),
    Show(PathBuf),
    /// Save Watch Report… (#1866).
    Report(PathBuf, String),
    KeepAnalysis(PathBuf),
    /// To the watch of this id.
    MoveTo(PathBuf, String),
    Delete(PathBuf),
    /// Stop keeping a take as its analysis.
    CancelKeep(PathBuf),
    SetWind(PathBuf, Option<f64>),
    /// Note…: open the Take Note window on this take (#2222).
    Note(PathBuf),
    /// Pick a plan run's row (`pick`, the run's file) and show its takes
    /// under it (A8, #3437); with no pick, hide them and drop the pick.
    ShowPlan {
        run: String,
        pick: Option<PathBuf>,
    },
    /// Open a plan run as one run-down, its row picked.
    OpenRun {
        run: String,
        pick: Option<PathBuf>,
    },
}

/// A take being recorded now, and the name of the station recording it
/// where that isn't the one on show (#3479).
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub take: PathBuf,
    pub station: Option<String>,
}

#[cfg(test)]
impl Recording {
    /// `take` being recorded on the station on show.
    pub fn on_show(take: &Path) -> Self {
        Recording {
            take: take.to_path_buf(),
            station: None,
        }
    }
}

/// What the takes list needs besides the watch: the other watches (id,
/// name) to move a take to, whether the library can be changed, the
/// take being kept as its analysis with how far along it is (0 to 1),
/// and whether these are Unsorted's takes, to be filed under a watch.
pub struct TakesContext<'a> {
    pub others: &'a [(String, String)],
    pub writable: bool,
    pub keeping: Option<(&'a std::path::Path, f32)>,
    pub unsorted: bool,
    /// The take picked in the list, or a plan run's file where its row is;
    /// the one on show (open, or opening), and the one the session on the Bench writes (on show, or recording).
    pub picked: Option<&'a std::path::Path>,
    pub on_show: Option<&'a std::path::Path>,
    pub held: Option<&'a std::path::Path>,
    /// The takes still being recorded, each while its bench's input runs
    /// (#2027, #3479).
    pub writing: &'a [Recording],
    /// The takes' own readings, as far as they are worked out.
    pub readings: &'a TakeReadings,
    /// The plan runs whose takes are shown under their row (A8), by id;
    /// the ones a bench runs now; and now, Unix seconds, for their words.
    pub plans_open: &'a std::collections::BTreeSet<String>,
    pub plans_running: &'a [String],
    /// The names of the watch reports kept, in order; none where they
    /// couldn't be read.
    pub reports: &'a [String],
    pub now_unix: f64,
}

impl TakesContext<'_> {
    /// Whether the take in `dir` is the one on the Bench: open there, or
    /// the session's own, recording or saved (#1981).
    pub fn on_bench(&self, dir: &std::path::Path) -> bool {
        self.on_show == Some(dir) || self.held == Some(dir)
    }

    /// Whether the take in `dir` is still being recorded, on any bench:
    /// its length, figures and size in the library are from its first
    /// write, so its row says none of them (#2027).
    pub fn being_written(&self, dir: &std::path::Path) -> bool {
        self.recording(dir).is_some()
    }

    /// The take in `dir` being recorded, if it is.
    fn recording(&self, dir: &std::path::Path) -> Option<&Recording> {
        self.writing.iter().find(|r| r.take == dir)
    }
}

/// No plan run shown open: a [`TakesContext`] for a test.
#[cfg(test)]
pub(crate) static NO_PLANS_OPEN: std::collections::BTreeSet<String> =
    std::collections::BTreeSet::new();

pub use crate::take_readings::poise_rows::PoiseRow;
pub use crate::take_readings::{TakeReading, TakeReadings};

/// What a take measured and is, in a line: core's facts for it with its
/// own reading ([`Take::facts_read_in`]), as `timegrapher watches` lists
/// them, its positions named in `names` (#3858).
pub fn take_line(
    t: &Take,
    test: Option<TakeTest>,
    reading: Option<&Reading>,
    names: Names,
) -> String {
    t.facts_read_in(test, reading, names).join(" · ")
}

/// The words under a watch's name in its header: its calibre, beat rate
/// and lift angle, then its added fields, each named. The beat rate and
/// lift angle are the ones its takes start with: the calibre's where the
/// table gives them, else the watch's own ([`Calibres::watch_bph`]).
pub fn subline(w: &Watch, cal: &Calibres) -> String {
    let mut parts: Vec<String> = Vec::new();
    match w.calibre.as_deref().filter(|c| !c.is_empty()) {
        Some(c) => parts.push(c.to_string()),
        None => parts.push("Calibre not set".into()),
    }
    if let Some(b) = cal.watch_bph(w) {
        parts.push(format!("{b} bph"));
    }
    if let Some(l) = cal.watch_lift(w) {
        parts.push(format!("lift {}°", fields::plain(l)));
    }
    for f in w.fields.iter().filter(|f| !f.value.trim().is_empty()) {
        parts.push(format!("{}: {}", f.label, f.value));
    }
    parts.join(" · ")
}

/// What was asked in a watch's header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderAction {
    Edit,
    AddPhotos,
}

/// A watch's header: its first photo (or its initial), its name and
/// [`subline`], and Edit… and Add Photos… at the right, greyed out with
/// `locked`'s reason when the library can't be changed.
pub fn header(
    ui: &mut egui::Ui,
    e: &WatchEntry,
    cal: &Calibres,
    thumbs: &mut Thumbs,
    locked: Option<&str>,
) -> Option<HeaderAction> {
    let pal = theme::pal(ui);
    let w = &e.watch;
    let tex = e
        .photos
        .first()
        .and_then(|p| match thumbs.get(ui.ctx(), p) {
            Thumb::Ready(t) => Some(t.clone()),
            _ => None,
        });
    let mut act = None;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        tile(ui, rect, tex.as_ref(), &w.name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ok = locked.is_none();
            let why = locked.unwrap_or_default();
            if ui
                .add_enabled(ok, theme::secondary(ui, "Add Photos…"))
                .on_hover_text(
                    "Copy photos of this watch into its folder (JPEG, PNG, HEIC from an \
                     iPhone, or TIFF). The first by name leads its row in the list.",
                )
                .on_disabled_hover_text(why)
                .clicked()
            {
                act = Some(HeaderAction::AddPhotos);
            }
            if ui
                .add_enabled(ok, theme::secondary(ui, "Edit…"))
                .on_hover_text("Change this watch's details")
                .on_disabled_hover_text(why)
                .clicked()
            {
                act = Some(HeaderAction::Edit);
            }
            // In what the buttons leave.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(&w.name).font(theme::semibold(16.0)));
                ui.add(
                    egui::Label::new(
                        RichText::new(subline(w, cal))
                            .small()
                            .color(pal.text_secondary),
                    )
                    .truncate(),
                );
            });
        });
    });
    act
}

/// A section's title row, always one control tall so nothing moves when
/// what is at its right comes and goes: `title`, a `count` after it, and
/// `right` laid out from the right edge.
pub fn title_row(
    ui: &mut egui::Ui,
    title: &str,
    count: Option<usize>,
    right: impl FnOnce(&mut egui::Ui),
) {
    let pal = theme::pal(ui);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), theme::CONTROL_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(Vec2::new(ui.available_width(), theme::CONTROL_H));
            ui.label(RichText::new(title).font(theme::semibold(13.0)));
            if let Some(n) = count {
                ui.label(RichText::new(n.to_string()).color(pal.text_secondary));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
        },
    );
}

/// A panel's margin inside its edge, points.
const PANEL_MARGIN: i8 = 8;

/// A rounded panel for a section's content.
pub fn panel<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let pal = theme::pal(ui);
    egui::Frame::new()
        .fill(pal.raised.gamma_multiply(0.6))
        .corner_radius(egui::CornerRadius::same(theme::CONTROL_RADIUS + 2))
        .inner_margin(egui::Margin::same(PANEL_MARGIN))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// New Take's buttons with nothing asked ([`new_take_tiles`]).
#[cfg(test)]
pub fn new_take_buttons(
    ui: &mut egui::Ui,
    names: &[(&str, &str, &str)],
    why: Option<&str>,
) -> Option<usize> {
    new_take_tiles(ui, names, why, None)
}

/// A question New Take buttons ask before they start: the buttons'
/// indices, and the menu's contents for the button of that index, which
/// say whether a pick was made (the menu then closes).
pub type NewTakeAsk<'a> = (&'a [usize], &'a mut dyn FnMut(usize, &mut egui::Ui) -> bool);

/// New Take's buttons (name, hover, caption), equal, each with its caption
/// under it, as many to a row as [`new_take_row`] says (#1634); Listen, the default, is the blue
/// one. Which was pressed, if any. While `why` says so, they are greyed
/// out with that reason. The button `ask` names opens its menu instead
/// of being pressed (#1862, M9: Power Reserve Test and Test Plan ask
/// which station).
pub fn new_take_tiles(
    ui: &mut egui::Ui,
    names: &[(&str, &str, &str)],
    why: Option<&str>,
    mut ask: Option<NewTakeAsk<'_>>,
) -> Option<usize> {
    let mut pressed = None;
    let gap = 10.0;
    let tile = |n: usize| (ui.available_width() - (n as f32 - 1.0) * gap) / n as f32;
    let row_n = new_take_row(ui, names, tile);
    let w = tile(row_n).max(80.0);
    // Its own spacing, so what follows it keeps the page's.
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = gap;
        for (row, chunk) in names.chunks(row_n).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (k, &b) in chunk.iter().enumerate() {
                    let i = row * row_n + k;
                    let mut asked = match &mut ask {
                        Some((at, menu)) if at.contains(&i) => {
                            Some(move |ui: &mut egui::Ui| menu(i, ui))
                        }
                        _ => None,
                    };
                    let menu = asked
                        .as_mut()
                        .map(|m| m as &mut dyn FnMut(&mut egui::Ui) -> bool);
                    if new_take_button(ui, (i, b), w, why, menu) {
                        pressed = Some(i);
                    }
                }
            });
        }
    });
    pressed
}

/// How many of New Take's `names` go in a row, `tile(n)` wide each: all
/// of them where every name and caption is whole ([`new_take_fits`]),
/// else as many as fit with the rows as even as can be (3 + 2, then
/// 2 + 2 + 1), and one where none fits.
pub fn new_take_row(
    ui: &egui::Ui,
    names: &[(&str, &str, &str)],
    tile: impl Fn(usize) -> f32,
) -> usize {
    (1..=names.len())
        .map(|rows| names.len().div_ceil(rows))
        .find(|&n| new_take_fits(ui, names, tile(n)))
        .unwrap_or(1)
}

/// Whether every button name (with its padding) and caption of New
/// Take's `names` is whole on one line in a tile `w` wide, less its
/// panel's margins.
pub fn new_take_fits(ui: &egui::Ui, names: &[(&str, &str, &str)], w: f32) -> bool {
    let inside = w - 2.0 * f32::from(PANEL_MARGIN);
    let width = |text: &str, style: egui::TextStyle| {
        let font = style.resolve(ui.style());
        ui.painter()
            .layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    };
    let padding = 2.0 * ui.spacing().button_padding.x;
    names.iter().all(|(name, _, caption)| {
        width(name, egui::TextStyle::Button) + padding <= inside
            && width(caption, egui::TextStyle::Small) <= inside
    })
}

/// One of [`new_take_tiles`], the `i`th, `w` wide: whether it was
/// pressed. With a `menu`, a press opens it instead.
fn new_take_button(
    ui: &mut egui::Ui,
    (i, (name, hint, caption)): (usize, (&str, &str, &str)),
    w: f32,
    why: Option<&str>,
    menu: Option<&mut dyn FnMut(&mut egui::Ui) -> bool>,
) -> bool {
    let pal = theme::pal(ui);
    let mut pressed = false;
    ui.allocate_ui_with_layout(
        Vec2::new(w, 64.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.set_width(w);
            panel(ui, |ui| {
                let b = if i == 0 {
                    theme::primary(ui, name)
                } else {
                    theme::secondary(ui, name)
                };
                let r = ui
                    .add_enabled(
                        why.is_none(),
                        b.min_size(Vec2::new(ui.available_width(), 26.0)),
                    )
                    .on_hover_text(hint)
                    .on_disabled_hover_text(why.unwrap_or_default());
                match menu {
                    Some(menu) => {
                        egui::Popup::menu(&r).show(|ui| {
                            if menu(ui) {
                                ui.close();
                            }
                        });
                    }
                    None => pressed = r.clicked(),
                }
                // One line, so the buttons stay level.
                ui.vertical_centered(|ui| {
                    ui.add(
                        egui::Label::new(RichText::new(caption).small().color(pal.text_secondary))
                            .truncate(),
                    );
                });
            });
        },
    );
    pressed
}

/// A take's start in its row: `2026-10-22 09:10` (core's
/// [`date_time_text`](timegrapher_core::library::date_time_text)), in this computer's
/// time zone. A take copied in without its `session.json` (#1272) shows
/// the start its folder's name gives (core's `named_start`, its recording
/// computer's time), and a dash when neither says: never the name itself,
/// which would put a second form in the column and its position beside
/// the Position column's.
pub fn started_words(t: &Take) -> String {
    use timegrapher_core::library::{date_time_text, DATE_TIME_SHOWN};
    if let Some(d) = t.started_utc.as_deref().and_then(date_time_text) {
        return d;
    }
    t.named_start
        .as_deref()
        .and_then(|n| chrono::NaiveDateTime::parse_from_str(n, "%Y-%m-%dT%H:%M").ok())
        .map_or_else(|| "—".into(), |d| d.format(DATE_TIME_SHOWN).to_string())
}

/// A Positions Test take's positions measured and its Mean row: rate,
/// amplitude and beat error over those positions, the figures its table shows (core `session::sourced_indices`
/// on its saved results); `None` for any other take. Read once per change
/// of the results file.
pub fn positions_means(dir: &std::path::Path) -> Option<(usize, [Option<f64>; 3])> {
    positions_summary(dir).map(|m| (m.0, m.1))
}

/// Whether a take's row shows a dim dash for its figures: a Power
/// Reserve Test's, as they are hour by hour in the take; a Complication
/// Test's, as they are off and on in it (#3652); and a Positions
/// Test or a Dynamic Poise Test with none, stopped before any position
/// was measured, not blanks (#2007, #2010). One rule for its cells and
/// their dimming (Vernon on #2021).
fn dashed(t: &Take, test: Option<(TakeTest, [Option<f64>; 3])>) -> bool {
    t.is_power_reserve() || matches!(test, Some((_, [None, None, None])))
}

/// The guided test a take's row names, with the figures its saved
/// results give: a Positions Test's Mean row; none for a Dynamic Poise
/// Test, whose figures are its stops read again from the take
/// ([`poise_figures`], #2010).
pub fn row_test(dir: &std::path::Path) -> Option<(TakeTest, [Option<f64>; 3])> {
    match timegrapher_core::library::take_test(dir)? {
        TakeTest::Positions => positions_means(dir).map(|m| (TakeTest::Positions, m.1)),
        test => Some((test, [None; 3])),
    }
}

/// [`row_test`] for the take `t` in the folder `dir`, a Complication
/// Test's too, which its session file tells.
fn take_row_test(t: &Take, dir: &std::path::Path) -> Option<(TakeTest, [Option<f64>; 3])> {
    row_test(dir).or_else(|| t.test(dir).map(|k| (k, [None; 3])))
}

/// A Positions Test take's count of positions, its Mean row, and its
/// hover's paragraphs under the row's figures: what the means are of and
/// the Beat Error lines.
pub type TestSummary = (usize, [Option<f64>; 3], String);

/// The [`TestSummary`] of the results a test kept.
pub fn test_summary(f: &crate::guided::FullWind) -> TestSummary {
    let t = crate::guided::kept_table(f);
    let means = [t.mean_rate, t.mean_amplitude, t.mean_beat_error];
    let over = [0, 1].map(|i| (t.mean_over[i], means[i].is_some()));
    let mut text = means_hover(t.rows.len(), over);
    if !t.beat_error_lines.is_empty() {
        text.push_str(&format!("\n\n{}", t.beat_error_lines.join(" ")));
    }
    (t.rows.len(), means, text)
}

/// The [`TestSummary`] of the results kept in the take folder `dir`.
fn positions_summary(dir: &std::path::Path) -> Option<TestSummary> {
    type Cache = std::collections::HashMap<PathBuf, (Option<std::time::SystemTime>, TestSummary)>;
    thread_local! {
        static MEANS: std::cell::RefCell<Cache> = Default::default();
    }
    let file = dir.join(crate::guided::RESULTS_FILE);
    let modified = std::fs::metadata(&file).ok()?.modified().ok();
    MEANS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some((at, means)) = m.get(dir) {
            if *at == modified {
                return Some(means.clone());
            }
        }
        let means = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| crate::guided::FullWind::from_json(&t).ok())
            .map(|f| test_summary(&f))
            .unwrap_or_default();
        m.insert(dir.to_path_buf(), (modified, means.clone()));
        Some(means)
    })
}

/// A take's row in the takes table: Started, Position, Length, Rate (s/d,
/// on the take's clock), Amplitude (°), Beat Error (ms, its size) and Size
/// (MB). A take's figures are its own `reading`, as `session` reads its
/// last position; blank until it is worked out. A guided test's row names
/// the test (`test`, from [`row_test`] with a Dynamic Poise Test's
/// figures read in, [`poise_figures`]): a Positions Test's figures are its
/// Mean row, a Dynamic Poise Test's its pane's Average row (#2010), and
/// a dash when either has none; a Power Reserve Test's are hour by hour
/// in the take and a Complication Test's off and on, so their rows show
/// a dash. Never a test's last window as if
/// it stood for the test.
///
/// Its positions are named in `names`, as the strip and the tests name
/// them (#3462).
pub fn take_cells(
    t: &Take,
    test: Option<(TakeTest, [Option<f64>; 3])>,
    reading: Option<&Reading>,
    names: Names,
) -> [String; 7] {
    let dash = dashed(t, test);
    let codes: Vec<String> = t
        .positions
        .iter()
        .map(|p| Position::parse(p).map_or_else(|| p.clone(), |x| x.short_in(names)))
        .collect();
    let position = if t.is_power_reserve() {
        "Power Reserve".to_string()
    } else if let Some((k, _)) = test {
        // The test's kind; its positions are in the row's hover.
        k.name().to_string()
    } else if codes.len() == 6 {
        "All 6".to_string()
    } else {
        codes.join(", ")
    };
    let length = match (&t.power_reserve, t.duration_s) {
        // One format down the column, a Power Reserve Test's run included.
        // Whole seconds, as the run's own words count them.
        (Some(r), _) => length_text(timegrapher_core::power_reserve::whole_s(r.run_s)),
        (None, Some(d)) => timegrapher_core::take_length::length_text(d),
        _ => String::new(),
    };
    let [rate, amp, be] = if dash {
        [None; 3]
    } else if let Some((_, m)) = test {
        m
    } else {
        [
            reading.and_then(|r| r.rate_s_per_day),
            reading.and_then(|r| r.amplitude_deg),
            reading.and_then(|r| r.beat_error_ms),
        ]
    };
    let figure = |v: Option<String>| {
        if dash {
            "—".to_string()
        } else {
            v.map_or_else(String::new, |v| true_minus(&v))
        }
    };
    let [rate, amp, be] = timegrapher_core::library::figure_texts(rate, amp, be);
    [
        started_words(t),
        position,
        length,
        figure(rate),
        figure(amp),
        figure(be),
        size_text(t.bytes),
    ]
}

/// The takes row's hover on a test's figures: what they stand for, from
/// the positions a Positions Test measured, or a Power Reserve Test's.
fn figures_hover(count: Option<usize>, reserve: bool) -> String {
    match count {
        Some(0) => String::new(),
        Some(1) => "\n\nRate and Amplitude: the one position measured.".into(),
        Some(n) => {
            let of = if n == 6 {
                "six positions".to_string()
            } else {
                format!("{n} positions measured")
            };
            format!("\n\nRate and Amplitude: Mean of the {of}.")
        }
        None if reserve => in_the_take("hour by hour"),
        None => String::new(),
    }
}

/// [`figures_hover`] for a Positions Test of `n` positions, its rate and
/// its amplitude each `over` some of them, with a mean or none: where one
/// measured has no reading or there is no mean, what each is of, a line
/// each when they differ (#2922).
fn means_hover(n: usize, over: [(usize, bool); 2]) -> String {
    if n == 0 || over == [(n, true); 2] {
        return figures_hover(Some(n), false);
    }
    let [rate, amplitude] =
        over.map(|(of, mean)| timegrapher_core::session::mean_of_words(of, n, mean));
    if over[0] == over[1] && over[0].0 > 0 {
        return format!("\n\nRate and Amplitude: {rate}.");
    }
    format!("\n\nRate: {rate}.\nAmplitude: {amplitude}.")
}

/// The hover's words for a Complication Test stopped before its last Off
/// (#3652).
const COMPLICATION_PART: &str =
    "The test was stopped before all three of its stretches, off, on and off, were measured, so \
     it has no On less Off.";

/// The hover's words for a test whose figures are part by part in its
/// take, `by` ("hour by hour", "with the complication off and on"): one format for each
/// (Hugh on #2021).
fn in_the_take(by: &str) -> String {
    format!("\n\nRate, Amplitude and Beat Error are given {by} in the take: open it to see them.")
}

/// The takes table's headings, in [`take_cells`]' order: each name and
/// its unit, drawn on its own line under it (Hugh's ruling on #1086).
pub const TAKE_HEADS: [(&str, &str); 7] = [
    ("Started", ""),
    ("Position", ""),
    ("Length", ""),
    ("Rate", "s/d"),
    ("Amplitude", "°"),
    ("Beat Error", "ms"),
    ("Size", ""),
];

/// The take picked in `e`'s takes, if it is still there.
pub fn picked_take<'a>(e: &'a WatchEntry, cx: &TakesContext) -> Option<&'a Take> {
    e.takes
        .iter()
        .find(|t| cx.picked == Some(e.take_dir(t).as_path()))
}

/// Why the take `t` in `dir` isn't offered Keep Analysis Only, or none
/// when it is: `changes` when the watches can be changed and this take's
/// sound isn't being removed, `keeping` while another's is, and `why` the
/// reason they can't be. Its session file is read only while its menu is
/// open: one that lists each sound file by name is refused here, not after
/// the person confirms (#1279).
fn keep_refused(
    t: &Take,
    dir: &Path,
    (changes, keeping): (bool, bool),
    why: &str,
) -> Option<String> {
    if !t.audio && timegrapher_core::checkpoint::only(dir) {
        // A test kept in parts as it recorded, its save never finished
        // (2c of #1514, Felix).
        Some("This take has no sound to keep: it was recorded with Analysis Only".into())
    } else if !t.audio {
        Some("This take's sound has already been removed".into())
    } else if t.incomplete {
        Some("Files this take lists are missing".into())
    } else if keeping {
        Some("Another take's sound is being removed. Wait for it to finish.".into())
    } else if let Some(b) = take_kept_by_name(dir) {
        Some(b)
    } else {
        (!changes).then(|| why.to_string())
    }
}

/// [`sound_kept_by_name`] for the take in `dir`, as a sentence for the
/// menu: none when its session file can't be read (the removal then says
/// why).
fn take_kept_by_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(timegrapher_core::take::MANIFEST)).ok()?;
    let m = toml::from_str(&text).ok()?;
    timegrapher_core::analysis_take::sound_kept_by_name(&m)
        .map(|why| format!("The sound can't be removed: {why}."))
}

/// A take as "+" › Open a Take lists it: its start, then its position,
/// as the takes table words them ("2026-12-17 09:02 · DU").
pub fn take_menu_words(t: &Take, dir: &Path, names: Names) -> String {
    let cells = take_cells(t, take_row_test(t, dir), None, names);
    match cells[1].is_empty() {
        true => cells[0].clone(),
        false => format!("{} · {}", cells[0], cells[1]),
    }
}

/// Why Move To and Delete… are greyed on a take a running plan still needs
/// ([`timegrapher_core::plan::Run::needs`]).
pub(crate) const PLAN_NEEDS: &str = "A running test plan needs this take for a step to come: \
     Stop Plan… on the Listen card ends it.";

/// Whether a plan a bench runs now still needs the take `t` of `e`'s.
fn plan_needs(e: &WatchEntry, t: &Take, cx: &TakesContext) -> bool {
    let running = |id: &str| cx.plans_running.iter().any(|r| r == id);
    (e.plan_runs.iter().filter(|r| running(r.id())))
        .any(|r| t.plan_run.as_ref().is_some_and(|made| r.needs(made)))
}

/// A take's menu's Move To: the other watches, then Unsorted Takes
/// (#3506); in Unsorted Takes, File Under a Watch. Greyed while the take
/// can't be changed, with why in `fixed`.
pub(crate) fn move_menu(
    ui: &mut egui::Ui,
    dir: &Path,
    cx: &TakesContext,
    fixed: Option<&str>,
) -> Option<TakeAction> {
    let mut to = None;
    let no_watch = cx.unsorted && cx.others.is_empty();
    let words = match cx.unsorted {
        true => "File Under a Watch",
        false => "Move To",
    };
    ui.add_enabled_ui(fixed.is_none() && !no_watch, |ui| {
        theme::long_submenu(ui, words, |ui| {
            for (id, name) in cx.others {
                if theme::menu_name(ui, name, |ui, n| ui.button(n)).clicked() {
                    to = Some(id.clone());
                    ui.close();
                }
            }
            if !cx.unsorted {
                if !cx.others.is_empty() {
                    ui.separator();
                }
                // Its entry's id (core `Library::unsorted`).
                if ui.button("Unsorted Takes").clicked() {
                    to = Some(String::new());
                    ui.close();
                }
            }
        })
        .on_disabled_hover_text(match no_watch {
            true => "There is no watch yet: New Watch… adds one",
            false => fixed.unwrap_or_default(),
        });
    });
    to.map(|id| TakeAction::MoveTo(dir.to_path_buf(), id))
}

/// Why the take in `dir` can't be opened or changed while Keep Analysis
/// Only… removes its sound.
fn being_removed(dir: &Path, cx: &TakesContext) -> Option<&'static str> {
    (cx.keeping.is_some_and(|(k, _)| k == dir))
        .then_some("This take's sound is being removed. Wait for it to finish, or press Cancel.")
}

/// Why Save Watch Report… is greyed out on a take of anything else.
const REPORT_NEEDS: &str = "A watch report is made from a Positions Test";

/// Save Watch Report… where there is one of `reports`, else a list of them;
/// greyed where `refused` says why. The report picked, by name.
fn report_item(ui: &mut egui::Ui, reports: &[String], refused: Option<&str>) -> Option<String> {
    let hint = "Save this Positions Test as a PDF for the watch's owner";
    if reports.len() < 2 || refused.is_some() {
        return ui
            .add_enabled(refused.is_none(), egui::Button::new("Save Watch Report…"))
            .on_hover_text(hint)
            .on_disabled_hover_text(refused.unwrap_or_default())
            .clicked()
            .then(|| reports.first().cloned().unwrap_or_default());
    }
    let mut picked = None;
    theme::long_submenu(ui, "Save Watch Report", |ui| {
        for name in reports {
            let item = |ui: &mut egui::Ui, name| ui.button(name);
            if theme::menu_name(ui, name, item).clicked() {
                picked = Some(name.clone());
            }
        }
    })
    .on_hover_text(hint);
    picked
}

/// A take's menu, for its right click and the Takes row's "…".
fn take_menu(ui: &mut egui::Ui, e: &WatchEntry, t: &Take, cx: &TakesContext) -> Option<TakeAction> {
    let dir = e.take_dir(t);
    let mut act = None;
    let removing = being_removed(&dir, cx);
    let changes = cx.writable && removing.is_none();
    let why = removing.unwrap_or("This copy of the app can only read your watches");
    if ui
        .add_enabled(removing.is_none(), egui::Button::new("Open"))
        .on_hover_text(buttons::OPEN_HINT)
        .on_disabled_hover_text(removing.unwrap_or_default())
        .clicked()
    {
        act = Some(TakeAction::Open(dir.clone()));
    }
    if ui
        .button(crate::settings_window::show_in_words())
        .on_hover_text("Open the take's folder")
        .clicked()
    {
        act = Some(TakeAction::Show(dir.clone()));
    }
    let recording = cx.held == Some(dir.as_path()) && cx.being_written(&dir);
    let refused = removing
        .or(recording.then_some(crate::take_note::RECORDING))
        .or((!timegrapher_core::library::is_positions_test(&dir)).then_some(REPORT_NEEDS));
    if let Some(report) = report_item(ui, cx.reports, refused) {
        act = Some(TakeAction::Report(dir.clone(), report));
    }
    ui.separator();
    // The take recorded on the bench on show refuses these up front, not
    // once confirmed (#2870); one recorded on another bench names the
    // station to stop when asked (Hugh 211 on #3441).
    let refused = if recording {
        Some(crate::take_note::RECORDING.to_string())
    } else {
        keep_refused(t, &dir, (changes, cx.keeping.is_some()), why)
    };
    if ui
        .add_enabled(refused.is_none(), egui::Button::new("Keep Analysis Only…"))
        .on_hover_text(
            "Delete the take's sound to save space and keep its analysis. You are asked \
             first, and told what is lost.",
        )
        .on_disabled_hover_text(refused.unwrap_or_default())
        .clicked()
    {
        act = Some(TakeAction::KeepAnalysis(dir.clone()));
    }
    let fixed = crate::take_note::note_refused((changes, recording), why)
        .or_else(|| plan_needs(e, t, cx).then_some(PLAN_NEEDS));
    act = move_menu(ui, &dir, cx, fixed).or(act);
    let wind = crate::take_wind::set_wind_menu(ui, t, &dir, (changes, cx.held));
    let note = crate::take_note::note_menu_item(ui, &dir, (changes, recording), why);
    let delete = ui
        .add_enabled(fixed.is_none(), theme::destructive(ui, "Delete…"))
        .on_hover_text("Delete the take and its sound. It asks first.")
        .on_disabled_hover_text(fixed.unwrap_or_default())
        .clicked()
        .then(|| TakeAction::Delete(dir.clone()));
    wind.or(note).or(delete).or(act)
}

/// The watch's takes as a table, newest first: a click picks a row, a
/// double click opens it, a right click offers the rest. Nothing is inserted between rows.
pub fn takes_table(ui: &mut egui::Ui, e: &WatchEntry, cx: &TakesContext) -> Option<TakeAction> {
    let pal = theme::pal(ui);
    if e.takes.is_empty() {
        panel(ui, |ui| {
            ui.label(
                RichText::new(if cx.unsorted {
                    "No takes here: a Quick Listen take saved with File > Save waits here until it is filed."
                } else {
                    "No takes yet: each button above keeps one here."
                })
                .color(pal.text_secondary),
            );
        });
        return None;
    }
    let mut act = None;
    panel(ui, |ui| {
        let w = ui.available_width();
        let widths = take_widths(ui, e, cx, w);
        take_heads(ui, &widths, TAKE_ROW_H, pal.text_secondary);
        // A plan run's takes go under its row, in step order (A8, core's
        // one rule); every other take on its own.
        for row in timegrapher_core::plan::takes::rows(e) {
            let a = match row {
                TakesRow::Take(i) => take_row(ui, e, &e.takes[i], cx, &widths, None),
                TakesRow::Plan(g) => {
                    let open = plans::shown_open(e, &g, cx);
                    let mut a = plans::plan_row(ui, e, &g, cx, &widths);
                    for &i in g.takes.iter().filter(|_| open) {
                        let t = &e.takes[i];
                        let step = t.plan_run.as_ref().map(|l| l.step);
                        a = take_row(ui, e, t, cx, &widths, step).or(a);
                    }
                    a
                }
            };
            act = a.or(act.take());
        }
    });
    // A take whose sound is being removed: under the table, never between
    // its rows.
    if let Some(a) = keeping_bar(ui, e, cx) {
        act = Some(a);
    }
    act
}

/// The takes table's column widths in `w` points: each as wide as its
/// heading or its widest cell, Started taking what the others leave.
fn take_widths(ui: &egui::Ui, e: &WatchEntry, cx: &TakesContext, w: f32) -> Vec<f32> {
    // Each column as wide as its heading or its widest cell; Started
    // takes what the others leave.
    let names = crate::app::position::names(ui.ctx());
    let rows: Vec<[String; 7]> = e
        .takes
        .iter()
        .map(|t| row_cells(t, &e.take_dir(t), cx, names).0)
        .collect();
    let pal = theme::pal(ui);
    let text_w = |t: &str, size: f32| text_width(ui.ctx(), t, size, pal.text);
    // Started's tags count in its width.
    let tags_w = |tags: &str| {
        if tags.is_empty() {
            0.0
        } else {
            text_w(tags, 11.0) + 10.0
        }
    };
    let natural: Vec<f32> = (0..7)
        .map(|i| {
            rows.iter()
                .zip(&e.takes)
                .map(|(r, t)| {
                    text_w(&r[i], 12.5)
                        + if i == 0 {
                            tags_w(&take_tags(e, t, cx))
                        } else {
                            0.0
                        }
                })
                .fold(
                    text_w(TAKE_HEADS[i].0, 11.5).max(text_w(TAKE_HEADS[i].1, 11.5)),
                    f32::max,
                )
                + 18.0
        })
        .collect();
    // A plan run's row (A8): its size counts. Its name widens Position
    // only into what Started can spare beyond its widest date and tags,
    // and wraps there, whole, when longer: a long name never squeezes the
    // dates (Hugh 166, Walter's 800 check).
    let mut natural: Vec<f32> = natural
        .into_iter()
        .enumerate()
        .map(|(i, n)| {
            plans::groups(e)
                .filter(|_| i != 1)
                .map(|g| text_w(&plans::plan_cells(e, &g, cx)[i], 12.5) + 18.0)
                .fold(n, f32::max)
        })
        .collect();
    // Position first takes a name's longest word (Walter 202 at 1000).
    natural[1] = natural[1].max(plans::longest_word(e, |x| text_w(x, 12.5)) + 18.0);
    let (started, name) = plans::groups(e).fold((natural[0], 0.0_f32), |(s, n), g| {
        let (date, tags) = plans::started_parts(e, &g, cx);
        let cells = plans::plan_cells(e, &g, cx);
        (
            s.max(text_w(&date, 12.5) + tags_w(&tags) + 18.0),
            n.max(text_w(&cells[1], 12.5) + 18.0),
        )
    });
    let spare = w - started - natural[1..].iter().sum::<f32>();
    natural[1] += (name - natural[1]).clamp(0.0, spare.max(0.0));
    let others: f32 = natural[1..].iter().sum();
    // Started gives way when the figures need the room, so Size never
    // runs past the table; a name cut short ends in "…".
    let first = (w - others).max(80.0);
    std::iter::once(first)
        .chain(natural[1..].iter().copied())
        .collect()
}

/// `t`'s width in the proportional font of `size`.
fn text_width(ctx: &egui::Context, t: &str, size: f32, color: egui::Color32) -> f32 {
    ctx.fonts_mut(|f| {
        f.layout_no_wrap(t.to_string(), egui::FontId::proportional(size), color)
            .size()
            .x
    })
}

/// The takes table's headings, `row_h` high for the names and a line
/// more for their units under them.
fn take_heads(ui: &mut egui::Ui, widths: &[f32], row_h: f32, ink: egui::Color32) {
    let font = egui::FontId::proportional(11.5);
    let line_h = ui.fonts_mut(|f| f.row_height(&font));
    let w = ui.available_width();
    let (head, _) = ui.allocate_exact_size(Vec2::new(w, row_h + line_h), Sense::hover());
    let (names, units) = head.split_top_bottom_at_y(head.top() + row_h);
    for (rect, part) in [(names, 0), (units, 1)] {
        let cells = TAKE_HEADS.map(|h| if part == 0 { h.0 } else { h.1 }.to_string());
        draw_cells(ui, rect, &cells, widths, ink, None, &font);
    }
}

/// A row of the takes table, its `cells` in columns `widths` wide.
fn draw_cells(
    ui: &egui::Ui,
    rect: egui::Rect,
    cells: &[String],
    widths: &[f32],
    color: egui::Color32,
    dim: Option<egui::Color32>,
    font: &egui::FontId,
) {
    let p = ui.painter_at(rect);
    let mut x = rect.left() + 6.0;
    for (i, (c, w)) in cells.iter().zip(widths).enumerate() {
        // Started and Position read from the left, the figures from the right.
        let (pos, align) = if i < 2 {
            (egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER)
        } else {
            (
                egui::pos2(x + w - 12.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
            )
        };
        // A test's figures, part by part in its take, are a dim dash; so
        // is every cell after Started of a take still being recorded.
        let color = dim
            .filter(|_| (3..6).contains(&i) || i >= 1 && c == "—")
            .unwrap_or(color);
        p.text(pos, align, c, font.clone(), color);
        x += w;
    }
}

/// A take's state, shown after its date in small grey words.
fn take_tags(e: &WatchEntry, t: &Take, cx: &TakesContext) -> String {
    // Stand Fault first: it says how far the row's figures can be
    // trusted, and is never left out (Hugh 186).
    let mut tags = Vec::new();
    if !t.stand_notes.is_empty() {
        tags.push(STAND_FAULT);
    }
    let dir = e.take_dir(t);
    if cx.being_written(&dir) {
        tags.push("Recording");
    } else if cx.on_bench(&dir) {
        tags.push("On Show");
    }
    if !t.audio {
        tags.push("Analysis Only");
    }
    if t.incomplete {
        tags.push("Incomplete");
    }
    tags.join(" · ")
}

/// The tag on a take, or a closed plan run, holding a reading a
/// motorised stand flagged (#3053, Hugh 186): one word pair for every
/// case core flags.
pub const STAND_FAULT: &str = "Stand Fault";

/// The tags, joined by " · ", that fit whole in `room` by `w`, from the
/// first: the rest are left out whole, never cut with "…" (Hugh 186). A
/// left-out tag stays in the row's hover.
pub(crate) fn whole_tags(tags: &str, room: f32, w: impl Fn(&str) -> f32) -> String {
    let mut shown = String::new();
    for tag in tags.split(" · ") {
        let next = match shown.is_empty() {
            true => tag.to_string(),
            false => format!("{shown} · {tag}"),
        };
        if w(&next) > room {
            break;
        }
        shown = next;
    }
    shown
}

/// The room, by `w`, Started keeps after a row's date for its tags'
/// Stand Fault: the date gives way first so it shows whole (Hugh 186).
pub(crate) fn stand_fault_room(tags: &str, w: impl Fn(&str) -> f32) -> f32 {
    match tags.starts_with(STAND_FAULT) {
        true => w(STAND_FAULT) + 10.0,
        false => 0.0,
    }
}

/// `t` as it fits in `room` points of `font` (laid out in `color`), cut
/// short with "…" if not.
fn fit_text(
    ctx: &egui::Context,
    t: &str,
    room: f32,
    font: &egui::FontId,
    color: egui::Color32,
) -> String {
    let w = |t: &str| {
        ctx.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font.clone(), color)
                .size()
                .x
        })
    };
    if w(t) <= room {
        return t.to_string();
    }
    let chars: Vec<char> = t.chars().collect();
    let mut n = chars.len();
    while n > 0 && w(&format!("{}…", chars[..n].iter().collect::<String>())) > room {
        n -= 1;
    }
    format!("{}…", chars[..n].iter().collect::<String>().trim_end())
}

/// Which engine read a take's kept reading, for its hover (#1521, Hugh):
/// "Read by Open Timegrapher 1.0.1, engine 3fa2b9c1". Core reads a reading
/// kept by another engine again, so a kept reading is always this one's.
fn engine_line() -> String {
    format!("Read by {}", timegrapher_core::text_report::software())
}

/// Why the cards' figures at Stop can differ from a take's own, on the
/// line after them (#2073; Norm's ruling 3): they read only the last
/// Average Over before Stop, as the sound came in, where the take's are
/// all of its last position read afterwards, which on a long take can be
/// far apart (#2121, Hugh's words). An opened take's cards at its end give
/// the take's own.
pub(crate) const AT_STOP_LINE: &str = "The cards at Stop read only the last Average Over before \
     it, not the whole take, so they can differ from these figures.";

/// A take's own figures as its hover says them, on a line of their own
/// after its facts: which position they are of, where it has more than
/// one, and that they are all of it after settling, so they can
/// differ from the Bench's at Stop, which the line after says for a take
/// listened to (#1979, #2073). Empty for a test's take, whose figures [`figures_hover`] says,
/// or with nothing read.
fn read_line(t: &Take, test: Option<TakeTest>, reading: Option<&Reading>, names: Names) -> String {
    let Some(r) = reading.filter(|_| test.is_none() && !t.is_power_reserve()) else {
        return String::new();
    };
    let figures: Vec<String> =
        timegrapher_core::library::figure_words(r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms)
            .iter()
            .map(|w| true_minus(w))
            .collect();
    if figures.is_empty() {
        return String::new();
    }
    let of = whole_named(
        r.position.as_deref().and_then(Position::parse),
        t.positions.len(),
        names,
    );
    let mut of = of.chars();
    let of: String = of
        .next()
        .map(|c| c.to_uppercase().chain(of).collect())
        .unwrap_or_default();
    // Only a take listened to has figures shown live at Stop: its sound
    // was kept by the recorder, whose session.json gives its start (Hugh 5
    // on #2075).
    let at_stop = if t.started_utc.is_some() {
        format!("\n{AT_STOP_LINE}")
    } else {
        String::new()
    };
    format!("\n{of} after settling: {}{at_stop}", figures.join(" · "))
}

/// What a take's whole reading is of, in words: "the whole take", or
/// "all of Crown Up" for `position` where the take has more
/// than one of its `positions`, named in `names`. The one naming for a
/// take's row and its cards' hover (#1979, #2075).
pub(crate) fn whole_named(position: Option<Position>, positions: usize, names: Names) -> String {
    match position {
        Some(p) if positions > 1 => format!("all of {}", p.words_in(names)),
        _ => "the whole take".to_string(),
    }
}

/// A take's row as its hover says it: the take, its figures, where its
/// reading is, and what a click does. `count` is the positions test's
/// count of positions, where it is one; positions are named in `names`.
fn take_hover(
    t: &Take,
    cx: &TakesContext,
    dir: &Path,
    count: Option<usize>,
    reading: Option<&Reading>,
    names: Names,
) -> String {
    if let Some(r) = cx.recording(dir) {
        return being_written_hover(r.station.as_deref());
    }
    let reserve = t.is_power_reserve();
    let on_show = cx.on_bench(dir);
    // `count` comes only with a Positions Test's results, read already.
    let test = count.map(|_| TakeTest::Positions).or_else(|| t.test(dir));
    let row = cx.readings.poise().of(dir);
    let unread = (reserve && t.power_reserve.is_none()).then_some(dir);
    let why = unread.and_then(|d| timegrapher_core::power_reserve::read_in(d).err());
    let mut figures = match row {
        _ if why.is_some() => format!("\n\n{}", why.unwrap_or_default()),
        _ if t.by_position => in_the_take("hour by hour, and by position,"),
        _ if t.complication_test == Some(Saved::Part) => format!("\n\n{COMPLICATION_PART}"),
        _ if test == Some(TakeTest::Complication) => {
            in_the_take("with the complication off and on")
        }
        Some(PoiseRow::Positions(s)) => s.2.clone(),
        // A Positions Test's results being read again (#3691).
        Some(_) if test == Some(TakeTest::Positions) => String::new(),
        _ => positions_summary(dir).map_or_else(|| figures_hover(count, reserve), |s| s.2),
    };
    if test == Some(TakeTest::Poise) {
        figures.push_str(&poise_hover(row));
    }
    // The notes a stand kept with the take, in a paragraph of their own,
    // one to a line (#3053, #3202, Hugh 186).
    if !t.stand_notes.is_empty() {
        let kind = match test {
            Some(TakeTest::Poise) => crate::guided::Kind::Poise,
            _ => crate::guided::Kind::Positions,
        };
        figures.push_str(&format!(
            "\n\n{}",
            kind.stand_words(&t.stand_notes).join("\n")
        ));
    }
    let again = row.filter(|_| test == Some(TakeTest::Positions));
    match (cx.readings.of(dir), again) {
        (Some(TakeReading::Reading), _) | (_, Some(PoiseRow::Reading)) => figures
            .push_str("\n\nRate, Amplitude and Beat Error: being read from the take's sound."),
        (Some(TakeReading::Read(Err(why))), _) | (_, Some(PoiseRow::Read(Err(why)))) => figures
            .push_str(&format!(
                "\n\nRate, Amplitude and Beat Error: the take couldn't be read: {why}"
            )),
        (Some(TakeReading::Read(Ok(r))), _) if test.is_none() && !r.watch_heard => {
            let why = r.no_watch_said().unwrap_or_default();
            figures.push_str(&format!("\n\nRate, Amplitude and Beat Error: none. {why}."));
        }
        (Some(TakeReading::Read(Ok(_))), _) => figures.push_str(&format!("\n\n{}", engine_line())),
        _ => {}
    }
    // Where a start not recorded in the take comes from, or unknown (#1272).
    let start = match (&t.started_utc, &t.named_start) {
        (Some(_), _) => "",
        (None, Some(_)) => "\n\nStart time from the take folder's name.",
        (None, None) => "\n\nStart time not recorded.",
    };
    // Whole here, as a narrow row cuts it short (#3202).
    let started = match (&t.started_utc, &t.named_start) {
        (None, None) => String::new(),
        _ => format!("Started {}\n", started_words(t)),
    };
    format!(
        "{started}{}{}\n{}{start}{figures}\n\n{}",
        take_line(t, test, None, names),
        read_line(t, test, reading, names),
        timegrapher_core::reading_text::wind_before_take_words(t.wind_h),
        if on_show {
            "This take is on show on the Bench. Right-click for more."
        } else if t.incomplete {
            "Files this take lists are missing (still syncing, or copied in part): it \
             is left as it is. Double-click to open what is there."
        } else {
            "Click to pick this take, double-click to open it. Right-click for more."
        }
    )
}

/// The hover of a take still being recorded (#2027), naming its `station`
/// where that isn't the one on show (Hugh 211, #3479).
fn being_written_hover(station: Option<&str>) -> String {
    format!(
        "This take is being recorded on {}. Its positions, length, figures and size are given \
         here once it stops. Right-click for more.",
        station.unwrap_or("the Bench")
    )
}

/// A take's cells in the takes table and whether its figures are dim: a
/// take still being recorded shows a dim dash after Started, never the
/// positions or figures of its first write (#2027; Gus on #2032).
fn row_cells(t: &Take, dir: &Path, cx: &TakesContext, names: Names) -> ([String; 7], bool) {
    let row = take_row_test(t, dir);
    let poise = cx.readings.poise().of(dir);
    if poise_unread(row, poise) && !cx.being_written(dir) {
        // Its figures blank, as any take's until they are worked out; the
        // hover says where its read is.
        let mut cells = take_cells(t, None, None, names);
        cells[1] = row.map_or_else(String::new, |r| r.0.name().to_string());
        return (cells, false);
    }
    let test = poise_figures(row, poise);
    let mut cells = take_cells(t, test, cx.readings.reading(dir), names);
    if !cx.being_written(dir) {
        let none = test.is_none() && cx.readings.of(dir).is_some_and(reads_no_figure);
        if none {
            let [_, _, _, rate, amplitude, beat_error, _] = &mut cells;
            for c in [rate, amplitude, beat_error] {
                *c = "—".into();
            }
        }
        return (cells, none || dashed(t, test));
    }
    for c in &mut cells[1..] {
        *c = "—".to_string();
    }
    (cells, true)
}

/// Whether a take's reading is worked out and gives no figure: its row
/// then shows a dash, as blank says it is still being read (#3744).
fn reads_no_figure(r: &TakeReading) -> bool {
    match r {
        TakeReading::Reading => false,
        TakeReading::Read(Err(_)) => true,
        TakeReading::Read(Ok(r)) => {
            (r.rate_s_per_day.or(r.amplitude_deg).or(r.beat_error_ms)).is_none()
        }
    }
}

/// A row's test with its figures: a Dynamic Poise Test's are the pane's
/// Average row over its stops, once they are read again from the take
/// (#2010); a Positions Test's its Mean row, read again where its take is
/// read otherwise now (#3691); any other's as [`row_test`] gives them.
fn poise_figures(
    test: Option<(TakeTest, [Option<f64>; 3])>,
    poise: Option<&PoiseRow>,
) -> Option<(TakeTest, [Option<f64>; 3])> {
    match (test, poise) {
        (Some((TakeTest::Poise, _)), Some(PoiseRow::Read(Ok(p)))) => {
            Some((TakeTest::Poise, p.figures))
        }
        (Some((TakeTest::Positions, _)), Some(PoiseRow::Positions(s))) => {
            Some((TakeTest::Positions, s.1))
        }
        _ => test,
    }
}

/// Whether a guided test's row has no figures yet: a Dynamic Poise Test's
/// stops, or a Positions Test's to be read again, are being read, wait to
/// be, or couldn't be read.
fn poise_unread(test: Option<(TakeTest, [Option<f64>; 3])>, poise: Option<&PoiseRow>) -> bool {
    match test {
        Some((TakeTest::Poise, _)) => !matches!(poise, Some(PoiseRow::Read(Ok(_)))),
        Some((TakeTest::Positions, _)) => {
            poise.is_some_and(|p| !matches!(p, PoiseRow::Positions(_)))
        }
        Some((TakeTest::Complication, _)) | None => false,
    }
}

/// The takes row's hover on a Dynamic Poise Test's figures: what they
/// stand for, the upright positions behind each, or where their read is.
/// One line for the three when they are over the same positions, else a
/// line each (Norm 134 on #2877: on Auto with every rate withheld, the
/// Amplitude and Beat Error still stand for their positions), a figure
/// with none saying the stops measured give none (Hugh 117), or that
/// those that give it have no Average; then the table's Beat Error
/// lines, as a Positions Test's row gives them, which say why.
fn poise_hover(poise: Option<&PoiseRow>) -> String {
    let of = |n: usize| match n {
        0 => "no upright position measured".to_string(),
        1 => "the one upright position measured".to_string(),
        n => format!("Average of the {n} upright positions measured"),
    };
    let text = match poise {
        Some(PoiseRow::Read(Ok(p))) => {
            let [rate, amp, be] = p.counts;
            let most = p.read.into_iter().max().unwrap_or(0);
            // A figure with no Average: none of the stops measured gives
            // it (Hugh 117), or those that do are too few or of two
            // sources for one, which the Beat Error lines then say.
            let none = |name: &str, read: usize| match (read, most) {
                (0, 1) => format!("{name}: the one upright position measured doesn't give one."),
                (0, m) => format!("{name}: none of the {m} upright positions measured gives one."),
                (1, _) => format!("{name}: no Average of the one upright position measured."),
                (r, _) => format!("{name}: no Average of the {r} upright positions measured."),
            };
            let explained = !p.beat_error_lines.is_empty();
            let mut text = if rate == amp && amp == be && p.read == p.counts {
                format!("Rate, Amplitude and Beat Error: {}.", of(rate))
            } else {
                ["Rate", "Amplitude", "Beat Error"]
                    .iter()
                    .zip(p.counts.into_iter().zip(p.read))
                    .map(|(name, (n, read))| match n {
                        0 => none(name, read),
                        n => format!("{name}: {}.", of(n)),
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            if explained {
                text.push_str(&format!("\n\n{}", p.beat_error_lines.join(" ")));
            }
            text
        }
        Some(PoiseRow::Read(Err(why))) => {
            format!("Rate, Amplitude and Beat Error: the take's stops couldn't be read: {why}.")
        }
        Some(PoiseRow::Reading | PoiseRow::Positions(_)) | None => {
            "Rate, Amplitude and Beat Error: being read from the take's stops.".to_string()
        }
    };
    format!("\n\n{text}")
}

/// The progress of a take of `e` whose sound is being removed, with its
/// Cancel.
fn keeping_bar(ui: &mut egui::Ui, e: &WatchEntry, cx: &TakesContext) -> Option<TakeAction> {
    let (k, done) = cx.keeping?;
    if !e.takes.iter().any(|t| e.take_dir(t) == k) {
        return None;
    }
    let mut act = None;
    ui.horizontal(|ui| {
        let size = Vec2::new(ui.available_width() - 70.0, ui.spacing().interact_size.y);
        let words = ("Keeping its analysis", egui::TextStyle::Button);
        read_progress::part_bar(ui, size, f64::from(done), words).on_hover_text(
            "Reading the take's sound again for its analysis. Its sound is deleted \
             only once the analysis is written and reads back.",
        );
        if ui
            .button("Cancel")
            .on_hover_text("Stop, and keep the take with its sound as it was")
            .clicked()
        {
            act = Some(TakeAction::CancelKeep(k.to_path_buf()));
        }
    });
    act
}

/// A watch's added fields and notes, as rows in a panel.
pub fn details_panel(ui: &mut egui::Ui, w: &Watch) {
    let pal = theme::pal(ui);
    let mut rows: Vec<(String, String)> = w
        .fields
        .iter()
        .map(|f| (f.label.clone(), f.value.clone()))
        .collect();
    if let Some(n) = w.notes.as_deref().filter(|n| !n.trim().is_empty()) {
        rows.push(("Notes".into(), n.to_string()));
    }
    panel(ui, |ui| {
        if rows.is_empty() {
            ui.label(
                RichText::new(
                    "None yet. Edit… adds notes, a customer, a serial number or any field.",
                )
                .small()
                .color(pal.text_secondary),
            );
        }
        for (label, value) in rows {
            ui.horizontal_top(|ui| {
                ui.set_min_height(ui.spacing().interact_size.y);
                ui.label(label);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    let value = RichText::new(value).color(pal.text_secondary);
                    ui.add(egui::Label::new(value).wrap().halign(egui::Align::Min));
                });
            });
        }
    });
}

/// A question about a take, in a window of its own.
#[derive(Debug, Clone)]
pub enum Ask {
    Delete {
        take: PathBuf,
        bytes: u64,
    },
    /// Keep as its analysis alone: the take's size and its sound's.
    Keep {
        take: PathBuf,
        bytes: u64,
        sound: u64,
    },
    /// One of a watch's photos.
    DeletePhoto {
        photo: PathBuf,
    },
    /// One of the photos on a take.
    DeleteTakePhoto {
        photo: PathBuf,
    },
    /// A take from outside: into which watch (by id), copied or moved.
    Add {
        from: PathBuf,
        watch: Option<String>,
        keep_original: bool,
    },
}

fn folder_label(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The window asking `ask`: `Some(true)` when the user goes ahead,
/// `Some(false)` when they cancel.
pub fn ask_dialog(
    ctx: &egui::Context,
    ask: &mut Ask,
    watches: &[(String, String)],
) -> Option<bool> {
    let mut answer = None;
    let modal = theme::sheet(egui::Id::new("take question")).show(ctx, |ui| {
        ui.set_width(420.0);
        let of_take = matches!(ask, Ask::DeleteTakePhoto { .. });
        let (go, ready, red) = match ask {
            Ask::Delete { take, bytes } => {
                ui.label(
                    RichText::new(format!("Delete \"{}\"?", folder_label(take)))
                        .font(theme::semibold(15.0)),
                );
                ui.label(format!(
                    "The take's folder and everything in it ({}) will be deleted. You can't \
                     undo this.",
                    size_text(*bytes)
                ));
                ("Delete", true, true)
            }
            Ask::DeletePhoto { photo } | Ask::DeleteTakePhoto { photo } => {
                ui.label(
                    RichText::new(format!("Delete \"{}\"?", folder_label(photo)))
                        .font(theme::semibold(15.0)),
                );
                ui.label(match of_take {
                    true => "The photo will be deleted from the take. You can't undo this.",
                    false => {
                        "The photo will be deleted from the watch's photos. You can't undo this."
                    }
                });
                ("Delete", true, true)
            }
            Ask::Keep { take, bytes, sound } => {
                keep_question(ui, take, *bytes, *sound);
                ("Keep Analysis Only", true, true)
            }
            Ask::Add {
                from,
                watch,
                keep_original,
            } => {
                add_question(ui, from, watch, keep_original, watches);
                ("Add", watch.is_some(), false)
            }
        };
        ui.add_space(6.0);
        // What throws a take away is never the default: it sits at the far
        // left, and Return does nothing.
        let role = if red {
            Role::Destructive
        } else {
            Role::Default
        };
        if let Some(i) = theme::dialog_buttons(
            ui,
            &[
                DialogButton::new(role, go, "Go ahead")
                    .enabled_unless(ready, "Choose a watch first"),
                DialogButton::new(Role::Cancel, "Cancel", "Close without changing anything"),
            ],
        ) {
            answer = Some(i == 0);
        }
    });
    if modal.should_close() && answer.is_none() {
        answer = Some(false);
    }
    answer
}

/// The question before a take's sound is deleted and its analysis kept:
/// the take uses `bytes`, `sound` of them sound.
fn keep_question(ui: &mut egui::Ui, take: &Path, bytes: u64, sound: u64) {
    ui.label(
        RichText::new(format!(
            "Delete the Sound of \"{}\" and Keep Its Analysis?",
            folder_label(take)
        ))
        .font(theme::semibold(15.0)),
    );
    ui.label(format!(
        "This take uses {}, and {} of that is sound. The app reads the sound one \
         last time to save the analysis, checks what it saved, and then deletes \
         the sound.",
        size_text(bytes),
        size_text(sound)
    ));
    ui.label(
        RichText::new(
            "Without its sound, this take can't be analysed again, by a later \
             version of the app or with other settings, and the Scope won't work \
             on it. The readings, charts, Steadiness and Positions Test will still \
             work. You can't undo this.",
        )
        .color(theme::pal(ui).text_secondary),
    );
}

/// The question before a take from outside is added to a watch: which of
/// `watches`, and copied or moved.
fn add_question(
    ui: &mut egui::Ui,
    from: &Path,
    watch: &mut Option<String>,
    keep_original: &mut bool,
    watches: &[(String, String)],
) {
    ui.label(
        RichText::new(format!("Add \"{}\" to a Watch", folder_label(from)))
            .font(theme::semibold(15.0)),
    );
    let shown = watch
        .as_ref()
        .and_then(|id| watches.iter().find(|(w, _)| w == id))
        .map_or("Choose a Watch", |(_, n)| n.as_str());
    theme::row(ui, "Watch", Some("The watch the take is added to"), |ui| {
        egui::ComboBox::from_id_salt(("add to watch", watches.len()))
            .width(ui.available_width())
            .truncate()
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for (id, name) in watches {
                    theme::menu_name(ui, name, |ui, n| {
                        ui.selectable_value(watch, Some(id.clone()), n)
                    });
                }
            });
    });
    theme::row(ui, "", None, |ui| {
        theme::segmented(
            ui,
            keep_original,
            &[
                (
                    true,
                    "Copy",
                    "Copy the take in; the original stays where it is",
                ),
                (
                    false,
                    "Move",
                    "Move the take in; the original is gone from where it was",
                ),
            ],
        );
    });
}

/// A watch's details being written: a new watch or one being edited.
#[derive(Debug, Clone)]
pub struct Form {
    pub watch: Watch,
    pub new: bool,
    pub error: Option<String>,
}

/// What the form asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormAction {
    Save,
    Cancel,
}

/// What a suggested field holds.
pub fn suggested_kind(label: &str) -> FieldKind {
    match label {
        "Year" => FieldKind::Number,
        "Purchased" | "Received" | "Returned" => FieldKind::Date,
        "Purchase Price" => FieldKind::Money,
        _ => FieldKind::Text,
    }
}

fn kind_words(k: FieldKind) -> &'static str {
    match k {
        FieldKind::Text => "Text",
        FieldKind::Date => "Date",
        FieldKind::Number => "Number",
        FieldKind::Money => "Money",
    }
}

/// A small "×" that removes a field.
fn remove_button(ui: &mut egui::Ui, what: &str) -> bool {
    ui.small_button("×")
        .on_hover_text(format!("Remove {what} from this watch"))
        .clicked()
}

/// The form for a watch's details, in a window of its own.
pub fn form(ctx: &egui::Context, f: &mut Form, cal: &mut Calibres) -> Option<FormAction> {
    let mut act = None;
    let modal = theme::sheet(egui::Id::new("watch form")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.label(
            RichText::new(if f.new { "New Watch" } else { "Edit Watch" })
                .font(theme::semibold(15.0)),
        );
        ui.add_space(6.0);
        let refused = crate::theme::scroll(egui::ScrollArea::vertical())
            .max_height(420.0)
            .show(ui, |ui| {
                ui.push_id("watch form fields", |ui| fields(ui, &mut f.watch, cal))
                    .inner
            })
            .inner;
        // A beat rate typed and refused says why under the fields, as a
        // save that fails does; a rate taken clears it.
        let said = timegrapher_core::input_domain::bph_refused_text();
        // The Return that commits a refused rate is the field's, not the
        // form's: the form stays open to say why (Walter 164 on #2950).
        let refused_now = matches!(refused, Some(Some(_)));
        match refused {
            Some(Some(why)) => f.error = Some(why),
            Some(None) if f.error.as_deref() == Some(said.as_str()) => f.error = None,
            _ => {}
        }
        if let Some(e) = &f.error {
            theme::alert_label(ui, theme::Alert::Bad, e, false);
        }
        ui.add_space(6.0);
        match theme::dialog_buttons(
            ui,
            &[
                DialogButton::new(
                    Role::Default,
                    if f.new { "Add Watch" } else { "Save" },
                    "Write these details into the watch's folder",
                )
                .enabled_unless(!f.watch.name.trim().is_empty(), "A watch needs a name"),
                DialogButton::new(Role::Cancel, "Cancel", "Close without changing anything"),
            ],
        ) {
            Some(0) if !refused_now => act = Some(FormAction::Save),
            Some(0) => {}
            Some(_) => act = Some(FormAction::Cancel),
            None => {}
        }
    });
    if modal.should_close() && act.is_none() {
        act = Some(FormAction::Cancel);
    }
    act
}

/// The hover of a figure the calibre sets.
const FROM_CALIBRE: &str =
    "Set by the calibre: pick another calibre, or change it in Manage Calibres…";

/// The form's fields; where a beat rate was typed or picked, the words
/// that refused it, or None where it was taken ([`bph_row`]).
fn fields(ui: &mut egui::Ui, w: &mut Watch, cal: &mut Calibres) -> Option<Option<String>> {
    let pal = theme::pal(ui);
    theme::row(
        ui,
        "Name",
        Some("Shown everywhere; no two watches share one"),
        |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut w.name)
                    .hint_text("Make and model, or what you call it")
                    .desired_width(f32::INFINITY),
            );
        },
    );
    // Name, Calibre, Lift Angle, Beat Rate and Notes are always kept:
    // a watch in a collection has them, set or not. Only the fields the
    // user adds can be removed.
    let current = w.calibre.clone().unwrap_or_default();
    let picked = theme::row(
        ui,
        "Calibre",
        Some("The movement: it fills the lift angle and beat rate below"),
        |ui| cal.picker(ui, &current, w.bph.map(|b| (b, "the watch's beat rate"))),
    );
    let given = |n: &str| FromCalibre {
        lift: cal.lift(n),
        bph: cal.bph(n),
    };
    if let Some(p) = picked {
        w.pick_calibre(&p, given(&p), given(&current));
    }
    // Either the calibre or the watch: a figure the calibre gives is the
    // calibre's, and only one it doesn't give is set here.
    let given = given(w.calibre.as_deref().unwrap_or_default());
    w.hold_calibre(given);
    lift_row(ui, w, given);
    let refused = bph_row(ui, w, given);
    own_fields(ui, w);
    let mut notes = w.notes.clone().unwrap_or_default();
    ui.label("Notes");
    ui.add(
        egui::TextEdit::multiline(&mut notes)
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    )
    .on_hover_text("Anything about the watch, kept as typed");
    w.notes = (!notes.is_empty()).then_some(notes);
    add_field(ui, w);
    ui.label(
        RichText::new(
            "Only the name is needed. Name, Calibre, Lift Angle, Beat Rate and Notes are always \
             kept; the fields you add can be removed.",
        )
        .small()
        .color(pal.text_secondary),
    );
    refused
}

/// The watch's lift angle: the calibre's (`given`) where it gives one,
/// else set here.
fn lift_row(ui: &mut egui::Ui, w: &mut Watch, given: FromCalibre) {
    theme::row(
        ui,
        "Lift Angle",
        Some(match given.lift {
            Some(_) => "Degrees, from the calibre. Pick no calibre to set it here.",
            None => "Degrees; each new take of this watch starts with it.",
        }),
        |ui| match given.lift {
            Some(l) => {
                ui.label(format!("{}° from the calibre", fields::plain(l)))
                    .on_hover_text(FROM_CALIBRE);
            }
            None => {
                let mut lift = w.lift.unwrap_or(DEFAULT_LIFT_DEG);
                let field = ui.add(
                    egui::DragValue::new(&mut lift)
                        .range(timegrapher_core::input_domain::LIFT_RANGE_DEG)
                        .suffix("°"),
                );
                // Shown only when the calibre gives none (core's
                // `Watch::set_lift` refusal can't apply), and the field's
                // range is core's: the widget's value is taken as it is.
                if field.changed() {
                    w.lift = Some(lift);
                }
                if w.lift.is_none() {
                    ui.label(RichText::new("(default)").color(theme::pal(ui).text_tertiary));
                    field.on_hover_text(
                        "The app's starting figure, not this watch's: set the lift angle its \
                         movement has",
                    );
                }
            }
        },
    );
}

/// The watch's beat rate: the calibre's (`given`) where it gives one,
/// else set here. Where a rate was typed or picked, the words that refused
/// it, or None where it was taken.
fn bph_row(ui: &mut egui::Ui, w: &mut Watch, given: FromCalibre) -> Option<Option<String>> {
    let mut refused = None;
    theme::row(
        ui,
        "Beat Rate",
        Some(match given.bph {
            Some(_) => "Beats per hour, from the calibre. Pick no calibre to set it here.",
            None => "Beats per hour; each new take of this watch starts with it. Auto finds it.",
        }),
        |ui| match given.bph {
            Some(b) => {
                ui.label(format!("{b} bph from the calibre"))
                    .on_hover_text(FROM_CALIBRE);
            }
            // Shown only when the calibre gives none, so core's
            // `Watch::set_bph` refusal can't apply: a rate typed, read as
            // the Calibre card's is, or picked (Hugh 124 on #2224).
            None => {
                let shown = w.bph.map_or("Auto".to_string(), |b| format!("{b} bph"));
                match fields::bph_field(ui, "form bph", w.bph, &shown, FORM_BPH_W).1 {
                    Some(Ok(bph)) => {
                        w.bph = bph;
                        refused = Some(None);
                    }
                    Some(Err(why)) => refused = Some(Some(why)),
                    None => {}
                }
            }
        },
    );
    refused
}

/// The watch form's Beat Rate field's width: room for `Auto` and every
/// rate it takes, and its ▾.
pub(crate) const FORM_BPH_W: f32 = 140.0;

/// The fields the user added, each with its label, value and kind, to
/// remove or move up.
fn own_fields(ui: &mut egui::Ui, w: &mut Watch) {
    let mut remove = None;
    let mut up = None;
    for (i, f) in w.fields.iter_mut().enumerate() {
        ui.push_id(("field", i), |ui| {
            ui.horizontal(|ui| {
                if remove_button(ui, "this field") {
                    remove = Some(i);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut f.label)
                        .hint_text("Label")
                        .desired_width(110.0),
                )
                .on_hover_text("The field's name");
                ui.add(
                    egui::TextEdit::singleline(&mut f.value)
                        .hint_text(match f.kind {
                            FieldKind::Text => "Value",
                            FieldKind::Date => "2026-10-21",
                            FieldKind::Number => "Number",
                            FieldKind::Money => "Amount and currency",
                        })
                        .desired_width(160.0),
                )
                .on_hover_text("Kept as typed");
                egui::ComboBox::from_id_salt("kind")
                    .width(70.0)
                    .selected_text(kind_words(f.kind))
                    .show_ui(ui, |ui| {
                        for k in [
                            FieldKind::Text,
                            FieldKind::Date,
                            FieldKind::Number,
                            FieldKind::Money,
                        ] {
                            ui.selectable_value(&mut f.kind, k, kind_words(k));
                        }
                    })
                    .response
                    .on_hover_text("What the field holds");
                if i > 0
                    && ui
                        .small_button("↑")
                        .on_hover_text("Move this field up")
                        .clicked()
                {
                    up = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        w.fields.remove(i);
    }
    if let Some(i) = up {
        w.fields.swap(i - 1, i);
    }
}

/// "Add Field": a suggested field, or one of the user's own.
fn add_field(ui: &mut egui::Ui, w: &mut Watch) {
    ui.horizontal(|ui| {
        ui.menu_button("Add Field", |ui| {
            for label in timegrapher_core::library::SUGGESTED_FIELDS {
                if w.fields.iter().any(|f| f.label == label) {
                    continue;
                }
                if ui.button(label).clicked() {
                    w.fields.push(Field {
                        label: label.into(),
                        kind: suggested_kind(label),
                        value: String::new(),
                    });
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .button("Your Own…")
                .on_hover_text("A blank field to name yourself")
                .clicked()
            {
                w.fields.push(Field {
                    label: String::new(),
                    kind: FieldKind::Text,
                    value: String::new(),
                });
                ui.close();
            }
        })
        .response
        .on_hover_text("Add a field: a suggested one, or one of your own");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keep Analysis Only is offered only for a take whose session file
    /// names the whole folder, as the app writes it; one that lists each
    /// sound file by name is told why up front, not after it confirms
    /// (#1279).
    #[test]
    fn keep_analysis_only_is_offered_only_where_it_can_remove_the_sound() {
        let dir = std::env::temp_dir().join(format!("tg-keep-offer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(timegrapher_core::take::MANIFEST);
        std::fs::write(&file, "[[recording]]\nfile = '.'\nposition = 'DU'\n").unwrap();
        assert_eq!(take_kept_by_name(&dir), None);
        let whole = Take {
            name: "t".into(),
            bytes: 0,
            audio: true,
            incomplete: false,
            started_utc: None,
            named_start: None,
            duration_s: None,
            positions: Vec::new(),
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        assert_eq!(keep_refused(&whole, &dir, (true, false), "read only"), None);
        assert_eq!(
            keep_refused(&whole, &dir, (false, false), "read only").as_deref(),
            Some("read only")
        );
        std::fs::write(
            &file,
            "[[recording]]\nfile = 'a.flac'\n\n[[recording]]\nfile = 'b.flac'\n",
        )
        .unwrap();
        let why = take_kept_by_name(&dir).expect("refused up front");
        assert!(why.starts_with("The sound can't be removed: its session.toml lists each"));
        // The menu's item is refused with that reason.
        assert_eq!(
            keep_refused(&whole, &dir, (true, false), "read only"),
            Some(why)
        );
        // No session file: the menu doesn't guess; the removal says why.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(take_kept_by_name(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A watch's Calibre, Lift Angle, Beat Rate and Notes are always in its
    /// form, set or not; only a field the user added has a × to remove it.
    #[test]
    fn a_watchs_standard_fields_are_fixed_and_added_ones_removable() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut cal = Calibres::in_memory();
        let draw = |w: &mut Watch, cal: &mut Calibres| {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| fields(ui, w, cal));
            });
            let mut texts = Vec::new();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    texts.push(t.galley.text().to_string());
                }
            }
            texts
        };
        let mut w = Watch::new("Pepsi");
        let bare = draw(&mut w, &mut cal);
        for row in ["Calibre", "Lift Angle", "Beat Rate", "Notes"] {
            assert!(bare.iter().any(|t| t == row), "{row}: {bare:?}");
        }
        assert!(
            !bare.iter().any(|t| t == "×"),
            "nothing to remove: {bare:?}"
        );
        w.fields.push(Field {
            label: "Serial".into(),
            kind: FieldKind::Text,
            value: String::new(),
        });
        let added = draw(&mut w, &mut cal);
        assert_eq!(added.iter().filter(|t| *t == "×").count(), 1, "{added:?}");
    }

    /// A beat rate typed into the watch form and refused, then Return:
    /// the Return is the field's, so the form stays open, says why, and
    /// saves nothing; a rate taken clears the words (Walter 164 on #2950).
    #[test]
    fn a_refused_rate_in_the_form_keeps_it_open_and_says_why() {
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let mut cal = Calibres::in_memory();
        let mut f = Form {
            watch: Watch::new("Pepsi"),
            new: true,
            error: None,
        };
        let mut frame = |f: &mut Form, events: Vec<egui::Event>| {
            let mut act = None;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| act = form(ctx, f, &mut cal),
            );
            act
        };
        let typed = |f: &mut Form,
                     frame: &mut dyn FnMut(&mut Form, Vec<egui::Event>) -> Option<FormAction>,
                     text: &str| {
            frame(f, vec![]);
            ctx.memory_mut(|m| m.request_focus(fields::bph_field_id("form bph")));
            frame(f, vec![]);
            frame(f, vec![]);
            let mut events = vec![egui::Event::Text(text.into())];
            events.extend([true, false].map(|pressed| egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }));
            frame(f, events)
        };
        let refused = timegrapher_core::input_domain::bph_refused_text();
        assert_eq!(typed(&mut f, &mut frame, "80000"), None);
        assert_eq!(f.error.as_deref(), Some(refused.as_str()));
        assert_eq!(f.watch.bph, None);
        assert_eq!(frame(&mut f, vec![]), None, "still open");
        typed(&mut f, &mut frame, "17570");
        assert_eq!(f.watch.bph, Some(17_570));
        assert_eq!(f.error, None);
    }

    /// The header names the beat rate and lift angle a take starts with:
    /// the calibre's where the table gives them, else the watch's own.
    #[test]
    fn the_header_takes_its_beat_rate_and_lift_from_the_calibre_first() {
        let cal = Calibres::in_memory();
        let mut w = Watch::new("Diver");
        w.calibre = Some("ETA 2824-2".into());
        let line = subline(&w, &cal);
        let (bph, lift) = (
            cal.bph("ETA 2824-2").unwrap(),
            cal.lift("ETA 2824-2").unwrap(),
        );
        assert!(line.contains(&format!("{bph} bph")), "{line}");
        assert!(
            line.contains(&format!("lift {}°", fields::plain(lift))),
            "{line}"
        );
        let mut own = Watch::new("Own");
        own.calibre = Some("Not in the table".into());
        own.bph = Some(19800);
        own.lift = Some(56.0);
        assert_eq!(
            subline(&own, &cal),
            "Not in the table · 19800 bph · lift 56°"
        );
    }

    /// A list row's second line keeps whole parts that fit, in order.
    #[test]
    fn a_rows_second_line_keeps_the_parts_that_fit() {
        let ctx = egui::Context::default();
        let mut got = Vec::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let font = egui::FontId::proportional(11.5);
                let parts = [
                    "Audemars Piguet 2121".to_string(),
                    "3 takes".to_string(),
                    "last 2026-10-22".to_string(),
                ];
                got.push(fitted(ui, &parts, &font, 1000.0));
                // Just wide enough for two parts, not three.
                let two = ui.fonts_mut(|f| {
                    f.layout_no_wrap(
                        "Audemars Piguet 2121 · 3 takes".into(),
                        font.clone(),
                        egui::Color32::WHITE,
                    )
                    .size()
                    .x
                });
                got.push(fitted(ui, &parts, &font, two + 1.0));
                got.push(fitted(ui, &parts, &font, 10.0));
            });
        });
        assert_eq!(got[0], "Audemars Piguet 2121 · 3 takes · last 2026-10-22");
        assert_eq!(got[1], "Audemars Piguet 2121 · 3 takes");
        assert_eq!(
            got[2], "Audemars Piguet 2121",
            "the first is kept, to be cut"
        );
    }

    /// The search's matches, ignoring case, on the text's own char
    /// boundaries, each once.
    #[test]
    fn the_list_marks_what_the_search_found() {
        assert_eq!(found_in("Pepsi GMT", "gmt"), vec![6..9]);
        assert_eq!(
            found_in("Pepsi GMT", ""),
            Vec::<std::ops::Range<usize>>::new()
        );
        assert_eq!(found_in("aaa", "aa"), vec![0..2]);
        assert_eq!(found_in("Ébauche ÉTA", "é"), vec![0..2, 9..11]);
        assert_eq!(found_in("Seiko", "x"), Vec::<std::ops::Range<usize>>::new());
    }

    #[test]
    fn a_takes_row_has_its_seven_columns() {
        let t = Take {
            name: "2026-10-22 09.10".into(),
            bytes: 112_600_000,
            audio: false,
            incomplete: false,
            started_utc: None,
            named_start: timegrapher_core::library::named_start("2026-10-22 09.10"),
            duration_s: Some(1800.0),
            positions: vec!["DU".into()],
            by_position: false,
            complication_test: None,
            at_end: Some(timegrapher_core::library::AtEnd {
                rate_s_per_day: Some(1.0),
                amplitude_deg: Some(250.0),
                beat_error_ms: Some(0.9),
            }),
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        let reading = Reading {
            position: Some("DU".into()),
            rate_s_per_day: Some(9.8),
            calibrated: true,
            amplitude_deg: Some(287.2),
            beat_error_ms: Some(-0.21),
            beat_error_source: None,
            caveats: Vec::new(),
            watch_heard: true,
        };
        let r = Some(&reading);
        // No session.json says when it started: read from a folder named
        // as the app names a take, else a dash, never the name (#1272).
        assert_eq!(
            take_cells(&t, None, r, Names::Crown),
            [
                "2026-10-22 09:10",
                "DU",
                "30:00",
                "+9.8",
                "287",
                "0.21",
                "112.6 MB"
            ]
            .map(String::from)
        );
        // In Hour Up its position is as the strip names it (#3462).
        assert_eq!(take_cells(&t, None, r, Names::HourUp)[1], "CH");
        let named = |name: &str| {
            started_words(&Take {
                name: name.into(),
                named_start: timegrapher_core::library::named_start(name),
                ..t.clone()
            })
        };
        assert_eq!(named("2026-11-06 18.30 Dial Up"), "2026-11-06 18:30");
        assert_eq!(named("ym42 copied"), "—");
        // Until its reading is worked out the figures are blank, never
        // the ones the app showed when it saved the take.
        assert_eq!(
            take_cells(&t, None, None, Names::Crown)[3..6],
            ["", "", ""].map(String::from)
        );
        let all = Take {
            positions: ["DU", "DD", "CU", "CD", "CL", "CR"]
                .map(String::from)
                .to_vec(),
            ..t
        };
        assert_eq!(take_cells(&all, None, r, Names::Crown)[1], "All 6");
        // A Power Reserve Test's run in the same format as the others.
        let pr = Take {
            power_reserve: Some(timegrapher_core::power_reserve::Summary {
                run_s: 166_320.0,
                wind_s: 0.0,
                ending: timegrapher_core::power_reserve::Ending::Stopped,
                silent_s: Some(0.0),
                position: "CL".into(),
            }),
            ..all.clone()
        };
        let cells = take_cells(&pr, None, r, Names::Crown);
        assert_eq!(cells[1], "Power Reserve");
        assert_eq!(cells[2], length_text(166_320.0));
        // Its figures are hour by hour in the take, not its last window.
        assert_eq!(cells[3..6], ["—", "—", "—"].map(String::from));
        // A Positions Test's are its Mean row.
        let cells = take_cells(
            &all,
            Some((TakeTest::Positions, [Some(-2.25), Some(271.6), Some(-0.34)])),
            r,
            Names::Crown,
        );
        assert_eq!(cells[1], "Positions Test");
        assert_eq!(cells[3..6], ["−2.2", "272", "0.34"].map(String::from));
        assert_eq!(TAKE_HEADS.len(), 7);
        // Its size in the watch list's words, the unit in the cell (#1970).
        for (bytes, words) in [(912_000, "912 kB"), (11_219_200_000, "11.2 GB")] {
            let t = Take {
                bytes,
                ..all.clone()
            };
            assert_eq!(take_cells(&t, None, r, Names::Crown)[6], words);
        }
        assert_eq!(TAKE_HEADS[6], ("Size", ""));
    }

    /// A Power Reserve take's Length counts the run's whole seconds, as its
    /// words do: a 113.6 s run is 1:53, as "1 min 53 s" says, not 1:54.
    #[test]
    fn a_power_reserve_takes_length_counts_whole_seconds() {
        let t = Take {
            name: "2026-10-27 16.27 Power Reserve".into(),
            bytes: 1_000_000,
            audio: true,
            incomplete: false,
            started_utc: None,
            named_start: None,
            duration_s: Some(116.0),
            positions: vec!["DU".into()],
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: Some(timegrapher_core::power_reserve::Summary {
                run_s: 113.6,
                wind_s: 0.0,
                ending: timegrapher_core::power_reserve::Ending::ByHand,
                silent_s: Some(0.0),
                position: "DU".into(),
            }),
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        assert_eq!(take_cells(&t, None, None, Names::Crown)[2], "1:53");
        assert!(take_line(&t, None, None, Names::Crown).starts_with("Power Reserve 1 min 53 s"));
    }

    /// A watch's take can go to the other watches, then a line, then
    /// Unsorted Takes, last: live with no other watch too. In Unsorted
    /// Takes the menu files it under a watch, as before (#3506).
    #[test]
    fn move_to_offers_the_other_watches_then_unsorted_takes() {
        let readings = TakeReadings::default();
        let dir = Path::new("/nowhere/a take");
        let kermit = [("k".to_string(), "Kermit".to_string())];
        // The menu opened, what it lists, and what a click on `item` does.
        let pick = |others: &[(String, String)], unsorted: bool, name: &str, item: &str| {
            let cx = TakesContext {
                others,
                writable: true,
                keeping: None,
                unsorted,
                picked: None,
                on_show: None,
                held: None,
                writing: &[],
                readings: &readings,
                plans_open: &crate::watches::NO_PLANS_OPEN,
                plans_running: &[],
                reports: &[],
                now_unix: 0.0,
            };
            let ctx = egui::Context::default();
            crate::theme::install(&ctx);
            let mut act = None;
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        act = move_menu(ui, dir, &cx, None).or(act.take());
                    });
                });
                let words = |c: &egui::epaint::ClippedShape| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()).center(),
                    )),
                    _ => None,
                };
                out.shapes.iter().filter_map(words).collect::<Vec<_>>()
            };
            let press = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let mut listed = Vec::new();
            for target in [name, item] {
                frame(Vec::new());
                let seen = frame(Vec::new());
                let at = seen.iter().find(|t| t.0.starts_with(target));
                let at = at.unwrap_or_else(|| panic!("{target}: {seen:?}")).1;
                frame(vec![egui::Event::PointerMoved(at)]);
                frame(vec![press(at, true)]);
                frame(vec![press(at, false)]);
                listed = seen.into_iter().map(|t| t.0).skip(1).collect();
            }
            (listed, act)
        };
        let moved = |id: &str| Some(TakeAction::MoveTo(dir.to_path_buf(), id.to_string()));
        let (listed, act) = pick(&kermit, false, "Move To", "Unsorted Takes");
        assert_eq!(listed, ["Kermit", "Unsorted Takes"]);
        assert_eq!(act, moved(""));
        assert_eq!(pick(&kermit, false, "Move To", "Kermit").1, moved("k"));
        let (listed, act) = pick(&[], false, "Move To", "Unsorted Takes");
        assert_eq!(listed, ["Unsorted Takes"]);
        assert_eq!(act, moved(""));
        let (listed, act) = pick(&kermit, true, "File Under a Watch", "Kermit");
        assert_eq!(listed, ["Kermit"]);
        assert_eq!(act, moved("k"));
    }

    /// A table narrower than its columns keeps every one inside it: the
    /// date gives way, cut short with "…", its tags cut or left out after
    /// it, and Size (MB) is still read whole at the right.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "over the limit before it was set; split it (architecture guide, section 12)"
    )]
    fn a_narrow_takes_table_keeps_its_size_column() {
        // Written in this computer's time zone: 26, 27 or 28 Oct.
        let take = |name: &str, audio: bool| Take {
            name: name.into(),
            bytes: 1_400_000,
            audio,
            incomplete: false,
            started_utc: Some("2026-10-27T12:30:00Z".into()),
            named_start: None,
            duration_s: Some(60.0),
            positions: vec!["DU".into()],
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        let reading = Reading {
            position: Some("DU".into()),
            rate_s_per_day: Some(5.2),
            calibrated: true,
            amplitude_deg: Some(301.0),
            beat_error_ms: Some(0.3),
            beat_error_source: None,
            caveats: Vec::new(),
            watch_heard: true,
        };
        let e = WatchEntry {
            dir: "/nowhere/Unsorted".into(),
            watch: timegrapher_core::library::Watch::new("Unsorted"),
            takes: vec![
                take("2026-10-27 09.30 Dial Up", true),
                take("2026-10-27 09.10 Dial Up", false),
            ],
            photos: Vec::new(),
            plan_runs: Vec::new(),
        };
        let readings = TakeReadings::known(
            e.takes
                .iter()
                .map(|t| (e.take_dir(t), TakeReading::Read(Ok(reading.clone())))),
        );
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted: true,
            picked: None,
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &[],
            now_unix: 0.0,
        };
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let render = |w: f32| {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, 400.0),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        takes_table(ui, &e, &cx);
                    });
                });
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(s) => Some((
                            s.galley.text().to_string(),
                            s.galley.rect.translate(s.pos.to_vec2()),
                        )),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            texts
        };
        // With the room, the dates and the tags are read whole.
        let wide = render(1000.0);
        assert!(wide.iter().any(|t| t.0 == "Analysis Only"), "{wide:?}");
        assert!(
            wide.iter()
                .filter(|t| t.0.starts_with("2026-10-") && t.0.len() == "2026-10-22 09:10".len())
                .count()
                == 2,
            "{wide:?}"
        );
        // Narrow enough that the dates are cut short (the units' own line
        // leaves the figure columns narrower than "Size (MB)" made them).
        let w = 500.0;
        let texts = render(w);
        let find = |what: &str| {
            texts
                .iter()
                .find(|t| t.0 == what)
                .unwrap_or_else(|| panic!("{what}: {texts:?}"))
                .1
        };
        assert!(find("Size").right() <= w, "{texts:?}");
        // Each unit on its own line under its name, right-aligned with it
        // (Hugh's ruling on #1086). Size has none: each cell carries its
        // own unit, as the watch list's sizes do (Hugh on #1970).
        for (name, unit) in [("Rate", "s/d"), ("Amplitude", "°")] {
            let (n, u) = (find(name), find(unit));
            assert!(u.top() >= n.bottom() - 1.0, "{name} over {unit}: {texts:?}");
            assert!((u.right() - n.right()).abs() < 1.0, "{texts:?}");
        }
        assert!(!texts.iter().any(|t| t.0.contains('(')), "{texts:?}");
        assert!(find("1.4 MB").right() <= w, "{texts:?}");
        assert!(!texts.iter().any(|t| t.0 == "MB"), "{texts:?}");
        // The date and its tags end before the Position column starts.
        let position = texts
            .iter()
            .filter(|t| t.0 == "DU")
            .map(|t| t.1.left())
            .fold(f32::INFINITY, f32::min);
        let dates: Vec<_> = texts
            .iter()
            .filter(|t| t.1.left() < position && t.0.starts_with(|c: char| c.is_ascii_digit()))
            .collect();
        assert_eq!(dates.len(), 2, "{texts:?}");
        assert!(dates.iter().all(|d| d.0.ends_with('…')), "{dates:?}");
        assert!(
            texts
                .iter()
                .filter(|t| t.1.left() < position)
                .all(|t| t.1.right() < position),
            "{texts:?}"
        );
    }

    /// A Positions Test's take names its kind in the table's Position
    /// column and leads its line with it, its positions after.
    #[test]
    fn a_positions_test_take_names_its_kind() {
        let dir = std::env::temp_dir().join(format!("tg-app-kind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(positions_means(&dir).is_none());
        std::fs::write(dir.join(crate::guided::RESULTS_FILE), "{}").unwrap();
        assert!(positions_means(&dir).is_some());
        let t = Take {
            name: "2026-10-26 12.00".into(),
            bytes: 1_000_000,
            audio: true,
            incomplete: false,
            started_utc: Some("2026-10-26T19:00:00Z".into()),
            named_start: None,
            duration_s: Some(153.0),
            positions: vec!["DU".into()],
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        assert_eq!(take_cells(&t, None, None, Names::Crown)[1], "DU");
        assert_eq!(
            take_cells(
                &t,
                Some((TakeTest::Positions, [None; 3])),
                None,
                Names::Crown
            )[1],
            "Positions Test"
        );
        let line = take_line(&t, Some(TakeTest::Positions), None, Names::Crown);
        assert!(line.starts_with("Positions Test · Dial Up · "), "{line}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Dynamic Poise Test's take, marked by its file, names the test in
    /// its row with a dash for the figures, never its last stop's, and is
    /// not read for them; its hover names the stops as the pane does
    /// (#2002).
    #[test]
    fn a_dynamic_poise_tests_row_names_the_test_not_its_last_stop() {
        let dir = std::env::temp_dir().join(format!("tg-app-poise-row-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let t = Take {
            name: "2026-11-18 21.43".into(),
            bytes: 1_000_000,
            audio: true,
            incomplete: false,
            started_utc: Some("2026-11-18T21:43:00Z".into()),
            named_start: None,
            duration_s: Some(400.0),
            positions: ["9H", "7H30", "6H", "4H30", "3H", "1H30", "12H", "10H30"]
                .map(String::from)
                .to_vec(),
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        assert_eq!(row_test(&dir), None);
        assert!(TakeReadings::read_for(&t, &dir));
        std::fs::write(
            dir.join(timegrapher_core::library::POISE_TEST_FILE),
            timegrapher_core::poise_test::Mark::new(None, None, std::path::Path::new("")).text(),
        )
        .unwrap();
        let test = row_test(&dir);
        assert_eq!(test, Some((TakeTest::Poise, [None; 3])));
        assert!(!TakeReadings::read_for(&t, &dir));
        let r = Reading {
            rate_s_per_day: Some(-111.6),
            amplitude_deg: Some(250.0),
            beat_error_ms: Some(1.43),
            ..Default::default()
        };
        let cells = take_cells(&t, test, Some(&r), Names::Crown);
        assert_eq!(cells[1], "Dynamic Poise Test");
        assert_eq!(cells[3..6], ["—", "—", "—"]);
        let line = take_line(&t, test.map(|x| x.0), Some(&r), Names::Crown);
        assert_eq!(
            line,
            "Dynamic Poise Test · 9H, 7H30, 6H, 4H30, 3H, 1H30, 12H, 10H30 · 6:40"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Positions Test take's row reads its Mean row from its saved
    /// results, the figures its table shows; any other take has none.
    #[test]
    fn a_positions_tests_row_shows_its_mean_of_six() {
        let dir = std::env::temp_dir().join(format!("tg-app-means-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(positions_means(&dir), None);
        let row = |p: &str, rate: f64| crate::guided::KeptRow {
            position: p.into(),
            rate_s_per_day: Some(rate),
            amplitude_deg: Some(280.0),
            beat_error_ms: Some(0.2),
            beat_error_source: Some(timegrapher_core::session::BeatErrorSource::Unlock),
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
        };
        let full = crate::guided::FullWind {
            wind_h: None,
            against: None,
            listened: false,
            format: crate::guided::RESULTS_FORMAT.into(),
            began_utc: String::new(),
            began_unix: 0.0,
            watch: String::new(),
            calibre: String::new(),
            bph: None,
            lift_angle_deg: None,
            settle_s: None,
            measure_s: None,
            positions: vec![row("DU", 2.0), row("DD", 4.0), row("CD", -6.0)],
            stops: Vec::new(),
        };
        std::fs::write(dir.join(crate::guided::RESULTS_FILE), full.to_json()).unwrap();
        let t = crate::guided::kept_table(&full);
        assert_eq!(
            positions_means(&dir),
            Some((3, [t.mean_rate, t.mean_amplitude, t.mean_beat_error]))
        );
        assert!(t.mean_rate.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The list finds a watch by its name, calibre, notes or any field's
    /// value, ignoring case and the search's spaces at either end; Last
    /// Take puts the watch with the newest take first, a watch with none
    /// last, and Size the one whose takes take the most room first.
    #[test]
    fn the_list_searches_every_field_and_sorts_three_ways() {
        let root = std::env::temp_dir().join(format!("tg-watch-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut lib = Library::create(&root).unwrap();
        let mut a = timegrapher_core::library::Watch::new("Alpha");
        a.calibre = Some("ETA 2824-2".into());
        let mut b = timegrapher_core::library::Watch::new("Bravo");
        b.notes = Some("Serviced in March".into());
        let mut c = timegrapher_core::library::Watch::new("Charlie");
        c.fields.push(timegrapher_core::library::Field {
            label: "Customer".into(),
            kind: FieldKind::Text,
            value: "Mrs Ng".into(),
        });
        for w in [&c, &a, &b] {
            lib.add(w).unwrap();
        }
        let take = |started: Option<&str>, bytes: u64| Take {
            name: "t".into(),
            bytes,
            audio: true,
            incomplete: false,
            started_utc: started.map(Into::into),
            named_start: None,
            duration_s: None,
            positions: Vec::new(),
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        let at = |name: &str| {
            lib.watches
                .iter()
                .position(|e| e.watch.name == name)
                .unwrap()
        };
        let (ia, ib, ic) = (at("Alpha"), at("Bravo"), at("Charlie"));
        lib.watches[ia].takes = vec![take(Some("2026-11-01T09:00:00Z"), 900)];
        lib.watches[ib].takes = vec![
            take(Some("2026-10-01T09:00:00Z"), 100),
            take(Some("2026-11-05T09:00:00Z"), 100),
        ];
        let names = |search: &str, sort: Sort| -> Vec<String> {
            shown(&lib, search, sort)
                .iter()
                .map(|e| e.watch.name.clone())
                .collect()
        };
        assert_eq!(names("", Sort::Name), ["Alpha", "Bravo", "Charlie"]);
        assert_eq!(names("  eta 2824 ", Sort::Name), ["Alpha"]);
        assert_eq!(names("MARCH", Sort::Name), ["Bravo"]);
        assert_eq!(names("ng", Sort::Name), ["Charlie"]);
        assert_eq!(names("brav", Sort::Name), ["Bravo"]);
        assert!(names("Omega", Sort::Name).is_empty());
        assert_eq!(names("", Sort::LastTake), ["Bravo", "Alpha", "Charlie"]);
        assert_eq!(names("", Sort::Size), ["Alpha", "Bravo", "Charlie"]);
        // A take with no session.json counts by its folder's name (#4266).
        lib.watches[ic].takes = vec![Take {
            named_start: timegrapher_core::library::named_start("2026-11-03 09.00 Dial Up"),
            ..take(None, 100)
        }];
        let order: Vec<&str> = shown(&lib, "", Sort::LastTake)
            .iter()
            .map(|e| e.watch.name.as_str())
            .collect();
        assert_eq!(order, ["Bravo", "Charlie", "Alpha"]);
        drop(lib);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A watch's page keeps to its width: a long name wraps and the line
    /// under it is cut before the buttons, and a long note, even one word,
    /// wraps beside its label, on the page whole. A short one stays at the
    /// right, on its label's line (#4430).
    #[test]
    fn long_words_keep_to_the_watchs_page() {
        let (long, note) = ("A long name of a watch ".repeat(6), "Oiled. ".repeat(60));
        for (w, note) in [500.0, 660.0, 1100.0]
            .map(|w| [(w, note.clone()), (w, "a".repeat(400))])
            .concat()
        {
            let mut watch = Watch::new(&long);
            watch.notes = Some(note.clone());
            watch.fields = vec![timegrapher_core::library::Field {
                label: "Serial Number".into(),
                kind: timegrapher_core::library::FieldKind::Text,
                value: "AB-1234567-".repeat(12),
            }];
            let mut short = Watch::new("Short");
            short.notes = Some("Bought".into());
            let e = WatchEntry {
                dir: "/nowhere/Long".into(),
                watch,
                takes: Vec::new(),
                photos: Vec::new(),
                plan_runs: Vec::new(),
            };
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let page = egui::Rect::from_min_size(egui::pos2(300.0, 20.0), Vec2::new(w, 900.0));
            let draw = |ctx: &egui::Context| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(page), |ui| {
                        header(ui, &e, &Calibres::in_memory(), &mut Thumbs::default(), None);
                        details_panel(ui, &e.watch);
                        details_panel(ui, &short);
                    });
                });
            };
            let input = || egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1500.0, 1000.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input(), draw);
            let out = ctx.run(input(), draw);
            let drawn: Vec<(String, egui::Rect)> = (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => {
                        Some((t.galley.text().to_string(), t.visual_bounding_rect()))
                    }
                    _ => None,
                })
                .collect();
            for (i, (words, at)) in drawn.iter().enumerate() {
                assert!(page.expand(1.0).contains_rect(*at), "{w}: {words}: {at:?}");
                for (other, on) in &drawn[i + 1..] {
                    assert!(!at.intersects(*on), "{w}: {words} over {other}");
                }
            }
            let at = |words: &str| drawn.iter().rfind(|d| d.0 == words).map(|d| d.1);
            assert!(at(&note).unwrap().height() > 20.0, "{w}: wrapped");
            let (label, value) = (at("Notes").unwrap(), at("Bought").unwrap());
            assert!(
                (label.bottom() - value.bottom()).abs() < 3.0,
                "{label:?} {value:?}"
            );
            assert!(value.right() > page.right() - 12.0, "{value:?}");
        }
    }
}

/// One take's row of the takes table, split from this file by concern.
#[path = "watches_rows.rs"]
mod rows;
use rows::{started_tags, take_row, TAKE_ROW_H};

/// A plan run's row in the takes table (A8), split from this file by
/// concern.
#[path = "watches_plans.rs"]
mod plans;

/// The Takes title row's Open and "…", split from this file by concern.
#[path = "watches_buttons.rs"]
mod buttons;
pub use buttons::takes_buttons;
#[cfg(test)]
use buttons::{none_picked, NO_TAKES};

#[cfg(test)]
#[path = "watches_hover_tests.rs"]
pub(crate) mod hover_tests;

/// The Takes list's Stand Fault tag and hover (#3053, Hugh 186).
#[cfg(test)]
#[path = "watches_stand_tests.rs"]
mod stand_tests;
