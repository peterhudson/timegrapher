//! The Settings window: what isn't about the watch on show, in
//! categories down a sidebar as the Mac's System Settings has them.
//! General holds the app's own preferences. Stations holds each
//! station's name and microphone (#1862, #3030), the level of the one
//! listening and the output it is heard on. Quartz Correction holds each
//! input's kept clock error with Forget beside it, from the same file
//! `timegrapher clock list` and `clock forget` use. Watches Folder holds
//! where the watches and their takes are kept. Calibres holds the calibre
//! table and the user's custom calibres.

use crate::theme::{self, Icon};
use eframe::egui::{self, RichText, Vec2};
use std::path::Path;
use timegrapher_core::clock::ppm_words;
use timegrapher_core::clockstore::{ambiguous_text, ClockStore, DeviceClock, InputId};
use timegrapher_core::figure_text::{base_digits, pm_text, true_minus};
use timegrapher_core::library::Library;
use timegrapher_core::library::{length_text, size_text};

/// The window's categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Stations,
    QuartzCorrection,
    WatchesFolder,
    Calibres,
}

impl Tab {
    /// The category's name as the app's settings keep it.
    pub fn key(self) -> &'static str {
        match self {
            Tab::General => "general",
            Tab::Stations => "stations",
            Tab::QuartzCorrection => "quartz_correction",
            Tab::WatchesFolder => "watches_folder",
            Tab::Calibres => "calibres",
        }
    }

    /// The category kept as `key`; General for one unknown. Stations was
    /// Microphone before it held several (#1862).
    pub fn from_key(key: &str) -> Tab {
        if key == "microphone" {
            return Tab::Stations;
        }
        TABS.iter()
            .map(|t| t.0)
            .find(|t| t.key() == key)
            .unwrap_or(Tab::General)
    }
}

/// The sidebar's categories, in order, each with its icon, name and hover.
pub const TABS: [(Tab, Icon, &str, &str); 5] = [
    (
        Tab::General,
        Icon::Settings,
        "General",
        "How the app looks, whether it asks about updates, listening when the app opens, \
         Keep Awake and Stop With No Beat",
    ),
    (
        Tab::Stations,
        Icon::Microphone,
        "Stations",
        "Each station's name and microphone, Add Station, the input level and peak of the \
         one listening, and the output you hear it on",
    ),
    (
        Tab::QuartzCorrection,
        Icon::TwoClocks,
        "Quartz Correction",
        "Each input's quartz clock error, timed against the computer's while you listen, with \
         Forget",
    ),
    (
        Tab::WatchesFolder,
        Icon::WatchBox,
        "Watches Folder",
        "The folder your watches and their takes are kept in",
    ),
    (
        Tab::Calibres,
        Icon::Gears,
        "Calibres",
        "Every calibre in a table to sort and filter, your short list and your custom calibres",
    ),
];

/// Where a sidebar row's name starts, past its icon.
pub(crate) const SIDEBAR_NAME_X: f32 = 36.0;

/// A sidebar row's names' size.
const SIDEBAR_NAME_PT: f32 = 13.5;

/// The sidebar's width: at least `least`, and wide enough for its longest
/// name whole, with the room before it after it too (#2965).
pub fn sidebar_w(ui: &egui::Ui, least: f32) -> f32 {
    let font = egui::FontId::proportional(SIDEBAR_NAME_PT);
    TABS.iter()
        .map(|t| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(t.2.to_string(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            })
        })
        .fold(least, |w, name| {
            w.max(SIDEBAR_NAME_X + name + SIDEBAR_NAME_X / 2.0)
        })
}

/// The sidebar: each category with its icon and name, the one picked in
/// the accent colour. True when another was picked.
pub fn sidebar(ui: &mut egui::Ui, tab: &mut Tab) -> bool {
    let pal = theme::pal(ui);
    let mut changed = false;
    for &(t, icon, name, hint) in TABS.iter() {
        let (rect, r) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::click());
        let picked = *tab == t;
        r.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, picked, name)
        });
        let r = r.on_hover_text(hint);
        if picked {
            ui.painter().rect_filled(rect, 6.0, pal.accent);
        } else if r.hovered() {
            ui.painter().rect_filled(rect, 6.0, pal.control_hover);
        }
        let (ink, text) = if picked {
            (pal.on_accent, pal.on_accent)
        } else {
            (pal.text_secondary, pal.text)
        };
        let square = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            Vec2::splat(18.0),
        );
        crate::icons::draw(ui.painter(), square, icon, ink);
        let galley = ui.painter().layout_no_wrap(
            name.to_string(),
            egui::FontId::proportional(SIDEBAR_NAME_PT),
            text,
        );
        let at = egui::pos2(
            rect.left() + SIDEBAR_NAME_X,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().with_clip_rect(rect).galley(at, galley, text);
        if r.clicked() && !picked {
            *tab = t;
            changed = true;
        }
        ui.add_space(2.0);
    }
    changed
}

pub const QUARTZ_HELP: &[&str] = &[
    "Each input's quartz clock error, timed against the computer's clock and kept, so rates \
     read on that input are corrected as True Clock.",
    "## How It Is Timed",
    "- A sound card's quartz clock runs a little fast or slow, so every rate read on it is off \
     by the same amount.",
    "- While you listen, the input's clock is timed here against the computer's. After 20 \
     minutes, Keep stores that error for the input.",
    "- It is only right if the computer's clock is kept by internet time.",
    "## What It Changes",
    "- Each input keeps its own, so changing the microphone changes the correction used.",
    "## Forget",
    "- Each input kept is listed here with its error, when it was measured and how.",
    "- Forget asks first, then removes it: rates from that input are read on its own clock \
     again, uncorrected, until it is timed and kept afresh.",
    "- Do this after changing the microphone or sound card behind an input's name.",
    "- The command line and the MCP server read the same list, so Forget here forgets it for \
     them too.",
];

pub const LIBRARY_HELP: &[&str] = &[
    "Your watches are kept in one folder, holding a folder for each watch: its details, its \
     photos and every take made of it.",
    "## What It Holds",
    "- Each take inside is a standard take folder, so the command line and the MCP server read \
     it as they read one anywhere else.",
    "- Nothing in it records where it is, so the whole folder can be moved, synced or copied \
     to another computer.",
    "## Controls",
    "- Move Watches…: moves it and keeps using it there.",
    "- Choose Another…: uses a Watches folder somewhere else, such as one copied from another \
     computer, or an empty folder for a new one.",
    "- Use the Default: goes back to Timegrapher Data in your home folder.",
    "## Other Copies",
    "- Only one copy of the app at a time can change your watches. A second copy opens them to \
     read only, and says so here.",
    "- The folder can't be moved while another copy has it open.",
];

/// What the Watches Folder section asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryAction {
    Show,
    Move,
    Choose,
    UseDefault,
}

/// "Show in Finder", "Show in Explorer" or "Show in File Manager".
pub fn show_in_words() -> &'static str {
    if cfg!(target_os = "macos") {
        "Show in Finder"
    } else if cfg!(target_os = "windows") {
        "Show in Explorer"
    } else {
        "Show in File Manager"
    }
}

/// "1 watch", "3 watches".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The Watches Folder section: where the watches are kept, what it holds, and the
/// ways to move it or use another. `lib` is the library as last read:
/// `Ok(None)` when none is at `root` yet. `moving` names where it is being
/// moved to, while it is. `chosen` is true when the user picked the
/// location (not the default). `writing` is the take the Bench is
/// recording into. `refused` is why Move Watches… was just refused, shown
/// under its button while the cause lasts (#2640).
pub fn library_section(
    ui: &mut egui::Ui,
    root: Option<&Path>,
    lib: &Result<Option<Library>, String>,
    moving: Option<&Path>,
    chosen: bool,
    writing: Option<&Path>,
    refused: Option<&str>,
) -> Option<LibraryAction> {
    let pal = theme::pal(ui);
    let mut act = None;
    theme::group(ui, "Watches Folder", None, |g| {
        let Some(root) = root else {
            g.row(
                "No Home Folder",
                theme::Caption::Text("Choose a folder to keep your watches in."),
                "There is no home folder to keep your watches in",
                |ui| {
                    if ui
                        .add(theme::secondary(ui, "Choose Another…"))
                        .on_hover_text(
                            "Use a Watches folder somewhere else, or an empty folder for a new one",
                        )
                        .clicked()
                    {
                        act = Some(LibraryAction::Choose);
                    }
                },
            );
            return;
        };
        let path = root.display().to_string();
        g.row(
            "Location",
            theme::Caption::Text(&path),
            if chosen {
                "The folder you chose"
            } else {
                "The default: Timegrapher Data in your home folder"
            },
            |ui| {
                if ui
                    .add_enabled(root.is_dir(), theme::secondary(ui, show_in_words()))
                    .on_hover_text("Open the Watches folder")
                    .on_disabled_hover_text("The folder isn't there yet")
                    .clicked()
                {
                    act = Some(LibraryAction::Show);
                }
            },
        );
        match lib {
            Ok(Some(l)) => {
                held_rows(g, l, moving, writing);
            }
            Ok(None) => {
                g.whole(|ui| {
                    ui.label(
                        RichText::new("No watches are kept here yet.").color(pal.text_secondary),
                    );
                });
            }
            Err(e) => {
                g.whole(|ui| {
                    theme::alert_label(
                        ui,
                        theme::Alert::Bad,
                        &format!("Your watches can't be read: {e}"),
                        false,
                    );
                });
            }
        }
        if let Some(to) = moving {
            g.whole(|ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!("Moving your watches to {}", to.display()));
                });
            });
            return;
        }
        if let Some(a) = library_buttons(g, lib, chosen) {
            act = Some(a);
        }
        if let Some(why) = refused {
            g.whole(|ui| {
                theme::alert_label(ui, theme::Alert::Warning, why, false);
            });
        }
    });
    act
}

/// What the Watches folder holds, "2 watches, 5 takes, 7.8 MB", and the
/// row's hover: its size a dash, and the hover saying why, while a take
/// records into it ([`crate::size_wait::size_or_wait`], #2039).
fn held_words(l: &Library, writing: Option<&Path>) -> (String, String) {
    let takes = l.watches.iter().map(|w| w.takes.len()).sum::<usize>() + l.unsorted.takes.len();
    let (size, hover) =
        crate::size_wait::size_or_wait(&l.root, writing, "What the Watches folder holds.", || {
            size_text(l.bytes())
        });
    let held = format!(
        "{}, {}, {size}",
        count(l.watches.len(), "watch", "watches"),
        count(takes, "take", "takes"),
    );
    (held, hover)
}

/// What the Watches folder `l` holds, and the folders in it that can't be
/// read.
fn held_rows(g: &mut theme::Group<'_>, l: &Library, moving: Option<&Path>, writing: Option<&Path>) {
    let (held, hover) = held_words(l, writing);
    let why = match (&l.read_only, moving) {
        (Some(why), None) => format!("{why}."),
        _ => "Every watch, its photos and its takes.".to_string(),
    };
    g.row(&held, theme::Caption::Text(&why), &hover, |_| {});
    if !l.unreadable.is_empty() {
        g.whole(|ui| {
            theme::alert_label(
                ui,
                theme::Alert::Warning,
                &format!(
                    "{} can't be read and {} left as {}:",
                    count(l.unreadable.len(), "folder", "folders"),
                    if l.unreadable.len() == 1 { "is" } else { "are" },
                    if l.unreadable.len() == 1 {
                        "it is"
                    } else {
                        "they are"
                    },
                ),
                false,
            );
            for e in &l.unreadable {
                ui.label(
                    RichText::new(e)
                        .small()
                        .color(theme::pal(ui).text_secondary),
                );
            }
        });
    }
}

/// Move Watches…, Choose Another… and, where the user chose the folder
/// (`chosen`), Use the Default.
fn library_buttons(
    g: &mut theme::Group<'_>,
    lib: &Result<Option<Library>, String>,
    chosen: bool,
) -> Option<LibraryAction> {
    let mut act = None;
    g.whole(|ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    matches!(lib, Ok(Some(_))),
                    theme::secondary(ui, "Move Watches…"),
                )
                .on_hover_text(
                    "Move the whole Watches folder into another folder and keep using it \
                     there. It asks first.",
                )
                .on_disabled_hover_text("No watches are kept here to move")
                .clicked()
            {
                act = Some(LibraryAction::Move);
            }
            if ui
                .add(theme::secondary(ui, "Choose Another…"))
                .on_hover_text(
                    "Use a Watches folder somewhere else, such as one copied from another \
                     computer, or an empty folder for a new one. Nothing is moved.",
                )
                .clicked()
            {
                act = Some(LibraryAction::Choose);
            }
            if chosen
                && ui
                    .add(theme::secondary(ui, "Use the Default"))
                    .on_hover_text(
                        "Use Timegrapher Data in your home folder again. Nothing is moved.",
                    )
                    .clicked()
            {
                act = Some(LibraryAction::UseDefault);
            }
        });
    });
    act
}

/// A rate error in s/d with its sign, "+1.06" or "−0.42", and "0.00" for
/// one too small to show.
pub fn sd_words(s_per_day: f64) -> String {
    true_minus(&timegrapher_core::library::signed_text(s_per_day, 2))
}

/// One kept clock's error in words: "12.3 ppm slow, +1.06 s/d on every rate" (ppm -12.3).
pub fn error_words(c: &DeviceClock) -> String {
    format!(
        "{}, {} s/d on every rate",
        ppm_words(c.ppm, c.ppm_sd),
        sd_words(c.rate_error_s_per_day())
    )
}

/// The input listening, as its clock is being timed against the
/// computer's.
pub struct Timing {
    /// The input's name as the microphone menu shows it.
    pub shown: String,
    /// Seconds of sound heard since timing began, and how many it needs.
    pub heard_s: f64,
    pub needed_s: f64,
    /// Once timed, the error in words, with the whole of it for a hover,
    /// and whether it is offered to keep (none kept, or the kept one is
    /// off from it).
    pub timed: Option<(String, String)>,
    pub offered: bool,
}

/// What a press in the Quartz Correction section asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum QuartzAct {
    /// Keep the clock as timed for the input listening.
    Keep,
    /// Forget this kept clock.
    Forget(DeviceClock),
}

/// The input listening, as Quartz Correction marks it.
#[derive(Debug, Clone, PartialEq)]
pub struct Listening {
    pub input: InputId,
    /// The clock kept for it, when one is known to be its own.
    pub kept: Option<DeviceClock>,
    /// Kept by its name alone while another input has that name, so not
    /// used ([`timegrapher_core::clockstore::Kept::Ambiguous`]).
    pub ambiguous: bool,
}

/// The Quartz Correction page's group, under the page's own title (so
/// none of its own): the input listening timed against the computer's
/// clock, with Keep once it is, then each input's kept clock error, with
/// Forget beside it, each named by `names` (in the store's order;
/// [`ClockStore::label`] past its end); `current` is the input listening,
/// marked. `store` is the list as last read, or why it couldn't be.
pub fn quartz_section(
    ui: &mut egui::Ui,
    store: &Result<ClockStore, String>,
    names: &[String],
    current: Option<&Listening>,
    timing: Option<&Timing>,
) -> Option<QuartzAct> {
    let pal = theme::pal(ui);
    let mut act = None;
    theme::group_panel(ui, |g| {
        if let Some(t) = timing {
            if timing_row(g, t) {
                act = Some(QuartzAct::Keep);
            }
        }
        let store = match store {
            Ok(s) => s,
            Err(e) => {
                g.whole(|ui| {
                    theme::alert_label(
                        ui,
                        theme::Alert::Bad,
                        &format!("The kept corrections can't be read: {e}"),
                        false,
                    );
                });
                return;
            }
        };
        let none_now = current.filter(|c| c.kept.is_none());
        let kept_now = current.and_then(|c| c.kept.as_ref());
        let none_words = match (none_now, store.devices.is_empty()) {
            (Some(now), _) if now.ambiguous => Some(format!(
                "{} Once this input is timed above, Keep stores its own.",
                ambiguous_text(&now.input)
            )),
            (Some(now), _) => Some(format!(
                "None kept for \"{}\", the input listening. Once it is timed above, Keep \
                 stores it here.",
                now.input.name
            )),
            (None, true) => Some(
                "None kept for any input. Listen for 20 minutes or more and the input is \
                 timed here, with Keep to store it."
                    .to_string(),
            ),
            (None, false) => None,
        };
        if let Some(w) = none_words {
            g.whole(|ui| {
                ui.add(egui::Label::new(RichText::new(w).color(pal.text_secondary)).wrap());
            });
        }
        for (i, c) in store.devices.iter().enumerate() {
            let listening = kept_now.is_some_and(|k| k.input() == c.input());
            let name = names.get(i).cloned().unwrap_or_else(|| store.label(c));
            if kept_row(g, c, &name, listening) {
                act = Some(QuartzAct::Forget(c.clone()));
            }
        }
    });
    act
}

/// The input listening, `t`, as it is timed: true when Keep is pressed.
fn timing_row(g: &mut theme::Group<'_>, t: &Timing) -> bool {
    let mut keep = false;
    let label = format!("Timing \"{}\"", t.shown);
    let hint = "The input listening, timed against the computer's clock";
    match &t.timed {
        Some((words, hint_words)) => {
            let caption = if t.offered {
                words.clone()
            } else {
                format!("{words}. The correction kept for it agrees.")
            };
            g.row(&label, theme::Caption::Text(&caption), hint, |ui| {
                if t.offered
                    && ui
                        .button("Keep")
                        .on_hover_text(format!(
                            "Keep this input's clock error and correct its rates. \
                             {hint_words}"
                        ))
                        .clicked()
                {
                    keep = true;
                }
            });
        }
        None => {
            let heard = format!(
                "{} of {} heard",
                length_text(t.heard_s),
                length_text(t.needed_s)
            );
            g.row(&label, theme::Caption::Text(&heard), hint, |ui| {
                let frac = (t.heard_s / t.needed_s).clamp(0.0, 1.0) as f32;
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(120.0)
                        .desired_height(6.0),
                )
                .on_hover_text(
                    "Timed once this much sound has been heard in one go; a break in \
                     listening starts it again",
                );
            });
        }
    }
    keep
}

/// One input's kept clock `c`, its input named as `label`, marked where
/// it is the one `listening`: true when Forget is pressed.
fn kept_row(g: &mut theme::Group<'_>, c: &DeviceClock, label: &str, listening: bool) -> bool {
    let mut forget = false;
    let name = if listening {
        format!("{label}  (listening)")
    } else {
        label.to_string()
    };
    let over = if c.span_s > 0.0 {
        format!(" over {}", length_text(c.span_s))
    } else {
        String::new()
    };
    let caption = format!(
        "{}. Measured {}, {}{over}.",
        error_words(c),
        c.measured_utc.get(..10).unwrap_or(&c.measured_utc),
        c.how_text()
    );
    let hint = format!(
        "This input's clock runs {}{}: rates read on it are {} s/d off, and True Clock \
         takes that off. Measured {} UTC.",
        ppm_words(c.ppm, c.ppm_sd),
        c.ppm_sd
            .and_then(|sd| pm_text(sd, base_digits::CLOCK))
            .map_or(String::new(), |sd| format!(", give or take {sd} ppm")),
        sd_words(c.rate_error_s_per_day()),
        c.measured_utc,
    );
    g.row(&name, theme::Caption::Text(&caption), &hint, |ui| {
        if ui
            .button("Forget")
            .on_hover_text(format!(
                "Stop correcting rates from \"{label}\": they are read on its own clock \
                 again until it is timed and kept afresh. The command line and the \
                 MCP server forget it too."
            ))
            .clicked()
        {
            forget = true;
        }
    });
    forget
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the Watches folder holds gives its size a dash while a take
    /// records into it, as the watch's list row does, and its hover says
    /// why; recording elsewhere, or stopped, its size (Walter 4, #2039).
    #[test]
    fn the_folders_size_waits_while_a_take_records_into_it() {
        let root = std::env::temp_dir().join(format!("tg-held-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut l = Library::create(&root).unwrap();
        l.add(&timegrapher_core::library::Watch::new("Pepsi"))
            .unwrap();
        let into = root.join("Pepsi").join("takes").join("2026-11-19 06.50");
        let (held, hover) = held_words(&l, Some(into.as_path()));
        assert_eq!(held, "1 watch, 0 takes, —");
        assert_eq!(
            hover,
            "What the Watches folder holds. Its size is given once the take being recorded \
             stops."
        );
        let elsewhere = std::env::temp_dir().join("tg-elsewhere/take");
        for writing in [None, Some(elsewhere.as_path())] {
            let (held, hover) = held_words(&l, writing);
            assert_eq!(held, format!("1 watch, 0 takes, {}", size_text(l.bytes())));
            assert_eq!(hover, "What the Watches folder holds.");
        }
        drop(l);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Listening on one of two inputs of one name, with a clock kept by
    /// that name alone: Settings says why it isn't used, not that none is
    /// kept above the row that holds it (#2406).
    #[test]
    fn quartz_correction_says_why_a_clock_kept_by_a_shared_name_isnt_used() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut store = ClockStore::default();
        store.set(DeviceClock {
            device: "USB Audio".into(),
            id: None,
            ppm: 20.0,
            ppm_sd: None,
            span_s: 0.0,
            measured_utc: "2026-11-30T00:00:00Z".into(),
            source: "set".into(),
        });
        let now = Listening {
            input: InputId {
                id: Some("wasapi:2".into()),
                name: "USB Audio".into(),
            },
            kept: None,
            ambiguous: true,
        };
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                quartz_section(ui, &Ok(store.clone()), &[], Some(&now), None);
            });
        });
        let text: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        let said = "The clock kept for \"USB Audio\" isn't used: more than one input has that \
                    name, and it doesn't say which one it was measured on. Once this input is \
                    timed above, Keep stores its own.";
        assert!(text.iter().any(|t| t == said), "{text:?}");
        assert!(!text.iter().any(|t| t.starts_with("None kept")), "{text:?}");
    }

    /// Quartz Correction times the input listening: how much sound it has
    /// heard until it is timed, then the error with Keep, which it returns
    /// when pressed; nothing offered when the kept one agrees.
    #[test]
    fn quartz_correction_times_the_input_listening_with_keep() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let draw = |timing: &Timing| {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mic = Listening {
                        input: InputId {
                            id: None,
                            name: "mic".into(),
                        },
                        kept: None,
                        ambiguous: false,
                    };
                    quartz_section(
                        ui,
                        &Ok(ClockStore::default()),
                        &[],
                        Some(&mic),
                        Some(timing),
                    );
                });
            });
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let mut t = Timing {
            shown: "USB Mic".into(),
            heard_s: 300.0,
            needed_s: 1200.0,
            timed: None,
            offered: false,
        };
        let text = draw(&t);
        assert!(text.iter().any(|l| l == "Timing \"USB Mic\""), "{text:?}");
        assert!(
            text.iter().any(|l| l.starts_with("5:00 of 20:00 heard")),
            "{text:?}"
        );
        assert!(!text.iter().any(|l| l == "Keep"), "{text:?}");
        t.timed = Some(("Runs 20.0 ppm slow".into(), String::new()));
        t.offered = true;
        let text = draw(&t);
        assert!(text.iter().any(|l| l == "Runs 20.0 ppm slow"), "{text:?}");
        assert!(text.iter().any(|l| l == "Keep"), "{text:?}");
        t.offered = false;
        let text = draw(&t);
        assert!(!text.iter().any(|l| l == "Keep"), "{text:?}");
        assert!(text.iter().any(|l| l.contains("agrees")), "{text:?}");
    }

    #[test]
    fn a_tiny_error_reads_as_none() {
        assert_eq!(sd_words(-0.001), "0.00");
        assert_eq!(sd_words(0.004), "0.00");
        assert_eq!(sd_words(-0.42), "−0.42");
        assert_eq!(sd_words(1.06), "+1.06");
        assert_eq!(ppm_words(-0.01, None), "0.0 ppm");
        assert_eq!(ppm_words(12.3, None), "12.3 ppm fast");
        assert_eq!(ppm_words(-12.3, None), "12.3 ppm slow");
        assert_eq!(ppm_words(-12.34, Some(0.05)), "12.3 ppm slow");
    }
}
