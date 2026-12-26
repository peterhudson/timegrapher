//! Settings › Stations as cards (#3240, S2): the tests Hugh 197's spec
//! asks for.

use super::*;
use crate::app::input_meter::InputMeter;
use crate::app::tests::{painted_text, quiet_input, themed};
use timegrapher_core::capture::InputDevice;
use timegrapher_core::mixer::{GainState, InputGain};

/// Inputs a, b and c listed, Station 1 on a; Settings open at Stations.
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
    app.bench.recording.device = Some("coreaudio:a".into());
    app.settings_tab = Some(Tab::Stations);
    // Each is connected, but opens nothing in a test: "Not listening".
    app.scopes.opener = |_| crate::away::Away::answered(Err("no sound in tests".into()));
    app
}

/// A window `w` by `h` with `events`.
fn sized(w: f32, h: f32, events: Vec<egui::Event>) -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
        events,
        ..Default::default()
    }
}

/// Three frames of the Settings window, `w` by `h`; the last's output.
fn settled(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32, h: f32) -> egui::FullOutput {
    let mut out = None;
    for _ in 0..3 {
        out = Some(ctx.run(sized(w, h, vec![]), |ctx| {
            app.settings_window(ctx);
            theme::popups_above_dialogs(ctx);
        }));
    }
    out.unwrap()
}

/// Where `words` are painted, each time, in paint order.
fn placed(out: &egui::FullOutput, words: &str) -> Vec<egui::Rect> {
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .collect()
}

/// A click at `at` in a window `w` by `h`, and a frame after.
fn click(app: &mut TimegrapherApp, ctx: &egui::Context, at: egui::Pos2, (w, h): (f32, f32)) {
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
        vec![],
    ] {
        let _ = ctx.run(sized(w, h, e), |ctx| {
            app.settings_window(ctx);
            theme::popups_above_dialogs(ctx);
        });
    }
}

/// `meter` read for `device` just now, its level `pct` through a sound
/// server, so nothing reads it again in the test.
fn level_read(meter: &mut InputMeter, device: &str, pct: f64) {
    meter.gain_device = Some(device.into());
    meter.gain = Some(InputGain::SoundServer {
        server: "PulseAudio".into(),
    });
    meter.gain_state = Some(GainState {
        level: pct / 100.0,
        text: format!("{pct:.0}%"),
        agc: None,
    });
    meter.gain_read_at = Instant::now();
}

/// Two stations listening, Station 1's tab on show: each card shows its
/// own peak and its own microphone's level, and Station 2's slider sets
/// Station 2's microphone, not the one on show. A third station with no
/// tab has its own microphone's level too, set on its own.
#[test]
fn each_card_shows_and_sets_its_own_stations_level() {
    let base = std::env::temp_dir().join(format!("otg-card-level-{}", std::process::id()));
    let ctx = themed();
    let mut app = three();
    app.add_station();
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    for t in 0..2 {
        app.with_bench(t, |a| {
            let (capture, _tx) = quiet_input(&base.join(format!("{t}")));
            a.bench.recording.capture = Some(capture);
        });
    }
    level_read(&mut app.bench.recording.meter, "coreaudio:a", 62.0);
    app.bench.recording.meter.level.peak_dbfs = -21.0;
    app.with_bench(1, |a| {
        level_read(&mut a.bench.recording.meter, "coreaudio:b", 45.0);
        a.bench.recording.meter.level.peak_dbfs = -8.0;
    });
    let mut idle = InputMeter::default();
    level_read(&mut idle, "coreaudio:c", 30.0);
    app.idle_levels.insert(Some("coreaudio:c".into()), idle);
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let text = painted_text(&out);
    for words in ["−21 dBFS", "−8 dBFS", "62%", "45%", "30%"] {
        assert_eq!(placed(&out, words).len(), 1, "{words}: {text}");
    }
    // Station 3 isn't listening: a dash, not another's peak.
    assert_eq!(placed(&out, "–").len(), 1, "{text}");
    // Station 2's slider, left of its 45%, with Station 1's tab on show.
    let at = |r: egui::Rect| egui::pos2(r.left() - 120.0, r.center().y);
    click(&mut app, &ctx, at(placed(&out, "45%")[0]), size);
    assert_eq!(app.shown_at, 0, "Station 1's tab still on show");
    let station_2 = app.with_bench(1, |a| a.bench.recording.meter.gain_error.clone());
    assert!(
        station_2.flatten().is_some(),
        "Station 2's microphone was set"
    );
    assert_eq!(
        app.bench.recording.meter.gain_error, None,
        "not Station 1's"
    );
    // Station 3's, with no tab: its own microphone, and the bench on show
    // has its own microphone back.
    let out = settled(&mut app, &ctx, size.0, size.1);
    click(&mut app, &ctx, at(placed(&out, "30%")[0]), size);
    let idle = &app.idle_levels[&Some("coreaudio:c".to_string())];
    assert_eq!(idle.gain_device.as_deref(), Some("coreaudio:c"));
    assert!(idle.gain_error.is_some(), "Station 3's microphone was set");
    assert_eq!(
        app.bench.recording.meter.gain_error, None,
        "not Station 1's"
    );
    assert_eq!(app.bench.recording.device.as_deref(), Some("coreaudio:a"));
    let _ = std::fs::remove_dir_all(base);
}

/// The grid is three cards across at 2560 wide, two at 1000 and one at
/// 800, with Add Station in the next free cell.
#[test]
fn the_cards_are_three_two_and_one_across() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    app.add_station();
    for (w, h, across) in [(2560.0, 1440.0, 3), (1000.0, 700.0, 2), (800.0, 600.0, 1)] {
        let out = settled(&mut app, &ctx, w, h);
        let mics = placed(&out, "Microphone");
        let top = mics.iter().map(|r| r.top()).fold(f32::INFINITY, f32::min);
        let first_row = mics.iter().filter(|r| (r.top() - top).abs() < 1.0).count();
        assert_eq!(first_row, across, "at {w}: {mics:?}");
    }
    // With two stations at 2560, Add Station is the third cell of the row.
    app.stations.truncate(2);
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let mic = placed(&out, "Microphone")[0];
    let add = placed(&out, "Add Station")[0];
    assert!(add.top() < mic.bottom() + 200.0, "{add:?} {mic:?}");
    assert!(
        add.left() > placed(&out, "Microphone")[1].right(),
        "{add:?}"
    );
}

/// A pointer resting at `at` in a window `w` by `h`, hovers shown at
/// once; the last frame's output. In a fresh window, settled first:
/// egui holds a hover back after a click.
fn hovered(app: &mut TimegrapherApp, at: egui::Pos2, (w, h): (f32, f32)) -> egui::FullOutput {
    let ctx = &themed();
    settled(app, ctx, w, h);
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut out = None;
    for _ in 0..3 {
        out = Some(
            ctx.run(sized(w, h, vec![egui::Event::PointerMoved(at)]), |ctx| {
                app.settings_window(ctx);
                theme::popups_above_dialogs(ctx);
            }),
        );
    }
    out.unwrap()
}

/// Every card shows its Stand part while stands are shown, and its icon
/// is picked by pairing and is no button: its hover says what it shows
/// (#3258).
#[test]
fn every_card_has_its_stand_part_and_its_icon_is_no_button() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    app.stations[0].stand = Some(crate::app::stand_row::tests::sim_stand(1));
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    assert_eq!(placed(&out, "Stand").len(), 2, "{}", painted_text(&out));
    // Station 2's icon, left of its name: its hover, and a click there
    // changes nothing.
    let state = placed(&out, "Not listening")[1];
    let icon = egui::pos2(state.left() - 12.0 - 16.0, state.top() - 4.0);
    let text = painted_text(&hovered(&mut app, icon, size));
    assert!(text.contains(UNPAIRED_HINT), "{text}");
    let before = app.stations.clone();
    click(&mut app, &ctx, icon, size);
    assert_eq!(app.stations, before);
    assert_eq!(app.station_icon(1), theme::Icon::Cradle);
    // Station 1's, paired.
    let state = placed(&out, "Not listening")[0];
    let icon = egui::pos2(state.left() - 12.0 - 16.0, state.top() - 4.0);
    let text = painted_text(&hovered(&mut app, icon, size));
    assert!(text.contains(PAIRED_HINT), "{text}");
}

/// The pencil after a station's name selects the whole name, so what is
/// typed next replaces it; it hides while the name is edited (#3258).
#[test]
fn the_pencil_selects_the_name_to_type_over() {
    let ctx = themed();
    let mut app = three();
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let name = placed(&out, "Station 1")[0];
    let pencil = egui::pos2(name.right() + 6.0 + 7.0, name.center().y);
    let text = painted_text(&hovered(&mut app, pencil, size));
    assert!(text.contains(NAME_HINT), "{text}");
    click(&mut app, &ctx, pencil, size);
    let _ = ctx.run(
        sized(size.0, size.1, vec![egui::Event::Text("Bench".into())]),
        |ctx| app.settings_window(ctx),
    );
    assert_eq!(app.stations[0].name, "Bench");
}

/// A name too long for its header ends in "…", before the pencil, and is
/// whole in its hover (#3280); while it is edited nothing is cut.
#[test]
fn a_name_too_long_for_its_header_ends_in_an_ellipsis() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    let long = "Pepsi Bench One With A Longer Name Than Its Card";
    app.stations[0].name = long.into();
    let size = (1000.0, 900.0);
    let cut = |out: &egui::FullOutput, name: &str| {
        (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.galley.elided),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: {}", painted_text(out)))
    };
    let out = settled(&mut app, &ctx, size.0, size.1);
    assert!(cut(&out, long) && !cut(&out, "Station 2"));
    let name = placed(&out, long)[0];
    let text = painted_text(&hovered(&mut app, name.center(), size));
    assert!(text.contains(&format!("{long}\n\n{NAME_HINT}")), "{text}");
    let pencil = egui::pos2(name.right() + 6.0 + 7.0, name.center().y);
    click(&mut app, &ctx, pencil, size);
    let out = settled(&mut app, &ctx, size.0, size.1);
    assert!(!cut(&out, long), "whole to edit");
}

/// A name typed over Station 1's that another station is shown by, or
/// that makes its stand read "This station's stand", goes back as it was
/// once the edit ends; a free one is kept (#3269).
#[test]
fn a_name_not_free_goes_back_when_its_edit_ends() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    let size = (2560.0, 1440.0);
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    let typed = |app: &mut TimegrapherApp, words: &str| {
        let out = settled(app, &ctx, size.0, size.1);
        let name = placed(&out, &app.station_title(0))[0];
        let pencil = egui::pos2(name.right() + 6.0 + 7.0, name.center().y);
        click(app, &ctx, pencil, size);
        for e in [
            vec![egui::Event::Text(words.into())],
            vec![enter.clone()],
            vec![],
        ] {
            let _ = ctx.run(sized(size.0, size.1, e), |ctx| app.settings_window(ctx));
        }
        app.stations[0].name.clone()
    };
    assert_eq!(typed(&mut app, "Station 2"), "Station 1");
    assert_eq!(typed(&mut app, "This station"), "Station 1");
    assert_eq!(typed(&mut app, "Bench"), "Bench");
    // An edit left by another tab, then Settings closed, ends too (Hugh
    // 202): "Station 2" typed over Bench, no Enter.
    let out = settled(&mut app, &ctx, size.0, size.1);
    let name = placed(&out, "Bench")[0];
    click(
        &mut app,
        &ctx,
        egui::pos2(name.right() + 13.0, name.center().y),
        size,
    );
    let _ = ctx.run(
        sized(size.0, size.1, vec![egui::Event::Text("Station 2".into())]),
        |ctx| app.settings_window(ctx),
    );
    let general = placed(&settled(&mut app, &ctx, size.0, size.1), "General")[0];
    click(&mut app, &ctx, general.center(), size);
    assert_eq!(app.settings_tab, Some(Tab::General));
    settled(&mut app, &ctx, size.0, size.1);
    app.settings_tab = None;
    settled(&mut app, &ctx, size.0, size.1);
    assert_eq!(
        [app.station_title(0), app.station_title(1)],
        ["Bench", "Station 2"]
    );
    // A save mid-edit, at quit or autosave, keeps the name the edit began
    // with, and leaves the edit alone (Vernon 366).
    app.settings_tab = Some(Tab::Stations);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let name = placed(&out, "Bench")[0];
    click(
        &mut app,
        &ctx,
        egui::pos2(name.right() + 13.0, name.center().y),
        size,
    );
    let _ = ctx.run(
        sized(size.0, size.1, vec![egui::Event::Text("Station 2".into())]),
        |ctx| app.settings_window(ctx),
    );
    let names: Vec<String> = (app.stations_kept().into_iter()).map(|s| s.name).collect();
    assert_eq!(names, ["Bench", "Station 2"]);
    assert_eq!(app.stations[0].name, "Station 2");
}

/// Typing a name one key a frame, through a title another station has,
/// keeps the whole name once it is free (Vernon 366).
#[test]
fn a_name_typed_through_a_taken_one_is_kept_whole() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let name = placed(&out, "Station 1")[0];
    click(
        &mut app,
        &ctx,
        egui::pos2(name.right() + 13.0, name.center().y),
        size,
    );
    let enter = egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    };
    for e in [
        vec![egui::Event::Text("Station 2".into())],
        vec![egui::Event::Text("0".into())],
        vec![enter],
        vec![],
    ] {
        let _ = ctx.run(sized(size.0, size.1, e), |ctx| app.settings_window(ctx));
    }
    assert_eq!(app.stations[0].name, "Station 20");
}

/// A click from one name straight into another's field ends the first
/// edit: Station 1 goes back, and Station 3's edit is the one kept
/// (Vernon 366).
#[test]
fn a_click_from_one_name_into_another_ends_the_first_edit() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    app.add_station();
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let name = placed(&out, "Station 1")[0];
    let third = placed(&out, "Station 3")[0];
    click(
        &mut app,
        &ctx,
        egui::pos2(name.right() + 13.0, name.center().y),
        size,
    );
    let _ = ctx.run(
        sized(size.0, size.1, vec![egui::Event::Text("Station 2".into())]),
        |ctx| app.settings_window(ctx),
    );
    click(&mut app, &ctx, third.center(), size);
    assert_eq!(app.stations[0].name, "Station 1");
    assert_eq!(app.name_edit.as_ref().map(|e| e.0), Some(2));
}

/// Removing a station leaves no station left empty shown by another's
/// name: Station 3, left empty, stays "Station 3" (#3269).
#[test]
fn a_station_left_empty_keeps_its_number_when_one_before_it_goes() {
    let mut app = three();
    app.add_station();
    app.add_station();
    app.stations[0].name = "Station 2".into();
    app.stations[1].name = "Bench".into();
    // Spaces only: shown by its number too.
    app.stations[2].name = "  ".into();
    app.remove_station(1);
    assert_eq!(app.station_title(0), "Station 2");
    assert_eq!(app.station_title(1), "Station 3");
}

/// The colours the Settings window is drawn in.
fn palette() -> &'static theme::Palette {
    let mut pal = None;
    let _ = themed().run(Default::default(), |ctx| {
        egui::Area::new(egui::Id::new("palette")).show(ctx, |ui| pal = Some(theme::pal(ui)));
    });
    pal.unwrap()
}

/// The accent and the tertiary text colour.
fn accent_and_grey() -> (egui::Color32, egui::Color32) {
    let pal = palette();
    (pal.accent, pal.text_tertiary)
}

/// Three frames of the Settings window, `w` by `h`, seconds apart, so the
/// sheet has faded in and draws its own colours; the last's output.
fn faded_in(app: &mut TimegrapherApp, ctx: &egui::Context, (w, h): (f32, f32)) -> egui::FullOutput {
    let mut out = None;
    let now = ctx.input(|i| i.time);
    for t in 1..4 {
        let input = egui::RawInput {
            time: Some(now + f64::from(t)),
            ..sized(w, h, vec![])
        };
        out = Some(ctx.run(input, |ctx| app.settings_window(ctx)));
    }
    out.unwrap()
}

/// Every headphones button drawn lit: an [`EARS`] square filled in the
/// accent.
fn lit_buttons(out: &egui::FullOutput, accent: egui::Color32) -> Vec<egui::Rect> {
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == accent && r.rect.size() == Vec2::splat(EARS) => {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

/// Card `k`'s headphones button, from the lit one on card `lit_on`: the
/// same place on each card, a card's state words marking where it is.
fn button_on(out: &egui::FullOutput, lit: egui::Rect, lit_on: usize, k: usize) -> egui::Rect {
    let state = placed(out, "Not listening");
    lit.translate(Vec2::new(state[k].left() - state[lit_on].left(), 0.0))
}

/// Opening Stations selects the card of the station whose tab is on
/// show; a click on another card selects that one; leaving lets the
/// selection go (#3258). The selected card shows it by its lit
/// headphones button alone: no card has an outline (#3341).
#[test]
fn the_selected_card_starts_on_the_tab_on_show_and_follows_a_click() {
    let ctx = themed();
    let (accent, _) = accent_and_grey();
    let mut app = three();
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.show_bench(1);
    app.settings_tab = Some(Tab::Stations);
    app.bench.recording.hearing.on = true;
    let size = (2560.0, 1440.0);
    let out = faded_in(&mut app, &ctx, size);
    assert_eq!(app.selected_card(), Some(1));
    let state = placed(&out, "Not listening");
    // Lit on the selected card alone, right of its state words.
    let lit = lit_buttons(&out, accent);
    assert_eq!(lit.len(), 1, "{lit:?}");
    let pitch = state[1].left() - state[0].left();
    assert!(lit[0].left() > state[1].right());
    assert!(
        lit[0].right() < state[1].left() + pitch,
        "{lit:?} {state:?}"
    );
    // No outline: nothing stroked in the accent round a card.
    let outlines = (out.shapes.iter())
        .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.stroke.color == accent && r.stroke.width > 0.0))
        .count();
    assert_eq!(outlines, 0);
    let text = painted_text(&hovered(&mut app, lit[0].center(), size));
    assert!(text.contains(HEADPHONES_ON_HINT), "{text}");
    let dim = button_on(&out, lit[0], 1, 0);
    let text = painted_text(&hovered(&mut app, dim.center(), size));
    assert!(text.contains(HEADPHONES_OFF_HINT), "{text}");
    // A click on Station 1's card's words selects it, and lights its
    // button.
    click(&mut app, &ctx, state[0].center(), size);
    assert_eq!(app.selected_card(), Some(0));
    let out = faded_in(&mut app, &ctx, size);
    assert_eq!(lit_buttons(&out, accent), [dim]);
    app.settings_tab = None;
    settled(&mut app, &ctx, size.0, size.1);
    assert_eq!(app.selected_card(), None);
    // Opened again: the tab on show's card.
    app.settings_tab = Some(Tab::Stations);
    settled(&mut app, &ctx, size.0, size.1);
    assert_eq!(app.selected_card(), Some(1));
}

/// Each card's headphones button is as tall as the station's icon and
/// centred up and down on its title bar, at the right end, right of the
/// colour dots where they are beside the name; the name and its state
/// stay clear of it, and it makes no title bar taller (#3529).
#[test]
fn each_cards_headphones_button_is_centred_in_its_title_bar() {
    let ctx = themed();
    let (accent, _) = accent_and_grey();
    for (w, n) in [2560.0, 1000.0, 800.0]
        .into_iter()
        .flat_map(|w| [1, 2, 3].map(|n| (w, n)))
    {
        let mut app = three();
        while app.stations.len() < n {
            app.add_station();
        }
        app.bench.recording.hearing.on = true;
        let out = faded_in(&mut app, &ctx, (w, 1440.0));
        let lit = lit_buttons(&out, accent);
        assert_eq!(lit.len(), 1, "{w}, {n} stations: {lit:?}");
        let b = lit[0];
        assert_eq!(b.size(), Vec2::splat(32.0));
        // The title bar: rounded at its top corners alone.
        let bar = (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Rect(r)
                    if r.rect.contains_rect(b)
                        && r.corner_radius.nw == theme::CARD_RADIUS
                        && r.corner_radius.sw == 0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("the title bar");
        let dots: Vec<egui::Pos2> = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Circle(d) if bar.contains(d.center) && d.radius > 4.0 => {
                    Some(d.center)
                }
                _ => None,
            })
            .collect();
        assert!(
            dots.len() >= crate::settings::Tape::ALL.len(),
            "{w}, {n}: {dots:?}"
        );
        let at = format!("{w}, {n} stations: {b:?} in {bar:?}, dots {dots:?}");
        assert!(
            (bar.right() - settings_cards::CARD_PAD - b.right()).abs() < 1.0,
            "{at}"
        );
        let (name, state) = (
            placed(&out, "Station 1")[0],
            placed(&out, "Not listening")[0],
        );
        assert!(name.right() < b.left() && state.right() < b.left(), "{at}");
        // The row the name and its state fill, which the button doesn't
        // stretch.
        let row = (name.top() + state.bottom()) / 2.0;
        assert!((b.center().y - row).abs() < 2.0, "{at}, row {row}");
        if bar.width() >= DOTS_BESIDE_W {
            assert!((b.center().y - bar.center().y).abs() < 1.0, "{at}");
            for d in &dots {
                assert!((d.y - b.center().y).abs() < 1.0 && d.x < b.left(), "{at}");
            }
        } else {
            assert!(dots.iter().all(|d| d.y > state.bottom()), "{at}");
        }
    }
}

/// A dim headphones button selects its card and hears it, the
/// headphones on or not; the lit one stops them (#3341).
#[test]
fn a_cards_headphones_button_hears_it_and_the_lit_one_stops() {
    let ctx = themed();
    let (accent, _) = accent_and_grey();
    let mut app = three();
    app.add_station();
    app.bench.recording.hearing.on = true;
    let size = (2560.0, 1440.0);
    let out = faded_in(&mut app, &ctx, size);
    assert_eq!(app.selected_card(), Some(0));
    let lit = lit_buttons(&out, accent)[0];
    let second = button_on(&out, lit, 0, 1);
    // A dim button is in the text colour, not greyed (#3529).
    let text_ink = |out: &egui::FullOutput, button: egui::Rect| {
        let on = inks(out, button);
        assert!(
            !on.is_empty() && on.iter().all(|&c| c == palette().text),
            "{on:?}"
        );
    };
    text_ink(&out, second);
    // On: a click on Station 2's dim button moves the headphones there.
    click(&mut app, &ctx, second.center(), size);
    assert_eq!(app.selected_card(), Some(1));
    assert!(app.bench.recording.hearing.on);
    // Its button, now lit, stops them; the card stays selected.
    click(&mut app, &ctx, second.center(), size);
    assert_eq!(app.selected_card(), Some(1));
    assert!(!app.bench.recording.hearing.on);
    let out = faded_in(&mut app, &ctx, size);
    assert!(lit_buttons(&out, accent).is_empty(), "none lit while off");
    text_ink(&out, lit);
    text_ink(&out, second);
    let text = painted_text(&hovered(&mut app, second.center(), size));
    assert!(text.contains(HEADPHONES_OFF_HINT), "{text}");
    // Off: a click on Station 1's dim button selects it and hears it.
    click(&mut app, &ctx, lit.center(), size);
    assert_eq!(app.selected_card(), Some(0));
    assert!(app.bench.recording.hearing.on);
}

/// On a station with no microphone the button is greyed, never lit, and
/// a click on it only selects the card (#3258, #3341).
#[test]
fn the_headphones_button_is_greyed_on_a_station_with_no_microphone() {
    let ctx = themed();
    let (accent, grey) = accent_and_grey();
    let mut app = three();
    app.bench.recording.hearing.on = true;
    let size = (2560.0, 1440.0);
    let out = faded_in(&mut app, &ctx, size);
    let button = lit_buttons(&out, accent)[0];
    let glyph = egui::Rect::from_center_size(button.center(), Vec2::splat(18.0));
    let on = inks(&out, glyph);
    assert!(on.contains(&egui::Color32::WHITE), "{on:?}");
    app.bench.recording.device = None;
    let out = faded_in(&mut app, &ctx, size);
    assert!(lit_buttons(&out, accent).is_empty());
    let off = inks(&out, glyph);
    assert!(!off.is_empty() && off.iter().all(|&c| c == grey), "{off:?}");
    click(&mut app, &ctx, button.center(), size);
    assert!(
        app.bench.recording.hearing.on,
        "a click does nothing to them"
    );
    let text = painted_text(&hovered(&mut app, button.center(), size));
    assert!(
        text.contains("Choose this station's microphone first"),
        "{text}"
    );
    // Station 1 selected, Station 2 with no microphone: a click on
    // Station 2's greyed button selects its card, and with the
    // headphones off leaves them off, nothing to hear (Vernon 385).
    let mut app = three();
    app.add_station();
    app.stations[1].mic = None;
    app.bench.recording.hearing.on = true;
    let out = faded_in(&mut app, &ctx, size);
    assert_eq!(app.selected_card(), Some(0));
    let second = button_on(&out, lit_buttons(&out, accent)[0], 0, 1);
    app.bench.recording.hearing.on = false;
    click(&mut app, &ctx, second.center(), size);
    assert_eq!(app.selected_card(), Some(1));
    assert!(!app.bench.recording.hearing.on);
}

/// The colours drawn in the square `r`, text left out.
fn inks(out: &egui::FullOutput, r: egui::Rect) -> Vec<egui::Color32> {
    (out.shapes.iter())
        .filter(|c| !matches!(c.shape, egui::Shape::Text(_)))
        .filter(|c| r.contains_rect(c.shape.visual_bounding_rect()))
        .filter_map(|c| match &c.shape {
            egui::Shape::Path(p) if p.stroke.width > 0.0 => match p.stroke.color {
                egui::epaint::ColorMode::Solid(c) => Some(c),
                _ => None,
            },
            egui::Shape::Path(p) => Some(p.fill),
            egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
            egui::Shape::Circle(c) => Some(c.fill),
            egui::Shape::Mesh(m) => m.vertices.first().map(|v| v.color),
            _ => None,
        })
        .collect()
}

/// A press on something drawn over a card, such as another card's menu,
/// doesn't select the card under it (#3258, Vernon 352's M5).
#[test]
fn a_press_on_a_menu_over_a_card_doesnt_select_it() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    assert_eq!(app.selected_card(), Some(0));
    let at = placed(&out, "Not listening")[1].center();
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
        let _ = ctx.run(sized(size.0, size.1, e), |ctx| {
            app.settings_window(ctx);
            // A menu open over Station 2's card.
            egui::Area::new(egui::Id::new("a menu"))
                .order(egui::Order::Tooltip)
                .fixed_pos(at - Vec2::splat(40.0))
                .show(ctx, |ui| {
                    ui.allocate_exact_size(Vec2::splat(80.0), egui::Sense::click());
                });
        });
    }
    assert_eq!(app.selected_card(), Some(0));
    // Without it, the same press selects Station 2.
    click(&mut app, &ctx, at, size);
    assert_eq!(app.selected_card(), Some(1));
}

/// Show Every Input and Rescan are the microphone menu's last items, and
/// no longer a row and a button of their own.
#[test]
fn show_every_input_and_rescan_are_in_the_menu() {
    let ctx = themed();
    let mut app = three();
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    assert!(placed(&out, SHOW_EVERY_INPUT).is_empty());
    assert!(placed(&out, RESCAN).is_empty());
    click(
        &mut app,
        &ctx,
        placed(&out, "A Mic")[0].center(),
        (2560.0, 1440.0),
    );
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let every = placed(&out, SHOW_EVERY_INPUT);
    let rescan = placed(&out, RESCAN);
    assert_eq!(
        (every.len(), rescan.len()),
        (1, 1),
        "{}",
        painted_text(&out)
    );
    let last_mic = placed(&out, "C Mic").last().copied().unwrap();
    assert!(every[0].top() > last_mic.top() && rescan[0].top() > every[0].top());
    click(&mut app, &ctx, every[0].center(), (2560.0, 1440.0));
    assert!(app.bench.recording.all_inputs, "Show Every Input picked");
}

/// The microphone standing in for a station's own, picked by hand, is the
/// station's from then on (#4046).
#[test]
fn the_microphone_standing_in_picked_by_hand_is_kept() {
    let size = (1600.0, 1000.0);
    let ctx = themed();
    let mut app = three();
    let listed = app.devices.clone();
    app.bench.recording.device = Some("coreaudio:own".into());
    app.inputs_listed(listed);
    let kept = |app: &TimegrapherApp| app.stations_kept()[0].mic.clone();
    assert_eq!(kept(&app).as_deref(), Some("coreaudio:own"));
    let stands_in = app.mic_label(0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let menu = placed(&out, &stands_in)[0].center();
    click(&mut app, &ctx, menu, size);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let row = placed(&out, &stands_in).last().unwrap().center();
    click(&mut app, &ctx, row, size);
    assert_eq!(kept(&app), app.bench.recording.device);
}

/// The microphone menu shows every row it has, Rescan the last, the first
/// time it opens, which is when the app first looks for microphones, and
/// after Rescan finds more (#4092).
#[test]
fn the_microphone_menu_opens_tall_enough_for_rescan() {
    use crate::app::recording::inputs::PLUGGED_IN;
    let size = (1600.0, 1000.0);
    let plug_in = |n: usize| {
        let a = three().devices[0].clone();
        let mic = |i: usize| InputDevice {
            id: format!("coreaudio:{i}"),
            name: format!("Mic {i}"),
            ..a.clone()
        };
        PLUGGED_IN.set((1..=n).map(mic).collect());
    };
    // Whether `words` are painted whole, the last time.
    let whole = |out: &egui::FullOutput, words: &str| {
        let shown = |c: &egui::epaint::ClippedShape| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                let at = t.galley.rect.translate(t.pos.to_vec2());
                Some(c.clip_rect.expand(1.0).contains_rect(at))
            }
            _ => None,
        };
        out.shapes.iter().filter_map(shown).next_back() == Some(true)
    };
    for (n, two) in [(2, false), (3, false), (12, false), (12, true)] {
        let ctx = themed();
        let mut app = three();
        app.devices.clear();
        app.bench.recording.devices_listed = false;
        app.bench.recording.device = None;
        if two {
            app.add_station();
        }
        plug_in(n);
        for n in [n, n + 1] {
            let out = settled(&mut app, &ctx, size.0, size.1);
            let menu = placed(&out, &app.mic_label(0))[0].center();
            click(&mut app, &ctx, menu, size);
            let out = settled(&mut app, &ctx, size.0, size.1);
            for words in [&format!("Mic {n}"), SHOW_EVERY_INPUT, RESCAN] {
                assert!(
                    whole(&out, words),
                    "{n} inputs, two {two}: {words} in {}",
                    painted_text(&out)
                );
            }
            plug_in(n + 1);
            click(&mut app, &ctx, placed(&out, RESCAN)[0].center(), size);
        }
    }
}

/// With two stations, a station's microphone menu says System default may
/// be one of the others, so one microphone isn't given to both; with one
/// station it doesn't matter and isn't said (#3462).
#[test]
fn the_menu_says_system_default_may_be_another_microphone_here() {
    for two in [false, true] {
        let ctx = themed();
        let mut app = three();
        let ids = [
            "alsa:hw:CARD=A,DEV=0",
            "alsa:hw:CARD=B,DEV=0",
            "alsa:default",
        ];
        for (d, id) in app.devices.iter_mut().zip(ids) {
            d.id = id.into();
        }
        app.bench.recording.device = Some(ids[0].into());
        if two {
            app.add_station();
        }
        let out = settled(&mut app, &ctx, 2560.0, 1440.0);
        let menu = placed(&out, &app.mic_label(0))[0].center();
        click(&mut app, &ctx, menu, (2560.0, 1440.0));
        let text = painted_text(&settled(&mut app, &ctx, 2560.0, 1440.0));
        assert!(text.contains(SHOW_EVERY_INPUT), "the menu is open: {text}");
        let said = text.contains("System default may be one of these microphones.");
        assert_eq!(said, two, "{text}");
    }
}

/// Clocks kept for microphones no station has are counted under the
/// grid, and open to their rows, each with Forget; a station's own is on
/// its card.
#[test]
fn kept_clocks_of_other_microphones_are_counted_under_the_grid() {
    let ctx = themed();
    let mut app = three();
    let clock = |id: &str, name: &str, ppm: f64| clockstore::DeviceClock {
        device: name.into(),
        id: Some(id.into()),
        port: None,
        ppm,
        ppm_sd: None,
        span_s: 1500.0,
        measured_utc: "2026-10-20T00:00:00Z".into(),
        source: "app".into(),
    };
    let mut store = clockstore::ClockStore::default();
    store.set(clock("coreaudio:a", "A Mic", -12.5));
    store.set(clock("coreaudio:b", "B Mic", 3.0));
    store.set(clock("coreaudio:x", "X Mic", 7.0));
    app.kept_clocks = Ok(store);
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let text = painted_text(&out);
    assert_eq!(placed(&out, "Clock").len(), 1, "Station 1's own: {text}");
    let more = placed(&out, "Kept clocks of 2 other microphones ›");
    assert_eq!(more.len(), 1, "{text}");
    assert_eq!(placed(&out, "Forget").len(), 1, "{text}");
    click(&mut app, &ctx, more[0].center(), (2560.0, 1440.0));
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    assert_eq!(placed(&out, "Forget").len(), 3, "{}", painted_text(&out));
    // Open, the line ends in a mark the app's font has (#4184).
    let open = "Kept clocks of 2 other microphones ⏷";
    assert_eq!(placed(&out, open).len(), 1, "{}", painted_text(&out));
    let font = egui::FontId::proportional(theme::CAPTION_PT);
    assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, open)));
    // Every microphone a station's: nothing under the grid.
    app.add_station();
    app.add_station();
    app.stations[2].mic = Some("coreaudio:x".into());
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    assert!(!painted_text(&out).contains("other microphone"));
    assert_eq!(placed(&out, "Clock").len(), 3);
}

/// Once another microphone is picked after Stop, the card's Clock and its
/// Forget are that one's, and the one it last listened to is among the
/// others (#4174). The system default keeps the input it was heard as.
#[test]
fn a_cards_clock_is_that_of_the_microphone_picked() {
    let ctx = themed();
    let mut app = three();
    let mut store = clockstore::ClockStore::default();
    for (id, name, ppm) in [
        ("coreaudio:a", "A Mic", 20.0),
        ("coreaudio:b", "B Mic", -7.0),
    ] {
        store.set(clockstore::DeviceClock {
            device: name.into(),
            id: Some(id.into()),
            port: None,
            ppm,
            ppm_sd: None,
            span_s: 1500.0,
            measured_utc: "2026-12-20T00:00:00Z".into(),
            source: "set".into(),
        });
    }
    app.kept_clocks = Ok(store);
    app.bench.recording.clock_track = Some(ClockTrack {
        device: "A Mic".into(),
        id: Some("coreaudio:a".into()),
        port: None,
        shown: "A Mic".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: None,
    });
    let ppm = |app: &TimegrapherApp| app.station_kept(0).unwrap().map(|c| c.ppm);
    assert_eq!(ppm(&app), Some(20.0));
    app.bench.recording.device = Some("coreaudio:b".into());
    assert_eq!(ppm(&app), Some(-7.0));
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let forget = placed(&out, "Forget");
    assert_eq!(forget.len(), 1, "{}", painted_text(&out));
    click(&mut app, &ctx, forget[0].center(), (2560.0, 1440.0));
    assert_eq!(
        app.forget_ask.take().map(|c| c.device).as_deref(),
        Some("B Mic")
    );
    // One with no clock kept has none, not the last one's.
    app.bench.recording.device = Some("coreaudio:c".into());
    assert_eq!(ppm(&app), None);
    app.bench.recording.device = None;
    assert_eq!(ppm(&app), Some(20.0));
}

/// While a station listens, its card's clock is that of the microphone
/// heard, though another is named by then (#4174).
#[test]
fn a_listening_cards_clock_is_that_of_the_microphone_heard() {
    let base = std::env::temp_dir().join(format!("otg-card-heard-{}", std::process::id()));
    let mut app = three();
    let (mut capture, _tx) = quiet_input(&base);
    capture.is_file = false;
    let rec = &mut app.bench.recording;
    rec.capture = Some(capture);
    rec.timed_as = rec.device.replace("coreaudio:b".into());
    rec.clock_track = Some(ClockTrack {
        device: "A Mic".into(),
        id: Some("coreaudio:a".into()),
        port: None,
        shown: "A Mic".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: None,
    });
    let id = |app: &TimegrapherApp| app.station_input(0).unwrap().id;
    assert_eq!(id(&app).as_deref(), Some("coreaudio:a"));
    app.bench.recording.capture = None;
    assert_eq!(id(&app).as_deref(), Some("coreaudio:b"), "after Stop");
    let _ = std::fs::remove_dir_all(base);
}

/// The system default was heard, then that same input is picked by its
/// own id: the clock is still that of the input as it was heard, under the
/// name it was timed by (#4174).
#[test]
fn an_input_heard_as_the_default_keeps_its_clock_when_picked() {
    let mut app = three();
    let rec = &mut app.bench.recording;
    rec.timed_as = None;
    rec.device = Some("coreaudio:b".into());
    rec.clock_track = Some(ClockTrack {
        device: "B Mic, as heard".into(),
        id: Some("coreaudio:b".into()),
        port: None,
        shown: "System default".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: None,
    });
    let input = app.station_input(0).unwrap();
    assert_eq!(input.id.as_deref(), Some("coreaudio:b"));
    assert_eq!(input.name, "B Mic, as heard");
}

/// A clock kept by a name two inputs share shows on no card, so it is
/// listed under the grid, with its Forget (Vernon 340 on #3246).
#[test]
fn a_clock_kept_by_a_shared_name_is_listed_under_the_grid() {
    let ctx = themed();
    let device = |id: &str| InputDevice {
        id: id.into(),
        name: "USB Audio".into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let mut app =
        TimegrapherApp::with_devices(vec![device("coreaudio:a"), device("coreaudio:b")], None);
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("coreaudio:a".into());
    app.settings_tab = Some(Tab::Stations);
    let mut store = clockstore::ClockStore::default();
    store.set(clockstore::DeviceClock {
        device: "USB Audio".into(),
        id: None,
        port: None,
        ppm: -12.5,
        ppm_sd: None,
        span_s: 1500.0,
        measured_utc: "2026-10-20T00:00:00Z".into(),
        source: "set".into(),
    });
    app.kept_clocks = Ok(store);
    assert!(app.station_kept(0).is_err(), "the card can't use it");
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let more = placed(&out, "Kept clock of 1 other microphone ›");
    assert_eq!(more.len(), 1, "{}", painted_text(&out));
    click(&mut app, &ctx, more[0].center(), (2560.0, 1440.0));
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    assert_eq!(placed(&out, "Forget").len(), 1, "{}", painted_text(&out));
}

/// Remove Station is live on every card, the one of the station whose
/// tab is on show included (#3259): it closes that tab first.
#[test]
fn remove_station_is_live_on_every_card() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    app.station_tabs_settled();
    // Each Remove Station's alpha: a greyed one is drawn at about half.
    let alphas = |out: &egui::FullOutput| -> Vec<f32> {
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == "Remove Station" => {
                    Some(f32::from(t.fallback_color.a()))
                }
                _ => None,
            })
            .collect()
    };
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let a = alphas(&out);
    assert_eq!(a.len(), 2, "{}", painted_text(&out));
    assert_eq!(a[0], a[1], "neither is greyed: {a:?}");
    assert_eq!(
        REMOVE_HINT,
        "Forget this station and close its tab, asking first while it listens, runs a test \
         plan or holds sound not saved. Nothing saved is touched."
    );
}

/// The shown station's Reduce USB Whine follows the device it listens
/// to: on the system default, the default's own id.
#[test]
fn the_shown_cards_whine_switch_keys_on_the_device_heard() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(
        vec![InputDevice {
            id: "alsa:hw:2".into(),
            name: "USB Stand".into(),
            manufacturer: None,
            is_default: true,
            default_config: None,
            supported: Vec::new(),
        }],
        None,
    );
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = None;
    app.settings_tab = Some(Tab::Stations);
    let size = (2560.0, 1440.0);
    let out = settled(&mut app, &ctx, size.0, size.1);
    let name = placed(&out, "Reduce USB Whine")[0];
    // The switch at the card's right, where the Level row's dash ends.
    let right = placed(&out, "–")[0].right();
    click(
        &mut app,
        &ctx,
        egui::pos2(right - 14.0, name.bottom()),
        size,
    );
    assert_eq!(app.usb_whine_on, vec!["alsa:hw:2".to_string()]);
}

/// Reduce USB Whine changed while a station listens: its own card says the
/// take isn't read the way the switch shows, until they agree again, by
/// the switch or by the next Listen. The take, and the other station's
/// card, stay as they were (Hugh 211 and Norm 262 on #3230).
#[test]
fn a_whine_switch_changed_mid_take_says_how_the_take_is_read() {
    use timegrapher_core::whine::UsbWhine;
    const WITHOUT: &str = "This take is read without it. Stop, then Listen, to read with it.";
    const WITH: &str = "This take is read with it. Stop, then Listen, to read without it.";
    const NORMAL: &str = "Lowers a USB stand's 1 kHz whine.";
    let base = std::env::temp_dir().join(format!("otg-whine-says-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(true));
    let mut inputs = Vec::new();
    let mut listen = |app: &mut TimegrapherApp| {
        app.start_microphone();
        assert!(app.opening_input(), "{:?}", app.message);
        let (capture, tx) = quiet_input(&base.join(inputs.len().to_string()));
        app.opened_with(capture);
        inputs.push(tx);
        app.poll();
        assert!(app.running(), "{:?}", app.message);
    };
    let ctx = themed();
    // Each card's caption, Station 1's first.
    let captions = |app: &mut TimegrapherApp| -> Vec<&'static str> {
        let out = settled(app, &ctx, 2560.0, 1440.0);
        let mut at: Vec<(f32, &str)> = ([WITHOUT, WITH, NORMAL].into_iter())
            .flat_map(|w| placed(&out, w).into_iter().map(move |r| (r.left(), w)))
            .collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        at.into_iter().map(|(_, w)| w).collect()
    };
    let (a, b) = ("coreaudio:a".to_string(), "coreaudio:b".to_string());
    let mut app = three();
    app.bench.recording.quick_listen = true;
    listen(&mut app);
    let other = app.add_station_on(Some(b.clone()));
    let at = app.add_bench(other).unwrap();
    app.show_bench(at);
    app.bench.recording.quick_listen = true;
    listen(&mut app);
    app.show_bench(0);
    assert_eq!(captions(&mut app), [NORMAL, NORMAL]);

    // Station 2's switch, its bench not on show.
    app.usb_whine_on = vec![b.clone()];
    assert_eq!(captions(&mut app), [NORMAL, WITHOUT]);
    app.usb_whine_on = vec![a.clone()];
    assert_eq!(captions(&mut app), [WITHOUT, NORMAL]);
    assert!(app.bench.take.usb_whine.is_off(), "the take as it was");
    app.usb_whine_on = Vec::new();
    assert_eq!(captions(&mut app), [NORMAL, NORMAL], "switched back");

    // Stopped, the next Listen would read with it: nothing to say.
    app.usb_whine_on = vec![a];
    app.stop();
    assert_eq!(captions(&mut app), [NORMAL, NORMAL], "stopped");
    app.new_session();
    listen(&mut app);
    assert_eq!(app.take_manifest().usb_whine, Some(UsbWhine::V2));
    assert_eq!(captions(&mut app), [NORMAL, NORMAL], "the next Listen");
    app.usb_whine_on = Vec::new();
    assert_eq!(captions(&mut app), [WITH, NORMAL]);
    assert_eq!(app.take_manifest().usb_whine, Some(UsbWhine::V2));

    app.stop();
    app.with_bench(at, |a| a.stop());
    crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(false));
    let _ = std::fs::remove_dir_all(&base);
}

/// A station with no microphone says how its clock gets timed, not that
/// none is kept.
#[test]
fn a_card_with_no_microphone_says_how_its_clock_is_timed() {
    let ctx = themed();
    let mut app = three();
    app.add_station();
    app.stations[1].mic = None;
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    assert_eq!(
        placed(&out, NO_MIC_CLOCK).len(),
        1,
        "{}",
        painted_text(&out)
    );
    assert_eq!(placed(&out, NO_CLOCK).len(), 1, "Station 1's");
}

/// Keep on the card of a station listening on a tab not on show keeps
/// that station's microphone's clock. Run in a child process with its
/// own config folder, so no real clock store is touched.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn keep_on_a_card_keeps_that_stations_clock() {
    const MARKER: &str = "TIMEGRAPHER_CARD_KEEP_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        let root = std::env::temp_dir().join(format!("tg-card-keep-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &format!(
                    "{}::keep_on_a_card_keeps_that_stations_clock",
                    module_path!().split_once("::").unwrap().1
                ),
                "--nocapture",
            ])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        return;
    }
    let base = std::env::temp_dir().join(format!("otg-card-keep-{}", std::process::id()));
    let ctx = themed();
    let mut app = three();
    app.kept_clocks = Ok(clockstore::ClockStore::default());
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, |a| {
        a.reset_session(48_000, "card keep".into());
        a.bench.session.listen();
        let (capture, _tx) = quiet_input(&base);
        a.bench.recording.capture = Some(capture);
        a.bench.recording.clock_track = Some(ClockTrack {
            device: "B Mic".into(),
            id: Some("coreaudio:b".into()),
            port: None,
            shown: "B Mic".into(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: CLOCK_MEASURE_S,
            fit: Some(timegrapher_core::clock::ClockFit::fixed(20.0, 1200.0)),
        });
    });
    assert_eq!(app.shown_at, 0);
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let keep = placed(&out, "Keep");
    assert_eq!(keep.len(), 1, "{}", painted_text(&out));
    click(&mut app, &ctx, keep[0].center(), (2560.0, 1440.0));
    let kept = app.station_kept(1).expect("readable");
    assert_eq!(kept.map(|c| c.ppm), Some(20.0), "{:?}", app.message);
    let _ = std::fs::remove_dir_all(base);
}

/// A fault met while listening shows its own cause on the card: the
/// computer fell behind, not that the input can't open (Hugh 197 on
/// #3246); the whole words stay in the hover.
#[test]
fn a_listening_fault_shows_its_own_cause() {
    let ctx = themed();
    let mut app = three();
    let fault = format!(
        "Input stopped. {}",
        capture::explain_error("A buffer underrun or overrun occurred.")
    );
    app.bench.recording.input_fault = Some(fault.clone());
    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
    let text = painted_text(&out);
    assert_eq!(
        placed(&out, "The computer fell behind reading this input.").len(),
        1,
        "{text}"
    );
    assert!(!text.contains("Can't open"), "{text}");
    assert!(!text.contains(&fault), "{text}");
}

/// On the card's header, tinted in the station's colour, the icon is in
/// the text colour, so it never fades into the tint; with no stand it is
/// the cradle (Hugh 205 on #3225).
#[test]
fn a_card_header_paints_its_icon_in_the_text_colour() {
    let ctx = themed();
    let mut text = None;
    let _ = themed().run(Default::default(), |ctx| {
        egui::Area::new(egui::Id::new("palette")).show(ctx, |ui| {
            text = Some(theme::pal(ui).text);
        });
    });
    let text = text.unwrap();
    let mut app = three();
    app.stations[0].colour = Some(crate::settings::Tape::Violet);
    assert_eq!(app.station_icon(0), theme::Icon::Cradle);
    let size = (2560.0, 1440.0);
    let mut out = None;
    // Seconds on, so the sheet has faded in and draws its own colours.
    for t in 0..3 {
        let input = egui::RawInput {
            time: Some(f64::from(t)),
            ..sized(size.0, size.1, vec![])
        };
        out = Some(ctx.run(input, |ctx| app.settings_window(ctx)));
    }
    let out = out.unwrap();
    let s = placed(&out, "Not listening")[0];
    let icon = egui::Rect::from_min_max(
        egui::pos2(s.left() - 12.0 - HEAD_ICON - 4.0, s.top() - 40.0),
        egui::pos2(s.left() - 4.0, s.bottom() + 10.0),
    );
    let drawn = inks(&out, icon);
    assert!(
        !drawn.is_empty() && drawn.iter().all(|&c| c == text),
        "{drawn:?}"
    );
}

/// The Settings sheet's outer rect, the last frame drawn.
fn sheet_rect(ctx: &egui::Context) -> egui::Rect {
    ctx.memory(|m| m.area_rect(egui::Id::new("settings")))
        .expect("the Settings sheet is drawn")
}

/// The sheet is the same size on every tab (#3335): one station, three,
/// a paired stand, and an Input Level whose value is long ("7/16 (+10.4
/// dB)", as ALSA words it), at 2560, 1000 and 800 wide. That value stays
/// inside the sheet's room: it pushed its card, and the sheet, wider.
#[test]
fn the_sheet_is_the_same_size_on_every_tab() {
    use crate::app::stand_row::tests::sim_stand;
    const LONG: &str = "7/16 (+10.4 dB)";
    for (n, stand) in [(1, false), (3, false), (3, true)] {
        let ctx = themed();
        let mut app = three();
        for _ in 1..n {
            app.add_station();
        }
        if stand {
            app.stations[0].stand = Some(sim_stand(1));
        }
        level_read(&mut app.bench.recording.meter, "coreaudio:a", 44.0);
        app.bench.recording.meter.gain_state.as_mut().unwrap().text = LONG.into();
        for (w, h) in [(2560.0, 1383.0), (1000.0, 700.0), (800.0, 600.0)] {
            let mut sheets = Vec::new();
            for tab in [Tab::General, Tab::Stations, Tab::Calibres, Tab::TestPlans] {
                app.settings_tab = Some(tab);
                let out = settled(&mut app, &ctx, w, h);
                let sheet = sheet_rect(&ctx);
                sheets.push((tab, sheet));
                if tab == Tab::Stations {
                    let room = sheet.shrink(20.0);
                    let value = placed(&out, LONG);
                    assert!(
                        value.len() == 1 && room.contains_rect(value[0]),
                        "{n} stations, stand {stand}, {w} wide: {value:?} out of {room:?}"
                    );
                }
            }
            assert!(
                sheets.iter().all(|(_, r)| *r == sheets[0].1),
                "{n} stations, stand {stand}, {w} wide: {sheets:?}"
            );
        }
    }
}

/// Input Level's slider is one length for every value that fits after it
/// (Vernon 383 on #3343): where its value is painted, so where the slider
/// ends, is the same for 9%, 10% and 100%. Only a longer value, such as
/// "7/16 (+10.4 dB)", shortens it.
#[test]
fn the_level_slider_ends_in_one_place_for_short_values() {
    let ctx = themed();
    let mut app = three();
    let mut lefts = Vec::new();
    for pct in [9.0, 10.0, 100.0] {
        level_read(&mut app.bench.recording.meter, "coreaudio:a", pct);
        let out = settled(&mut app, &ctx, 2560.0, 1383.0);
        let at = placed(&out, &format!("{pct:.0}%"));
        assert_eq!(at.len(), 1, "{pct}%: {}", painted_text(&out));
        lefts.push(at[0].left());
    }
    assert!(
        lefts.iter().all(|x| (x - lefts[0]).abs() < 0.01),
        "{lefts:?}"
    );
    app.bench.recording.meter.gain_state.as_mut().unwrap().text = "7/16 (+10.4 dB)".into();
    let out = settled(&mut app, &ctx, 2560.0, 1383.0);
    let long = placed(&out, "7/16 (+10.4 dB)")[0];
    assert!(long.left() < lefts[0], "{long:?} {lefts:?}");
}

/// The tab bar and its names keep still whichever tab is picked
/// (#3349): the picked name is bold, and its tab was sized for the
/// plain one, so picking Stations widened the bar by 2 px.
#[test]
fn the_tab_names_keep_still_as_the_pick_moves() {
    let ctx = themed();
    let mut app = three();
    let names = ["General", "Stations", "Calibres", "Test Plans"];
    let mut seen = Vec::new();
    for tab in [Tab::General, Tab::Stations, Tab::Calibres, Tab::TestPlans] {
        app.settings_tab = Some(tab);
        let out = settled(&mut app, &ctx, 1920.0, 1080.0);
        let lefts: Vec<f32> = (names.iter())
            .map(|n| {
                placed(&out, n)
                    .iter()
                    .map(|r| r.left())
                    .fold(f32::INFINITY, f32::min)
            })
            .collect();
        seen.push((tab, lefts));
    }
    assert!(seen.iter().all(|(_, l)| *l == seen[0].1), "{seen:?}");
}

/// Two USB microphones alike, each on a port of its own, named by
/// the order they were plugged in, as Linux does (#4116).
mod alike {
    use super::*;
    use crate::app::recording::inputs::{self, PLUGGED_IN, PORTS};

    /// The microphones plugged in, in `ports`' order.
    fn plugged(ports: &[u32]) -> Vec<InputDevice> {
        let id = |n: usize| format!("alsa:hw:CARD={n},DEV=0");
        PORTS.set((ports.iter().enumerate().map(|(n, p)| (id(n), port(*p)))).collect());
        let a = three().devices[0].clone();
        let mic = |n: usize| InputDevice {
            id: id(n),
            name: "USB PnP Sound Device".into(),
            ..a.clone()
        };
        (0..ports.len()).map(mic).collect()
    }

    fn port(p: u32) -> String {
        format!("alsa:usb:1-2.{p},DEV=0")
    }

    fn kept(app: &TimegrapherApp) -> Vec<Option<String>> {
        app.stations_kept().into_iter().map(|s| s.mic).collect()
    }

    /// The ports the stations' microphones are in.
    fn on(app: &TimegrapherApp) -> Vec<String> {
        let mic = |i| crate::app::recording::inputs::kept_id(app.station_mic(i).unwrap());
        (0..app.stations.len()).map(mic).collect()
    }

    /// Two stations, on ports 1 and 2.
    fn two() -> TimegrapherApp {
        let mut app = three();
        app.bench.recording.device = None;
        app.inputs_listed(plugged(&[1, 2]));
        app.add_station();
        app.station_tabs_settled();
        assert_eq!(on(&app), [port(1), port(2)]);
        app
    }

    /// The app closed and opened again with `ports` plugged in.
    fn again(app: &mut TimegrapherApp, ports: &[u32]) -> TimegrapherApp {
        let kept = app.settings();
        let mut back = three();
        back.apply_settings(kept);
        back.station_tabs_settled();
        back.inputs_listed(plugged(ports));
        back
    }

    /// Unplugged before the app closes, listed again or not, both or one:
    /// each station keeps its port, and has its own microphone back,
    /// whichever got which name.
    #[test]
    fn microphones_unplugged_before_quitting_come_back_to_their_stations() {
        let both = [Some(port(1)), Some(port(2))];
        for left in [&[][..], &[1], &[2]] {
            for listed in [false, true] {
                let mut app = two();
                let devices = plugged(left);
                if listed {
                    app.inputs_listed(devices);
                }
                assert_eq!(kept(&app), both, "{left:?} left, listed {listed}");
                let back = again(&mut app, &[2, 1]);
                assert_eq!(on(&back), [port(1), port(2)], "{left:?} left");
                assert_eq!(kept(&back), both);
            }
        }
    }

    /// An unsaved take is its own station's at the next start, before the
    /// inputs are listed and after, whichever has its card's name now. One
    /// that names no port, from before v1.3, is no station's (#4165).
    #[test]
    fn an_unsaved_take_is_found_by_the_port_it_was_heard_in() {
        let base = std::env::temp_dir().join(format!("tg-kept-port-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let name = |n: u32| Some(format!("alsa:hw:CARD={n},DEV=0"));
        for (watch, card, usb) in [
            ("a", 0, Some(port(1))),
            ("b", 1, Some(port(2))),
            ("c", 1, None),
        ] {
            let info = timegrapher_core::recorder::SessionInfo {
                watch: watch.into(),
                position: String::new(),
                lift_deg: 52.0,
                bph: None,
                device: "USB PnP Sound Device".into(),
                sample_rate: 48_000,
                bits: 16,
                software: String::new(),
                calibre: String::new(),
                escapement: None,
            };
            let mut r = Recorder::start(&base, info).unwrap();
            r.on_endpoint(name(card), true).unwrap();
            r.on_usb_port(usb).unwrap();
            std::fs::write(r.dir().join("audio-001.wav"), "").unwrap();
        }
        let kept = crate::app::unsaved::kept_sounds(&base);
        let kept_as = two().settings();
        let mut app = three();
        app.apply_settings(kept_as);
        app.station_tabs_settled();
        PORTS.set(Vec::new());
        let found = |app: &TimegrapherApp| -> Vec<String> {
            kept.iter().map(|k| app.kept_lead(k)).collect()
        };
        let own = [
            "This take was recorded on Station 1. ",
            "This take was recorded on Station 2. ",
            "",
        ];
        assert_eq!(found(&app), own, "before the inputs are listed");
        for ports in [&[1, 2][..], &[2, 1], &[2]] {
            app.inputs_listed(plugged(ports));
            assert_eq!(found(&app), own, "{ports:?}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The names swapped while the app is open: each station follows its
    /// own microphone. One still unplugged is not taken for the twin that
    /// has its name.
    #[test]
    fn a_station_follows_its_microphone_not_its_name() {
        let mut app = two();
        app.inputs_listed(plugged(&[2, 1]));
        assert_eq!(on(&app), [port(1), port(2)]);
        // Station 2's alone, under the name Station 1's had last.
        let mut app = two();
        app.inputs_listed(plugged(&[2]));
        assert_eq!(app.station_mic(1), Some("alsa:hw:CARD=0,DEV=0"));
        assert_eq!(app.station_mic(0), Some(port(1).as_str()), "not connected");
        assert_eq!(kept(&app), [Some(port(1)), Some(port(2))]);
        app.inputs_listed(plugged(&[2, 1]));
        assert_eq!(on(&app), [port(1), port(2)]);
    }

    /// A microphone plugged in, or unplugged, and listed on one station's
    /// tab reads so on every tab, in the card's menu as drawn: the inputs
    /// are one list, whichever tab listed them (#4422). A tab that never
    /// listed them says so too.
    #[test]
    fn a_microphone_reads_connected_or_not_whichever_tab_listed_it() {
        let ctx = themed();
        for tab_listed in [true, false] {
            let mut app = two();
            app.inputs_listed(plugged(&[1]));
            app.show_station(1);
            if tab_listed {
                app.inputs_listed(plugged(&[1]));
            } else {
                app.bench.recording.devices_listed = false;
            }
            app.show_station(0);
            for (ports, gone) in [(&[1, 2][..], false), (&[1], true), (&[1, 2], false)] {
                PLUGGED_IN.set(plugged(ports));
                app.rescan();
                for tab in [1, 0] {
                    app.show_station(tab);
                    let out = settled(&mut app, &ctx, 2560.0, 1440.0);
                    let drawn = (out.shapes.iter()).any(|c| match &c.shape {
                        egui::Shape::Text(t) => t.galley.text().contains("(not connected)"),
                        _ => false,
                    });
                    let at = format!("{ports:?} on Station {}'s tab", tab + 1);
                    assert_eq!(drawn, gone, "{at}: {}", app.mic_label(1));
                    let menu = app.input_choices().len();
                    assert_eq!(menu, ports.len(), "{at}");
                }
            }
        }
    }

    /// While another stands in for a station's own, neither is taken for
    /// a third that has its name, and its own comes back from its port.
    #[test]
    fn the_one_standing_in_is_followed_too() {
        let mut app = three();
        app.inputs_listed(plugged(&[2, 1]));
        app.bench.recording.device = Some("alsa:hw:CARD=1,DEV=0".into());
        for (ports, listens) in [(&[2][..], 2), (&[2, 3], 2), (&[3, 2], 2), (&[3, 2, 1], 1)] {
            app.inputs_listed(plugged(ports));
            assert_eq!(on(&app), [port(listens)], "{ports:?}");
            assert_eq!(kept(&app), [Some(port(1))], "{ports:?}");
        }
    }

    /// Plugged in the other way round and not listed since: Listen, Resume
    /// (and so Restart), a pick made while one opens and a card each open
    /// the microphone in the station's own port, and know its new name. The
    /// inputs aren't listed again for nothing (Walter 299 on #4129).
    #[test]
    fn whatever_opens_a_microphone_opens_the_stations_own() {
        let listen = |app: &mut TimegrapherApp| app.start_microphone();
        let resume = |app: &mut TimegrapherApp| app.resume_microphone();
        let pick = |app: &mut TimegrapherApp| {
            let _opening = app.resume_opening();
            app.open_the_pick();
        };
        // Both stations' cards, the second's last.
        let cards = |app: &mut TimegrapherApp| app.follow_scopes(&themed());
        type Way<'a> = (&'a dyn Fn(&mut TimegrapherApp), u32);
        let ways: [Way; 4] = [(&listen, 1), (&resume, 1), (&pick, 1), (&cards, 2)];
        for (open, own) in ways {
            let start = || {
                let mut app = two();
                app.scopes.opener = |m| inputs::open_away(Some(m.into()), None);
                app
            };
            let mut app = start();
            PLUGGED_IN.set(plugged(&[2, 1]));
            open(&mut app);
            assert_eq!(on(&app), [port(1), port(2)]);
            assert_eq!(inputs::ASKED.take(), Some(port(own)));
            for ports in [&[1, 2][..], &[]] {
                let mut app = start();
                let _ = plugged(ports);
                PLUGGED_IN.set(Vec::new());
                open(&mut app);
                assert_eq!(app.devices.len(), 2, "not listed again");
            }
        }
    }

    /// Station 1's kept by its port, Station 2's by a name, which the card
    /// in Station 1's port has now: the first keeps its port, and the
    /// second says it may be the wrong one (Felix 92 on #4129).
    #[test]
    fn a_name_in_doubt_costs_no_other_station_its_port() {
        let name = Some("alsa:hw:CARD=1,DEV=0".to_string());
        let mut settings = two().settings();
        settings.stations[1].mic.clone_from(&name);
        let mut app = three();
        app.apply_settings(settings);
        app.station_tabs_settled();
        app.inputs_listed(plugged(&[2, 1]));
        assert_eq!(on(&app)[0], port(1));
        assert_eq!(kept(&app), [Some(port(1)), name]);
        assert!(!app.mic_unsure(0) && app.mic_unsure(1));
        // Picked by hand, the first's changes nothing for the second.
        app.mic_sure(0);
        assert!(app.mic_unsure(1));
        // Nor is anything listed again for a name in doubt.
        PLUGGED_IN.set(Vec::new());
        app.start_microphone();
        assert_eq!(inputs::ASKED.take(), Some(port(1)));
        assert_eq!(app.mic_to_open(1), Some("alsa:hw:CARD=1,DEV=0".into()));
        assert_eq!(app.devices.len(), 2);
    }

    /// With one plugged in alone, a name in doubt is the other station's by
    /// its port, and still in doubt.
    #[test]
    fn a_name_another_station_has_by_its_port_is_in_doubt() {
        let mut settings = two().settings();
        settings.stations[1].mic = Some("alsa:hw:CARD=0,DEV=0".into());
        let mut app = three();
        app.apply_settings(settings);
        app.station_tabs_settled();
        app.inputs_listed(plugged(&[1]));
        assert_eq!(app.station_mic(0), app.station_mic(1));
        assert!(!app.mic_unsure(0) && app.mic_unsure(1));
    }

    /// A take that records keeps its microphone, though a listing for
    /// another station's leaves it out (Vernon 419 on #4129).
    #[test]
    fn a_listing_never_changes_a_takes_microphone() {
        let mut app = two();
        let base = std::env::temp_dir().join(format!("otg-alike-take-{}", std::process::id()));
        let _tx = crate::app::tests::queued_capture(&mut app, &base);
        let mut devices = plugged(&[3, 4, 2]);
        devices.remove(0);
        app.inputs_listed(devices);
        assert_eq!(app.station_mic(0), Some("alsa:hw:CARD=0,DEV=0"));
        assert_eq!(app.bench.recording.away(), None);
        let _ = std::fs::remove_dir_all(base);
    }

    /// The card last seen in each port is kept for v1.2, which finds a
    /// microphone by it, though unplugged at Quit or since before the
    /// start (#4017).
    #[test]
    fn the_card_last_seen_in_a_port_is_kept() {
        let mut app = two();
        let cards = app.settings().mic_cards;
        assert_eq!(cards[&port(1)], "alsa:hw:CARD=0,DEV=0");
        assert_eq!(cards[&port(2)], "alsa:hw:CARD=1,DEV=0");
        app.inputs_listed(plugged(&[]));
        assert_eq!(app.settings().mic_cards, cards);
        assert_eq!(again(&mut app, &[]).settings().mic_cards, cards);
    }

    /// A card listed by its name and then by its number, as ALSA does, is
    /// kept for v1.2 by its name (Felix 97 on #4283).
    #[test]
    fn the_card_kept_for_a_port_is_its_name_not_its_number() {
        let mut app = two();
        let mut devices = plugged(&[1]);
        let id = "alsa:hw:CARD=0,DEV=0";
        let name = "alsa:hw:CARD=Device,DEV=0";
        PORTS.set(vec![(name.into(), port(1)), (id.into(), port(1))]);
        devices.insert(0, devices[0].clone());
        devices[0].id = name.into();
        app.inputs_listed(devices);
        assert_eq!(app.settings().mic_cards[&port(1)], name);
    }

    /// A paused take's microphone is still its own under another name, so
    /// Resume doesn't refuse it as another.
    #[test]
    fn a_paused_takes_microphone_is_known_by_its_new_name() {
        let mut app = two();
        app.bench.recording.clock_track = Some(ClockTrack {
            device: String::new(),
            id: app.bench.recording.device.clone(),
            port: None,
            shown: String::new(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: 0.0,
            fit: None,
        });
        app.inputs_listed(plugged(&[2, 1]));
        let heard = app.bench.recording.clock_track.as_ref().unwrap();
        assert_eq!(heard.id.as_deref(), Some("alsa:hw:CARD=1,DEV=0"));
        assert_eq!(heard.id, app.bench.recording.device);
    }

    /// Two alike swap names after Stop, and the other is picked: the card
    /// goes by the pick, not by the one last listened to, whose old name
    /// the pick has now (#4174).
    #[test]
    fn a_pick_after_two_swap_names_is_not_the_one_last_listened_to() {
        let mut app = two();
        let rec = &mut app.bench.recording;
        rec.timed_as = rec.device.clone();
        rec.clock_track = Some(ClockTrack {
            device: "USB PnP Sound Device".into(),
            id: rec.device.clone(),
            port: Some(port(1)),
            shown: String::new(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: 0.0,
            fit: None,
        });
        app.inputs_listed(plugged(&[2, 1]));
        let on_card = |app: &TimegrapherApp| app.station_input(0).unwrap().id;
        let id = |n: usize| Some(format!("alsa:hw:CARD={n},DEV=0"));
        assert_eq!(on_card(&app), id(1), "its own, by its new name");
        app.bench.recording.device = id(0);
        assert_eq!(on_card(&app), id(0));
    }

    /// The one microphone moved to another port is still the station's:
    /// there is no other it could be.
    #[test]
    fn the_only_microphone_moved_to_another_port_is_followed() {
        let mut app = three();
        app.bench.recording.device = None;
        app.inputs_listed(plugged(&[1]));
        app.inputs_listed(plugged(&[3]));
        assert_eq!(app.bench.recording.away(), None);
        assert_eq!(kept(&app), [Some(port(3))]);
    }

    /// Where the app can't tell, its card says so, until one is picked by
    /// hand: a microphone standing in for a station's own, and one kept by
    /// a name alone.
    #[test]
    fn a_card_says_when_its_microphone_may_be_the_wrong_one() {
        let size = (1600.0, 1000.0);
        let shows = |app: &mut TimegrapherApp, words: &str| {
            let out = settled(app, &themed(), size.0, size.1);
            painted_text(&out).contains(words)
        };
        let pick = |app: &mut TimegrapherApp| {
            let ctx = themed();
            let named = app.mic_label(0);
            let out = settled(app, &ctx, size.0, size.1);
            click(app, &ctx, placed(&out, &named)[0].center(), size);
            let out = settled(app, &ctx, size.0, size.1);
            click(
                app,
                &ctx,
                placed(&out, &named).last().unwrap().center(),
                size,
            );
        };
        let mut app = two();
        assert!(!shows(&mut app, "stands in") && !shows(&mut app, "wrong microphone"));
        // Both moved to ports of a hub: Station 1 listens on one of them.
        let mut back = again(&mut app, &[3, 4]);
        assert!(shows(&mut back, "stands in"));
        pick(&mut back);
        assert!(!shows(&mut back, "stands in"));

        let mut kept = two().settings();
        kept.device = Some("alsa:hw:CARD=0,DEV=0".into());
        kept.stations.clear();
        let mut back = three();
        back.devices.clear();
        back.bench.recording.devices_listed = false;
        back.apply_settings(kept);
        PLUGGED_IN.set(plugged(&[1, 2]));
        // Said as the page opens, no menu opened first.
        back.follow_scopes(&themed());
        assert!(shows(&mut back, "wrong microphone"));
        let read = Some("alsa:hw:CARD=0,DEV=0".to_string());
        assert_eq!(back.stations_kept()[0].mic, read, "kept as read");
        pick(&mut back);
        assert!(!shows(&mut back, "wrong microphone"));
        assert_eq!(back.stations_kept()[0].mic, Some(port(1)));
    }

    /// Each station's Reduce USB Whine, as its card shows it, and the
    /// first's Automatic Gain.
    fn switches(app: &TimegrapherApp) -> (Vec<bool>, bool) {
        let whine = |i| app.whine_on(&app.card_whine_key(i).unwrap());
        let whine = (0..app.stations.len()).map(whine).collect();
        (whine, app.agc_wanted())
    }

    /// Reduce USB Whine turned on before the inputs are listed is still on
    /// once Listen has listed them, reads the take, and is kept by the
    /// USB port (#4144).
    #[test]
    fn a_switch_turned_on_before_the_first_listen_stays_on() {
        use timegrapher_core::whine::UsbWhine;
        let mut back = three();
        back.devices.clear();
        back.bench.recording.devices_listed = false;
        PLUGGED_IN.set(plugged(&[1, 2]));
        back.apply_settings(two().settings());
        let ctx = themed();
        let size = (2560.0, 1440.0);
        let out = settled(&mut back, &ctx, size.0, size.1);
        let name = placed(&out, "Reduce USB Whine")[0];
        let right = placed(&out, "–")[0].right();
        let at = egui::pos2(right - 14.0, name.bottom());
        click(&mut back, &ctx, at, size);
        assert_eq!(switches(&back).0, [true, false]);
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(true));
        back.bench.recording.quick_listen = true;
        back.start_microphone();
        let dir = std::env::temp_dir().join(format!("otg-whine-port-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut capture, _tx) = quiet_input(&dir);
        capture.device_id = Some("alsa:hw:CARD=0,DEV=0".into());
        back.opened_with(capture);
        back.poll();
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(false));
        assert!(back.running(), "{:?}", back.message);
        assert_eq!(switches(&back).0, [true, false]);
        assert_eq!(back.bench.take.usb_whine, UsbWhine::V2);
        assert_eq!(back.settings().usb_whine_on, [port(1)]);
        // Off again, whatever it is kept under.
        click(&mut back, &ctx, at, size);
        assert!(back.settings().usb_whine_on.is_empty());
        back.usb_whine_on = vec!["alsa:hw:CARD=0,DEV=0".into()];
        assert_eq!(switches(&back).0, [true, false]);
        click(&mut back, &ctx, at, size);
        assert_eq!(switches(&back).0, [false, false], "kept by its name");
        back.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The names swapped, while the app is open or closed, and a switch
    /// kept by a card's name, as v1.2 keeps it: each stays with its
    /// microphone (#4144).
    #[test]
    fn the_switches_stay_with_the_microphone_when_the_names_swap() {
        let first = "alsa:hw:CARD=0,DEV=0".to_string();
        for on in [port(1), first] {
            let mut app = two();
            app.usb_whine_on = vec![on.clone()];
            app.agc_on = vec![on];
            let own = (vec![true, false], true);
            assert_eq!(switches(&app), own);
            app.inputs_listed(plugged(&[1, 2]));
            for ports in [&[2, 1][..], &[2], &[], &[1, 2]] {
                app.inputs_listed(plugged(ports));
                assert_eq!(switches(&app), own, "{ports:?}");
            }
            assert_eq!(app.settings().usb_whine_on, [port(1)]);
            assert_eq!(app.settings().agc_on, [port(1)]);
            assert_eq!(switches(&again(&mut app, &[2, 1])), own);
        }
        // The second station's, whose bench isn't on show.
        let mut app = two();
        app.usb_whine_on = vec![port(2)];
        for ports in [&[1, 2][..], &[2, 1]] {
            app.inputs_listed(plugged(ports));
            assert_eq!(switches(&app).0, [false, true], "{ports:?}");
        }
    }

    /// A station that only knows its microphone's name goes with the name,
    /// and the switch stays with the microphone that is still in its port.
    #[test]
    fn a_switch_stays_in_its_port_when_a_station_goes_by_a_name() {
        let mut kept = two().settings();
        kept.device = Some("alsa:hw:CARD=0,DEV=0".into());
        kept.stations.clear();
        kept.usb_whine_on = vec![port(1)];
        let mut app = three();
        app.apply_settings(kept);
        for (ports, on) in [(&[1, 2][..], true), (&[2, 1], false)] {
            app.inputs_listed(plugged(ports));
            assert_eq!(switches(&app).0, [on], "{ports:?}");
            assert_eq!(app.usb_whine_on, [port(1)]);
        }
    }

    /// Station 1 kept by a name in doubt, and only Station 2's plugged in,
    /// given that name: it isn't counted as Station 1's, moved, and both
    /// ports keep their switches (Vernon 419 on #4183).
    #[test]
    fn a_microphone_in_doubt_hands_its_switches_to_no_other() {
        for on in [1, 2] {
            let mut kept = two().settings();
            kept.device = Some("alsa:hw:CARD=0,DEV=0".into());
            kept.stations[0].mic = kept.device.clone();
            kept.usb_whine_on = vec![port(on)];
            kept.agc_on = vec![port(on)];
            let mut app = three();
            app.apply_settings(kept);
            app.station_tabs_settled();
            app.inputs_listed(plugged(&[1, 2]));
            assert!(app.mic_unsure(0));
            assert_eq!(app.station_mic(1), Some("alsa:hw:CARD=1,DEV=0"));
            // What Station 1 heard, paused, stays the one in its port.
            app.bench.recording.clock_track = Some(ClockTrack {
                device: "USB PnP Sound Device".into(),
                id: app.bench.recording.device.clone(),
                port: Some(port(1)),
                shown: String::new(),
                tracker: timegrapher_core::clock::ClockTracker::new(48_000),
                next_s: 0.0,
                fit: None,
            });
            for ports in [&[2][..], &[1, 2], &[2, 1]] {
                app.inputs_listed(plugged(ports));
                assert_eq!(app.usb_whine_on, [port(on)], "{ports:?}");
                assert_eq!(app.agc_on, [port(on)], "{ports:?}");
                let heard = app.bench.recording.clock_track.as_ref().unwrap();
                assert_eq!(heard.port, Some(port(1)), "{ports:?}");
            }
        }
    }

    /// The only microphone, moved to another port, has its switches there,
    /// and not those of one that was in it before.
    #[test]
    fn the_switches_follow_a_microphone_to_another_port() {
        for on in [true, false] {
            let mut app = three();
            app.bench.recording.device = None;
            app.inputs_listed(plugged(&[1]));
            let was = if on { port(1) } else { port(3) };
            app.usb_whine_on = vec![was.clone(), port(5)];
            app.agc_on = vec![was];
            // The station keeps it beside its bench, as a paused take does.
            app.stations[0].mic = app.bench.recording.device.clone();
            assert!(app.stations[0].mic.is_some());
            app.inputs_listed(plugged(&[3]));
            assert_eq!(switches(&app), (vec![on], on));
            let kept = app.settings().usb_whine_on;
            assert_eq!(kept.contains(&port(3)), on);
            assert!(!kept.contains(&port(1)) && kept.contains(&port(5)));
        }
    }

    /// A clock kept for a card shows on the card of the station whose
    /// microphone is in that USB port, before the inputs are listed
    /// (#4141), by its id or by its name.
    #[test]
    fn a_kept_clock_shows_before_the_inputs_are_listed() {
        for id in [Some("alsa:hw:CARD=0,DEV=0".to_string()), None] {
            let app = two();
            let mut store = clockstore::ClockStore::default();
            store.set(clockstore::DeviceClock {
                device: "hw:CARD=0,DEV=0".into(),
                id,
                port: None,
                ppm: -12.5,
                ppm_sd: None,
                span_s: 1500.0,
                measured_utc: "2026-10-20T00:00:00Z".into(),
                source: "set".into(),
            });
            let mut back = three();
            back.devices.clear();
            back.bench.recording.devices_listed = false;
            back.apply_settings(app.settings());
            back.kept_clocks = Ok(store);
            assert_eq!(back.station_mic(0), Some(port(1).as_str()));
            let ppm = |i| back.station_kept(i).unwrap().map(|c| c.ppm);
            assert_eq!([ppm(0), ppm(1)], [Some(-12.5), None]);
        }
    }

    /// Resumed after the names swapped, the status bar names the card
    /// that listens now (#4160).
    #[test]
    fn a_resume_names_the_card_that_listens() {
        let dir = std::env::temp_dir().join(format!("otg-resume-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = two();
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(true));
        app.bench.recording.quick_listen = true;
        let mut said = Vec::new();
        for (n, ports) in [[1, 2], [2, 1]].iter().enumerate() {
            PLUGGED_IN.set(plugged(ports));
            match n {
                0 => app.start_microphone(),
                _ => app.resume_microphone(),
            }
            let (mut capture, _tx) = quiet_input(&dir.join(n.to_string()));
            capture.device_id = Some(format!("alsa:hw:CARD={n},DEV=0"));
            capture.label = "USB PnP Sound Device".into();
            app.opened_with(capture);
            assert!(app.running(), "{:?}", app.message);
            let label = app.mic_label(0);
            let heard = &app.bench.recording.source_label;
            assert!(heard.starts_with(&format!("{label} at ")), "{heard}");
            said.push(label);
            app.pause();
        }
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(false));
        assert_ne!(said[0], said[1]);
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Another make in the paused take's USB port, its card called the same:
    /// Resume refuses it and names both, and the station's card doesn't show
    /// it the first one's clock. The first one back, under another card
    /// name, resumes with its clock (#4500).
    #[test]
    fn a_resume_refuses_another_make_in_the_same_port() {
        let dir = std::env::temp_dir().join(format!("otg-resume-make-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (first, other) = ("USB PnP Sound Device", "USB Audio Device");
        let mut app = two();
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(true));
        app.bench.recording.quick_listen = true;
        let clock = clockstore::DeviceClock {
            device: first.into(),
            id: Some("alsa:hw:CARD=0,DEV=0".into()),
            port: Some(port(1)),
            ppm: 60.0,
            ppm_sd: None,
            span_s: 1500.0,
            measured_utc: "2026-12-26T00:00:00Z".into(),
            source: "measure".into(),
        };
        let mut store = clockstore::ClockStore::default();
        store.keep(clock.clone(), true);
        app.kept_clocks = Ok(store);
        let was = app.mic_label(0);
        for (n, card, name) in [(0, 0, first), (1, 0, other), (2, 1, first)] {
            let mut listed = plugged(if card == 0 { &[1, 2] } else { &[2, 1] });
            listed[card].name = name.into();
            PLUGGED_IN.set(listed);
            // Swapped, and Resume pressed at once: no menu lists them again.
            match n {
                0 => app.start_microphone(),
                _ => app.resume_microphone(),
            }
            let (mut capture, _tx) = quiet_input(&dir.join(n.to_string()));
            capture.device_id = Some(format!("alsa:hw:CARD={card},DEV=0"));
            capture.label = name.into();
            app.opened_with(capture);
            assert_eq!(app.running(), name == first, "{n}: {:?}", app.message);
            let shown = app.station_kept(0).unwrap().map(|c| c.ppm);
            assert_eq!(shown, (name == first).then_some(60.0), "{n}");
            if name == first {
                app.put_input_clock(Some(clock.clone()));
                app.pause();
            } else {
                let why = &app.message.as_ref().unwrap().0;
                let said = format!("listening to {was}, ");
                let with = format!("can't carry on with {}. ", app.mic_label(0));
                assert!(why.contains(&said) && why.contains(&with), "{why}");
                assert!(with.contains(other), "{with}");
            }
        }
        // The first one's card gone, and it back in its port as another.
        app.inputs_listed(plugged(&[1, 2]));
        let id = Some("alsa:hw:CARD=3,DEV=0".to_string());
        PLUGGED_IN.set(plugged(&[4, 2, 3, 1]).split_off(1));
        PORTS.with_borrow_mut(|p| drop(p.remove(0)));
        app.resume_microphone();
        let (mut capture, _tx) = quiet_input(&dir.join("back"));
        capture.device_id.clone_from(&id);
        capture.label = first.into();
        app.opened_with(capture);
        assert!(app.running(), "{:?}", app.message);
        assert_eq!(app.bench.recording.device, id);
        assert_eq!(app.station_kept(0).unwrap().map(|c| c.ppm), Some(60.0));
        crate::app::recording::opening::HOLD_OPEN.with(|h| h.set(false));
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Each card shows the clock timed in its microphone's USB port, with
    /// the names swapped, while the app is open or closed, before the
    /// inputs are listed or after, and unplugged; the list names each by
    /// what its card is called now (#4164). Two alike with a clock kept
    /// before there were ports: neither, and each card says why.
    #[test]
    fn a_kept_clock_goes_with_its_port() {
        let clock = |id: usize, p: Option<u32>, ppm: f64| clockstore::DeviceClock {
            device: "USB PnP Sound Device".into(),
            id: Some(format!("alsa:hw:CARD={id},DEV=0")),
            port: p.map(port),
            ppm,
            ppm_sd: None,
            span_s: 1500.0,
            measured_utc: "2026-12-25T00:00:00Z".into(),
            source: "measure".into(),
        };
        let shown =
            |app: &TimegrapherApp| [0, 1].map(|i| app.station_kept(i).map(|c| c.map(|c| c.ppm)));
        let mut store = clockstore::ClockStore::default();
        store.keep(clock(0, Some(1), -12.5), true);
        let mut app = two();
        app.kept_clocks = Ok(store.clone());
        for ports in [&[1, 2][..], &[2, 1], &[], &[1, 2]] {
            app.inputs_listed(plugged(ports));
            assert_eq!(shown(&app), [Ok(Some(-12.5)), Ok(None)], "{ports:?}");
        }
        // Each timed under the one name its card had then.
        store.keep(clock(0, Some(2), 3.0), true);
        app.kept_clocks = Ok(store.clone());
        app.inputs_listed(plugged(&[2, 1]));
        assert_eq!(shown(&app), [Ok(Some(-12.5)), Ok(Some(3.0))]);
        assert_eq!(app.kept_row_names(), [app.mic_label(0), app.mic_label(1)]);
        let kept = app.settings();
        let mut back = three();
        back.devices.clear();
        back.bench.recording.devices_listed = false;
        back.apply_settings(kept);
        back.kept_clocks = Ok(store);
        assert_eq!(shown(&back), [Ok(Some(-12.5)), Ok(Some(3.0))]);

        // One with no port isn't named as the input that has its own.
        let mut store = clockstore::ClockStore::default();
        store.keep(clock(1, Some(2), 3.0), true);
        store.set(clock(0, None, -12.5));
        app.kept_clocks = Ok(store);
        let by_id = "USB PnP Sound Device (alsa:hw:CARD=0,DEV=0)";
        assert_eq!(app.mic_label(1), app.kept_row_names()[0]);
        assert_eq!(app.kept_row_names()[1], by_id);

        let mut old = clockstore::ClockStore::default();
        old.set(clock(0, None, -12.5));
        app.kept_clocks = Ok(old);
        let why = "The clock kept for \"USB PnP Sound Device\" isn't used: more than one input \
                   has that name, and it doesn't say which one it was measured on.";
        assert_eq!(shown(&app), [Err(why.into()), Err(why.into())]);
    }

    /// A paused take's microphone moved to another port: its clock, timed
    /// on, is kept for the port it is in now.
    #[test]
    fn a_paused_takes_clock_is_kept_for_the_port_it_is_in() {
        let mut app = three();
        app.bench.recording.device = None;
        app.inputs_listed(plugged(&[1]));
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "USB PnP Sound Device".into(),
            id: app.bench.recording.device.clone(),
            port: Some(port(1)),
            shown: String::new(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: 0.0,
            fit: None,
        });
        for (ports, now) in [(&[][..], 1), (&[3], 3)] {
            app.inputs_listed(plugged(ports));
            let heard = app.bench.recording.clock_track.as_ref().unwrap();
            assert_eq!(heard.port, Some(port(now)), "{ports:?}");
        }
        // Resume's refusal names it as the menu does now (#4173).
        let mut app = two();
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "USB PnP Sound Device".into(),
            id: app.bench.recording.device.clone(),
            port: Some(port(1)),
            shown: app.mic_label(0),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: 0.0,
            fit: None,
        });
        for ports in [&[2, 1][..], &[], &[1, 2]] {
            let was = app.mic_label(0);
            app.inputs_listed(plugged(ports));
            let heard = app.bench.recording.clock_track.as_ref().unwrap();
            let want = match ports.is_empty() {
                true => was,
                false => app.mic_label(0),
            };
            assert_eq!(heard.shown, want, "{ports:?}");
        }
    }
}
