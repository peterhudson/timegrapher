//! Tab through the app's own window: where the keyboard goes.

use super::tests::{screen, themed};
use super::*;

/// The whole window, a frame at a time.
struct Keys {
    app: TimegrapherApp,
    ctx: egui::Context,
    size: Vec2,
}

impl Keys {
    fn new(app: TimegrapherApp) -> Self {
        Self::sized(app, screen().screen_rect.unwrap().size())
    }

    fn sized(app: TimegrapherApp, size: Vec2) -> Self {
        let ctx = themed();
        let mut keys = Self { app, ctx, size };
        for _ in 0..3 {
            keys.frame(vec![]);
        }
        keys
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            ..screen()
        };
        let mut frame = eframe::Frame::_new_kittest();
        self.ctx.run(input, |ctx| {
            eframe::App::update(&mut self.app, ctx, &mut frame)
        })
    }

    /// `key` pressed and let go, and the frame after it.
    fn press(&mut self, key: egui::Key) -> egui::FullOutput {
        self.press_with(key, egui::Modifiers::NONE)
    }

    /// Tab, or Shift+Tab to go `back`.
    fn tab(&mut self, back: bool) -> egui::FullOutput {
        let shift = egui::Modifiers {
            shift: back,
            ..Default::default()
        };
        self.press_with(egui::Key::Tab, shift)
    }

    fn press_with(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> egui::FullOutput {
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.frame(vec![])
    }

    /// The pointer pressed and let go at `at`, each in its own frame.
    fn click(&mut self, at: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }

    /// Where `words` are drawn, the lowest of them.
    fn at(&mut self, words: &str) -> egui::Pos2 {
        let out = self.frame(vec![]);
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == words => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("{words:?} isn't drawn"))
    }
}

/// A new custom calibre is named, and Tab goes on to Maker, Beat Rate and
/// Lift Angle: what is typed is each one's. The name just kept is in the
/// fields' ids, so the field Tab had gone to was no longer there (#4456).
#[test]
fn from_a_calibres_new_name_tab_goes_on_to_maker() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    (app.setup_sheet, app.setup_tried) = (false, true);
    app.open_settings(Tab::Calibres);
    let mut keys = Keys::new(app);
    let new = keys.at("New Custom Calibre…");
    keys.click(new);
    let given = keys.app.cal.user.custom[0].name.clone();
    let name = keys.at(&given);
    keys.click(name);
    for (typed, then) in [
        ("Bench ", egui::Key::Tab),
        ("La Joux", egui::Key::Tab),
        ("28800", egui::Key::Tab),
        ("50", egui::Key::Enter),
    ] {
        keys.frame(vec![egui::Event::Text(typed.into())]);
        keys.press(then);
    }
    let kept = &keys.app.cal.user.custom[0];
    assert!(kept.name.contains("Bench"), "{:?}", kept.name);
    let got = (kept.maker.as_deref(), kept.bph, kept.lift_angle_deg);
    assert_eq!(got, (Some("La Joux"), Some(28800), Some(50.0)));
}

/// The rings one frame drew, each cut where it is cut.
fn rings(out: &egui::FullOutput) -> Vec<egui::Rect> {
    let accent = theme::palette(false).accent;
    (out.shapes.iter())
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.stroke == egui::Stroke::new(1.5_f32, accent) => {
                Some(r.rect.intersect(s.clip_rect))
            }
            _ => None,
        })
        .collect()
}

/// A listening bench, light.
fn listening(name: &str) -> (Keys, PathBuf, impl Sized) {
    let dir = std::env::temp_dir().join(format!("otg-keyboard-{name}-{}", std::process::id()));
    let mut app = super::tests::synthetic(20.0, 0.0);
    (app.setup_sheet, app.setup_tried) = (false, true);
    app.bench.session.listen();
    let tx = super::tests::queued_capture(&mut app, &dir);
    let mut keys = Keys::new(app);
    keys.ctx.set_theme(egui::Theme::Light);
    keys.frame(vec![]);
    (keys, dir, tx)
}

/// Tab round a listening bench: whatever it goes to has the ring, Stop, the
/// gear and the "?" too, but for a field, which has its cursor. With the
/// mouse there is none (#4455).
#[test]
fn whatever_tab_goes_to_on_the_bench_has_the_ring() {
    let (mut keys, dir, _tx) = listening("bench");
    // Stop is an icon, under the Listen card's name.
    let card = keys.at("Listen");
    let mut on = Vec::new();
    for _ in 0..80 {
        let out = keys.press(egui::Key::Tab);
        let Some(id) = keys.ctx.memory(|m| m.focused()) else {
            continue;
        };
        let at = keys.ctx.read_response(id).unwrap().rect;
        let rings = rings(&out);
        if egui::TextEdit::load_state(&keys.ctx, id).is_some() {
            assert!(rings.is_empty(), "a field at {at:?}: {rings:?}");
            continue;
        }
        let [ring] = rings[..] else {
            panic!("{at:?} has {rings:?}");
        };
        let round = at.expand(2.5).intersect(keys.ctx.content_rect());
        assert!(round.expand(0.1).contains_rect(ring), "{at:?}: {ring:?}");
        // The pane tabs are cut by half a point, their ring is not.
        assert!(
            ring.expand(0.1).contains_rect(round),
            "whole: {at:?}: {ring:?}"
        );
        if on.is_empty() {
            // Not in a pane's picture, cut from the window's.
            keys.app.start_export(Pane::Strip, dir.join("Strip.png"));
            assert!(self::rings(&keys.frame(vec![])).is_empty());
            keys.app.bench.panes_view.export = None;
        }
        on.push(at);
    }
    let stop = |r: &egui::Rect| {
        r.size() == Vec2::splat(LISTEN_BUTTON) && (r.left() - card.x).abs() < LISTEN_BUTTON
    };
    assert!(on.iter().any(stop), "Stop: {on:?}");
    let small = on.iter().filter(|r| r.width() <= 26.0).count();
    assert!(small > 5, "the icons and the ?s: {on:?}");
    // A press anywhere else takes the keyboard, and the ring, away.
    keys.click(card);
    assert!(rings(&keys.frame(vec![])).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// A question's blue button, too: the ring is outside it, so its own
/// colour doesn't hide it, and never on a button behind (#4455).
#[test]
fn a_questions_blue_button_shows_the_ring_outside_it() {
    let (mut keys, dir, _tx) = listening("question");
    keys.press(egui::Key::Tab);
    keys.app.bench.take.remove_masks_asked = true;
    keys.frame(vec![]);
    let out = keys.frame(vec![]);
    assert!(rings(&out).is_empty(), "nothing behind it, nor as it opens");
    let blue = keys.at("Remove All Masks");
    let mut seen = false;
    for _ in 0..6 {
        let out = keys.press(egui::Key::Tab);
        let on = keys.ctx.memory(|m| m.focused()).unwrap();
        let at = keys.ctx.read_response(on).unwrap().rect;
        if at.contains(blue) {
            let ring = rings(&out)[0];
            assert!(ring.contains_rect(at.expand(2.4)), "{ring:?} on {at:?}");
            // Over the question, not under it.
            let accent = theme::palette(false).accent;
            let last = |is: &dyn Fn(&egui::Shape) -> bool| {
                out.shapes.iter().rposition(|s| is(&s.shape)).unwrap()
            };
            let words = last(
                &|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Remove All Masks"),
            );
            let ring = last(
                &|s| matches!(s, egui::Shape::Rect(r) if r.stroke == egui::Stroke::new(1.5_f32, accent)),
            );
            assert!(ring > words, "the ring is under the question");
            seen = true;
        }
    }
    assert!(seen, "Tab reaches it");
    let _ = std::fs::remove_dir_all(dir);
}

/// In a list scrolled part way the ring stays inside the list, and goes
/// when what it is on is scrolled out of it.
#[test]
fn the_ring_stays_inside_a_scrolled_list() {
    let ctx = themed();
    ctx.set_theme(egui::Theme::Light);
    let list = egui::Rect::from_min_size(egui::pos2(20.0, 100.0), Vec2::new(200.0, 100.0));
    let mut third = None;
    let mut frame = |down: f32| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
                    theme::scroll(egui::ScrollArea::vertical())
                        .vertical_scroll_offset(down)
                        .show(&mut ui, |ui| {
                            for i in 0..20 {
                                let (_, r) = ui.allocate_exact_size(
                                    Vec2::new(150.0, 30.0),
                                    egui::Sense::click(),
                                );
                                if i == 2 && third.is_none() {
                                    r.request_focus();
                                    third = Some(r.id);
                                }
                            }
                        });
                });
                theme::focus_ring(ctx);
            }));
        }
        rings(&out.unwrap())
    };
    assert_eq!(frame(0.0).len(), 1);
    let part = frame(85.0);
    assert!(
        part.len() == 1 && part[0].top() >= list.top() - 3.0,
        "{part:?}"
    );
    assert!(frame(300.0).iter().all(|r| !r.is_positive()));
}

/// What has the keyboard: where it is, and the part of it on show.
fn on(keys: &Keys) -> Option<(egui::Rect, egui::Rect)> {
    let r = keys.ctx.read_response(keys.ctx.memory(|m| m.focused())?)?;
    Some((r.rect, r.interact_rect))
}

/// Round every page of Settings, forward and back, in a large window and
/// the smallest, whatever Tab goes to comes into view, whole but for less
/// than a point of rounding, so Space never works on a control nobody sees
/// (#4484).
#[test]
fn settings_scrolls_to_whatever_tab_goes_to() {
    let pages = [Tab::General, Tab::Stations, Tab::Calibres, Tab::TestPlans];
    let sizes = [Vec2::new(1280.0, 820.0), Vec2::new(800.0, 600.0)];
    for (tab, size) in pages.iter().flat_map(|t| sizes.map(|s| (*t, s))) {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        (app.setup_sheet, app.setup_tried) = (false, true);
        app.open_settings(tab);
        let mut keys = Keys::sized(app, size);
        for back in [false, true] {
            for i in 0..60 {
                keys.tab(back);
                for _ in 0..2 {
                    keys.frame(vec![]);
                }
                if let Some((at, seen)) = on(&keys) {
                    let whole = seen.expand(1.0).contains_rect(at);
                    let press = format!("{tab:?}, {size:?}, press {i}, back {back}");
                    assert!(whole, "{press}: {seen:?} of {at:?}");
                }
            }
        }
    }
}

/// A click on a field cut by its list's edge leaves the list where it is,
/// under the pointer, though a key was used before it.
#[test]
fn a_click_on_a_cut_field_scrolls_nothing() {
    let ctx = themed();
    let list = egui::Rect::from_min_size(egui::pos2(20.0, 100.0), Vec2::new(200.0, 90.0));
    let mut typed = vec![String::new(); 20];
    let mut frame = |events: Vec<egui::Event>| {
        let mut top = 0.0;
        let _ = ctx.run(egui::RawInput { events, ..screen() }, |ctx| {
            theme::focus_in_view(ctx);
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
                theme::scroll(egui::ScrollArea::vertical()).show(&mut ui, |ui| {
                    for (i, t) in typed.iter_mut().enumerate() {
                        let size = Vec2::new(150.0, 30.0);
                        let r = ui.add_sized(size, egui::TextEdit::singleline(t));
                        if i == 0 {
                            top = r.rect.top();
                        }
                    }
                });
            });
        });
        top
    };
    let key = |pressed| egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let button = |pressed| egui::Event::PointerButton {
        pos: egui::pos2(60.0, 185.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let top = frame(vec![]);
    for events in [
        vec![key(true)],
        vec![key(false)],
        vec![egui::Event::PointerMoved(egui::pos2(60.0, 185.0))],
        vec![button(true)],
        vec![button(false)],
        vec![],
        vec![],
        vec![],
        // Nor does a key pressed in it, the keyboard staying there.
        vec![key(true)],
        vec![key(false)],
        vec![],
        vec![],
    ] {
        assert_eq!(frame(events), top);
    }
    let field = ctx.read_response(ctx.memory(|m| m.focused()).unwrap());
    let field = field.unwrap();
    assert_ne!(field.interact_rect, field.rect, "it is cut");
}

/// Tab to the Listen card's Listen or Stop.
fn to_listen(keys: &mut Keys) {
    let card = keys.at("Listen");
    for _ in 0..100 {
        keys.press(egui::Key::Tab);
        let at = on(keys).map_or(egui::Rect::NOTHING, |(at, _)| at);
        if at.size() == Vec2::splat(LISTEN_BUTTON) && (at.left() - card.x).abs() < LISTEN_BUTTON {
            return;
        }
    }
    panic!("Tab doesn't reach it");
}

/// Space on Listen starts a listen and leaves the keyboard on the button,
/// now Stop, for as long as the input takes to open and after, so Space
/// again stops it, and then starts another. Held down, it does so once
/// (#4485).
#[test]
fn space_starts_stops_and_starts_a_listen() {
    use super::recording::opening::HOLD_OPEN;
    let dir = std::env::temp_dir().join(format!("otg-keyboard-go-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    (app.setup_sheet, app.setup_tried) = (false, true);
    let root = dir.join("Timegrapher Data");
    drop(library::Library::create(&root).unwrap());
    app.use_library(Some(root));
    let mut keys = Keys::new(app);
    to_listen(&mut keys);
    let button = on(&keys).unwrap().0;
    HOLD_OPEN.with(|h| h.set(true));
    let space = |pressed| egui::Event::Key {
        key: egui::Key::Space,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    for _ in 0..40 {
        keys.frame(vec![space(true)]);
    }
    keys.frame(vec![space(false)]);
    assert!(keys.app.opening_input(), "{:?}", keys.app.message);
    assert_eq!(on(&keys).map(|o| o.0), Some(button), "as it opens");
    let (capture, _tx) = super::tests::quiet_input(&dir);
    keys.app.opened_with(capture);
    keys.frame(vec![]);
    assert!(keys.app.running(), "{:?}", keys.app.message);
    assert_eq!(on(&keys).map(|o| o.0), Some(button), "listening");
    keys.press(egui::Key::Space);
    assert!(!keys.app.running(), "Space stops it");
    // Out of use while the take is read, Space pressed again meanwhile,
    // and then back.
    let (_tx, rx) = std::sync::mpsc::channel();
    keys.app.bench.recording.batch = Some(Batch {
        rx,
        progress: Default::default(),
        cancel: Default::default(),
        duration_s: None,
        label: String::new(),
        started: Instant::now(),
        files: 1,
        first: String::new(),
        last: String::new(),
        stretches: Vec::new(),
        settles: Vec::new(),
        order_note: None,
    });
    for _ in 0..5 {
        keys.frame(vec![]);
    }
    keys.press(egui::Key::Space);
    assert_eq!(on(&keys), None);
    keys.app.bench.recording.batch = None;
    for _ in 0..40 {
        keys.frame(vec![]);
    }
    assert_eq!(on(&keys).map(|o| o.0), Some(button), "stopped");
    keys.press(egui::Key::Space);
    assert!(keys.app.opening_input(), "Space starts another");
    HOLD_OPEN.with(|h| h.set(false));
    keys.app.stop();
    let _ = std::fs::remove_dir_all(dir);
}

/// A button out of use for a moment has no ring, and has the keyboard again
/// after, though the key that pressed it is still held; not once another key
/// was pressed meanwhile (#4485).
#[test]
fn a_key_pressed_meanwhile_leaves_the_keyboard_off_the_button() {
    let ctx = themed();
    ctx.set_theme(egui::Theme::Light);
    let mut button = None;
    let mut frame = |in_use: bool, key: Option<egui::Key>| {
        let events = key.map(|key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let input = egui::RawInput {
            events: events.into_iter().collect(),
            ..screen()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = ui.add_enabled(in_use, egui::Button::new("Go"));
                if button.is_none() {
                    r.request_focus();
                    button = Some(r.id);
                }
            });
            theme::keep_focus(ctx);
            theme::focus_ring(ctx);
        });
        rings(&out).len()
    };
    let (space, a) = (Some(egui::Key::Space), Some(egui::Key::A));
    for (meanwhile, after) in [([space, space, None], 1), ([None, a, None], 0)] {
        frame(true, None);
        assert_eq!(frame(true, space), 1);
        for key in meanwhile {
            assert_eq!(frame(false, key), 0, "out of use");
        }
        frame(true, None);
        assert_eq!(frame(true, None), after, "{meanwhile:?}");
    }
}

/// Return ends a field, and the keyboard isn't given back to it.
#[test]
fn return_ends_a_field() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    (app.setup_sheet, app.setup_tried) = (false, true);
    app.open_settings(Tab::Calibres);
    let mut keys = Keys::new(app);
    let new = keys.at("New Custom Calibre…");
    keys.click(new);
    let given = keys.app.cal.user.custom[0].name.clone();
    let name = keys.at(&given);
    keys.click(name);
    assert!(on(&keys).is_some());
    for _ in 0..2 {
        keys.press(egui::Key::Enter);
        assert_eq!(on(&keys), None);
    }
}

/// A pane's picture is taken without its toolbar, and the keyboard is on
/// its button again after (#4485).
#[test]
fn a_panes_picture_leaves_the_keyboard_on_its_button() {
    let (mut keys, dir, _tx) = listening("picture");
    let mut seen = 0;
    for i in 0..80 {
        keys.press(egui::Key::Tab);
        let Some((at, _)) = on(&keys) else { continue };
        let svg = dir.join(format!("{i}.svg"));
        keys.app.start_export(Pane::Strip, svg.clone());
        for _ in 0..4 {
            keys.frame(vec![]);
        }
        assert!(svg.exists(), "{:?}", keys.app.message);
        assert_eq!(on(&keys).map(|o| o.0), Some(at), "Tab {i}");
        seen += 1;
    }
    assert!(seen > 40);
    let _ = std::fs::remove_dir_all(dir);
}

/// A note that comes at a card's foot takes the keyboard from no control on
/// the cards, and Space still stops the listen. 1000 wide, where a note has
/// no room beside its card's title: Beat Error's, of a watch with one side
/// silent, and a co-axial's, on Amplitude too (#4547).
#[test]
fn a_cards_note_leaves_the_keyboard_on_its_control() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let dir = std::env::temp_dir().join(format!("otg-keyboard-note-{}", std::process::id()));
    for (calibre, bph, odd_gains, notes) in [
        ("", 28_800, Some([0.0; 3]), 1),
        ("Omega 8500", 25_200, None, 2),
    ] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        (app.setup_sheet, app.setup_tried) = (false, true);
        if !calibre.is_empty() {
            app.set_calibre(calibre.into());
        }
        app.reset_session(48_000, "notes".into());
        app.bench.session.listen();
        let _tx = super::tests::queued_capture(&mut app, &dir);
        let mut keys = Keys::sized(app, Vec2::new(1000.0, 800.0));
        let watch = SynthConfig {
            bph,
            duration_s: 30.0,
            odd_gains,
            ..Default::default()
        };
        let sound = generate(&watch, |_| 280.0, |_| 0.0).samples;
        let (before, after) = sound.split_at(5 * 48_000);
        let hear = |keys: &mut Keys, sound: &[f32]| {
            let live = keys.app.bench.recording.live.as_mut().unwrap();
            for b in sound.chunks(960) {
                live.push(b);
            }
            // The note comes with the read of all of it, not of what a read
            // in the background had reached.
            live.read_as_file_now();
            for _ in 0..3 {
                keys.frame(vec![]);
            }
        };
        // Every control on the cards, by a lap of Tab.
        let lap = |keys: &mut Keys| {
            let mut ids = std::collections::BTreeMap::new();
            for _ in 0..100 {
                keys.press(egui::Key::Tab);
                let Some(id) = keys.ctx.memory(|m| m.focused()) else {
                    continue;
                };
                let at = on(keys).unwrap().0;
                if (40.0..40.0 + theme::READINGS_CARD_H).contains(&at.center().y) {
                    ids.insert(format!("{at:?}"), id);
                }
            }
            ids
        };
        hear(&mut keys, before);
        let had = lap(&mut keys);
        assert!(had.len() > 8, "{calibre}: {had:?}");
        to_listen(&mut keys);
        let button = on(&keys).unwrap().0;
        hear(&mut keys, after);
        assert_eq!(on(&keys).map(|o| o.0), Some(button), "{calibre}");
        let has = lap(&mut keys);
        assert_eq!(has.len(), had.len() + notes, "{calibre}: {has:?}");
        for (at, id) in had {
            assert_eq!(has.get(&at), Some(&id), "{calibre}: {at}");
        }
        to_listen(&mut keys);
        keys.press(egui::Key::Space);
        assert!(!keys.app.running(), "{calibre}: Space stops it");
    }
    let _ = std::fs::remove_dir_all(dir);
}
