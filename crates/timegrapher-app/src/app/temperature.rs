//! The temperature typed in for a take, on the Listen card (#739): typed,
//! changed or cleared in the card's field, or in the Wind menu where the
//! card has no room for one, and saved with the take. It is one take's:
//! the next goes back to Not Given.

use super::*;
use timegrapher_core::temperature::{self, Given, Temperature};

/// The temperature the card keeps.
#[derive(Default)]
pub(super) struct Temp {
    /// The one typed in for the take begun, else for the next one, °C.
    typed: Option<f64>,
    /// A take has begun with it: the next one starts with none.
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
/// (`this`), else for the next one.
fn hint(this: bool) -> String {
    let of = if this { "this" } else { "the next" };
    format!("Click to type one in, saved with {of} take. No reading is changed by it.")
}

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
            t.typed = None;
        }
    }

    /// No take: nothing typed.
    pub(super) fn take_temperature_goes(&mut self) {
        self.bench.take.temperature = Temp::default();
    }

    /// The temperature typed in for the session's take, as its recorder
    /// keeps it ([`Recorder::set_typed_temperature_c`]).
    pub(super) fn typed_temperature_c(&self) -> Option<f64> {
        self.bench.take.temperature.typed
    }

    /// The temperature of the take on show, or of the session's, or the
    /// one typed for the next.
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
            None => Given::one(t.typed.and_then(Temperature::typed)),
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
        self.bench.take.temperature.typed = c;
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
    /// is typed; wider for a take whose positions' figures differ.
    pub(super) fn temperature_w(&self, ui: &egui::Ui) -> f32 {
        let widest = Temperature::typed(*temperature::TYPED_RANGE_C.start());
        [widest, self.temperature()]
            .map(|t| listen_card::combo_w(ui, &temperature::field_words(t)))
            .into_iter()
            .fold(0.0, f32::max)
    }

    /// The Listen card's field, at the right end of `top`.
    pub(super) fn temperature_field(&mut self, ui: &mut egui::Ui, top: egui::Rect) {
        let pal = theme::pal(ui);
        let given = self.temperature();
        let words = temperature::field_words(given);
        let hover = temperature::hover_words(given);
        let hint = hint(self.bench.take.temperature.of_take || self.take_on_show().is_some());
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
            let menu = egui::ComboBox::from_id_salt("card temperature")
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
        self.temperature().map_or_else(String::new, |t| {
            format!("\n\n{}.", temperature::hover_words(Some(t)))
        })
    }

    /// Typed [ ] °C and Not Given, ticked with none; the one picked, set.
    fn temperature_menu(&mut self, ui: &mut egui::Ui) {
        let given = self.temperature();
        let mut edit = (self.bench.take.temperature.edit.take())
            // One figure to change; a range can't be typed.
            .or_else(|| given.filter(|t| t.low_c == t.high_c).map(|t| t.figures()))
            .unwrap_or_default();
        let mut picked = None;
        ui.horizontal(|ui| {
            let typed = fields::parse_number(&edit).map(temperature::typed_c);
            let why = match &typed {
                Some(Err(e)) => e.clone(),
                _ => "Type a temperature first".to_string(),
            };
            let typed = typed.and_then(Result::ok);
            if ui
                .add_enabled(typed.is_some(), egui::Button::new("Typed").frame(false))
                .on_disabled_hover_text(why)
                .clicked()
            {
                picked = typed.map(Some);
            }
            let field = ui.add(egui::TextEdit::singleline(&mut edit).desired_width(36.0));
            if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                picked = typed.map(Some);
            }
            ui.label("°C");
        });
        if ui.selectable_label(given.is_none(), "Not Given").clicked() {
            picked = Some(None);
        }
        match picked {
            Some(c) => {
                ui.close();
                self.set_temperature(c);
            }
            None => self.bench.take.temperature.edit = Some(edit),
        }
    }
}

#[cfg(test)]
#[path = "../app_temperature_tests.rs"]
mod tests;
