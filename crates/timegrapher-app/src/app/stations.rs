//! Settings › Stations (#1862 PR 5, rebuilt per #3030): a station is one
//! microphone and the watch on it, with a name of its own. Each station's
//! microphone, its name and whether it has been set up are the station's;
//! the clocks kept, Automatic Gain and Reduce USB Whine stay kept by input,
//! so they follow the microphone to whichever station has it. The bench
//! listens for one station; the others are kept for their own benches
//! (#1862 PR 6 on).

use super::settings_pane::{WHINE_HINT, WHINE_WORDS};
use super::*;
use crate::settings::Tape;

impl TimegrapherApp {
    /// The station the bench listens for.
    pub(super) fn station(&self) -> &Station {
        &self.stations[self.bench.station]
    }

    /// The station the bench listens for, to change.
    pub(super) fn station_mut(&mut self) -> &mut Station {
        let i = self.bench.station;
        &mut self.stations[i]
    }

    /// Station `i`'s microphone: for a station a bench listens for, the
    /// one picked on that bench.
    pub(super) fn station_mic(&self, i: usize) -> Option<&str> {
        self.mic_of_station(i)
    }

    /// The stations as the settings keep them, each a bench listens for
    /// with the microphone picked on it and its bench's panes (#1862,
    /// M7). The first station's panes are never in it: they are kept in
    /// the keys builds before per-bench layouts read ([`Self::first_panes`]).
    /// A microphone is written by where it is plugged in
    /// ([`capture::kept_id`]), unless it is still the one the settings
    /// kept and nothing has said it surely is (#3220): then as it was.
    pub(super) fn stations_kept(&self) -> Vec<Station> {
        let mut kept = self.stations.clone();
        for (i, s) in kept.iter_mut().enumerate() {
            s.mic = self.station_mic(i).map(|m| {
                match self.stands.pairing.read_mics.iter().any(|r| r == m) {
                    true => m.to_string(),
                    false => capture::kept_id(m),
                }
            });
            if let Some(b) = self.bench_of_station(i) {
                s.panes = Some(b.panes_view.kept());
            }
        }
        kept[0].panes = None;
        kept
    }

    /// The first station's bench's panes as the settings keep them; while
    /// it has no bench, as its bench had them when its tab closed (#1862,
    /// M8), else the bench on show's.
    pub(super) fn first_panes(&self) -> PaneSettings {
        match (self.bench_of_station(0), &self.stations[0].panes) {
            (Some(b), _) => b.panes_view.kept(),
            (None, Some(kept)) => kept.clone(),
            (None, None) => self.bench.panes_view.kept(),
        }
    }

    /// The first station, written in the keys builds before Stations
    /// read, and the stations to write beside them: none while there is
    /// one station called by its number and with no stand, which those
    /// keys hold whole, in the first colour and on a stand (#3225).
    pub(super) fn stations_written(&self) -> (Station, Vec<Station>) {
        let kept = self.stations_kept();
        let first = kept[0].clone();
        let plain = |s: &Station| {
            s.name == Station::default().name
                && s.stand.is_none()
                && s.colour.is_none_or(|c| c == Tape::ALL[0])
                && !s.cradle
        };
        match kept.as_slice() {
            [only] if plain(only) => (first, Vec::new()),
            _ => (first, kept),
        }
    }

    /// Put back the stations `kept`, and how the microphone was heard
    /// (#2236). For settings kept before Stations (none), the first is
    /// made from the microphone and its set-up as they kept them,
    /// `legacy`. The bench listens for the first.
    pub(super) fn restore_stations(
        &mut self,
        kept: Vec<Station>,
        (mic, mic_set_up, setup_declined): (Option<String>, bool, bool),
        hearing: HearingSettings,
    ) {
        self.stations = match kept.is_empty() {
            true => vec![Station {
                mic,
                mic_set_up,
                setup_declined,
                ..Station::default()
            }],
            false => kept,
        };
        self.stands.pairing.read_mics = (self.stations.iter())
            .filter_map(|s| s.mic.clone())
            .collect();
        // Kept before colours (#3225): each takes the next, in order.
        for i in 0..self.stations.len() {
            if self.stations[i].colour.is_none() {
                self.stations[i].colour = Some(Tape::next(&self.stations));
            }
        }
        self.bench.station = 0;
        self.restore_microphone(self.stations[0].mic.clone(), hearing);
    }

    /// Station `i`'s name as shown: "Station 2" while it is left empty.
    pub(super) fn station_title(&self, i: usize) -> String {
        match self.stations[i].name.trim() {
            "" => Station::named(i + 1).name,
            name => name.to_string(),
        }
    }

    /// Station `i`'s icon (#3225): the stand with servos once a stand is
    /// paired, else its Kind.
    pub(super) fn station_icon(&self, i: usize) -> theme::Icon {
        let s = &self.stations[i];
        match (s.stand.is_some(), s.cradle) {
            (true, _) => theme::Icon::ServoStand,
            (false, true) => theme::Icon::Cradle,
            (false, false) => theme::Icon::MicStand,
        }
    }

    /// Station `i`'s colour as drawn (#3225).
    pub(super) fn station_colour(&self, ui: &egui::Ui, i: usize) -> Color32 {
        tape(ui, self.stations[i].colour.unwrap_or(Tape::ALL[0]))
    }

    /// Station `i`'s title line in Settings: its icon in its colour,
    /// then its name (#3225).
    fn station_title_line(&self, ui: &mut egui::Ui, i: usize) {
        let mark = (self.station_icon(i), self.station_colour(ui, i));
        theme::group_title(ui, &self.station_title(i), Some(mark), None);
    }

    /// Station `i`'s eight colour swatches (#3225), in tape order.
    fn station_swatches(&mut self, ui: &mut egui::Ui, i: usize) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SWATCH_GAP;
            for t in Tape::ALL {
                if swatch(ui, t, self.stations[i].colour == Some(t)).clicked() {
                    self.stations[i].colour = Some(t);
                }
            }
        });
    }

    /// Station `i`'s Kind menu while no servo stand is paired: a paired
    /// one is drawn as one (#3225).
    fn station_kind_row(&mut self, g: &mut theme::Group<'_>, i: usize) {
        if self.stations[i].stand.is_some() {
            return;
        }
        g.row("Kind", theme::Caption::None, KIND_HINT, |ui| {
            let w = kind_w(ui);
            let cradle = &mut self.stations[i].cradle;
            egui::ComboBox::from_id_salt(("station kind", i))
                .selected_text(KINDS[usize::from(*cradle)])
                .width(w)
                .show_ui(ui, |ui| {
                    for (k, words) in KINDS.iter().enumerate() {
                        if theme::menu_item(ui, usize::from(*cradle) == k, *words).clicked() {
                            *cradle = k == 1;
                        }
                    }
                })
                .response
                .on_hover_text(KIND_HINT)
        });
    }

    /// The station, other than `except`, whose microphone is `id`: its
    /// name as shown. One microphone serves one station.
    pub(super) fn mic_held_by(&self, id: &str, except: usize) -> Option<String> {
        (0..self.stations.len())
            .find(|&j| j != except && self.station_mic(j) == Some(id))
            .map(|j| self.station_title(j))
    }

    /// The bench's microphone, as its menu names it.
    pub(super) fn picked_label(&self) -> String {
        self.mic_label(self.bench.station)
    }

    /// How station `station`'s menu names its microphone, one rule for
    /// every station: as the menu offers it; a microphone listed only
    /// under Show Every Input by its name and id; before the inputs are
    /// listed, the one kept by its ALSA name where its id is one (Core
    /// Audio's and WASAPI's are not). Listed and gone, the bench's asks
    /// for another ("Choose a Microphone"), as Rescan moves it; another
    /// station keeps its choice, "(not connected)" (Walter 180). None:
    /// the bench listens to the System Default.
    pub(super) fn mic_label(&self, station: usize) -> String {
        let bench = Some(station) == self.shown_station();
        let rec = &self.bench.recording;
        let listed = rec.devices_listed;
        let Some(id) = self.station_mic(station) else {
            return match bench && !listed {
                true => "System Default".to_string(),
                false => CHOOSE_MIC.to_string(),
            };
        };
        if let Some(c) = self.input_choices().into_iter().find(|c| c.id == id) {
            return c.label;
        }
        if let Some(d) = rec.devices.iter().find(|d| d.id == id) {
            return format!("{} ({})", d.name, d.id);
        }
        let name = match (id.strip_prefix("alsa:"), bench) {
            (Some(name), _) => name,
            (None, true) => "The Microphone Used Last",
            (None, false) => "The Microphone Kept",
        };
        match (listed, bench) {
            (false, _) => name.to_string(),
            (true, true) => CHOOSE_MIC.to_string(),
            (true, false) => format!("{name} (not connected)"),
        }
    }

    /// The first microphone listed that no station but `station` has.
    pub(super) fn first_free_mic(&self, station: usize) -> Option<String> {
        capture::choices(&self.bench.recording.devices)
            .into_iter()
            .map(|c| c.id)
            .find(|id| self.mic_held_by(id, station).is_none())
    }

    /// Add Station: a new station named "Station N" by the first number
    /// no station is shown as, on the first microphone listed that no station
    /// has, none when every one is taken or none are listed yet.
    pub(super) fn add_station(&mut self) {
        let new = self.stations.len();
        let mic = self.first_free_mic(new);
        self.add_station_on(mic);
    }

    /// A new station, as [`Self::add_station`] names and colours it, on
    /// microphone `mic`: its place.
    pub(super) fn add_station_on(&mut self, mic: Option<String>) -> usize {
        let titles: Vec<String> = (0..self.stations.len())
            .map(|j| self.station_title(j))
            .collect();
        let new = self.stations.len();
        self.stations.push(Station {
            mic,
            ..next_station(&titles, &self.stations)
        });
        applog::info(&format!("station added: {}", self.station_title(new)));
        new
    }

    /// Remove station `i`, unless a bench listens for it or it is the
    /// only one.
    pub(super) fn remove_station(&mut self, i: usize) {
        // Find keeps the stations it listens on by their place (Walter 218).
        if self.station_has_bench(i) || self.stations.len() < 2 || self.stands.find.running() {
            return;
        }
        applog::info(&format!("station removed: {}", self.station_title(i)));
        self.stations.remove(i);
        self.station_removed(i);
    }

    /// The bench's microphone menu ([`Self::station_menu`]).
    pub(super) fn device_menu(&mut self, ui: &mut egui::Ui, w: f32, middle: bool) {
        self.station_menu(ui, w, middle, self.bench.station);
    }

    /// Station `station`'s microphone menu with Rescan after it, `w` wide;
    /// a name too long for it cut in the middle where `middle`, else at
    /// its end. A microphone another station has is greyed, with which.
    pub(super) fn station_menu(&mut self, ui: &mut egui::Ui, w: f32, middle: bool, station: usize) {
        let choices = self.input_choices();
        let listed = self.bench.recording.devices_listed;
        let bench = Some(station) == self.shown_station();
        let sel = self.mic_label(station);
        let held: Vec<Option<String>> = (choices.iter())
            .map(|c| self.mic_held_by(&c.id, station))
            .collect();
        let before = self.station_mic(station).map(str::to_string);
        let mut pick = before.clone();
        let salt = match bench {
            true => "device".to_string(),
            false => format!("device {station}"),
        };
        let about = match bench {
            true => {
                "The microphone to listen to. Show Every Input, below, lists every \
                     device the system offers."
            }
            false => "The microphone this station's watch sits on.",
        };
        let mut opened = false;
        let row = egui::vec2(w, ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(
            row,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                // Kept to the pane's width, the name cut short to fit: a
                // combo box in a row is otherwise as wide as its words, and a
                // long name (as macOS gives) widens the whole pane past its
                // card. Rescan is laid first, from the right, so the box takes
                // what is left of the row.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                if ui
                    .add(egui::Button::new("Rescan").wrap_mode(egui::TextWrapMode::Extend))
                    .on_hover_text("Look for microphones again, after plugging one in")
                    .clicked()
                {
                    self.rescan();
                }
                let full = sel.clone();
                let box_w = ui.available_width().max(60.0);
                // Cut in the middle where it can't show whole: similar
                // devices often differ only at the end.
                let font = egui::TextStyle::Button.resolve(ui.style());
                let shown = if !middle {
                    sel.clone()
                } else {
                    theme::middle_cut(
                        ui,
                        &sel,
                        &font,
                        box_w - 2.0 * ui.spacing().icon_width - 12.0,
                    )
                };
                egui::ComboBox::from_id_salt(salt)
                    .selected_text(shown)
                    .width(box_w)
                    .show_ui(ui, |ui| {
                        opened = true;
                        if !listed {
                            ui.weak("Looking for microphones…");
                        }
                        for (c, held) in choices.iter().zip(&held) {
                            let r = ui.add_enabled_ui(held.is_none(), |ui| {
                                ui.selectable_value(&mut pick, Some(c.id.clone()), &c.label)
                            });
                            let r = match held {
                                Some(by) => r
                                    .inner
                                    .on_disabled_hover_text(format!("{by} has this microphone")),
                                None => r.inner,
                            };
                            if !c.detail.is_empty() {
                                r.on_hover_text(&c.detail);
                            }
                        }
                    })
                    .response
                    .on_hover_text(format!("{full}\n\n{about}"));
            },
        );
        // Only a pick in the menu is written: Rescan in the row may have
        // moved the bench's own meanwhile (#2733, Vernon 234).
        if pick != before {
            *self.station_mic_mut(station) = pick;
        }
        if opened && !listed {
            self.ensure_devices();
            ui.ctx().request_repaint();
        }
    }

    /// Settings › Stations: each station's group, Add Station, then the
    /// level of the one listening. The headphones are General's (#3240).
    pub(super) fn stations_page(&mut self, ui: &mut egui::Ui) {
        self.refresh_gain();
        self.poll_stands(ui.ctx());
        let mut remove = None;
        // While Find listens, the stations stay as it found them: their
        // microphones and stands, and none added or removed (Walter 218).
        let finding = self.find_listens_why();
        ui.add_enabled_ui(finding.is_none(), |ui| {
            for i in 0..self.stations.len() {
                // On a take's own tab every station is another's.
                if Some(i) == self.shown_station() {
                    self.bench_station_group(ui);
                } else if self.other_station_group(ui, i) {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            self.remove_station(i);
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(finding.is_none(), theme::secondary(ui, "Add Station"))
                .on_hover_text(ADD_STATION_HINT)
                .on_disabled_hover_text(finding.as_deref().unwrap_or(ADD_STATION_HINT))
                .clicked()
            {
                self.add_station();
            }
            self.find_stands_button(ui);
        });
        ui.add_space(6.0);
        // The level is the input listened to: a take's own tab has none.
        if self.shown_station().is_some() {
            self.level_group(ui);
        }
    }

    /// Station `i`'s Name row: its name, and beside it its colour.
    fn station_name_row(&mut self, g: &mut theme::Group<'_>, i: usize) {
        let hint = Station::named(i + 1).name;
        g.row("Name", theme::Caption::None, NAME_HINT, |ui| {
            // The row lays its control in the width it took last frame:
            // the box and the swatches ask for their own.
            let n = Tape::ALL.len() as f32;
            let swatches = n * SWATCH + (n - 1.0) * SWATCH_GAP + ui.spacing().item_spacing.x;
            ui.set_min_width(STATION_NAME_W + swatches);
            self.station_swatches(ui, i);
            ui.add(
                egui::TextEdit::singleline(&mut self.stations[i].name)
                    .hint_text(hint)
                    .desired_width(STATION_NAME_W),
            )
            .on_hover_text(NAME_HINT)
        });
    }

    /// The bench's station: its name, the microphone listened to, Reduce
    /// USB Whine and Show Every Input.
    fn bench_station_group(&mut self, ui: &mut egui::Ui) {
        let input_fault = self.bench.recording.input_fault.clone();
        let opening = self.opening_input();
        let i = self.bench.station;
        let stands = self.stands_shown();
        self.station_title_line(ui, i);
        theme::group_panel(ui, |g| {
            self.station_name_row(g, i);
            self.station_kind_row(g, i);
            let hint = "The microphone to listen to. Show Every Input lists every device the \
                        system offers.";
            // The menu on its own line, the group's width, whatever the
            // device: a long name moves nothing.
            // An earlier failure isn't this opening's (#2733).
            let caption = match &input_fault {
                _ if opening => theme::Caption::Text(recording::opening::OPENING_TEXT),
                Some(f) => theme::Caption::Alert(theme::Alert::Warning, f),
                None => theme::Caption::Text(MIC_CAPTION),
            };
            g.row_under("Microphone", caption, hint, |ui| {
                self.input_menu(ui, ui.available_width(), true);
            });
            if stands {
                self.stand_row(g, i);
            }
            let key = Some(self.whine_key());
            g.row(
                "Reduce USB Whine",
                theme::Caption::Text(WHINE_WORDS),
                WHINE_HINT,
                |ui| self.whine_control(ui, key),
            );
            let hint = "List every device the system offers in the microphone menu, with its id";
            g.row(
                "Show Every Input",
                theme::Caption::Text("Lists every device the system offers, with its id."),
                hint,
                |ui| theme::switch(ui, &mut self.bench.recording.all_inputs).on_hover_text(hint),
            );
        });
    }

    /// Another station `i`: its name, its microphone, Reduce USB Whine for
    /// that microphone, and Remove Station. True when Remove is pressed.
    fn other_station_group(&mut self, ui: &mut egui::Ui, i: usize) -> bool {
        let mut remove = false;
        let stands = self.stands_shown();
        self.station_title_line(ui, i);
        theme::group_panel(ui, |g| {
            self.station_name_row(g, i);
            self.station_kind_row(g, i);
            g.row_under(
                "Microphone",
                theme::Caption::Text(MIC_CAPTION),
                OTHER_MIC_HINT,
                |ui| self.station_menu(ui, ui.available_width(), true, i),
            );
            if stands {
                self.stand_row(g, i);
            }
            let key = self.stations[i].mic.clone();
            g.row(
                "Reduce USB Whine",
                theme::Caption::Text(WHINE_WORDS),
                WHINE_HINT,
                |ui| self.whine_control(ui, key),
            );
            g.whole(|ui| {
                remove = ui
                    .add(theme::secondary(ui, "Remove Station"))
                    .on_hover_text(REMOVE_HINT)
                    .clicked();
            });
        });
        remove
    }

    /// The level of the input listening: Input Level, Automatic Gain where
    /// the input has it, and Peak. Named for its station once there are
    /// several.
    fn level_group(&mut self, ui: &mut egui::Ui) {
        let gain_error = self.bench.recording.meter.gain_error.clone();
        let agc = self.agc_message();
        let clipping = self.running() && self.clipping();
        let title = match self.stations.len() {
            1 => "Level".to_string(),
            _ => format!("Level: {}", self.station_title(self.bench.station)),
        };
        theme::group(ui, &title, None, |g| {
            g.row(
                "Input Level",
                match &gain_error {
                    Some(e) => theme::Caption::Alert(theme::Alert::Bad, e),
                    None => theme::Caption::Text("Set it so the peaks sit in the shaded band."),
                },
                LEVEL_HINT,
                |ui| {
                    self.level_control(ui, LEVEL_W);
                },
            );
            if self.bench.recording.meter.agc_read.is_some() {
                g.row(
                    "Automatic Gain",
                    theme::Caption::Alert(
                        theme::Alert::Warning,
                        agc.as_deref().unwrap_or(AGC_WARNING),
                    ),
                    AGC_HINT,
                    |ui| {
                        self.agc_control(ui);
                    },
                );
            }
            g.row(
                "Peak",
                if clipping {
                    theme::Caption::Alert(theme::Alert::Warning, CLIPPING_WORDS)
                } else {
                    theme::Caption::Text(BAND_WORDS)
                },
                PEAK_HINT,
                |ui| {
                    self.peak_control(ui, LEVEL_W);
                },
            );
        });
    }
}

/// What a station's microphone is called while it has none to name: the
/// microphone menu's prompt.
pub(super) const CHOOSE_MIC: &str = "Choose a Microphone";
/// The width of the Input Level slider and the Peak meter.
const LEVEL_W: f32 = 240.0;

/// The width of a station's Name box.
const STATION_NAME_W: f32 = 240.0;
/// A colour swatch's side, and its ring's width round the one picked.
const SWATCH: f32 = 16.0;
const SWATCH_RING: f32 = 2.0;
/// The room between swatches.
const SWATCH_GAP: f32 = 4.0;
const KIND_HINT: &str = "What the microphone sits in: its icon. A paired servo stand is drawn \
                         as one.";
/// The Kind menu's words: a stand, then a cradle ([`Station::cradle`]).
const KINDS: [&str; 2] = ["Mic Stand", "Cradle Mic"];

/// The station added after `stations`, shown as `titles`: the first
/// "Station N" no station is shown as, in the next colour. Add Station and
/// the pairing screen's new stations both name theirs by it (#3220).
pub(super) fn next_station(titles: &[String], stations: &[Station]) -> Station {
    let n = (1..)
        .find(|n| !titles.contains(&Station::named(*n).name))
        .unwrap_or(1);
    Station {
        colour: Some(Tape::next(stations)),
        ..Station::named(n)
    }
}

/// The Kind menu's width, measured to hold the wider of its words with
/// its arrow, so the group's width never changes with the pick (Walter
/// 228).
fn kind_w(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let s = ui.spacing();
    let text = (KINDS.iter())
        .map(|k| {
            let g = ui
                .painter()
                .layout_no_wrap(k.to_string(), font.clone(), Color32::WHITE);
            g.size().x
        })
        .fold(0.0, f32::max);
    text + s.icon_spacing + s.icon_width + 2.0 * s.button_padding.x
}

/// Colour `t`'s swatch, ringed in the text colour where `on`.
fn swatch(ui: &mut egui::Ui, t: Tape, on: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(SWATCH), egui::Sense::click());
    let c = tape(ui, t);
    let painter = ui.painter();
    let mid = rect.center();
    let rad = SWATCH / 2.0;
    if on {
        let ring = egui::Stroke::new(SWATCH_RING, theme::pal(ui).text);
        painter.circle_stroke(mid, rad - SWATCH_RING / 2.0, ring);
        painter.circle_filled(mid, rad - SWATCH_RING * 2.0, c);
    } else {
        painter.circle_filled(mid, rad - 1.0, c);
    }
    r.on_hover_text(format!("{}: this station's colour on its tab", t.name()))
}

/// Station colour `t` (#3225) as drawn: Black is the text colour in the
/// dark theme, where black would not show.
pub(super) fn tape(ui: &egui::Ui, t: Tape) -> Color32 {
    match t {
        Tape::Blue => Color32::from_rgb(0x1e, 0x78, 0xe5),
        Tape::Orange => Color32::from_rgb(0xf5, 0x7c, 0x00),
        Tape::Green => Color32::from_rgb(0x2e, 0xa0, 0x43),
        Tape::Violet => Color32::from_rgb(0x8e, 0x24, 0xaa),
        Tape::Yellow => Color32::from_rgb(0xd4, 0xa1, 0x06),
        Tape::Red => Color32::from_rgb(0xe5, 0x39, 0x35),
        Tape::Grey => Color32::from_rgb(0x75, 0x75, 0x7d),
        Tape::Black if ui.visuals().dark_mode => theme::pal(ui).text,
        Tape::Black => Color32::from_rgb(0x21, 0x21, 0x24),
    }
}

/// The tab on show's fill in its station's colour `c` (#3225): 16% over
/// the tab's white, 22% over the card in the dark theme.
pub(super) fn tab_tint(ui: &egui::Ui, c: Color32) -> Color32 {
    let p = theme::pal(ui);
    match ui.visuals().dark_mode {
        true => p.card.lerp_to_gamma(c, 0.22),
        false => p.raised.lerp_to_gamma(c, 0.16),
    }
}

const NAME_HINT: &str = "What this station is called, and its colour on its tab. Empty, it is \
                         called by its number.";

/// Every station's Microphone caption: each station listens in its own
/// bench's tab (#1862), so none is only kept for later.
const MIC_CAPTION: &str = "The input the watch sits on.";

const OTHER_MIC_HINT: &str =
    "The microphone this station's watch sits on. A microphone another station has is \
     greyed out.";

const ADD_STATION_HINT: &str =
    "Add a station for another watch, on the first microphone no station has yet";

const REMOVE_HINT: &str = "Forget this station's name and microphone choice. Nothing recorded is \
                           touched.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::{painted_text, screen, themed};

    /// Three inputs, a, b and c, listed.
    fn three() -> TimegrapherApp {
        let device = |id: &str, name: &str| InputDevice {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(
            vec![
                device("coreaudio:a", "A Mic"),
                device("coreaudio:b", "B Mic"),
                device("coreaudio:c", "C Mic"),
            ],
            None,
        );
        app.bench.recording.devices_listed = true;
        app
    }

    /// Settings kept before Stations make the first station from the
    /// microphone and its set-up as they kept them, and the app opens
    /// listening on it; kept again, the stations are written with the
    /// first's microphone where those builds read it.
    #[test]
    fn settings_kept_before_stations_make_the_first_station() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("stations");
        o.insert("device".into(), "coreaudio:b".into());
        o.insert("mic_set_up".into(), true.into());
        let older: Settings = serde_json::from_value(v).unwrap();
        let mut app = three();
        app.apply_settings(older);
        app.at_launch();
        assert_eq!(app.stations.len(), 1);
        assert_eq!(app.station_title(0), "Station 1");
        assert_eq!(app.bench.recording.device.as_deref(), Some("coreaudio:b"));
        assert!(app.station().mic_set_up && !app.setup_sheet);
        assert!(app.bench.recording.listen_pending);
        // One station by its number: the older keys hold it whole.
        let kept = app.settings();
        assert!(kept.stations.is_empty(), "{:?}", kept.stations);
        assert_eq!(kept.device.as_deref(), Some("coreaudio:b"));
        assert!(kept.mic_set_up);
        // Named, it is written as a station too, and comes back so.
        app.stations[0].name = "Bench".into();
        let kept = app.settings();
        assert_eq!(kept.stations.len(), 1);
        assert_eq!(kept.stations[0].mic.as_deref(), Some("coreaudio:b"));
        assert!(kept.stations[0].mic_set_up);
        let mut back = three();
        back.apply_settings(kept);
        assert_eq!(back.station_title(0), "Bench");
        assert_eq!(back.bench.recording.device.as_deref(), Some("coreaudio:b"));
    }

    /// Two stations kept come back as they were, each with its own name,
    /// microphone and set-up; the bench listens for the first, and what
    /// builds before Stations read is the first's.
    #[test]
    fn stations_kept_come_back_each_its_own() {
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        app.station_mut().mic_set_up = true;
        app.add_station();
        app.stations[1].name = "Bench Two".into();
        app.stations[1].setup_declined = true;
        let kept = app.settings();
        let mut back = three();
        back.apply_settings(kept.clone());
        assert_eq!(back.stations, app.stations_kept());
        assert_eq!(back.station_title(1), "Bench Two");
        assert_eq!(back.stations[1].mic.as_deref(), Some("coreaudio:b"));
        assert_eq!(back.bench.station, 0);
        assert_eq!(back.bench.recording.device.as_deref(), Some("coreaudio:a"));
        assert_eq!(
            (kept.device.as_deref(), kept.mic_set_up, kept.setup_declined),
            (Some("coreaudio:a"), true, false)
        );
        // Legacy fields don't override the stations once there are some.
        let mut other = kept;
        other.device = Some("coreaudio:c".into());
        let mut back = three();
        back.apply_settings(other);
        assert_eq!(back.bench.recording.device.as_deref(), Some("coreaudio:a"));
    }

    /// A station's icon is the stand with servos once a stand is paired,
    /// whatever its Kind; else its Kind's, a mic stand until it is set to
    /// a cradle (#3225).
    #[test]
    fn a_stations_icon_is_its_paired_stand_then_its_kind() {
        let mut app = three();
        assert_eq!(app.station_icon(0), theme::Icon::MicStand);
        app.stations[0].cradle = true;
        assert_eq!(app.station_icon(0), theme::Icon::Cradle);
        app.stations[0].stand = Some(crate::app::stand_row::tests::sim_stand(1));
        assert_eq!(app.station_icon(0), theme::Icon::ServoStand);
        app.stations[0].cradle = false;
        assert_eq!(app.station_icon(0), theme::Icon::ServoStand);
    }

    /// A new station takes the first colour no station has, in tape
    /// order, red late; stations kept before colours take theirs so at
    /// launch. A colour and a Kind picked are kept, the first station's
    /// too while it is the only one (#3225).
    #[test]
    fn a_new_station_takes_the_first_colour_no_station_has() {
        let mut app = three();
        app.add_station();
        app.stations[0].colour = Some(Tape::Green);
        app.add_station();
        app.add_station();
        let colours: Vec<Option<Tape>> = app.stations.iter().map(|s| s.colour).collect();
        let want = [Tape::Green, Tape::Orange, Tape::Blue, Tape::Violet];
        assert_eq!(colours, want.map(Some));
        // Kept before colours: each in order, skipping what is kept.
        let mut kept = app.settings();
        kept.stations[0].colour = None;
        kept.stations[2].colour = None;
        let mut back = three();
        back.apply_settings(kept);
        let colours: Vec<Option<Tape>> = back.stations.iter().map(|s| s.colour).collect();
        let want = [Tape::Blue, Tape::Orange, Tape::Green, Tape::Violet];
        assert_eq!(colours, want.map(Some));
        // The only station, its colour or its Kind picked, each alone,
        // is kept so; left as it was, it is kept in the older keys.
        let kept = |colour: Tape, cradle: bool| {
            let mut app = three();
            app.stations[0].colour = Some(colour);
            app.stations[0].cradle = cradle;
            let kept = app.settings();
            let mut back = three();
            back.apply_settings(kept.clone());
            (
                kept.stations.len(),
                back.stations[0].colour,
                back.stations[0].cradle,
            )
        };
        assert_eq!(kept(Tape::Blue, false), (0, Some(Tape::Blue), false));
        assert_eq!(kept(Tape::Orange, false), (1, Some(Tape::Orange), false));
        assert_eq!(kept(Tape::Blue, true), (1, Some(Tape::Blue), true));
    }

    /// A station set to Black is drawn in the text colour in the dark
    /// theme, where black wouldn't show, and black in the light (#3225).
    #[test]
    fn black_is_the_text_colour_in_the_dark_theme() {
        for dark in [true, false] {
            let ctx = themed();
            ctx.set_visuals(match dark {
                true => egui::Visuals::dark(),
                false => egui::Visuals::light(),
            });
            let mut got = None;
            let _ = ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    got = Some((tape(ui, Tape::Black), theme::pal(ui).text));
                });
            });
            let (black, text) = got.unwrap();
            match dark {
                true => assert_eq!(black, text),
                false => assert_eq!(black, Color32::from_rgb(0x21, 0x21, 0x24)),
            }
        }
    }

    /// Settings › Stations: a swatch pressed is the station's colour,
    /// ringed; Kind is offered while no servo stand is paired, and goes
    /// once one is (#3225).
    #[test]
    fn a_swatch_picks_the_colour_and_kind_goes_once_a_stand_is_paired() {
        let ctx = themed();
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        app.add_station();
        app.settings_tab = Some(Tab::Stations);
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, ..screen() };
            ctx.run(input, |ctx| app.settings_window(ctx))
        };
        let kinds =
            |out: &egui::FullOutput| painted_text(out).lines().filter(|l| *l == "Kind").count();
        let mut out = frame(&mut app, vec![]);
        for _ in 0..2 {
            out = frame(&mut app, vec![]);
        }
        assert_eq!(kinds(&out), 2);
        // Station 2's swatches sit on its Name row, the second: Green is
        // the third.
        let name = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Name" => {
                    Some(t.pos.y + t.galley.size().y / 2.0)
                }
                _ => None,
            })
            .nth(1)
            .expect("Station 2's Name row");
        let mut swatches: Vec<egui::Pos2> = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Circle(s) if (s.center.y - name).abs() < 3.0 => Some(s.center),
                _ => None,
            })
            .collect();
        swatches.sort_by(|a, b| a.x.total_cmp(&b.x));
        swatches.dedup_by(|a, b| (a.x - b.x).abs() < 1.0);
        assert_eq!(swatches.len(), 8, "{swatches:?}");
        let at = swatches[2];
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for e in [
            vec![egui::Event::PointerMoved(at)],
            vec![press(true)],
            vec![press(false)],
        ] {
            frame(&mut app, e);
        }
        assert_eq!(app.stations[1].colour, Some(Tape::Green));
        // Paired, Station 2 has no Kind.
        app.stations[1].stand = Some(crate::app::stand_row::tests::sim_stand(1));
        for _ in 0..2 {
            out = frame(&mut app, vec![]);
        }
        assert_eq!(kinds(&out), 1);
    }

    /// Add Station names the next free number and takes the first
    /// microphone no station has, none when all are taken; one microphone
    /// serves one station. Remove takes any station but the bench's.
    #[test]
    fn add_station_takes_a_free_microphone_and_the_next_name() {
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        for _ in 0..3 {
            app.add_station();
        }
        let names: Vec<String> = (0..4).map(|i| app.station_title(i)).collect();
        assert_eq!(names, ["Station 1", "Station 2", "Station 3", "Station 4"]);
        let mics: Vec<Option<&str>> = (0..4).map(|i| app.station_mic(i)).collect();
        assert_eq!(
            mics,
            [
                Some("coreaudio:a"),
                Some("coreaudio:b"),
                Some("coreaudio:c"),
                None
            ]
        );
        assert_eq!(
            app.mic_held_by("coreaudio:b", 0).as_deref(),
            Some("Station 2")
        );
        assert_eq!(app.mic_held_by("coreaudio:b", 1), None, "its own");
        assert_eq!(
            app.mic_held_by("coreaudio:a", 1).as_deref(),
            Some("Station 1")
        );
        // The bench's station and the last one stay.
        app.remove_station(0);
        assert_eq!(app.stations.len(), 4);
        app.remove_station(1);
        assert_eq!(app.stations.len(), 3);
        assert_eq!(app.first_free_mic(0).as_deref(), Some("coreaudio:a"));
        assert_eq!(app.first_free_mic(2).as_deref(), Some("coreaudio:b"));
        app.add_station();
        assert_eq!(app.station_title(3), "Station 2", "the free number again");
        assert_eq!(app.station_mic(3), Some("coreaudio:b"));
        // A station before the bench's removed: the bench keeps its own.
        app.bench.station = 2;
        app.bench.recording.device = app.stations[2].mic.take();
        app.remove_station(0);
        assert_eq!(app.bench.station, 1);
        assert_eq!(app.station_title(1), "Station 4");
        // An empty name reads as its number.
        app.stations[0].name = "  ".into();
        assert_eq!(app.station_title(0), "Station 1");
        // A station shown by its number keeps that number from Add
        // Station (Hugh 144): cleared, Station 2 is still "Station 2".
        let mut app = three();
        app.add_station();
        app.stations[1].name = String::new();
        app.add_station();
        assert_eq!(app.station_title(1), "Station 2");
        assert_eq!(app.station_title(2), "Station 3");
    }

    /// The inputs listed with the bench's microphone gone: the bench moves
    /// to the first no other station has, never to one another station
    /// has (Vernon 234).
    #[test]
    fn listing_never_gives_the_bench_a_microphone_another_station_has() {
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:gone".into());
        app.stations.push(Station {
            mic: Some("coreaudio:a".into()),
            ..Station::named(2)
        });
        let devices = app.bench.recording.devices.clone();
        app.inputs_listed(devices);
        assert_eq!(app.bench.recording.device.as_deref(), Some("coreaudio:b"));
    }

    /// A station with no microphone has Reduce USB Whine greyed: clicked,
    /// it is off and nothing is kept (Vernon 234).
    #[test]
    fn reduce_usb_whine_is_greyed_without_a_microphone() {
        let ctx = themed();
        let mut app = three();
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, ..screen() };
            let mut r = None;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    r = Some(app.whine_control(ui, None));
                });
            });
            r.unwrap()
        };
        let r = frame(&mut app, vec![]);
        assert!(!r.enabled(), "greyed");
        let at = r.rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
            frame(&mut app, vec![e]);
        }
        frame(&mut app, vec![]);
        assert!(app.usb_whine_on.is_empty(), "{:?}", app.usb_whine_on);
    }

    /// A station's microphone kept but not in its menu is still named:
    /// listed only under Show Every Input, by name and id; gone, as not
    /// connected; before the inputs are listed, by its ALSA name; the
    /// bench's, gone, asks for another (Walter 180, Vernon 234).
    #[test]
    fn a_kept_microphone_not_in_the_menu_is_still_named() {
        let device = |id: &str, name: &str| InputDevice {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = three();
        app.add_station();
        assert_eq!(app.mic_label(1), "B Mic");
        app.stations[1].mic = None;
        assert_eq!(app.mic_label(1), "Choose a Microphone");
        // Unplugged.
        app.stations[1].mic = Some("alsa:hw:CARD=Gone,DEV=0".into());
        assert_eq!(app.mic_label(1), "hw:CARD=Gone,DEV=0 (not connected)");
        app.stations[1].mic = Some("coreaudio:gone".into());
        assert_eq!(app.mic_label(1), "The Microphone Kept (not connected)");
        // The bench's, gone, asks for another; before listing, named.
        app.bench.recording.device = Some("coreaudio:gone".into());
        assert_eq!(app.mic_label(0), "Choose a Microphone");
        app.bench.recording.devices_listed = false;
        assert_eq!(app.mic_label(0), "The Microphone Used Last");
        app.stations[1].mic = Some("alsa:hw:CARD=Gone,DEV=0".into());
        assert_eq!(app.mic_label(1), "hw:CARD=Gone,DEV=0");
        // Listed, but offered only under Show Every Input.
        let mut app = TimegrapherApp::with_devices(
            vec![
                device("alsa:default", "Default"),
                device("alsa:hw:CARD=A,DEV=0", "A Mic"),
                device("alsa:pulse", "PulseAudio Sound Server"),
            ],
            None,
        );
        app.bench.recording.devices_listed = true;
        app.add_station();
        app.stations[1].mic = Some("alsa:pulse".into());
        assert!(!app.input_choices().iter().any(|c| c.id == "alsa:pulse"));
        assert_eq!(app.mic_label(1), "PulseAudio Sound Server (alsa:pulse)");
    }

    /// The Kind menu holds either word at one width: a station set to
    /// Cradle Mic has its group as wide as one on Mic Stand, its rows
    /// ending where the other's do (Walter 228 on #3228).
    #[test]
    fn the_kind_menu_is_one_width_whichever_is_picked() {
        let ctx = themed();
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        app.add_station();
        app.stations[1].cradle = true;
        app.settings_tab = Some(Tab::Stations);
        let mut out = None;
        for _ in 0..3 {
            out = Some(ctx.run(screen(), |ctx| app.settings_window(ctx)));
        }
        let right = |words: &str| -> Vec<f32> {
            (out.as_ref().unwrap().shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == words => {
                        Some(t.pos.x + t.galley.size().x)
                    }
                    _ => None,
                })
                .collect()
        };
        let (stand, cradle) = (right("Mic Stand"), right("Cradle Mic"));
        assert_eq!((stand.len(), cradle.len()), (1, 1), "{stand:?} {cradle:?}");
        let rescan = right("Rescan");
        assert_eq!(rescan.len(), 2, "{rescan:?}");
        assert!(
            (rescan[0] - rescan[1]).abs() < 0.5,
            "rows out of line: {rescan:?}"
        );
    }

    /// The page: the bench's station, Add Station adding a group of its
    /// own with Remove Station, the level named for the station listening
    /// once there are several, and Remove taking the group away.
    #[test]
    fn the_stations_page_adds_and_removes_a_station() {
        let ctx = themed();
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        app.settings_tab = Some(Tab::Stations);
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            // Tall enough that the Level group under two stations is on
            // screen: Settings' rows are taller since #3240.
            let mut input = egui::RawInput { events, ..screen() };
            input.screen_rect = Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1280.0, 1200.0),
            ));
            ctx.run(input, |ctx| app.settings_window(ctx))
        };
        let click = |out: &egui::FullOutput, words: &str| {
            let at = out
                .shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == words => {
                        Some(t.pos + Vec2::new(4.0, 4.0))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no {words}: {}", painted_text(out)));
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            vec![
                vec![egui::Event::PointerMoved(at)],
                vec![press(true)],
                vec![press(false)],
            ]
        };
        let mut out = frame(&mut app, vec![]);
        for _ in 0..2 {
            out = frame(&mut app, vec![]);
        }
        let text = painted_text(&out);
        assert!(text.lines().any(|l| l == "Station 1"), "{text}");
        assert!(text.lines().any(|l| l == "Level"), "{text}");
        assert!(!text.contains("Remove Station"), "{text}");
        for e in click(&out, "Add Station") {
            out = frame(&mut app, e);
        }
        for _ in 0..2 {
            out = frame(&mut app, vec![]);
        }
        assert_eq!(app.stations.len(), 2);
        let text = painted_text(&out);
        assert!(text.lines().any(|l| l == "Station 2"), "{text}");
        assert!(text.lines().any(|l| l == "Level: Station 1"), "{text}");
        assert_eq!(
            text.lines().filter(|l| *l == MIC_CAPTION).count(),
            2,
            "{text}"
        );
        assert!(!text.contains("Kept for later"), "{text}");
        assert!(text.lines().any(|l| l == "B Mic"), "{text}");
        for e in click(&out, "Remove Station") {
            frame(&mut app, e);
        }
        out = frame(&mut app, vec![]);
        assert_eq!(app.stations.len(), 1);
        let text = painted_text(&out);
        assert!(!text.lines().any(|l| l == "Station 2"), "{text}");
    }

    /// A station's microphone menu greys the microphone another station
    /// has: picking it changes nothing, while a free one is taken.
    #[test]
    fn a_microphone_another_station_has_cant_be_picked() {
        let ctx = themed();
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        app.add_station();
        app.settings_tab = Some(Tab::Stations);
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, ..screen() };
            ctx.run(input, |ctx| {
                app.settings_window(ctx);
                theme::popups_above_dialogs(ctx);
            })
        };
        // The last place `words` is painted: in an open menu, its item.
        let last = |out: &egui::FullOutput, words: &str| {
            (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == words => {
                        Some(t.pos + Vec2::new(4.0, 4.0))
                    }
                    _ => None,
                })
                .next_back()
                .unwrap_or_else(|| panic!("no {words}: {}", painted_text(out)))
        };
        let click = |app: &mut TimegrapherApp, at: egui::Pos2| {
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(app, vec![egui::Event::PointerMoved(at)]);
            frame(app, vec![press(true)]);
            frame(app, vec![press(false)]);
            frame(app, vec![]);
            frame(app, vec![])
        };
        let mut out = frame(&mut app, vec![]);
        for _ in 0..2 {
            out = frame(&mut app, vec![]);
        }
        // Station 2's menu shows B Mic; open it and pick A Mic, Station 1's.
        let out = click(&mut app, last(&out, "B Mic"));
        let out = click(&mut app, last(&out, "A Mic"));
        assert_eq!(app.station_mic(1), Some("coreaudio:b"), "took Station 1's");
        assert_eq!(app.station_mic(0), Some("coreaudio:a"));
        let out = click(&mut app, last(&out, "B Mic"));
        click(&mut app, last(&out, "C Mic"));
        assert_eq!(app.station_mic(1), Some("coreaudio:c"), "the free one");
    }
}
