//! Hearing the microphone on headphones, as on a bench timegrapher
//! (#2236): the Listen card's headphones icon switches it, and Settings >
//! Microphone > Hearing picks the output and the volume. Core holds the
//! sound path ([`timegrapher_core::hearing`], `capture::hear`); the app
//! only starts it, stops it and sets its volume. Nothing here changes what
//! is measured.
//!
//! As with the inputs ([`super::inputs`]), the app's own tests never reach
//! the computer's sound system: in tests the outputs are two made up, and
//! hearing opens on none, refused when a test asks ([`REFUSE`]).

use crate::away::Away;
use timegrapher_core::capture::{Capture, OutputDevice};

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

/// Two outputs, the speakers the system's own.
#[cfg(test)]
fn outputs() -> Result<Vec<OutputDevice>, String> {
    let output = |id: &str, name: &str, is_default| OutputDevice {
        id: id.into(),
        name: name.into(),
        is_default,
    };
    Ok(vec![
        output("speakers", "Built-in Speakers", true),
        output("phones", "External Headphones", false),
    ])
}

#[cfg(test)]
fn hear_away(_c: &Capture, output: Option<String>, volume: f32) -> Result<HearAway, String> {
    if let Some(why) = REFUSE.with(|r| r.borrow_mut().take()) {
        return Ok(Away::answered(Err(why)));
    }
    let listed = outputs()?;
    let found = listed
        .into_iter()
        .find(|o| output.as_ref().map_or(o.is_default, |id| &o.id == id))
        .ok_or("no sound output found")?;
    Ok(Away::answered(Ok(Hearing {
        output: found,
        volume: std::cell::Cell::new(volume),
    })))
}

type HearAway = Away<Result<Hearing, String>>;

/// Where hearing stands.
enum Running {
    /// The output being opened.
    Opening(HearAway),
    Playing(Hearing),
}

/// The headphones icon, the output and volume chosen, and the sound heard.
pub(in crate::app) struct Headphones {
    /// The headphones icon is on: hearing runs whenever a microphone is
    /// listening. Off each time the app starts; never turned on by itself.
    pub(in crate::app) on: bool,
    /// The output picked in Settings, by id; none is the system's own.
    pub(in crate::app) output: Option<String>,
    /// How loud, 0 to 1.
    pub(in crate::app) volume: f32,
    /// The outputs as last listed, and their listing under way.
    pub(in crate::app) outputs: Vec<OutputDevice>,
    listing: Option<Away<Result<Vec<OutputDevice>, String>>>,
    listed: bool,
    running: Option<Running>,
}

impl Default for Headphones {
    fn default() -> Self {
        Self {
            on: false,
            output: None,
            volume: crate::app::HEARING_VOLUME,
            outputs: Vec::new(),
            listing: None,
            listed: false,
            running: None,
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
            self.listing = Some(Away::answered(outputs()));
        }
    }

    /// The output and volume as the settings keep them.
    pub(in crate::app) fn kept(&self) -> crate::settings::HearingSettings {
        crate::settings::HearingSettings {
            hearing_output: self.output.clone(),
            hearing_volume: self.volume,
        }
    }

    /// The output and volume kept from the last run; the icon stays off,
    /// as it is each time the app starts.
    pub(in crate::app) fn restore(&mut self, kept: crate::settings::HearingSettings) {
        self.output = kept.hearing_output;
        self.volume = kept.hearing_volume.clamp(0.0, 1.0);
    }

    /// The system's own output, as last listed.
    pub(in crate::app) fn system_output(&self) -> Option<&OutputDevice> {
        self.outputs.iter().find(|o| o.is_default)
    }

    /// The name of the output heard on: the one playing, else the one
    /// picked (or the system's own) as last listed; none until listed.
    pub(in crate::app) fn output_name(&self) -> Option<String> {
        if let Some(Running::Playing(h)) = &self.running {
            return Some(h.output().name.clone());
        }
        match &self.output {
            Some(id) => self.outputs.iter().find(|o| &o.id == id),
            None => self.system_output(),
        }
        .map(|o| o.name.clone())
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
            self.output = output;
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
                self.outputs = list;
            }
        }
        let Some(c) = live.filter(|_| self.on) else {
            self.running = None;
            return None;
        };
        let failed = match &self.running {
            None => match hear_away(c, self.output.clone(), self.volume) {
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
            hearing_hint(false, false, Some("External Headphones"), 40),
            "Hear the microphone on External Headphones, at 40%. Speakers near the \
             microphone are heard too: use headphones."
        );
        assert_eq!(
            hearing_hint(true, true, Some("External Headphones"), 65),
            "Hearing the microphone on External Headphones, at 65%. Click to stop."
        );
        assert_eq!(
            hearing_hint(true, false, Some("External Headphones"), 65),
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
            text.contains(&hearing_hint(false, false, Some("Built-in Speakers"), 40)),
            "{text}"
        );
        app.bench.recording.input = Input::File;
        app.session.analysed();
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
        app.session.listen();
        let _tx = queued_capture(&mut app, &base);
        let text = card(&mut app, button(1), false);
        assert!(app.bench.recording.hearing.playing());
        assert!(
            text.contains(&hearing_hint(true, true, Some("External Headphones"), 65)),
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
        app.session.listen();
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

    /// Settings > Microphone > Hearing: its rows and captions, the Output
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
            "Hearing",
            "Output",
            "Speakers near the microphone are heard too: use headphones.",
            "Volume",
            "How loud you hear it. The readings don't change.",
            "System (Built-in Speakers)",
            "40%",
        ] {
            assert!(text.lines().any(|l| l == words), "{words}: {text}");
        }
        let h = &app.bench.recording.hearing;
        assert_eq!(
            crate::app::settings_pane::output_label(h, Some("phones")),
            "External Headphones"
        );
    }

    /// A long output name, longer than the menu is wide, is drawn whole
    /// in Settings > Microphone at 800, never cut with "…" (Hugh 115 on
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
        let want = bare(&format!("System ({long})"));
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
