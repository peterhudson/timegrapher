//! Inputs and their gain, what the cards and readings say, the profiles,
//! exporting a pane, and the empty and error states.

use super::readouts::{beats_were_regular, no_watch_hover, reading_limits, take_limits};
use super::tests::{frames, hear_all, painted_text, screen, synthetic, synthetic_set, themed};
use super::whole_tests::stopped_listened;
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// An input that hangs as it closes doesn't hang the app: the wait
/// ends and the app carries on, as it does at once when closing is
/// quick.
#[test]
fn a_hung_input_closes_without_hanging_the_app() {
    struct Hangs(std::sync::mpsc::Receiver<()>);
    impl Drop for Hangs {
        fn drop(&mut self) {
            // As a dead sound server's close: no answer comes.
            let _ = self.0.recv();
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let started = Instant::now();
    assert!(!drop_within(Hangs(rx), Duration::from_millis(100)));
    assert!(started.elapsed() < Duration::from_secs(2));
    drop(tx);
    assert!(drop_within(String::from("quick"), Duration::from_secs(2)));
}

/// On macOS the input's automatic gain is the USB microphone's whose
/// name it carries; the system default takes the only one there is.
#[test]
fn an_input_finds_its_usb_microphones_automatic_gain() {
    let mic = |name: &str| mixer::UsbAgc {
        name: name.into(),
        vendor_id: 0x0d8c,
        product_id: 0x013c,
        location: None,
        serial: None,
        control: timegrapher_core::usbagc::AgcControl {
            interface: 0,
            unit: 2,
            channel: 0,
            volume: true,
        },
        before: Some(true),
        after: None,
        volume_db: None,
        error: None,
    };
    let name = |m: Option<mixer::UsbAgc>| m.map(|m| m.name);
    let one = || vec![mic("USB PnP Sound Device")];
    let two = || vec![mic("USB PnP Sound Device"), mic("Blue Yeti")];
    assert_eq!(
        name(usb_agc_for(one(), Some("USB PnP Sound Device"))).as_deref(),
        Some("USB PnP Sound Device")
    );
    assert_eq!(
        name(usb_agc_for(two(), Some("Blue Yeti Stereo Microphone"))).as_deref(),
        Some("Blue Yeti")
    );
    assert_eq!(
        name(usb_agc_for(one(), None)).as_deref(),
        Some("USB PnP Sound Device")
    );
    // The built-in microphone has no such switch, and the default
    // with two USB microphones is neither.
    assert!(usb_agc_for(one(), Some("MacBook Pro Microphone")).is_none());
    assert!(usb_agc_for(two(), None).is_none());
    assert!(usb_agc_for(Vec::new(), None).is_none());
}

/// Two USB microphones of one make on a Mac: each input reads and sets its
/// own, and one that can't be told from the other says so (#4168).
#[test]
fn two_microphones_alike_each_have_their_own_automatic_gain() {
    let mic = |location: u32, on: bool| mixer::UsbAgc {
        name: "USB PnP Sound Device".into(),
        vendor_id: 0x0d8c,
        product_id: 0x013c,
        location: Some(location),
        serial: None,
        control: timegrapher_core::usbagc::AgcControl {
            interface: 0,
            unit: 2,
            channel: 0,
            volume: true,
        },
        before: Some(on),
        after: None,
        volume_db: None,
        error: None,
    };
    let both = || vec![mic(0x1420_0000, false), mic(0x1430_0000, true)];
    let input = |place: &str| InputDevice {
        id: format!("coreaudio:AppleUSBAudioEngine:Unknown:USB PnP Sound Device:{place}:1"),
        name: "USB PnP Sound Device".into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let inputs = [input("14200000"), input("14300000")];
    let of = |list, inputs: &[_], i: usize| {
        usb_agc_of(list, inputs, Some(&inputs[i].id)).map(|m| (m.location, m.before))
    };
    assert_eq!(
        of(both(), &inputs, 0),
        Some((Some(0x1420_0000), Some(false)))
    );
    assert_eq!(
        of(both(), &inputs, 1),
        Some((Some(0x1430_0000), Some(true)))
    );
    // Neither place is in the ids: no guess between the two, nor when only
    // one of them answers.
    let elsewhere = [input("other"), input("another")];
    for list in [both(), vec![mic(0x1420_0000, false)]] {
        let m = usb_agc_of(list, &elsewhere, Some(&elsewhere[1].id)).expect("said, not hidden");
        assert_eq!(m.before, None);
        assert!(m.error.is_some());
    }
    // Nor is one taken for an input that isn't listed, by the name in its
    // id: with one plugged in, that may be its twin.
    for list in [both(), vec![mic(0x1420_0000, false)]] {
        let m = usb_agc_of(list, &[], Some(&elsewhere[0].id)).expect("said, not hidden");
        assert_eq!(m.before, None);
        assert!(m.error.is_some());
    }
    // The system default names none: the only one plugged in is it.
    let m = usb_agc_of(vec![mic(0x1420_0000, true)], &inputs[..1], None);
    assert_eq!(m.map(|m| m.before), Some(Some(true)));
    let built_in = Some("coreaudio:BuiltInMicrophoneDevice");
    assert!(usb_agc_of(both(), &[], built_in).is_none());
    // Nor between two with one serial number, which share an id; one
    // microphone's two switches aren't two microphones.
    let same = |m: mixer::UsbAgc| mixer::UsbAgc {
        serial: Some("0001".into()),
        ..m
    };
    let shared = [input("0001")];
    let list: Vec<_> = both().into_iter().map(same).collect();
    let m = usb_agc_of(list, &shared, Some(&shared[0].id)).expect("said, not hidden");
    assert_eq!(m.before, None);
    assert!(m.error.is_some());
    let channels = vec![mic(0x1420_0000, true), mic(0x1420_0000, true)];
    assert_eq!(
        of(channels, &inputs, 0),
        Some((Some(0x1420_0000), Some(true)))
    );
    // The only one of its name is still found by it.
    assert_eq!(
        of(vec![mic(0x1420_0000, true)], &elsewhere[..1], 0),
        Some((Some(0x1420_0000), Some(true)))
    );
}

/// Which inputs keep their automatic gain on is kept with the settings.
#[test]
fn the_automatic_gain_choice_is_kept_per_input() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.agc_on = vec!["hw:2,0".into()];
    let s = app.settings();
    assert_eq!(s.agc_on, vec!["hw:2,0".to_string()]);
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(s);
    assert_eq!(again.agc_on, vec!["hw:2,0".to_string()]);
    assert!(
        Settings::default().agc_on.is_empty(),
        "off for every input at first"
    );
}

/// Which inputs Reduce USB Whine is on for is kept with the settings
/// (#3015), off for every input at first.
#[test]
fn the_usb_whine_choice_is_kept_per_input() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.usb_whine_on = vec!["hw:2,0".into()];
    let s = app.settings();
    assert_eq!(s.usb_whine_on, vec!["hw:2,0".to_string()]);
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(s);
    assert_eq!(again.usb_whine_on, vec!["hw:2,0".to_string()]);
    assert!(Settings::default().usb_whine_on.is_empty());
    // One line on the face; when it is heard and read in the hover
    // (Hugh 143 on #3028, Hugh 197 on #3246).
    assert_eq!(
        super::settings_pane::WHINE_WORDS,
        "Lowers a USB stand's 1 kHz whine."
    );
    assert!(super::settings_pane::WHINE_HINT.ends_with(
        "Headphones hear the reduction once Listen finds the whine. Readings use it from the \
         next Listen."
    ));
}

#[test]
fn errors_read_without_codes() {
    assert_eq!(
        plain_error("Can't read /x/y.flac: No such file or directory (os error 2)"),
        "Can't read /x/y.flac: nothing is there"
    );
    assert_eq!(plain_error("Saving failed"), "Saving failed");
}

#[test]
fn a_reading_says_what_limits_it_as_facts() {
    let caveats = [
        Caveat::ShortSpan { span_s: 4.0 },
        Caveat::LiftUnknown,
        Caveat::ClockUnknown,
    ];
    // A short stretch bears on every card of the reading shown: said once,
    // in the status bar, and on no card (#1975).
    for title in ["Rate", "Amplitude", "Beat Error"] {
        assert!(
            reading_limits(title, &caveats, 52.0, 30, false).is_empty(),
            "{title}"
        );
    }
    let take = take_limits(&caveats, 52.0, 30, false);
    let short: Vec<&str> = take.iter().map(|f| f.0.as_str()).collect();
    // The lift angle and the input's clock are said elsewhere.
    assert_eq!(short, ["4 s of beats"]);
    let missing = take_limits(&[Caveat::BeatsMissing { fraction: 0.9 }], 52.0, 90, false);
    assert_eq!(missing[0].0, "90 of 100 beats");
    for (_, long) in take.iter().chain(&missing) {
        for word in [
            "Confidence",
            "Low",
            "High",
            "Medium",
            "trust",
            "pick",
            "Turn",
        ] {
            assert!(!long.contains(word), "{long}");
        }
    }
}

#[test]
fn a_beat_error_says_where_its_sides_were_named_by_count() {
    let caveats = [Caveat::SidesByCount { count: 2 }];
    let be = reading_limits("Beat Error", &caveats, 52.0, 30, false);
    assert_eq!(be.len(), 1);
    assert_eq!(be[0].0, "sides named by count");
    assert!(be[0].1.contains("not told apart by their sound"));
    // It doesn't touch the rate or the amplitude.
    assert!(reading_limits("Rate", &caveats, 52.0, 30, false).is_empty());
    assert!(reading_limits("Amplitude", &caveats, 52.0, 30, false).is_empty());
}

#[test]
fn a_drop_beat_error_caveat_belongs_only_on_beat_error() {
    let caveats = [Caveat::FROM_DROP];
    let be = reading_limits("Beat Error", &caveats, 52.0, 30, false);
    assert_eq!(be.len(), 1);
    assert_eq!(be[0].0, "beat error from the drop");
    assert!(be[0].1.contains("unlock was not found"));
    assert!(reading_limits("Rate", &caveats, 52.0, 30, false).is_empty());
    assert!(reading_limits("Amplitude", &caveats, 52.0, 30, false).is_empty());
}

/// Sides too faint to read give neither an amplitude nor an unlock beat
/// error (#1738), so they are said once, in the status bar (Norm,
/// #1975); but where they leave the Amplitude card without a figure,
/// they are said there, the reason for its dash, and not again in the
/// status bar (Hugh's rule 3).
#[test]
fn faint_sides_are_named_where_they_empty_a_card_else_for_the_take() {
    let caveats = [Caveat::FaintSidesWithheld {
        sides: 3,
        windows: 2,
    }];
    for empty in [false, true] {
        for title in ["Rate", "Beat Error"] {
            assert!(
                reading_limits(title, &caveats, 52.0, 30, empty).is_empty(),
                "{title}"
            );
        }
    }
    assert!(reading_limits("Amplitude", &caveats, 52.0, 30, false).is_empty());
    let take = take_limits(&caveats, 52.0, 30, false);
    assert_eq!(take.len(), 1);
    let facts = reading_limits("Amplitude", &caveats, 52.0, 30, true);
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].0, "3 faint sides left out");
    assert!(
        facts[0].1.starts_with("3 sides in 2 windows"),
        "{}",
        facts[0].1
    );
    assert!(take_limits(&caveats, 52.0, 30, true).is_empty());
    // A take-wide caveat on an empty card is not its reason: no chip.
    let short = [Caveat::ShortSpan { span_s: 4.0 }];
    assert!(reading_limits("Amplitude", &short, 52.0, 30, true).is_empty());
}

/// A caveat that bears on more than one card, or on the take, is said
/// once, in the status bar's chip, and on no card: breaks, clipping, a
/// set rate unlike the one heard (#1975). One that bears on one card
/// alone is on that card and not in the status bar.
#[test]
fn a_take_wide_caveat_is_said_once_for_the_take() {
    let caveats = [
        Caveat::Breaks { count: 2 },
        Caveat::Clipped { fraction: 0.03 },
        Caveat::SetRateDisagrees { heard: 21600 },
        Caveat::SidesByCount { count: 1 },
    ];
    for title in ["Rate", "Amplitude"] {
        assert!(
            reading_limits(title, &caveats, 52.0, 30, false).is_empty(),
            "{title}"
        );
    }
    let be = reading_limits("Beat Error", &caveats, 52.0, 30, false);
    assert_eq!(be.len(), 1);
    assert_eq!(be[0].0, "sides named by count");
    let take = take_limits(&caveats, 52.0, 30, false);
    assert_eq!(take.len(), 3, "{take:?}");
    assert!(take.iter().all(|t| t.0 != "sides named by count"));
}

/// Words in a reading's place on a narrow card show whole: "No
/// Regular Beat" takes the dash's room rather than being cut.
#[test]
fn a_narrow_cards_words_show_whole() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let status = ("No Regular Beat".to_string(), String::new());
    for compact in [true, false] {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(96.0, 40.0));
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    readouts::figure_row(ui, rect, None, "s/d", Some(&status), "", (compact, None));
                });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let words: String = texts
            .iter()
            .filter(|t| t.0 != "—")
            .map(|t| t.0.clone())
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(words, "No Regular Beat", "{texts:?}");
        for t in &texts {
            assert!(t.1.right() <= rect.right() + 0.5, "{compact}: {t:?} is cut");
        }
    }
}

/// A card too narrow for its caption with its "?" (800 pt) goes without
/// the "?" and keeps its whole caption (Hugh on #1954); narrower still,
/// than the window can be made, it names its reading by the short form
/// the axes use, never a cut "Ampli…" (#1061); with room, the whole
/// caption and its "?".
#[test]
fn a_narrow_cards_title_is_short_not_cut() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let title = |caption: &str, w: f32| {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(w, 24.0));
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let short = readouts::cards_short(ui, &[(rect, caption)]);
                    readouts::card_title(ui, rect, caption, &["Help."], &[], (None, short));
                });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        texts
    };
    // A card's title row at 800 pt, as Walter walked it, and narrower.
    // "Rate" fits beside its "?" even there.
    assert_eq!(title("Rate", 76.0), ["?", "Rate"]);
    assert_eq!(title("Rate", 300.0), ["?", "Rate"]);
    for (caption, short) in [("Amplitude", "Amp."), ("Beat Error", "B.E.")] {
        assert_eq!(title(caption, 76.0), [caption], "{caption}");
        assert_eq!(title(caption, 40.0), [short], "{caption}");
        assert_eq!(title(caption, 300.0), ["?", caption]);
    }
}

/// The readings cards go without their "?" together (Hugh, #1061 and
/// #1954): one too narrow for its caption beside its "?" takes the
/// others with it, so a row never mixes a "?" on one card with none on
/// the next; widened again, they have it back on the very next pass, with
/// nothing held over (Vernon).
#[test]
fn the_cards_go_without_their_help_marks_together() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let rect = |x: f32, w: f32| egui::Rect::from_min_size(egui::pos2(x, 10.0), egui::vec2(w, 24.0));
    let row = |beat_error_w: f32| {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let titles = [
                    (rect(10.0, 300.0), "Amplitude"),
                    (rect(400.0, beat_error_w), "Beat Error"),
                ];
                let short = readouts::cards_short(ui, &titles);
                for (r, caption) in titles {
                    readouts::card_title(ui, r, caption, &["Help."], &[], (None, short));
                }
            });
        });
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for _ in 0..3 {
        assert_eq!(row(76.0), ["Amplitude", "Beat Error"]);
    }
    assert_eq!(row(300.0), ["?", "Amplitude", "?", "Beat Error"]);
}

/// The texts a readings card's figure row paints in `rect`, and where.
fn figure_texts(
    rect: egui::Rect,
    value: &str,
    unit: &str,
    compact: bool,
) -> Vec<(String, egui::Rect)> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut texts = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                readouts::figure_row(ui, rect, Some(value), unit, None, "", (compact, None));
            });
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

/// A card's ± shows whole beside its figure where there is room; where
/// there isn't, it stacks over its unit, then leaves the card, and is
/// never cut into a number that reads as zero (#825).
#[test]
fn a_cards_plus_minus_shows_whole_or_not_at_all() {
    for compact in [false, true] {
        let wide = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(400.0, 48.0));
        let texts = figure_texts(wide, "+12.3", "± 0.04 s/d", compact);
        let words: Vec<&str> = texts.iter().map(|t| t.0.as_str()).collect();
        let whole = if compact {
            vec!["+12.3", "± 0.04", "s/d"]
        } else {
            vec!["+12.3", "± 0.04 s/d"]
        };
        assert_eq!(words, whole, "{compact}");
        // Where the ± fits beside the figure made half its size, it
        // stays whole on its line, as before #825.
        if !compact {
            let (fig, side) = (texts[0].1.width(), texts[1].1.width());
            let w = 0.5 * fig + 6.0 + side + 1.0;
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(w, 48.0));
            let near = figure_texts(rect, "+12.3", "± 0.04 s/d", compact);
            let words: Vec<&str> = near.iter().map(|t| t.0.as_str()).collect();
            assert_eq!(words, whole, "{w}");
            assert!(
                near.iter().all(|t| t.1.right() <= rect.right() + 0.5),
                "{near:?}"
            );
            // The floor is the figure's least size, 12 pt of 32: just
            // above it the ± stays on its line; just below, it doesn't.
            let at = |pt: f32, pad: f32| {
                let w = pt / theme::FIGURE_PT * fig + 6.0 + side + pad;
                let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(w, 48.0));
                figure_texts(rect, "+12.3", "± 0.04 s/d", compact)
                    .iter()
                    .map(|t| t.0.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(at(12.0, 1.0), whole, "at the floor");
            assert_ne!(at(11.0, -1.0), whole, "below the floor");
        }
        for w in [150.0, 120.0, 96.0, 80.0] {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(w, 48.0));
            for (unit, rest) in [("± 0.04 s/d", "s/d"), ("± 0.4°", "")] {
                let texts = figure_texts(rect, "+12.3", unit, compact);
                for t in &texts {
                    assert!(
                        t.1.right() <= rect.right() + 0.5,
                        "{w} {compact}: {t:?} is cut"
                    );
                }
                let side: Vec<&str> = texts.iter().skip(1).map(|t| t.0.as_str()).collect();
                let (pm, u) = unit
                    .rsplit_once(' ')
                    .filter(|(a, _)| a.contains(' '))
                    .unwrap_or((unit, ""));
                let allowed: [Vec<&str>; 3] = [vec![unit], vec![pm, u], rest_lines(rest)];
                assert!(allowed.contains(&side), "{w} {compact}: {side:?}");
            }
        }
    }
}

fn rest_lines(rest: &str) -> Vec<&str> {
    if rest.is_empty() {
        Vec::new()
    } else {
        vec![rest]
    }
}

/// On the Tick Tock Profile an edge's bar and a sound's ring are drawn
/// on the trace, the ring hollow; on a short plot, with the edges'
/// names inside it, no bar or ring crosses a name.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn the_profiles_marks_keep_off_the_names() {
    let mut app = synthetic(30.0, 0.0);
    // Stopped, the profile is the one kept at the end.
    let end = app.latest_s();
    let sides = app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .tick_profiles()
        .clone();
    let span_s = app.bench.take.average_s;
    app.bench.results.sound_history = vec![(end, scope_panes::Kept { span_s, sides })];
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let run = |app: &mut TimegrapherApp, w: f32, h: f32| {
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(w, h),
                )),
                ..Default::default()
            };
            shapes = ctx.run(input, |ctx| app.panels(ctx)).shapes;
        }
        let names: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if ["Unlock", "Drop", "Peak"].contains(&t.galley.text()) => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect();
        let rings: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Circle(r) if r.fill == egui::Color32::TRANSPARENT => Some(
                    egui::Rect::from_center_size(r.center, egui::Vec2::splat(2.0 * r.radius)),
                ),
                _ => None,
            })
            .collect();
        let bars: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke }
                    if stroke.width == 2.0 && points[0].y == points[1].y =>
                {
                    Some(egui::Rect::from_two_pos(points[0], points[1]))
                }
                _ => None,
            })
            .collect();
        let facts: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t)
                    if ["Amplitude", "Unlock to Drop"].contains(&t.galley.text())
                        || t.galley.text().ends_with('°')
                        || t.galley.text().ends_with(" ms") =>
                {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect();
        (names, rings, bars, facts)
    };
    // Where the facts box is two rows, over a trace that rises under
    // the left corner and is low on the right, it takes the right, and
    // keeps off the marks.
    let kept = app.bench.results.sound_history.clone();
    for (_, k) in &mut app.bench.results.sound_history {
        for p in k.sides.iter_mut().flatten() {
            let top = p.p90.iter().copied().fold(0.0f32, f32::max);
            let n = p.median.len() / 5;
            p.median[..n].fill(0.9 * top);
        }
    }
    app.bench.panes_view.sound_opts.side_by_side = true;
    let (_, rings, bars, facts) = run(&mut app, 1440.0, 788.0);
    let plots: Vec<egui::Rect> = (0..2usize)
        .filter_map(|k| {
            ctx.data(|d| d.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::new(("profile plot", k))))
                .map(|p| p.0)
        })
        .collect();
    assert_eq!(plots.len(), 2);
    for p in &plots {
        let here: Vec<_> = facts.iter().filter(|f| p.contains_rect(**f)).collect();
        assert_eq!(here.len(), 2, "one row: {here:?}");
        assert!(
            here.iter().all(|f| f.left() > p.center().x),
            "{p:?}: {here:?}"
        );
    }
    for m in rings.iter().chain(&bars) {
        assert!(
            facts.iter().all(|f| !f.intersects(*m)),
            "{m:?} under the facts: {facts:?}"
        );
    }
    // Over a trace high under both top corners, the box is still drawn
    // in each plot, in a bottom corner or else top left: a fact is never
    // dropped (Hugh, #1626).
    for (_, k) in &mut app.bench.results.sound_history {
        for p in k.sides.iter_mut().flatten() {
            let top = p.p90.iter().copied().fold(0.0f32, f32::max);
            let n = p.median.len();
            p.median[n - n / 4..].fill(0.9 * top);
        }
    }
    let (_, _, _, facts) = run(&mut app, 1440.0, 788.0);
    for p in &plots {
        assert!(
            facts.iter().any(|f| p.contains_rect(*f)),
            "{p:?}: {facts:?}"
        );
    }
    app.bench.results.sound_history = kept;
    app.bench.panes_view.sound_opts.side_by_side = false;
    let (names, rings, bars, _) = run(&mut app, 1440.0, 1000.0);
    assert!(!names.is_empty(), "the edges named");
    assert!(!rings.is_empty() && !bars.is_empty(), "{rings:?} {bars:?}");
    // A short window that still draws the plot: at 800 x 600 it
    // says there is no room instead.
    let (names, rings, bars, _) = run(&mut app, 800.0, 640.0);
    assert!(!names.is_empty(), "the edges named in the short plot");
    for m in rings.iter().chain(&bars) {
        assert!(
            names.iter().all(|n| !n.intersects(*m)),
            "{m:?} crosses a name: {names:?}"
        );
    }
}

/// Where the Tick Tock Profile draws the Tick's and the Tock's Drop line:
/// how far from its own plot's left edge, points, and how many points a ms
/// takes, with `app` drawn at 1440 by `h`. The Drop must be the only edge
/// its profiles have: every edge's line may be in one ink.
fn drops_drawn(app: &mut TimegrapherApp, h: f32) -> ([f32; 2], f64) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut shapes = Vec::new();
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, h),
            )),
            ..Default::default()
        };
        shapes = ctx.run(input, |ctx| app.panels(ctx)).shapes;
    }
    let ink = theme::palette(ctx.style().visuals.dark_mode).drop;
    let side = |k: usize| {
        let (plot, _) = ctx
            .data(|d| d.get_temp::<(egui::Rect, egui::Rect)>(egui::Id::new(("profile plot", k))))
            .expect("the profile is drawn");
        let time = ctx
            .data(|d| {
                d.get_temp::<std::ops::RangeInclusive<f64>>(egui::Id::new(("profile plot time", k)))
            })
            .unwrap();
        let line = shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke }
                if stroke.color == ink
                    && points[0].x == points[1].x
                    && plot.expand(1.0).contains(points[1]) =>
            {
                Some(points[0].x - plot.left())
            }
            _ => None,
        });
        let per_ms = plot.width() as f64 / (time.end() - time.start());
        (line.expect("a Drop line"), per_ms)
    };
    let ((tick, a), (tock, b)) = (side(0), side(1));
    assert!((a - b).abs() < 1e-6, "one scale: {a} {b}");
    ([tick, tock], a)
}

/// On Time From: Shared the Tick's and the Tock's Drop lines are drawn the
/// beat error from the drop apart, the Tick's to the right where it comes
/// late, stacked or beside, on a short pane or a tall one; on Own Drop both
/// are at one place (#4720).
#[test]
fn the_shared_clock_draws_the_drops_a_beat_error_apart() {
    // A take starts with its Tick the late one, so the Tick comes early
    // only where the beat error has since crossed zero.
    for (beat_error_drift_ms_per_s, late) in [(0.0, true), (-0.2, false)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "syn".into());
        let cfg = SynthConfig {
            duration_s: 30.0,
            beat_error_ms: 3.2,
            beat_error_drift_ms_per_s,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
        app.poll();
        app.refresh_trend();
        // Stopped, the profile is the one kept at the end.
        let live = app.bench.recording.live.as_ref().unwrap();
        // The Drop is the one edge named, so its line is the one found.
        let mut sides = live.tick_profiles().clone();
        for p in sides.iter_mut().flatten() {
            (p.unlock_ms, p.peak_ms) = (None, None);
        }
        let span_s = app.bench.take.average_s;
        app.bench.results.sound_history =
            vec![(app.latest_s(), scope_panes::Kept { span_s, sides })];
        let read = app.bench.results.trend.last().unwrap().beat_error_ms;
        let read = read.expect("a beat error from the drop");
        assert!(read.abs() > 1.5 && (read > 0.0) == late, "{read}");
        for (beside, h) in [(false, 1000.0), (false, 1440.0), (true, 1000.0)] {
            app.bench.panes_view.sound_opts.side_by_side = beside;
            for (shared, apart_ms) in [(true, read), (false, 0.0)] {
                app.bench.panes_view.sound_opts.shared_clock = shared;
                let ([tick, tock], per_ms) = drops_drawn(&mut app, h);
                let drawn = (tick - tock) as f64 / per_ms;
                // The pane's reading may be the one a second before the last,
                // 0.2 ms from it where the beat error drifts.
                assert!(
                    (drawn - apart_ms).abs() < 0.25,
                    "beside {beside}, {h} high, shared {shared}: {drawn} ms for {apart_ms}"
                );
            }
        }
    }
}

/// In Quick Listen, a calibre picked while listening, at the beat rate
/// Auto already found, adds to the take: the beats and the strip's
/// readings heard so far stay. A calibre at another rate starts the
/// beats again.
#[test]
fn a_calibre_picked_while_listening_keeps_what_was_heard() {
    let mut app = synthetic(30.0, 0.0);
    assert_eq!(app.bench.take.bph, None);
    let heard = app.bench.recording.live.as_ref().unwrap().beats().len();
    let trend = app.bench.results.trend.len();
    assert!(heard > 100 && trend > 5, "{heard} {trend}");
    assert_eq!(app.cal.bph("ETA 2824-2"), Some(28_800));
    app.set_calibre("ETA 2824-2".into());
    assert_eq!(app.bench.take.bph, Some(28_800));
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().beats().len(),
        heard
    );
    assert_eq!(app.bench.results.trend.len(), trend);
    // Auto again, with no calibre: still all of it.
    app.set_calibre(String::new());
    assert_eq!(app.bench.take.bph, None);
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().beats().len(),
        heard
    );
    assert_eq!(app.bench.results.trend.len(), trend);
    let other = ["Seiko 7S26", "Seiko 7S26A", "Miyota 8215", "Seiko NH35"]
        .into_iter()
        .find(|c| app.cal.bph(c).is_some_and(|b| b != 28_800))
        .expect("a calibre at another rate");
    app.set_calibre(other.into());
    assert!(app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .beats()
        .is_empty());
}

/// Noise with no regular beat: the strip shows the peaks heard,
/// faintly and said to be possible beats, rather than an empty card.
#[test]
fn noise_shows_its_possible_beats_on_the_strip() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "noise".into());
    let mut seed = 12_345_u32;
    let x: Vec<f32> = (0..48_000 * 20)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * 0.02 - 0.01
        })
        .collect();
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &x);
    app.rebuild_trend();
    app.poll();
    assert!(app.no_watch_yet());
    assert!(!app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .candidates()
        .is_empty());
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
    });
    let drawn = format!("{:?}", out.shapes);
    // Led by the cards' own wait, as no beat is found at all (#2044).
    let note = "No Beats Heard. The faint dots are sounds that might be beats.";
    assert!(drawn.contains(note), "{note} in {drawn}");
    assert!(drawn.contains("Circle"), "the possible beats are drawn");
}

/// Noise while the watch settles is still no watch: the settle hides
/// nothing heard, so the strip still says no regular beat (#1944).
#[test]
fn noise_while_settling_is_still_no_watch() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "noise".into());
    let base = std::env::temp_dir().join(format!("tg-settle-noise-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let _tx = super::tests::queued_capture(&mut app, &base);
    let mut seed = 54_321_u32;
    let x: Vec<f32> = (0..48_000 * 20)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32 * 0.02 - 0.01
        })
        .collect();
    hear_all(app.bench.recording.live.as_mut().unwrap(), &x);
    app.bench.session.set_settle_s(30.0);
    app.bench.session.start_settle(0.0);
    app.bench.results.trend.clear();
    assert!(app.settling_left().is_some());
    assert!(app.no_watch_yet(), "noise is no watch, settling or not");
    let _ = std::fs::remove_dir_all(base);
}

/// Stopped after the watch is taken off the stand, the readings stay on
/// the last stretch with a watch heard, and a long enough take shows
/// its whole-take reading.
#[test]
fn stopping_keeps_the_last_heard_readings() {
    let mut app = synthetic(60.0, 12.0);
    let before = app.reading().unwrap();
    let whole = app.whole_take().expect("whole take");
    let rate = whole.m.rate_s_per_day.unwrap();
    assert!((rate - 12.0).abs() < 2.0, "{rate}");
    assert!(whole.span > 40.0, "{}", whole.span);
    // Then 20 s of hiss with the watch gone.
    let mut seed = 1u32;
    let noise: Vec<f32> = (0..48000 * 20)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 * 0.02 - 0.01
        })
        .collect();
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &noise);
    app.rebuild_trend();
    let after = app.reading().unwrap();
    let (a, b) = (
        before.rate_s_per_day.unwrap(),
        after.rate_s_per_day.unwrap(),
    );
    assert!((a - b).abs() < 1.0, "{a} then {b}");
    assert!(after.time_s <= 62.0, "{}", after.time_s);
}

/// The Rate figure's hover says what its ± waits for, until the take
/// holds the 30 values it takes its scatter from, and then its exact
/// size (#1470).
#[test]
fn the_rate_hover_says_what_its_plus_minus_waits_for() {
    let app = synthetic(60.0, 12.0);
    let r = app.reading().unwrap();
    assert!(r.rate_s_per_day.is_some() && r.rate_error_s_per_day.is_none());
    let words = readouts::rate_pm_words(&r).unwrap();
    let has = format!(
        "± after 5 min of beats: it needs 30 rates of 10 s each, and has {}.",
        r.rate_noise_values
    );
    assert_eq!(words, has);
    assert!((3..30).contains(&r.rate_noise_values), "{words}");
    let mut with = r.clone();
    with.rate_error_s_per_day = Some(0.1234);
    let words = readouts::rate_pm_words(&with).unwrap();
    assert!(
        words.starts_with("± 0.2 s/d is one standard error (0.123, rounded up)."),
        "{words}"
    );
    // How many of the 30 are the run's own, from core (#1950).
    with.rate_own_values = 4;
    let words = readouts::rate_pm_words(&with).unwrap();
    assert!(
        words.ends_with(
            "Its scatter comes from 30 rates of 10 s each: 4 of this run's own and the 26 \
             nearest it in this take."
        ),
        "{words}"
    );
    with.rate_own_values = 42;
    let words = readouts::rate_pm_words(&with).unwrap();
    assert!(
        words.ends_with("Its scatter comes from this run's own 42 rates of 10 s each."),
        "{words}"
    );
}

/// The Amplitude figure's hover says why it has no ±: too few readings
/// in the take yet, or too few of its own in the average (#1470).
#[test]
fn the_amplitude_hover_says_why_it_has_no_plus_minus() {
    let app = synthetic(60.0, 12.0);
    let r = app.reading().unwrap();
    let mut early = r.clone();
    (early.amplitude_error_deg, early.amplitude_noise_values) = (None, 12);
    assert_eq!(
        readouts::amplitude_pm_words(&early, 10.0).as_deref(),
        Some("± after 1 min of beats: it needs 30 readings of 2 s each, and has 12.")
    );
    let mut few = r.clone();
    (
        few.amplitude_error_deg,
        few.amplitude_noise_values,
        few.amplitude_values,
    ) = (None, 30, 2);
    assert_eq!(
        readouts::amplitude_pm_words(&few, 10.0).as_deref(),
        Some(
            "No ± now: 2 of the 2 s readings in this average found the amplitude, \
             and a ± needs 3."
        )
    );
    // Under 10 s the readings are the last 10 s's, as the figure's (#1951).
    assert!(readouts::amplitude_pm_words(&few, 2.0)
        .is_some_and(|w| w.starts_with("No ± now: 2 of the 2 s readings in the last 10 s")));
    let mut with = r.clone();
    with.amplitude_error_deg = Some(12.4);
    let words = readouts::amplitude_pm_words(&with, 10.0).unwrap();
    assert!(
        words.starts_with("± 13° is one standard error (12.40, rounded up)."),
        "{words}"
    );
    // The live reading counts them as core does.
    assert!(
        r.amplitude_values > 0 && r.amplitude_noise_values <= 30,
        "{r:?}"
    );
}

/// Readings that repeat exactly say so in the Rate and Amplitude hovers,
/// in core's words with no count, before the waiting texts (#1908).
#[test]
fn a_figure_whose_readings_repeat_says_so() {
    use timegrapher_core::confidence::NoPm;
    let app = synthetic(60.0, 12.0);
    let r = app.reading().unwrap();
    let mut rate = r.clone();
    (rate.rate_error_s_per_day, rate.rate_no_pm) = (None, Some(NoPm::Repeats));
    assert_eq!(
        readouts::rate_pm_words(&rate).as_deref(),
        Some(NoPm::REPEATS_TEXT)
    );
    let mut amp = r.clone();
    (
        amp.amplitude_error_deg,
        amp.amplitude_noise_values,
        amp.amplitude_values,
        amp.amplitude_no_pm,
    ) = (None, 30, 30, Some(NoPm::Repeats));
    assert_eq!(
        readouts::amplitude_pm_words(&amp, 10.0).as_deref(),
        Some(NoPm::REPEATS_TEXT)
    );
    // The waiting reasons keep their words.
    amp.amplitude_no_pm = Some(NoPm::TooFew);
    assert!(readouts::amplitude_pm_words(&amp, 10.0)
        .is_some_and(|w| w.starts_with("No ± now: 30 of the 2 s readings")));
}

/// Lay out and paint frames without a window, in both strip directions,
/// with a synthetic watch run through the live engine.
#[test]
fn draws_a_synthetic_watch_headless() {
    let mut app = synthetic(12.0, 20.0);
    assert!(app.bench.recording.anchor.is_some(), "strip not anchored");
    let r = app.reading().unwrap();
    let rate = r.rate_s_per_day.unwrap();
    assert!((rate - 20.0).abs() < 2.0, "rate {rate}");

    let ctx = themed();
    for horizontal in [false, true] {
        app.bench.panes_view.strip.horizontal = horizontal;
        app.bench.panes_view.panes = default_layout(horizontal);
        app.bench.panes_view.follow = horizontal;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280.0, 820.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            assert!(!out.shapes.is_empty());
        }
    }
}

fn export_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-app-export-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Export as SVG: the next frame draws the pane with its name in place
/// of its toolbar and writes what it painted.
#[test]
fn a_pane_is_exported_as_an_svg_drawing() {
    let mut app = synthetic(12.0, 20.0);
    let ctx = themed();
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    let dir = export_dir("svg");
    let path = dir.join("Strip.svg");
    app.start_export(Pane::Strip, path.clone());
    let _ = ctx.run(screen(), |ctx| {
        app.export_tick(ctx);
        app.panels(ctx)
    });
    assert!(
        app.bench.panes_view.export.is_none(),
        "export still waiting"
    );
    let doc = std::fs::read_to_string(&path).unwrap();
    assert!(doc.starts_with("<svg "), "{doc}");
    assert!(doc.contains(">Paper Strip<") || doc.contains(&format!(">{}<", Pane::Strip.title())));
    assert!(
        doc.contains("<polyline") || doc.contains("<line"),
        "no lines"
    );
    // Its controls aren't in the picture, and the window's frame goes on
    // as before: the profile below keeps its toolbar (its Layout
    // setting, first in the row, stands for it).
    assert!(!doc.contains("Width"), "toolbar drawn into the picture");
    assert!(!doc.contains("Export…"), "toolbar drawn into the picture");
    assert!(
        theme::tools_drawn(&ctx).contains(&format!("{}/Layout", Pane::Sound.title())),
        "other panes lost their toolbars"
    );
    assert!(matches!(&app.message, Some((m, false)) if m.starts_with("Saved ")));
    let _ = std::fs::remove_dir_all(dir);
}

/// A map saved as SVG has each cell in its place in its colour, and
/// nothing where none was read (#4387).
#[test]
fn a_map_is_exported_to_svg_with_its_cells() {
    let nan = f64::NAN;
    let m = timegrapher_core::timefreq::TimeFrequency {
        series: "amplitude",
        method: "stft",
        unit: "deg",
        step_s: 2.0,
        window_s: Some(1200.0),
        hop_s: Some(300.0),
        period_s: vec![100.0, 10.0, 1.0],
        // The window at 1200 s was left out.
        t_s: vec![600.0, 900.0, 1500.0],
        values: vec![
            vec![1.0, 2.0, nan],
            vec![0.0, nan, 4.0],
            vec![nan, nan, 2.0],
        ],
    };
    let mut app = synthetic(2.0, 0.0);
    let dir = export_dir("map");
    let path = dir.join("Map.svg");
    app.start_export(Pane::SteadyStft, path.clone());
    let ctx = themed();
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let (base, id) = (egui_plot::Plot::new("map"), egui::Id::new("map"));
            let label = |v: f64| format!("{v}");
            crate::tfmap::draw(ui, base, id, &m, 3600.0, false, None, label, label);
        });
    });
    let picture = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Mesh(m) if m.texture_id != Default::default() => Some(m.calc_bounds()),
            _ => None,
        })
        .expect("the map's picture");
    let rect = screen().screen_rect.unwrap();
    app.pane_drawn_for_export(&ctx, rect, out.shapes, Color32::WHITE);
    let doc = std::fs::read_to_string(&path).unwrap();
    // The colour the SVG shows at `p` within the map, over its background.
    let shown = |p: egui::Pos2| -> Option<String> {
        let num = |line: &str, name: &str| -> f32 {
            let from = line.split_once(&format!(" {name}=\"")).unwrap().1;
            from.split_once('"').unwrap().0.parse().unwrap()
        };
        let rects = doc.lines().filter(|l| l.starts_with("<rect "));
        let mut over = rects.filter(|l| {
            let at = egui::pos2(num(l, "x"), num(l, "y"));
            let size = egui::vec2(num(l, "width"), num(l, "height"));
            egui::Rect::from_min_size(at, size).contains(p) && size.x < picture.width()
        });
        let fill = over.next_back()?.split_once("fill=\"").unwrap().1;
        Some(fill[..7].to_string())
    };
    let scale = timegrapher_core::timefreq::Scale::of(&m.values, false).unwrap();
    let image = crate::tfmap::image(&m, scale).unwrap();
    assert_eq!(image.size, [4, 3]);
    let cell = picture.size() / egui::vec2(4.0, 3.0);
    for (i, c) in image.pixels.iter().enumerate() {
        let (x, y) = ((i % 4) as f32, (i / 4) as f32);
        // At the middle, near each side and near a corner: no cell reaches into one that
        // wasn't read.
        for (dx, dy) in [
            (0.5, 0.5),
            (0.02, 0.5),
            (0.98, 0.5),
            (0.5, 0.02),
            (0.5, 0.98),
            (0.02, 0.02),
        ] {
            let [r, g, b, a] = c.to_array();
            let want = (a > 0).then(|| format!("#{r:02x}{g:02x}{b:02x}"));
            let at = picture.min + cell * egui::vec2(x + dx, y + dy);
            assert_eq!(shown(at), want, "cell {x}, {y} at {dx}, {dy}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Export as PNG: a screenshot is asked for, and the pane is cut from it.
#[test]
fn a_pane_is_exported_as_a_png_from_a_screenshot() {
    let mut app = synthetic(12.0, 20.0);
    let ctx = themed();
    let _ = ctx.run(screen(), |ctx| app.panels(ctx));
    let dir = export_dir("png");
    let path = dir.join("Strip.png");
    app.start_export(Pane::Strip, path.clone());
    let out = ctx.run(screen(), |ctx| {
        app.export_tick(ctx);
        app.panels(ctx)
    });
    let asked = out
        .viewport_output
        .values()
        .flat_map(|v| &v.commands)
        .any(|c| matches!(c, egui::ViewportCommand::Screenshot(_)));
    assert!(asked, "no screenshot asked for");
    let rect = app
        .bench
        .panes_view
        .export
        .as_ref()
        .and_then(|e| e.rect)
        .expect("pane drawn");
    // The window as a screen of one colour, the pane's corner marked.
    let mut image = egui::ColorImage::filled([1280, 820], Color32::from_gray(40));
    let corner = rect.min.round();
    image.pixels[corner.y as usize * 1280 + corner.x as usize] = Color32::RED;
    let mut input = screen();
    input.events.push(egui::Event::Screenshot {
        viewport_id: egui::ViewportId::ROOT,
        user_data: Default::default(),
        image: std::sync::Arc::new(image),
    });
    let _ = ctx.run(input, |ctx| {
        app.export_tick(ctx);
        app.panels(ctx)
    });
    assert!(
        app.bench.panes_view.export.is_none(),
        "export still waiting"
    );
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    assert_eq!(info.width, rect.width().round() as u32);
    assert_eq!(info.height, rect.height().round() as u32);
    assert_eq!(&buf[..4], &[255, 0, 0, 255], "not cut at the pane");
    let _ = std::fs::remove_dir_all(dir);
}

/// A pane that's never drawn gives up with a message, not a wait.
#[test]
fn an_export_that_cannot_be_drawn_gives_up() {
    let mut app = synthetic(2.0, 0.0);
    let ctx = themed();
    app.start_export(Pane::Strip, export_dir("never").join("x.png"));
    for _ in 0..61 {
        let _ = ctx.run(screen(), |ctx| app.export_tick(ctx));
    }
    assert!(app.bench.panes_view.export.is_none());
    assert!(matches!(&app.message, Some((_, true))));
}

/// Clipped sound, which bears on the amplitude and the beat error, shows
/// once, in the status bar's chip (#1975), with nothing pushed in over
/// the readings; a stored clock error is
/// in Settings, not on the Rate card, the corrected rate in the Rate
/// figure's hover.
#[test]
fn clipping_shows_in_a_chip_and_the_true_clock_in_the_rate_hover() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    let audio = generate(
        &SynthConfig {
            duration_s: 12.0,
            rate_s_per_day: 10.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let peak = audio.samples.iter().fold(0f32, |m, v| m.max(v.abs()));
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        let hot: Vec<f32> = b
            .iter()
            .map(|v| (v * 4.0 / peak).clamp(-1.0, 1.0))
            .collect();
        live.push(&hot);
    }
    // The figures read as a file are in, however busy the machine (#1987).
    live.read_as_file_now();
    app.bench.recording.clock = Some(clockstore::DeviceClock {
        device: "syn".into(),
        id: None,
        port: None,
        ppm: 20.0,
        ppm_sd: None,
        span_s: 600.0,
        measured_utc: "2026-10-10T13:00:00Z".into(),
        source: "measure".into(),
    });
    let ctx = themed();
    let mut text = String::new();
    for w in [400.0, 400.0, 1610.0, 1610.0, 1610.0] {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 820.0),
            )),
            ..Default::default()
        };
        text = painted_text(&ctx.run(input, |ctx| app.panels(ctx)));
    }
    assert!(!text.contains("Clipping on"), "no banner: {text}");
    assert_eq!(
        text.lines().filter(|l| l.contains("% Clipped")).count(),
        1,
        "{text}"
    );
    // The clock kept is Settings' to show.
    assert!(!text.contains("20.0 ppm slow"), "{text}");
    // The rate on it, in the Rate figure's hover: 20 ppm slow takes
    // 1.7 s/d off a rate read on the card.
    let card = app.reading().unwrap().rate_s_per_day.unwrap();
    let shown = timegrapher_core::figure_text::true_minus(&format!(
        "{:+.1}",
        clockstore::correct_rate(card, 20.0)
    ));
    let hover = app.true_clock_words(card).expect("a clock kept");
    assert!(hover.starts_with(&format!("True Clock {shown}")), "{hover}");
}

/// The window before anything is open, with a problem showing, in both
/// themes.
#[test]
fn draws_the_empty_and_error_states() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.error("Can't read take.flac".into());
    let ctx = themed();
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.set_theme(theme);
        frames(&mut app, &ctx, 2);
    }
    app.message = None;
    app.bench.recording.input = Input::File;
    frames(&mut app, &ctx, 1);
}

/// A long run keeps the tick and tock sound every 2 s for its last hour
/// and one a minute before that (#483): 80 h of it is under 7,000
/// sounds, about 45 MB, where every 2 s was 144,000, about 1 GB.
#[test]
fn a_long_runs_sound_is_kept_thinned_before_its_last_hour() {
    use scope_panes::{kept_sound, thin_sound};
    use timegrapher_core::profile::{SOUND_FULL_S, SOUND_OLD_EVERY_S};
    let sides: Profiles = [None, None];
    let mut h: Vec<(f64, Profiles)> = Vec::new();
    let mut t = 0.0;
    while t <= 80.0 * 3600.0 {
        h.push((t, sides.clone()));
        thin_sound(&mut h);
        t += SOUND_EVERY_S;
    }
    assert!(h.len() < 7_000, "{}", h.len());
    let last = h.last().unwrap().0;
    let full: Vec<f64> = h
        .iter()
        .map(|e| e.0)
        .filter(|&t| t >= last - SOUND_FULL_S)
        .collect();
    assert_eq!(full.len(), 1801);
    assert!(full
        .windows(2)
        .all(|w| (w[1] - w[0] - SOUND_EVERY_S).abs() < 1e-9));
    assert!(h
        .windows(2)
        .filter(|w| w[1].0 < last - SOUND_FULL_S)
        .all(|w| (w[1].0 - w[0].0 - SOUND_OLD_EVERY_S).abs() < 1e-6));
    assert_eq!(h[0].0, 0.0);

    // A moment of the last hour shows the sound of its 2 s; an older one
    // the sound of its minute, at the time it was kept.
    assert_eq!(kept_sound(&h, last - 1.0).map(|e| e.0), Some(last - 2.0));
    assert_eq!(kept_sound(&h, 3600.0 + 59.0).map(|e| e.0), Some(3600.0));
    assert_eq!(kept_sound(&h, 3600.0 + 61.0).map(|e| e.0), Some(3660.0));
    // A moment beyond what was kept shows none.
    assert!(kept_sound(&h, last + 3.0).is_none());
    assert!(kept_sound(&h, -1.0).is_none());
}

/// Within the last hour a gap in the sound kept is not filled by the
/// sound before it, as before (#483): only an older moment reaches back
/// up to a minute.
#[test]
fn a_recent_gap_in_the_sound_kept_shows_none() {
    use scope_panes::kept_sound;
    let sides: Profiles = [None, None];
    let h: Vec<(f64, Profiles)> = [0.0, 2.0, 4.0, 30.0, 32.0]
        .into_iter()
        .map(|t| (t, sides.clone()))
        .collect();
    assert_eq!(kept_sound(&h, 5.0).map(|e| e.0), Some(4.0));
    assert!(kept_sound(&h, 20.0).is_none());
    assert_eq!(kept_sound(&h, 31.0).map(|e| e.0), Some(30.0));
}

/// A reading card's sparkline reads the card's own figure each second over
/// the last minute, the figure itself last, and a second look from the
/// seconds it kept gives the same (Reading Card Sparklines).
#[test]
fn a_cards_sparkline_is_its_figure_over_the_last_minute() {
    let app = synthetic(90.0, 20.0);
    let r = app.reading().expect("a reading");
    let pts = app.spark_trend(&r);
    let last = pts.last().expect("points");
    assert_eq!(last.t, r.time_s);
    assert_eq!(last.rate_s_per_day, r.rate_s_per_day);
    assert!(pts.len() >= 59 && pts.len() <= 61, "{}", pts.len());
    assert!(
        pts.first().unwrap().t > r.time_s - 61.0,
        "{:?}",
        pts.first()
    );
    let rates: Vec<f64> = pts.iter().filter_map(|p| p.rate_s_per_day).collect();
    assert!(rates.len() > 40, "{rates:?}");
    assert!(rates.iter().all(|v| (v - 20.0).abs() < 2.0), "{rates:?}");
    // Read again, the kept seconds give the same points.
    assert_eq!(app.spark_trend(&r), pts);
}

/// With the strip's newest edge in a masked stretch, the Scope says
/// "Masked at" as the Tick Tock Profile does, by the same rule, and draws
/// no beats there.
#[test]
fn the_scope_says_masked_where_the_profile_does() {
    let mut app = synthetic(30.0, 0.0);
    let end = app.latest_s() - 5.0;
    app.bench.panes_view.strip_end = Some(end);
    let end = app.strip_end_s();
    app.bench.take.masked = vec![(end - 15.0, end + 1.0)];
    let at = length_text(end);
    let line = Some(format!("Masked at {at}"));
    assert_eq!(app.profiles_at(end).line, line);
    let ctx = themed();
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.scope_pane(ui));
    });
    let scope = painted_text(&out);
    assert!(scope.contains(&format!("Masked at {at}")), "{scope}");
}

/// The Tick Tock Profile withholds while the reading cards do: it
/// describes the same beats as the readings, so it never shows a shape
/// and its facts beside cards that say there is no figure (#1965, #2123).
/// A masked moment still says so.
#[test]
fn the_profile_withholds_while_the_cards_do() {
    let sides = synthetic(30.0, 0.0)
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .tick_profiles()
        .clone();
    assert!(sides.iter().all(Option::is_some), "a watch's profiles");
    let kept = |k: usize| {
        let sides = sides.clone();
        let span_s = 10.0;
        (2.0 * k as f64, scope_panes::Kept { span_s, sides })
    };
    let mut app = synthetic(30.0, 0.0);
    app.bench.results.sound_history = (5..=15).map(kept).collect();
    let end = app.strip_end_s();
    // Figures on the cards: the profiles.
    assert_eq!(app.cards_unheard(), None);
    let s = app.profiles_at(end);
    assert!(s.line.is_none() && s.profiles.iter().all(Option::is_some));
    // Silence after the shape was kept: the cards say no beats were
    // heard, and the Profile shows no shape and no facts, though one was
    // kept.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "quiet".into());
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &vec![0.0_f32; 48_000 * 30]);
    app.bench.results.sound_history = (5..=15).map(kept).collect();
    let end = app.strip_end_s();
    let (title, _) = app.cards_unheard().expect("the cards wait");
    assert_eq!(title, "No Beats Heard");
    let s = app.profiles_at(end);
    assert!(s.profiles.iter().all(Option::is_none) && !s.masked);
    let ctx = themed();
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.sound_pane(ui));
    });
    let drawn = painted_text(&out);
    let wait = drawn.contains("No Beats Heard") && !drawn.contains("yet");
    assert!(
        !drawn.contains("Unlock") && wait,
        "the cards' wait, no facts: {drawn}"
    );
    // Masked there: said as masked, as the strip's hatching says it.
    app.bench.take.masked = vec![(end - 15.0, end + 1.0)];
    let s = app.profiles_at(end);
    assert_eq!(s.line, Some(format!("Masked at {}", length_text(end))));
    assert!(s.masked);
}

/// Tick's and Tock's amplitudes are at the amplitude's place, 1°, as
/// the figure beside them and the CLI write them, whatever the ± (#1470).
#[test]
fn tick_and_tock_take_the_amplitudes_decimals() {
    assert_eq!(
        readouts::sides_text(279.494, 279.571, Some(0.04)),
        "Tick 279°, Tock 280°: each side's own amplitude."
    );
    // With no ±, the amplitude's base decimals, as before.
    let base = |x| {
        timegrapher_core::library::fixed_text(x, timegrapher_core::library::base_digits::AMPLITUDE)
    };
    assert_eq!(
        readouts::sides_text(279.494, 279.571, None),
        format!(
            "Tick {}°, Tock {}°: each side's own amplitude.",
            base(279.494),
            base(279.571)
        )
    );
}

/// The Amplitude card's hover gives Tick and Tock at the amplitude's
/// place, as its figure (#1114, #1470).
#[test]
fn the_amplitude_hover_gives_tick_and_tock_the_live_decimals() {
    // Past the 30 amplitude windows the ± takes its scatter from (#1470).
    let mut app = synthetic(90.0, 5.0);
    let r = app.reading().expect("a reading");
    let (Some(a), Some(b), Some(se)) = (
        r.amplitude_even_deg,
        r.amplitude_odd_deg,
        r.amplitude_error_deg,
    ) else {
        panic!("the synthetic take reads both sides and a ±: {r:?}");
    };
    let want = readouts::sides_text(a, b, Some(se));
    // The ± never moves the place (#1470).
    assert_eq!(want, readouts::sides_text(a, b, None));
    let figure = readouts::amplitude_figure(&r).expect("a figure");
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut at = None;
    let mut text = String::new();
    for _ in 0..6 {
        let input = egui::RawInput {
            events: at.map(egui::Event::PointerMoved).into_iter().collect(),
            ..screen()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        at = at.or_else(|| {
            out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if figure.starts_with(t.galley.text()) => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
        });
        text = painted_text(&out);
    }
    assert!(at.is_some(), "{figure} drawn: {text}");
    assert!(text.contains(&want), "{want} in: {text}");
}

/// The timed clock's hint writes the ppm and its ± at the clock's place,
/// 0.1 ppm, the ± rounded up there (#1470), and the sign is said in words
/// after it.
#[test]
fn a_timed_clocks_figures_are_at_its_place() {
    use super::readouts::timed_clock_text;
    assert_eq!(timed_clock_text(0.84, 0.06), "0.8 ± 0.1");
    assert_eq!(timed_clock_text(-20.24, 0.3), "20.2 ± 0.3");
    assert_eq!(timed_clock_text(0.84, 0.0004), "0.8 ± 0.1");
}

/// A card with limits always shows a chip, shortened in steps where it
/// doesn't fit and never dropped (Hugh, #1808): the first limit and how
/// many more, then how many, then a bare warning chip. With no room for
/// any words beside the caption, the chip goes to the trend row's end
/// (#2332), bare where that has no room for words either.
#[test]
fn a_cards_limits_chip_shortens_and_is_never_dropped() {
    let two = [
        (
            "breaks from the clock log".to_string(),
            "Breaks.".to_string(),
        ),
        ("1 faint side left out".to_string(), "Faint.".to_string()),
    ];
    let one = &two[..1];
    let any = |_: &str| true;
    assert_eq!(
        readouts::limits_chip_words(&two, any),
        "Breaks From the Clock Log +1"
    );
    assert_eq!(
        readouts::limits_chip_words(one, any),
        "Breaks From the Clock Log"
    );
    let short = |w: &str| w.len() <= 8;
    assert_eq!(readouts::limits_chip_words(&two, short), "2 limits");
    assert_eq!(readouts::limits_chip_words(one, short), "1 limit");
    assert_eq!(readouts::limits_chip_words(&two, |_| false), "");
    // At its narrowest, the bare chip is drawn: the warning's triangle,
    // and none of the limits' words.
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let drawn = |limits: &[(String, String)]| {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 24.0));
        let spark = egui::Rect::from_min_size(egui::pos2(10.0, 40.0), egui::vec2(20.0, 18.0));
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let moved =
                    readouts::card_title(ui, rect, "Amplitude", &["Help."], limits, (None, false));
                assert_eq!(moved, !limits.is_empty());
                let _ = readouts::trend_chip(ui, spark, "Amplitude", limits, moved);
            });
        });
        let paths = out
            .shapes
            .iter()
            .filter(|c| matches!(&c.shape, egui::Shape::Path(p) if p.closed && p.points.len() == 3))
            .count();
        (paths, painted_text(&out))
    };
    let (none, _) = drawn(&[]);
    let (bare, text) = drawn(&two);
    assert_eq!((none, bare), (0, 1), "{text}");
    assert!(
        !text.contains("limit") && !text.contains("Breaks"),
        "{text}"
    );
}

/// At 1600 wide, the Amplitude card's title with Walter's two limits
/// from #1800 ("breaks from the clock log" and "1 faint side left out")
/// has no room for the first limit's words, and still shows a chip, its
/// count (#1808).
#[test]
fn two_limits_show_a_chip_at_1600() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1600.0, 900.0),
        )),
        ..Default::default()
    };
    // The Amplitude card's title row, as the window lays it out: from its
    // caption to the end of its "?".
    let mut out = ctx.run(input(), |ctx| app.panels(ctx));
    for _ in 0..2 {
        out = ctx.run(input(), |ctx| app.panels(ctx));
    }
    let texts: Vec<(String, egui::Rect)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect();
    let caption = texts
        .iter()
        .find(|t| t.0 == "Amplitude")
        .expect("its caption")
        .1;
    let help = texts
        .iter()
        .filter(|t| t.0 == "?" && t.1.min.x > caption.max.x)
        .map(|t| t.1)
        .min_by(|a, b| a.min.x.total_cmp(&b.min.x))
        .expect("its ?");
    let rect = egui::Rect::from_min_max(
        egui::pos2(caption.min.x, caption.min.y - 4.0),
        egui::pos2(help.max.x + 4.0, caption.max.y + 4.0),
    );
    let limits = [
        (
            "breaks from the clock log".to_string(),
            "Breaks.".to_string(),
        ),
        ("1 faint side left out".to_string(), "Faint.".to_string()),
    ];
    let title = egui::Context::default();
    theme::install(&title);
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&title.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                readouts::card_title(ui, rect, "Amplitude", &["Help."], &limits, (None, false));
            });
        }));
    }
    assert!(
        !text.contains("Breaks From the Clock Log"),
        "{rect:?}: {text}"
    );
    assert!(text.lines().any(|l| l == "2 limits"), "{rect:?}: {text}");
}

/// A watch heard while it settles at the start of a take: nothing is read
/// yet, but the strip shows its beats, not "no regular beat" (Peter,
/// 2026-11-18, a 30 s settle at the start said so for all 30 s while the
/// Scope and Tick Tock Profile showed the beats). Noise while settling is
/// still no watch: see [`noise_while_settling_is_still_no_watch`].
#[test]
fn a_watch_heard_while_it_settles_is_no_missing_watch() {
    let mut app = synthetic(20.0, 0.0);
    let base = std::env::temp_dir().join(format!("tg-settle-heard-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    // Listening, as the watch settles live.
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.bench.session.set_settle_s(30.0);
    app.bench.session.start_settle(0.0);
    // Nothing read while settling: no reading kept as heard.
    app.bench.results.trend.clear();
    assert!(app.settling_left().is_some());
    assert!(app.reading().is_none(), "nothing is read while settling");
    assert!(!app.no_watch_yet(), "its beats are heard");
    let _ = std::fs::remove_dir_all(base);
}

/// The reading cards' title rows and figures across a window `w` wide:
/// each caption's text, where it is drawn and the "?"s right of the first
/// reading card's left edge; and each figure's size.
pub(super) struct CardRow {
    pub(super) captions: Vec<(String, egui::Rect)>,
    marks: usize,
    figures: Vec<f32>,
    /// The right edge of the rate's unit, "s/d", whole.
    rate_unit_right: Option<f32>,
    /// Where limits chips are drawn: rounded plates 18 pt tall.
    pub(super) chips: Vec<egui::Rect>,
    /// Where each trend line's last point is drawn.
    last_points: Vec<egui::Pos2>,
}

/// Every shape in `shape`, those in a list one by one.
fn flat(shape: &egui::Shape, into: &mut Vec<egui::Shape>) {
    match shape {
        egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, into)),
        s => into.push(s.clone()),
    }
}

/// Draws the bench, its readings pinned, `w` wide, after `pointer` (if
/// any) has rested on a spot.
pub(super) fn card_row(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    w: f32,
    pointer: Option<egui::Pos2>,
) -> (CardRow, String) {
    let r = app.reading().expect("a reading");
    // The figures there are (a watch with no unlock gives no amplitude).
    let figures: Vec<String> = [
        readouts::rate_figure(&r),
        readouts::amplitude_figure(&r),
        readouts::beat_error_figure(&r),
    ]
    .into_iter()
    .flatten()
    .collect();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 800.0));
    let mut out = None;
    for pass in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: pointer
                .filter(|_| pass > 0)
                .map(egui::Event::PointerMoved)
                .into_iter()
                .collect(),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.expect("drawn");
    let mut texts = Vec::new();
    for c in &out.shapes {
        if let egui::Shape::Text(t) = &c.shape {
            let size = t
                .galley
                .job
                .sections
                .first()
                .map_or(0.0, |s| s.format.font_id.size);
            texts.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
                size,
            ));
        }
    }
    let captions: Vec<(String, egui::Rect)> = ["Rate", "Amplitude", "Beat Error", "Amp.", "B.E."]
        .iter()
        .filter_map(|c| texts.iter().find(|t| t.0 == *c && t.1.top() < 120.0))
        .map(|t| (t.0.clone(), t.1))
        .collect();
    let left = captions.first().map_or(f32::MAX, |c| c.1.left()) - 1.0;
    let marks = texts
        .iter()
        .filter(|t| t.0 == "?" && t.1.left() > left && t.1.top() < 120.0)
        .count();
    let figures = figures
        .iter()
        .map(|f| {
            texts
                .iter()
                .find(|t| t.0.contains(f.trim_start_matches(['-', '+', '−'])))
                .unwrap_or_else(|| panic!("{w}: no {f} drawn in {texts:?}"))
                .2
        })
        .collect();
    let rate_unit_right = texts
        .iter()
        .find(|t| t.0 == "s/d" && t.1.top() < 120.0)
        .map(|t| t.1.right());
    let mut shapes = Vec::new();
    out.shapes.iter().for_each(|c| flat(&c.shape, &mut shapes));
    let chips = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r)
                if (r.rect.height() - 18.0).abs() < 0.5
                    && r.corner_radius == egui::CornerRadius::same(9)
                    && r.rect.top() < 160.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect();
    let last_points = shapes
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Circle(c) if (c.radius - 2.5).abs() < 0.01 && c.center.y < 160.0 => {
                Some(c.center)
            }
            _ => None,
        })
        .collect();
    (
        CardRow {
            captions,
            marks,
            figures,
            rate_unit_right,
            chips,
            last_points,
        },
        painted_text(&out),
    )
}

/// At 800 the reading cards go without their "?": each caption is whole
/// and carries the help the "?" gave, on a hover (Hugh on #1954).
#[test]
fn at_800_the_reading_cards_captions_are_whole_and_carry_the_help() {
    let mut app = synthetic(60.0, 20.0);
    app.bench.panes_view.readings_pinned = true;
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let (row, _) = card_row(&mut app, &ctx, 800.0, None);
    let names: Vec<&str> = row.captions.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(names, ["Rate", "Amplitude", "Beat Error"]);
    assert_eq!(row.marks, 0, "no \"?\" on the reading cards");
    for (caption, help) in [
        ("Rate", help::RATE[0]),
        ("Amplitude", help::AMPLITUDE[0]),
        ("Beat Error", help::BEAT_ERROR[0]),
    ] {
        let at = row
            .captions
            .iter()
            .find(|c| c.0 == caption)
            .expect("drawn")
            .1
            .center();
        let (_, shown) = card_row(&mut app, &ctx, 800.0, Some(at));
        let start: String = help.chars().take(40).collect();
        assert!(shown.contains(&start), "{caption}'s hover: {shown}");
    }
    // With room, the "?"s are back.
    let (wide, _) = card_row(&mut app, &ctx, 1000.0, None);
    assert_eq!(wide.marks, 3);
}

/// At 800 a reading card's limits chip sits at the right end of its trend
/// row, under the figure, so its caption stays whole: inside the card and
/// clear of the trend's last point (Hugh on #2026; Walter found "B.E."
/// with a caveat on a stopped watch). Every reading card places it by the
/// one `readouts::trend_chip`.
#[test]
fn at_800_a_caveat_leaves_the_reading_cards_captions_whole() {
    // A watch whose unlock makes no sound: its beat error is timed from
    // the drop, a caveat on the Beat Error card alone.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    let mut cfg = SynthConfig {
        duration_s: 120.0,
        rate_s_per_day: 20.0,
        ..Default::default()
    };
    cfg.sounds[0].gain = 0.0;
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &audio.samples);
    app.poll();
    app.refresh_trend();
    app.bench.panes_view.readings_pinned = true;
    let caveats = app.reading().expect("a reading").caveats;
    assert!(
        reading_limits("Rate", &caveats, 52.0, 30, false).is_empty()
            && !reading_limits("Beat Error", &caveats, 52.0, 30, false).is_empty(),
        "a Beat Error caveat alone: {caveats:?}"
    );
    let ctx = themed();
    let (row, text) = card_row(&mut app, &ctx, 800.0, None);
    let names: Vec<&str> = row.captions.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(names, ["Rate", "Amplitude", "Beat Error"], "{text}");
    assert_eq!(
        row.chips.len(),
        1,
        "Beat Error's chip alone: {:?}",
        row.chips
    );
    let inner = readouts::six_widths(800.0 - 24.0 - 52.0, theme::GAP)[2] - 2.0 * 16.0;
    let rect = row.captions[2].1;
    let card = rect.left()..=rect.left() + inner + 0.5;
    let chip = row.chips[0];
    assert!(
        card.contains(&chip.left()) && card.contains(&chip.right()),
        "the chip {chip:?} inside Beat Error's card {card:?}"
    );
    assert!(chip.top() > rect.bottom(), "the chip in the title row");
    let last = row
        .last_points
        .iter()
        .find(|p| card.contains(&p.x))
        .expect("Beat Error's trend drawn");
    assert!(
        !chip.expand(2.5).contains(*last),
        "the chip {chip:?} on the trend's last point {last:?}"
    );
}

/// At 1000 the Rate card's limits chip has no room beside "Rate" and its
/// "?", so it goes to the trend row's end, as the other cards' do, and is
/// never dropped (Hugh, #1808; Trevor on #2882). A rate far from every
/// standard rate on Auto gives the Rate card its one limit.
#[test]
fn at_1000_the_rate_cards_chip_goes_to_its_trend_row() {
    let mut app = synthetic_set(60.0, -2174.4, None, |_| 280.0, |_| 0.0);
    app.bench.panes_view.readings_pinned = true;
    let caveats = app.reading().expect("a reading").caveats;
    assert!(
        !reading_limits("Rate", &caveats, 52.0, 30, false).is_empty(),
        "a Rate limit: {caveats:?}"
    );
    let ctx = themed();
    let (row, text) = card_row(&mut app, &ctx, 1000.0, None);
    let rate = row.captions.iter().find(|c| c.0 == "Rate").expect("Rate").1;
    let next = row.captions[1].1.left();
    let chips: Vec<_> = row
        .chips
        .iter()
        .filter(|c| c.left() >= rate.left() - 1.0 && c.right() <= next)
        .collect();
    assert_eq!(
        chips.len(),
        1,
        "the Rate card's chip: {:?}\n{text}",
        row.chips
    );
    assert!(
        chips[0].top() > rate.bottom(),
        "under the title row, at the trend row's end: {:?}",
        chips[0]
    );
}

/// The three reading figures share one size at every width, the largest
/// at which each card's figure and unit fit whole; a long rate takes the
/// others down with it rather than its unit being cut (Hugh on #1976).
#[test]
fn the_reading_figures_share_one_size() {
    for rate in [20.0, -2174.4] {
        // Set to 28,800: on Auto, −2174.4 s/d is past every standard
        // rate's reach and reads no rate (#2223).
        let mut app = synthetic_set(60.0, rate, Some(28_800), |_| 280.0, |_| 0.0);
        app.bench.panes_view.readings_pinned = true;
        let ctx = themed();
        for w in [800.0, 1000.0, 1920.0] {
            let (row, _) = card_row(&mut app, &ctx, w, None);
            let f = &row.figures;
            assert!(
                f.len() == 3 && f[0] > 0.0 && f.iter().all(|s| *s == f[0]),
                "{rate} at {w}: {f:?}"
            );
            // The unit whole, inside the rate card: left of the next
            // card's caption less the gap between cards.
            let next = row.captions[1].1.left() - theme::GAP - 16.0;
            let unit = row.rate_unit_right.expect("the unit drawn whole");
            assert!(
                unit <= next + 8.0,
                "{rate} at {w}: s/d ends at {unit}, the card at {next}"
            );
        }
    }
}

/// An opened take moved back into its first 10 s: no figure, and "Under
/// 10 s Heard" in its place, never "Listening", a wait an opened take
/// can't end (Hugh 210 on #3332); never a rate read from the stand's
/// noise (#2014, Hugh). From 10 s the figures are back.
#[test]
fn an_opened_take_moved_back_into_its_first_ten_seconds_says_under_ten_seconds_heard() {
    use timegrapher_core::measure::{HeardSince, LISTENING_TITLE};
    let ctx = themed();
    // A watch's beats opened with no snippets: their sound can't be
    // judged, so under 10 s of sound there is no verdict yet.
    let mut app = synthetic(30.0, 20.0);
    let live = app.bench.recording.live.as_ref().expect("live");
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: live.duration_s(),
        bph: live.bph().expect("bph"),
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: live.beats().to_vec(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
        log,
        timegrapher_core::live::LiveConfig::default(),
    ));
    let cards = |app: &TimegrapherApp| {
        let out = ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = app.readouts(ui);
            });
        });
        painted_text(&out)
    };
    app.bench.panes_view.strip_end = Some(6.0);
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.listening, Some(HeardSince::Start), "{r:?}");
    assert_eq!(r.rate_s_per_day, None);
    let early = cards(&app);
    let title = "Under 10 s Heard";
    let (head, tail) = title.rsplit_once(' ').expect("words");
    assert_eq!(painted(&early, head), 3, "{early}");
    assert_eq!(painted(&early, tail), 3, "{early}");
    assert!(!early.contains(LISTENING_TITLE), "{early}");
    assert!(!early.contains("s/d"), "{early}");
    app.bench.panes_view.strip_end = Some(25.0);
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.listening, None);
    assert!(r.rate_s_per_day.is_some(), "{r:?}");
    assert!(!cards(&app).contains(LISTENING_TITLE));
}

/// The reading cards' painted text, as one string.
pub(super) fn cards_text(app: &TimegrapherApp, ctx: &egui::Context) -> String {
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let _ = app.readouts(ui);
        });
    });
    painted_text(&out)
}

/// How many times `word` is painted in `text`, one shape a line.
pub(super) fn painted(text: &str, word: &str) -> usize {
    text.lines().filter(|l| *l == word).count()
}

/// While the watch settles after a move, the Rate, Amplitude and Beat
/// Error cards wait alike: each counts the settle down in the figure's
/// place, not a bare "—" on two of them. The signal stays in the status
/// bar all the while (#2007).
#[test]
fn every_reading_card_counts_the_settle_down_and_the_signal_stays() {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-settle-wait-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "settle".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 52.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let (before, after) = audio.samples.split_at(30 * 48_000);
    let (during, rest) = after.split_at(5 * 48_000);
    let push = |app: &mut TimegrapherApp, x: &[f32]| {
        hear_all(app.bench.recording.live.as_mut().expect("live"), x);
    };
    push(&mut app, before);
    app.bench.session.set_settle_s(20.0);
    app.bench
        .recording
        .live
        .as_mut()
        .expect("live")
        .new_stretch();
    app.bench.session.start_settle(30.0);
    push(&mut app, during);
    let left = app.settle_count().expect("settling");
    assert!(app.reading().is_none(), "nothing is read while settling");
    let text = cards_text(&app, &ctx);
    // "Settling," over "15 s", on each of the three cards.
    let title = Wait::Settling { left_s: left }.title();
    let (head, secs) = title.split_once(' ').expect("two words");
    assert_eq!(painted(&text, head), 3, "{text}");
    assert_eq!(painted(&text, secs), 3, "{text}");
    let why = app.waiting(None).expect("a wait").1;
    assert!(
        why.starts_with(&Wait::Settling { left_s: left }.text()),
        "{why}"
    );
    // The signal is the sound's own, not withheld with the readings.
    assert!(app.signal().is_some(), "signal while settling");
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.status_facts(ui));
        });
    });
    assert!(
        painted_text(&out)
            .lines()
            .any(|l| l.starts_with("signal ") && l.ends_with('×')),
        "{}",
        painted_text(&out)
    );
    // Settled: the figures, and no settle words.
    push(&mut app, rest);
    assert!(app.settling_left().is_none());
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, head), 0, "{text}");
    assert!(text.contains("s/d"), "{text}");
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Listening to silence past the first 10 s, every reading card says
/// "Waiting for Beats", with why in its hover, never a bare "—" (#2007).
/// The status bar keeps "signal" in its place with a "—". Stopped, they
/// say "No Beats Heard" instead.
#[test]
fn silence_waits_for_beats_on_every_card() {
    use timegrapher_core::measure::WAITING_FOR_BEATS;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-silence-wait-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "silence".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let quiet = vec![0.0_f32; 960];
    for _ in 0..15 * 50 {
        app.bench
            .recording
            .live
            .as_mut()
            .expect("live")
            .push(&quiet);
    }
    let r = app.reading().expect("a reading");
    assert!(r.bph.is_none() && r.listening.is_none(), "{r:?}");
    let text = cards_text(&app, &ctx);
    // "Waiting" over "for Beats" on each of the three cards.
    let (head, tail) = WAITING_FOR_BEATS.split_once(' ').expect("words");
    assert_eq!(painted(&text, head), 3, "{text}");
    assert_eq!(painted(&text, tail), 3, "{text}");
    // Why, in the hover: no beat at all, not a figure short of beats.
    let why = app.waiting(Some(&r)).expect("a wait").1;
    assert_eq!(why, "The figures need a watch's beats: none are heard yet.");
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.status_facts(ui));
        });
    });
    assert!(
        painted_text(&out).lines().any(|l| l.starts_with("signal ")),
        "{}",
        painted_text(&out)
    );
    // Stopped after the silence: a fact, not a wait (Hugh on #2036).
    app.stop();
    assert!(!app.running() && app.bench.recording.live.is_some());
    let r = app.card_reading().expect("a reading");
    assert!(r.bph.is_none(), "{r:?}");
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, "No Beats"), 3, "{text}");
    assert_eq!(painted(&text, "Heard"), 3, "{text}");
    assert!(!text.contains("Waiting") && !text.contains("Not"), "{text}");
    assert_eq!(
        app.waiting(Some(&r)).expect("a wait"),
        (
            "No Beats Heard".to_string(),
            "The figures need a watch's beats: none were heard in this stretch.".to_string()
        )
    );
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A test set up and waiting for Start Test: every reading card says it
/// waits for the Start, not for beats no one is listening for (#2007).
#[test]
fn a_test_set_up_waits_for_its_start_on_every_card() {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.live = None;
    app.bench.test.test_ready = Some(NewTake::Positions);
    assert!(app.ready_test().is_some());
    let text = cards_text(&app, &ctx);
    let title = Wait::TestStart.title();
    assert_eq!(title, "Waiting for Start");
    assert_eq!(painted(&text, "Waiting"), 3, "{text}");
    assert_eq!(painted(&text, "for Start"), 3, "{text}");
    assert!(!text.contains("Beats"), "{text}");
    assert_eq!(
        app.waiting(None).expect("a wait").1,
        "The figures need the test started: Start Test on the Listen card starts it."
    );
}

/// A card whose figure hasn't come yet on a stretch still short of beats
/// waits for more beats; on a long enough stretch, or where its own limit
/// says why it is empty, it doesn't claim more beats will bring it. The
/// cards' shared wait comes first (#2007).
#[test]
fn a_card_waits_for_more_beats_only_on_a_short_stretch() {
    use super::readouts::card_wait;
    use timegrapher_core::measure::Wait;
    let app = synthetic(30.0, 5.0);
    let mut r = app.reading().expect("a reading");
    let more = Some((Wait::MoreBeats.title(), Wait::MoreBeats.text()));
    r.caveats = vec![Caveat::ShortSpan { span_s: 6.0 }];
    assert_eq!(card_wait(None, Some(&r), false, false), more);
    assert_eq!(
        card_wait(None, Some(&r), true, false),
        None,
        "its figure is in"
    );
    assert_eq!(
        card_wait(None, Some(&r), false, true),
        None,
        "said on the card"
    );
    assert_eq!(card_wait(None, None, false, false), None);
    r.caveats.clear();
    assert_eq!(card_wait(None, Some(&r), false, false), None, "long enough");
    let shared = ("Listening".to_string(), "why".to_string());
    assert_eq!(
        card_wait(Some(&shared), Some(&r), true, false),
        Some(shared)
    );
}

/// A finished take whose every amplitude side read out of range at the
/// lift in use says so on the Amplitude card, in core's words, and never
/// that it waits for more beats (Walter 78, #2578).
#[test]
fn an_amplitude_out_of_range_is_said_not_waited_for() {
    use super::readouts::{amplitude_out_words as words, amplitude_said as said, card_wait};
    use timegrapher_core::measure::{OutOfRange, Wait};
    let mut r = synthetic(30.0, 5.0).reading().expect("a reading");
    let (sides, windows, two_sided, windows_in_span) = (6, 3, 0, 5);
    let out = Caveat::AmplitudeOutOfRange(OutOfRange {
        sides,
        windows,
        two_sided,
        windows_in_span,
    });
    let short = Caveat::ShortSpan { span_s: 6.0 };
    r.caveats = vec![short, out];
    assert!(said(&r.caveats) && !said(&[short]));
    assert_eq!(card_wait(None, Some(&r), false, said(&r.caveats)), None);
    // In the figure's place, core's title with the caveat's sentence.
    let long = out.long(Some(52.0)).unwrap();
    assert_eq!(
        words(&r.caveats, true, 52.0),
        Some((Wait::OutOfRange.title(), long))
    );
    assert_eq!(Wait::OutOfRange.title(), "Out of Range");
    assert_eq!(words(&r.caveats, false, 52.0), None, "a figure");
    assert_eq!(words(&[short], true, 52.0), None);
    // Its scope is the Amplitude card's: the Rate card never chips it.
    assert!(super::readouts::reading_limits("Rate", &r.caveats, 52.0, 100, true).is_empty());
}

/// Where core says the unlock was too faint, the Amplitude card says so in
/// its figure's place, with core's sentence, and in no chip (#2822).
#[test]
fn an_unlock_too_faint_is_said_in_the_amplitudes_place() {
    use super::readouts::{amplitude_out_words as words, amplitude_said as said};
    use timegrapher_core::measure::{UnlockTooFaint, Wait};
    let faint = Caveat::UnlockTooFaint(UnlockTooFaint {
        windows: 73,
        two_sided: 0,
        windows_in_span: 75,
    });
    assert!(said(&[faint]));
    assert_eq!(
        words(&[faint], true, 52.0),
        Some((
            Wait::UnlockTooFaint.title(),
            faint.long(Some(52.0)).unwrap()
        ))
    );
    // A watch at 280° so quiet that its unlock is lost in the noise.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        duration_s: 60.0,
        snr_db: 14.0,
        ..Default::default()
    };
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &generate(&cfg, |_| 280.0, |_| 0.0).samples);
    app.poll();
    // Over two lines where the card is narrow.
    let text = cards_text(&app, &themed()).replace('\n', " ");
    assert!(text.contains("Unlock Too Faint"), "{text}");
    assert!(!text.contains("Out of Range"), "{text}");
}

/// A blank Amplitude card names the larger cause, drawn and hovered: one
/// side out of range among windows that found none is "Unlock Too Faint",
/// and more such sides than not are "Out of Range" (#4180, Ike 115's test
/// to Norm 121's rule). It gives one reason, with no chip beside it.
#[test]
fn a_rare_window_out_of_range_is_not_why_the_card_is_blank() {
    use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
    let cfg = SynthConfig {
        duration_s: 90.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 270.0, |_| 0.0);
    let stream = timegrapher_core::stream::StreamConfig::default();
    let log = timegrapher_core::stream::analyze_samples(&sound.samples, 48_000, &stream);
    let faint = "of 30 windows the unlock sound was too faint to tell from noise";
    let range = "No amplitude: at a lift angle of 52°";
    // The last minute holds 30 windows of two sides each.
    for (outside, title) in [(1, "Unlock"), (15, "Unlock"), (16, "Out of")] {
        let mut log = log.clone();
        let n = log.amplitude_windows.len();
        for (k, w) in log.amplitude_windows.iter_mut().enumerate() {
            (w.even_deg, w.odd_deg, w.beat_error_unlock_ms) = (None, None, None);
            (w.even_unlock_ms, w.odd_unlock_ms) = (None, None);
            (w.even_drop_ms, w.odd_drop_ms) = (None, None);
            let side = Some([-20.0, 0.0]).filter(|_| k + outside >= n);
            w.set_culled([side; 2]);
        }
        let mut app = synthetic(12.0, 0.0);
        app.bench.recording.live = Some(LiveAnalyzer::from_log(log, LiveConfig::default()));
        let drawn = cards_text(&app, &themed());
        assert!(
            !drawn.contains("Limit"),
            "{outside}: a chip beside it: {drawn}"
        );
        let hover = super::tests::painted_over(title, |ctx| app.panels(ctx));
        assert_eq!(hover.contains(faint), outside < 16, "{outside}: {hover}");
        assert_eq!(hover.contains(range), outside == 16, "{outside}: {hover}");
        assert!(!hover.contains("found it, and it needs"), "{hover}");
    }
}

/// After New Session while stopped nothing is listened to: every reading
/// card says "Not Listening", with why in its hover, never that it waits
/// for beats. Once Listen runs on silence, they say "Waiting for Beats"
/// (Hugh on #2036).
#[test]
fn after_new_session_while_stopped_the_cards_say_not_listening() {
    let ctx = themed();
    let mut app = synthetic(30.0, 5.0);
    assert!(!app.running());
    app.new_session();
    assert!(app.bench.recording.live.is_none() && !app.running());
    let text = cards_text(&app, &ctx);
    // "Not" over "Listening" on each of the three cards.
    assert_eq!(painted(&text, "Not"), 3, "{text}");
    assert_eq!(painted(&text, "Listening"), 3, "{text}");
    assert!(!text.contains("Beats"), "{text}");
    let why = app.waiting(app.card_reading().as_ref()).expect("a wait");
    assert_eq!(
        why,
        (
            "Not Listening".to_string(),
            "The figures need sound: nothing is being listened to.".to_string()
        )
    );
    let base = std::env::temp_dir().join(format!("tg-idle-wait-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    app.reset_session(48000, "silence".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    assert!(app.running());
    let quiet = vec![0.0_f32; 960];
    for _ in 0..15 * 50 {
        app.bench
            .recording
            .live
            .as_mut()
            .expect("live")
            .push(&quiet);
    }
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, "Waiting"), 3, "{text}");
    assert_eq!(painted(&text, "for Beats"), 3, "{text}");
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// "Waiting for More Beats" in a reading card's figure place at 800, 1000
/// and 1920 wide: drawn whole at the card's own size, or as "More Beats"
/// where the whole words don't fit, never cut or made smaller (Hugh on
/// #2036).
#[test]
fn waiting_for_more_beats_shows_whole_at_every_width() {
    use timegrapher_core::measure::{Wait, WAITING_FOR_MORE_BEATS};
    let mut app = synthetic(30.0, 5.0);
    let ctx = themed();
    for w in [800.0_f32, 1000.0, 1920.0] {
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 800.0),
            )),
            ..Default::default()
        };
        // Where the Amplitude and Beat Error cards are, as drawn.
        let at = |name: &str, out: &egui::FullOutput| {
            out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos),
                _ => None,
            })
        };
        let mut out = ctx.run(input(), |ctx| app.panels(ctx));
        for _ in 0..2 {
            out = ctx.run(input(), |ctx| app.panels(ctx));
        }
        let a = at("Amplitude", &out).expect("Amplitude");
        let b = at("Beat Error", &out).expect("Beat Error");
        let pad = f32::from(theme::CARD_PADDING);
        let card_w = b.x - a.x - theme::GAP;
        let h = theme::READINGS_CARD_H;
        let card = egui::Rect::from_min_size(egui::pos2(a.x - pad, 0.0), Vec2::new(card_w, h));
        let rows = CardRows::of(card);
        let (fig, _, _) = crate::sparkline::lay(rows.inner, rows.figure, rows.controls);
        let compact = card_w < READING_FULL_W;
        let wait = Wait::MoreBeats;
        let status = (wait.title(), wait.text());
        let out = ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                super::readouts::figure_row(
                    ui,
                    fig,
                    None,
                    "°",
                    Some(&status),
                    "",
                    (compact, Some(1)),
                );
            });
        });
        let mut words = Vec::new();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                if t.galley.text() == "—" {
                    continue;
                }
                let size = t.galley.job.sections[0].format.font_id.size;
                assert_eq!(size, if compact { 12.0 } else { 15.0 }, "{w}");
                words.push(t.galley.rows.iter().map(|r| r.text()).collect::<String>());
            }
        }
        let shown = words.join(" ");
        assert!(
            shown == WAITING_FOR_MORE_BEATS || shown == "More Beats",
            "{w}: {shown:?}"
        );
    }
    // Too narrow for the whole words at its size: the shorter words, at
    // that size, before any smaller font.
    let status = (Wait::MoreBeats.title(), Wait::MoreBeats.text());
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let fig = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(55.0, 40.0));
            super::readouts::figure_row(ui, fig, None, "°", Some(&status), "", (true, Some(1)));
        });
    });
    let mut words = Vec::new();
    for c in &out.shapes {
        if let egui::Shape::Text(t) = &c.shape {
            assert_eq!(t.galley.job.sections[0].format.font_id.size, 12.0);
            words.push(t.galley.text().to_string());
        }
    }
    assert_eq!(words.join(" "), "More Beats");
}

/// A Positions Test's opening settle, in its first position, which no
/// move starts: every reading card counts it down as a move's settle,
/// not "Listening", and shows no figure in it (Walter on #2036).
#[test]
fn a_tests_opening_settle_counts_down_on_every_card() {
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-open-settle-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "opening".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 17.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().expect("live");
    hear_all(live, &audio.samples);
    // Started at 2 s with a 20 s settle, which ends at 22 s.
    let mut test = guided::Test::new().timed(20.0, 60.0);
    test.tick(2.0);
    app.bench.test.guided = Some(test);
    let now = app.latest_s();
    assert!(app.bench.session.settling_left(now).is_none(), "no move");
    let left = app.test_settle_left(now).expect("settling");
    assert!((left - (22.0 - now)).abs() < 1e-9, "{left} at {now}");
    let left = app.settle_count().expect("counted by the sound, #2152");
    let title = timegrapher_core::measure::Wait::Settling { left_s: left }.title();
    let (head, secs) = title.split_once(' ').expect("two words");
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, head), 3, "{text}");
    assert_eq!(painted(&text, secs), 3, "{text}");
    assert!(
        !text.contains("Listening") && !text.contains("s/d"),
        "{text}"
    );
    // From 22 s the test measures: its settle is over.
    assert!(app.test_settle_left(22.0).is_none());
    // Not listening, a test's settle says nothing to the cards.
    app.stop();
    assert!(app.test_settle_left(now).is_none());
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Paused inside a test's opening settle, nothing settles: the cards
/// stop counting and `settling_left()` agrees. Resume settles again
/// from the start, its whole length (Trevor on #2036).
#[test]
fn pausing_in_a_tests_opening_settle_stops_its_count() {
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-pause-settle-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "pause".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 17.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().expect("live");
    hear_all(live, &audio.samples);
    let mut test = guided::Test::new().timed(20.0, 60.0);
    test.tick(2.0);
    app.bench.test.guided = Some(test);
    let now = app.latest_s();
    assert!(app.settling_left().is_some(), "settling before the pause");
    app.bench
        .test
        .guided
        .as_mut()
        .expect("test")
        .pause(now - 1.0);
    assert!(app
        .bench
        .test
        .guided
        .as_ref()
        .expect("test")
        .settling_left(now)
        .is_none());
    assert!(app.settling_left().is_none(), "paused, nothing settles");
    let text = cards_text(&app, &ctx);
    assert!(!text.contains("Settling"), "{text}");
    app.bench.test.guided.as_mut().expect("test").resume(now);
    let left = app.settling_left().expect("settling again");
    assert!((left - 20.0).abs() < 1e-9, "{left}");
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A guided test's pane counts its settle in the cards' seconds, from the
/// one `settle_count`, though the test moves on with the sound's length
/// and the cards read to the last beat (Walter on #2051).
#[test]
fn a_tests_pane_counts_the_settle_as_the_cards_do() {
    let base = std::env::temp_dir().join(format!("tg-pane-settle-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "pane".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 17.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().expect("live");
    hear_all(live, &audio.samples);
    let mut test = guided::Test::new().timed(20.0, 60.0);
    test.tick(2.0);
    app.bench.test.guided = Some(test);
    let sound = app
        .bench
        .recording
        .live
        .as_ref()
        .expect("live")
        .duration_s();
    assert!(sound > app.latest_s(), "{sound} after the last beat");
    let ticked = app.bench.test.guided.as_mut().expect("test").tick(sound);
    let cards = app.settle_count().expect("settling");
    assert_eq!(ticked, guided::Phase::Settling(22.0 - sound));
    assert_eq!(
        app.shown_phase(Some(ticked)),
        Some(guided::Phase::Settling(cards))
    );
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// An opened recording with no beat in it says "No Beats Heard" on every
/// card, not "No Regular Beat", which is about beats that are there
/// (Walter on #2036).
#[test]
fn an_opened_recording_of_silence_says_no_beats_heard() {
    let ctx = themed();
    let mut app = synthetic(30.0, 5.0);
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: 60.0,
        bph: 21_600,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: Vec::new(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
        log,
        timegrapher_core::live::LiveConfig::default(),
    ));
    app.bench.panes_view.strip_end = Some(40.0);
    assert!(!app.running());
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.beats_used, 0, "{r:?}");
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, "No Beats"), 3, "{text}");
    assert_eq!(painted(&text, "Heard"), 3, "{text}");
    assert!(!text.contains("Regular"), "{text}");
}

/// Noise opened on Auto, read at a rate only guessed: its beats were
/// found, so the cards, the strip and the profile say why there are no
/// figures, with what helps, never "No Beats Heard" (Walter 303 on #4115).
#[test]
fn a_take_read_at_a_guessed_rate_says_so_on_every_pane() {
    use timegrapher_core::measure::{NoWatchReason, NO_WATCH_TITLE};
    use timegrapher_core::stream::{analyze_samples, StreamConfig};
    let ctx = themed();
    let mut rng = timegrapher_core::synth::Rng::new(10);
    let hiss: Vec<f32> = (0..11 * 48_000)
        .map(|_| (0.01 * rng.normal()) as f32)
        .collect();
    let log = analyze_samples(&hiss, 48_000, &StreamConfig::default());
    let mut app = synthetic(30.0, 5.0);
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
        log,
        timegrapher_core::live::LiveConfig::default(),
    ));
    app.bench.results.trend.clear();
    let r = app.card_reading().expect("a reading");
    assert!(r.bph.is_none() && r.beats_used > 0, "{r:?}");
    let (title, hover) = app.cards_unheard().expect("no figures");
    assert_eq!(title, NO_WATCH_TITLE);
    let why = NoWatchReason::RateGuessed.why_text().expect("a reason");
    assert!(hover.contains("the beat rate was only guessed"), "{hover}");
    assert!(hover.ends_with(&why), "{hover}");
    let text = cards_text(&app, &ctx);
    assert!(!text.contains("No Beats"), "{text}");
    let (line, _, hover) = app.no_watch_words(Some(&r));
    assert!(line.contains("the beat rate was only guessed"), "{line}");
    assert_eq!(hover, Some(why));
    let strip = strip_text(&mut app, &ctx, true);
    assert!(!strip.contains("No Beats"), "{strip}");
}

/// A watch too quiet for its beats to be told from noise, on Auto: they
/// were found and counted, so the cards say why there are no figures, by
/// whichever reason, and what helps (Walter 303, #4143).
#[test]
fn a_very_quiet_watch_is_told_what_helps_not_that_no_beats_were_heard() {
    use timegrapher_core::measure::{
        no_watch_reason_in, NoWatchReason, GUESSED_RATE_HELP, NO_WATCH_TITLE,
    };
    use timegrapher_core::stream::{analyze_samples, StreamConfig};
    let ctx = themed();
    let mut reasons = Vec::new();
    for (seed, snr_db) in [(1, 7.0), (2, 7.0), (3, 8.0), (4, 8.0)] {
        let cfg = timegrapher_core::synth::SynthConfig {
            duration_s: 12.0,
            snr_db,
            seed,
            ..Default::default()
        };
        let sound = timegrapher_core::synth::generate(&cfg, |_| 280.0, |_| 5.0);
        let log = analyze_samples(&sound.samples, 48_000, &StreamConfig::default());
        let mut app = synthetic(12.0, 5.0);
        app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
            log,
            timegrapher_core::live::LiveConfig::default(),
        ));
        app.bench.results.trend.clear();
        let r = app.card_reading().expect("a reading");
        assert!(r.bph.is_none() && r.beats_used > 0, "seed {seed}: {r:?}");
        reasons.extend(no_watch_reason_in(&r.caveats));
        let (title, hover) = app.cards_unheard().expect("no figures");
        assert_eq!(title, NO_WATCH_TITLE, "seed {seed}");
        assert!(hover.ends_with(GUESSED_RATE_HELP), "seed {seed}: {hover}");
        assert_eq!(hover.matches(GUESSED_RATE_HELP).count(), 1, "{hover}");
        let text = cards_text(&app, &ctx);
        assert!(!text.contains("No Beats"), "seed {seed}: {text}");
    }
    assert!(reasons.contains(&NoWatchReason::Scatter), "{reasons:?}");
}

/// After New Session no figure is shown, so the sound card's clock line
/// a cleared take left behind isn't in the Rate card's hover; with a
/// figure it is (Walter on #2036, #1721).
#[test]
fn a_wait_carries_no_clock_line() {
    let mut app = synthetic(30.0, 5.0);
    app.new_session();
    app.bench.recording.live_usb = Some(super::live_usb::LiveUsb::new(48_000));
    assert!(app.live_usb_not_yet().is_some());
    assert_eq!(app.clock_not_yet(None), None);
    assert_eq!(app.clock_not_yet(Some(5.0)), app.live_usb_not_yet());
}

/// The strip's words in its place when no regular beat is drawn: the
/// whole pane with `whole`, else its no-watch card alone.
fn strip_text(app: &mut TimegrapherApp, ctx: &egui::Context, whole: bool) -> String {
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if whole {
                app.strip_pane(ui);
            } else {
                app.no_watch(ui);
            }
        });
    });
    painted_text(&out).replace('\n', " ")
}

/// Silence gives the strip the cards' own verdict in the cards' own
/// words, never "No regular beat found" beside them: "Waiting for Beats"
/// while listening, and "No Beats Heard" on an opened recording of
/// silence (Walter on #2036). The Rate hover says nothing of beats behind
/// a figure there is none of (#2044).
#[test]
fn silence_gives_the_strip_and_the_cards_one_verdict() {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-silence-strip-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "silence".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let quiet = vec![0.0_f32; 960];
    for _ in 0..15 * 50 {
        app.bench
            .recording
            .live
            .as_mut()
            .expect("live")
            .push(&quiet);
    }
    assert!(app.no_watch_yet());
    let r = app.reading().expect("a reading");
    assert_eq!(app.rate_beats_behind(Some(&r)), "");
    let said = |text: &str, wait: Wait| {
        assert!(text.contains(&wait.title()), "{text}");
        assert!(text.contains(&wait.text()), "{text}");
        assert!(!text.contains("regular"), "{text}");
    };
    said(&strip_text(&mut app, &ctx, false), Wait::NoBeats);
    // With the one faint dot (the peak as the microphone opens), the
    // strip's note leads with the same wait, listening and once stopped
    // (Walter on #2051), and says one dot (#2053).
    let note = |wait: Wait| {
        format!(
            "{}. The faint dot is a sound that might be a beat.",
            wait.title()
        )
    };
    let whole = strip_text(&mut app, &ctx, true);
    assert!(whole.contains(&note(Wait::NoBeats)), "{whole}");
    assert!(!whole.contains("regular"), "{whole}");
    app.stop();
    let whole = strip_text(&mut app, &ctx, true);
    assert!(whole.contains(&note(Wait::NoBeatsHeard)), "{whole}");
    assert!(!whole.contains("regular"), "{whole}");
    let _ = std::fs::remove_dir_all(base);
    // An opened recording of silence, as Walter opened it.
    let mut app = synthetic(30.0, 5.0);
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: 60.0,
        bph: 21_600,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: Vec::new(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
        log,
        timegrapher_core::live::LiveConfig::default(),
    ));
    app.bench.results.trend.clear();
    assert!(app.no_watch_yet());
    said(&strip_text(&mut app, &ctx, true), Wait::NoBeatsHeard);
}

/// The Rate hover of an opened take's whole reading at its end, shorter
/// than Average Over: its beats are the whole take's after settling, each
/// side of a break fitted apart, not the latest run's (Hugh 5 and Norm on
/// #2075).
#[test]
fn a_whole_readings_rate_hover_says_its_beats_are_the_whole_takes() {
    let mut app = synthetic(30.0, 5.0);
    app.bench.take.average_s = 60.0;
    let mut r = app.reading().expect("a reading");
    r.whole_take = true;
    let said = app.rate_beats_behind(Some(&r));
    let first = said.split("\n\n").next().expect("a line");
    assert_eq!(
        first,
        format!(
            "{} beats in {} of 1 min: the beats the readings are fitted to, fewer seconds \
             than Average Over asks for. They are the whole take after settling, fitted \
             apart at each break, masked stretch or gap of more than 2 s with no beats, \
             with any piece under 10 s left out.",
            r.beats_used,
            crate::fields::duration(r.span_s.round())
        )
    );
}

/// The Rate hover gives no jitter figure where core withholds the
/// scatter (half a beat or more, `beats::scatter_stated`, #2117): a no-watch
/// reading at 461.9 ms said "Jitter 461900 µs" under the sentence that
/// withholds it. Under the bound the line is as before.
#[test]
fn the_rate_hover_gives_no_jitter_where_the_scatter_is_withheld() {
    let app = synthetic(30.0, 5.0);
    let mut r = app.reading().expect("a reading");
    let line = |j: f64| format!("Jitter {j:.0} µs: how far single beats land");
    for (bph_set, under, at) in [
        (Some(28_800), 62_400.0, 62_500.0),
        (None, 149_900.0, 150_000.0),
    ] {
        r.bph_set = bph_set;
        r.jitter_us = Some(under);
        assert!(
            app.rate_beats_behind(Some(&r)).contains(&line(under)),
            "{bph_set:?}"
        );
        for j in [at, 461_900.0] {
            r.jitter_us = Some(j);
            let said = app.rate_beats_behind(Some(&r));
            assert!(!said.contains("Jitter"), "{bph_set:?} {j}: {said}");
        }
    }
}

/// A short stretch's Rate hover, whole, as Hugh ruled it on #2044: the
/// beats the readings are fitted to, and every cause that cuts the
/// stretch, the gap's seconds from core's `clean::GAP_S`.
#[test]
fn a_short_stretch_says_which_beats_the_readings_are_fitted_to() {
    let mut app = synthetic(30.0, 5.0);
    app.bench.take.average_s = 60.0;
    let r = app.reading().expect("a reading");
    assert!(r.span_s + 1.0 < app.bench.take.average_s, "{r:?}");
    let gap = crate::fields::duration(timegrapher_core::clean::GAP_S);
    assert_eq!(gap, "2 s");
    let said = app.rate_beats_behind(Some(&r));
    let first = said.split("\n\n").next().expect("a line");
    assert_eq!(
        first,
        format!(
            "{} beats in {} of 1 min: the beats the readings are fitted to, fewer seconds \
             than Average Over asks for. They are every beat since the sound began, or \
             since the latest break, masked stretch or gap of more than 2 s with no beats.",
            r.beats_used,
            crate::fields::duration(r.span_s.round())
        )
    );
}

/// A listen stopped before 10 s with nothing heard is no longer
/// listening: every card says "No Beats Heard", as the status bar says
/// Stopped, not "Listening" (Walter on #2053).
#[test]
fn a_listen_stopped_early_on_silence_says_no_beats_heard() {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-stop-early-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "early".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let quiet = vec![0.0_f32; 960];
    for _ in 0..6 * 50 {
        app.bench
            .recording
            .live
            .as_mut()
            .expect("live")
            .push(&quiet);
    }
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, "Listening"), 3, "listening first: {text}");
    app.stop();
    let text = cards_text(&app, &ctx);
    assert!(!text.contains("Listening"), "{text}");
    assert_eq!(painted(&text, "No Beats"), 3, "{text}");
    assert_eq!(painted(&text, "Heard"), 3, "{text}");
    let r = app.card_reading();
    assert_eq!(
        app.waiting(r.as_ref()),
        Some((Wait::NoBeatsHeard.title(), Wait::NoBeatsHeard.text()))
    );
    drop(_tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A watch heard for under 10 s, its beats' sound not to be judged, and
/// the sound over (stopped, or an opened take at its newest moment): the
/// figures are still held, and no more will come, so every card says
/// "Under 10 s Heard", the fact, not "Listening" or "Waiting for More
/// Beats" (Trevor and Hugh on #2066).
#[test]
fn under_ten_seconds_heard_and_over_says_so_on_every_card() {
    use timegrapher_core::measure::{HeardSince, Wait};
    let ctx = themed();
    let app = synthetic(30.0, 20.0);
    let live = app.bench.recording.live.as_ref().expect("live");
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: 6.0,
        bph: live.bph().expect("bph"),
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: live
            .beats()
            .iter()
            .filter(|b| b.time <= 6.0)
            .cloned()
            .collect(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let mut app = synthetic(30.0, 20.0);
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::from_log(
        log,
        timegrapher_core::live::LiveConfig::default(),
    ));
    app.bench.panes_view.strip_end = None;
    assert!(!app.running());
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.listening, Some(HeardSince::Start), "{r:?}");
    let text = cards_text(&app, &ctx);
    let title = Wait::ShortHeard {
        since: HeardSince::Start,
    }
    .title();
    assert_eq!(title, "Under 10 s Heard");
    let (head, tail) = title.rsplit_once(' ').expect("words");
    assert_eq!(painted(&text, head), 3, "{text}");
    assert_eq!(painted(&text, tail), 3, "{text}");
    assert!(
        !text.contains("Listening") && !text.contains("More") && !text.contains("Waiting"),
        "{text}"
    );
    let says = |since| {
        let mut r = r.clone();
        r.listening = Some(since);
        app.listening(Some(&r)).expect("a word")
    };
    assert_eq!(
        says(HeardSince::Start),
        (
            "Under 10 s Heard".to_string(),
            "The figures need 10 s of sound: less than 10 s was heard since the start.".to_string()
        )
    );
    assert_eq!(
        says(HeardSince::Break),
        (
            "Under 10 s Heard".to_string(),
            "The figures need 10 s of sound: less than 10 s was heard since the break.".to_string()
        )
    );
    // Moved back into it, a take that is over still never waits (Hugh
    // 210 on #3332).
    app.bench.panes_view.strip_end = Some(5.0);
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, head), 3, "{text}");
    assert_eq!(painted(&text, tail), 3, "{text}");
    assert!(!text.contains("Listening"), "{text}");
}

/// A watch heard past its first seconds while the figures are read as a
/// file (#1987): before a read has figures of it, the cards say the beat
/// is being found, never a word for no beats nor live's own figures
/// (Hugh 5 and Norm on #2133).
#[test]
fn a_watch_heard_never_waits_for_beats_while_its_figures_are_read() {
    use timegrapher_core::measure::FINDING_TITLE;
    use timegrapher_core::synth::{generate, SynthConfig};
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-read-gap-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "watch".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 12.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    // Heard all at once, as the app's feed takes a backlog: the first
    // read starts on all of it, so none has landed yet.
    let live = app.bench.recording.live.as_mut().expect("live");
    live.push(&sound);
    assert_eq!(live.read_as_file_to(), None, "no read has landed");
    let r = app.reading().expect("a reading");
    assert!(r.finding_beat && !r.watch_heard, "{r:?}");
    assert!(r.rate_s_per_day.is_none(), "not live's own figures: {r:?}");
    let text = cards_text(&app, &ctx);
    for word in ["Waiting", "No Beats"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
    let (finding, _) = FINDING_TITLE.split_once(' ').expect("words");
    assert!(text.contains(finding), "{text}");
    // Once the read lands, its figures.
    app.bench
        .recording
        .live
        .as_mut()
        .expect("live")
        .read_as_file_now();
    let r = app.reading().expect("a reading");
    assert!(r.watch_heard && r.rate_s_per_day.is_some(), "{r:?}");
    let _ = std::fs::remove_dir_all(base);
}

/// The cards after a splice, each 0.25 s from it: Beat Error is a figure
/// or worded, never a bare "—" beside figures on the other cards (Walter
/// 17's hold of #2133). Where live has lost its sides the read's beat
/// error shows (Norm); a reading with figures but no sides told apart says
/// "Waiting for Tick and Tock" (Hugh 5). Two splices: the watch slipping
/// half a beat, and one at 28800 followed by one at 21600, as Walter
/// spliced the ETA 2824 into the Reverso. Returns, per splice, the frames
/// that painted the read's beat error with live's sides lost, and those
/// that painted the wait.
pub(super) fn beat_error_after(first: &[f32], splice: &[f32]) -> (usize, usize) {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!(
        "tg-relock-be-{}-{}",
        splice.len(),
        std::process::id()
    ));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "watch".into());
    let _tx = super::tests::queued_capture(&mut app, &base);
    hear_all(app.bench.recording.live.as_mut().expect("live"), first);
    let (mut read_sides, mut worded, mut bare) = (0, 0, Vec::new());
    for (k, c) in splice.chunks(12_000).enumerate() {
        // As at 1x, where each read lands well within the next 0.25 s.
        let live = app.bench.recording.live.as_mut().expect("live");
        live.push(c);
        live.read_as_file_now();
        let Some(r) = app.reading() else { continue };
        let text = cards_text(&app, &ctx);
        let at = first.len() as f64 / 48_000.0 + 0.25 * (k + 1) as f64;
        let live = app.bench.recording.live.as_ref().expect("live");
        if r.rate_s_per_day.is_some()
            && r.beat_error_ms.is_none()
            && r.beat_error_unlock_ms.is_none()
        {
            assert!(
                text.contains(&Wait::TickAndTock.title()),
                "{at} s: no beat error and no wait: {text}"
            );
            worded += 1;
        }
        if r.rate_s_per_day.is_some() && painted(&text, "—") > 0 {
            bare.push(format!("{at} s: {text}"));
        }
        let shown = r.beat_error_unlock_ms.or(r.beat_error_ms);
        if shown.is_some() && !live.sides_known_at(live.duration_s()) {
            read_sides += 1;
        }
    }
    assert!(bare.is_empty(), "a bare dash beside figures: {bare:?}");
    let _ = std::fs::remove_dir_all(base);
    (read_sides, worded)
}

/// A synthetic watch at `bph` for `seconds`.
fn relock_watch(bph: u32, seconds: f64) -> Vec<f32> {
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        duration_s: seconds,
        bph,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0).samples
}

/// Main only (Norm 263 on #3215).
#[test]
fn beat_error_after_a_splice_is_a_figure_or_worded_on_main() {
    // Half a beat (62.5 ms at 28800) slipped: the same watch, later.
    let first = relock_watch(28_800, 25.0);
    let slipped: Vec<f32> = relock_watch(28_800, 8.0)[3_000..].to_vec();
    let relocked = relock_watch(21_600, 8.0);
    // The two splices at once: each listens in an app and a folder of
    // its own.
    let (slip, relock) = timegrapher_core::cores::both(
        || beat_error_after(&first, &slipped),
        || beat_error_after(&first, &relocked),
    );
    eprintln!("slip {slip:?}, relock {relock:?} (read's sides with live's lost, worded)");
}

/// The Beat Error card with a reading that has figures but neither beat
/// error, as a read that hasn't told the Tick from the Tock gives: it says
/// "Waiting for Tick and Tock", never a bare dash; with either beat error
/// it shows the figure; the cards' shared wait comes first (Norm and Hugh 5
/// on #2133).
#[test]
fn a_beat_error_without_sides_waits_for_the_tick_and_the_tock() {
    use super::readouts::beat_error_card_wait;
    use timegrapher_core::measure::Wait;
    let app = synthetic(30.0, 5.0);
    let mut r = app.reading().expect("a reading");
    let listening = |u, r: &LiveReading| beat_error_card_wait(u, Some(r), false);
    assert_eq!(listening(None, &r), None, "its figure");
    r.beat_error_unlock_ms = None;
    assert_eq!(listening(None, &r), None, "from the drop");
    r.beat_error_ms = None;
    let wait = Some((Wait::TickAndTock.title(), Wait::TickAndTock.text()));
    assert_eq!(listening(None, &r), wait);
    let shared = ("Listening".to_string(), "why".to_string());
    assert_eq!(listening(Some(&shared), &r), Some(shared));
}

/// The Beat Error card's BE angle of a reading off its set rate is at
/// the balance's own period, from the reading's rate, not the set rate's
/// (Trevor on #2252): 2.0 ms at 280° on 18,000 that reads −2059 s/d.
#[test]
fn the_be_angle_line_is_at_the_readings_own_period() {
    use timegrapher_core::be_angle::{card_words, Angle};
    let app = synthetic(60.0, 12.0);
    let mut r = app.reading().unwrap();
    r.bph = Some(18_000);
    r.rate_s_per_day = Some(-2059.1);
    r.amplitude_deg = Some(280.0);
    r.amplitude_error_deg = None;
    r.beat_error_ms = Some(2.0);
    r.beat_error_unlock_ms = None;
    r.beat_error_unlock_error_ms = None;
    let words = |period: f64| {
        let angle = Angle::at((280.0, None), (2.0, None), period).unwrap();
        card_words(&angle, 280.0, 52.0)
    };
    let own = words(timegrapher_core::timing::period_s(0.2, -2059.1));
    assert_ne!(own, words(0.2), "the set rate's angle is told apart");
    assert_eq!(
        readouts::be_angle_words(&r, 52.0).as_deref(),
        Some(own.as_str())
    );
}

/// Beats regular but no run long enough to read (#2257): the cards'
/// hover is core's reason alone, and its beats are a watch's; scattered
/// beats keep the hover about scatter as before (Hugh on #2311).
#[test]
fn a_run_too_short_is_not_called_scattered() {
    use timegrapher_core::measure::NoWatchReason;
    let mut r = LiveAnalyzer::new(48_000, LiveConfig::default()).reading(2.0);
    r.caveats = vec![Caveat::NoWatch {
        reason: NoWatchReason::TooShort,
    }];
    assert_eq!(
        no_watch_hover(&r),
        "No regular beat found (the beats were regular, but no run of them lasted the 10 s \
         a reading needs)."
    );
    assert!(beats_were_regular(&r));
    r.caveats = vec![Caveat::NoWatch {
        reason: NoWatchReason::Scatter,
    }];
    let why = NoWatchReason::Scatter.why_text().expect("a reason");
    assert!(no_watch_hover(&r).ends_with(&why));
    assert!(!beats_were_regular(&r));
}

/// A synthetic watch at 28,800 heard `first` s, then `gap` s of noise
/// peaking at 0.75 times its RMS, then `back` s of the watch again,
/// listened to through the capture as the window hears it, stopped, and
/// its Stop read in.
fn stopped_short_return(base: &Path, spans: (f64, f64, f64)) -> TimegrapherApp {
    stopped_short_return_as(base, spans, |_| {})
}

/// [`stopped_short_return`], the app set up by `prep` first.
pub(super) fn stopped_short_return_as(
    base: &Path,
    (first, gap, back): (f64, f64, f64),
    prep: impl FnOnce(&mut TimegrapherApp),
) -> TimegrapherApp {
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: first + gap + back,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let span = (first * 48_000.0) as usize..((first + gap) * 48_000.0) as usize;
    let rms = (audio.samples[span.clone()]
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        / span.len() as f32)
        .sqrt();
    let mut x: u64 = 12_345;
    for s in &mut audio.samples[span] {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *s = 1.5 * rms * ((x >> 33) as f32 / (1u64 << 31) as f32 - 0.5);
    }
    stopped_listened(base, &audio, prep)
}

/// A watch put back for 9 s after noise, stopped, after 7 s of it heard
/// first or none: at every Average Over its cards read the whole take's
/// verdict, too short, never Finding the Beat, whose wait can't end once
/// the take has; and the strip shows the run's beats, saying what a
/// reading needs, never "no regular beat found yet" (Walter 46 on #2311).
#[test]
fn a_stopped_short_return_reads_too_short_at_every_average() {
    use timegrapher_core::measure::{no_watch_reason_in, too_short_need_text, NoWatchReason};
    let ctx = themed();
    for (n, take) in [(7.0, 20.0, 9.0), (0.0, 12.0, 9.0)].into_iter().enumerate() {
        let base = std::env::temp_dir().join(format!("tg-short-return-{}-{n}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        let mut app = stopped_short_return(&base, take);
        for average in timegrapher_core::live::AVERAGES {
            app.bench.take.average_s = average;
            let _ = app.whole_take();
            let r = app.card_reading().expect("a reading");
            assert!(
                !r.finding_beat && !r.watch_heard,
                "{take:?} at {average} s: {r:?}"
            );
            assert_eq!(
                no_watch_reason_in(&r.caveats),
                Some(NoWatchReason::TooShort),
                "{take:?} at {average} s: {r:?}"
            );
            let strip = strip_text(&mut app, &ctx, true);
            assert!(
                strip.contains(&too_short_need_text()),
                "{take:?} at {average} s: {strip}"
            );
            assert!(!strip.contains("yet"), "{take:?} at {average} s: {strip}");
        }
        let _ = std::fs::remove_dir_all(base);
    }
}

/// 120 s of watch, 20 s of noise, then 12 s back, stopped: the whole take
/// hears the watch, so a card whose Average Over is shorter than the take
/// reads its own last seconds as the saved read gives them: never the
/// whole take's figures, never Finding the Beat (Norm's ruling on #2311).
#[test]
fn a_stopped_card_reads_its_own_span_after_a_long_run() {
    let base = std::env::temp_dir().join(format!("tg-own-span-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_short_return(&base, (120.0, 20.0, 12.0));
    for average in timegrapher_core::live::AVERAGES {
        app.bench.take.average_s = average;
        let _ = app.whole_take();
        let r = app.card_reading().expect("a reading");
        assert!(!r.whole_take && !r.finding_beat, "{average} s: {r:?}");
        assert!(r.span_s <= average + 1e-6, "{average} s: {r:?}");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// 30 s of watch, 20 s of noise, then 9 s back, stopped (#2330): the
/// watch's last beat is the first run's, but the watch came back after it
/// for a run too short to read, so a card whose Average Over is shorter
/// than the take reads the return (core's
/// `LiveAnalyzer::stopped_reading_at`): no regular beat, too short, with
/// no figures, at every Average Over; never the first run's figures,
/// never Finding the Beat (Norm 136).
#[test]
fn a_stopped_short_return_after_a_long_run_reads_the_return() {
    use timegrapher_core::measure::{no_watch_reason_in, NoWatchReason};
    let base = std::env::temp_dir().join(format!("tg-long-then-short-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_short_return(&base, (30.0, 20.0, 9.0));
    let end = app.stopped_take().expect("stopped").live.duration_s();
    for average in timegrapher_core::live::AVERAGES
        .into_iter()
        .filter(|&a| a < end)
    {
        app.bench.take.average_s = average;
        let _ = app.whole_take();
        let s = app.stopped_take().expect("stopped");
        let (at, _) = s.live.stopped_reading_at(average).expect("a reading");
        assert!(at > 50.0, "{average} s: {at}");
        let r = app.card_reading().expect("a reading");
        assert!(!r.finding_beat && !r.whole_take, "{average} s: {r:?}");
        assert!(
            !r.watch_heard && r.listening.is_none(),
            "{average} s: {r:?}"
        );
        assert_eq!(r.time_s, at, "{average} s");
        let figures = (r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms);
        assert_eq!(figures, (None, None, None), "{average} s: {r:?}");
        assert_eq!(
            no_watch_reason_in(&r.caveats),
            Some(NoWatchReason::TooShort),
            "{average} s"
        );
    }
    let _ = std::fs::remove_dir_all(base);
}

/// 30 s of watch, 20 s of noise, then 11 s back, stopped: at the watch's
/// last beat live is still finding the beat at every Average Over, and
/// the whole take hears the watch, so each card reads as the saved read
/// of its own last seconds gives it (the take's reader over that span,
/// as its Watches row reads), never Finding the Beat (Norm's ruling on
/// #2311, case 3).
#[test]
fn a_stopped_card_still_finding_reads_its_own_span() {
    use timegrapher_core::measure::no_watch_reason_in;
    let base = std::env::temp_dir().join(format!("tg-finding-span-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_short_return(&base, (30.0, 20.0, 11.0));
    for average in timegrapher_core::live::AVERAGES {
        app.bench.take.average_s = average;
        assert!(app.whole_take().expect("a whole take").m.watch_heard);
        let s = app.stopped_take().expect("stopped");
        let at = timegrapher_core::beats::last_watch_beat_s(s.live.beats()).expect("a last beat");
        assert!(s.live.reading_at(at, average).finding_beat, "{average} s");
        let own = app.own_span_read(at - average, at).expect("its span read");
        assert!(own.start_s >= at - average && own.end_s == at, "{own:?}");
        let r = app.card_reading().expect("a reading");
        assert!(!r.finding_beat && !r.whole_take, "{average} s: {r:?}");
        assert_eq!(r.watch_heard, own.watch_heard, "{average} s: {r:?}");
        assert_eq!(r.rate_s_per_day, own.rate_s_per_day, "{average} s");
        assert_eq!(r.caveats, own.caveats, "{average} s");
        assert_eq!(
            no_watch_reason_in(&r.caveats),
            no_watch_reason_in(&own.caveats),
            "{average} s"
        );
    }
    let _ = std::fs::remove_dir_all(base);
}

/// A watch beating 17,570 bph listened to on Auto and stopped (#2327):
/// Auto's lock is off every standard rate, so at Stop the whole take and
/// the cards at every Average Over give no rate in s/d and name the
/// caveat `off_standard_rate`, as while it listened and as `analyze`
/// reads its sound (#2253). Set to 18,000, the same take reads its rate
/// against it.
#[test]
fn an_off_standard_watch_stopped_on_auto_has_no_rate_in_s_per_day() {
    use timegrapher_core::measure::off_standard;
    let base = std::env::temp_dir().join(format!("tg-off-standard-stop-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let _ = std::fs::create_dir_all(base.join("set"));
    let set = stopped_listened(&base.join("set"), &audio, |app| {
        app.bench.take.bph = Some(18_000);
    });
    let w = set.whole_take().expect("the whole take at 18,000");
    let rate =
        w.m.rate_s_per_day
            .unwrap_or_else(|| panic!("{:?}", w.m.caveats));
    assert!((rate + 2059.1).abs() < 1.0, "{rate}");
    assert!(off_standard(&w.m.caveats).is_none(), "{:?}", w.m.caveats);
    let r = set.card_reading().expect("a reading");
    assert!(r.rate_s_per_day.is_some(), "{r:?}");
    let mut app = stopped_listened(&base, &audio, |_| {});
    let w = app.whole_take().expect("the whole take");
    assert_eq!(w.m.rate_s_per_day, None, "{:?}", w.m.caveats);
    assert!(off_standard(&w.m.caveats).is_some(), "{:?}", w.m.caveats);
    for average in timegrapher_core::live::AVERAGES {
        app.bench.take.average_s = average;
        let _ = app.whole_take();
        let r = app.card_reading().expect("a reading");
        assert!(r.watch_heard, "over {average} s: {r:?}");
        assert_eq!(r.rate_s_per_day, None, "over {average} s: {r:?}");
        assert!(
            off_standard(&r.caveats).is_some(),
            "over {average} s: {:?}",
            r.caveats
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The Listen card's left and right edges and the reading captions, as
/// drawn on the bench `w` wide: from where its own caption and Rate's
/// are drawn, each a card's padding inside its card.
fn listen_card_at(app: &mut TimegrapherApp, w: f32) -> (f32, f32, Vec<String>) {
    let ctx = themed();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 800.0));
    let mut out = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let texts: Vec<(String, egui::Rect)> = out
        .expect("drawn")
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.pos.y < 120.0 => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect();
    let left_of = |name: &str| {
        texts
            .iter()
            .find(|t| t.0 == name)
            .map(|t| t.1.left())
            .unwrap_or_else(|| panic!("no {name}: {texts:?}"))
    };
    let pad = f32::from(theme::CARD_PADDING);
    let left = left_of("Listen") - pad;
    let right = left_of("Rate") - pad - theme::GAP;
    let captions = ["Rate", "Amplitude", "Beat Error", "Amp.", "B.E."]
        .iter()
        .filter(|c| texts.iter().any(|t| t.0 == **c))
        .map(|c| c.to_string())
        .collect();
    (left, right, captions)
}

/// Quick Listen on the microphone at 800 (Hugh 115 on #2863): its three
/// icons, Stop, Save and the headphones, lie inside the Listen card, and
/// the reading cards take the captions that fit the room left, drawn
/// whole: "Rate", "Amp.", "B.E.".
#[test]
fn quick_listen_at_800_holds_three_icons_inside_the_listen_card() {
    let mut app = synthetic(60.0, 20.0);
    app.bench.panes_view.readings_pinned = true;
    app.bench.recording.quick_listen = true;
    assert!(app.listen_icons().three());
    let (left, right, captions) = listen_card_at(&mut app, 800.0);
    let pad = f32::from(theme::CARD_PADDING);
    let icons = 3.0 * LISTEN_BUTTON + 2.0 * LISTEN_GAP;
    assert!(
        left + pad + icons <= right - pad + 0.5,
        "icons to {}, card inside to {}",
        left + pad + icons,
        right - pad
    );
    assert_eq!(captions, ["Rate", "Amp.", "B.E."]);
}

/// During a test, with one set up, and while a plan waits between its
/// steps ("Stop Plan…", Vernon 407), the button in words and the
/// headphones lie inside the Listen card at 1000 and 800 wide (#3488):
/// "Stop Test…" pushed the headphones over the Rate card's figure.
#[test]
fn a_tests_words_and_the_headphones_lie_inside_the_listen_card() {
    let pad = f32::from(theme::CARD_PADDING);
    for (words, w) in [
        ("Stop Test…", 1000.0),
        ("Stop Test…", 800.0),
        ("Start Test", 800.0),
        ("Stop Plan…", 1000.0),
    ] {
        let mut waiting = (words == "Stop Plan…").then(crate::app::plan_run::tests::waiting_plan);
        let mut own = TimegrapherApp::with_devices(Vec::new(), None);
        let app = waiting.as_mut().map_or(&mut own, |b| &mut b.app);
        app.bench.panes_view.readings_pinned = true;
        let _tx = (words == "Stop Test…").then(|| {
            app.reset_session(48000, "words".into());
            app.bench.session.listen();
            app.bench.test.guided = Some(crate::guided::Test::poise());
            crate::app::tests::queued_capture(app, &std::env::temp_dir())
        });
        if words == "Start Test" {
            app.bench.test.test_ready = Some(NewTake::Poise);
        }
        assert!(app.listen_icons().headphones && !app.listen_icons().save);
        let (left, right, _) = listen_card_at(app, w);
        let ctx = themed();
        let mut end = 0.0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.spacing_mut().item_spacing.x = LISTEN_GAP;
                ui.horizontal(|ui| {
                    let from = ui.cursor().left();
                    app.listen_go(ui, None);
                    end = ui.cursor().left() - from + LISTEN_BUTTON;
                });
            });
        });
        assert!(end > 2.0 * LISTEN_BUTTON + LISTEN_GAP, "{words}: {end}");
        assert!(
            left + pad + end <= right - 8.0,
            "{words} at {w}: to {}, the card to {right}",
            left + pad + end
        );
    }
}

/// A take of `seconds` opening, and never read.
pub(super) fn batch_of(seconds: f64) -> Batch {
    Batch {
        rx: std::sync::mpsc::channel().1,
        progress: Default::default(),
        cancel: Default::default(),
        duration_s: Some(seconds),
        label: String::new(),
        started: Instant::now(),
        files: 1,
        first: String::new(),
        last: String::new(),
        stretches: Vec::new(),
        settles: Vec::new(),
        order_note: None,
    }
}

/// An opening take whose sound is all read, its quiet parts still looked
/// through, says so in place of 100% and no time to go (#4701).
#[test]
fn an_opening_take_all_read_says_what_it_still_waits_for() {
    let drawn = |done: f64| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let mut b = batch_of(2.0 * 3600.0);
        b.started = Instant::now() - std::time::Duration::from_secs(60);
        b.progress = std::sync::Arc::new(done.to_bits().into());
        app.bench.recording.batch = Some(b);
        let ctx = themed();
        let mut out = None;
        for _ in 0..2 {
            let size = Vec2::new(1600.0, 1000.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.panels(ctx)));
        }
        let text = |s: &egui::epaint::ClippedShape| match &s.shape {
            egui::Shape::Text(t) => t.galley.text().to_string() + "\n",
            _ => String::new(),
        };
        out.unwrap().shapes.iter().map(text).collect::<String>()
    };
    let half = drawn(3600.0);
    for words in ["50%", "Analysing, 50%", "about 1:00 to go"] {
        assert!(half.contains(words), "{words}: {half}");
    }
    // The files' lengths add up to a hair over what was read.
    let read = drawn(7200.0 - 1e-9);
    let waits = "of sound read · still checking the quiet parts for another watch";
    for words in [waits, "Analysing…"] {
        assert!(read.contains(words), "{words}: {read}");
    }
    assert!(!read.contains("to go") && !read.contains("100%"), "{read}");
}

/// The take's length is whole on the Listen card at every width, during a
/// test, a plan and in a Quick Listen, listening and stopped, a run days long too:
/// it was cut from about 1300 to 1500 wide (#4546).
#[test]
fn the_takes_length_is_whole_at_every_width() {
    for (what, state) in [
        ("a test", "Listening"),
        ("a plan", ""),
        ("a Quick Listen", "Listening"),
        ("a Quick Listen", "Stopped"),
    ] {
        let mut waiting = (what == "a plan").then(crate::app::plan_run::tests::waiting_plan);
        let mut own = synthetic(14.0, 0.0);
        let app = waiting.as_mut().map_or(&mut own, |b| &mut b.app);
        app.bench.panes_view.readings_pinned = true;
        let _tx = (what != "a plan").then(|| {
            app.bench.recording.input = Input::Microphone;
            app.bench.session.listen();
            if what == "a test" {
                app.bench.test.guided = Some(crate::guided::Test::poise());
            } else {
                app.bench.recording.quick_listen = true;
            }
            crate::app::tests::queued_capture(app, &std::env::temp_dir())
        });
        if state == "Stopped" {
            app.bench.recording.capture = None;
            let since = Instant::now();
            app.bench
                .session
                .set_state(session::State::Paused { since });
        }
        // A plan between its steps goes from Stopped to Opened by itself.
        assert!(
            what == "a plan" || app.state_words() == state,
            "{what}, {state}"
        );
        assert!(app.listen_icons().three(), "{what}, {state}");
        for long in [false, true] {
            if long {
                // Its length alone, as a take that opens gives it.
                app.bench.recording.batch = Some(batch_of(100.0 * 3600.0 + 730.0));
            }
            let length = app.take_length_text();
            for w in (800..=2560).step_by(20) {
                let ctx = themed();
                let mut out = None;
                for _ in 0..2 {
                    let size = Vec2::new(w as f32, 800.0);
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        ..Default::default()
                    };
                    out = Some(ctx.run(input, |ctx| app.panels(ctx)));
                }
                let mut seen = 0;
                for s in &out.unwrap().shapes {
                    let egui::Shape::Text(t) = &s.shape else {
                        continue;
                    };
                    let at = t.galley.rect.translate(t.pos.to_vec2());
                    let words = t.galley.text();
                    if at.top() < 130.0 && (words == length || words == app.state_words()) {
                        seen += usize::from(words == length);
                        assert!(
                            s.clip_rect.expand(0.5).x_range().contains(at.right()),
                            "{what}, {state}, {w}: {words:?} to {} in {:?}",
                            at.right(),
                            s.clip_rect
                        );
                    }
                }
                assert!(seen > 0, "{what}, {state}, {w}: no {length:?}");
            }
        }
    }
}

/// A watch's take on the microphone at 800, the headphones shown: the
/// Listen card keeps two icons and main's 126, and the reading captions
/// stay whole.
#[test]
fn a_watchs_take_at_800_keeps_the_narrow_listen_card_and_whole_captions() {
    let mut app = synthetic(60.0, 20.0);
    app.bench.panes_view.readings_pinned = true;
    app.bench.recording.quick_listen = false;
    let icons = app.listen_icons();
    assert!(icons.headphones && !icons.save);
    let (left, right, captions) = listen_card_at(&mut app, 800.0);
    assert!(
        (right - left - LISTEN_NARROWEST_W).abs() < 0.5,
        "{}",
        right - left
    );
    assert_eq!(LISTEN_NARROWEST_W, 126.0);
    assert_eq!(captions, ["Rate", "Amplitude", "Beat Error"]);
}

/// Quick Listen keeps the Listen card's width from Listen through Stop:
/// the icons it holds go by the mode, not the take's state.
#[test]
fn quick_listens_card_keeps_its_width_through_stop() {
    let mut app = synthetic(60.0, 20.0);
    app.bench.panes_view.readings_pinned = true;
    app.bench.recording.quick_listen = true;
    for w in [800.0, 1000.0] {
        let (l0, r0, _) = listen_card_at(&mut app, w);
        let listening = app.bench.session.state();
        app.bench.session.analysed();
        app.bench.recording.input = Input::Microphone;
        let (l1, r1, _) = listen_card_at(&mut app, w);
        assert_ne!(listening, app.bench.session.state());
        assert_eq!((l0, r0), (l1, r1), "at {w}");
        app.bench.session.listen();
    }
}

/// #3330 (Walter 272): a take whose beat jumps (the input looped, the
/// watch knocked), stopped, the strip moved back to just after a jump:
/// a stopped take can't wait for more beats, so the cards read as the
/// saved read of their own span gives it, never Finding the Beat (Norm
/// 136 on #2330, Norm on #2311).
#[test]
fn a_stopped_take_moved_back_after_a_jump_is_not_finding_the_beat() {
    let base = std::env::temp_dir().join(format!("tg-jump-back-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    let once = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut audio = once.clone();
    for _ in 0..2 {
        audio.samples.extend_from_slice(&once.samples);
    }
    let mut app = stopped_listened(&base, &audio, |_| {});
    // Stopped, then the same take saved and opened (Vernon 381).
    let opened = super::whole_tests::opened_take(&base.join("live"));
    for end in [62.0, 65.0, 70.0, 125.0] {
        app.bench.panes_view.strip_end = Some(end);
        let _ = app.whole_take();
        let r = app.card_reading().expect("a reading");
        assert!(!r.finding_beat, "{end} s: {r:?}");
        let reason = timegrapher_core::measure::no_watch_reason_in(&r.caveats);
        assert!(
            r.rate_s_per_day.is_some() || reason.is_some(),
            "{end} s: {r:?}"
        );
    }
    // The same take saved and opened reads as a file, never still
    // finding the beat there (Vernon 381).
    let average = opened.bench.take.average_s;
    let live = opened.bench.recording.live.as_ref().unwrap();
    for end in [62.0, 65.0, 70.0, 125.0] {
        assert!(
            !live.reading_at(end, average).finding_beat,
            "opened, {end} s"
        );
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Norm 257 on #3332: 60 s of watch, a Pause of 60 s, then 120 s of the
/// watch again, its beat's phase jumping 60 s after the Resume, stopped.
/// Moved back to just after the jump, where live is still finding the
/// beat, the card reads the saved read of that moment's own sound, in the
/// sound's time, which leaves the pause out: the same figures, or reason,
/// as that span's read.
#[test]
fn a_stopped_take_moved_back_after_a_pause_reads_its_own_sound() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::measure::no_watch_reason_in;
    let base = std::env::temp_dir().join(format!("tg-pause-back-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    let once = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "paused".into());
    app.bench.session.listen();
    let info = app.info("paused", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let send = |app: &mut TimegrapherApp, from_us: f64| {
        for (k, samples) in once.samples.chunks(960).enumerate() {
            let us = from_us + (k * 960) as f64 / 48_000.0 * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            tx.send(Event::Audio(Block {
                samples: samples.to_vec(),
                at,
            }))
            .unwrap();
        }
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    };
    send(&mut app, 3e6);
    let paused_at = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.bench.session.pause(paused_at).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(60.0);
    let resumed = live.duration_s();
    app.bench.session.resumed_at(resumed);
    send(&mut app, 63e6);
    send(&mut app, 123e6);
    app.stop();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(app.stopped_take().is_some());
    let average = app.bench.take.average_s;
    let mut finding = 0;
    for after in [62.0, 65.0, 70.0] {
        let end = resumed + after;
        let live = app.bench.recording.live.as_ref().unwrap();
        if !live.reading_at(end, average).finding_beat {
            continue;
        }
        finding += 1;
        app.bench.panes_view.strip_end = Some(end);
        let r = app.card_reading().expect("a reading");
        assert!(!r.finding_beat, "{after} s after the Resume: {r:?}");
        assert_eq!(r.time_s, end);
        let at = app.bench.session.audio_of(end).unwrap();
        assert!((at - (paused_at + after)).abs() < 0.1, "{at}");
        // The stopped take's own reading of that sound, read as saved
        // where it too is still finding the beat.
        let saved = app.stopped_take().unwrap().live.reading_at(at, average);
        let rate = match saved.finding_beat {
            true => app.own_span_read(at - average, at).unwrap().rate_s_per_day,
            false => saved.rate_s_per_day,
        };
        let reason = no_watch_reason_in(&r.caveats);
        assert!(
            r.rate_s_per_day.is_some() || reason.is_some(),
            "{after} s: {r:?}"
        );
        assert_eq!(r.rate_s_per_day, rate, "{after} s");
    }
    assert!(finding > 0, "live finds the beat after the jump");
    // Just after the Resume, under 10 s heard since that break: a stopped
    // take never waits, so Under 10 s Heard, since the break (Walter 274,
    // Hugh 210).
    let since = "The figures need 10 s of sound: less than 10 s was heard since the break.";
    for after in [2.0, 5.0, 8.0] {
        app.bench.panes_view.strip_end = Some(resumed + after);
        let r = app.card_reading().expect("a reading");
        assert!(!r.finding_beat, "{after} s after the Resume: {r:?}");
        let words = app.cards_state(Some(r)).2;
        assert_eq!(
            words,
            Some(("Under 10 s Heard".to_string(), since.to_string())),
            "{after} s after the Resume"
        );
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Listening, under 10 s heard, at the newest moment: the cards say
/// "Listening" with what they wait for, whole, and no figure (#2014,
/// Hugh; kept covered by Hugh 210 on #3332).
#[test]
fn the_cards_say_listening_while_under_ten_seconds_are_heard() {
    use timegrapher_core::measure::{listening_text, HeardSince, LISTENING_TITLE};
    let ctx = themed();
    let dir = std::env::temp_dir().join(format!("tg-listening-{}", std::process::id()));
    let mut app = synthetic(6.0, 0.0);
    app.bench.session.listen();
    let _input = super::tests::queued_capture(&mut app, &dir);
    assert!(app.running());
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.listening, Some(HeardSince::Start), "{r:?}");
    assert_eq!(r.rate_s_per_day, None);
    let text = cards_text(&app, &ctx);
    assert_eq!(painted(&text, LISTENING_TITLE), 3, "{text}");
    assert!(!text.contains("s/d"), "{text}");
    let r = app.card_reading();
    let (title, hover) = app.cards_state(r).2.expect("a word");
    assert_eq!(
        (title.as_str(), hover),
        (LISTENING_TITLE, listening_text(HeardSince::Start))
    );
    assert!(listening_text(HeardSince::Start).contains("since Listen started"));
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(dir);
}

/// Walter 274 on #3332: 60 s of watch, the input stalled 30 s (a break),
/// then 60 s more, stopped. Moved back to the first seconds after the
/// break, the cards say "Under 10 s Heard", since the break, never "No
/// Beats Heard" over beats, also where the stopped take is still finding
/// the beat there (Hugh 210).
#[test]
fn a_stopped_take_moved_back_after_a_stall_says_under_ten_seconds_heard() {
    use timegrapher_core::capture::{Block, Event};
    let base = std::env::temp_dir().join(format!("tg-stall-back-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    let once = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "paused".into());
    app.bench.session.listen();
    let info = app.info("paused", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let send = |app: &mut TimegrapherApp, from_us: f64| {
        for (k, samples) in once.samples.chunks(960).enumerate() {
            let us = from_us + (k * 960) as f64 / 48_000.0 * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            tx.send(Event::Audio(Block {
                samples: samples.to_vec(),
                at,
            }))
            .unwrap();
        }
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    };
    send(&mut app, 3e6);
    // The input stalls 30 s: the jump is left out as a break.
    send(&mut app, 93e6);
    app.stop();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(app.stopped_take().is_some());
    let average = app.bench.take.average_s;
    let since = "The figures need 10 s of sound: less than 10 s was heard since the break.";
    let under = Some(("Under 10 s Heard".to_string(), since.to_string()));
    for after in [1.0, 2.0, 3.0, 4.0] {
        let end = 90.0 + after;
        app.bench.panes_view.strip_end = Some(end);
        let r = app.card_reading().expect("a reading");
        assert_eq!(
            app.cards_state(Some(r)).2,
            under,
            "{after} s after the break"
        );
        // Where the stopped take is still finding the beat there, as on a
        // real watch's first seconds, it keeps the beats it heard.
        let at = app.bench.session.audio_of(end).unwrap();
        let s = app.stopped_take().unwrap().live.reading_at(at, average);
        assert!(s.beats_used > 0, "{after} s: {s:?}");
        let finding = LiveReading {
            finding_beat: true,
            ..s
        };
        let r = app.found_as_saved(finding, at, average);
        assert!(!r.finding_beat && r.beats_used > 0, "{after} s: {r:?}");
        assert_eq!(app.cards_state(Some(r)).2, under, "{after} s, finding");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Walter 274's #3334: the quick-listen guide clip heard live, stopped.
/// Live cut its beats at jumps its saved read doesn't find, so just after
/// one it held under a second of beats. Moved back anywhere over the
/// clip's regular beats, the cards give figures, as its saved take does,
/// never "No Beats Heard" over beats the strip draws, nor one card
/// "Waiting for More Beats" just after such a cut (#3355).
#[test]
fn a_stopped_take_moved_back_over_regular_beats_never_says_no_beats_heard() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let audio = timegrapher_core::audio::load(&clip).expect("the guide clip");
    let base = std::env::temp_dir().join(format!("tg-no-beats-back-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_listened(&base, &audio, |_| {});
    let cut = |l: &timegrapher_core::live::LiveAnalyzer| l.breaks().to_vec();
    // The case: live cut where the saved read doesn't.
    let live = cut(app.bench.recording.live.as_ref().unwrap());
    assert!(!live.is_empty(), "live cut nowhere");
    assert!(cut(&app.stopped_take().unwrap().live).is_empty());
    for k in 0..90 {
        let end = 62.0 + 0.2 * f64::from(k);
        app.bench.panes_view.strip_end = Some(end);
        let r = app.card_reading().expect("a reading");
        assert!(r.rate_s_per_day.is_some(), "{end:.1} s: {r:?}");
        // Every card's figure, over the whole Average Over: no one card
        // waits for more beats (#3355).
        assert!(r.span_s > 9.5, "{end:.1} s: {r:?}");
        assert!(r.amplitude_deg.is_some(), "{end:.1} s: {r:?}");
        assert_eq!(app.beat_error_words(None, Some(&r)), None, "{end:.1} s");
        assert_eq!(app.cards_state(Some(r)).2, None, "{end:.1} s");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Walter 279's #3355: the guide clip heard live, stopped, live's beats
/// cut where its saved read has no cut (here at 66 s, as live's own jumps
/// cut them in the built app). Looked back over the clip's regular beats
/// just after it, live holds a few seconds of beats and one card waits
/// for more that can't come. A stopped take reads as its saved take
/// opens: every card's figure, over the whole Average Over.
#[test]
fn a_stopped_take_moved_back_after_a_live_cut_reads_every_card() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let audio = timegrapher_core::audio::load(&clip).expect("the guide clip");
    let base = std::env::temp_dir().join(format!("tg-live-cut-back-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_listened(&base, &audio, |_| {});
    let live = app.bench.recording.live.as_mut().unwrap();
    live.set_breaks(vec![66.0]);
    assert!(live.breaks().contains(&66.0));
    assert!(!app.stopped_take().unwrap().live.breaks().contains(&66.0));
    for k in 0..60 {
        let end = 66.0 + 0.2 * f64::from(k);
        app.bench.panes_view.strip_end = Some(end);
        let r = app.card_reading().expect("a reading");
        assert!(r.span_s > 9.5, "{end:.1} s: {r:?}");
        assert!(r.rate_s_per_day.is_some(), "{end:.1} s: {r:?}");
        assert!(r.amplitude_deg.is_some(), "{end:.1} s: {r:?}");
        assert_eq!(app.beat_error_words(None, Some(&r)), None, "{end:.1} s");
        assert_eq!(app.cards_state(Some(r)).2, None, "{end:.1} s");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Walter 283 and Norm 260 on #3361: the guide clip with 6 s of silence
/// at 40 s, stopped. Moved back to where the stopped take is still finding
/// the beat after the silence, a wait that ends later in the take, the
/// card shows it as the file does, never a verdict read through the
/// silence ("No Beats Heard", "No Regular Beat"); from 55 s, the stopped
/// take's own figures.
#[test]
fn a_stopped_take_moved_back_after_a_silence_shows_its_file() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut audio = timegrapher_core::audio::load(&clip).expect("the guide clip");
    let at = 40 * 48_000;
    audio
        .samples
        .splice(at..at, std::iter::repeat_n(0.0f32, 6 * 48_000));
    audio.samples.truncate(90 * 48_000);
    let base = std::env::temp_dir().join(format!("tg-silence-back-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_listened(&base, &audio, |_| {});
    let average = app.bench.take.average_s;
    let mut finding = 0;
    for k in 0..25 {
        let end = 44.0 + 0.5 * f64::from(k);
        app.bench.panes_view.strip_end = Some(end);
        let r = app.card_reading().expect("a reading");
        let at = app.bench.session.audio_of(end).unwrap();
        let own = app.stopped_take().unwrap().live.reading_at(at, average);
        let words = app.cards_state(Some(r.clone())).2.map(|w| w.0);
        if own.finding_beat {
            finding += 1;
            for verdict in ["No Beats Heard", "No Regular Beat"] {
                assert_ne!(words.as_deref(), Some(verdict), "{end} s: {r:?}");
            }
        }
        if end >= 55.0 {
            assert!(!own.finding_beat, "{end} s");
            assert_eq!(r.rate_s_per_day, own.rate_s_per_day, "{end} s");
            assert_eq!(r.amplitude_deg, own.amplitude_deg, "{end} s");
            assert_eq!(r.beat_error_ms, own.beat_error_ms, "{end} s");
        }
    }
    assert!(
        finding > 0,
        "the stopped take finds the beat after the silence"
    );
    let _ = std::fs::remove_dir_all(base);
}

/// Walter 283's #3363: the guide clip with 6 s of silence at 40 s,
/// stopped, then masked 60 to 65 s. Just after the mask, good beats with
/// no fit yet are a beat being found on every card, never "No Beats
/// Heard" over them; from 4 s of fitted beats on, figures, the stopped
/// take's own (Norm 260's ruling).
#[test]
fn a_stopped_take_just_after_a_mask_is_finding_the_beat() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut audio = timegrapher_core::audio::load(&clip).expect("the guide clip");
    let at = 40 * 48_000;
    audio
        .samples
        .splice(at..at, std::iter::repeat_n(0.0f32, 6 * 48_000));
    let base = std::env::temp_dir().join(format!("tg-after-mask-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = stopped_listened(&base, &audio, |_| {});
    app.mask(60.0, 65.0);
    app.poll_stop_read();
    assert_eq!(app.stopped_take().unwrap().masked(), &[(60.0, 65.0)]);
    let average = app.bench.take.average_s;
    for k in 1..=21 {
        let end = 65.0 + 0.5 * f64::from(k);
        app.bench.panes_view.strip_end = Some(end);
        let r = app.card_reading().expect("a reading");
        let words = app.cards_state(Some(r.clone())).2.map(|w| w.0);
        assert_ne!(words.as_deref(), Some("No Beats Heard"), "{end} s: {r:?}");
        if end <= 66.0 {
            assert_eq!(words.as_deref(), Some("Finding the Beat"), "{end} s");
        }
        if end >= 70.0 {
            let at = app.bench.session.audio_of(end).unwrap();
            let own = app.stopped_take().unwrap().live.reading_at(at, average);
            assert!(r.rate_s_per_day.is_some(), "{end} s: {r:?}");
            assert_eq!(r.rate_s_per_day, own.rate_s_per_day, "{end} s");
        }
    }
    let _ = std::fs::remove_dir_all(base);
}

/// An amplitude and a beat error found in too few of the last 10 s's
/// windows are the last minute's, and their hovers say so in core's words;
/// found in them all, they say nothing of it (#3977). Found in none of the
/// minute's, the blank Amplitude card's hover says so, and which minute the
/// whole take's figure stands beside; one with sides read out of range says
/// that alone (#4161).
#[test]
fn a_figure_read_over_the_last_minute_says_so_in_its_hover() {
    use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
    let cfg = SynthConfig {
        duration_s: 90.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 270.0, |_| 0.0);
    let stream = timegrapher_core::stream::StreamConfig::default();
    let log = timegrapher_core::stream::analyze_samples(&sound.samples, 48_000, &stream);
    let hovers = |lost_after_s: f64, culled: Option<[f64; 2]>| {
        let mut log = log.clone();
        for w in (log.amplitude_windows.iter_mut()).filter(|w| w.start_s > lost_after_s) {
            (w.even_deg, w.odd_deg, w.beat_error_unlock_ms) = (None, None, None);
            w.set_culled([culled; 2]);
        }
        let mut app = synthetic(12.0, 0.0);
        app.bench.recording.live = Some(LiveAnalyzer::from_log(log, LiveConfig::default()));
        let r = app.card_reading().expect("a reading");
        let ctx = themed();
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        let mut drawn = |at: Option<egui::Pos2>| {
            let input = || egui::RawInput {
                events: Vec::from_iter(at.map(egui::Event::PointerMoved)),
                ..screen()
            };
            for _ in 0..3 {
                let _ = ctx.run(input(), |ctx| app.panels(ctx));
            }
            ctx.run(input(), |ctx| app.panels(ctx))
        };
        let out = drawn(None);
        [
            readouts::amplitude_figure(&r).unwrap_or("—".into()),
            readouts::beat_error_figure(&r).expect("a beat error"),
        ]
        .map(|f| {
            let at = out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == f => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            });
            assert!(at.is_some(), "{f} drawn: {}", painted_text(&out));
            painted_text(&drawn(at))
        })
    };
    let note = "Over the last 60 s, not 10 s: too few of the 2 s readings";
    for words in hovers(81.0, None) {
        assert!(words.contains(note), "{words}");
    }
    let why =
        "No amplitude: none of the 30 readings of 2 s in the last 60 s found it, and it needs 3.";
    for words in hovers(90.0, None) {
        assert!(!words.contains("Over the last"), "{words}");
        assert!(!words.contains("No amplitude"), "{words}");
    }
    let [blank, _] = hovers(29.0, None);
    assert!(blank.contains(why), "{blank}");
    let big = "The big figure is the last 60 s";
    assert!(blank.contains(big), "{blank}");
    let [out, _] = hovers(29.0, Some([-40.0, 0.0]));
    assert!(out.contains("No amplitude"), "{out}");
    assert!(!out.contains("found it, and it needs"), "{out}");
}
