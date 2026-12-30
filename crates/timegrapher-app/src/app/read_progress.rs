//! How far the reading of a take has got ([`ReadProgress`]) and how it
//! shows: the lines and bar on the Paper Strip ([`analysing_lines`]), the
//! status bar's bar ([`status_bar`]) and the ring on the take's tab
//! ([`ring`], #4758). Once all the sound is read, the quiet parts are
//! still looked through for another watch, and how long that takes isn't
//! known: a short piece moves then, in place of a full bar or ring that
//! would read as done.

use super::*;

/// How far a reading has got.
pub(super) struct ReadProgress {
    /// The sound read so far, seconds.
    done: f64,
    /// The take's length, seconds, where its files give it.
    duration_s: Option<f64>,
    /// How long it has been read for, seconds.
    elapsed_s: f64,
}

impl ReadProgress {
    pub(super) fn new(
        progress: &std::sync::atomic::AtomicU64,
        duration_s: Option<f64>,
        started: Instant,
    ) -> Self {
        ReadProgress {
            done: f64::from_bits(progress.load(std::sync::atomic::Ordering::Relaxed)),
            duration_s,
            elapsed_s: started.elapsed().as_secs_f64(),
        }
    }

    /// Of a take opening.
    pub(super) fn of(b: &Batch) -> Self {
        Self::new(&b.progress, b.duration_s, b.started)
    }

    /// The part of the sound read, 0 to 1; none where the length isn't
    /// known.
    fn part(&self) -> Option<f64> {
        (self.duration_s).map(|d| (self.done / d.max(1e-9)).clamp(0.0, 1.0))
    }

    /// Whether all of the take's sound is read, its files' lengths added up
    /// to within a hundredth of a second.
    fn all_read(&self) -> bool {
        self.duration_s.is_some_and(|d| self.done > d - 0.01)
    }

    /// The part read, where that says how far there is to go: none with the
    /// length not known, nor once all the sound is read.
    fn part_way(&self) -> Option<f64> {
        self.part().filter(|_| !self.all_read())
    }

    /// The time left at the pace so far, seconds, once there is a pace to
    /// go by.
    fn left_s(&self) -> Option<f64> {
        let paced = self.done > 0.0 && self.elapsed_s > 3.0 && !self.all_read();
        let d = self.duration_s.filter(|_| paced)?;
        Some((d - self.done).max(0.0) * self.elapsed_s / self.done)
    }

    /// The hover of the tab where the take `name` opens.
    pub(super) fn tab_hint(&self, name: &str) -> String {
        if self.all_read() {
            return format!("Opening {name}: {STILL_CHECKING}.");
        }
        let far = self.part().map(|f| format!(": {:.0}%", 100.0 * f));
        let left = (self.left_s()).map(|s| format!(", about {} to go", length_text(s)));
        format!(
            "Opening {name}{}{}.",
            far.unwrap_or_default(),
            left.unwrap_or_default()
        )
    }
}

/// What an open still does once all the sound is read.
const STILL_CHECKING: &str = "still checking the quiet parts for another watch";

/// How often what shows a reading is drawn again.
const REDRAW: std::time::Duration = std::time::Duration::from_millis(250);

/// The moving piece's share of a bar, and of a ring.
const PIECE: f32 = 0.24;
/// How long the piece takes along a bar and back, or round a ring, seconds.
const ROUND_S: f64 = 6.0;

/// The tab's ring: from its middle to the middle of its line, and its
/// line's width.
const RING_R: f32 = 4.5;
const RING_LINE: f32 = 2.0;
/// The points the ring's arc is drawn through.
const RING_POINTS: u8 = 40;

/// How far the reading of a take has got, as an open shows it: `Analysing
/// {label}`, a bar with its %, and the sound read so far of the take's
/// length, with the time left at the pace so far. Once all of it is read,
/// what is still done: no 100% and no time left while it waits (#4693).
pub(super) fn analysing_lines(
    ui: &mut egui::Ui,
    pal: &theme::Palette,
    label: &str,
    read: &ReadProgress,
) {
    ui.label(RichText::new(format!("Analysing {label}")).font(theme::semibold(18.0)));
    // The bar's track in the control colour, to stand out on the card.
    ui.scope(|ui| {
        ui.visuals_mut().extreme_bg_color = pal.control;
        let size = Vec2::new(ui.available_width(), 16.0);
        if read.all_read() {
            return waiting_bar(ui, size, "");
        }
        let part = read.part();
        let words = part.map_or_else(String::new, |f| format!("{:.0}%", 100.0 * f));
        let font = egui::TextStyle::Button;
        part_bar(ui, size, part.unwrap_or(0.0), (&words, font));
    });
    let mut line = match read.duration_s {
        Some(d) if read.all_read() => {
            format!("{} of sound read · {STILL_CHECKING}", length_text(d))
        }
        Some(d) => format!(
            "{} of {} of sound analysed",
            length_text(read.done),
            length_text(d)
        ),
        None => format!("{} of sound analysed", length_text(read.done)),
    };
    if let Some(left) = read.left_s() {
        line += &format!(" · about {} to go", length_text(left));
    }
    ui.label(RichText::new(line).color(pal.text_secondary));
}

/// The status bar's bar while a take is read, its words in it.
pub(super) fn status_bar(ui: &mut egui::Ui, read: &ReadProgress) {
    let words = batch_words(read.part().unwrap_or(0.0), read.part_way().is_some());
    let size = Vec2::new(240.0, 14.0);
    if read.all_read() {
        return waiting_bar(ui, size, &words);
    }
    let font = egui::TextStyle::Small;
    part_bar(ui, size, read.part().unwrap_or(0.0), (&words, font));
}

/// A bar filled from the left by `part`, 0 to 1, its words over it.
pub(crate) fn part_bar(
    ui: &mut egui::Ui,
    size: Vec2,
    part: f64,
    (words, style): (&str, egui::TextStyle),
) -> egui::Response {
    // Never narrower than its round ends.
    let w = (size.x * part.clamp(0.0, 1.0) as f32).max(size.y);
    let bar = piece_bar(ui, size, 0.0..=w, (words, style));
    bar.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, ui.is_enabled(), words);
        info.value = Some((100.0 * part).floor());
        info
    });
    bar
}

/// A bar for a wait of a length not known: a short piece moves along it and
/// back.
fn waiting_bar(ui: &mut egui::Ui, size: Vec2, words: &str) {
    let there = ui.input(|i| (i.time / ROUND_S).fract()) as f32;
    let there = 1.0 - (2.0 * there - 1.0).abs();
    let w = size.x * PIECE;
    let left = (size.x - w) * there;
    let bar = piece_bar(ui, size, left..=left + w, (words, egui::TextStyle::Small));
    bar.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, ui.is_enabled(), words)
    });
    ui.ctx().request_repaint_after(REDRAW);
}

/// A bar as rounded as an `egui::ProgressBar`, filled along `piece` of its
/// width, `words` over it in the colour that reads on the filled piece and
/// the one that reads on the rest: egui's own has one colour for both,
/// white on white in the light theme (#4768).
fn piece_bar(
    ui: &mut egui::Ui,
    size: Vec2,
    piece: std::ops::RangeInclusive<f32>,
    (words, style): (&str, egui::TextStyle),
) -> egui::Response {
    let pal = theme::pal(ui);
    let (rect, bar) = ui.allocate_exact_size(size, egui::Sense::hover());
    let round = rect.height() / 2.0;
    let (from, to) = (rect.left() + piece.start(), rect.left() + piece.end());
    let piece = egui::Rect::from_x_y_ranges(from..=to, rect.y_range());
    let track = ui.visuals().extreme_bg_color;
    ui.painter().rect_filled(rect, round, track);
    ui.painter().rect_filled(piece, round, pal.accent);
    if !words.is_empty() {
        let font = style.resolve(ui.style());
        for (over, colour) in [(rect, pal.text_secondary), (piece, pal.on_accent)] {
            let g = (ui.painter()).layout_no_wrap(words.to_string(), font.clone(), colour);
            let at = rect.left_center() + Vec2::new(ui.spacing().item_spacing.x, -g.size().y / 2.0);
            (ui.painter().with_clip_rect(over)).galley(at, g, colour);
        }
    }
    bar
}

/// The ring on the tab of a take opening, its middle at `at`: filled
/// clockwise from the top with the part of the sound read; with all of it
/// read, or its length not known, a short piece turns. Drawn again by
/// itself, as the tab may be one whose bench isn't on show.
pub(super) fn ring(ui: &egui::Ui, at: egui::Pos2, read: &ReadProgress) {
    let pal = theme::pal(ui);
    let track = pal.text_tertiary.gamma_multiply(0.35);
    let turn = ui.input(|i| (i.time / ROUND_S).fract()) as f32;
    let (from, part) = match read.part_way() {
        Some(f) => (0.0, f as f32),
        None => (turn, PIECE),
    };
    let arc = (0..=RING_POINTS).map(|k| {
        let t = from + part * f32::from(k) / f32::from(RING_POINTS);
        at + RING_R * Vec2::angled(std::f32::consts::TAU * t - std::f32::consts::FRAC_PI_2)
    });
    let painter = ui.painter();
    painter.circle_stroke(at, RING_R, egui::Stroke::new(RING_LINE, track));
    painter.line(arc.collect(), egui::Stroke::new(RING_LINE, pal.accent));
    ui.ctx().request_repaint_after(REDRAW);
}
