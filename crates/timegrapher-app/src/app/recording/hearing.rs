//! Hearing the microphone on headphones, as on a bench timegrapher
//! (#2236): the Listen card's headphones icon switches it, and Settings >
//! General > Headphones picks the output and the volume. Core holds the
//! sound path ([`timegrapher_core::hearing`], `capture::hear`); the app
//! only starts it, stops it and sets its volume. Nothing here changes what
//! is measured.
//!
//! As with the inputs ([`super::inputs`]), the app's own tests never reach
//! the computer's sound system: in tests the outputs are two made up, and
//! hearing opens on none, refused when a test asks ([`REFUSE`]).

use crate::away::Away;
use std::collections::BTreeMap;
use timegrapher_core::capture::{self, output_choices, Capture, InputChoice, OutputDevice};

/// The microphone heard on an output.
#[cfg(not(test))]
pub(in crate::app) use timegrapher_core::capture::Hearing;

/// Every output the system offers, the default first.
#[cfg(not(test))]
fn outputs() -> Result<Vec<OutputDevice>, String> {
    timegrapher_core::capture::outputs()
}

/// Start hearing `c` at `volume` on the output `output` (the system's
/// own when none), off the frame: opening an output can take the sound
/// system seconds (#2698).
#[cfg(not(test))]
fn hear_away(c: &Capture, output: Option<String>, volume: f32) -> Result<HearAway, String> {
    let ear = c.ear(volume)?;
    Ok(Away::run("open output", move || {
        timegrapher_core::capture::hear(ear, output.as_deref())
    }))
}

#[cfg(test)]
thread_local! {
    /// Why the next output a test opens is refused, when it says.
    pub(in crate::app) static REFUSE: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    /// The USB sound cards a test has plugged in, by id.
    static CARDS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// How many listings of the outputs a test has started.
    pub(in crate::app) static LISTINGS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
    /// How many outputs a test has opened on a microphone.
    pub(in crate::app) static OPENS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// A test's stand-in for the microphone heard: its output and volume.
#[cfg(test)]
pub(in crate::app) struct Hearing {
    output: OutputDevice,
    pub(in crate::app) volume: std::cell::Cell<f32>,
}

#[cfg(test)]
impl Hearing {
    pub(in crate::app) fn set_volume(&self, volume: f32) {
        self.volume.set(volume);
    }

    pub(in crate::app) fn output(&self) -> &OutputDevice {
        &self.output
    }
}

/// Two outputs, the speakers the system's own, and the [`CARDS`].
#[cfg(test)]
fn outputs() -> Result<Vec<OutputDevice>, String> {
    let output = |id: &str, name: &str, is_default| OutputDevice {
        id: id.into(),
        name: name.into(),
        is_default,
    };
    let mut all = vec![
        output("speakers", "Built-in Speakers", true),
        output("phones", "External Headphones", false),
    ];
    let card = |id: &String| output(id, "USB PnP Sound Device", false);
    CARDS.with_borrow(|cards| all.extend(cards.iter().map(card)));
    Ok(all)
}

#[cfg(test)]
fn hear_away(_c: &Capture, output: Option<String>, volume: f32) -> Result<HearAway, String> {
    if let Some(why) = REFUSE.with(|r| r.borrow_mut().take()) {
        return Ok(Away::answered(Err(why)));
    }
    let listed = outputs()?;
    // By its USB port, as core's `find_output`.
    let output = output.map(|id| super::inputs::card_id(&id).unwrap_or(id));
    let found = listed
        .into_iter()
        .find(|o| output.as_ref().map_or(o.is_default, |id| &o.id == id))
        .ok_or("no sound output found")?;
    OPENS.with(|n| n.set(n.get() + 1));
    Ok(Away::answered(Ok(Hearing {
        output: found,
        volume: std::cell::Cell::new(volume),
    })))
}

type HearAway = Away<Result<Hearing, String>>;

/// Where hearing stands.
enum Running {
    /// The outputs being listed again, for where they are plugged in now.
    Listing,
    /// The output being opened.
    Opening(HearAway),
    Playing(Hearing),
}

/// The headphones icon, the output and volume chosen, and the sound heard.
pub(in crate::app) struct Headphones {
    /// The headphones icon is on: hearing runs whenever a microphone is
    /// listening. Off each time the app starts; never turned on by itself.
    pub(in crate::app) on: bool,
    /// The output picked in Settings, by where it is plugged in
    /// ([`kept_id`](super::inputs::kept_id)): Linux gives a USB card's
    /// name to its twin when they are plugged in again in another order
    /// (#4170). None is the system's own.
    pub(in crate::app) output: Option<String>,
    /// Its card by name, to find it by in another USB port. None once
    /// another card listed can have that name: then it is never guessed.
    card: Option<String>,
    /// How loud, 0 to 1.
    pub(in crate::app) volume: f32,
    /// The outputs as last listed, and their listing under way.
    pub(in crate::app) outputs: Vec<OutputDevice>,
    /// Where those are plugged in, each its id and what it is kept by.
    ports: Vec<(String, String)>,
    /// The card in each USB port just listed, for the settings to keep
    /// ([`Settings::mic_cards`](crate::settings::Settings::mic_cards)).
    pub(in crate::app) cards: BTreeMap<String, String>,
    listing: Option<Away<Result<Vec<OutputDevice>, String>>>,
    listed: bool,
    /// The Output menu was open last frame.
    menu_open: bool,
    /// The last pass that drew Settings > General > Headphones.
    group_pass: u64,
    running: Option<Running>,
    /// Where what is heard comes from ([`Self::hear_from`]).
    from: Option<Heard>,
}

/// Where the headphones' sound comes from (#3258): a bench's microphone,
/// by its tab, or a station card's own while Settings › Stations is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Heard {
    Bench(usize),
    Card(usize),
}

impl Default for Headphones {
    fn default() -> Self {
        Self {
            on: false,
            output: None,
            card: None,
            volume: crate::app::HEARING_VOLUME,
            outputs: Vec::new(),
            ports: Vec::new(),
            cards: BTreeMap::new(),
            listing: None,
            listed: false,
            menu_open: false,
            group_pass: 0,
            running: None,
            from: None,
        }
    }
}

impl Headphones {
    /// List the outputs off the frame, once, for their names; again when
    /// `again`.
    pub(in crate::app) fn list_outputs(&mut self, again: bool) {
        if self.listing.is_some() || (self.listed && !again) {
            return;
        }
        self.listed = true;
        #[cfg(not(test))]
        {
            self.listing = Some(Away::run("list outputs", outputs));
        }
        #[cfg(test)]
        {
            LISTINGS.with(|n| n.set(n.get() + 1));
            self.listing = Some(Away::answered(outputs()));
        }
    }

    /// The Output menu is `open` this frame: the outputs are listed again
    /// as it opens, for one plugged in since, and not on each frame it
    /// stays open (Trevor 230 on #2863).
    pub(in crate::app) fn menu_shown(&mut self, open: bool) {
        if open && !self.menu_open {
            self.list_outputs(true);
        }
        self.menu_open = open;
    }

    /// Settings > General > Headphones is drawn in `pass`: the outputs are
    /// listed again as it comes on show.
    pub(in crate::app) fn group_shown(&mut self, pass: u64) {
        self.list_outputs(pass > self.group_pass + 1);
        self.group_pass = pass;
    }

    /// The output and volume as the settings keep them.
    pub(in crate::app) fn kept(&self) -> crate::settings::HearingSettings {
        crate::settings::HearingSettings {
            hearing_output: self.output.clone(),
            hearing_card: self.card.clone(),
            hearing_volume: self.volume,
        }
    }

    /// The output and volume kept from the last run; the icon stays off,
    /// as it is each time the app starts.
    pub(in crate::app) fn restore(&mut self, kept: crate::settings::HearingSettings) {
        self.output = kept.hearing_output;
        self.card = kept.hearing_card;
        self.volume = kept.hearing_volume.clamp(0.0, 1.0);
    }

    /// The outputs worth offering, by core's rule for the inputs too
    /// ([`output_choices`]), as last listed: the system's own first.
    fn offered(&self) -> Vec<InputChoice> {
        output_choices(&self.outputs)
    }

    /// What the listed output `id` is kept by.
    fn kept_as<'a>(&'a self, id: &'a str) -> &'a str {
        let port = self.ports.iter().find(|(listed, _)| listed == id);
        port.map_or(id, |(_, kept)| kept)
    }

    /// The card in the USB port `kept`, by name, where no other listed can
    /// have that name.
    fn only_card(&self, kept: &str) -> Option<String> {
        let ids: Vec<&str> = self.outputs.iter().map(|o| o.id.as_str()).collect();
        let offered = self.offered().into_iter().map(|c| c.id);
        (offered.into_iter())
            .find(|id| id != kept && self.kept_as(id) == kept)
            .filter(|id| capture::only_card(id, &ids))
    }

    /// The output picked, after a listing: the one in its USB port. One
    /// moved to another port is found by its card's name, if no other card
    /// was ever listed with it that can have that name; one kept by that
    /// name, as before #4170, takes its port.
    fn follow_output(&mut self) {
        let Some(was) = self.output.take() else {
            return;
        };
        let there = self.ports.iter().any(|(_, kept)| *kept == was);
        let mut now = self.kept_as(&was).to_string();
        if !there && capture::kept_by_port(&was) {
            let ids: Vec<&str> = self.outputs.iter().map(|o| o.id.as_str()).collect();
            let card = self.card.take();
            self.card = card.filter(|c| capture::only_card(c, &ids));
            let moved = self.card.as_deref().filter(|c| ids.contains(c));
            now = moved.map_or(now, |c| self.kept_as(c).to_string());
        }
        if now != was || (there && self.card.is_some()) {
            self.card = self.only_card(&now);
        }
        self.output = Some(now);
    }

    /// What the output `id` is called, in the Output menu and the
    /// headphones icon's hover alike: none, the system's own, as core
    /// names the system default ("System default (via PulseAudio)"); one
    /// picked by its entry's words, else its name as listed, else its
    /// id, as when it is unplugged.
    pub(in crate::app) fn output_label(&self, id: Option<&str>) -> String {
        let offered = self.offered();
        let entry = offered
            .iter()
            .find(|c| id.map_or(c.is_default, |id| self.kept_as(&c.id) == id));
        match (entry, id) {
            (Some(c), _) => c.label.clone(),
            (None, None) => "System default".to_string(),
            (None, Some(id)) => self
                .outputs
                .iter()
                .find(|o| self.kept_as(&o.id) == id)
                .map_or_else(|| id.to_string(), |o| o.name.clone()),
        }
    }

    /// The Output menu's entries, by id: the system's own (none), then
    /// each other output offered.
    pub(in crate::app) fn menu(&self) -> Vec<Option<String>> {
        std::iter::once(None)
            .chain(
                self.offered()
                    .into_iter()
                    .filter(|c| !c.is_default)
                    .map(|c| Some(self.kept_as(&c.id).to_string())),
            )
            .collect()
    }

    /// The volume as a whole percent.
    pub(in crate::app) fn percent(&self) -> u32 {
        (self.volume * 100.0).round() as u32
    }

    /// Set the volume, `percent` of the microphone's level, on the sound
    /// heard now too.
    pub(in crate::app) fn set_percent(&mut self, percent: f32) {
        self.volume = (percent / 100.0).clamp(0.0, 1.0);
        if let Some(Running::Playing(h)) = &self.running {
            h.set_volume(self.volume);
        }
    }

    /// Hear on `output` (none, the system's own) from now: the sound
    /// heard now moves to it.
    pub(in crate::app) fn set_output(&mut self, output: Option<String>) {
        if self.output != output {
            self.card = output.as_deref().and_then(|o| self.only_card(o));
            self.output = output;
            self.running = None;
        }
    }

    /// The headphones switched on or off: the Listen card's icon and a
    /// station card's headphones button alike (#3258, #3341).
    pub(in crate::app) fn switch(&mut self) {
        self.on = !self.on;
        crate::applog::info(if self.on {
            "hearing the microphone"
        } else {
            "stopped hearing the microphone"
        });
    }

    /// Hear from `from` from now (#3258): a different source lets go of
    /// what is heard, so the next [`Self::tend`] opens on the new one.
    pub(in crate::app) fn hear_from(&mut self, from: Option<Heard>) {
        if self.from != from {
            self.from = from;
            self.running = None;
        }
    }

    /// Stop hearing what is heard now: its input is going, or another
    /// takes its place. The icon stays as set.
    pub(in crate::app) fn let_go(&mut self) {
        self.running = None;
    }

    /// Whether sound is playing on an output now.
    #[cfg(test)]
    pub(in crate::app) fn playing(&self) -> bool {
        matches!(self.running, Some(Running::Playing(_)))
    }

    /// Take the outputs once listed, and keep hearing as the icon and the
    /// input stand: started on `live`, the microphone listening (none
    /// when it isn't, or the sound is a recording's), while the
    /// icon is on; stopped otherwise. Why hearing failed, when it did:
    /// the icon is then off.
    pub(in crate::app) fn tend(&mut self, live: Option<&Capture>) -> Option<String> {
        if let Some(answer) = self.listing.as_ref().and_then(Away::answer) {
            self.listing = None;
            if let Ok(Ok(list)) = answer {
                let port = |o: &OutputDevice| (o.id.clone(), super::inputs::kept_id(&o.id));
                self.ports = list.iter().map(port).collect();
                self.outputs = list;
                // By name: ALSA lists each card by its number too, which
                // follows plug order.
                let ids = self.offered().into_iter().map(|c| c.id);
                self.cards = ids
                    .map(|id| (self.kept_as(&id).to_string(), id))
                    .filter(|(port, id)| port != id)
                    .collect();
                self.follow_output();
            }
        }
        let Some(c) = live.filter(|_| self.on) else {
            self.running = None;
            return None;
        };
        let failed = match &self.running {
            None => {
                self.list_outputs(true);
                self.running = Some(Running::Listing);
                return self.tend(Some(c));
            }
            Some(Running::Listing) if self.listing.is_some() => None,
            Some(Running::Listing) => match hear_away(c, self.output.clone(), self.volume) {
                Ok(away) => {
                    self.running = Some(Running::Opening(away));
                    return self.tend(Some(c));
                }
                Err(e) => Some(e),
            },
            Some(Running::Opening(away)) => match away.answer().map(|r| r.and_then(|r| r)) {
                Some(Ok(h)) => {
                    h.set_volume(self.volume);
                    self.running = Some(Running::Playing(h));
                    None
                }
                Some(Err(e)) => Some(e),
                None => None,
            },
            Some(Running::Playing(_)) => None,
        };
        if failed.is_some() {
            self.on = false;
            self.running = None;
        }
        failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::listen_card::hearing_hint;
    use crate::app::tests::{painted_text, queued_capture};
    use crate::app::{Input, TimegrapherApp, LISTEN_BUTTON};
    use crate::theme;
    use eframe::egui;

    /// A context with the app's styles, its hovers shown at once.
    fn ctx() -> egui::Context {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        ctx
    }

    /// The centre of the `n`th button on the Listen card's row, from 0.
    fn button(n: usize) -> egui::Pos2 {
        let x = 8.0 + n as f32 * (LISTEN_BUTTON + 8.0) + LISTEN_BUTTON / 2.0;
        egui::pos2(x, 8.0 + LISTEN_BUTTON / 2.0)
    }

    /// The Listen card's buttons drawn with the pointer at `at`, clicked
    /// there when `click`, as the window draws them: the app tended first.
    /// A fresh window each time, so a hover isn't held back by a click
    /// before it.
    fn card(app: &mut TimegrapherApp, at: egui::Pos2, click: bool) -> String {
        let ctx = ctx();
        let mut events = Vec::new();
        if click {
            for pressed in [true, false] {
                events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
        }
        let mut text = String::new();
        let moved = vec![egui::Event::PointerMoved(at)];
        for events in [moved, events, Vec::new(), Vec::new()] {
            app.tend_hearing();
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.listen_buttons(ui, false));
            });
            text = painted_text(&out);
        }
        app.tend_hearing();
        text
    }

    /// The hovers, whole, with the output's name as the system gives it
    /// and the volume filled in; the speakers' warning only while off.
    #[test]
    fn the_headphones_hovers_name_the_output_and_the_volume() {
        assert_eq!(
            hearing_hint(false, false, "External Headphones", 40),
            "Hear the microphone on External Headphones, at 40%. Speakers near the \
             microphone are heard too: use headphones."
        );
        assert_eq!(
            hearing_hint(true, true, "External Headphones", 65),
            "Hearing the microphone on External Headphones, at 65%. Click to stop."
        );
        assert_eq!(
            hearing_hint(true, false, "External Headphones", 65),
            "You'll hear the microphone on External Headphones, at 65%, when you listen. \
             Click to turn it off."
        );
    }

    /// Before Listen, the headphones are the second icon, after Listen
    /// (Save is Quick Listen's once it listens), their hover naming the system's own output at the volume
    /// set; on a recording opened they aren't there.
    #[test]
    fn the_headphones_show_with_a_microphone_and_not_on_a_recording_opened() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        assert!(app.listen_icons().headphones);
        let text = card(&mut app, button(1), false);
        assert!(
            text.contains(&hearing_hint(
                false,
                false,
                "Built-in Speakers (default)",
                40
            )),
            "{text}"
        );
        app.bench.recording.input = Input::File;
        app.bench.session.analysed();
        assert!(!app.listen_icons().headphones);
        for n in 0..3 {
            let text = card(&mut app, button(n), false);
            assert!(!text.contains("Hear the microphone"), "{text}");
        }
    }

    /// A click on the icon hears the microphone listening, on the output
    /// picked and at the volume set, and the icon shows picked; a second
    /// click stops it. Turned on before Listen, it waits for the
    /// microphone, and it stays on from one take to the next.
    #[test]
    fn a_click_hears_the_microphone_and_another_stops_it() {
        let base = std::env::temp_dir().join(format!("tg-app-hearing-{}", std::process::id()));
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench
            .recording
            .hearing
            .set_output(Some("phones".into()));
        app.bench.recording.hearing.set_percent(65.0);
        // Before Listen: on, but nothing heard yet.
        card(&mut app, button(1), true);
        assert!(app.bench.recording.hearing.on);
        assert!(!app.bench.recording.hearing.playing());
        // The hover says when it will be heard.
        let later = "You'll hear the microphone on External Headphones, at 65%, when you \
                     listen. Click to turn it off.";
        let text = card(&mut app, button(1), false);
        assert!(text.contains(later), "{text}");
        // Listening: heard, the icon (now second, after Stop) picked.
        app.bench.session.listen();
        let _tx = queued_capture(&mut app, &base);
        let text = card(&mut app, button(1), false);
        assert!(app.bench.recording.hearing.playing());
        assert!(
            text.contains(&hearing_hint(true, true, "External Headphones", 65)),
            "{text}"
        );
        match &app.bench.recording.hearing.running {
            Some(Running::Playing(h)) => {
                assert_eq!(h.output().id, "phones");
                assert_eq!(h.volume.get(), 0.65);
            }
            _ => panic!("not playing"),
        }
        // The volume moves what is heard now.
        app.bench.recording.hearing.set_percent(20.0);
        match &app.bench.recording.hearing.running {
            Some(Running::Playing(h)) => assert_eq!(h.volume.get(), 0.2),
            _ => panic!("not playing"),
        }
        // Stopped listening: nothing heard, the icon still on.
        app.bench.recording.capture = None;
        let text = card(&mut app, button(1), false);
        assert!(app.bench.recording.hearing.on);
        assert!(!app.bench.recording.hearing.playing());
        let after = "You'll hear the microphone on External Headphones, at 20%, when you \
                     listen. Click to turn it off.";
        assert!(text.contains(after), "{text}");
        // The next take is heard again; a click stops it.
        let _tx = queued_capture(&mut app, &base);
        card(&mut app, button(1), false);
        assert!(app.bench.recording.hearing.playing());
        card(&mut app, button(1), true);
        assert!(!app.bench.recording.hearing.on);
        assert!(!app.bench.recording.hearing.playing());
        app.bench.recording.capture = None;
        let _ = std::fs::remove_dir_all(&base);
    }

    /// An output that won't open says why on the status line and turns
    /// the icon off; no dialog.
    #[test]
    fn an_output_that_wont_open_says_so_and_turns_the_icon_off() {
        let base = std::env::temp_dir().join(format!("tg-app-hearing-no-{}", std::process::id()));
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.session.listen();
        let _tx = queued_capture(&mut app, &base);
        REFUSE.with(|r| *r.borrow_mut() = Some("no sound output found".into()));
        card(&mut app, button(1), true);
        assert!(!app.bench.recording.hearing.on);
        assert!(!app.bench.recording.hearing.playing());
        assert_eq!(
            app.message,
            Some((
                "Can't hear the microphone: no sound output found".to_string(),
                true
            ))
        );
        assert!(app.confirm.is_none());
        app.bench.recording.capture = None;
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Settings › General › Headphones (#3240): its rows and captions, the Output
    /// menu showing the system's own by its name, and the volume as set.
    #[test]
    fn settings_hearing_names_the_output_and_the_volume() {
        let ctx = ctx();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let mut text = String::new();
        for _ in 0..3 {
            app.tend_hearing();
            let out = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.hearing_group(ui));
            });
            text = painted_text(&out);
        }
        for words in [
            "Headphones",
            "Output",
            "You hear the station on show.",
            "Volume",
            "How loud you hear it. The readings don't change.",
            "Built-in Speakers (default)",
            "40%",
        ] {
            assert!(text.lines().any(|l| l == words), "{words}: {text}");
        }
        let h = &app.bench.recording.hearing;
        assert_eq!(h.output_label(Some("phones")), "External Headphones");
        assert_eq!(h.output_label(None), "Built-in Speakers (default)");
        assert_eq!(h.menu(), [None, Some("phones".to_string())]);
    }

    /// An output picked and since unplugged is named the same way in the
    /// icon's hover and the Output menu: by its id, as the system no
    /// longer lists it (Trevor 230 on #2863).
    #[test]
    fn an_output_unplugged_is_named_alike_in_the_hover_and_the_menu() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench
            .recording
            .hearing
            .set_output(Some("usb-phones".into()));
        let text = card(&mut app, button(1), false);
        let menu = app.bench.recording.hearing.output_label(Some("usb-phones"));
        assert_eq!(menu, "usb-phones");
        assert!(
            text.contains(
                "Hear the microphone on usb-phones, at 40%. Speakers near the microphone \
                 are heard too: use headphones."
            ),
            "{text}"
        );
    }

    /// On Linux the Output menu offers what the Microphone menu would: the
    /// system default, named alike, and no ALSA plugin such as "Discard
    /// all samples", which plays nothing heard (Walter 144 on #2863).
    #[test]
    fn the_output_menu_offers_no_alsa_plugins() {
        let mut h = Headphones::default();
        let out = |id: &str, name: &str, is_default| OutputDevice {
            id: id.into(),
            name: name.into(),
            is_default,
        };
        h.outputs = vec![
            out(
                "alsa:default",
                "Playback/recording through the PulseAudio sound server",
                true,
            ),
            out(
                "alsa:null",
                "Discard all samples (playback) or generate zero samples (capture)",
                false,
            ),
            out("alsa:jack", "JACK Audio Connection Kit", false),
            out("alsa:pulse", "PulseAudio Sound Server", false),
            out(
                "alsa:hw:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC897 Analog",
                false,
            ),
        ];
        let labels: Vec<String> = h
            .menu()
            .iter()
            .map(|id| h.output_label(id.as_deref()))
            .collect();
        assert_eq!(
            labels,
            [
                "System default (via PulseAudio)",
                "HDA Intel PCH, ALC897 Analog (direct)"
            ]
        );
    }

    /// Two sound cards alike are plugged in again in the other order: the
    /// output picked is still the one in its USB port, under its name now,
    /// and one kept by its card's name before #4170 takes its port.
    #[test]
    fn the_output_picked_is_the_one_in_its_usb_port() {
        use crate::app::recording::inputs::PORTS;
        let card = |n: usize| format!("alsa:hw:CARD={n},DEV=0");
        let port = |n: usize| format!("alsa:usb:1-2.{n},DEV=0");
        let listed = |h: &mut Headphones, ports: [usize; 2]| {
            PORTS.set(vec![(card(0), port(ports[0])), (card(1), port(ports[1]))]);
            let out = |n: usize| OutputDevice {
                id: card(n),
                name: "USB PnP Sound Device".into(),
                is_default: false,
            };
            h.listing = Some(Away::answered(Ok(vec![out(0), out(1)])));
            h.tend(None);
        };
        let mut h = Headphones::default();
        listed(&mut h, [1, 2]);
        let picked = h.menu()[1].clone();
        assert_eq!(picked, Some(port(1)));
        h.set_output(picked);
        let first = h.output_label(h.output.as_deref());
        listed(&mut h, [2, 1]);
        assert_eq!(h.output, Some(port(1)));
        assert!(h.menu().contains(&h.output), "marked in the menu");
        let now = h.output_label(h.output.as_deref());
        assert_ne!(now, first);
        assert!(now.contains("(1, direct)"), "{now}");
        let mut old = Headphones::default();
        old.restore(crate::settings::HearingSettings {
            hearing_output: Some(card(1)),
            ..h.kept()
        });
        listed(&mut old, [1, 2]);
        assert_eq!(old.kept().hearing_output, Some(port(2)));
    }

    /// Only these USB cards plugged in, each its name and its port.
    fn plug(cards: &[(&str, usize)]) {
        let id = |card: &str| format!("alsa:hw:CARD={card},DEV=0");
        let port = |(card, n): &(&str, usize)| (id(card), format!("alsa:usb:1-{n},DEV=0"));
        CARDS.set(cards.iter().map(|(card, _)| id(card)).collect());
        crate::app::recording::inputs::PORTS.set(cards.iter().map(port).collect());
    }

    /// The headphones on the output in USB port 2, picked with `cards` in,
    /// then restarted.
    fn picked(cards: &[(&str, usize)]) -> Headphones {
        plug(cards);
        let mut h = Headphones::default();
        h.list_outputs(false);
        h.tend(None);
        h.set_output(Some("alsa:usb:1-2,DEV=0".into()));
        let mut back = Headphones::default();
        back.restore(h.kept());
        back
    }

    /// Where the output picked is after a listing with `cards` in.
    fn then(h: &mut Headphones, cards: &[(&str, usize)]) -> String {
        plug(cards);
        h.list_outputs(true);
        h.tend(None);
        h.output.clone().unwrap()
    }

    /// One USB card moved to another port is still the output picked, and
    /// moved again; its entry is marked in the menu (Walter 307 on #4283).
    #[test]
    fn an_output_moved_to_another_port_is_found_by_its_card() {
        let mut h = picked(&[("Device", 2)]);
        for (cards, port) in [
            (&[("Device", 4)][..], 4),
            (&[], 4),
            (&[("Device", 3), ("PCH", 9)], 3),
        ] {
            assert_eq!(then(&mut h, cards), format!("alsa:usb:1-{port},DEV=0"));
            assert_eq!(h.menu().contains(&h.output), !cards.is_empty());
        }
    }

    /// The output picked is out, and its twin has its name now: the twin
    /// is never taken for it, whenever the two were listed together, or
    /// the twin alone under its own name.
    #[test]
    fn a_twin_with_the_picked_outputs_name_is_not_it() {
        let (own, twin) = (("Device", 2), ("Device_1", 3));
        let mut with_twin = picked(&[own, twin]);
        let mut twin_later = picked(&[own]);
        then(&mut twin_later, &[own, twin]);
        then(&mut twin_later, &[own]);
        let mut twin_alone = picked(&[own]);
        then(&mut twin_alone, &[twin]);
        for h in [&mut with_twin, &mut twin_later, &mut twin_alone] {
            assert_eq!(then(h, &[("Device", 3)]), "alsa:usb:1-2,DEV=0");
            assert!(!h.menu().contains(&h.output));
        }
    }

    /// Two cards alike swap names with the app open: the hover names the
    /// one that plays once the headphones are on, and Settings > General
    /// as it comes on show (Walter 307 on #4283).
    #[test]
    fn an_output_is_named_as_its_card_is_called_now() {
        let base = std::env::temp_dir().join(format!("otg-hear-swap-{}", std::process::id()));
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.session.listen();
        let _tx = queued_capture(&mut app, &base);
        app.bench.recording.hearing = picked(&[("Device", 2), ("Device_1", 3)]);
        let away = egui::pos2(300.0, 300.0);
        card(&mut app, away, false);
        let label = |app: &TimegrapherApp| {
            let h = &app.bench.recording.hearing;
            h.output_label(h.output.as_deref())
        };
        assert!(label(&app).contains("(Device, direct)"), "{}", label(&app));
        plug(&[("Device", 3), ("Device_1", 2)]);
        app.bench.recording.hearing.switch();
        app.tend_hearing();
        assert!(app.bench.recording.hearing.playing());
        assert!(
            label(&app).contains("(Device_1, direct)"),
            "{}",
            label(&app)
        );
        plug(&[("Device", 2), ("Device_1", 3)]);
        for (pass, name) in [(1, "Device_1"), (2, "Device_1"), (9, "Device")] {
            app.bench.recording.hearing.group_shown(pass);
            app.tend_hearing();
            let named = label(&app);
            assert!(named.contains(&format!("({name}, direct)")), "{named}");
        }
        let _ = std::fs::remove_dir_all(base);
    }

    /// The card last seen in the picked output's port is kept for v1.2,
    /// though unplugged at Quit (Felix 97 on #4283).
    #[test]
    fn the_card_last_seen_in_an_outputs_port_is_kept() {
        use crate::app::recording::inputs::PORTS;
        let (card, port) = ("alsa:hw:CARD=DAC,DEV=0", "alsa:usb:1-2.3,DEV=0");
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let list = |app: &mut TimegrapherApp, there: bool| {
            // Listed by its name, then by its number, as cpal does.
            let ids = [card, "alsa:hw:CARD=2,DEV=0"];
            let ids = if there { &ids[..] } else { &[] };
            PORTS.set(ids.iter().map(|i| (i.to_string(), port.into())).collect());
            let dac = |id: &&str| OutputDevice {
                id: id.to_string(),
                name: "USB DAC".into(),
                is_default: false,
            };
            let listed = ids.iter().map(dac).collect();
            app.bench.recording.hearing.listing = Some(Away::answered(Ok(listed)));
            app.tend_hearing();
        };
        list(&mut app, true);
        app.bench.recording.hearing.set_output(Some(port.into()));
        list(&mut app, false);
        let kept = app.settings();
        assert_eq!(kept.hearing.hearing_output.as_deref(), Some(port));
        assert_eq!(kept.mic_cards, BTreeMap::from([(port.into(), card.into())]));
    }

    /// The outputs are listed again as the Output menu opens, once, not on
    /// each frame it stays open (Trevor 230 on #2863).
    #[test]
    fn the_output_menu_lists_the_outputs_once_as_it_opens() {
        let mut h = Headphones::default();
        let listings = || LISTINGS.with(std::cell::Cell::get);
        let before = listings();
        for _ in 0..5 {
            h.menu_shown(true);
            h.tend(None);
        }
        assert_eq!(listings(), before + 1);
        h.menu_shown(false);
        h.tend(None);
        assert_eq!(listings(), before + 1);
        for _ in 0..5 {
            h.menu_shown(true);
            h.tend(None);
        }
        assert_eq!(listings(), before + 2);
    }

    /// A long output name, longer than the menu is wide, is drawn whole
    /// in Settings > Stations at 800, never cut with "…" (Hugh 115 on
    /// #2863).
    #[test]
    fn a_long_output_name_is_drawn_whole_at_800() {
        let long = "Playback/recording through the PulseAudio sound server, on the \
                    computer's built-in analogue stereo output, headphone jack at the front";
        let ctx = ctx();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.hearing.list_outputs(false);
        app.tend_hearing();
        app.bench.recording.hearing.outputs = vec![OutputDevice {
            id: "default".into(),
            name: long.into(),
            is_default: true,
        }];
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut out = None;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_max_width(300.0);
                    app.hearing_group(ui);
                });
            }));
        }
        // What is drawn, glyph by glyph, its rows joined: a cut row
        // would end in "…".
        let drawn: Vec<String> = out
            .expect("drawn")
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(
                    t.galley
                        .rows
                        .iter()
                        .flat_map(|r| r.row.glyphs.iter().map(|g| g.chr))
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect();
        let bare = |s: &str| s.split_whitespace().collect::<String>();
        let want = bare(&format!("{long} (default)"));
        assert!(drawn.iter().any(|d| bare(d) == want), "{drawn:?}");
        assert!(!drawn.iter().any(|d| d.contains('…')), "{drawn:?}");
    }

    /// The output and the volume are kept with the app's settings; the
    /// icon is off each time the app starts.
    #[test]
    fn the_output_and_volume_are_kept_and_the_icon_starts_off() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        assert_eq!(app.bench.recording.hearing.percent(), 40);
        app.bench
            .recording
            .hearing
            .set_output(Some("phones".into()));
        app.bench.recording.hearing.set_percent(70.0);
        app.bench.recording.hearing.on = true;
        let kept = app.settings();
        let mut again = TimegrapherApp::with_devices(Vec::new(), None);
        again.apply_settings(kept);
        let h = &again.bench.recording.hearing;
        assert_eq!(h.output.as_deref(), Some("phones"));
        assert_eq!(h.percent(), 70);
        assert!(!h.on);
    }
}
