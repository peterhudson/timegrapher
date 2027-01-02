//! The Current Position card (Hugh 200's spec on #3286, card B): the
//! watch's picture and the name of where it is, a line under it when
//! there is something to say, and one picker, `‹ name ▾ ›`. ‹ and › and
//! Cmd + arrows (Ctrl + arrows off a Mac) step a cursor over the
//! positions in core's order ([`timegrapher_core::position_cursor`]): it
//! flashes at [`cursor::FLASH_S`] after the last step and is set at
//! [`cursor::SET_S`], or at once with Enter; a pick from the menu is set
//! at once. The card is the same height at 6 and at 10.

use super::*;
use timegrapher_core::position_cursor as cursor;
use timegrapher_core::stand::position_not_known;

/// The name's size on the card.
const POSITION_NAME_PT: f32 = 17.0;
/// Typed angles' name, which runs long (Hugh 180).
const TYPED_NAME_PT: f32 = 13.0;
/// The line under the name.
const TURNING_LINE: &str = "Turning";
/// While the sound from before it arrived is still to be taken in.
const ARRIVED_LINE: &str = "Arrived, catching up";
pub(super) const HELD_LINE: &str = "Held by the stand";
/// The E-STOP's button while the stand turns (Hugh 200's card B).
pub(super) const STOP_BUTTON: &str = "Stop  Esc";
const STOP_HINT: &str = "Stop every stand where it is, as Esc does: the E-STOP";

/// What the station on show's stand is doing: [`TimegrapherApp::stand_doing`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum StandDoing {
    /// Held where it stopped by the E-STOP, until All Clear (#3285).
    EStopped,
    Turning,
    Held,
    NotKnown,
    /// The ports are listed, or a look ran, and its stand isn't among
    /// them (Walter 254, Hugh 200 on #3290).
    NotConnected,
}

/// The room a compact card's box leaves to the card's edges, points.
const COMPACT_EDGE: f32 = 7.0;

/// Where a compact card's box goes, and the padding either side of its
/// words `label`: no arrow, as on the narrow Listen card's boxes, and the
/// words centred in `row`; one too long for it goes into the card's own
/// padding, evenly, as far as [`COMPACT_EDGE`] (#3461).
fn compact_box(ui: &egui::Ui, row: egui::Rect, label: &str) -> (egui::Rect, f32) {
    const PAD: f32 = 4.0;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let words = ui
        .painter()
        .layout_no_wrap(label.into(), font, Color32::WHITE)
        .size()
        .x;
    let out = f32::from(theme::CARD_PADDING) - COMPACT_EDGE;
    let more = ((words + 2.0 * PAD - row.width()) / 2.0).clamp(0.0, out);
    let row = row.expand2(Vec2::new(more, 0.0));
    (row, ((row.width() - words) / 2.0).max(PAD))
}

/// The cursor over the positions: where it is, and when (the input's
/// time, seconds) it last stepped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cursor {
    pub(crate) at: Position,
    pub(crate) since_s: f64,
}

impl Cursor {
    /// How far through the wait it is at `now_s`, 0 to 1.
    fn filled(self, now_s: f64) -> f32 {
        ((now_s - self.since_s) / cursor::SET_S).clamp(0.0, 1.0) as f32
    }

    /// Whether the picker flashes at `now_s`: the pick is about to be set.
    fn flashing(self, now_s: f64) -> bool {
        now_s - self.since_s >= cursor::FLASH_S
    }
}

/// The keys that step the cursor, as this computer names them.
pub(super) fn cursor_keys(ctx: &egui::Context) -> &'static str {
    if ctx.os() == egui::os::OperatingSystem::Mac {
        "⌘ + arrows"
    } else {
        "Ctrl + arrows"
    }
}

/// The picker's hover, where the position can be set: by hand, or with a
/// `stand` set up on the station, by the stand (Hugh 211 on #3504).
pub(super) fn picker_hint(keys: &str, stand: bool) -> String {
    let after = timegrapher_core::figure_text::duration_text(cursor::SET_S);
    if stand {
        return format!(
            "The stand turns the watch to the position picked. ‹ › or {keys} step to one, and \
             the stand turns {after} after the last step, or at once with Enter. The menu turns \
             it at once."
        );
    }
    format!(
        "Where the watch is. ‹ › or {keys} step to a position, set {after} after the last \
         step, or at once with Enter. The menu sets one at once."
    )
}

impl TimegrapherApp {
    /// The cursor's keys this frame, and its pick once due: Cmd + arrows
    /// (Ctrl + arrows off a Mac) step it, → and ↓ forward, ← and ↑ back;
    /// Enter sets it at once. Esc is the E-STOP's alone (#3289). Never in
    /// the Watches view, while a field is typed in, behind a dialog, or where the
    /// position can't be set: there the cursor goes.
    pub(super) fn position_cursor(&mut self, ctx: &egui::Context) {
        let dialog = ctx.memory(|m| m.top_modal_layer().is_some());
        let blocked = self.watches_view.view != super::View::Bench
            || ctx.wants_keyboard_input()
            || dialog
            || !self.position_editable();
        if blocked {
            self.bench.test.cursor = None;
            return;
        }
        let (steps, enter, now) = ctx.input(|i| {
            let mut steps = Vec::new();
            let mut enter = false;
            for e in &i.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } = e
                else {
                    continue;
                };
                match key {
                    egui::Key::ArrowRight | egui::Key::ArrowDown
                        if modifiers.matches_exact(egui::Modifiers::COMMAND) =>
                    {
                        steps.push(true)
                    }
                    egui::Key::ArrowLeft | egui::Key::ArrowUp
                        if modifiers.matches_exact(egui::Modifiers::COMMAND) =>
                    {
                        steps.push(false)
                    }
                    egui::Key::Enter if modifiers.is_none() => enter = true,
                    _ => {}
                }
            }
            (steps, enter, i.time)
        });
        for forward in steps {
            self.cursor_step(forward, now);
        }
        self.cursor_due(enter, now, ctx);
    }

    /// One step of the cursor, `forward` or back, from where it is or,
    /// with none, from the position shown; the wait starts again.
    fn cursor_step(&mut self, forward: bool, now_s: f64) {
        let from = self
            .bench
            .test
            .cursor
            .map_or(self.shown_position(), |c| c.at);
        let to = cursor::step(self.card_ten(), from.core(), forward);
        if let Some(at) = Position::of_core(to) {
            self.bench.test.cursor = Some(Cursor { at, since_s: now_s });
        }
    }

    /// The cursor's pick set once its wait is over, or at once with
    /// `enter`; until then, drawn again as the wait fills.
    fn cursor_due(&mut self, enter: bool, now_s: f64, ctx: &egui::Context) {
        let Some(c) = self.bench.test.cursor else {
            return;
        };
        if enter || now_s - c.since_s >= cursor::SET_S {
            self.bench.test.cursor = None;
            if c.at != self.shown_position() || self.position_not_known() {
                self.pick_position(c.at);
            }
        } else {
            ctx.request_repaint();
        }
    }

    /// Whether the card offers ten: set by its 6 | 10 switch, and always
    /// while it shows a 45° stop, so it never shows one it has no place
    /// for.
    pub(super) fn card_ten(&self) -> bool {
        self.bench.test.ten_positions || self.shown_position().is_half_hour()
    }

    /// The line under the name: the stand turning the watch, or holding
    /// it once Set Up has matched it (Walter 254 on #3290); with no
    /// stand, typed angles' angles (Hugh 180), else none. Never held over
    /// an opened take's position, which isn't the stand's (#3560), by the
    /// E-STOP or not, nor while the app asks whether the stand matches its
    /// drawing (#3992).
    pub(super) fn position_sub_line(&self) -> Option<String> {
        let doing = self.stand_doing();
        let opened = self.opened_position() || self.bench.recording.batch.is_some();
        let elsewhere = match doing {
            Some(StandDoing::Held) => opened || self.stand_asks(),
            Some(StandDoing::EStopped) => opened,
            _ => false,
        };
        if let Some(doing) = doing.filter(|_| !elsewhere) {
            match doing {
                StandDoing::EStopped => Some(e_stop::HELD_LINE.into()),
                StandDoing::Turning => Some(self.turning_line().into()),
                StandDoing::Held => Some(HELD_LINE.into()),
                StandDoing::NotKnown | StandDoing::NotConnected => None,
            }
        } else if let Position::Typed(t) = self.shown_position() {
            Some(t.angle_words())
        } else {
            None
        }
    }

    /// Stand `id`'s [`stand_turn::Motion`], kept for it by the app.
    pub(super) fn stand_motion(
        &mut self,
        id: &timegrapher_core::stand::pairing::StandId,
    ) -> std::sync::Arc<stand_turn::Motion> {
        std::sync::Arc::clone(self.stands.motions.entry(id.clone()).or_default())
    }

    /// What the station on show's stand is doing, for the card's line and
    /// the Stand pane alike, from its [`stand_turn::Motion`] (Vernon 360
    /// on #3290): turning the watch, for whatever asked; holding it where
    /// the card says, once Set Up has matched it and no turn since has
    /// failed, stopped part way or found it unplugged; else not known.
    /// None with no stand.
    pub(super) fn stand_doing(&self) -> Option<StandDoing> {
        let id = self.station().stand.as_ref()?;
        let motion = self.stands.motions.get(id);
        let found = self.found_stand(id);
        let set_up = found.is_some_and(|s| s.set_up);
        Some(if self.held_still() {
            StandDoing::EStopped
        } else if !self.stand_asks()
            && (self.bench.test.card_turn.is_some() || motion.is_some_and(|m| m.moving()))
        {
            // The card's turn until its end is taken in: the stand's own
            // thread ends the move a moment before that (#3511). Not while
            // the app asks whether the stand matches (#3459).
            StandDoing::Turning
        } else if found.is_none() && self.stands_known() {
            StandDoing::NotConnected
        } else if set_up && motion.is_some_and(|m| !m.lost()) {
            StandDoing::Held
        } else {
            StandDoing::NotKnown
        })
    }

    /// The line for [`StandDoing::Turning`]: whether the stand still turns,
    /// or is there and its turn waits only for the sound up to then.
    pub(super) fn turning_line(&self) -> &'static str {
        let id = self.station().stand.as_ref();
        match id.and_then(|id| self.stands.motions.get(id)) {
            Some(m) if m.unheard() => ARRIVED_LINE,
            _ => TURNING_LINE,
        }
    }

    /// The Current Position card, in `ui`'s rect inside its padding: the
    /// title row with its 6 | 10, the watch as it lies at the left with
    /// the name beside it (and the line under it, where there is one),
    /// and the picker across the foot. On a compact card, the picture
    /// smaller with nothing beside it, and the picker's menu alone,
    /// naming the position.
    pub(super) fn position_card(&mut self, ui: &mut egui::Ui, compact: bool) {
        self.bench.test.position_card_title = if compact {
            "Position"
        } else {
            "Current Position"
        };
        let rows = CardRows::of(ui.max_rect().expand(f32::from(theme::CARD_PADDING)));
        let settle = self.settle_note();
        let side = if compact {
            POSITION_PIC_COMPACT
        } else {
            POSITION_PIC
        };
        // Centred between the title row and the picker.
        let mid = (rows.title.bottom() + rows.controls.top()) / 2.0;
        let pic = egui::Rect::from_min_size(
            egui::pos2(rows.inner.left(), mid - side / 2.0),
            Vec2::splat(side),
        );
        // Nothing that names a position while nobody knows it (#3449):
        // the picker says so, or its name's place where the E-STOP's All
        // Clear has the picker's (Hugh 211).
        let doing = self.stand_doing();
        let not_known = self.names_no_position();
        let held = doing == Some(StandDoing::EStopped);
        let here = self.watch_at();
        let name = match not_known {
            true => held.then_some(Name::NotKnown),
            false => Some(Name::Of(here, self.position_names)),
        };
        if !not_known {
            self.position_picture(ui, (pic, here), &settle);
        }
        if compact {
            compact_caption(ui, rows.title, self.bench.test.position_card_title);
            if let Some(name) = name.filter(|n| !n.pictured()) {
                paint_name_compact(ui, &rows, pic, name);
            }
        } else {
            self.position_caption(ui, rows.title);
            if let Some(name) = name {
                paint_position_lines(ui, &rows, pic, name, self.position_sub_line().as_deref());
            }
        }
        // Held by the E-STOP, All Clear in its place; while the stand
        // turns, the E-STOP itself (#3285, Hugh 200's card B).
        match doing {
            Some(StandDoing::EStopped) => self.held_button(ui, rows.controls),
            Some(StandDoing::Turning) => self.stop_button(ui, rows.controls),
            _ => self.position_picker(ui, rows.controls, compact, &settle),
        }
    }

    /// [`settle_hint`] with the Settle field's own length: an opened
    /// take's, not the next one's (#4369).
    pub(super) fn settle_note(&self) -> String {
        settle_hint(self.settle_shown())
    }

    /// The watch as it lies, in `pic`, saying on hover where it is and
    /// how a change settles.
    fn position_picture(
        &self,
        ui: &mut egui::Ui,
        (pic, here): (egui::Rect, Position),
        settle: &str,
    ) {
        let pal = theme::pal(ui);
        // Typed angles have no such picture: the hover names them.
        if let Some(lying) = here.lying() {
            crate::icons::watch(ui.painter(), pic, lying, pal.positions, pal.text, pal.card);
        }
        let named = with_also(
            here.label_in(self.position_names).to_string(),
            here.also_in(self.position_names),
        );
        ui.interact(pic, ui.id().with("position picture"), egui::Sense::hover())
            .on_hover_text(if self.position_editable() {
                format!("{named}. {POSITION_HINT} {settle}")
            } else {
                format!("{named}: {} {settle}", self.position_lock_words())
            });
    }

    /// The card's caption in `rect`, with its 6 | 10 switch and help at
    /// the right.
    fn position_caption(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let mut ten = self.card_ten();
        let mut switched = false;
        let held = self.shown_position().is_half_hour();
        let six_hint = if held {
            "The six standard positions: held at 10 while a 45° stop is current"
        } else {
            "The six standard positions"
        };
        caption_row(ui, rect, self.bench.test.position_card_title, |ui| {
            // Laid right to left from the help, so given 10 first to read
            // 6 | 10.
            switched = theme::segmented_in_title(
                ui,
                &mut ten,
                &[
                    (true, "10", "The six and the four 45° stops"),
                    (false, "6", six_hint),
                ],
            );
        });
        // A 45° stop on show keeps the card at 10 until it is left.
        if switched && (ten || !held) {
            self.set_own_ten(ten);
            self.bench.test.cursor = None;
            self.note_settings();
        }
    }

    /// The red Stop Esc button in `rect`: the E-STOP, as Esc is.
    pub(super) fn stop_button(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        if red_button(ui, rect, STOP_BUTTON)
            .on_hover_text(STOP_HINT)
            .clicked()
        {
            self.stop_pressed();
        }
    }

    /// The picker's hover where the position can be set, `keys` stepping it.
    pub(super) fn picker_hover(&self, keys: &str, settle: &str) -> String {
        let turns = self.stand_turns_picks();
        if turns && self.names_no_position() {
            return position_not_known::PICKER_HOVER.to_string();
        }
        format!("{} {settle}", picker_hint(keys, turns))
    }

    /// The picker in `row`: ‹, the name with its menu of the six or ten,
    /// and ›; on a compact card the menu alone. While the cursor is out,
    /// it names the cursor's pick in the accent, outlined, with a bar
    /// filling over the wait, and flashes once the pick is close. Where
    /// the position can't be set, it only names it.
    fn position_picker(&mut self, ui: &mut egui::Ui, row: egui::Rect, compact: bool, settle: &str) {
        let pal = theme::pal(ui);
        let here = self.shown_position();
        let editable = self.position_editable();
        let now = ui.input(|i| i.time);
        let cursor = self.bench.test.cursor;
        let shown = cursor.map_or(here, |c| c.at);
        let names = self.position_names;
        let not_known = self.names_no_position();
        let (label, color) = match cursor {
            Some(_) => (shown.name_in(names), Some(pal.accent)),
            None if not_known => (position_not_known::PICKER, Some(pal.text_secondary)),
            None => (shown.name_in(names), None),
        };
        let text = match color {
            Some(c) => RichText::new(label).color(c),
            None => RichText::new(label),
        };
        let hint = if editable {
            self.picker_hover(cursor_keys(ui.ctx()), settle)
        } else {
            self.position_lock_words().to_string()
        };
        let (row, pad) = match compact {
            true => compact_box(ui, row, label),
            false => (row, ui.spacing().button_padding.x),
        };
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("position picker")
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        child.spacing_mut().interact_size.y = theme::CONTROL_H;
        child.spacing_mut().item_spacing.x = 4.0;
        let step = Vec2::splat(theme::CONTROL_H);
        let mut picked = None;
        let mut stepped = None;
        child.add_enabled_ui(editable, |ui| {
            if !compact
                && ui
                    .add_sized(step, egui::Button::new("‹"))
                    .on_hover_text(&hint)
                    .clicked()
            {
                stepped = Some(false);
            }
            let menu_w = if compact {
                ui.available_width()
            } else {
                ui.available_width() - step.x - 4.0
            };
            // A menu keeps the size it first opened at: one of its own for
            // six and for ten, or ten open cut to six (#3661).
            let mut combo = egui::ComboBox::from_id_salt(("position", self.card_ten())).truncate();
            if compact {
                let s = ui.spacing_mut();
                (s.icon_width, s.icon_spacing, s.button_padding.x) = (0.0, 0.0, pad);
                combo = combo.icon(|_, _, _, _| {});
            }
            let combo = combo
                .width(menu_w)
                // Tall enough for all ten: egui's default height hides the
                // 45° stops below a scroll (Walter, #1491).
                .height(f32::INFINITY)
                .selected_text(text);
            let menu = |ui: &mut egui::Ui| {
                combo.show_ui(ui, |ui| {
                    for &p in Position::offered(self.card_ten()) {
                        if ui
                            .selectable_label(p == here && !not_known, p.label_in(names))
                            .clicked()
                        {
                            picked = Some(p);
                        }
                    }
                })
            };
            // A longer name, of a whole-sphere test's, is cut to the room
            // the › leaves it: the card says it in full above.
            let room = Vec2::new(menu_w, theme::CONTROL_H);
            let combo = ui.allocate_ui(room, menu).inner.response;
            let combo = combo.on_hover_text(&hint);
            if let Some(c) = cursor {
                paint_cursor(ui.painter(), combo.rect, c, now, pal.accent);
            }
            if !compact
                && ui
                    .add_sized(step, egui::Button::new("›"))
                    .on_hover_text(&hint)
                    .clicked()
            {
                stepped = Some(true);
            }
        });
        if let Some(forward) = stepped {
            self.cursor_step(forward, now);
        }
        if let Some(p) = picked {
            self.bench.test.cursor = None;
            if p != here || not_known {
                self.pick_position(p);
            }
        }
    }
}

/// Least room each side of the red button's words: the rect is the
/// controls row's, so padding only takes room from the words (#3359).
const RED_PAD: f32 = 4.0;

/// The card's red button, Stop Esc or All Clear…, filling `rect`: one
/// line, cut rather than wrapped where a longer translation won't fit.
pub(super) fn red_button(ui: &mut egui::Ui, rect: egui::Rect, words: &str) -> egui::Response {
    let pal = theme::pal(ui);
    let button = egui::Button::new(RichText::new(words).color(Color32::WHITE))
        .wrap_mode(egui::TextWrapMode::Truncate)
        .fill(pal.bad)
        .corner_radius(theme::CONTROL_RADIUS);
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = RED_PAD;
        ui.put(rect, button)
    })
    .inner
}

/// The Current Position card's caption and its "?" in a title row.
/// The compact card's caption in `rect`, with its help at the right: no
/// 6 | 10 there, the pop-up offers what the full card's switch set.
fn compact_caption(ui: &mut egui::Ui, rect: egui::Rect, caption: &str) {
    caption_row(ui, rect, caption, |_| {});
}

/// A position card's caption in `rect`: its help at the right, then
/// `beside` (right to left), then the caption from the left. Gives what
/// it drew, which may run past `rect`.
fn caption_row(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    caption: &str,
    beside: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
    let pal = theme::pal(ui);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("position title")
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    theme::help(&mut child, caption, &help::POSITION);
    beside(&mut child);
    child.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(caption)
                    .font(theme::semibold(13.0))
                    .color(pal.text_secondary),
            )
            .truncate(),
        );
    });
    child.min_rect()
}

/// The cursor on the picker's menu `r`: an outline in `accent` and a thin
/// bar filling along its foot over the wait; from the flash, a light fill
/// and a thicker outline.
fn paint_cursor(painter: &egui::Painter, r: egui::Rect, c: Cursor, now_s: f64, accent: Color32) {
    let radius = egui::CornerRadius::same(theme::CONTROL_RADIUS);
    let flash = c.flashing(now_s);
    if flash {
        painter.rect_filled(r, radius, accent.gamma_multiply(0.15));
    }
    let width: f32 = if flash { 2.0 } else { 1.0 };
    painter.rect_stroke(
        r,
        radius,
        egui::Stroke::new(width, accent),
        egui::StrokeKind::Inside,
    );
    let mut bar = egui::Rect::from_min_max(
        egui::pos2(r.left() + 4.0, r.bottom() - 4.0),
        egui::pos2(r.right() - 4.0, r.bottom() - 2.0),
    );
    bar.set_width(bar.width() * c.filled(now_s));
    painter.rect_filled(bar, 1.0, accent);
}

/// What the card writes where it names the position.
#[derive(Clone, Copy)]
enum Name {
    /// This position, in these names.
    Of(Position, super::position::Names),
    /// None: the E-STOP holds the stand somewhere nobody knows.
    NotKnown,
}

impl Name {
    fn words(&self) -> &str {
        match self {
            Name::Of(here, names) => here.name_in(*names),
            Name::NotKnown => position_not_known::PICKER,
        }
    }

    fn typed(&self) -> bool {
        matches!(self, Name::Of(here, _) if here.is_typed())
    }

    /// Whether the watch's picture stands beside it: typed angles have
    /// none, nor has a position nobody knows.
    fn pictured(&self) -> bool {
        !self.typed() && !matches!(self, Name::NotKnown)
    }
}

/// On a compact card, a `name` with no picture in the picture `pic`'s
/// place, folding as it needs (Hugh 180). Nothing else is drawn beside a
/// picture: the picker names the position (Hugh 200 on #3290).
fn paint_name_compact(ui: &egui::Ui, rows: &CardRows, pic: egui::Rect, name: Name) {
    let pal = theme::pal(ui);
    let painter = ui.painter();
    let name = painter.layout(
        name.words().to_string(),
        theme::semibold(TYPED_NAME_PT),
        pal.text,
        rows.figure.right() - pic.left(),
    );
    let at = egui::pos2(pic.left(), pic.center().y - name.size().y / 2.0);
    painter.galley(at, name, pal.text);
}

/// The card's `name`, beside the picture `pic` where it has one, and
/// the `sub` line under it where there is one, centred between the title
/// and the picker: the card's, and each Position Names preview's in
/// Settings (#3240). Each folds onto another line where it is wider than
/// the room, never cut; typed angles' name at its own size (Hugh 180).
fn paint_position_lines(
    ui: &egui::Ui,
    rows: &CardRows,
    pic: egui::Rect,
    name: Name,
    sub: Option<&str>,
) {
    let pal = theme::pal(ui);
    // With no picture the name takes its room too.
    let x = if name.pictured() {
        pic.right() + theme::GAP
    } else {
        pic.left()
    };
    let fig = egui::Rect::from_x_y_ranges(
        x..=rows.inner.right(),
        rows.title.bottom()..=rows.controls.top(),
    );
    let pt = if name.typed() {
        TYPED_NAME_PT
    } else {
        POSITION_NAME_PT
    };
    let painter = ui.painter();
    let name = painter.layout(
        name.words().to_string(),
        theme::semibold(pt),
        pal.text,
        fig.width(),
    );
    let sub = sub.map(|s| {
        painter.layout(
            s.to_string(),
            egui::FontId::proportional(12.0),
            pal.text_secondary,
            fig.width(),
        )
    });
    let high = name.size().y + sub.as_ref().map_or(0.0, |s| s.size().y);
    let top = egui::pos2(fig.left(), (fig.center().y - high / 2.0).max(fig.top()));
    let name_h = name.size().y;
    painter.galley(top, name, pal.text);
    if let Some(sub) = sub {
        painter.galley(top + Vec2::new(0.0, name_h), sub, pal.text_secondary);
    }
}

/// The Current Position card in `card`, showing the watch crown up in
/// `names`, drawn as the card is (the picture, the name, the picker) but
/// not to be pressed: Settings' Position Names preview (Hugh 197 on
/// #3240).
pub(super) fn position_preview(ui: &egui::Ui, card: egui::Rect, names: super::position::Names) {
    let pal = theme::pal(ui);
    let painter = ui.painter();
    painter.rect_filled(card, egui::CornerRadius::same(theme::CARD_RADIUS), pal.card);
    let rows = CardRows::of(card);
    let here = Position::CrownUp;
    painter.text(
        rows.title.left_center(),
        egui::Align2::LEFT_CENTER,
        "Current Position",
        theme::semibold(13.0),
        pal.text_secondary,
    );
    let mid = (rows.title.bottom() + rows.controls.top()) / 2.0;
    let pic = egui::Rect::from_min_size(
        egui::pos2(rows.inner.left(), mid - POSITION_PIC / 2.0),
        Vec2::splat(POSITION_PIC),
    );
    if let Some(lying) = here.lying() {
        crate::icons::watch(painter, pic, lying, pal.positions, pal.text, pal.card);
    }
    paint_position_lines(ui, &rows, pic, Name::Of(here, names), None);
    let radius = egui::CornerRadius::same(theme::CONTROL_RADIUS);
    painter.rect_filled(rows.controls, radius, pal.control);
    let face = egui::FontId::proportional(13.0);
    painter.text(
        rows.controls.left_center() + Vec2::new(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "‹",
        face.clone(),
        pal.text,
    );
    // The menu's arrow painted, as egui's ComboBox paints it: the font
    // has no ▾ (Walter 254 on #3290).
    let name = painter.text(
        rows.controls.center(),
        egui::Align2::CENTER_CENTER,
        here.name_in(names),
        face.clone(),
        pal.text,
    );
    let side = face.size / 2.0;
    let at = egui::pos2(name.right() + side, name.center().y);
    painter.add(egui::Shape::convex_polygon(
        vec![
            at + Vec2::new(-side / 2.0, -side / 4.0),
            at + Vec2::new(side / 2.0, -side / 4.0),
            at + Vec2::new(0.0, side / 4.0),
        ],
        pal.text,
        egui::Stroke::NONE,
    ));
    painter.text(
        rows.controls.right_center() - Vec2::new(8.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        "›",
        face,
        pal.text,
    );
}

/// A hover's text with a position's other names after it, where it has
/// any (#1994).
fn with_also(text: String, also: &str) -> String {
    if also.is_empty() {
        text
    } else {
        format!("{text}. {also}")
    }
}

/// The Current Position card's Settle line, the length as the Settle
/// field writes it (core `figure_text::duration_text`, #2128).
pub(super) fn settle_hint(settle_s: f64) -> String {
    format!(
        "Each change of position settles for {} (Settle, on the Positions Test pane), \
         and those seconds are left out of the readings.",
        timegrapher_core::figure_text::duration_text(settle_s)
    )
}
