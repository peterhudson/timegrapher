//! The input's level meter, level control and automatic gain switch, as
//! last read: one owner for what Settings > Stations and the meter show
//! (#1988).
//!
//! The level is read, and set, through the desktop's sound server where it
//! keeps the level, and a stuck server holds the command for as long as it
//! is stuck. That is done on a thread of its own, so the window draws on
//! (#2736); the frame that finds the answer takes it.

use crate::away::Away;
use std::time::Instant;
use timegrapher_core::capture::Level;
use timegrapher_core::mixer::{GainState, InputGain};
use timegrapher_core::station_scope;

/// The input's level meter, level control and automatic gain switch.
pub(super) struct InputMeter {
    pub(super) level: Level,
    pub(super) level_at: Instant,
    /// When the input last clipped.
    pub(super) clipped_at: Option<Instant>,
    /// The selected input's level control, and its state when last read.
    pub(super) gain: Option<InputGain>,
    pub(super) gain_state: Option<GainState>,
    pub(super) gain_read_at: Instant,
    /// The level being read (and first set, when asked) off the frame.
    pub(super) gain_reading: Option<Away<GainDone>>,
    /// The level last asked for while a set was under way: set once that
    /// one answers, so two sets never land out of order (Felix 144).
    pub(super) gain_set_next: Option<f64>,
    /// The device the level control was read for.
    pub(super) gain_device: Option<String>,
    pub(super) gain_error: Option<String>,
    /// The selected input's automatic gain switch as last read back, when
    /// it has one.
    pub(super) agc_read: Option<bool>,
}

impl Default for InputMeter {
    fn default() -> Self {
        Self {
            // Nothing heard yet: the first block shows, not 0 dBFS held.
            level: Level::of(&[]),
            level_at: Instant::now(),
            clipped_at: None,
            gain: None,
            gain_state: None,
            gain_read_at: Instant::now(),
            gain_reading: None,
            gain_set_next: None,
            gain_device: None,
            gain_error: None,
            agc_read: None,
        }
    }
}

impl InputMeter {
    /// Take in a block of the input's sound: the meter shows its loudest
    /// peak for [`station_scope::PEAK_S`], and when it last clipped.
    pub(super) fn hear(&mut self, x: &[f32]) {
        let l = Level::of(x);
        if self.level_at.elapsed().as_secs_f64() > station_scope::PEAK_S
            || l.peak_dbfs > self.level.peak_dbfs
        {
            self.level = l;
            self.level_at = Instant::now();
        }
        if l.clipped_fraction > 0.0 {
            self.clipped_at = Some(Instant::now());
        }
    }
}

/// What a level read off the frame found.
pub(super) struct GainDone {
    /// How setting the level went, when it was asked to.
    pub(super) set: Option<Result<(), String>>,
    /// The level as it stands, when it could be read.
    pub(super) state: Option<GainState>,
}

#[cfg(test)]
thread_local! {
    /// While a test sets this, a level read doesn't answer until the test
    /// sends on the sender kept here.
    pub(super) static HELD: std::cell::RefCell<Option<Vec<std::sync::mpsc::Sender<GainDone>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Set the level of `gain` to `set` (from 0 to 1) when asked, then read
/// it, on a thread of its own (#2736). In tests, as on a computer whose
/// level can't be reached: the app's own tests never reach the sound
/// system (#2683).
pub(super) fn gain_away(gain: InputGain, set: Option<f64>) -> Away<GainDone> {
    #[cfg(not(test))]
    return Away::run("input level", move || GainDone {
        set: set.map(|level| gain.set_level(level)),
        state: gain.read(),
    });
    #[cfg(test)]
    {
        let _ = gain;
        // A test holding reads: they answer when it sends.
        let held = HELD.with_borrow_mut(|h| {
            h.as_mut().map(|senders| {
                let (tx, rx) = std::sync::mpsc::channel();
                senders.push(tx);
                Away::on(rx)
            })
        });
        if let Some(away) = held {
            return away;
        }
        Away::answered(GainDone {
            set: set.map(|_| Err("no sound system in tests".into())),
            state: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::TimegrapherApp;
    use eframe::egui;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    /// A take started within the meter's hold of a loud block shows its
    /// own first block, not 0 dBFS held over from nothing (#3249).
    #[test]
    fn a_take_started_at_once_shows_its_first_block() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.meter.hear(&[0.9]);
        app.reset_session(48000, "test".into());
        app.bench.recording.meter.hear(&[0.1; 480]);
        let peak = app.bench.recording.meter.level.peak_dbfs;
        assert!((peak + 20.0).abs() < 0.01, "{peak}");
    }

    /// Settings > Stations draws on while the level is read, however
    /// long a stuck sound server holds the read; the read isn't asked
    /// again while it is under way, and its answer shows once it comes
    /// (#2736).
    #[test]
    fn the_microphone_page_draws_on_while_the_level_is_read() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.device = Some("stand".into());
        let (tx, rx) = channel();
        let meter = &mut app.bench.recording.meter;
        meter.gain_device = Some("stand".into());
        meter.gain = Some(InputGain::SoundServer {
            server: "PulseAudio".into(),
        });
        meter.gain_reading = Some(Away::on(rx));
        // Due again, were it not under way.
        meter.gain_read_at = Instant::now() - Duration::from_secs(60);
        let ctx = crate::app::tests::themed();
        let page = |app: &mut TimegrapherApp| {
            let mut out = None;
            for _ in 0..3 {
                out = Some(ctx.run(crate::app::tests::screen(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
                }));
            }
            crate::app::tests::painted_text(&out.unwrap())
        };
        page(&mut app);
        assert!(app.reading_level());
        assert_eq!(
            app.repaint_every(),
            Some(Duration::from_millis(100)),
            "the window draws again to take the answer"
        );
        let state = GainState {
            level: 0.62,
            text: "62%".into(),
            agc: None,
        };
        let done = GainDone {
            set: None,
            state: Some(state.clone()),
        };
        assert!(tx.send(done).is_ok(), "the read under way wasn't let go");
        let drawn = page(&mut app);
        assert!(!app.reading_level());
        assert_eq!(app.bench.recording.meter.gain_state, Some(state));
        assert!(drawn.contains("62%"), "{drawn}");
    }

    /// A level set while another is under way waits for it, and goes
    /// once it answers: two sets never land out of order (Felix 144).
    #[test]
    fn a_level_set_waits_for_the_one_under_way() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (tx, rx) = channel();
        let meter = &mut app.bench.recording.meter;
        meter.gain = Some(InputGain::SoundServer {
            server: "PulseAudio".into(),
        });
        meter.gain_reading = Some(Away::on(rx));
        app.read_level(Some(0.3));
        app.read_level(Some(0.4));
        assert_eq!(app.bench.recording.meter.gain_set_next, Some(0.4));
        assert!(app.bench.recording.meter.gain_error.is_none());
        let done = GainDone {
            set: Some(Ok(())),
            state: None,
        };
        assert!(tx.send(done).is_ok(), "the set under way wasn't let go");
        app.take_level();
        // The latest set went then: in tests, refused as on a computer
        // whose level can't be reached.
        let meter = &app.bench.recording.meter;
        assert_eq!(meter.gain_set_next, None);
        assert!(meter.gain_error.is_some(), "the set waiting went");
    }

    /// A level that isn't on the slider's whole steps (55% reads as 0.55,
    /// and 0.55 * 100 isn't 55) sets nothing when the page is drawn with
    /// no touch: no stale level written over the real one (Walter 115).
    #[test]
    fn the_level_is_set_only_on_a_touch() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.device = Some("stand".into());
        let meter = &mut app.bench.recording.meter;
        meter.gain_device = Some("stand".into());
        meter.gain = Some(InputGain::SoundServer {
            server: "PulseAudio".into(),
        });
        meter.gain_state = Some(GainState {
            level: 0.55,
            text: "55%".into(),
            agc: None,
        });
        meter.gain_read_at = Instant::now();
        let ctx = crate::app::tests::themed();
        for _ in 0..3 {
            let _ = ctx.run(crate::app::tests::screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
            });
        }
        let meter = &app.bench.recording.meter;
        // In tests a set is refused at once, so one asked would show here.
        assert_eq!(meter.gain_error, None, "no set asked");
        assert!(!app.reading_level());
        assert_eq!(meter.gain_state.as_ref().map(|s| s.level), Some(0.55));
    }

    /// A drag on the Input Level slider sets the level where it ends
    /// (Trevor 187): in tests the set is refused, so it shows as an error.
    #[test]
    fn a_drag_on_the_slider_sets_the_level() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.device = Some("stand".into());
        let meter = &mut app.bench.recording.meter;
        meter.gain_device = Some("stand".into());
        meter.gain = Some(InputGain::SoundServer {
            server: "PulseAudio".into(),
        });
        meter.gain_state = Some(GainState {
            level: 0.55,
            text: "55%".into(),
            agc: None,
        });
        meter.gain_read_at = Instant::now();
        let ctx = crate::app::tests::themed();
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..crate::app::tests::screen()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
            })
        };
        let out = frame(&mut app, Vec::new());
        // The slider sits just left of the level's words, on their row.
        let label = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "55%" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("55% drawn");
        let from = egui::pos2(label.left() - 40.0, label.center().y);
        let to = egui::pos2(label.left() - 120.0, label.center().y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(from), button(from, true)],
        );
        assert_eq!(app.bench.recording.meter.gain_error, None, "not yet");
        frame(&mut app, vec![egui::Event::PointerMoved(to)]);
        frame(&mut app, vec![button(to, false)]);
        let meter = &app.bench.recording.meter;
        assert!(meter.gain_error.is_some(), "a set was asked");
    }

    /// A single click on the slider's track sets the level there (Hugh 95).
    /// A click pressed and let go within one frame (a touchpad tap) can't
    /// be driven here: egui's test input drops it before the slider sees
    /// it. It goes through the same `changed && !dragged` as before #2736
    /// (Walter 115).
    #[test]
    fn a_click_on_the_slider_sets_the_level() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.device = Some("stand".into());
        let meter = &mut app.bench.recording.meter;
        meter.gain_device = Some("stand".into());
        meter.gain = Some(InputGain::SoundServer {
            server: "PulseAudio".into(),
        });
        meter.gain_state = Some(GainState {
            level: 0.55,
            text: "55%".into(),
            agc: None,
        });
        meter.gain_read_at = Instant::now();
        let ctx = crate::app::tests::themed();
        let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..crate::app::tests::screen()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
            })
        };
        let out = frame(&mut app, Vec::new());
        let label = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "55%" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("55% drawn");
        let at = egui::pos2(label.left() - 120.0, label.center().y);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, vec![egui::Event::PointerMoved(at), button(true)]);
        frame(&mut app, vec![button(false)]);
        frame(&mut app, Vec::new());
        assert!(
            app.bench.recording.meter.gain_error.is_some(),
            "a set was asked"
        );
    }

    /// A read that answers with no level shows none: the last level isn't
    /// kept as if it were still the input's (Trevor 187).
    #[test]
    fn a_read_with_no_level_shows_none() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (tx, rx) = channel();
        let meter = &mut app.bench.recording.meter;
        meter.gain_state = Some(GainState {
            level: 0.55,
            text: "55%".into(),
            agc: None,
        });
        meter.gain_reading = Some(Away::on(rx));
        tx.send(GainDone {
            set: None,
            state: None,
        })
        .unwrap();
        app.take_level();
        assert_eq!(app.bench.recording.meter.gain_state, None);
    }

    /// Another input's level control picked: the last control's level
    /// isn't shown while the new one's is read (Trevor 187).
    #[cfg(target_os = "linux")]
    #[test]
    fn another_controls_level_is_not_shown_while_read() {
        HELD.with_borrow_mut(|h| *h = Some(Vec::new()));
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.device = Some("hw:CARD=B,DEV=0".into());
        let meter = &mut app.bench.recording.meter;
        meter.gain_device = Some("hw:CARD=A,DEV=0".into());
        meter.gain = Some(InputGain::Alsa {
            card: "A".into(),
            device: 0,
        });
        meter.gain_state = Some(GainState {
            level: 0.55,
            text: "55%".into(),
            agc: None,
        });
        app.refresh_gain();
        let meter = &app.bench.recording.meter;
        assert_eq!(
            meter.gain,
            Some(InputGain::Alsa {
                card: "B".into(),
                device: 0
            })
        );
        assert!(app.reading_level(), "B's level is being read");
        assert_eq!(meter.gain_state, None, "A's level isn't B's");
        HELD.with_borrow_mut(|h| *h = None);
    }
}
