//! Settings › General (#3240): how the app looks and names positions,
//! each choice a picture of what it does; listening; the headphones; the
//! Watches folder and the fields every watch has; and the rest. Two columns on a wide window, one below.

use super::position::Names;
use super::*;

/// From this window width up, General's groups sit in two columns.
const TWO_COLUMNS_W: f32 = 1600.0;

/// The two columns together are no wider than this, centred.
const COLUMNS_MAX_W: f32 = 2100.0;

/// Between the two columns.
const COLUMN_GAP: f32 = 28.0;

/// The left column's share of the two, against the right's 1.
const LEFT_SHARE: f32 = 1.25;

/// The least the right column keeps when the left widens to hold four
/// Position Names tiles across (Hugh 197 on #3246).
const RIGHT_LEAST_W: f32 = 600.0;

/// A group panel's inner margin, both sides together.
const PANEL_MARGINS_W: f32 = 26.0;

/// Below [`TWO_COLUMNS_W`], the one column is no wider than this,
/// centred (Hugh 197 on #3240): a switch stays near its name.
const ONE_COLUMN_MAX_W: f32 = 1000.0;

/// Between tiles, and around a tile's picture.
const TILE_GAP: f32 = 12.0;

/// The widest an Appearance tile's picture is drawn.
const APPEARANCE_PIC_W: f32 = 240.0;

/// What each Position Names tile says under its name.
fn names_caption(n: Names) -> &'static str {
    match n {
        Names::Crown => "Where the crown points",
        Names::HourUp => "The hour at the top (Witschi)",
        Names::HourDown => "The hour at the bottom",
        Names::Pendant => "Where the pendant points",
    }
}

impl TimegrapherApp {
    /// Settings' General page: in two columns from [`TWO_COLUMNS_W`],
    /// Appearance and Position Names at the left, the rest at the right;
    /// one column below.
    pub(super) fn general_settings(&mut self, ui: &mut egui::Ui) {
        let window_w = ui.ctx().content_rect().width();
        if window_w < TWO_COLUMNS_W {
            let w = ui.available_width().min(ONE_COLUMN_MAX_W);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space((ui.available_width() - w) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    self.general_looks(ui);
                    self.general_rest(ui);
                });
            });
            return;
        }
        let all = ui.available_width().min(COLUMNS_MAX_W);
        let share = (all - COLUMN_GAP) * LEFT_SHARE / (LEFT_SHARE + 1.0);
        // Wide enough for four Position Names tiles where the right
        // column keeps its least width: the page is then half as tall.
        let four = names_need(4.0) + PANEL_MARGINS_W;
        let left = match all - COLUMN_GAP - four >= RIGHT_LEAST_W {
            true => share.max(four),
            false => share,
        };
        let right = all - COLUMN_GAP - left;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space((ui.available_width() - all) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(left);
                self.general_looks(ui);
            });
            ui.add_space(COLUMN_GAP);
            ui.vertical(|ui| {
                ui.set_width(right);
                self.general_rest(ui);
            });
        });
    }

    /// Appearance and Position Names, each a row of tiles showing what
    /// it does.
    fn general_looks(&mut self, ui: &mut egui::Ui) {
        let mut t = ui.ctx().options(|o| o.theme_preference);
        theme::wide_group(ui, "Appearance", None, |g| {
            g.whole(|ui| appearance_tiles(ui, &mut t));
        });
        if t != ui.ctx().options(|o| o.theme_preference) {
            ui.ctx().set_theme(t);
            self.theme = t;
        }
        let mut names = self.position_names;
        theme::wide_group(ui, "Position Names", None, |g| {
            g.whole(|ui| {
                names_tiles(ui, &mut names);
                ui.label(
                    RichText::new(
                        "The same watch, crown up, in each. Saved takes keep their codes.",
                    )
                    .size(theme::CAPTION_PT)
                    .color(theme::pal(ui).text_secondary),
                );
            });
        });
        self.position_names = names;
        super::position::set_names(ui.ctx(), self.position_names);
    }

    /// Listening, Headphones, the Watches folder, its fields and More.
    fn general_rest(&mut self, ui: &mut egui::Ui) {
        self.listening_group(ui);
        self.hearing_group(ui);
        let root = self.library_root();
        let failed = self.library_move_failed.clone();
        let refused = self.move_refusal().map(str::to_string).or(failed);
        let act = settings_window::library_section(
            ui,
            root.as_deref(),
            &self.library,
            self.library_moving.as_ref().map(|(to, _)| to.as_path()),
            self.library_dir.is_some(),
            &self.takes_writing(),
            refused.as_deref(),
        );
        if let Some(act) = act {
            self.library_action(act);
        }
        self.fields_group(ui);
        self.more_group(ui);
    }

    /// Listen When the App Opens, Keep Awake and Stop With No Beat.
    fn listening_group(&mut self, ui: &mut egui::Ui) {
        let awake = self.awake_words();
        theme::wide_group(ui, "Listening", None, |g| {
            let hint = "Start listening to the microphone as soon as the app opens, for the \
                        watch on the stand. Off, Listen on the Listen card starts it.";
            g.icon_row(
                theme::Icon::Record,
                "Listen When the App Opens",
                theme::Caption::Text(match self.listen_at_open {
                    true => "On: listening starts as the app opens.",
                    false => "Off: press Listen to start.",
                }),
                hint,
                |ui| theme::switch(ui, &mut self.listen_at_open).on_hover_text(hint),
            );
            let mut hint = "While listening or running a test plan, stop the computer going \
                            to sleep on its own, so a long take isn't cut short. The screen \
                            can still lock and switch off."
                .to_string();
            if let Some((_, said)) = &awake {
                hint = format!("{hint}\n\n{said}");
            }
            let hint = hint.as_str();
            g.icon_row(
                theme::Icon::TimeOfDay,
                "Keep Awake",
                match &awake {
                    Some((w, _)) => theme::Caption::Alert(theme::Alert::Warning, w),
                    None if self.keep_awake => {
                        theme::Caption::Text("The computer doesn't sleep while listening.")
                    }
                    None => theme::Caption::Text(
                        "Off: the computer can sleep, except in a Power Reserve Test.",
                    ),
                },
                hint,
                |ui| theme::switch(ui, &mut self.keep_awake).on_hover_text(hint),
            );
            self.no_beat_row(g);
        });
    }

    /// Check for Updates at Start, and Run After Saving a Take.
    fn more_group(&mut self, ui: &mut egui::Ui) {
        theme::wide_group(ui, "More", None, |g| {
            let hint =
                "Ask GitHub whether a newer Open Timegrapher is published each time the app \
                 starts, and say so if there is. It sends no account or identifier, and \
                 nothing installs itself. Help > Check for Updates… asks now.";
            g.icon_row(
                theme::Icon::Info,
                "Check for Updates at Start",
                theme::Caption::Text("Asks GitHub once. Sends nothing about you."),
                hint,
                |ui| theme::switch(ui, &mut self.check_at_start).on_hover_text(hint),
            );
            let hint = "A command of your own, run each time a take is saved with listening \
                        stopped: for another program that keeps your takes, such as a \
                        shop's records. The take's folder is added as its last argument and \
                        is in TIMEGRAPHER_TAKE. What it exits with, a failure included, \
                        goes only to the app's log. Empty runs nothing.";
            g.row_under(
                "Run After Saving a Take",
                theme::Caption::Text("The take's folder is added as the last argument."),
                hint,
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.after_save_command)
                            .hint_text("No command")
                            .desired_width(f32::INFINITY),
                    )
                    .on_hover_text(hint)
                },
            );
        });
    }
}

/// `n` tiles across `ui`'s width in `cols` columns, `h` tall each and no
/// wider than `most_w`, drawn
/// by `draw` given the tile's index and rect: their name and caption
/// under what it draws, the one `picked` ringed in the accent colour.
/// Which was clicked, if any.
fn tiles(
    ui: &mut egui::Ui,
    words: &[(&str, &str, &str)],
    (cols, h, most_w): (usize, f32, f32),
    picked: usize,
    mut draw: impl FnMut(&egui::Ui, usize, egui::Rect),
) -> Option<usize> {
    let pal = theme::pal(ui);
    let gaps = TILE_GAP * (cols - 1) as f32;
    let w = ((ui.available_width() - gaps) / cols as f32).min(most_w);
    // Tiles held to `most_w` sit together in the middle.
    let indent = (ui.available_width() - gaps - w * cols as f32) / 2.0;
    let name_h = 22.0;
    let caption_h = 20.0;
    let tile_h = TILE_GAP + h + 6.0 + name_h + caption_h + TILE_GAP;
    let mut clicked = None;
    for (row, chunk) in words.chunks(cols).enumerate() {
        if row > 0 {
            ui.add_space(TILE_GAP);
        }
        ui.horizontal(|ui| {
            ui.add_space(indent);
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for (c, &(name, caption, hint)) in chunk.iter().enumerate() {
                let i = row * cols + c;
                let (rect, r) = ui.allocate_exact_size(Vec2::new(w, tile_h), egui::Sense::click());
                let on = i == picked;
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name)
                });
                let radius = egui::CornerRadius::same(theme::CARD_RADIUS);
                if on {
                    ui.painter()
                        .rect_filled(rect, radius, pal.accent.gamma_multiply(0.10));
                    ui.painter().rect_stroke(
                        rect.shrink(1.0),
                        radius,
                        egui::Stroke::new(2.0_f32, pal.accent),
                        egui::StrokeKind::Inside,
                    );
                } else if r.hovered() {
                    ui.painter().rect_filled(rect, radius, pal.control_hover);
                }
                let pic = egui::Rect::from_min_size(
                    rect.min + Vec2::splat(TILE_GAP),
                    Vec2::new(w - 2.0 * TILE_GAP, h),
                );
                draw(ui, i, pic);
                let y = pic.bottom() + 6.0;
                ui.painter().text(
                    egui::pos2(rect.center().x, y),
                    egui::Align2::CENTER_TOP,
                    name,
                    theme::semibold(theme::ROW_NAME_PT),
                    pal.text,
                );
                // One line, cut to the tile, its whole in the hover.
                let font = egui::FontId::proportional(theme::CAPTION_PT);
                let shown = theme::middle_cut(ui, caption, &font, w - 8.0);
                ui.painter().text(
                    egui::pos2(rect.center().x, y + name_h),
                    egui::Align2::CENTER_TOP,
                    shown,
                    font,
                    pal.text_secondary,
                );
                if r.on_hover_text(hint).clicked() {
                    clicked = Some(i);
                }
            }
        });
    }
    ui.add_space(6.0);
    clicked
}

/// Appearance's three tiles, Auto, Light and Dark, each the app in
/// miniature in that theme; Auto split corner to corner.
fn appearance_tiles(ui: &mut egui::Ui, t: &mut egui::ThemePreference) {
    use egui::ThemePreference as T;
    const CHOICES: [(T, &str, &str, &str); 3] = [
        (
            T::System,
            "Auto",
            "Follows the system",
            "Follow the system's light or dark setting",
        ),
        (T::Light, "Light", "", "Always light"),
        (T::Dark, "Dark", "", "Always dark"),
    ];
    let words: Vec<(&str, &str, &str)> = CHOICES.iter().map(|c| (c.1, c.2, c.3)).collect();
    let picked = CHOICES.iter().position(|c| c.0 == *t).unwrap_or(0);
    let tile_w = (ui.available_width() - 2.0 * TILE_GAP) / 3.0;
    let pic_w = (tile_w - 2.0 * TILE_GAP).min(APPEARANCE_PIC_W);
    let h = pic_w * 9.0 / 16.0;
    let clicked = tiles(ui, &words, (3, h, f32::INFINITY), picked, |ui, i, room| {
        let pic = egui::Rect::from_center_size(room.center(), Vec2::new(pic_w, h));
        super::settings_previews::appearance(ui.painter(), pic, CHOICES[i].0);
    });
    if let Some(i) = clicked {
        *t = CHOICES[i].0;
    }
}

/// Position Names' four tiles, each the Current Position card showing
/// the watch crown up in that naming: as many across as fit with the
/// card at its own width, never squeezed (Hugh 197 on #3240), four, two
/// or one.
fn names_tiles(ui: &mut egui::Ui, names: &mut Names) {
    let words: Vec<(&str, &str, String)> = Names::ALL
        .iter()
        .map(|n| (n.title(), names_caption(*n), format!("{}.", n.example())))
        .collect();
    let words: Vec<(&str, &str, &str)> = words.iter().map(|w| (w.0, w.1, w.2.as_str())).collect();
    let picked = Names::ALL.iter().position(|n| n == names).unwrap_or(0);
    let h = theme::READINGS_CARD_H;
    // A tile is never wider than the card in it.
    let most_w = super::POSITION_W + 2.0 * TILE_GAP;
    let cols = names_columns(ui.available_width());
    let clicked = tiles(ui, &words, (cols, h, most_w), picked, |ui, i, room| {
        // Never wider than the card itself.
        let w = room.width().min(super::POSITION_W);
        let card = egui::Rect::from_center_size(room.center(), Vec2::new(w, h));
        super::position_card::position_preview(ui, card, Names::ALL[i]);
    });
    if let Some(i) = clicked {
        *names = Names::ALL[i];
    }
}

/// How many Position Names tiles sit across `room`: four, two or one,
/// each wide enough for the card at its own width.
pub(super) fn names_columns(room: f32) -> usize {
    let fits = |n: f32| names_need(n) <= room;
    match () {
        _ if fits(4.0) => 4,
        _ if fits(2.0) => 2,
        _ => 1,
    }
}

/// The width `n` Position Names tiles across need, each wide enough for
/// the card at its own width.
fn names_need(n: f32) -> f32 {
    let tile = super::POSITION_W + 2.0 * TILE_GAP;
    n * tile + (n - 1.0) * TILE_GAP
}
