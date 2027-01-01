//! The temperature on the Listen card (#739): the USB sensor's, live, and
//! logged with each take, or one typed in for a take, in the card's field,
//! or in the Wind menu where the card has no room for one. What is picked
//! is one take's: the next goes back to the sensor.

use super::*;
use std::borrow::Cow;
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::temperature::log::Log;
use timegrapher_core::temperature::sensor::{Now, Sensor, Status};
use timegrapher_core::temperature::{self, Given, Source, Temperature};

/// The temperature sensor of this computer, every station's.
#[derive(Default)]
pub(super) struct Probe {
    pub(super) sensor: Sensor,
    /// How it was when the status bar last had its say of it.
    seen: Status,
    /// Why it isn't remembered, once said.
    not_kept: Option<String>,
    /// The fault the status bar was given, until it is past.
    said: Option<&'static str>,
}

/// Where a take's temperature comes from.
#[derive(Clone, Copy, Default, PartialEq)]
enum Choice {
    /// The sensor, where there is one.
    #[default]
    Sensor,
    /// Typed in, °C.
    Typed(f64),
    NotGiven,
}

/// The temperature the card keeps.
#[derive(Default)]
pub(super) struct Temp {
    /// The one picked for the take begun, else for the next one.
    choice: Choice,
    /// A take has begun with it: the next one starts with the sensor's.
    of_take: bool,
    /// The take on show, the temperature it was given, and whether it can
    /// be given one ([`temperature::can_keep`]), read once for it.
    shown: Option<(PathBuf, Given, bool)>,
    /// The figure being typed in, while its menu is open.
    pub(super) edit: Option<String>,
}

/// Why a take on show here is refused one: another station's session
/// writes it.
const HELD: &str = "This take is on the Bench, and its next save there would overwrite the \
     change. Set its temperature there, on the Listen card.";

/// What the field is for, on its hover, for the take begun or on show
/// (`this`), else for the next one: `logged` where it is the sensor's, and
/// `settled` where the take already has a log.
fn hint(this: bool, logged: bool, settled: bool) -> String {
    let of = if this { "this" } else { "the next" };
    let does = match (logged, settled) {
        (false, _) => format!("Click to type one in, saved with {of} take."),
        (true, false) => format!("Logged with {of} take. Click to type one in instead."),
        (true, true) => format!("Logged with {of} take."),
    };
    format!("{does} No reading is changed by it.")
}

/// Under Find a Sensor…: what it does.
const FIND_HINT: &str =
    "Look for a USB temperature sensor on this computer's USB serial ports, except \
     those its stands use. The one found is used from then on, by every station.";

/// The heading over the choices in the Wind menu.
const HEADING: &str = "Temperature";

/// The folder of the take opened from `path`.
fn folder(path: &Path) -> PathBuf {
    compare_take::folder_of(path).unwrap_or_else(|| path.to_path_buf())
}

impl TimegrapherApp {
    /// A take begins: with what was typed before it, unless that was the
    /// take before's.
    pub(super) fn take_gets_temperature(&mut self) {
        let t = &mut self.bench.take.temperature;
        if std::mem::replace(&mut t.of_take, true) {
            t.choice = Choice::Sensor;
        }
    }

    /// No take: nothing picked.
    pub(super) fn take_temperature_goes(&mut self) {
        self.bench.take.temperature = Temp::default();
    }

    /// The temperature typed in for the session's take, as its recorder
    /// keeps it ([`Recorder::set_typed_temperature_c`]).
    pub(super) fn typed_temperature_c(&self) -> Option<f64> {
        match self.bench.take.temperature.choice {
            Choice::Typed(c) => Some(c),
            _ => None,
        }
    }

    /// The sensor the session's take logs, none where another is picked
    /// for it ([`Recorder::log_temperature`]).
    pub(super) fn temperature_sensor(&self) -> Option<Sensor> {
        let picked = self.bench.take.temperature.choice == Choice::Sensor;
        picked.then(|| self.probe.sensor.clone())
    }

    /// The temperature of the take on show, or of the session's so far, or
    /// the one typed for the next.
    pub(super) fn temperature(&self) -> Option<Temperature> {
        self.temperature_given().over
    }

    /// [`Self::temperature`], with each position's own.
    pub(super) fn temperature_given(&self) -> Given {
        let t = &self.bench.take.temperature;
        match self.take_on_show() {
            Some(take) => match &t.shown {
                Some((of, given, _)) if *of == take => given.clone(),
                _ => Given::of_take(&folder(&take)),
            },
            None => {
                let typed = self.typed_temperature_c().and_then(Temperature::typed);
                let log = self.bench.session.recorder.as_ref();
                match log.map(|r| r.temperature_log()) {
                    Some(log) if !log.is_empty() => {
                        let ranges = self.bench.session.take_ranges().into_iter();
                        let of =
                            |(from, to, p): session::Range| (from, to, CorePosition::parse(&p));
                        Given::recorded(log, typed, ranges.map(of))
                    }
                    _ => Given::one(typed),
                }
            }
        }
    }

    /// The temperature logged over the take on show, or the session's so
    /// far, on the clock its panes are on: an opened take's sound, else the
    /// session's time, pauses and all.
    pub(super) fn temperature_log(&self) -> Cow<'_, Log> {
        if self.take_on_show().is_some() {
            return Cow::Borrowed(&self.bench.take.take_temperature);
        }
        let session = &self.bench.session;
        let log = (session.recorder.as_ref()).map(|r| r.temperature_log());
        Cow::Owned(log.map_or_else(Log::default, |log| {
            log.on_clock(|s| session.elapsed_of(s).unwrap_or(s))
        }))
    }

    /// Whether [`Self::temperature_log`] has anything, asked on every frame.
    pub(super) fn has_temperature_log(&self) -> bool {
        match self.take_on_show() {
            Some(_) => !self.bench.take.take_temperature.is_empty(),
            None => (self.bench.session.recorder.as_ref())
                .is_some_and(|r| !r.temperature_log().is_empty()),
        }
    }

    /// The sensor as it is now, where the field shows its live figure:
    /// before a take and while one is heard. A take stopped or opened
    /// shows its own.
    fn temperature_live(&self) -> Option<Now> {
        let ended = self.take_on_show().is_some()
            || matches!(
                self.bench.session.state(),
                session::State::Paused { .. } | session::State::ReplayStopped
            );
        if ended || self.bench.take.temperature.choice != Choice::Sensor {
            return None;
        }
        Some(self.probe.sensor.now()).filter(Now::found)
    }

    /// The temperature the field shows, and its hover's words.
    fn temperature_field_shows(&self) -> (Option<Temperature>, String) {
        let live = self.temperature_live();
        let given = match &live {
            Some(now) => now.temperature(),
            None => self.temperature(),
        };
        let why = live.as_ref().and_then(Now::why_none);
        let words = why.map_or_else(|| temperature::hover_words(given), str::to_string);
        (given, words)
    }

    /// Read the sensor found before from now on; none is looked for.
    pub fn start_sensor(&self, ctx: &egui::Context) {
        self.probe.sensor.start(repaints(ctx));
    }

    /// The status bar's word of the sensor, once as it changes: that it
    /// went or can't be opened, until that is past. An error showing stays,
    /// and this is said after it.
    pub(super) fn sensor_faults(&mut self) {
        let now = self.probe.sensor.now();
        let probe = &mut self.probe;
        if now.status == probe.seen && now.not_kept == probe.not_kept {
            return;
        }
        let said = probe.said;
        let ours = |m: &(String, bool)| Some(&*m.0) == said;
        if self.message.as_ref().is_some_and(|m| m.1 && !ours(m)) {
            return;
        }
        if self.message.as_ref().is_some_and(ours) {
            self.message = None;
        }
        probe.said = now.fault_since(std::mem::replace(&mut probe.seen, now.status));
        let not_kept = (now.not_kept != probe.not_kept).then(|| now.not_kept.clone());
        probe.not_kept.clone_from(&now.not_kept);
        let words = probe.said.map(str::to_string).or(not_kept.flatten());
        if let Some(words) = words {
            applog::warn(&words);
            // No tab's own: every station has the one sensor.
            self.message = Some((words, false));
            self.message_from = None;
        }
    }

    /// Read the take on show's, once for it, before a frame asks for it.
    pub(super) fn read_temperature(&mut self) {
        let take = self.take_on_show();
        let t = &self.bench.take.temperature;
        if t.shown.as_ref().map(|(of, ..)| of) != take.as_ref() {
            self.bench.take.temperature.shown = take.map(|take| {
                let keeps = temperature::can_keep(&folder(&take));
                (take, self.temperature_given(), keeps)
            });
        }
    }

    /// Set the temperature typed in, or none: into the file of a take
    /// opened; else kept for the session's take, and written into the
    /// copy it is saved in, if any.
    pub(super) fn set_temperature(&mut self, c: Option<f64>) {
        if let Some(take) = self.take_on_show() {
            let refused = self.take_fact_refused(&take, HELD);
            return match refused {
                Some(why) => self.error(why),
                None => self.write_temperature(&folder(&take), c),
            };
        }
        self.pick_temperature(c.map_or(Choice::NotGiven, Choice::Typed));
    }

    /// The session's take, or the next, has its temperature from `choice`
    /// on.
    fn pick_temperature(&mut self, choice: Choice) {
        self.bench.take.temperature.choice = choice;
        self.note_settings();
        self.resave_temperature();
    }

    /// The session's take, saved already: its copy given the temperature
    /// as its next save would write it. Once a save being written is done,
    /// which would write it as it was.
    fn resave_temperature(&mut self) {
        if self.bench.session.saved_to().is_none() || self.behind_save(Self::resave_temperature) {
            return;
        }
        if let Some(take) = self.bench.session.saved_to().map(Path::to_path_buf) {
            self.write_temperature(&take, self.typed_temperature_c());
        }
    }

    /// The temperature of the take in `take` written through core, and read
    /// again on every tab.
    fn write_temperature(&mut self, take: &Path, c: Option<f64>) {
        if self.moving_refuses(take) {
            return;
        }
        if let Err(e) = temperature::set_typed(take, c) {
            self.error(format!("Couldn't set the take's temperature: {e}."));
        }
        self.any_bench(|a| {
            a.bench.take.temperature.shown = None;
            None::<()>
        });
        self.scan_library();
    }

    /// Why the take on show can't be given one: it has no file to keep it
    /// in.
    fn temperature_not_kept(&self) -> Option<&'static str> {
        let take = self.take_on_show()?;
        let keeps = match &self.bench.take.temperature.shown {
            Some((of, _, keeps)) if *of == take => *keeps,
            _ => temperature::can_keep(&folder(&take)),
        };
        (!keeps).then_some(temperature::NOT_KEPT)
    }

    /// The width the Listen card's field takes at its widest, in `ui`'s
    /// style, so that it stays or goes for a card's width alone, whatever
    /// is typed or logged; wider for a take typed two that differ.
    pub(super) fn temperature_w(&self, ui: &egui::Ui) -> f32 {
        let widest = Temperature::typed(*temperature::TYPED_RANGE_C.start());
        [widest, Some(temperature::A_LOGGED_ONE), self.temperature()]
            .map(|t| listen_card::combo_w(ui, &temperature::field_words(t)))
            .into_iter()
            .fold(0.0, f32::max)
    }

    /// The Listen card's field, at the right end of `top`.
    pub(super) fn temperature_field(&mut self, ui: &mut egui::Ui, top: egui::Rect) {
        let pal = theme::pal(ui);
        let (given, hover) = self.temperature_field_shows();
        let words = temperature::field_words(given);
        // A menu for each set of rows, as egui keeps one's height: it closes
        // on the sensor found, whose row is new.
        let rows = self.temperature_first_row().is_some();
        let settled = self.temperature_logged().is_some();
        let hint = hint(
            self.bench.take.temperature.of_take || self.take_on_show().is_some(),
            settled || self.temperature_live().is_some(),
            settled,
        );
        let not_kept = self.temperature_not_kept();
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("temperature field")
                .max_rect(top)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        row.spacing_mut().interact_size.y = theme::CONTROL_H;
        let colour = match given {
            Some(_) => pal.text,
            None => pal.text_secondary,
        };
        row.add_enabled_ui(not_kept.is_none(), |ui| {
            let menu = egui::ComboBox::from_id_salt(("card temperature", rows))
                .width(listen_card::combo_w(ui, &words))
                .selected_text(RichText::new(words).color(colour))
                // Open while a figure is typed: a pick closes it.
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| self.temperature_menu(ui));
            if menu.inner.is_none() {
                self.bench.take.temperature.edit = None;
            }
            menu.response
        })
        .inner
        .on_hover_text(format!("{hover}. {hint}"))
        .on_disabled_hover_text(format!("{hover}. {}.", not_kept.unwrap_or_default()));
    }

    /// The choices at the end of the Wind menu, where the card has no room
    /// for the field.
    pub(super) fn temperature_in_wind(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        let grey = theme::pal(ui).text_secondary;
        ui.label(RichText::new(HEADING).small().color(grey));
        let not_kept = self.temperature_not_kept();
        ui.add_enabled_ui(not_kept.is_none(), |ui| self.temperature_menu(ui))
            .response
            .on_disabled_hover_text(format!("{}.", not_kept.unwrap_or_default()));
    }

    /// What the Wind box's hover adds where the choices are in its menu:
    /// the temperature given, if any.
    pub(super) fn temperature_hover(&self) -> String {
        let (given, words) = self.temperature_field_shows();
        match given.is_some() || self.temperature_live().is_some() {
            true => format!("\n\n{words}."),
            false => String::new(),
        }
    }

    /// The temperature logged with the take on show or the session's.
    fn temperature_logged(&self) -> Option<Temperature> {
        self.temperature().filter(|t| t.source == Source::Logged)
    }

    /// The sensor's row, or the take's log's, ticked where the temperature
    /// is that one's; Typed [ ] °C; Not Given, ticked with none; and Find a
    /// Sensor…. The one picked, set.
    fn temperature_menu(&mut self, ui: &mut egui::Ui) {
        let picks_sensor = self.sensor_row(ui);
        // Nothing typed is shown beside a log, so none is taken for a take
        // that has one.
        let logged = self.temperature_logged().is_some();
        let typed = ui.add_enabled_ui(!logged, |ui| self.typed_rows(ui));
        if logged {
            (typed.response).on_disabled_hover_text(format!("{}.", temperature::LOGGED));
        }
        let picked = typed.inner;
        ui.separator();
        self.find_sensor_row(ui);
        if picks_sensor || picked.is_some() {
            ui.close();
        }
        if picks_sensor {
            self.pick_temperature(Choice::Sensor);
        } else if let Some(c) = picked {
            self.set_temperature(c);
        }
    }

    /// The menu's first row, where the take has a log or this computer a
    /// sensor: its words, whether it is ticked, and its hover.
    pub(super) fn temperature_first_row(&self) -> Option<(String, bool, Option<&'static str>)> {
        let logged = self.temperature_logged();
        if let Some(t) = logged.filter(|_| self.temperature_live().is_none()) {
            return Some((temperature::logged_row(&t), true, None));
        }
        let now = self.probe.sensor.now();
        let row = now.row().filter(|_| self.take_on_show().is_none())?;
        let on = self.bench.take.temperature.choice == Choice::Sensor;
        Some((row, on, now.why_none()))
    }

    /// [`Self::temperature_first_row`] drawn; whether the sensor is picked.
    fn sensor_row(&self, ui: &mut egui::Ui) -> bool {
        let Some((words, on, why)) = self.temperature_first_row() else {
            return false;
        };
        let row = ui.selectable_label(on, words);
        let row = match why {
            Some(why) => row.on_hover_text(format!("{why}.")),
            None => row,
        };
        row.clicked() && !on
    }

    /// Find a Sensor…, or how the look for one goes: all in the one row, as
    /// an open menu gets no taller.
    fn find_sensor_row(&mut self, ui: &mut egui::Ui) {
        let now = self.probe.sensor.now();
        let refused = match now.looking {
            true => None,
            false => self.look_refused(),
        };
        let words = match (now.looking, now.none_found) {
            (true, _) => "Looking…",
            (false, true) => "No sensor found. Look Again",
            (false, false) => "Find a Sensor…",
        };
        let words = egui::Button::new(words).frame_when_inactive(false);
        let mut find = ui
            .add_enabled(!now.looking && refused.is_none(), words)
            .on_hover_text(FIND_HINT);
        // Greyed whole, the menu has one hover of its own.
        if ui.is_enabled() {
            find = find.on_disabled_hover_text(refused.unwrap_or_else(|| FIND_HINT.into()));
        }
        if find.clicked() {
            self.find_sensor(ui.ctx());
        }
    }

    /// Look for a sensor on the ports that aren't a station's stand's; the
    /// one found is this take's, unless one is typed in for it.
    fn find_sensor(&mut self, ctx: &egui::Context) {
        if self.bench.take.temperature.choice == Choice::NotGiven {
            self.pick_temperature(Choice::Sensor);
        }
        // Said again where it is still so.
        self.probe.seen = Status::NotFound;
        let stands = self.stations.iter().filter_map(|s| s.stand.clone());
        self.probe.sensor.look(stands.collect(), repaints(ctx));
    }

    /// Typed [ ] °C and Not Given; the one picked.
    fn typed_rows(&mut self, ui: &mut egui::Ui) -> Option<Option<f64>> {
        let given = self.temperature();
        let mut edit = (self.bench.take.temperature.edit.take())
            // One figure to change; a range can't be typed.
            .or_else(|| {
                let one = |t: &Temperature| t.source == Source::Typed && t.low_c == t.high_c;
                given.filter(one).map(|t| t.figures())
            })
            .unwrap_or_default();
        let mut picked = None;
        ui.horizontal(|ui| {
            let typed = fields::parse_number(&edit).map(temperature::typed_c);
            let why = match &typed {
                Some(Err(e)) => e.clone(),
                _ => "Type a temperature first".to_string(),
            };
            let typed = typed.and_then(Result::ok);
            let words = egui::Button::new("Typed").frame_when_inactive(false);
            let mut row = ui.add_enabled(typed.is_some(), words);
            // Greyed whole, the rows have one hover of their own.
            if ui.is_enabled() {
                row = row.on_disabled_hover_text(why);
            }
            if row.clicked() {
                picked = typed.map(Some);
            }
            let field = ui.add(egui::TextEdit::singleline(&mut edit).desired_width(36.0));
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                picked = typed.map(Some);
            }
            ui.label("°C");
        });
        let sensors = self.take_on_show().is_none()
            && self.bench.take.temperature.choice == Choice::Sensor
            && self.probe.sensor.now().found();
        if (ui.selectable_label(given.is_none() && !sensors, "Not Given")).clicked() {
            picked = Some(None);
        }
        if picked.is_none() {
            self.bench.take.temperature.edit = Some(edit);
        }
        picked
    }
}

/// Draw the window again as the sensor's figure changes.
fn repaints(ctx: &egui::Context) -> temperature::sensor::Changed {
    let ctx = ctx.clone();
    Box::new(move || ctx.request_repaint())
}

#[cfg(test)]
#[path = "../app_temperature_tests.rs"]
mod tests;
