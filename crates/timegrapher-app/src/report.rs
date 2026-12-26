//! Report a Problem: a zip a person can open, check and attach to a GitHub
//! issue, in the same `timegrapher.report/1` shape `timegrapher report`
//! writes, so a maintainer reads and replays both alike (docs/reference/reports.md).
//!
//! The sound comes from what the app already has: the live session, which
//! is kept on disk as it goes, or the recording that was opened. Up to five
//! minutes of it go in, cut without changing a sample. The person plays it
//! back, trims it with two handles and says they listened before Save is
//! offered. Nothing is sent anywhere: the app opens the GitHub form and the
//! person attaches the zip.

use crate::away::Away;
use crate::theme::{DialogButton, Role};
use crate::{applog, theme};
use eframe::egui::{self, RichText, Sense, Vec2};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use timegrapher_core::analysis::{analyze, AnalysisConfig, Summary};
use timegrapher_core::library::length_text;
use timegrapher_core::redact::{
    os_version, recent_files, without_watches, without_watches_in, Redactor,
};
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::{
    analysis_take, archive, audio, capture, clockstore, excerpt, recorder, take,
};

/// The most sound a report holds: five minutes of FLAC is about 18 MB,
/// under GitHub's 25 MB limit for attachments.
pub const SPAN_S: f64 = 300.0;
/// The shortest stretch the handles leave.
const MIN_S: f64 = 2.0;
/// Columns in the waveform's outline.
const COLUMNS: usize = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bug,
    Reading,
    Setup,
    Idea,
}

impl Kind {
    fn code(self) -> &'static str {
        match self {
            Kind::Bug => "bug",
            Kind::Reading => "reading",
            Kind::Setup => "setup",
            Kind::Idea => "idea",
        }
    }

    /// The GitHub issue form the report goes with.
    fn form(self) -> &'static str {
        match self {
            Kind::Reading => "bad_reading.yml",
            Kind::Idea => "feature.yml",
            Kind::Bug | Kind::Setup => "bug.yml",
        }
    }
}

/// Where the sound for a report comes from.
#[derive(Clone, Debug)]
pub struct Source {
    /// The audio files, joined end to end.
    pub files: Vec<PathBuf>,
    /// Their length, seconds.
    pub total_s: f64,
    /// The recording's name, or "this session".
    pub name: String,
    /// A live session (whose last minutes are offered), not a file.
    pub live: bool,
    /// Where the offered five minutes end, seconds.
    pub end_s: f64,
    /// What the recording's own files say about it (the session file of a
    /// take, or a sidecar), put beside the excerpt.
    pub about: Value,
    /// How the app read the sound, so the take's beats come from what it
    /// already found (#400); none to read it at the beat rate and lift on
    /// show.
    pub cfg: Option<StreamConfig>,
    /// The take's folder, when it was kept as its analysis alone: no
    /// sound, and its analysis is read from there.
    pub kept: Option<PathBuf>,
}

/// What the app shows and is set to when the report is made.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub bph: Option<u32>,
    pub lift_deg: f64,
    /// The app's readings and settings, as JSON.
    pub app: Value,
}

/// The stretch of sound being looked at, in memory.
struct Clip {
    from_s: f64,
    rate: u32,
    /// Mono, in [-1, 1].
    mono: Arc<Vec<f32>>,
    /// Lowest and highest sample in each column.
    outline: Vec<(f32, f32)>,
}

impl Clip {
    fn len_s(&self) -> f64 {
        self.mono.len() as f64 / self.rate as f64
    }
}

fn cut_clip(files: &[PathBuf], from_s: f64) -> Result<Clip, String> {
    let pcm = excerpt::cut(files, from_s, SPAN_S).map_err(|e| e.to_string())?;
    if pcm.frames() == 0 {
        return Err("There is no sound there.".into());
    }
    let full = (1u64 << (pcm.bits_per_sample.max(1) - 1)) as f32;
    let ch = pcm.channels.max(1) as usize;
    let mono: Vec<f32> = pcm
        .samples
        .chunks(ch)
        .map(|f| f.iter().map(|&s| s as f32).sum::<f32>() / (ch as f32 * full))
        .collect();
    let per = mono.len().div_ceil(COLUMNS).max(1);
    let outline = mono
        .chunks(per)
        .map(|c| {
            c.iter()
                .fold((0.0f32, 0.0f32), |(lo, hi), &s| (lo.min(s), hi.max(s)))
        })
        .collect();
    Ok(Clip {
        from_s,
        rate: pcm.sample_rate,
        mono: Arc::new(mono),
        outline,
    })
}

/// What saving came to.
enum Saved {
    Done { zip: PathBuf, bytes: u64 },
    Failed(String),
}

/// The save's answer, once there is one: a save whose thread ended
/// without answering failed, so Saving doesn't stay up (#1891).
fn saved_answer(rx: &Receiver<Saved>) -> Option<Saved> {
    match rx.try_recv() {
        Ok(r) => Some(r),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Saved::Failed("it stopped part way".into())),
    }
}

/// A save under way on its own thread: its answer to come, and every
/// place it writes or reads (the zip, the take's sound or kept folder),
/// so Move Watches… waits for it (#2754).
struct Saving {
    rx: Receiver<Saved>,
    places: Vec<PathBuf>,
}

#[derive(Default)]
pub struct ReportDialog {
    pub open: bool,
    kind: Option<Kind>,
    note: String,
    include: bool,
    listened: bool,
    cc0: bool,
    source: Option<Source>,
    shown: Shown,
    clip: Option<Result<Clip, String>>,
    /// Where the five minutes end, while it is being chosen.
    end_s: f64,
    /// The handles, seconds into the clip.
    trim: (f64, f64),
    dragging: Option<usize>,
    player: Option<Player>,
    player_error: Option<String>,
    saving: Option<Saving>,
    result: Option<Saved>,
    save_dir: Option<PathBuf>,
    /// Save Report… was pressed: the app asks where ([`Self::save_asked`]).
    save_ask: bool,
    /// Why the take's sound isn't read for the preview now: the Watches
    /// folder it is in is being moved (#2763). Set by the app each frame.
    held: Option<&'static str>,
}

impl ReportDialog {
    /// Open the dialog for `source` (none when there is no sound) as the
    /// app shows `shown`.
    pub fn show(&mut self, kind: Kind, source: Option<Source>, shown: Shown) {
        self.player = None;
        self.player_error = None;
        self.result = None;
        self.kind = Some(kind);
        self.include = source.as_ref().is_some_and(|s| s.kept.is_none());
        self.listened = false;
        self.cc0 = false;
        self.end_s = source.as_ref().map_or(0.0, |s| s.end_s);
        self.source = source;
        self.shown = shown;
        self.clip = None;
        self.open = true;
    }

    fn load(&mut self) {
        let Some(s) = &self.source else { return };
        let from = (self.end_s - SPAN_S).max(0.0);
        self.player = None;
        self.clip = Some(cut_clip(&s.files, from));
        let len = match &self.clip {
            Some(Ok(c)) => c.len_s(),
            _ => 0.0,
        };
        self.trim = (0.0, len);
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> Option<String> {
        // Looked at with the window shut too: Cancel doesn't stop a save
        // already begun, and Move Watches… waits until it ends (#2754).
        let message = self.poll_save(ctx);
        if !self.open {
            return message;
        }
        if self.include && self.clip.is_none() && self.source.is_some() && self.held.is_none() {
            self.load();
        }
        self.take_player();
        if self.player.is_some() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        let mut open = self.open;
        egui::Window::new("Report a Problem")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(620.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| self.contents(ui));
        if !open {
            self.close();
        }
        message
    }

    /// Whether a save under way writes or reads anything under `root`:
    /// its zip, or the take its sound or analysis comes from (#2754).
    pub fn saving_under(&self, root: &Path) -> bool {
        (self.saving.as_ref()).is_some_and(|s| s.places.iter().any(|p| p.starts_with(root)))
    }

    /// While `why` is given, the preview reads none of the take's sound,
    /// and says `why` where it would show; it is read once `why` is gone
    /// (#2763). A preview read before stays: it is in memory.
    pub fn hold_reads(&mut self, why: Option<&'static str>) {
        self.held = why;
    }

    /// A folder moved, from `from` to `to` (a take, or the whole Watches
    /// folder): the sound, kept take and last save folder inside it
    /// follow, so a report shown across the move reads and saves where
    /// they are now (#2764).
    pub fn paths_moved(&mut self, from: &Path, to: &Path) {
        let follow = |p: &mut PathBuf| {
            if let Ok(rest) = p.strip_prefix(from) {
                *p = to.join(rest);
            }
        };
        if let Some(src) = &mut self.source {
            src.files.iter_mut().chain(&mut src.kept).for_each(follow);
        }
        self.save_dir.iter_mut().for_each(follow);
    }

    /// What a save reads, on its own thread: the take's sound files, or
    /// the folder of a take kept as its analysis alone (#2754).
    pub fn reads(&self) -> Vec<PathBuf> {
        let Some(src) = &self.source else {
            return Vec::new();
        };
        src.files.iter().chain(&src.kept).cloned().collect()
    }

    /// Whether the preview's sound has been read, for a test.
    #[cfg(test)]
    pub(crate) fn previewed(&self) -> bool {
        matches!(self.clip, Some(Ok(_)))
    }

    /// What the app said it shows, for a test.
    #[cfg(test)]
    pub(crate) fn told(&self) -> &serde_json::Value {
        &self.shown.app
    }

    /// Save Report… pressed, for a test.
    #[cfg(test)]
    pub(crate) fn press_save(&mut self) {
        self.save_ask = true;
    }

    /// A save under way that touches `places`, for a test: it ends, as
    /// one that stopped part way, once what is returned is dropped.
    #[cfg(test)]
    pub(crate) fn saving_held(&mut self, places: Vec<PathBuf>) -> Box<dyn std::any::Any> {
        let (tx, rx) = channel::<Saved>();
        self.saving = Some(Saving { rx, places });
        Box::new(tx)
    }

    /// The save's answer, once it is in: its folder and the GitHub form
    /// opened, and what to say.
    fn poll_save(&mut self, ctx: &egui::Context) -> Option<String> {
        let mut message = None;
        if let Some(s) = &self.saving {
            if let Some(r) = saved_answer(&s.rx) {
                self.saving = None;
                if let Saved::Done { zip, .. } = &r {
                    let kind = self.kind.unwrap_or(Kind::Bug);
                    if let Some(dir) = zip.parent() {
                        ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", dir.display())));
                    }
                    ctx.open_url(egui::OpenUrl::new_tab(format!(
                        "https://github.com/peterhudson/timegrapher/issues/new?template={}",
                        kind.form()
                    )));
                    applog::info(&format!("report saved: {}", zip.display()));
                    message = Some(format!(
                        "Saved the report as {}. Attach it to the GitHub form that opened.",
                        zip.display()
                    ));
                }
                self.result = Some(r);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        message
    }

    fn close(&mut self) {
        self.open = false;
        self.player = None;
        self.clip = None;
    }

    fn contents(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        ui.set_width(620.0);
        ui.add(
            egui::Label::new(
                RichText::new(
                    "This makes a zip file to attach to a GitHub issue: what you write here, \
                     the app's version, readings and log, the take's analysis, and the sound if \
                     you include it. \
                     Open it to see everything it holds. The app sends nothing anywhere.",
                )
                .color(pal.text_secondary),
            )
            .wrap(),
        );
        ui.add_space(8.0);
        self.kind_row(ui);
        ui.add_space(6.0);
        ui.label(RichText::new("What Happened").font(theme::semibold(13.0)));
        ui.add(
            egui::TextEdit::multiline(&mut self.note)
                .hint_text("What you did, what you saw, and what you expected to see")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(8.0);
        self.sound_section(ui, pal);
        ui.add_space(10.0);
        self.action_row(ui, pal);
        self.result_line(ui, pal);
    }

    /// What kind of report this is.
    fn kind_row(&mut self, ui: &mut egui::Ui) {
        let mut kind = self.kind.unwrap_or(Kind::Bug);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Kind").font(theme::semibold(13.0)));
            theme::segmented(
                ui,
                &mut kind,
                &[
                    (Kind::Bug, "Bug", "Something went wrong in the app"),
                    (
                        Kind::Reading,
                        "Reading",
                        "A rate, amplitude or beat error that looks wrong",
                    ),
                    (
                        Kind::Setup,
                        "Setup",
                        "Trouble with the microphone, the level or the stand",
                    ),
                    (Kind::Idea, "Idea", "Something the app could do"),
                ],
            );
        });
        self.kind = Some(kind);
    }

    /// The sound to include, or why there is none.
    fn sound_section(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        match self.source.clone() {
            None => {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "There is no sound to include: listen to a watch or open a \
                             recording first, and the report can carry up to five minutes \
                             of it.",
                        )
                        .color(pal.text_secondary),
                    )
                    .wrap(),
                );
            }
            Some(src) if src.kept.is_some() => {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "This take was kept as its analysis alone, so there is no sound \
                             to include. The report carries its analysis.",
                        )
                        .color(pal.text_secondary),
                    )
                    .wrap(),
                );
            }
            Some(src) => {
                if theme::switch_row(
                    ui,
                    "Include the Sound",
                    &mut self.include,
                    "Up to five minutes of the sound, unchanged, so a maintainer can hear \
                     and analyse what the app heard",
                ) && !self.include
                {
                    self.player = None;
                }
                if self.include {
                    self.sound(ui, &src);
                }
            }
        }
    }

    /// Save Report and Cancel, with the spinner while it saves.
    fn action_row(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        let busy = self.saving.is_some();
        let ready = !busy && (!self.has_sound() || self.listened);
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(w, 26.0),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let buttons = [
                    DialogButton::new(
                        Role::Default,
                        "Save Report…",
                        "Choose where to save the zip. Its folder and the GitHub form open \
                         next, so you can drag it in.",
                    )
                    .enabled_unless(
                        ready,
                        if busy {
                            "Saving…"
                        } else {
                            "Listen to the sound, then tick the box above first"
                        },
                    ),
                    DialogButton::new(Role::Cancel, "Cancel", ""),
                ];
                match theme::dialog_buttons_right(ui, &buttons) {
                    Some(0) => self.save_ask = true,
                    Some(_) => self.close(),
                    None => {}
                }
                // While it saves, at the left of the row.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if busy {
                        ui.spinner();
                        ui.label(RichText::new("Saving…").color(pal.text_secondary));
                    }
                });
            },
        );
    }

    /// Where the report was saved, or why it wasn't.
    fn result_line(&self, ui: &mut egui::Ui, pal: &theme::Palette) {
        match &self.result {
            Some(Saved::Done { zip, bytes }) => {
                let big = *bytes > analysis_take::ATTACHMENT_LIMIT_BYTES;
                let saved = format!("Saved {} ({:.1} MB).", zip.display(), *bytes as f64 / 1e6);
                if big {
                    theme::alert_label(
                        ui,
                        theme::Alert::Warning,
                        &format!(
                            "{saved} That is over GitHub's 25 MB limit: trim the sound and save \
                             again."
                        ),
                        false,
                    );
                } else {
                    ui.add(egui::Label::new(RichText::new(saved).color(pal.text_secondary)).wrap());
                }
            }
            Some(Saved::Failed(e)) => {
                theme::alert_label(
                    ui,
                    theme::Alert::Bad,
                    &format!("Couldn't save the report: {e}"),
                    false,
                );
            }
            None => {}
        }
    }

    fn has_sound(&self) -> bool {
        self.include && matches!(self.clip, Some(Ok(_)))
    }

    /// The waveform with its handles, Play, and the consent boxes.
    fn sound(&mut self, ui: &mut egui::Ui, src: &Source) {
        let pal = theme::pal(ui);
        let span = src.total_s.min(SPAN_S);
        ui.add(
            egui::Label::new(
                RichText::new(if src.live {
                    format!(
                        "The last {} of this session, from what the app kept as it listened.",
                        length_text(span)
                    )
                } else {
                    format!("{} of {}.", length_text(span), src.name)
                })
                .color(pal.text_secondary),
            )
            .wrap(),
        );
        if src.total_s > SPAN_S + 1.0 {
            self.ends_at(ui, src);
        }
        let clip = match &self.clip {
            Some(Ok(c)) => c,
            Some(Err(e)) => {
                theme::alert_label(
                    ui,
                    theme::Alert::Bad,
                    &format!("Can't read the sound: {e}"),
                    false,
                );
                return;
            }
            None => {
                if let Some(why) = self.held {
                    theme::alert_label(ui, theme::Alert::Warning, why, false);
                }
                return;
            }
        };
        let len = clip.len_s();
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 96.0),
            Sense::click_and_drag(),
        );
        let x_of = |t: f64| rect.left() + (t / len) as f32 * rect.width();
        let t_of = |x: f32| (((x - rect.left()) / rect.width()) as f64 * len).clamp(0.0, len);
        self.drag_handles(&resp, x_of, t_of, len);
        // The handles move only the trim: the clip is the one read above.
        let Some(Ok(clip)) = &self.clip else { return };
        let near = resp.hover_pos().is_some_and(|p| {
            (p.x - x_of(self.trim.0)).abs() < 8.0 || (p.x - x_of(self.trim.1)).abs() < 8.0
        });
        if near || self.dragging.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        resp.on_hover_text(
            "Drag the handles at either end to keep only the part that shows the problem",
        );
        self.paint_clip(&ui.painter_at(rect), rect, clip, x_of, pal);
        play_row(
            ui,
            clip,
            self.trim,
            &mut self.player,
            &mut self.player_error,
        );
        ui.add_space(4.0);
        self.consent(ui, pal);
    }

    /// Which five minutes of a longer recording the report takes.
    fn ends_at(&mut self, ui: &mut egui::Ui, src: &Source) {
        ui.horizontal(|ui| {
            ui.label("Ends At");
            ui.spacing_mut().slider_width = (ui.available_width() - 90.0).max(120.0);
            let r = ui
                .add(
                    egui::Slider::new(&mut self.end_s, SPAN_S..=src.total_s)
                        .custom_formatter(|v, _| length_text(v))
                        .show_value(true),
                )
                .on_hover_text(
                    "Which five minutes of the recording: the time they end at. The \
                     handles below then trim them.",
                );
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.end_moved();
            }
        });
    }

    /// Ends At set to `end_s`: those five minutes are read now, or, while
    /// the sound is held, once the hold ends; the old ones go (#2763).
    fn end_moved(&mut self) {
        self.listened = false;
        if self.held.is_some() {
            self.player = None;
            self.clip = None;
        } else {
            self.load();
        }
    }

    /// Dragging the handles that trim the sound.
    fn drag_handles(
        &mut self,
        resp: &egui::Response,
        x_of: impl Fn(f64) -> f32,
        t_of: impl Fn(f32) -> f64,
        len: f64,
    ) {
        if resp.drag_started() {
            if let Some(p) = resp.interact_pointer_pos() {
                let d0 = (p.x - x_of(self.trim.0)).abs();
                let d1 = (p.x - x_of(self.trim.1)).abs();
                self.dragging = Some(if d0 <= d1 { 0 } else { 1 });
            }
        }
        if let (Some(h), Some(p)) = (self.dragging, resp.interact_pointer_pos()) {
            if resp.dragged() {
                let t = t_of(p.x);
                if h == 0 {
                    self.trim.0 = t.min(self.trim.1 - MIN_S).max(0.0);
                } else {
                    self.trim.1 = t.max(self.trim.0 + MIN_S).min(len);
                }
                self.player = None;
                self.listened = false;
            }
        }
        if resp.drag_stopped() {
            self.dragging = None;
        }
    }

    /// The sound's outline, dim outside the handles, the handles, and where
    /// it is playing.
    fn paint_clip(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        clip: &Clip,
        x_of: impl Fn(f64) -> f32,
        pal: &theme::Palette,
    ) {
        let len = clip.len_s();
        painter.rect_filled(rect, theme::CARD_RADIUS, pal.control);
        let mid = rect.center().y;
        let half = rect.height() * 0.46;
        let n = clip.outline.len().max(1);
        for (i, &(lo, hi)) in clip.outline.iter().enumerate() {
            let x = rect.left() + (i as f32 + 0.5) / n as f32 * rect.width();
            let t = (i as f64 + 0.5) / n as f64 * len;
            let kept = t >= self.trim.0 && t <= self.trim.1;
            let c = if kept {
                pal.text_secondary
            } else {
                pal.text_tertiary.gamma_multiply(0.5)
            };
            painter.line_segment(
                [
                    egui::pos2(x, mid - hi.clamp(-1.0, 1.0) * half),
                    egui::pos2(x, mid - lo.clamp(-1.0, 1.0) * half + 0.5),
                ],
                egui::Stroke::new(1.0_f32, c),
            );
        }
        for t in [self.trim.0, self.trim.1] {
            let x = x_of(t);
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(2.0_f32, pal.accent),
            );
            let grip = egui::Rect::from_center_size(egui::pos2(x, mid), Vec2::new(8.0, 22.0));
            painter.rect_filled(grip, 3.0, pal.accent);
        }
        if let Some(Player::Playing(p)) = &self.player {
            let x = x_of(self.trim.0 + p.position_s());
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.5_f32, pal.tock),
            );
        }
    }

    /// The boxes the report waits on.
    fn consent(&mut self, ui: &mut egui::Ui, pal: &theme::Palette) {
        // The boxes ringed, so they show on the card in the dark theme.
        let ring = egui::Stroke::new(1.0_f32, pal.text_tertiary);
        ui.visuals_mut().widgets.inactive.bg_stroke = ring;
        ui.checkbox(
            &mut self.listened,
            "I listened to this sound, and it holds nothing private, such as voices",
        )
        .on_hover_text("Save Report is offered once this is ticked");
        ui.checkbox(
            &mut self.cc0,
            "Offer it to the public test corpus, free for anyone to use (CC0)",
        )
        .on_hover_text(
            "Recordings in the corpus test every change to the timegrapher. Only the \
             person who made the recording should tick this.",
        );
    }

    /// The dialog asking where to save the report, once Save Report… has
    /// been pressed; the app shows it and hands the place to [`Self::save_to`].
    pub fn save_asked(&mut self) -> Option<rfd::FileDialog> {
        if !std::mem::take(&mut self.save_ask) {
            return None;
        }
        let stamp: String = recorder::utc(SystemTime::now())
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == 'T')
            .take(15)
            .collect();
        let name = format!("timegrapher-report-{stamp}Z.zip");
        let mut d = rfd::FileDialog::new()
            .set_title("Save the report as…")
            .set_file_name(&name);
        if let Some(dir) = self.save_dir.clone().or_else(dirs_download) {
            d = d.set_directory(dir);
        }
        Some(d)
    }

    /// Save the report as `zip`, on a thread of its own.
    pub fn save_to(&mut self, zip: PathBuf) {
        let created = recorder::utc(SystemTime::now());
        self.save_dir = zip.parent().map(Path::to_path_buf);
        let sound = match (&self.clip, self.has_sound()) {
            (Some(Ok(c)), true) => Some(Excerpt {
                from_s: c.from_s + self.trim.0,
                span_s: self.trim.1 - self.trim.0,
            }),
            _ => None,
        };
        let mut places = vec![zip.clone()];
        places.extend(self.reads());
        let job = Job {
            zip,
            created,
            kind: self.kind.unwrap_or(Kind::Bug),
            note: self.note.trim().to_string(),
            source: self.source.clone(),
            sound,
            listened: self.listened,
            cc0: self.cc0,
            shown: self.shown.clone(),
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = match job.write() {
                Ok(bytes) => Saved::Done {
                    zip: job.zip.clone(),
                    bytes,
                },
                Err(e) => Saved::Failed(e),
            };
            let _ = tx.send(r);
        });
        self.result = None;
        self.saving = Some(Saving { rx, places });
    }
}

/// The part between the handles played: its output still opening, off
/// the frame (#2698), or playing. Letting go of either stops it.
enum Player {
    Opening(Away<Result<capture::Playback, String>>),
    Playing(capture::Playback),
}

impl ReportDialog {
    /// The output opened, or why it didn't, once the sound system has
    /// answered; nothing once the sound has played to its end.
    fn take_player(&mut self) {
        match &self.player {
            Some(Player::Opening(away)) => match away.answer().map(|r| r.and_then(|r| r)) {
                Some(Ok(p)) => self.player = Some(Player::Playing(p)),
                Some(Err(e)) => {
                    self.player = None;
                    self.player_error = Some(e);
                }
                None => {}
            },
            Some(Player::Playing(p)) if p.finished() => self.player = None,
            _ => {}
        }
    }
}

/// Play or Stop for the part between the handles, and what it keeps.
fn play_row(
    ui: &mut egui::Ui,
    clip: &Clip,
    trim: (f64, f64),
    player: &mut Option<Player>,
    player_error: &mut Option<String>,
) {
    let pal = theme::pal(ui);
    ui.horizontal_wrapped(|ui| {
        let playing = player.is_some();
        if ui
            .add(theme::secondary(ui, if playing { "Stop" } else { "Play" }))
            .on_hover_text("Listen to the part between the handles")
            .clicked()
        {
            if playing {
                *player = None;
            } else {
                let rate = clip.rate as f64;
                let a = (trim.0 * rate) as usize;
                let b = ((trim.1 * rate) as usize).min(clip.mono.len());
                let (sound, rate) = (Arc::new(clip.mono[a..b].to_vec()), clip.rate);
                // Off the frame: the sound system can take seconds to
                // answer, or never answer (#2698).
                *player = Some(Player::Opening(Away::run("open output", move || {
                    capture::play(sound, rate)
                })));
                *player_error = None;
            }
        }
        let kept = trim.1 - trim.0;
        ui.label(
            RichText::new(format!(
                "{} kept, {} to {} · about {:.0} MB",
                length_text(kept),
                length_text(clip.from_s + trim.0),
                length_text(clip.from_s + trim.1),
                // FLAC of a watch on the stand: about 60 kB a second.
                kept * 0.06,
            ))
            .color(pal.text_secondary),
        );
    });
    if let Some(e) = &*player_error {
        theme::alert_label(
            ui,
            theme::Alert::Warning,
            &format!("Can't play it here: {e}"),
            false,
        );
    }
}

/// The Downloads folder, where a browser looks first for a file to attach.
fn dirs_download() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    let d = home.join("Downloads");
    Some(if d.is_dir() { d } else { home })
}

struct Excerpt {
    from_s: f64,
    span_s: f64,
}

/// Everything saving needs, to run away from the window.
struct Job {
    zip: PathBuf,
    created: String,
    kind: Kind,
    note: String,
    source: Option<Source>,
    sound: Option<Excerpt>,
    listened: bool,
    cc0: bool,
    shown: Shown,
}

impl Job {
    /// Write the zip; its size in bytes.
    fn write(&self) -> Result<u64, String> {
        let mut red = Redactor::from_env();
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        let mut commands = Vec::new();
        let mut left_out: Vec<String> = vec![
            "the list of sound inputs".into(),
            "environment variables".into(),
        ];
        if self.source.as_ref().is_some_and(|s| s.kept.is_none()) {
            left_out.push(
                "an analysis of the whole recording's sound: the app's own readings are in \
                 results/app.json, and the take's analysis in analysis/"
                    .into(),
            );
        }
        let mut recording = Value::Null;
        if let Some(src) = &self.source {
            let mut excerpt_info = Value::Null;
            match &self.sound {
                None if src.kept.is_some() => {
                    left_out.push(analysis_take::REPORT_NO_SOUND.into());
                }
                None => left_out.push("the recording (not included)".into()),
                Some(x) => {
                    excerpt_info = self.excerpt(src, x, &mut red, &mut entries, &mut commands)?;
                }
            }
            recording = json!({
                "name": without_watches(&red.apply(&src.name)),
                "files": src.files.len(),
                "excerpt": excerpt_info,
            });
        }
        entries.push((
            "results/app.json".into(),
            private(&self.shown.app, &mut red),
        ));
        app_files(&mut red, &mut entries);
        // Last, so it knows how much room the rest leaves under GitHub's
        // limit.
        if let Some(src) = &self.source {
            if let Err(e) = self.analysis(src, &mut red, &mut entries, &mut left_out) {
                left_out.push(analysis_take::report_analysis_failed(&red.apply_log(&e)));
            }
        }
        let manifest = self.manifest(&mut red, recording, commands, &entries, left_out);
        let mut all = vec![("manifest.json".to_string(), pretty(&manifest).into_bytes())];
        all.extend(entries);
        archive::write_zip(&self.zip, &all)?;
        Ok(std::fs::metadata(&self.zip).map(|m| m.len()).unwrap_or(0))
    }

    /// The take's analysis (#400), as Keep Analysis Only keeps it, whole
    /// when the report stays under GitHub's limit with it, else without the
    /// Tick Tock profiles ([`analysis_take::report_analysis`]), added to
    /// `entries` under `analysis/`: a kept take's own, else read from its
    /// sound, its beats from the copy the app kept when it opened the take
    /// where there is one.
    fn analysis(
        &self,
        src: &Source,
        red: &mut Redactor,
        entries: &mut Vec<(String, Vec<u8>)>,
        left_out: &mut Vec<String>,
    ) -> Result<(), String> {
        let got = match &src.kept {
            Some(dir) => {
                let kept =
                    timegrapher_core::checkpoint::read_kept(dir).map_err(|e| e.to_string())?;
                analysis_take::report_analysis(
                    analysis_take::ReportFrom::Kept(Box::new(kept)),
                    entries,
                    |t| red.apply(t),
                )?
            }
            None => {
                let cfg = src.cfg.clone().unwrap_or_else(|| {
                    let mut c = StreamConfig::default();
                    c.analysis.bph = self.shown.bph;
                    c.analysis.amplitude.lift_deg = self.shown.lift_deg;
                    c
                });
                let paths: Vec<&Path> = src.files.iter().map(PathBuf::as_path).collect();
                let from = analysis_take::ReportFrom::Sound {
                    log: Box::new(take::sound_beats(&paths, &cfg)?),
                    files: &paths,
                    cfg: &cfg,
                    software: software(),
                };
                analysis_take::report_analysis(from, entries, |t| red.apply(t))?
            }
        };
        entries.extend(got.entries);
        left_out.extend(got.left_out);
        Ok(())
    }

    /// The excerpt, its side file and its analysis, added to `entries`
    /// with the command that replays the analysis: what the excerpt is.
    fn excerpt(
        &self,
        src: &Source,
        x: &Excerpt,
        red: &mut Redactor,
        entries: &mut Vec<(String, Vec<u8>)>,
        commands: &mut Vec<Value>,
    ) -> Result<Value, String> {
        let pcm = excerpt::cut(&src.files, x.from_s, x.span_s).map_err(|e| e.to_string())?;
        let flac = excerpt::encode_flac(&pcm).map_err(|e| e.to_string())?;
        let info = json!({
            "from_s": x.from_s,
            "span_s": pcm.duration_s(),
            "sample_rate": pcm.sample_rate,
            "channels": pcm.channels,
            "bits_per_sample": pcm.bits_per_sample,
        });
        let side = json!({
            "made_by": "timegrapher-app",
            "source": src.about,
            "excerpt": {
                "of": src.name,
                "from_s": x.from_s,
                "span_s": pcm.duration_s(),
            },
        });
        // The analysis `report --replay` runs again: `analyze` on
        // the excerpt with the command line's settings.
        let mut args = vec![
            "analyze".to_string(),
            "audio/excerpt.flac".into(),
            "--json".into(),
        ];
        if let Some(b) = self.shown.bph {
            args.extend(["--bph".into(), b.to_string()]);
        }
        args.extend(["--lift".into(), self.shown.lift_deg.to_string()]);
        let doc = analyze_like_the_cli(&flac, self.shown.bph, self.shown.lift_deg)?;
        entries.push(("audio/excerpt.flac".into(), flac));
        entries.push(("audio/excerpt.flac.json".into(), private(&side, red)));
        entries.push((
            "results/analyze-excerpt.json".into(),
            red.apply(&pretty(&doc)).into_bytes(),
        ));
        commands.push(json!({
            "args": args,
            "cwd": "bundle",
            "output": "results/analyze-excerpt.json",
            "replayable": true,
        }));
        Ok(info)
    }

    /// The report's manifest: what it holds, where from, and what was
    /// left out.
    fn manifest(
        &self,
        red: &mut Redactor,
        recording: Value,
        commands: Vec<Value>,
        entries: &[(String, Vec<u8>)],
        left_out: Vec<String>,
    ) -> Value {
        let note = (!self.note.is_empty()).then(|| without_watches(&red.apply(&self.note)));
        let files: Vec<Value> = entries
            .iter()
            .map(|(p, d)| json!({ "path": p, "bytes": d.len(), "sha256": archive::sha256_hex(d) }))
            .collect();
        let audio = self.sound.is_some() && self.source.is_some();
        json!({
            "schema": "timegrapher.report/1",
            "software": software(),
            "input": {},
            "created_utc": self.created,
            "kind": self.kind.code(),
            "note": note,
            "os_version": os_version().map(|v| red.apply(&v)),
            "made_with": "app",
            "recording": recording,
            "commands": commands,
            "files": files,
            "consent": {
                "audio_included": audio,
                "listened_back": audio && self.listened,
                "corpus_cc0": audio && self.cc0,
            },
            "redacted": red.summary(),
            "left_out": left_out,
        })
    }
}

/// The app's clock correction, logs and crash reports, added to `entries`.
fn app_files(red: &mut Redactor, entries: &mut Vec<(String, Vec<u8>)>) {
    if let Some(p) = clockstore::path() {
        if let Ok(t) = std::fs::read_to_string(&p) {
            entries.push(("env/clock.json".into(), red.apply(&t).into_bytes()));
        }
    }
    if let Some(dir) = clockstore::config_dir() {
        let mut logs = recent_files(&dir.join("logs"), |_| true);
        logs.extend(recent_files(&dir, |n| {
            n.starts_with("crash-") && n.ends_with(".txt")
        }));
        for f in logs {
            if let Ok(t) = std::fs::read_to_string(&f) {
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                entries.push((
                    format!("logs/{}", red.apply(&name)),
                    red.apply_log(&t).into_bytes(),
                ));
            }
        }
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// `v` as the report holds it, the watches' names taken out of its words
/// (#3645).
fn private(v: &Value, red: &mut Redactor) -> Vec<u8> {
    let mut v = v.clone();
    without_watches_in(&mut v);
    red.apply(&pretty(&v)).into_bytes()
}

/// The configuration of the explicit excerpt replay command: core's
/// defaults, as `analyze` reads with no other flag, at `bph` and `lift_deg`.
fn excerpt_analysis_config(bph: Option<u32>, lift_deg: f64) -> AnalysisConfig {
    let mut cfg = AnalysisConfig {
        bph,
        // Job::write always emits --lift, including a numeric value of 52.
        // This describes replay arguments, not the original app's provenance.
        lift_known: true,
        ..Default::default()
    };
    cfg.amplitude.lift_deg = lift_deg;
    cfg
}

/// What `timegrapher analyze audio/excerpt.flac --json` prints, with the
/// command line's own defaults, so `report --replay` compares like with
/// like. The FLAC is read back as the command line reads it.
fn analyze_like_the_cli(flac: &[u8], bph: Option<u32>, lift_deg: f64) -> Result<Value, String> {
    // Named for the thread too: each save runs on its own, so two reports
    // saved at once in one process (as the tests do) don't share it.
    let thread: String = format!("{:?}", std::thread::current().id())
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let tmp = std::env::temp_dir().join(format!(
        "timegrapher-report-{}-{thread}.flac",
        std::process::id()
    ));
    std::fs::write(&tmp, flac).map_err(|e| e.to_string())?;
    let loaded = audio::load(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let audio = loaded.map_err(|e| e.to_string())?;
    let cfg = excerpt_analysis_config(bph, lift_deg);
    let a = analyze(&audio, &cfg);
    excerpt_document(&a.summary, &cfg)
}

/// The excerpt's `analyze --json` document: core's settings and body
/// (`analyze_doc`), as the command line writes them, in its envelope.
fn excerpt_document(summary: &Summary, cfg: &AnalysisConfig) -> Result<Value, String> {
    use timegrapher_core::analyze_doc;
    let mut doc = json!({
        "schema": format!("timegrapher.analyze/{}", analyze_doc::VERSION),
        "software": software(),
        "input": {
            "files": [{ "path": "audio/excerpt.flac" }],
            "settings": analyze_doc::settings(cfg, None),
        },
    });
    let usb = analyze_doc::usb_clock(summary);
    let body = analyze_doc::body(summary, usb.as_ref().map(|(p, f)| (*p, f.as_str())))?;
    if let (Some(d), Value::Object(b)) = (doc.as_object_mut(), body) {
        d.extend(b);
    }
    Ok(doc)
}

/// The same `software` block the command line's documents carry.
pub(crate) fn software() -> Value {
    let dirty = match env!("TIMEGRAPHER_GIT_DIRTY") {
        "true" => json!(true),
        "false" => json!(false),
        _ => Value::Null,
    };
    json!({
        "name": "timegrapher",
        "version": env!("CARGO_PKG_VERSION"),
        "git_hash": env!("TIMEGRAPHER_GIT_HASH"),
        "git_dirty": dirty,
        "build_date": env!("TIMEGRAPHER_BUILD_DATE"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::redact::replace_word;

    /// A save whose thread ends without answering says it failed (#1891).
    #[test]
    fn a_save_that_stops_without_answering_failed() {
        let (tx, rx) = channel::<Saved>();
        assert!(saved_answer(&rx).is_none(), "still saving");
        drop(tx);
        assert!(matches!(saved_answer(&rx), Some(Saved::Failed(e)) if e == "it stopped part way"));
    }
    use timegrapher_core::synth::{generate, SynthConfig};

    fn assert_explicit_replay_lift(bph: Option<u32>, lift: f64) {
        let cfg = excerpt_analysis_config(bph, lift);
        assert_eq!(cfg.bph, bph, "Auto remains automatic");
        assert_eq!(cfg.amplitude.lift_deg, lift);
        assert_eq!(cfg.escape_teeth, 15);
        assert_eq!(cfg.envelope.highpass_hz, 1500.0);
        assert!(cfg.envelope.notch_hz.is_empty());
        // Exercise the actual assessment rule without generating sound.
        // The real bundle test below covers the analysis integration.
        let assessment = timegrapher_core::measure::assess(
            &[],
            &[],
            &timegrapher_core::measure::Context {
                lift_known: cfg.lift_known,
                ..Default::default()
            },
        );
        assert!(!assessment.doubts.lift_unknown, "{bph:?}, {lift}");
        assert!(assessment
            .caveats
            .iter()
            .all(|c| !matches!(c, timegrapher_core::measure::Caveat::LiftUnknown)));
    }

    #[test]
    fn excerpt_replay_fixed_default_lift() {
        assert_explicit_replay_lift(Some(28800), 52.0);
    }

    #[test]
    fn excerpt_replay_fixed_custom_lift() {
        assert_explicit_replay_lift(Some(28800), 49.5);
    }

    #[test]
    fn excerpt_replay_auto_default_lift() {
        assert_explicit_replay_lift(None, 52.0);
    }

    #[test]
    fn excerpt_replay_auto_custom_lift() {
        assert_explicit_replay_lift(None, 49.5);
    }

    // Supplied measurement records: these tests exercise document construction,
    // not USB detection, acoustic fitting, or new clock estimates.
    fn clock_summary(ppm: Option<f64>, fitted: bool) -> Summary {
        use timegrapher_core::{
            analysis::Clipping, confidence::Doubts, timing::TimingFit, usbclock::UsbClock,
        };
        Summary {
            bph_set: Some(28800),
            bph_set_from: None,
            duration_s: 60.0,
            sample_rate: 48000,
            bph: 28800,
            bph_heard: None,
            rate_guessed: false,
            beats_found: 480,
            beats_found_fraction: 1.0,
            watch_heard: fitted,
            overall: fitted.then_some(TimingFit {
                rate_s_per_day: 12.0,
                beat_error_ms: Some(0.2),
                period_s: 0.125,
                jitter_us: 10.0,
                beats_used: 480,
            }),
            beat_error_source: None,
            beat_error_unlock_ms: None,
            rate_p05: None,
            rate_p95: None,
            jitter_us: None,
            timing_scatter_fraction: None,
            amplitude_deg: None,
            amplitude_even_deg: None,
            amplitude_odd_deg: None,
            amplitude_se_deg: None,
            amplitude_even_se_deg: None,
            amplitude_odd_se_deg: None,
            lift_deg: 52.0,
            escapement: Default::default(),
            timing_periods: vec![],
            amplitude_periods: vec![],
            clipping: Clipping {
                samples: 0,
                beats: 0,
                beat_fraction: 0.0,
                peak_dbfs: -10.0,
            },
            usb_clock: ppm.map(|ppm| UsbClock {
                ppm,
                lines: 3,
                spread_ppm: 0.125,
            }),
            rate_s_per_day: fitted.then_some(12.0),
            rate_corrected_s_per_day: fitted
                .then(|| ppm.map(|p| clockstore::correct_rate(12.0, p)))
                .flatten(),
            doubts: Doubts {
                clipped: false,
                beats_missing: false,
                lift_unknown: false,
                clock_unknown: ppm.is_none(),
            },
            confidence: None,
            caveats: vec![],
            shape: None,
            awaiting: false,
        }
    }

    fn assert_clock_document(ppm: Option<f64>, fitted: bool) {
        let summary = clock_summary(ppm, fitted);
        // Where no watch is heard, analyze/3 counts no beats of a watch
        // (#2378), as core's `Summary::count_no_watch` gives them; that rule
        // is tested in core, and the excerpt carries it.
        let mut counted = summary.clone();
        counted.count_no_watch();
        let raw = serde_json::to_value(&counted).unwrap();
        let doc = excerpt_document(&summary, &excerpt_analysis_config(Some(28800), 52.0)).unwrap();
        // Every summary field passes unchanged but the rate, which
        // analyze/3 gives as the headline rate, corrected at the
        // document's clock where it has one (#2105); the card's rate is
        // `rate_card_s_per_day`.
        let headline = |r: &Value| match (ppm, r.as_f64()) {
            (Some(ppm), Some(r)) => json!(timegrapher_core::clockstore::correct_rate(r, ppm)),
            _ => r.clone(),
        };
        for (key, value) in raw.as_object().unwrap() {
            let want = match key.as_str() {
                "rate_s_per_day" => headline(value),
                "overall" if value.is_object() => {
                    let mut o = value.clone();
                    o["rate_s_per_day"] = headline(&value["rate_s_per_day"]);
                    o
                }
                _ => value.clone(),
            };
            assert_eq!(doc[key], want, "summary field {key}");
        }
        assert_eq!(doc["rate_card_s_per_day"], raw["rate_s_per_day"]);
        if ppm.is_some() && fitted {
            assert_eq!(doc["rate_s_per_day"], doc["clock"]["rate_s_per_day"]);
        }
        match ppm {
            Some(ppm) => {
                assert_eq!(doc["clock"]["ppm"], ppm);
                assert_eq!(
                    doc["clock"]["from"],
                    "from 3 USB lines in the recording, 0.1 ppm apart"
                );
                assert_eq!(doc["clock"]["rate_error_s_per_day"], -ppm * 1e-6 * 86400.0);
                assert_eq!(
                    doc["clock"]["rate_s_per_day"],
                    fitted
                        .then(|| (1.0 + 12.0 / 86400.0) / (1.0 - ppm * 1e-6) * 86400.0 - 86400.0)
                        .map_or(Value::Null, |v| json!(v))
                );
            }
            None => assert!(doc.get("clock").is_none()),
        }
    }

    #[test]
    fn excerpt_clock_positive() {
        assert_clock_document(Some(100.0), true);
    }
    #[test]
    fn excerpt_clock_negative() {
        assert_clock_document(Some(-100.0), true);
    }
    #[test]
    fn excerpt_clock_zero() {
        assert_clock_document(Some(0.0), true);
    }
    #[test]
    fn excerpt_clock_without_rate() {
        assert_clock_document(Some(100.0), false);
    }
    #[test]
    fn excerpt_clock_absent() {
        assert_clock_document(None, true);
    }

    /// A report from a recording holds the excerpt cut where asked, the
    /// analysis `report --replay` runs again, the app's readings and the
    /// consent, all listed in the manifest with their checksums.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "over the limit before it was set; split it (architecture guide, section 12)"
    )]
    fn a_report_holds_the_excerpt_and_its_analysis() {
        let dir = std::env::temp_dir().join(format!("tg-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("take.wav");
        let cfg = SynthConfig {
            duration_s: 40.0,
            rate_s_per_day: 10.0,
            ..Default::default()
        };
        let a = generate(&cfg, |_| 280.0, |_| 0.0);
        audio::write_wav(&wav, &a).unwrap();
        let src = Source {
            files: vec![wav.clone()],
            total_s: 40.0,
            name: "take.wav".into(),
            live: false,
            end_s: 40.0,
            about: Value::Null,
            cfg: None,
            kept: None,
        };
        let clip = cut_clip(&src.files, 0.0).unwrap();
        assert!((clip.len_s() - 40.0).abs() < 0.01 && clip.outline.len() <= COLUMNS);
        let job = Job {
            zip: dir.join("r.zip"),
            created: "2026-10-10T23:00:00.000Z".into(),
            kind: Kind::Reading,
            note: "rate jumps".into(),
            source: Some(src),
            sound: Some(Excerpt {
                from_s: 5.0,
                span_s: 30.0,
            }),
            listened: true,
            cc0: false,
            shown: Shown {
                bph: Some(28800),
                lift_deg: 52.0,
                app: json!({ "rate_s_per_day": 10.0, "doubts": { "lift_unknown": true } }),
            },
        };
        job.write().unwrap();
        let files = archive::read_zip(&job.zip).unwrap();
        let get = |n: &str| &files.iter().find(|(p, _)| p == n).unwrap().1;
        let m: Value = serde_json::from_slice(get("manifest.json")).unwrap();
        assert_eq!(m["schema"], "timegrapher.report/1");
        assert_eq!(m["kind"], "reading");
        assert_eq!(m["consent"]["listened_back"], true);
        assert_eq!(m["consent"]["corpus_cc0"], false);
        assert_eq!(
            m["commands"][0]["args"],
            json!([
                "analyze",
                "audio/excerpt.flac",
                "--json",
                "--bph",
                "28800",
                "--lift",
                "52"
            ])
        );
        for f in m["files"].as_array().unwrap() {
            let d = get(f["path"].as_str().unwrap());
            assert_eq!(f["sha256"], archive::sha256_hex(d));
        }
        let x = excerpt::read(&{
            let p = dir.join("x.flac");
            std::fs::write(&p, get("audio/excerpt.flac")).unwrap();
            p
        })
        .unwrap();
        assert!((x.duration_s() - 30.0).abs() < 0.01);
        let r: Value = serde_json::from_slice(get("results/analyze-excerpt.json")).unwrap();
        assert_eq!(r["doubts"]["lift_unknown"], false);
        assert!(r["caveats"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["code"] != "lift_unknown"));
        let captured: Value = serde_json::from_slice(get("results/app.json")).unwrap();
        assert_eq!(
            captured, job.shown.app,
            "original app capture remains independent"
        );
        let rate = r["overall"]["rate_s_per_day"].as_f64().unwrap();
        assert!((rate - 10.0).abs() < 1.0, "{rate}");
        assert!(
            r.get("clock").is_none(),
            "ordinary fixture has no USB correction"
        );

        // A second bundle, from the same fixture with a USB clock's tones added.
        let mut usb_audio = a.clone();
        for (i, sample) in usb_audio.samples.iter_mut().enumerate() {
            for f in [5000.0, 6000.0, 7000.0] {
                *sample += (0.01
                    * (std::f64::consts::TAU * f * (1.0 + 20e-6) * i as f64
                        / usb_audio.sample_rate as f64)
                        .sin()) as f32;
            }
        }
        audio::write_wav(&wav, &usb_audio).unwrap();
        let usb_job = Job {
            zip: dir.join("usb.zip"),
            ..job
        };
        usb_job.write().unwrap();
        let usb_files = archive::read_zip(&usb_job.zip).unwrap();
        let usb_get = |name: &str| &usb_files.iter().find(|(p, _)| p == name).unwrap().1;
        let usb_doc: Value =
            serde_json::from_slice(usb_get("results/analyze-excerpt.json")).unwrap();
        assert!(
            usb_doc["usb_clock"].is_object(),
            "USB fixture must yield an estimate"
        );
        assert_eq!(usb_doc["clock"]["ppm"], usb_doc["usb_clock"]["ppm"]);
        assert_eq!(
            usb_doc["clock"]["rate_s_per_day"],
            usb_doc["rate_corrected_s_per_day"]
        );
        assert_eq!(
            serde_json::from_slice::<Value>(usb_get("results/app.json")).unwrap(),
            usb_job.shown.app
        );
        let usb_manifest: Value = serde_json::from_slice(usb_get("manifest.json")).unwrap();
        assert_eq!(
            usb_manifest["commands"], m["commands"],
            "same replay settings"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_are_removed_as_whole_words() {
        assert_eq!(replace_word("peter's peterson", "peter", "<user>").1, 1);
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod dialog_tests;
