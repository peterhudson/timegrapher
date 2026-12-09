//! Settings › Stations (#1862 PR 5, rebuilt per #3030): a station is one
//! microphone and the watch on it, with a name of its own. Each station's
//! microphone, its name and whether it has been set up are the station's;
//! the clocks kept, Automatic Gain and Reduce USB Whine stay kept by input,
//! so they follow the microphone to whichever station has it. The bench
//! listens for one station; the others are kept for their own benches
//! (#1862 PR 6 on).

use super::settings_pane::{WHINE_HINT, WHINE_WORDS};
use super::*;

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

    /// Station `i`'s microphone: for the bench's station, the one picked
    /// on the bench.
    pub(super) fn station_mic(&self, i: usize) -> Option<&str> {
        match i == self.bench.station {
            true => self.bench.recording.device.as_deref(),
            false => self.stations[i].mic.as_deref(),
        }
    }

    /// The stations as the settings keep them, the bench's with the
    /// microphone picked on it.
    pub(super) fn stations_kept(&self) -> Vec<Station> {
        let mut kept = self.stations.clone();
        kept[self.bench.station].mic = self.bench.recording.device.clone();
        kept
    }

    /// The first station, written in the keys builds before Stations
    /// read, and the stations to write beside them: none while there is
    /// one station called by its number, which those keys hold whole.
    pub(super) fn stations_written(&self) -> (Station, Vec<Station>) {
        let kept = self.stations_kept();
        let first = kept[0].clone();
        match kept.as_slice() {
            [only] if only.name == Station::default().name => (first, Vec::new()),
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

    /// The station, other than `except`, whose microphone is `id`: its
    /// name as shown. One microphone serves one station.
    pub(super) fn mic_held_by(&self, id: &str, except: usize) -> Option<String> {
        (0..self.stations.len())
            .find(|&j| j != except && self.station_mic(j) == Some(id))
            .map(|j| self.station_title(j))
    }

    /// How station `station`'s menu names its microphone among `choices`:
    /// a microphone kept but not offered there is still named, by the
    /// device's name and id when it is listed only under Show Every
    /// Input, else by its ALSA name and "(not connected)" once the inputs
    /// are listed (Walter 180). "Choose a Microphone" only for none.
    pub(super) fn station_mic_label(
        &self,
        choices: &[capture::InputChoice],
        station: usize,
    ) -> String {
        let Some(id) = self.station_mic(station) else {
            return "Choose a Microphone".to_string();
        };
        if let Some(c) = choices.iter().find(|c| c.id == id) {
            return c.label.clone();
        }
        let rec = &self.bench.recording;
        if let Some(d) = rec.devices.iter().find(|d| d.id == id) {
            return format!("{} ({})", d.name, d.id);
        }
        let name = id.strip_prefix("alsa:").unwrap_or("The Microphone Kept");
        match rec.devices_listed {
            true => format!("{name} (not connected)"),
            false => name.to_string(),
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
        let n = (1..)
            .find(|n| {
                let name = Station::named(*n).name;
                !(0..self.stations.len()).any(|j| self.station_title(j) == name)
            })
            .unwrap_or(1);
        let new = self.stations.len();
        let mic = self.first_free_mic(new);
        self.stations.push(Station {
            mic,
            ..Station::named(n)
        });
        applog::info(&format!("station added: {}", self.station_title(new)));
    }

    /// Remove station `i`, unless it is the bench's or the only one.
    pub(super) fn remove_station(&mut self, i: usize) {
        if i == self.bench.station || self.stations.len() < 2 {
            return;
        }
        applog::info(&format!("station removed: {}", self.station_title(i)));
        self.stations.remove(i);
        if i < self.bench.station {
            self.bench.station -= 1;
        }
    }

    /// Settings › Stations: each station's group, Add Station, then the
    /// level of the one listening and Hearing (#2236). Quartz Correction is
    /// a page of its own (#2965).
    pub(super) fn stations_page(&mut self, ui: &mut egui::Ui) {
        self.refresh_gain();
        let mut remove = None;
        for i in 0..self.stations.len() {
            if i == self.bench.station {
                self.bench_station_group(ui);
            } else if self.other_station_group(ui, i) {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            self.remove_station(i);
        }
        ui.add_space(2.0);
        if ui
            .add(theme::secondary(ui, "Add Station"))
            .on_hover_text(ADD_STATION_HINT)
            .clicked()
        {
            self.add_station();
        }
        ui.add_space(6.0);
        self.level_group(ui);
        self.hearing_group(ui);
    }

    /// Station `i`'s Name row.
    fn station_name_row(&mut self, g: &mut theme::Group<'_>, i: usize) {
        let hint = Station::named(i + 1).name;
        g.row("Name", theme::Caption::None, NAME_HINT, |ui| {
            // The row lays its control in the width it took last frame:
            // the box asks for its own.
            ui.set_min_width(STATION_NAME_W);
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
        theme::group(ui, &self.station_title(i), None, |g| {
            self.station_name_row(g, i);
            let hint = "The microphone to listen to. Show Every Input lists every device the \
                        system offers.";
            // The menu on its own line, the group's width, whatever the
            // device: a long name moves nothing.
            // An earlier failure isn't this opening's (#2733).
            let caption = match &input_fault {
                _ if opening => theme::Caption::Text(recording::opening::OPENING_TEXT),
                Some(f) => theme::Caption::Alert(theme::Alert::Warning, f),
                None => theme::Caption::Text("The input the watch sits on."),
            };
            g.row_under("Microphone", caption, hint, |ui| {
                self.input_menu(ui, ui.available_width(), true);
            });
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
        // Until several benches listen (#1862 PR 6 on), only the bench's
        // station does: said under each other one (Hugh 144).
        let later = format!(
            "Kept for later. For now only {} listens.",
            self.station_title(self.bench.station)
        );
        theme::group(ui, &self.station_title(i), None, |g| {
            self.station_name_row(g, i);
            g.row_under(
                "Microphone",
                theme::Caption::Text(&later),
                OTHER_MIC_HINT,
                |ui| self.station_menu(ui, ui.available_width(), true, i),
            );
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

/// The width of the Input Level slider and the Peak meter.
const LEVEL_W: f32 = 240.0;

/// The width of a station's Name box.
const STATION_NAME_W: f32 = 240.0;

const NAME_HINT: &str = "What this station is called. Empty, it is called by its number.";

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

    /// A station's microphone kept but not in its menu is still named:
    /// listed only under Show Every Input, by name and id; gone, as not
    /// connected; before the inputs are listed, by its ALSA name
    /// (Walter 180).
    #[test]
    fn a_kept_microphone_not_in_the_menu_is_still_named() {
        let mut app = three();
        app.add_station();
        let choices = capture::choices(&app.bench.recording.devices);
        assert_eq!(app.station_mic_label(&choices, 1), "B Mic");
        app.stations[1].mic = None;
        assert_eq!(app.station_mic_label(&choices, 1), "Choose a Microphone");
        // Listed, but not offered in the short menu.
        app.stations[1].mic = Some("coreaudio:c".into());
        assert_eq!(app.station_mic_label(&[], 1), "C Mic (coreaudio:c)");
        // Unplugged.
        app.stations[1].mic = Some("alsa:hw:CARD=Gone,DEV=0".into());
        assert_eq!(
            app.station_mic_label(&choices, 1),
            "hw:CARD=Gone,DEV=0 (not connected)"
        );
        app.stations[1].mic = Some("coreaudio:gone".into());
        assert_eq!(
            app.station_mic_label(&choices, 1),
            "The Microphone Kept (not connected)"
        );
        app.bench.recording.devices_listed = false;
        app.stations[1].mic = Some("alsa:hw:CARD=Gone,DEV=0".into());
        assert_eq!(app.station_mic_label(&choices, 1), "hw:CARD=Gone,DEV=0");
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
            let input = egui::RawInput { events, ..screen() };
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
        assert!(
            text.lines()
                .any(|l| l == "Kept for later. For now only Station 1 listens."),
            "{text}"
        );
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
