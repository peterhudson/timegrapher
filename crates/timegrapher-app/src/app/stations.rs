//! Settings › Stations (#1862 PR 5, rebuilt per #3030): a station is one
//! microphone and the watch on it, with a name of its own. Each station's
//! microphone, its name and whether it has been set up are the station's;
//! the clocks kept, Automatic Gain and Reduce USB Whine stay kept by input,
//! so they follow the microphone to whichever station has it. The bench
//! listens for one station; the others are kept for their own benches
//! (#1862 PR 6 on).

use super::station_card::{RESCAN, SHOW_EVERY_HINT, SHOW_EVERY_INPUT};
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
    /// with the microphone picked on it, or its own while another stands in
    /// for it unplugged (#4046), and its bench's panes (#1862, M7). The
    /// first station's panes are never in it: they are kept in the keys
    /// builds before per-bench layouts read ([`Self::first_panes`]).
    /// A microphone is written by where it is plugged in
    /// ([`capture::kept_id`]), unless it is still the one the settings
    /// kept and nothing has said it surely is (#3220): then as it was.
    pub(super) fn stations_kept(&self) -> Vec<Station> {
        let mut kept = self.stations.clone();
        for (i, s) in kept.iter_mut().enumerate() {
            let own = match self.bench_of_station(i) {
                Some(b) => b.recording.own_mic(),
                None => s.mic.as_deref(),
            };
            s.mic = own.map(|m| self.stands.pairing.mic_kept(m, s.mic_sure));
            s.mic_sure = false;
            if let Some(b) = self.bench_of_station(i) {
                s.panes = Some(b.panes_view.kept());
            }
        }
        kept[0].panes = None;
        // A name mid-edit is kept only once free (#3269): a save while
        // typing, or at quit, keeps the name the edit began with.
        if let Some((i, _, old)) = &self.name_edit {
            if *i < kept.len() && !self.title_free(*i, &self.station_title(*i)) {
                kept[*i].name = old.clone();
            }
        }
        kept
    }

    /// The first station's bench's panes as the settings keep them; while
    /// it has no bench yet (before the first frame adds its tab), as the
    /// station keeps them, else the bench on show's.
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
        (kept[0].clone(), crate::settings::stations_listed(kept))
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
        for s in &mut self.stations {
            s.mic_sure = s.mic.as_deref().is_some_and(capture::kept_by_port);
        }
        // Kept as Green, no station's colour now (#3273): taken afresh.
        for s in &mut self.stations {
            s.colour = s.colour.filter(|c| Tape::ALL.contains(c));
        }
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

    /// Whether station `i` may be shown as `title` (#3269): no other
    /// station is shown so, and its stand wouldn't read as the words a
    /// card uses for its own stand.
    pub(super) fn title_free(&self, i: usize, title: &str) -> bool {
        use timegrapher_core::stand::pairing::{called, THIS_STATIONS_STAND};
        called(Some(title), "") != THIS_STATIONS_STAND
            && !(0..self.stations.len()).any(|j| j != i && self.station_title(j) == title)
    }

    /// End the station name edit `name_edit` keeps, unless its field is
    /// still `focused`: a name not free goes back to the one it had when
    /// the edit began (#3269). Run each frame, Settings open or not, so
    /// an edit left by another tab or by closing Settings ends too.
    pub(super) fn end_name_edit(&mut self, focused: impl Fn(egui::Id) -> bool) {
        let Some((i, id, old)) = self.name_edit.take() else {
            return;
        };
        if focused(id) {
            self.name_edit = Some((i, id, old));
        } else if i < self.stations.len() && !self.title_free(i, &self.station_title(i)) {
            self.stations[i].name = old;
        }
    }

    /// Station `i`'s icon (#3225), picked by the app (#3258): the stand
    /// with servos once a stand is paired, else the cradle mic (Hugh 205).
    pub(super) fn station_icon(&self, i: usize) -> theme::Icon {
        match self.stations[i].stand.is_some() {
            true => theme::Icon::ServoStand,
            false => theme::Icon::Cradle,
        }
    }

    /// Station `i`'s colour as drawn (#3225).
    pub(super) fn station_colour(&self, ui: &egui::Ui, i: usize) -> Color32 {
        tape(ui, self.station_tape(i))
    }

    /// Station `i`'s mark (#3225): its icon and its colour, drawn by
    /// [`mark`] before a line that names it.
    pub(super) fn station_mark(&self, i: usize) -> Mark {
        (self.station_icon(i), self.station_tape(i))
    }

    /// Station `i`'s colour: Blue while none is kept (#3225).
    pub(super) fn station_tape(&self, i: usize) -> Tape {
        self.stations[i].colour.unwrap_or(Tape::ALL[0])
    }

    /// Station `i`'s eight colour swatches (#3225), in tape order.
    pub(super) fn station_swatches(&mut self, ui: &mut egui::Ui, i: usize) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SWATCH_GAP;
            for t in Tape::ALL {
                if swatch(ui, t, self.stations[i].colour == Some(t)).clicked() {
                    self.stations[i].colour = Some(t);
                }
            }
        });
    }

    /// The station, other than `except`, whose microphone is `id`: its
    /// name as shown. One microphone serves one station.
    pub(super) fn mic_held_by(&self, id: &str, except: usize) -> Option<String> {
        (0..self.stations.len())
            .find(|&j| j != except && (self.station_mic(j) == Some(id) || self.waits_for(j, id)))
            .map(|j| self.station_title(j))
    }

    /// Station `i`'s microphone was picked by hand: it stands in for no
    /// other (#4046), and is surely the one meant (#4116).
    fn picked_by_hand(&mut self, i: usize) {
        let benches = std::iter::once(&mut self.bench).chain(&mut self.hidden);
        for b in benches.filter(|b| b.listens_for(i)) {
            b.recording.unplugged = None;
        }
        self.mic_sure(i);
    }

    /// Whether station `j` listens on another while `id`, its own, was
    /// unplugged: still its own (#4046).
    fn waits_for(&self, j: usize, id: &str) -> bool {
        let own = self.bench_of_station(j).and_then(|b| b.recording.away());
        own == Some(id)
    }

    /// The bench's microphone, as its menu names it.
    pub(super) fn picked_label(&self) -> String {
        self.mic_label(self.bench.station)
    }

    /// How station `station`'s menu names its microphone, one rule for
    /// every station: as the menu offers it; a microphone listed only
    /// under Show Every Input by its name and id; before the inputs are
    /// listed, the one kept by its ALSA name where its id gives one (Core
    /// Audio's and WASAPI's don't, nor a USB port with nothing in it).
    /// Listed and gone, it is "(not connected)" (Walter 180, #3456). None,
    /// with no other station: the bench listens to the System Default.
    pub(super) fn mic_label(&self, station: usize) -> String {
        let bench = Some(station) == self.shown_station();
        let rec = &self.bench.recording;
        let listed = rec.devices_listed;
        let Some(id) = self.station_mic(station) else {
            return match bench && !listed && self.stations.len() == 1 {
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
        // One kept by its USB port, by the card in that port now (#4066).
        let card = capture::card_id(id);
        let name = card.as_deref().unwrap_or(id).strip_prefix("alsa:");
        let name = match (name.filter(|n| !n.starts_with("usb:")), bench) {
            (Some(name), _) => name,
            (None, true) => "The Microphone Used Last",
            (None, false) => "The Microphone Kept",
        };
        match listed {
            false => name.to_string(),
            true => format!("{name} (not connected)"),
        }
    }

    /// The first microphone listed that no station but `station` has. The
    /// sound server's comes first for the only station; beside others it
    /// may be the microphone one of them has, so it is taken only where no
    /// microphone is listed by name (#4370, #4376).
    pub(super) fn first_free_mic(&self, station: usize) -> Option<String> {
        let mut ids: Vec<String> = capture::choices(&self.bench.recording.devices)
            .into_iter()
            .map(|c| c.id)
            .collect();
        let alone = station == 0 && self.stations.len() == 1;
        if !alone && ids.iter().any(|id| !capture::is_sound_server(id)) {
            ids.retain(|id| !capture::is_sound_server(id));
        }
        ids.into_iter()
            .find(|id| self.mic_held_by(id, station).is_none())
    }

    /// Why the bench on show can't listen for want of a microphone, if it
    /// can't: it is one of several stations and has none picked. The system
    /// default may be another's, so its own is asked for (#4376). The only
    /// station listens to the system default.
    pub(super) fn mic_unpicked(&self) -> Option<String> {
        let s = self.shown_station().filter(|_| self.stations.len() > 1)?;
        (self.station_mic(s).is_none()).then(|| pick_mic_words(&self.station_title(s)))
    }

    /// Add Station: a new station named "Station N" by the first number
    /// no station is shown as, on the first microphone no station has
    /// ([`Self::first_free_mic`]), the inputs listed first; none when every
    /// one is taken.
    pub(super) fn add_station(&mut self) {
        self.ensure_devices();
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

    /// Why no station may be removed now, if none may: it is the only
    /// one, or Find listens, keeping the stations it listens on by their
    /// place (Walter 218), or the E-STOP or Set Up holds a stand, kept by
    /// its station's place (#3420). One rule for Remove Station's button,
    /// its question and the removal (Vernon 350).
    pub(super) fn remove_refused(&self) -> Option<String> {
        match self.stations.len() < 2 {
            true => Some("The only station stays".to_string()),
            false if self.e_stop.is_some() => Some(stand_row::HELD_FIRST.into()),
            false => (self.find_listens_why()).or_else(|| self.set_up_hold_refused()),
        }
    }

    /// Remove station `i`, unless a bench listens for it or
    /// [`Self::remove_refused`] says why not.
    pub(super) fn remove_station(&mut self, i: usize) {
        if self.station_has_bench(i) || self.remove_refused().is_some() {
            return;
        }
        self.end_name_edit(|_| false);
        applog::info(&format!("station removed: {}", self.station_title(i)));
        // A station after it left empty keeps the number it is shown by,
        // so none moves onto another's name (#3269).
        for j in i + 1..self.stations.len() {
            if self.stations[j].name.trim().is_empty() {
                self.stations[j].name = self.station_title(j);
            }
        }
        self.stations.remove(i);
        // Each card's stand drawing moves with its station.
        if i < self.stands.card_drawings.len() {
            self.stands.card_drawings.remove(i);
        }
        self.station_removed(i);
    }

    /// The bench's microphone menu ([`Self::station_menu`]).
    pub(super) fn device_menu(&mut self, ui: &mut egui::Ui, w: f32, middle: bool) {
        self.station_menu(ui, w, middle, self.bench.station);
    }

    /// Station `station`'s microphone menu, `w` wide; a name too long for
    /// it cut in the middle where `middle`, else at its end. A microphone
    /// another station has is greyed, with which. Show Every Input and
    /// Rescan are its last items (#3240). The menu is greyed while a plan
    /// runs on the station, its waits included: its next step would listen
    /// to the pick, another watch's maybe (#4241).
    pub(super) fn station_menu(&mut self, ui: &mut egui::Ui, w: f32, middle: bool, station: usize) {
        let choices = self.input_choices();
        let listed = self.bench.recording.devices_listed;
        let bench = Some(station) == self.shown_station();
        let sel = self.mic_label(station);
        let held: Vec<Option<String>> = (choices.iter())
            .map(|c| self.mic_held_by(&c.id, station))
            .collect();
        let in_use = (self.bench_of_station(station))
            .is_some_and(|b| b.plan_running_at(super::plan_run::plan_clock()));
        let before = self.station_mic(station).map(str::to_string);
        let mut pick = before.clone();
        let mut every = self.bench.recording.all_inputs;
        let (mut rescan, mut picked) = (false, false);
        let salt = match bench {
            true => "device".to_string(),
            false => format!("device {station}"),
        };
        // An egui menu never grows past the height it first opened at, so one
        // with other rows is another menu (#4092).
        let several = self.stations.len() > 1;
        let salted = |rows: usize| (salt.clone(), several, rows);
        let mut opened_in = None;
        // Kept to the card's width, the name cut short to fit: a combo box
        // is otherwise as wide as its words, and a long name (as macOS
        // gives) widens the whole card.
        ui.add_enabled_ui(!in_use, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let box_w = w.max(60.0);
            // Cut in the middle where it can't show whole: similar devices
            // often differ only at the end.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let shown = match middle {
                false => sel.clone(),
                true => theme::middle_cut(
                    ui,
                    &sel,
                    &font,
                    box_w - 2.0 * ui.spacing().icon_width - 12.0,
                ),
            };
            let menu_in = ui.id();
            egui::ComboBox::from_id_salt(salted(choices.len()))
                .selected_text(shown)
                .width(box_w)
                .height(ui.ctx().content_rect().height())
                .show_ui(ui, |ui| {
                    opened_in = Some(menu_in);
                    if !listed {
                        ui.weak("Looking for microphones…");
                    }
                    for (c, held) in choices.iter().zip(&held) {
                        let r = ui.add_enabled_ui(held.is_none(), |ui| {
                            ui.selectable_value(&mut pick, Some(c.id.clone()), &c.label)
                        });
                        picked |= r.inner.clicked();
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
                    let note = timegrapher_core::capture::default_note(&choices);
                    if let Some(note) = note.filter(|_| several) {
                        ui.weak(note);
                    }
                    ui.separator();
                    if theme::menu_item(ui, every, SHOW_EVERY_INPUT)
                        .on_hover_text(SHOW_EVERY_HINT)
                        .clicked()
                    {
                        every = !every;
                    }
                    if theme::menu_item(ui, false, RESCAN)
                        .on_hover_text("Look for microphones again, after plugging one in")
                        .clicked()
                    {
                        rescan = true;
                    }
                })
                .response
                .on_hover_text(format!("{sel}\n\n{}", menu_about(bench)))
                .on_disabled_hover_text(super::stand_row::IN_USE);
        });
        // Only a pick in the menu is written: Rescan may have moved the
        // bench's own meanwhile (#2733, Vernon 234).
        if pick != before {
            *self.station_mic_mut(station) = pick;
        }
        if picked {
            self.picked_by_hand(station);
        }
        if every != self.bench.recording.all_inputs {
            // One choice for every menu, whichever tab is on show.
            for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
                b.recording.all_inputs = every;
            }
        }
        if rescan {
            self.rescan();
        }
        if let Some(menu_in) = opened_in.filter(|_| !listed) {
            self.ensure_devices();
            let button = menu_in.with(egui::Id::new(salted(self.input_choices().len())));
            egui::Popup::open_id(ui.ctx(), button.with("popup"));
            ui.ctx().request_repaint();
        }
    }
}

/// What a microphone menu is for, `bench` or another station's.
fn menu_about(bench: bool) -> &'static str {
    match bench {
        true => {
            "The microphone to listen to. Show Every Input, in the menu, lists every \
             device the system offers."
        }
        false => "The microphone this station's watch sits on.",
    }
}

/// What a station's microphone is called while it has none to name: the
/// microphone menu's prompt.
pub(super) const CHOOSE_MIC: &str = "Choose a Microphone";

/// Where to pick the microphone of the station called `station`.
pub(super) fn pick_mic_words(station: &str) -> String {
    format!("Pick {station}'s microphone in Settings › Stations.")
}

/// A colour swatch's side, and its ring's width round the one picked.
const SWATCH: f32 = 16.0;
const SWATCH_RING: f32 = 2.0;
/// The room between swatches.
const SWATCH_GAP: f32 = 4.0;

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

/// The eight colour swatches' width ([`TimegrapherApp::station_swatches`]).
pub(super) fn swatches_w(_ui: &egui::Ui) -> f32 {
    let n = Tape::ALL.len() as f32;
    n * SWATCH + (n - 1.0) * SWATCH_GAP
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

/// A station's mark: its icon and its colour.
pub(super) type Mark = (theme::Icon, Tape);

/// The side of a station's mark, points: beside a sheet's title or a
/// line that names one station (#3225).
pub(super) const MARK: f32 = 18.0;

/// Station mark `m`, [`MARK`] square, in `ui`'s row: where the app means
/// one station, before its name in the text colour (#3225).
pub(super) fn mark(ui: &mut egui::Ui, (icon, t): Mark) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(MARK), egui::Sense::hover());
    crate::icons::draw(ui.painter(), rect, icon, tape(ui, t));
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

/// Whether `out` draws a mark in `colour` just before the text `words`,
/// on its row (#3225): what tests of each place that means one station
/// look for.
#[cfg(test)]
pub(in crate::app) fn marked(out: &egui::FullOutput, words: &str, colour: Color32) -> bool {
    let shape_colour = |s: &egui::Shape| match s {
        egui::Shape::Path(p) => match p.stroke.color {
            egui::epaint::ColorMode::Solid(c) if p.stroke.width > 0.0 => Some(c),
            _ => Some(p.fill),
        },
        egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
        egui::Shape::Circle(c) => Some(c.stroke.color),
        egui::Shape::Mesh(m) => m.vertices.first().map(|v| v.color),
        _ => None,
    };
    let Some(at) = (out.shapes.iter()).find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == words => {
            Some(t.galley.rect.translate(t.pos.to_vec2()))
        }
        _ => None,
    }) else {
        return false;
    };
    // A sheet fades in: the colour at any opacity, each channel scaled
    // alike.
    let faded = |c: Color32| {
        let k = f32::from(c.a()) / f32::from(colour.a());
        k > 0.1
            && [
                (c.r(), colour.r()),
                (c.g(), colour.g()),
                (c.b(), colour.b()),
            ]
            .iter()
            .all(|&(x, y)| (f32::from(x) - k * f32::from(y)).abs() <= 2.0)
    };
    (out.shapes.iter())
        .filter(|c| shape_colour(&c.shape).is_some_and(faded))
        .map(|c| c.shape.visual_bounding_rect())
        .any(|r| {
            (r.center().y - at.center().y).abs() < MARK
                && r.right() <= at.left() + 0.5
                && r.left() >= at.left() - 2.0 * MARK
        })
}

/// Station colour `t` as drawn in the tests' theme, read in a context of
/// its own so the test's own frames are left as they are.
#[cfg(test)]
pub(in crate::app) fn tape_in(t: Tape) -> Color32 {
    let mut c = Color32::TRANSPARENT;
    let _ = crate::app::tests::themed().run(Default::default(), |ctx| {
        egui::Area::new(egui::Id::new("tape colour")).show(ctx, |ui| c = tape(ui, t));
    });
    c
}

#[cfg(test)]
mod tests {
    use super::super::recording::{inputs, opening};
    use super::super::station_card::MIC_CAPTION;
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

    /// A station's icon is picked by pairing alone (#3258): the stand
    /// with servos once a stand is paired, a mic stand before and after.
    #[test]
    fn a_stations_icon_is_its_paired_stand_else_the_cradle() {
        let mut app = three();
        assert_eq!(app.station_icon(0), theme::Icon::Cradle);
        app.stations[0].stand = Some(crate::app::stand_row::tests::sim_stand(1));
        assert_eq!(app.station_icon(0), theme::Icon::ServoStand);
        app.stations[0].stand = None;
        assert_eq!(app.station_icon(0), theme::Icon::Cradle);
    }

    /// A new station takes the first colour no station has, in tape
    /// order, red late; stations kept before colours take theirs so at
    /// launch. A colour picked is kept, the first station's too while it
    /// is the only one (#3225).
    #[test]
    fn a_new_station_takes_the_first_colour_no_station_has() {
        let mut app = three();
        app.add_station();
        app.stations[0].colour = Some(Tape::Violet);
        app.add_station();
        app.add_station();
        let colours: Vec<Option<Tape>> = app.stations.iter().map(|s| s.colour).collect();
        let want = [Tape::Violet, Tape::Orange, Tape::Blue, Tape::Yellow];
        assert_eq!(colours, want.map(Some));
        // Kept before colours: each in order, skipping what is kept.
        let mut kept = app.settings();
        kept.stations[0].colour = None;
        kept.stations[2].colour = None;
        let mut back = three();
        back.apply_settings(kept);
        let colours: Vec<Option<Tape>> = back.stations.iter().map(|s| s.colour).collect();
        let want = [Tape::Blue, Tape::Orange, Tape::Violet, Tape::Yellow];
        assert_eq!(colours, want.map(Some));
        // The only station, its colour picked, is kept so; left as it
        // was, it is kept in the older keys.
        let kept = |colour: Tape| {
            let mut app = three();
            app.stations[0].colour = Some(colour);
            let kept = app.settings();
            let mut back = three();
            back.apply_settings(kept.clone());
            (kept.stations.len(), back.stations[0].colour)
        };
        assert_eq!(kept(Tape::Blue), (0, Some(Tape::Blue)));
        assert_eq!(kept(Tape::Orange), (1, Some(Tape::Orange)));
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
    /// ringed; the dots sit in its card's header, beside its name (#3225,
    /// #3240).
    #[test]
    fn a_swatch_picks_the_colour_on_its_stations_card() {
        // A swatch's least circle: the picked one's fill.
        const SWATCH_LEAST_R: f32 = SWATCH / 2.0 - SWATCH_RING * 2.0;
        let ctx = themed();
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:a".into());
        app.add_station();
        app.settings_tab = Some(Tab::Stations);
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput { events, ..screen() };
            ctx.run(input, |ctx| app.settings_window(ctx))
        };
        let mut out = frame(&mut app, vec![]);
        for _ in 0..2 {
            out = frame(&mut app, vec![]);
        }
        // Station 2's dots sit level with its header's name, seven of
        // them (no Green, #3273): Violet is the third.
        let name = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Station 2" => Some(t.pos.y),
                _ => None,
            })
            .next()
            .expect("Station 2's name");
        let mut swatches: Vec<egui::Pos2> = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                // A swatch's own circles, not a glyph's small ones such as
                // the headphones button's beside them (#3341).
                egui::Shape::Circle(s)
                    if (s.center.y - name).abs() < 30.0 && s.radius >= SWATCH_LEAST_R =>
                {
                    Some(s.center)
                }
                _ => None,
            })
            .collect();
        swatches.sort_by(|a, b| a.x.total_cmp(&b.x));
        swatches.dedup_by(|a, b| (a.x - b.x).abs() < 1.0);
        let right: Vec<egui::Pos2> = swatches.split_off(swatches.len() - 7);
        assert_eq!(right.len(), 7, "{right:?}");
        // Seven, and no eighth before them on the name's line.
        assert!(
            swatches.last().is_none_or(|s| right[0].x - s.x > 40.0),
            "{swatches:?} {right:?}"
        );
        let at = right[2];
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
        assert_eq!(app.stations[1].colour, Some(Tape::Violet));
    }

    /// No station may be green: a green dot on a tab means it listens
    /// (#3273). A station kept as Green still loads, taking the first
    /// colour no other station has, and keeps that one.
    #[test]
    fn no_station_is_green_and_one_kept_green_takes_a_free_colour() {
        assert!(!Tape::ALL.contains(&Tape::Green));
        assert_eq!(Tape::ALL.len(), 7);
        let mut app = three();
        app.add_station();
        app.add_station();
        let mut kept = app.settings();
        assert_eq!(kept.stations.len(), 3);
        kept.stations[0].colour = Some(Tape::Green);
        let json = serde_json::to_string(&kept).unwrap();
        assert!(json.contains("\"green\""), "{json}");
        let mut back = three();
        back.apply_settings(serde_json::from_str(&json).unwrap());
        let colours: Vec<Option<Tape>> = back.stations.iter().map(|s| s.colour).collect();
        // Blue, the first the other two don't have.
        assert_eq!(colours, [Tape::Blue, Tape::Orange, Tape::Violet].map(Some));
        assert_eq!(back.settings().stations[0].colour, Some(Tape::Blue));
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

    /// The app as it opens on Linux, its inputs not listed yet: a sound
    /// server's entry `server`, then the microphones `named`, and one
    /// station on microphone `on`.
    fn opened_on(server: &str, named: &[&str], on: Option<&str>) -> TimegrapherApp {
        let like = three().bench.recording.devices.remove(0);
        let ids = std::iter::once(&server).chain(named);
        let listed = ids.map(|id| InputDevice {
            id: id.to_string(),
            ..like.clone()
        });
        inputs::PLUGGED_IN.set(listed.collect());
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.devices_listed = false;
        app.bench.recording.device = on.map(str::to_string);
        app
    }

    /// The sound server's entry on Linux may be the microphone another
    /// station has: Add Station lists the inputs and takes one listed by
    /// name, or none, and the sound server's only where none is listed by
    /// name (#4370, #4376).
    #[test]
    fn add_station_takes_no_system_default_beside_a_microphone_by_name() {
        let (a, b) = ("alsa:hw:CARD=A,DEV=0", "alsa:hw:CARD=B,DEV=0");
        let added = |mut app: TimegrapherApp| -> Vec<Option<String>> {
            app.add_station();
            app.add_station();
            (0..3)
                .map(|i| app.station_mic(i).map(str::to_string))
                .collect()
        };
        let some = |id: &str| Some(id.to_string());
        for server in ["alsa:default", "alsa:pipewire", "alsa:pulse"] {
            let mics = added(opened_on(server, &[a, b], Some(a)));
            assert_eq!(mics, [some(a), some(b), None]);
            // The first station of a fresh install takes the system
            // default, and a kept one stays on it.
            for on in [None, Some(server)] {
                let mics = added(opened_on(server, &[a, b], on));
                assert_eq!(mics, [some(server), some(a), some(b)]);
            }
            // Station 1's is listed only under Show Every Input.
            let mut app = opened_on(server, &[], Some(a));
            app.bench.recording.devices = inputs::list().unwrap();
            app.bench.recording.devices_listed = true;
            assert_eq!(added(app), [some(a), some(server), None]);
        }
    }

    /// Listen on a station with none picked, beside another, asks for its
    /// microphone and opens nothing; once the inputs are listed it has one
    /// that is free. The only station listens to the system default (#4376).
    #[test]
    fn listen_with_no_microphone_picked_asks_for_it_beside_other_stations() {
        let (server, a, b) = (
            "alsa:default",
            "alsa:hw:CARD=A,DEV=0",
            "alsa:hw:CARD=B,DEV=0",
        );
        let asks = "Pick Station 2's microphone in Settings › Stations.";
        for (named, listed, opens) in [
            (&[a, b][..], false, None),
            (&[a], true, None),
            (&[a, b], true, Some(b)),
        ] {
            let mut app = opened_on(server, named, Some(a));
            app.add_station_on(None);
            app.show_station(1);
            if listed {
                app.ensure_devices();
            }
            assert_eq!(app.listen_refused().is_some(), opens.is_none());
            assert_eq!(app.station_busy(1).is_some(), opens.is_none());
            app.start_microphone();
            assert_eq!(inputs::ASKED.take().as_deref(), opens);
            let said = app.message.map(|m| m.0);
            assert_eq!(said.as_deref() == Some(asks), opens.is_none(), "{said:?}");
        }
        let mut app = opened_on(server, &[a], None);
        app.start_microphone();
        assert_eq!(inputs::ASKED.take().as_deref(), Some(server));
        // None listed at all: the system's own choice is tried, as ever.
        inputs::PLUGGED_IN.take();
        app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.devices_listed = true;
        assert_eq!(app.listen_refused(), None);
    }

    /// The microphone unplugged while it opens, and none free: the opening
    /// is let go and the station asks for one (#4376).
    #[test]
    fn a_microphone_gone_as_it_opens_never_gives_way_to_the_system_default() {
        let (a, b) = ("alsa:hw:CARD=A,DEV=0", "alsa:hw:CARD=B,DEV=0");
        let mut app = opened_on("alsa:default", &[a, b], Some(a));
        app.add_station();
        app.show_station(1);
        opening::HOLD_OPEN.set(true);
        app.start_microphone();
        assert!(app.opening_input());
        let left = |d: &InputDevice| d.id != b;
        inputs::PLUGGED_IN.with_borrow_mut(|l| l.retain(left));
        app.rescan();
        app.open_the_pick();
        assert!(!app.opening_input());
        assert_eq!(inputs::ASKED.take(), None);
        let said = app.message.map(|m| m.0);
        let asks = "Pick Station 2's microphone in Settings › Stations.";
        assert_eq!(said.as_deref(), Some(asks));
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

    /// With every other microphone taken, a station whose own is unplugged
    /// still names it, not "Choose a Microphone" (#3456).
    #[test]
    fn listing_leaves_a_station_its_microphone_when_the_rest_are_taken() {
        let mut app = three();
        app.bench.recording.device = Some("coreaudio:gone".into());
        for (n, id) in [(2, "coreaudio:a"), (3, "coreaudio:b"), (4, "coreaudio:c")] {
            app.stations.push(Station {
                mic: Some(id.into()),
                ..Station::named(n)
            });
        }
        let devices = app.bench.recording.devices.clone();
        assert_eq!(devices.len(), 3);
        app.inputs_listed(devices);
        let kept = app.bench.recording.device.as_deref();
        assert_eq!(kept, Some("coreaudio:gone"));
        assert!(app.mic_label(0).ends_with("(not connected)"));
    }

    /// A station whose microphone is unplugged listens on another, and
    /// the settings keep its own: plugged in again and listed, it is the
    /// station's again. Another picked meanwhile is kept instead (#4046).
    #[test]
    fn a_station_keeps_its_unplugged_microphone_while_another_stands_in() {
        let own = Some("coreaudio:own".to_string());
        let listed = three().bench.recording.devices;
        let mut with_own = listed.clone();
        with_own.push(InputDevice {
            id: "coreaudio:own".into(),
            ..listed[0].clone()
        });
        let kept = |app: &TimegrapherApp| app.stations_kept()[0].mic.clone();
        for listed_at_start in [true, false] {
            let start = || {
                let mut app = three();
                app.bench.recording.devices_listed = listed_at_start;
                let hearing = app.bench.recording.hearing.kept();
                app.restore_stations(Vec::new(), (own.clone(), true, false), hearing);
                app.inputs_listed(listed.clone());
                app
            };
            let mut app = start();
            let stands_in = app.bench.recording.device.clone();
            assert!(listed.iter().any(|d| Some(&d.id) == stands_in.as_ref()));
            assert_eq!(kept(&app), own);
            app.inputs_listed(Vec::new());
            app.inputs_listed(listed.clone());
            app.inputs_listed(listed[1..].to_vec());
            assert_ne!(app.bench.recording.device, stands_in);
            assert_eq!(kept(&app), own, "unplugged in turn");
            assert!(
                app.mic_held_by("coreaudio:own", 1).is_some(),
                "still its own"
            );
            // Plugged in as the station listens: not changed under it.
            let base = std::env::temp_dir().join(format!("otg-own-mic-{}", std::process::id()));
            let tx = crate::app::tests::queued_capture(&mut app, &base);
            let listening_on = app.bench.recording.device.clone();
            app.inputs_listed(with_own.clone());
            assert_eq!(app.bench.recording.device, listening_on);
            // Nor is it a new station's, every other one taken.
            app.bench
                .recording
                .devices
                .retain(|d| Some(&d.id) == own.as_ref() || Some(&d.id) == listening_on.as_ref());
            app.add_station();
            assert_eq!(app.stations_kept()[1].mic, None);
            app.stations.truncate(1);
            app.bench.recording.capture = None;
            drop(tx);
            let _ = std::fs::remove_dir_all(base);
            app.inputs_listed(with_own.clone());
            assert_eq!(
                (app.bench.recording.device.clone(), kept(&app)),
                (own.clone(), own.clone())
            );
            let mut app = start();
            let picked = Some("coreaudio:c".to_string());
            assert_ne!(picked, app.bench.recording.device);
            app.bench.recording.device.clone_from(&picked);
            app.inputs_listed(with_own.clone());
            assert_eq!(
                (app.bench.recording.device.clone(), kept(&app)),
                (picked.clone(), picked)
            );
        }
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
        // The bench's, gone, the same; before listing, named.
        app.bench.recording.device = Some("coreaudio:gone".into());
        assert_eq!(app.mic_label(0), "The Microphone Used Last (not connected)");
        app.bench.recording.devices_listed = false;
        assert_eq!(app.mic_label(0), "The Microphone Used Last");
        app.stations[1].mic = Some("alsa:hw:CARD=Gone,DEV=0".into());
        assert_eq!(app.mic_label(1), "hw:CARD=Gone,DEV=0");
        // Kept by a USB port with nothing in it: never the port (#4066).
        app.stations[1].mic = Some("alsa:usb:99-9.9,DEV=0".into());
        assert_eq!(app.mic_label(1), "The Microphone Kept");
        app.bench.recording.devices_listed = true;
        assert_eq!(app.mic_label(1), "The Microphone Kept (not connected)");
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

    /// The page: the bench's station, Add Station adding a card of its
    /// own with Remove Station, each card with its own Level, and Remove
    /// taking the card away.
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
        // The last of those words: Station 2's Remove, as Station 1's
        // tab is open and its Remove greyed (#3240).
        let click = |out: &egui::FullOutput, words: &str| {
            let at = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == words => {
                        Some(t.pos + Vec2::new(4.0, 4.0))
                    }
                    _ => None,
                })
                .next_back()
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
        assert_eq!(text.lines().filter(|l| *l == "Level").count(), 2, "{text}");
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
